//! Saved and recent colours, per device, and the per-device file they live in.

use std::path::{Path, PathBuf};

use orgb_proto::Color;
use serde::{Deserialize, Serialize};

use crate::device::{DeviceKey, DeviceRef};
use crate::settings::write_atomic;

/// How many recent colours are kept.
pub const RECENT_LIMIT: usize = 12;
/// How many saved colours a device can have.
pub const SAVED_LIMIT: usize = 48;

/// A device's palette.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    /// Colours the user saved for quick recall, in their order.
    pub saved: Vec<Color>,
    /// Colours recently applied, newest first.
    pub recent: Vec<Color>,
}

impl Palette {
    pub fn save(&mut self, c: Color) -> bool {
        if self.saved.contains(&c) || self.saved.len() >= SAVED_LIMIT {
            return false;
        }
        self.saved.push(c);
        true
    }

    pub fn unsave(&mut self, c: Color) {
        self.saved.retain(|x| *x != c);
    }

    /// Notes that `c` was applied.
    pub fn used(&mut self, c: Color) {
        self.recent.retain(|x| *x != c);
        self.recent.insert(0, c);
        self.recent.truncate(RECENT_LIMIT);
    }
}

/// Everything PromitRGB stores about one device, in `<config>/devices/<file stem>.json`.
/// Also holds the device's groups, presets and working state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceFile {
    /// Which device this is, for people reading the file. Has no serial: the id (also in
    /// the file name) stands for it. Rewritten on every load, so one that doesn't read
    /// (an old form with the serial) is ignored and replaced.
    #[serde(deserialize_with = "device_or_none")]
    pub device: Option<DeviceRef>,
    pub palette: Palette,
    /// Groups, presets and the working state.
    #[serde(default)]
    pub lighting: crate::presets::DeviceLighting,
}

impl DeviceFile {
    pub fn path(config_dir: &Path, key: &DeviceKey) -> PathBuf {
        config_dir
            .join("devices")
            .join(format!("{}.json", key.file_stem()))
    }

    /// Loads a device's file, or an empty one if it doesn't exist. A file that can't be
    /// read is moved aside (to `<name>.unreadable`), so starting afresh never writes
    /// over it. Presets missing an id, or sharing one, get new ids, written back.
    pub fn load(config_dir: &Path, key: &DeviceKey) -> Self {
        let path = Self::path(config_dir, key);
        let mut f: Self = match std::fs::read_to_string(&path) {
            Err(_) => Self::default(),
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                let aside = path.with_extension("unreadable");
                log::error!(
                    "{} can't be read ({e}); moved to {}",
                    path.display(),
                    aside.display()
                );
                let _ = std::fs::rename(&path, &aside);
                Self::default()
            }),
        };
        let mut repaired = false;
        if f.device.as_ref() != Some(&key.to_ref()) {
            f.device = Some(key.to_ref());
            // Only worth writing for a file that exists.
            repaired |= path.exists();
        }
        let presets = f.lighting.repair_ids();
        if !presets.is_empty() {
            log::warn!("{}: gave new ids to presets {presets:?}", path.display());
            repaired = true;
        }
        if repaired && let Err(e) = f.save(config_dir, key) {
            log::error!("couldn't write the repaired {}: {e}", path.display());
        }
        f
    }

    pub fn save(&self, config_dir: &Path, key: &DeviceKey) -> std::io::Result<()> {
        let path = Self::path(config_dir, key);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_atomic(&path, &serde_json::to_string_pretty(self).unwrap())
    }
}

/// Reads a device file's `device`, or `None` when it isn't a [`DeviceRef`].
fn device_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<DeviceRef>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}
