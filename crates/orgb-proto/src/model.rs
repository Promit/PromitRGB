//! The device description: controllers, modes, zones, segments, matrix maps and LEDs,
//! with their protocol 6 wire layout (SDK doc "Device Data" and the blocks it contains).

use crate::Error;
use crate::flags::{ControllerFlags, ModeFlags, SegmentFlags, ZoneFlags};
use crate::wire::{Reader, Writer};

/// One LED colour. On the wire it's a `u32` in `0x00BBGGRR` form, so the bytes are
/// red, green, blue, then an unused byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schemars",
    schemars(description = "An RGB colour, each channel 0-255.")
)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// From the protocol's `0x00BBGGRR` value. The top byte is ignored.
    pub const fn from_wire(v: u32) -> Self {
        Self::rgb(v as u8, (v >> 8) as u8, (v >> 16) as u8)
    }

    pub const fn to_wire(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16
    }

    /// `#RRGGBB`.
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Parses `#RRGGBB` or `RRGGBB`.
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#').unwrap_or(s);
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Self::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self::from_wire(r.u32()?))
    }

    pub(crate) fn write(self, w: &mut Writer) {
        w.u32(self.to_wire());
    }
}

pub(crate) fn read_colors(r: &mut Reader<'_>) -> Result<Vec<Color>, Error> {
    let n = r.u16()? as usize;
    (0..n).map(|_| Color::read(r)).collect()
}

pub(crate) fn write_colors(w: &mut Writer, colors: &[Color]) {
    w.count16(colors.len());
    for c in colors {
        c.write(w);
    }
}

macro_rules! wire_enum {
    (
        $(#[$meta:meta])*
        $name:ident : $repr:ty, default $def:ident { $( $variant:ident = $value:literal ),* $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        #[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
        pub enum $name {
            $( $variant, )*
            /// A value newer than this crate. Kept so it round-trips.
            Other($repr),
        }

        impl $name {
            pub fn from_wire(v: $repr) -> Self {
                match v {
                    $( $value => Self::$variant, )*
                    other => Self::Other(other),
                }
            }

            pub fn to_wire(self) -> $repr {
                match self {
                    $( Self::$variant => $value, )*
                    Self::Other(v) => v,
                }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$def
            }
        }
    };
}

wire_enum! {
    /// RGBController device type.
    DeviceType: i32, default Unknown {
        Motherboard = 0,
        Dram = 1,
        Gpu = 2,
        Cooler = 3,
        LedStrip = 4,
        Keyboard = 5,
        Mouse = 6,
        Mousemat = 7,
        Headset = 8,
        HeadsetStand = 9,
        Gamepad = 10,
        Light = 11,
        Speaker = 12,
        Virtual = 13,
        Storage = 14,
        Case = 15,
        Microphone = 16,
        Accessory = 17,
        Keypad = 18,
        Laptop = 19,
        Monitor = 20,
        Unknown = 21,
    }
}

wire_enum! {
    /// Physical layout of a zone or segment.
    ZoneType: i32, default Single {
        Single = 0,
        Linear = 1,
        Matrix = 2,
        LinearLoop = 3,
        MatrixLoopX = 4,
        MatrixLoopY = 5,
        Segmented = 6,
    }
}

wire_enum! {
    /// A mode's effect direction.
    Direction: u32, default Left {
        Left = 0,
        Right = 1,
        Up = 2,
        Down = 3,
        Horizontal = 4,
        Vertical = 5,
    }
}

wire_enum! {
    /// How a mode takes its colours.
    ColorMode: u32, default None {
        None = 0,
        PerLed = 1,
        ModeSpecific = 2,
        Random = 3,
    }
}

wire_enum! {
    /// Why the server sent `RGBCONTROLLER_SIGNALUPDATE`.
    UpdateReason: u32, default UpdateLeds {
        UpdateLeds = 0,
        UpdateMode = 1,
        SaveMode = 2,
        ConfigureZone = 3,
        ClearSegments = 4,
        AddSegment = 5,
        Hidden = 6,
        Unhidden = 7,
        SetDeviceSpecificConfiguration = 8,
        SetDeviceSpecificZoneConfiguration = 9,
        ConfigureDevice = 10,
    }
}

/// A lighting mode (hardware effect), device-wide or per zone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mode {
    pub name: String,
    pub flags: ModeFlags,
    pub speed_min: u32,
    pub speed_max: u32,
    pub brightness_min: u32,
    pub brightness_max: u32,
    pub colors_min: u32,
    pub colors_max: u32,
    pub speed: u32,
    pub brightness: u32,
    pub direction: Direction,
    pub color_mode: ColorMode,
    pub colors: Vec<Color>,
}

impl Mode {
    pub fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            name: r.string16()?,
            flags: ModeFlags::from_bits_retain(r.u32()?),
            speed_min: r.u32()?,
            speed_max: r.u32()?,
            brightness_min: r.u32()?,
            brightness_max: r.u32()?,
            colors_min: r.u32()?,
            colors_max: r.u32()?,
            speed: r.u32()?,
            brightness: r.u32()?,
            direction: Direction::from_wire(r.u32()?),
            color_mode: ColorMode::from_wire(r.u32()?),
            colors: read_colors(r)?,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.string16(&self.name);
        w.u32(self.flags.bits());
        w.u32(self.speed_min);
        w.u32(self.speed_max);
        w.u32(self.brightness_min);
        w.u32(self.brightness_max);
        w.u32(self.colors_min);
        w.u32(self.colors_max);
        w.u32(self.speed);
        w.u32(self.brightness);
        w.u32(self.direction.to_wire());
        w.u32(self.color_mode.to_wire());
        write_colors(w, &self.colors);
    }
}

