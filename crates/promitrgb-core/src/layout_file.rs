//! Layout files: hand-made drawings of a device, used instead of the generated layout.
//!
//! A file lives in `<config>/layouts/` and describes one device, matched by vendor, name
//! and LED count (optionally only for ANSI or ISO). It places LEDs by name, in key units,
//! and can name an image to draw behind them. LEDs the file doesn't place are hidden.
//!
//! ```json
//! {
//!   "device": { "vendor": "Logitech", "name": "Logitech G815 RGB Mechanical Gaming Keyboard", "led_count": 117 },
//!   "physical": "ansi",
//!   "image": "g815.png",
//!   "key_opacity": 0.7,
//!   "width": 23.25,
//!   "height": 7.5,
//!   "keys": [ { "led": "Key: Escape", "x": 1.25, "y": 1.25, "w": 1, "h": 1 } ]
//! }
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::device::Device;
use crate::layout::{DeviceLayout, KeyRect, LayoutSource, PhysicalLayout, short_label};

/// Which device a layout file is for.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceMatch {
    /// As OpenRGB reports it ("Logitech").
    pub vendor: String,
    /// As OpenRGB reports it ("Logitech G815 RGB Mechanical Gaming Keyboard").
    pub name: String,
    /// How many LEDs the device has; the file is used only when this matches.
    pub led_count: usize,
}

impl DeviceMatch {
    pub fn of(d: &Device) -> Self {
        Self {
            vendor: d.controller.vendor.clone(),
            name: d.controller.name.clone(),
            led_count: d.led_count(),
        }
    }
}

/// One placed LED.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyEntry {
    /// The LED's name as OpenRGB reports it ("Key: Escape").
    pub led: String,
    /// Left edge, in key units (1 = a standard key's width) from the drawing's left.
    pub x: f32,
    /// Top edge, in key units from the drawing's top.
    pub y: f32,
    /// Width in key units.
    pub w: f32,
    /// Height in key units.
    pub h: f32,
    /// What to print on the key; generated from the LED name when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// The contents of a layout file.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutFile {
    /// Which device this file draws.
    pub device: DeviceMatch,
    /// Only for this keyboard shape; both when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<PhysicalLayout>,
    /// Image drawn behind the keys, relative to the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<PathBuf>,
    /// 0..1; below 1 lets the image show through the keys.
    #[serde(default = "one")]
    pub key_opacity: f32,
    /// The drawing's width in key units.
    pub width: f32,
    /// The drawing's height in key units.
    pub height: f32,
    /// The LEDs to draw. LEDs not listed are hidden.
    pub keys: Vec<KeyEntry>,
}

fn one() -> f32 {
    1.
}

impl LayoutFile {
    /// A file reproducing `layout` for `device`, as a starting point for editing.
    pub fn from_layout(device: &Device, layout: &DeviceLayout, physical: PhysicalLayout) -> Self {
        let leds = &device.controller.leds;
        Self {
            device: DeviceMatch::of(device),
            physical: Some(physical),
            image: None,
            key_opacity: 1.,
            width: layout.width,
            height: layout.height,
            keys: layout
                .keys
                .iter()
                .filter_map(|k| {
                    Some(KeyEntry {
                        led: leds.get(k.led)?.name.clone(),
                        x: k.x,
                        y: k.y,
                        w: k.w,
                        h: k.h,
                        label: None,
                    })
                })
                .collect(),
        }
    }

    pub fn matches(&self, d: &Device, physical: PhysicalLayout) -> bool {
        self.device == DeviceMatch::of(d) && self.physical.is_none_or(|p| p == physical)
    }

    /// The layout for `device`. LEDs are found by name; a name used twice by the device
    /// takes the next unused LED with that name each time.
    pub fn to_layout(&self, device: &Device, file: &Path) -> DeviceLayout {
        let leds = &device.controller.leds;
        let mut used = vec![false; leds.len()];
        let mut keys = Vec::new();
        for k in &self.keys {
            let Some(i) = (0..leds.len()).find(|&i| !used[i] && leds[i].name == k.led) else {
                log::warn!("{}: no LED named {:?}", file.display(), k.led);
                continue;
            };
            used[i] = true;
            keys.push(KeyRect {
                led: i,
                label: k.label.clone().unwrap_or_else(|| short_label(&k.led)),
                x: k.x,
                y: k.y,
                w: k.w,
                h: k.h,
            });
        }
        DeviceLayout {
            keys,
            width: self.width,
            height: self.height,
            hidden: (0..leds.len()).filter(|&i| !used[i]).collect(),
            source: "layout file",
            background: self.image.as_ref().map(|p| match file.parent() {
                Some(dir) if p.is_relative() => dir.join(p),
                _ => p.clone(),
            }),
            key_opacity: self.key_opacity.clamp(0., 1.),
            file: Some(file.to_path_buf()),
        }
    }
}

/// All layout files in a folder.
#[derive(Debug, Clone, Default)]
pub struct LayoutFiles {
    pub files: Vec<(PathBuf, LayoutFile)>,
    /// Files that couldn't be read, with why.
    pub errors: Vec<(PathBuf, String)>,
}

impl LayoutFiles {
    pub fn dir(config_dir: &Path) -> PathBuf {
        config_dir.join("layouts")
    }

    /// Reads every `*.json` in `dir`, in name order. A missing folder means no files.
    pub fn load(dir: &Path) -> Self {
        let mut out = Self::default();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return out;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("json"))
            })
            .collect();
        paths.sort();
        for p in paths {
            let parsed = std::fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str::<LayoutFile>(&s).map_err(|e| e.to_string()));
            match parsed {
                Ok(f) => out.files.push((p, f)),
                Err(e) => {
                    log::warn!("layout file {}: {e}", p.display());
                    out.errors.push((p, e));
                }
            }
        }
        out
    }

    /// Writes `file` into `dir` as `<stem>.json`, replacing one of that name.
    pub fn save(dir: &Path, stem: &str, file: &LayoutFile) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{stem}.json"));
        crate::settings::write_atomic(&path, &serde_json::to_string_pretty(file).unwrap())?;
        Ok(path)
    }
}

impl LayoutSource for LayoutFiles {
    fn layout(&self, device: &Device, physical: PhysicalLayout) -> Option<DeviceLayout> {
        self.files
            .iter()
            .find(|(_, f)| f.matches(device, physical))
            .map(|(p, f)| f.to_layout(device, p))
    }
}
