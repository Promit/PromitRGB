//! Profiles: named sets of device presets, applied together.
//!
//! A profile holds no lighting of its own. Each entry names a device and one of that
//! device's presets, by name; applying the profile applies those presets, and devices
//! it doesn't name are left alone. Renaming a preset renames it in every profile that
//! uses it. A deleted preset (or a device that isn't connected) leaves its entry in
//! place, reported as missing, so nothing is lost if it comes back.
//!
//! Each profile is its own file in the `profiles` folder of the settings folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::device::DeviceKey;
use crate::settings::write_atomic;

/// Written into every profile file, so other files in the folder are ignored.
const FORMAT: &str = "promitrgb-profile";
/// Bumped when the format changes in a way older versions can't read.
const VERSION: u32 = 1;

/// One device in a profile: which of its presets the profile applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileEntry {
    pub device: DeviceKey,
    /// The device's preset, by name.
    pub preset: String,
}

/// A named set of device presets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub entries: Vec<ProfileEntry>,
}

impl Profile {
    /// The preset this profile applies to `device`, if it includes it.
    pub fn preset_for(&self, device: &DeviceKey) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| &e.device == device)
            .map(|e| e.preset.as_str())
    }

    /// Includes `device` with `preset`, or leaves it out with `None`.
    pub fn set_preset(&mut self, device: &DeviceKey, preset: Option<String>) {
        match (
            self.entries.iter().position(|e| &e.device == device),
            preset,
        ) {
            (Some(i), Some(p)) => self.entries[i].preset = p,
            (Some(i), None) => {
                self.entries.remove(i);
            }
            (None, Some(p)) => self.entries.push(ProfileEntry {
                device: device.clone(),
                preset: p,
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
    /// newer PromitRGB, are skipped.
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

    pub fn names(&self) -> Vec<String> {
        self.iter().map(|p| p.name.clone()).collect()
    }

    pub fn get(&self, name: &str) -> Option<&Profile> {
        self.iter().find(|p| p.name == name)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// "Profile 3", or the next free number.
    pub fn next_name(&self) -> String {
        (1..)
            .map(|n| format!("Profile {n}"))
            .find(|n| self.check_name(n, None).is_ok())
            .unwrap()
    }

    /// Whether `name` is free for a profile (other than the one now called `current`).
    /// Names that only differ in case, or would share a file, count as taken.
    pub fn check_name(&self, name: &str, current: Option<&str>) -> Result<(), NameError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(NameError::Empty);
        }
        let stem = file_stem(name);
        let taken = self.iter().any(|p| {
            Some(p.name.as_str()) != current
                && (p.name.eq_ignore_ascii_case(name) || file_stem(&p.name) == stem)
        });
        if taken { Err(NameError::Taken) } else { Ok(()) }
    }

    /// Adds a profile (its name must be free) and writes its file.
    pub fn add(&mut self, profile: Profile) -> std::io::Result<()> {
        let path = self.free_path(&profile.name);
        write(&path, &profile)?;
        self.items.push((path, profile));
        self.sort();
        Ok(())
    }

    /// Replaces the profile called `profile.name` and writes its file.
    pub fn update(&mut self, profile: Profile) -> std::io::Result<()> {
        let Some(slot) = self.items.iter_mut().find(|(_, p)| p.name == profile.name) else {
            return self.add(profile);
        };
        write(&slot.0, &profile)?;
        slot.1 = profile;
        Ok(())
    }

    /// Renames a profile, moving it to a file named after it.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), RenameError> {
        let to = to.trim();
        self.check_name(to, Some(from))?;
        let Some(i) = self.items.iter().position(|(_, p)| p.name == from) else {
            return Ok(());
        };
        let old_path = self.items[i].0.clone();
        let mut profile = self.items[i].1.clone();
        profile.name = to.to_string();
        // A free file for the new name; the old file counts as free (only case changed).
        self.items.remove(i);
        let path = self.free_path(to);
        let result = write(&path, &profile);
        if let Err(e) = result {
            profile.name = from.to_string();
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

    /// Deletes a profile and its file.
    pub fn delete(&mut self, name: &str) -> std::io::Result<()> {
        if let Some(i) = self.items.iter().position(|(_, p)| p.name == name) {
            let (path, _) = self.items.remove(i);
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    /// A device's preset was renamed: every profile using it follows, and is written.
    /// Returns the profiles changed.
    pub fn preset_renamed(
        &mut self,
        device: &DeviceKey,
        from: &str,
        to: &str,
    ) -> std::io::Result<Vec<String>> {
        let mut changed = Vec::new();
        for (path, p) in &mut self.items {
            let mut touched = false;
            for e in &mut p.entries {
                if &e.device == device && e.preset == from {
                    e.preset = to.to_string();
                    touched = true;
                }
            }
            if touched {
                write(path, p)?;
                changed.push(p.name.clone());
            }
        }
        Ok(changed)
    }

    /// A file path in the folder for a profile called `name`, not used by another.
    fn free_path(&self, name: &str) -> PathBuf {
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
            .find(|p| self.items.iter().all(|(q, _)| q != p) && !p.exists())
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