/// Positions of LEDs in a 2D grid. Each cell holds an LED index within the zone, or
/// [`MatrixMap::EMPTY`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MatrixMap {
    pub height: u32,
    pub width: u32,
    /// Row-major, `height * width` cells.
    pub cells: Vec<u32>,
}

impl MatrixMap {
    /// A cell with no LED.
    pub const EMPTY: u32 = 0xFFFF_FFFF;

    /// The LED index at (`x`, `y`), if that cell has one.
    pub fn get(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let v = self.cells[(y * self.width + x) as usize];
        (v != Self::EMPTY).then_some(v)
    }

    /// Reads the optional map: a `u16` byte length (0 when there is no map), then
    /// height, width and the cells.
    fn read_optional(r: &mut Reader<'_>) -> Result<Option<Self>, Error> {
        let len = r.u16()? as usize;
        if len == 0 {
            return Ok(None);
        }
        let at = r.position();
        let block = r.take(len)?;
        let mut b = Reader::new(block);
        let height = b.u32()?;
        let width = b.u32()?;
        let n = (height as usize)
            .checked_mul(width as usize)
            .ok_or(Error::Invalid {
                at,
                what: "matrix map size overflows",
            })?;
        if b.remaining() != n * 4 {
            return Err(Error::Invalid {
                at,
                what: "matrix map length doesn't match height * width",
            });
        }
        let cells = (0..n).map(|_| b.u32()).collect::<Result<_, _>>()?;
        Ok(Some(Self {
            height,
            width,
            cells,
        }))
    }

    fn write_optional(map: Option<&Self>, w: &mut Writer) {
        match map {
            None => w.u16(0),
            Some(m) => {
                assert_eq!(
                    m.cells.len(),
                    (m.height * m.width) as usize,
                    "matrix map cell count"
                );
                let len = 8 + 4 * m.cells.len();
                assert!(
                    len <= u16::MAX as usize,
                    "matrix map too large for a u16 length"
                );
                w.u16(len as u16);
                w.u32(m.height);
                w.u32(m.width);
                for &c in &m.cells {
                    w.u32(c);
                }
            }
        }
    }
}

/// A logical part of a zone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Segment {
    pub name: String,
    pub kind: ZoneType,
    pub start_idx: u32,
    pub leds_count: u32,
    pub matrix_map: Option<MatrixMap>,
    pub flags: SegmentFlags,
}

impl Segment {
    pub fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            name: r.string16()?,
            kind: ZoneType::from_wire(r.i32()?),
            start_idx: r.u32()?,
            leds_count: r.u32()?,
            matrix_map: MatrixMap::read_optional(r)?,
            flags: SegmentFlags::from_bits_retain(r.u32()?),
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.string16(&self.name);
        w.i32(self.kind.to_wire());
        w.u32(self.start_idx);
        w.u32(self.leds_count);
        MatrixMap::write_optional(self.matrix_map.as_ref(), w);
        w.u32(self.flags.bits());
    }
}

