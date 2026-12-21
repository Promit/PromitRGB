//! One preset as a file of its own, for sharing and backup.
//!
//! An exported preset carries everything it needs: its mode and its whole layer stack,
//! with each group's keys (inside a device file, membership lives in the device's
//! [`GroupDef`]s instead). Keys are LED numbers, so a preset only lines up on the same
//! model and layout; the file records which device it came from so an import can say
//! when it doesn't match.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::edit::Lighting;
use crate::presets::{DeviceLighting, GroupDef, Preset};

/// Marks the file as a PromitRGB preset.
const FORMAT: &str = "promitrgb-preset";
/// Bumped when the format changes in a way older versions can't read.
const VERSION: u32 = 1;

/// The device a preset file came from.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDevice {
    /// As OpenRGB reports it ("Logitech").
    pub vendor: String,
    /// As OpenRGB reports it ("Logitech G815 RGB Mechanical Gaming Keyboard").
    pub name: String,
    /// How many LEDs the device has.
    pub led_count: usize,
}

#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetFile {
    /// Always "promitrgb-preset".
    pub format: String,
    /// Format version; PromitRGB refuses files newer than it understands.
    pub version: u32,
    /// The device the preset was made on.
    pub device: SourceDevice,
    /// Group key lists in here are complete, not a fallback.
    pub preset: Preset,
}

#[derive(Debug, thiserror::Error)]
pub enum PresetFileError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("not a PromitRGB preset file ({0})")]
    Parse(#[from] serde_json::Error),
    #[error("not a PromitRGB preset file")]
    WrongFormat,
    #[error("made by a newer PromitRGB (format {0})")]
    TooNew(u32),
    #[error("it lights LED {led}, but this device has {count}")]
    DoesNotFit { led: usize, count: usize },
}

impl PresetFile {
    /// `preset`'s lighting must already have the device's group membership applied
    /// ([`DeviceLighting::lighting_for`]).
    pub fn new(device: SourceDevice, preset: Preset) -> Self {
        Self {
            format: FORMAT.to_string(),
            version: VERSION,
            device,
            preset,
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), PresetFileError> {
        let json = serde_json::to_string_pretty(self)?;
        crate::settings::write_atomic(path, &json)?;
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

    /// Fails if the preset lights an LED the device doesn't have.
    pub fn check_fits(&self, led_count: usize) -> Result<(), PresetFileError> {
        let l = &self.preset.lighting;
        match l
            .groups
            .iter()
            .flat_map(|g| g.leds.iter())
            .chain(l.individual.keys())
            .copied()
            .max()
        {
            Some(led) if led >= led_count => Err(PresetFileError::DoesNotFit {
                led,
                count: led_count,
            }),
            _ => Ok(()),
        }
    }
}

/// What to do with an incoming preset this device already has (by id).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duplicates {
    /// Replace it with the incoming one.
    Overwrite,
    /// Keep it; the incoming one is added as a copy unless it's the same.
    Preserve,
}

/// What importing one bundled preset did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imported {
    /// New to this device.
    Added,
    /// Replaced the device's preset with the same id.
    Replaced,
    /// The device already had it, unchanged.
    Reused,
    /// The device had a different version; this one was added alongside.
    Copied,
}

impl DeviceLighting {
    /// Adds an imported preset and returns the name it got ("Name (2)" if taken).
    ///
    /// Its groups join the device's: one with the same name and keys as an existing
    /// group becomes that group; any other gets a new id (and a new name if taken).
    pub fn import_preset(&mut self, mut preset: Preset) -> String {
        self.adopt_groups(&mut preset);
        let name = free_name(&preset.name, |n| self.preset(n).is_some());
        preset.name = name.clone();
        // A copy of a preset, so a preset of its own: never the id it was exported with.
        preset.id = crate::ids::new_id(&name);
        self.presets.push(preset);
        name
    }

    /// Adds a preset from a profile bundle. Unlike [`Self::import_preset`] it keeps its
    /// id, so a profile in the bundle still finds it, unless this device already has a
    /// preset with that id; then `duplicates` says what happens. Returns what was done,
    /// with the id and name of the preset the profile should use.
    pub fn import_bundled(
        &mut self,
        mut preset: Preset,
        duplicates: Duplicates,
    ) -> (Imported, String, String) {
        self.adopt_groups(&mut preset);
        let existing = self.presets.iter().position(|p| p.id == preset.id);
        let Some(i) = existing.filter(|_| !preset.id.is_empty()) else {
            preset.name = free_name(&preset.name, |n| self.preset(n).is_some());
            if preset.id.is_empty() {
                preset.id = crate::ids::new_id(&preset.name);
            }
            let out = (Imported::Added, preset.id.clone(), preset.name.clone());
            self.presets.push(preset);
            return out;
        };
        match duplicates {
            Duplicates::Overwrite => {
                let old = self.presets[i].name.clone();
                preset.name = free_name(&preset.name, |n| n != old && self.preset(n).is_some());
                if self.active.as_deref() == Some(old.as_str()) {
                    self.active = Some(preset.name.clone());
                }
                let out = (Imported::Replaced, preset.id.clone(), preset.name.clone());
                self.presets[i] = preset;
                out
            }
            Duplicates::Preserve => {
                let have = &self.presets[i];
                if have.mode == preset.mode
                    && self.lighting_for(have) == self.lighting_for(&preset)
                    && have.settings == preset.settings
                {
                    return (Imported::Reused, have.id.clone(), have.name.clone());
                }
                preset.name = free_name(&preset.name, |n| self.preset(n).is_some());
                preset.id = crate::ids::new_id(&preset.name);
                let out = (Imported::Copied, preset.id.clone(), preset.name.clone());
                self.presets.push(preset);
                out
            }
        }
    }

