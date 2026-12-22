//! Games: switching to a profile while a game runs, and putting the lighting back after.
//!
//! [`Games`] is the user's list, [`Running`] the listed programs running now (reported
//! by a detector; see `promitrgb_sys::ProgramWatch`), and [`GameSession`] what the
//! devices showed before a game's profile, kept on disk so it can be put back even
//! after a restart. Nothing here knows how programs are detected.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::device::DeviceRef;
use crate::presets::{DeviceLighting, Preset};
use crate::profiles::Profile;
use crate::settings::write_atomic;

/// How a game is recognised. Other systems need other kinds (a Steam app id on Linux,
/// a bundle id on macOS); see `docs/linux-notes.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GameMatch {
    /// By its program file.
    Exe {
        /// The file's name, matched ignoring case.
        name: String,
        /// The folder it was in when added.
        folder: PathBuf,
        /// Match only in that folder: for names several games share, like `game.exe`.
        only_folder: bool,
    },
}

impl GameMatch {
    pub fn exe(path: &Path) -> Option<Self> {
        Some(Self::Exe {
            name: path.file_name()?.to_string_lossy().into_owned(),
            folder: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            only_folder: false,
        })
    }

    pub fn matches(&self, program: &Path) -> bool {
        let Self::Exe {
            name,
            folder,
            only_folder,
        } = self;
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        program
            .file_name()
            .is_some_and(|n| same(&n.to_string_lossy(), name))
            && (!only_folder
                || program
                    .parent()
                    .is_some_and(|p| same(&p.to_string_lossy(), &folder.to_string_lossy())))
    }
}

/// A game in the user's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    /// Missing or shared ids are replaced on load.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub found_by: GameMatch,
    /// The profile to switch to; `None` until one is picked.
    pub profile_id: Option<String>,
    pub enabled: bool,
}

/// The list of games (`games.json` in the settings folder).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Games {
    pub games: Vec<Game>,
}

impl Games {
    fn path(config_dir: &Path) -> PathBuf {
        config_dir.join("games.json")
    }

    pub fn load(config_dir: &Path) -> Self {
        let path = Self::path(config_dir);
        let mut g: Self = read_or_move_aside(&path);
        let mut seen = std::collections::BTreeSet::new();
        let mut repaired = false;
        for game in &mut g.games {
            if game.id.is_empty() || !seen.insert(game.id.clone()) {
                game.id = crate::ids::new_id(&game.name);
                seen.insert(game.id.clone());
                repaired = true;
            }
        }
        if repaired && let Err(e) = g.save(config_dir) {
            log::error!("couldn't write the repaired {}: {e}", path.display());
        }
        g
    }

    pub fn save(&self, config_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir)?;
        write_atomic(
            &Self::path(config_dir),
            &serde_json::to_string_pretty(self).unwrap(),
        )
    }

    pub fn get(&self, id: &str) -> Option<&Game> {
        self.games.iter().find(|g| g.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Game> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    /// Adds a game by its program file, on and with no profile yet. `false` when that
    /// file is already in the list.
    pub fn add(&mut self, name: &str, program: &Path) -> bool {
        let Some(found_by) = GameMatch::exe(program) else {
            return false;
        };
        if self.games.iter().any(|g| g.found_by.matches(program)) {
            return false;
        }
        self.games.push(Game {
            id: crate::ids::new_id(name),
            name: name.to_string(),
            found_by,
            profile_id: None,
            enabled: true,
        });
        true
    }

    /// The program file names a detector needs to look for.
    pub fn watched_names(&self) -> Vec<String> {
        self.games
            .iter()
            .filter(|g| g.enabled)
            .map(|g| {
                let GameMatch::Exe { name, .. } = &g.found_by;
                name.clone()
            })
            .collect()
    }

    /// The game whose profile should be on: the last one started, of those that are on
    /// and have a profile that exists.
    pub fn current(&self, running: &Running, profile_exists: impl Fn(&str) -> bool) -> Option<On> {
        running.programs.iter().rev().find_map(|(_, path)| {
            self.games
                .iter()
                .filter(|g| g.enabled && g.found_by.matches(path))
                .find_map(|g| {
                    let profile_id = g.profile_id.clone().filter(|p| profile_exists(p))?;
                    Some(On {
                        game_id: g.id.clone(),
                        profile_id,
                    })
                })
        })
    }
}

/// The watched programs running now, by process id, in the order they started. A game
/// runs while any of its processes does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Running {
    programs: Vec<(u32, PathBuf)>,
}

impl Running {
    pub fn started(&mut self, pid: u32, path: PathBuf) {
        self.ended(pid);
        self.programs.push((pid, path));
    }

    pub fn ended(&mut self, pid: u32) {
        self.programs.retain(|(p, _)| *p != pid);
    }

    /// Takes a full list of what's running; ones already known keep their order.
    pub fn scanned(&mut self, found: Vec<(u32, PathBuf)>) {
        self.programs.retain(|p| found.contains(p));
        for p in found {
            if !self.programs.contains(&p) {
                self.programs.push(p);
            }
        }
    }