/// A group of contiguous LEDs on a controller.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Zone {
    pub name: String,
    pub kind: ZoneType,
    pub leds_min: u32,
    pub leds_max: u32,
    pub leds_count: u32,
    pub matrix_map: Option<MatrixMap>,
    pub segments: Vec<Segment>,
    pub flags: ZoneFlags,
    /// Index into `modes`, or -1 when the zone follows the device-level mode.
    pub active_mode: i32,
    /// Zone-specific modes. Empty when the zone has no per-zone mode control.
    pub modes: Vec<Mode>,
    pub display_name: String,
}

impl Zone {
    pub fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let name = r.string16()?;
        let kind = ZoneType::from_wire(r.i32()?);
        let leds_min = r.u32()?;
        let leds_max = r.u32()?;
        let leds_count = r.u32()?;
        let matrix_map = MatrixMap::read_optional(r)?;
        let n_segments = r.u16()? as usize;
        let segments = (0..n_segments)
            .map(|_| Segment::read(r))
            .collect::<Result<_, _>>()?;
        let flags = ZoneFlags::from_bits_retain(r.u32()?);
        let active_mode = r.i32()?;
        let n_modes = r.u16()? as usize;
        let modes = (0..n_modes)
            .map(|_| Mode::read(r))
            .collect::<Result<_, _>>()?;
        let display_name = r.string16()?;
        Ok(Self {
            name,
            kind,
            leds_min,
            leds_max,
            leds_count,
            matrix_map,
            segments,
            flags,
            active_mode,
            modes,
            display_name,
        })
    }

    pub fn write(&self, w: &mut Writer) {
        w.string16(&self.name);
        w.i32(self.kind.to_wire());
        w.u32(self.leds_min);
        w.u32(self.leds_max);
        w.u32(self.leds_count);
        MatrixMap::write_optional(self.matrix_map.as_ref(), w);
        w.count16(self.segments.len());
        for s in &self.segments {
            s.write(w);
        }
        w.u32(self.flags.bits());
        w.i32(self.active_mode);
        w.count16(self.modes.len());
        for m in &self.modes {
            m.write(w);
        }
        w.string16(&self.display_name);
    }

    /// The name to show: the display name when set, else the base name.
    pub fn shown_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }
}

/// One LED. In protocol 6 an LED is just its name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Led {
    pub name: String,
}

/// A whole RGBController: one device as the server describes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Controller {
    pub device_type: DeviceType,
    pub name: String,
    pub vendor: String,
    pub description: String,
    pub version: String,
    pub serial: String,
    pub location: String,
    pub active_mode: i32,
    pub modes: Vec<Mode>,
    pub zones: Vec<Zone>,
    pub leds: Vec<Led>,
    pub colors: Vec<Color>,
    /// Alternative (localised) LED names. Empty, or one entry per LED where empty strings
    /// mean "use the base name".
    pub led_display_names: Vec<String>,
    pub flags: ControllerFlags,
    pub display_name: String,
    /// Device-specific configuration, a JSON string (may be empty).
    pub configuration: String,
}

