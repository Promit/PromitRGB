//! Devices as PromitRGB sees them: a server controller plus a stable identity.

use orgb_proto::{Color, Controller, DeviceType};
use serde::{Deserialize, Serialize};

/// A device identity that survives reconnects and server restarts, unlike the server's
/// controller IDs. Vendor + name + serial; the location is added only when the serial
/// is empty, since locations (USB paths) can change when the device is replugged.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceKey {
    pub vendor: String,
    pub name: String,
    pub serial: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// A device as PromitRGB's own files name it: vendor and name to read, and `id`, a hash
/// of its whole [`DeviceKey`], so identical models are told apart without the serial
/// (or USB location) being written anywhere.
#[derive(
    schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct DeviceRef {
    /// [`DeviceKey::id`]: also the end of the device's file name.
    pub id: String,
    pub vendor: String,
    pub name: String,
}

impl DeviceKey {
    /// A stable hash of the whole key: names this device without its serial.
    ///
    /// Computed over explicit formatting (not `#[derive(Debug)]`, whose escaping or
    /// field layout could change across Rust versions or edits) while matching the
    /// exact FNV-1a output existing device and profile files already use.
    pub fn id(&self) -> String {
        let canonical = match &self.location {
            Some(loc) => format!(
                "DeviceKey {{ vendor: {:?}, name: {:?}, serial: {:?}, location: Some({:?}) }}",
                self.vendor, self.name, self.serial, loc
            ),
            None => format!(
                "DeviceKey {{ vendor: {:?}, name: {:?}, serial: {:?}, location: None }}",
                self.vendor, self.name, self.serial
            ),
        };
        format!("{:016x}", fnv1a(&canonical))
    }

    /// How PromitRGB's files refer to this device.
    pub fn to_ref(&self) -> DeviceRef {
        DeviceRef {
            id: self.id(),
            vendor: self.vendor.clone(),
            name: self.name.clone(),
        }
    }

    pub fn from_controller(c: &Controller) -> Self {
        Self {
            vendor: c.vendor.clone(),
            name: c.name.clone(),
            serial: c.serial.clone(),
            location: c.serial.trim().is_empty().then(|| c.location.clone()),
        }
    }

    /// The entry for OpenRGB's `excluded_devices` list (PromitRGB's OpenRGB build) that
    /// matches this device: name and serial, or name and location when it has no serial.
    /// `None` when it has neither, so it can't be told apart from others of its model.
    pub fn exclusion_entry(&self) -> Option<serde_json::Value> {
        if !self.serial.trim().is_empty() {
            return Some(serde_json::json!({ "name": self.name, "serial": self.serial }));
        }
        match &self.location {
            Some(l) if !l.trim().is_empty() => {
                Some(serde_json::json!({ "name": self.name, "location": l }))
            }
            _ => None,
        }
    }

    /// A filesystem-safe name for this device's files (presets, groups, saved colours).
    /// Readable prefix plus a hash of the whole key, so two identical keyboards with
    /// different serials don't collide.
    pub fn file_stem(&self) -> String {
        // Names usually start with the vendor already ("Logitech G815 ...").
        let label = if self
            .name
            .to_lowercase()
            .starts_with(&self.vendor.to_lowercase())
        {
            self.name.clone()
        } else {
            format!("{} {}", self.vendor, self.name)
        };
        let readable: String = label
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let readable: String = readable.chars().take(40).collect();
        let readable = readable.trim_end_matches('-');
        format!("{readable}-{}", self.id())
    }
}

/// FNV-1a, 64-bit: a stable hash (unlike `DefaultHasher`, which may change between Rust
/// releases) for naming files.
fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// A device currently known to the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub key: DeviceKey,
    /// The server's controller ID for this session.
    pub id: u32,
    pub controller: Controller,
}

impl Device {
    pub fn new(id: u32, controller: Controller) -> Self {
        Self {
            key: DeviceKey::from_controller(&controller),
            id,
            controller,
        }
    }

    pub fn name(&self) -> &str {
        self.controller.shown_name()
    }

    pub fn device_type(&self) -> DeviceType {
        self.controller.device_type
    }

    pub fn led_count(&self) -> usize {
        self.controller.leds.len()
    }

    /// The named parts (segments) of one zone, or of every zone, with the device LEDs
    /// each covers. Segments reaching past their zone are cut to fit; empty ones are
    /// left out.
    pub fn segments(&self, zone: Option<usize>) -> Vec<(String, std::ops::Range<usize>)> {
        let c = &self.controller;
        let starts = c.zone_start_indices();
        c.zones
            .iter()
            .enumerate()
            .filter(|(zi, _)| zone.is_none_or(|z| z == *zi))
            .flat_map(|(zi, z)| {
                let (zone_start, zone_end) = (starts[zi], starts[zi] + z.leds_count as usize);
                z.segments.iter().filter_map(move |s| {
                    let start = (zone_start + s.start_idx as usize).min(zone_end);
                    let end = (start + s.leds_count as usize).min(zone_end);
                    (end > start).then(|| (s.name.clone(), start..end))
                })
            })
            .collect()
    }

    pub fn colors(&self) -> &[Color] {
        &self.controller.colors
    }

    /// The index of the per-LED ("Direct") mode, if the device has one.
    pub fn direct_mode(&self) -> Option<usize> {
        self.controller
            .modes
            .iter()
            .position(|m| m.color_mode == orgb_proto::ColorMode::PerLed)
            .or_else(|| self.controller.find_mode("Direct"))
    }

    pub fn is_in_direct_mode(&self) -> bool {
        self.direct_mode() == Some(self.controller.active_mode.max(0) as usize)
    }
}

/// The sidebar groups devices by category, in this order.
pub fn category_name(t: DeviceType) -> &'static str {
    use DeviceType as T;
    match t {
        T::Keyboard | T::Keypad => "Keyboards",
        T::Mouse | T::Mousemat => "Mice",
        T::Headset | T::HeadsetStand | T::Microphone | T::Speaker => "Audio",
        T::Motherboard | T::Dram | T::Gpu | T::Cooler | T::Case | T::Storage => "PC components",
        T::LedStrip | T::Light => "Lights",
        _ => "Other",
    }
}

/// Sort order for categories in the sidebar.
pub fn category_rank(t: DeviceType) -> u8 {
    match category_name(t) {
        "Keyboards" => 0,
        "Mice" => 1,
        "Audio" => 2,
        "Lights" => 3,
        "PC components" => 4,
        _ => 5,
    }
}
