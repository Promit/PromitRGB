//! Profiles: named sets of device presets, applied together.
//!
//! A profile holds no lighting of its own. Each entry names a device and one of that
//! device's presets, by the preset's id ([`crate::ids`]); applying the profile applies
//! those presets, and devices it doesn't name are left alone. Entries also keep the
//! preset's name, only so the file reads well: renaming a preset changes nothing a
//! profile depends on. A deleted preset (or a device that isn't connected) leaves its
//! entry in place, reported as missing. Profiles are found by their id too, so the
//! tray (and later, games) survive renames.
//!
//! Each profile is its own file in the `profiles` folder of the settings folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::device::DeviceRef;
use crate::settings::write_atomic;

/// Written into every profile file, so other files in the folder are ignored.
const FORMAT: &str = "promitrgb-profile";
/// Bumped when the format changes in a way older versions can't read.
const VERSION: u32 = 1;

/// One device in a profile: which of its presets the profile applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileEntry {
    /// The device, by the hash of its identity (no serial).
    pub device: DeviceRef,
    /// The device's preset, by id.
    pub preset_id: String,
    /// The preset's name when last seen, for people reading the file. Never used to
    /// find the preset.
    pub preset: String,
}

/// A named set of device presets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// What the tray and other settings refer to it by, so they survive renames. A
    /// file missing one (or sharing one with another profile, say a copied file) gets a
    /// new one on load.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub entries: Vec<ProfileEntry>,
}

impl Profile {
    /// A new, empty profile with a new id.
    pub fn new(name: &str) -> Self {
        Self {
            id: crate::ids::new_id(name),
            name: name.to_string(),
            entries: Vec::new(),
        }
    }

    /// This profile's entry for the device with the id `device`, if it includes it.
    pub fn entry_for(&self, device: &str) -> Option<&ProfileEntry> {
        self.entries.iter().find(|e| e.device.id == device)
    }

    /// Includes `device` with the preset `(id, name)`, or leaves it out with `None`.
    pub fn set_preset(&mut self, device: &DeviceRef, preset: Option<(String, String)>) {
        let at = self.entries.iter().position(|e| e.device.id == device.id);
        match (at, preset) {
            (Some(i), Some((id, name))) => {
                self.entries[i].preset_id = id;
                self.entries[i].preset = name;
            }
            (Some(i), None) => {
                self.entries.remove(i);
            }
            (None, Some((id, name))) => self.entries.push(ProfileEntry {
                device: device.clone(),
                preset_id: id,
                preset: name,
            }),
            (None, None) => {}
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ProfileFile {
    format: String,
    version: u32,
    #[serde(flatten)]
    profile: Profile,
}

/// The profiles in the settings folder, sorted by name, each with the file it lives in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profiles {
    items: Vec<(PathBuf, Profile)>,
    dir: PathBuf,
}

/// Why a profile can't take a name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    #[error("a profile needs a name")]
    Empty,
    #[error("another profile is already called that")]
    Taken,
}

impl Profiles {
    /// The `profiles` folder in the settings folder `config_dir`.
    pub fn dir_in(config_dir: &Path) -> PathBuf {
        config_dir.join("profiles")
    }