    pub fn is_running(&self, game: &Game) -> bool {
        self.programs.iter().any(|(_, p)| game.found_by.matches(p))
    }
}

/// A game and the profile it switched to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct On {
    pub game_id: String,
    pub profile_id: String,
}

/// What a device shows: its working state, and its active preset by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub preset_id: Option<String>,
    pub state: Preset,
}

impl Shown {
    pub fn new(lighting: &DeviceLighting, state: Preset) -> Self {
        Self {
            preset_id: lighting
                .active
                .as_deref()
                .and_then(|n| lighting.preset(n))
                .map(|p| p.id.clone()),
            state,
        }
    }

    /// From a device's saved working state, if it has one.
    pub fn saved(lighting: &DeviceLighting) -> Option<Self> {
        Some(Self::new(lighting, lighting.current.clone()?))
    }
}

/// A device a game's profile changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedDevice {
    pub device: DeviceRef,
    /// What to put back.
    pub before: Shown,
    /// What the game's profile put on it. If it shows anything else, the user changed
    /// it and it's left alone. `None`: carried over from another game's profile, with
    /// this one's not applied yet.
    applied: Option<Shown>,
    /// The user applied a profile to it since.
    #[serde(default)]
    taken_over: bool,
}

/// The game whose profile is on, and the devices still to be put back
/// (`game-session.json` in the settings folder, only while there's something in it).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GameSession {
    pub on: Option<On>,
    pub devices: Vec<ChangedDevice>,
}

impl GameSession {
    fn path(config_dir: &Path) -> PathBuf {
        config_dir.join("game-session.json")
    }

    pub fn load(config_dir: &Path) -> Self {
        read_or_move_aside(&Self::path(config_dir))
    }

    /// Writes the session, or removes its file when there's nothing left in it.
    pub fn save(&self, config_dir: &Path) -> std::io::Result<()> {
        let path = Self::path(config_dir);
        if *self == Self::default() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        std::fs::create_dir_all(config_dir)?;
        write_atomic(&path, &serde_json::to_string_pretty(self).unwrap())
    }

    /// Moves to `on` (with its profile), or to no game. Returns the devices to put back
    /// now. Ones the new profile includes too are carried over, keeping what they showed
    /// before the first game; ones the user changed are dropped; ones `shown` can't
    /// answer for (not connected since a restart) wait for a later call.
    pub fn switch(
        &mut self,
        on: Option<(On, &Profile)>,
        shown: impl Fn(&DeviceRef) -> Option<Shown>,
    ) -> Vec<ChangedDevice> {
        let next = on.as_ref().map(|(o, _)| o.clone());
        if next.is_some() && next == self.on {
            return Vec::new();
        }
        self.on = next;
        let mut put_back = Vec::new();
        for mut d in std::mem::take(&mut self.devices) {
            if d.taken_over {
                continue;
            }
            let Some(now) = shown(&d.device) else {
                self.devices.push(d);
                continue;
            };
            if d.applied.as_ref().is_some_and(|a| *a != now) {
                continue;
            }
            if on
                .as_ref()
                .is_some_and(|(_, p)| p.entry_for(&d.device.id).is_some())
            {
                d.applied = None;
                self.devices.push(d);
            } else {
                put_back.push(d);
            }
        }
        put_back
    }

    /// Whether the game's profile still has to be applied to a device it includes.
    pub fn wants(&self, device_id: &str) -> bool {
        self.on.is_some()
            && self
                .devices
                .iter()
                .find(|d| d.device.id == device_id)
                .is_none_or(|d| d.applied.is_none() && !d.taken_over)
    }

    /// Notes that the game's profile was applied to a device.
    pub fn applied(&mut self, device: DeviceRef, before: Shown, now: Shown) {
        match self.devices.iter_mut().find(|d| d.device.id == device.id) {
            // Carried over: `before` is another game's lighting.
            Some(d) => d.applied = Some(now),
            None => self.devices.push(ChangedDevice {
                device,
                before,
                applied: Some(now),
                taken_over: false,
            }),
        }
    }

    /// The user applied a profile to a device: it's theirs, and isn't put back.
    pub fn take_over(&mut self, device_id: &str) {
        for d in &mut self.devices {
            d.taken_over |= d.device.id == device_id;
        }
    }
}

/// Reads a JSON file; an empty value if it's missing. One that can't be read is moved
/// aside (to `<name>.unreadable`), so it isn't written over.
fn read_or_move_aside<T: Default + serde::de::DeserializeOwned>(path: &Path) -> T {
    let Ok(s) = std::fs::read_to_string(path) else {
        return T::default();
    };
    serde_json::from_str(&s).unwrap_or_else(|e| {
        log::error!("{} can't be read ({e}); moved aside", path.display());
        let _ = std::fs::rename(path, path.with_extension("unreadable"));
        T::default()
    })
}