impl Controller {
    /// Reads a Device Data block (without the leading `data_size`).
    pub fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let device_type = DeviceType::from_wire(r.i32()?);
        let name = r.string16()?;
        let vendor = r.string16()?;
        let description = r.string16()?;
        let version = r.string16()?;
        let serial = r.string16()?;
        let location = r.string16()?;
        let n_modes = r.u16()? as usize;
        let active_mode = r.i32()?;
        let modes = (0..n_modes)
            .map(|_| Mode::read(r))
            .collect::<Result<_, _>>()?;
        let n_zones = r.u16()? as usize;
        let zones = (0..n_zones)
            .map(|_| Zone::read(r))
            .collect::<Result<_, _>>()?;
        let n_leds = r.u16()? as usize;
        let leds = (0..n_leds)
            .map(|_| {
                Ok(Led {
                    name: r.string16()?,
                })
            })
            .collect::<Result<_, Error>>()?;
        let colors = read_colors(r)?;
        let n_names = r.u16()? as usize;
        let led_display_names = (0..n_names)
            .map(|_| r.string16())
            .collect::<Result<_, _>>()?;
        let flags = ControllerFlags::from_bits_retain(r.u32()?);
        let display_name = r.string16()?;
        let configuration = r.string32()?;
        Ok(Self {
            device_type,
            name,
            vendor,
            description,
            version,
            serial,
            location,
            active_mode,
            modes,
            zones,
            leds,
            colors,
            led_display_names,
            flags,
            display_name,
            configuration,
        })
    }

    /// Writes a Device Data block (without the leading `data_size`).
    pub fn write(&self, w: &mut Writer) {
        w.i32(self.device_type.to_wire());
        w.string16(&self.name);
        w.string16(&self.vendor);
        w.string16(&self.description);
        w.string16(&self.version);
        w.string16(&self.serial);
        w.string16(&self.location);
        w.count16(self.modes.len());
        w.i32(self.active_mode);
        for m in &self.modes {
            m.write(w);
        }
        w.count16(self.zones.len());
        for z in &self.zones {
            z.write(w);
        }
        w.count16(self.leds.len());
        for l in &self.leds {
            w.string16(&l.name);
        }
        write_colors(w, &self.colors);
        w.count16(self.led_display_names.len());
        for n in &self.led_display_names {
            w.string16(n);
        }
        w.u32(self.flags.bits());
        w.string16(&self.display_name);
        w.string32(&self.configuration);
    }

    /// The name to show: the display name when set, else the base name.
    pub fn shown_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }

    /// Whether the user may set how many LEDs zone `zone` has (a header with a strip of
    /// any length on it). Sizes must be within its `leds_min..=leds_max`.
    pub fn zone_resizable(&self, zone: usize) -> bool {
        self.zones.get(zone).is_some_and(|z| {
            z.flags.intersects(
                ZoneFlags::MANUALLY_CONFIGURABLE_SIZE
                    | ZoneFlags::MANUALLY_CONFIGURABLE_SIZE_EFFECTS_ONLY,
            )
        })
    }

    /// Gives zone `zone` `size` LEDs, as a server does on a resize: LEDs are added
    /// (black, named "<zone>, LED n") or removed at the zone's end, and the zone is
    /// marked as sized by the user. Does nothing to a zone that isn't resizable or for a
    /// size outside its limits; returns whether it changed.
    pub fn resize_zone(&mut self, zone: usize, size: u32) -> bool {
        if !self.zone_resizable(zone) {
            return false;
        }
        let z = &self.zones[zone];
        if size < z.leds_min || size > z.leds_max {
            return false;
        }
        let start = self.zone_start_indices()[zone];
        let old = z.leds_count as usize;
        let new = size as usize;
        let end = (start + old).min(self.leds.len());
        let name = z.name.clone();
        if new < old {
            self.leds.drain((start + new).min(end)..end);
            let cend = (start + old).min(self.colors.len());
            self.colors.drain((start + new).min(cend)..cend);
            if !self.led_display_names.is_empty() {
                let nend = (start + old).min(self.led_display_names.len());
                self.led_display_names.drain((start + new).min(nend)..nend);
            }
        } else {
            let at = end;
            let added: Vec<Led> = (old..new)
                .map(|k| Led {
                    name: format!("{name}, LED {}", k + 1),
                })
                .collect();
            self.leds.splice(at..at, added);
            let cat = (start + old).min(self.colors.len());
            self.colors
                .splice(cat..cat, std::iter::repeat_n(Color::default(), new - old));
            if !self.led_display_names.is_empty() {
                let nat = (start + old).min(self.led_display_names.len());
                self.led_display_names
                    .splice(nat..nat, std::iter::repeat_n(String::new(), new - old));
            }
        }
        let z = &mut self.zones[zone];
        z.leds_count = size;
        z.flags |= ZoneFlags::MANUALLY_CONFIGURED_SIZE;
        true
    }

    /// Index of the first LED of each zone in `leds` and `colors`. Zones are contiguous
    /// and in order, so this is a running sum of `leds_count`.
    pub fn zone_start_indices(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.zones.len());
        let mut at = 0usize;
        for z in &self.zones {
            out.push(at);
            at += z.leds_count as usize;
        }
        out
    }

    /// The index of the mode named `name` (case-insensitive), e.g. "Direct".
    pub fn find_mode(&self, name: &str) -> Option<usize> {
        self.modes
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(name))
    }
}
