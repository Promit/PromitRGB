//! Presets: named snapshots of one device's lighting.
//!
//! A preset holds the device's mode (looked up by name when applied, since mode indices
//! can differ between OpenRGB versions) and, for per-key modes, the layer stack rather
//! than flattened colours, so a preset keeps its structure when edited later.
//!
//! Which keys belong to a group is a property of the device, shared by all its presets
//! ([`GroupDef`]). Each preset keeps its own group colours, order and visibility. A group
//! deleted from the device disappears from every preset; one created later appears in
//! older presets hidden, on top.

use std::collections::{BTreeMap, BTreeSet};

use orgb_proto::Mode;
use serde::{Deserialize, Serialize};

use crate::device_settings::SettingValue;
use crate::edit::Lighting;

/// A group as the device knows it: name and keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupDef {
    pub id: u32,
    pub name: String,
    pub leds: BTreeSet<usize>,
}

/// The mode part of a preset.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeSnapshot {
    /// OpenRGB's name for the mode ("Direct", "Static", ...). Modes are found by name
    /// when the preset is applied.
    pub name: String,
    /// In the device's own units; kept within its range when applied.
    pub speed: u32,
    /// In the device's own units; kept within its range when applied.
    pub brightness: u32,
    /// For modes with a direction; ignored by others.
    pub direction: orgb_proto::Direction,
    /// The mode's own colours (Static's colour, Breathing's colours), in order. Empty
    /// for per-key modes, whose colours are in `lighting`.
    pub colors: Vec<orgb_proto::Color>,
}

impl ModeSnapshot {
    pub fn of(mode: &Mode) -> Self {
        Self {
            name: mode.name.clone(),
            speed: mode.speed,
            brightness: mode.brightness,
            direction: mode.direction,
            colors: mode.colors.clone(),
        }
    }

    /// Finds this mode among a device's modes (exact match first, then ignoring case)
    /// and returns its index and the mode with the snapshot's settings, kept within
    /// what the device reports now.
    pub fn resolve(&self, modes: &[Mode]) -> Option<(usize, Mode)> {
        let idx = modes.iter().position(|m| m.name == self.name).or_else(|| {
            modes
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(&self.name))
        })?;
        let mut m = modes[idx].clone();
        let within = |v: u32, a: u32, b: u32| v.clamp(a.min(b), a.max(b));
        m.speed = within(self.speed, m.speed_min, m.speed_max);
        m.brightness = within(self.brightness, m.brightness_min, m.brightness_max);
        m.direction = self.direction;
        if !m.colors.is_empty() {
            for (dst, src) in m.colors.iter_mut().zip(&self.colors) {
                *dst = *src;
            }
        }
        Some((idx, m))
    }
}

/// A named snapshot of a device's lighting.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    /// What profiles refer to it by, so they survive renames ([`crate::ids`]). Given
    /// when the preset is saved; empty on a working state, like its name. A file
    /// missing one (or with two presets sharing one) is repaired on load:
    /// [`DeviceLighting::repair_ids`].
    #[serde(default)]
    pub id: String,
    /// Shown in the preset row. Made unique on import ("Name (2)").
    pub name: String,
    /// `None` for presets made before the device reported modes.
    pub mode: Option<ModeSnapshot>,
    /// The layer stack. Group key lists here are only a fallback: the device's
    /// [`GroupDef`]s decide membership.
    pub lighting: Lighting,
    /// The device's own settings (DPI, polling rate and the like), by driver key.
    /// Empty when the device has none or the preset predates settings support.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, SettingValue>,
}

/// Everything about a device's lighting that PromitRGB keeps between runs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceLighting {
    pub groups: Vec<GroupDef>,
    pub presets: Vec<Preset>,
    /// The preset last applied or saved, by name.
    pub active: Option<String>,
    /// The working state, including changes not saved to a preset, so nothing is lost
    /// on restart. Re-applied when the device connects.
    pub current: Option<Preset>,
}

impl DeviceLighting {
    /// Gives a new id to each preset without one, or with one an earlier preset already
    /// has (a damaged or hand-edited file). Returns the presets repaired.
    pub fn repair_ids(&mut self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut repaired = Vec::new();
        for p in &mut self.presets {
            if p.id.is_empty() || !seen.insert(p.id.clone()) {
                p.id = crate::ids::new_id(&p.name);
                seen.insert(p.id.clone());
                repaired.push(p.name.clone());
            }
        }
        repaired
    }

    pub fn preset(&self, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.name == name)
    }

    /// The preset with this id.
    pub fn preset_by_id(&self, id: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// Takes group membership from a lighting being edited: its groups become the
    /// device's group definitions.
    pub fn update_groups(&mut self, lighting: &Lighting) {
        self.groups = lighting
            .groups
            .iter()
            .map(|g| GroupDef {
                id: g.id,
                name: g.name.clone(),
                leds: g.leds.clone(),
            })
            .collect();
    }

    /// A preset's lighting with the device's current group membership applied.
    pub fn lighting_for(&self, preset: &Preset) -> Lighting {
        let defs: BTreeMap<u32, &GroupDef> = self.groups.iter().map(|d| (d.id, d)).collect();
        let mut l = preset.lighting.clone();
        l.groups.retain_mut(|g| match defs.get(&g.id) {
            Some(d) => {
                g.name = d.name.clone();
                g.leds = d.leds.clone();
                true
            }
            None => false,
        });
        for d in &self.groups {
            if l.group(d.id).is_none() {
                l.groups.push(crate::edit::Group {
                    id: d.id,
                    name: d.name.clone(),
                    leds: d.leds.clone(),
                    color: l.base,
                    visible: false,
                });
            }
        }
        l
    }

    /// Saves `state` as the preset `name` (replacing one with that name) and makes it
    /// active. A replaced preset keeps its id; a new one gets a new id.
    pub fn save_preset(&mut self, name: &str, state: Preset) {
        let existing = self.presets.iter().position(|x| x.name == name);
        let id = existing
            .map(|i| self.presets[i].id.clone())
            .unwrap_or_else(|| crate::ids::new_id(name));
        let p = Preset {
            id,
            name: name.to_string(),
            ..state
        };
        match existing {
            Some(i) => self.presets[i] = p,
            None => self.presets.push(p),
        }
        self.active = Some(name.to_string());
    }

    pub fn delete_preset(&mut self, name: &str) {
        self.presets.retain(|p| p.name != name);
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }
    }

    /// Renames a preset. Fails if the new name is empty or taken.
    pub fn rename_preset(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || self.preset(to).is_some() {
            return false;
        }
        let Some(p) = self.presets.iter_mut().find(|p| p.name == from) else {
            return false;
        };
        p.name = to.to_string();
        if self.active.as_deref() == Some(from) {
            self.active = Some(to.to_string());
        }
        true
    }

    /// "Preset 3", or the next free number.
    pub fn next_preset_name(&self) -> String {
        (1..)
            .map(|n| format!("Preset {n}"))
            .find(|n| self.preset(n).is_none())
            .unwrap()
    }

    /// True when the working state differs from the active preset.
    pub fn is_modified(&self) -> bool {
        match (
            &self.current,
            self.active.as_deref().and_then(|n| self.preset(n)),
        ) {
            (Some(cur), Some(p)) => {
                cur.mode != p.mode
                    || cur.lighting != self.lighting_for(p)
                    || cur.settings != p.settings
            }
            _ => false,
        }
    }
}