    /// Reads every profile file in `dir`. Files that aren't profiles, or are from a
    /// newer PromitRGB, are skipped. A profile missing an id, or sharing one, gets a new
    /// id, written back.
    pub fn load(dir: &Path) -> Self {
        let mut items = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
                if path.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let parsed = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<ProfileFile>(&s).ok());
                match parsed {
                    Some(f) if f.format == FORMAT && f.version <= VERSION => {
                        items.push((path, f.profile));
                    }
                    _ => log::warn!("{} isn't a profile PromitRGB can read", path.display()),
                }
            }
        }
        // Files in name order, so which of two sharing an id keeps it doesn't vary.
        items.sort_by(|a, b| a.0.cmp(&b.0));
        let mut seen = std::collections::BTreeSet::new();
        for (path, p) in &mut items {
            if p.id.is_empty() || !seen.insert(p.id.clone()) {
                p.id = crate::ids::new_id(&p.name);
                seen.insert(p.id.clone());
                log::warn!("{}: gave the profile a new id", path.display());
                if let Err(e) = write(path, p) {
                    log::error!("couldn't write the repaired {}: {e}", path.display());
                }
            }
        }
        let mut out = Self {
            items,
            dir: dir.to_path_buf(),
        };
        out.sort();
        out
    }

    fn sort(&mut self) {
        self.items
            .sort_by_key(|(_, p)| (p.name.to_lowercase(), p.name.clone()));
    }

    pub fn iter(&self) -> impl Iterator<Item = &Profile> {
        self.items.iter().map(|(_, p)| p)
    }

    /// Each profile's id and name, in order.
    pub fn list(&self) -> Vec<(String, String)> {
        self.iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect()
    }

    /// The profile with this id.
    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.iter().find(|p| p.id == id)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `name`, or "name (2)" and so on, whichever is free (for the profile with the id
    /// `current`, if any).
    pub fn free_name(&self, name: &str, current: Option<&str>) -> String {
        let name = match name.trim() {
            "" => "Imported",
            n => n,
        };
        (1..)
            .map(|n| {
                if n == 1 {
                    name.to_string()
                } else {
                    format!("{name} ({n})")
                }
            })
            .find(|n| self.check_name(n, current).is_ok())
            .unwrap()
    }

    /// "Profile 3", or the next free number.
    pub fn next_name(&self) -> String {
        (1..)
            .map(|n| format!("Profile {n}"))
            .find(|n| self.check_name(n, None).is_ok())
            .unwrap()
    }

    /// Whether `name` is free for a profile (other than the one with the id `current`).
    /// Names that only differ in case, or would share a file, count as taken.
    pub fn check_name(&self, name: &str, current: Option<&str>) -> Result<(), NameError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(NameError::Empty);
        }
        let stem = file_stem(name);
        let taken = self.iter().any(|p| {
            Some(p.id.as_str()) != current
                && (p.name.eq_ignore_ascii_case(name) || file_stem(&p.name) == stem)
        });
        if taken { Err(NameError::Taken) } else { Ok(()) }
    }

    /// Adds a profile (its name must be free) and writes its file.
    pub fn add(&mut self, profile: Profile) -> std::io::Result<()> {
        let path = self.free_path(&profile.name, None);
        write(&path, &profile)?;
        self.items.push((path, profile));
        self.sort();
        Ok(())
    }

    /// Replaces the profile with `profile.id` and writes its file.
    pub fn update(&mut self, profile: Profile) -> std::io::Result<()> {
        let Some(slot) = self.items.iter_mut().find(|(_, p)| p.id == profile.id) else {
            return self.add(profile);
        };
        write(&slot.0, &profile)?;
        slot.1 = profile;
        Ok(())
    }

    /// Renames the profile with the id `id`, moving it to a file named after it.
    pub fn rename(&mut self, id: &str, to: &str) -> Result<(), RenameError> {
        let to = to.trim();
        self.check_name(to, Some(id))?;
        let Some(i) = self.items.iter().position(|(_, p)| p.id == id) else {
            return Ok(());
        };
        let old_path = self.items[i].0.clone();
        let mut profile = self.items[i].1.clone();
        let from = std::mem::replace(&mut profile.name, to.to_string());
        // A free file for the new name; its own file counts as free, so a name that
        // keeps the same file name (or only changes case) keeps the file.
        self.items.remove(i);
        let path = self.free_path(to, Some(&old_path));
        let result = write(&path, &profile);
        if let Err(e) = result {
            profile.name = from;
            self.items.insert(i, (old_path, profile));
            return Err(e.into());
        }
        if path != old_path {
            let _ = std::fs::remove_file(&old_path);
        }
        self.items.push((path, profile));
        self.sort();
        Ok(())
    }

    /// Deletes the profile with the id `id`, and its file.
    pub fn delete(&mut self, id: &str) -> std::io::Result<()> {
        if let Some(i) = self.items.iter().position(|(_, p)| p.id == id) {
            let (path, _) = self.items.remove(i);
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// A device's preset was renamed: profiles using it get the new name as their
    /// label (they find it by id either way). Returns the profiles changed.
    pub fn preset_renamed(
        &mut self,
        device: &str,
        preset_id: &str,
        to: &str,
    ) -> std::io::Result<Vec<String>> {
        let mut changed = Vec::new();
        for (path, p) in &mut self.items {
            let mut touched = false;
            for e in &mut p.entries {
                if e.device.id == device && e.preset_id == preset_id && e.preset != to {
                    e.preset = to.to_string();
                    touched = true;
                }
            }
            if touched {
                write(path, p)?;
                changed.push(p.id.clone());
            }
        }
        Ok(changed)
    }

    /// A file path in the folder for a profile called `name`, not used by another
    /// (`own` is the profile's current file, which it may keep).
    fn free_path(&self, name: &str, own: Option<&Path>) -> PathBuf {
        let stem = file_stem(name);
        (1..)
            .map(|n| {
                let s = if n == 1 {
                    stem.clone()
                } else {
                    format!("{stem}-{n}")
                };
                self.dir.join(format!("{s}.json"))
            })
            .find(|p| {
                self.items.iter().all(|(q, _)| q != p) && (Some(p.as_path()) == own || !p.exists())
            })
            .unwrap()
    }
}

/// Why renaming a profile failed.
#[derive(Debug, thiserror::Error)]
pub enum RenameError {
    #[error(transparent)]
    Name(#[from] NameError),
    #[error("couldn't write the profile: {0}")]
    Io(#[from] std::io::Error),
}

fn write(path: &Path, profile: &Profile) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = ProfileFile {
        format: FORMAT.to_string(),
        version: VERSION,
        profile: profile.clone(),
    };
    write_atomic(path, &serde_json::to_string_pretty(&file).unwrap())
}

/// A file name for a profile: its name in lower case, with anything but letters and
/// digits as single hyphens ("Night / Movie" -> "night-movie").
pub fn file_stem(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "profile".to_string()
    } else {
        out
    }
}
