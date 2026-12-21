//! A profile with its presets, as one file to share or keep.
//!
//! A profile on its own names presets by id, which mean nothing in another settings
//! folder, so profiles are only exported this way. Each entry is what an exported
//! preset file holds (the device it was made on, and the preset with its groups' keys),
//! plus the device's hash ([`crate::device::DeviceKey::id`]) so identical devices on the
//! same computer are told apart. No serial numbers are written.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::device::DeviceRef;
use crate::preset_file::{PresetFile, PresetFileError, SourceDevice};
use crate::presets::Preset;

/// Marks the file as a PromitRGB profile bundle.
const FORMAT: &str = "promitrgb-profile-bundle";
/// Bumped when the format changes in a way older versions can't read.
const VERSION: u32 = 1;

/// One device of a bundled profile, and its preset.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleEntry {
    /// The device the preset was made on.
    pub device: SourceDevice,
    /// The device's hash, to pick between identical devices on the computer it was
    /// exported from. Elsewhere devices are matched by vendor and name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    /// Group key lists in here are complete, as in a preset file.
    pub preset: Preset,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileBundle {
    /// Always "promitrgb-profile-bundle".
    pub format: String,
    /// Format version; PromitRGB refuses files newer than it understands.
    pub version: u32,
    /// The profile's id, so importing it again is recognised.
    #[serde(default)]
    pub profile_id: String,
    /// The profile's name.
    pub name: String,
    pub entries: Vec<BundleEntry>,
}

/// Why a bundle entry's device wasn't found here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoDevice {
    /// No device of that vendor and name.
    Missing,
    /// Several, and none is the one it was exported from.
    Ambiguous,
}

impl ProfileBundle {
    pub fn new(profile_id: &str, name: &str, entries: Vec<BundleEntry>) -> Self {
        Self {
            format: FORMAT.to_string(),
            version: VERSION,
            profile_id: profile_id.to_string(),
            name: name.to_string(),
            entries,
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), PresetFileError> {
        crate::settings::write_atomic(path, &serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, PresetFileError> {
        Self::parse(&std::fs::read_to_string(path)?)
    }

    pub fn parse(json: &str) -> Result<Self, PresetFileError> {
        let f: Self = serde_json::from_str(json)?;
        if f.format != FORMAT {
            return Err(PresetFileError::WrongFormat);
        }
        if f.version > VERSION {
            return Err(PresetFileError::TooNew(f.version));
        }
        Ok(f)
    }
}

impl BundleEntry {
    /// Which of the devices `here` this entry is for: the one it was exported from if
    /// that's here, otherwise the only one of the same vendor and name.
    pub fn pick<'a>(&self, here: &'a [DeviceRef]) -> Result<&'a DeviceRef, NoDevice> {
        if let Some(d) = self
            .device_id
            .as_deref()
            .and_then(|id| here.iter().find(|d| d.id == id))
        {
            return Ok(d);
        }
        let mut same = here
            .iter()
            .filter(|d| d.vendor == self.device.vendor && d.name == self.device.name);
        match (same.next(), same.next()) {
            (Some(d), None) => Ok(d),
            (None, _) => Err(NoDevice::Missing),
            (Some(_), Some(_)) => Err(NoDevice::Ambiguous),
        }
    }

    /// Fails if the preset lights an LED a device with `led_count` LEDs doesn't have.
    pub fn check_fits(&self, led_count: usize) -> Result<(), PresetFileError> {
        PresetFile::new(self.device.clone(), self.preset.clone()).check_fits(led_count)
    }
}