    /// Whether this device has a preset with the id `id`.
    pub fn has_preset_id(&self, id: &str) -> bool {
        !id.is_empty() && self.presets.iter().any(|p| p.id == id)
    }

    /// Points an incoming preset's groups at this device's: one with the same name and
    /// keys as an existing group becomes that group; any other is added as a new group
    /// (with a new name if taken).
    fn adopt_groups(&mut self, preset: &mut Preset) {
        let mut next_id = self.max_group_id() + 1;
        for g in &mut preset.lighting.groups {
            if let Some(d) = self
                .groups
                .iter()
                .find(|d| d.name == g.name && d.leds == g.leds)
            {
                g.id = d.id;
                continue;
            }
            g.id = next_id;
            next_id += 1;
            g.name = free_name(&g.name, |n| self.groups.iter().any(|d| d.name == n));
            self.groups.push(GroupDef {
                id: g.id,
                name: g.name.clone(),
                leds: g.leds.clone(),
            });
        }
    }

    /// The largest group id used anywhere for this device, so a new one can't clash
    /// with a group a preset still mentions.
    fn max_group_id(&self) -> u32 {
        let in_lighting = |l: &Lighting| l.groups.iter().map(|g| g.id).max();
        self.groups
            .iter()
            .map(|d| d.id)
            .chain(self.presets.iter().filter_map(|p| in_lighting(&p.lighting)))
            .chain(self.current.as_ref().and_then(|p| in_lighting(&p.lighting)))
            .max()
            .unwrap_or(0)
    }
}

/// `name`, or `name (2)`, `name (3)`, ... whichever isn't taken. A blank name becomes
/// "Imported".
pub(crate) fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let name = match name.trim() {
        "" => "Imported",
        n => n,
    };
    if !taken(name) {
        return name.to_string();
    }
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|n| !taken(n))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::edit::Group;
    use orgb_proto::Color;

    fn group(id: u32, name: &str, leds: &[usize]) -> Group {
        Group {
            id,
            name: name.into(),
            leds: leds.iter().copied().collect::<BTreeSet<_>>(),
            color: Color::rgb(255, 0, 0),
            visible: true,
        }
    }

    fn preset(name: &str, groups: Vec<Group>) -> Preset {
        Preset {
            id: String::new(),
            name: name.into(),
            mode: None,
            lighting: Lighting {
                base: Color::rgb(0, 0, 255),
                groups,
                individual: [(5, Color::rgb(0, 255, 0))].into(),
            },
            settings: Default::default(),
        }
    }

    fn device() -> SourceDevice {
        SourceDevice {
            vendor: "Logitech".into(),
            name: "G815".into(),
            led_count: 117,
        }
    }

    #[test]
    fn round_trips_through_json() {
        let f = PresetFile::new(device(), preset("Night", vec![group(1, "WASD", &[1, 2])]));
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(PresetFile::parse(&json).unwrap(), f);
    }

    #[test]
    fn rejects_other_files() {
        assert!(matches!(
            PresetFile::parse(r#"{"keys": []}"#),
            Err(PresetFileError::Parse(_))
        ));
        let mut f = PresetFile::new(device(), preset("x", vec![]));
        f.format = "something-else".into();
        let json = serde_json::to_string(&f).unwrap();
        assert!(matches!(
            PresetFile::parse(&json),
            Err(PresetFileError::WrongFormat)
        ));
        f.format = FORMAT.into();
        f.version = VERSION + 1;
        let json = serde_json::to_string(&f).unwrap();
        assert!(matches!(
            PresetFile::parse(&json),
            Err(PresetFileError::TooNew(_))
        ));
    }

    #[test]
    fn checks_the_preset_fits() {
        let f = PresetFile::new(device(), preset("x", vec![group(1, "g", &[3, 116])]));
        assert!(f.check_fits(117).is_ok());
        assert!(matches!(
            f.check_fits(100),
            Err(PresetFileError::DoesNotFit { led: 116, .. })
        ));
    }

    #[test]
    fn import_reuses_matching_groups_and_adds_others() {
        let mut dl = DeviceLighting {
            groups: vec![
                GroupDef {
                    id: 4,
                    name: "WASD".into(),
                    leds: [1, 2].into(),
                },
                GroupDef {
                    id: 7,
                    name: "Media".into(),
                    leds: [9].into(),
                },
            ],
            presets: vec![preset("Night", vec![])],
            ..Default::default()
        };
        let name = dl.import_preset(preset(
            "Night",
            vec![
                group(1, "WASD", &[1, 2]),  // same name and keys: reused
                group(2, "Media", &[8, 9]), // same name, other keys: new, renamed
                group(3, "Arrows", &[20]),  // new
            ],
        ));
        assert_eq!(name, "Night (2)");
        let p = dl.preset("Night (2)").unwrap();
        let ids: Vec<(u32, &str)> = p
            .lighting
            .groups
            .iter()
            .map(|g| (g.id, g.name.as_str()))
            .collect();
        assert_eq!(ids, vec![(4, "WASD"), (8, "Media (2)"), (9, "Arrows")]);
        assert_eq!(dl.groups.len(), 4);
        // Applying it keeps the imported membership.
        let l = dl.lighting_for(p);
        assert_eq!(l.group(8).unwrap().leds, [8, 9].into());
    }
}
