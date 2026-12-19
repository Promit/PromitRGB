//! Where each LED of a device is drawn.
//!
//! A [`LayoutSource`] turns a device into a [`DeviceLayout`]: rectangles in key units
//! (1.0 = one standard key pitch), each tied to an LED. Sources are tried in order:
//!
//! 1. [`StandardKeyboard`]: a physical full-size ANSI or ISO keyboard, matched by
//!    OpenRGB's common key names ("Key: Escape", "Key: Number Pad 7"...). Extra keys
//!    (G-keys, media keys, logo, lighting) are placed around it by name. This is what
//!    makes a keyboard look like a keyboard rather than a grid. Other zones of the device
//!    join it only when their LEDs are named as keys, media keys or a logo; the rest (an
//!    underglow, a light bar, indicators) get a captioned [`Block`] each, as in
//!    [`MatrixGrid`], with the keyboard as the first.
//! 2. [`MatrixGrid`]: any zone with a matrix map, one cell per matrix position. A device
//!    with several zones gets one captioned [`Block`] per zone, which the view shows one
//!    at a time ([`DeviceLayout::block_only`], named by [`DeviceLayout::block_names`]).
//! 3. [`LedStrip`]: everything else, a wrapped strip per zone.
//!
//! Later, user layout files (an image plus key rectangles) become another source ahead of
//! these; the views only ever see a `DeviceLayout`.

use serde::{Deserialize, Serialize};

use crate::device::Device;
use orgb_proto::{MatrixMap, ZoneType};

/// One drawn LED.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyRect {
    /// Index into the device's LED (and colour) array.
    pub led: usize,
    /// Short label to draw on the key ("Esc", "F1", "Num 7").
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl KeyRect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// Does this key overlap the rectangle (for rubber-band selection)?
    pub fn intersects(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        let (ax0, ax1) = (x0.min(x1), x0.max(x1));
        let (ay0, ay1) = (y0.min(y1), y0.max(y1));
        self.x < ax1 && self.x + self.w > ax0 && self.y < ay1 && self.y + self.h > ay0
    }
}

/// One zone of a multi-zone layout: a caption over its keys, moved as a unit when the
/// layout is wrapped to fit a width.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The zone's name, drawn in the top [`CAPTION_HEIGHT`] of the block.
    pub caption: String,
    /// The zone it shows, as an index into the controller's zones.
    pub zone: usize,
    /// The block's keys, as a range of [`DeviceLayout::keys`].
    pub keys: std::ops::Range<usize>,
    /// Bounds in key units, caption included.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Height of a block's caption, in key units.
pub const CAPTION_HEIGHT: f32 = 0.8;
/// Space between stacked blocks, in key units.
const BLOCK_GAP_Y: f32 = 0.5;

/// How a device is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceLayout {
    pub keys: Vec<KeyRect>,
    /// Captioned groups of keys (one per zone), when the device has several zones.
    pub blocks: Vec<Block>,
    /// Size of the bounding box, in key units.
    pub width: f32,
    pub height: f32,
    /// LEDs the layout doesn't place (e.g. ISO-only keys on an ANSI board). They keep
    /// their colours but aren't drawn.
    pub hidden: Vec<usize>,
    /// Which source produced it (shown in the UI, useful in bug reports).
    pub source: &'static str,
    /// An image drawn behind the keys, covering `width` × `height` (layout files only).
    pub background: Option<std::path::PathBuf>,
    /// How opaque keys are drawn, 0..1 (below 1 lets a background image show through).
    pub key_opacity: f32,
    /// The layout file this came from, if any.
    pub file: Option<std::path::PathBuf>,
}

impl Default for DeviceLayout {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            blocks: Vec::new(),
            width: 0.,
            height: 0.,
            hidden: Vec::new(),
            source: "",
            background: None,
            key_opacity: 1.,
            file: None,
        }
    }
}

impl DeviceLayout {
    /// The key at a point, topmost first (later keys are drawn on top).
    pub fn key_at(&self, x: f32, y: f32) -> Option<&KeyRect> {
        self.keys.iter().rev().find(|k| k.contains(x, y))
    }

    fn finish(mut self, source: &'static str) -> Self {
        let rects = || {
            self.keys
                .iter()
                .map(|k| (k.x, k.y))
                .chain(self.blocks.iter().map(|b| (b.x, b.y)))
        };
        let min_x = rects().map(|r| r.0).fold(f32::INFINITY, f32::min);
        let min_y = rects().map(|r| r.1).fold(f32::INFINITY, f32::min);
        if min_x.is_finite() {
            for k in &mut self.keys {
                k.x -= min_x;
                k.y -= min_y;
            }
            for b in &mut self.blocks {
                b.x -= min_x;
                b.y -= min_y;
            }
        }
        self.measure();
        self.source = source;
        self
    }

    fn measure(&mut self) {
        let keys = self.keys.iter().map(|k| (k.x + k.w, k.y + k.h));
        let blocks = self.blocks.iter().map(|b| (b.x + b.w, b.y + b.h));
        let ends: Vec<(f32, f32)> = keys.chain(blocks).collect();
        self.width = ends.iter().map(|e| e.0).fold(0., f32::max);
        self.height = ends.iter().map(|e| e.1).fold(0., f32::max);
    }

    /// Just block `index`'s keys, without its caption, as a layout of its own.
    /// Layouts without blocks (or an index past the end) are returned as they are.
    pub fn block_only(&self, index: usize) -> DeviceLayout {
        let Some(b) = self.blocks.get(index) else {
            return self.clone();
        };
        let mut out = DeviceLayout {
            keys: self.keys[b.keys.clone()].to_vec(),
            blocks: Vec::new(),
            ..self.clone()
        };
        for k in &mut out.keys {
            k.x -= b.x;
            k.y -= b.y + CAPTION_HEIGHT;
        }
        out.measure();
        out
    }

    /// Short names for the blocks: their captions without the words every caption
    /// starts with ("iCUE LINK QX RGB 1", "iCUE LINK RX RGB 1" -> "QX RGB 1", "RX RGB 1").
    pub fn block_names(&self) -> Vec<String> {
        let words: Vec<Vec<&str>> = self
            .blocks
            .iter()
            .map(|b| b.caption.split_whitespace().collect())
            .collect();
        let mut common = 0;
        if words.len() > 1 {
            // Leave at least one word of every caption.
            let shortest = words.iter().map(Vec::len).min().unwrap_or(0);
            while common + 1 < shortest && words.iter().all(|w| w[common] == words[0][common]) {
                common += 1;
            }
        }
        words.iter().map(|w| w[common..].join(" ")).collect()
    }
}

/// ANSI (US) or ISO (European) keyboard shape.
#[derive(
    schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum PhysicalLayout {
    #[default]
    Ansi,
    Iso,
}

/// Produces a layout for a device, or `None` if it doesn't apply.
pub trait LayoutSource {
    fn layout(&self, device: &Device, physical: PhysicalLayout) -> Option<DeviceLayout>;
}

/// The built-in sources, in order.
pub fn layout_for(device: &Device, physical: PhysicalLayout) -> DeviceLayout {
    layout_with(&[], device, physical)
}

/// `first` (layout files, say), then the built-in sources.
pub fn layout_with(
    first: &[&dyn LayoutSource],
    device: &Device,
    physical: PhysicalLayout,
) -> DeviceLayout {
    let builtin: [&dyn LayoutSource; 3] = [&StandardKeyboard, &MatrixGrid, &LedStrip];
    first
        .iter()
        .chain(builtin.iter())
        .find_map(|s| s.layout(device, physical))
        .unwrap_or_default()
}

/// The part of an LED name after OpenRGB's "Key: " prefix.
pub fn key_name(led_name: &str) -> &str {
    led_name.strip_prefix("Key: ").unwrap_or(led_name)
}

/// A short label for a key.
pub fn short_label(name: &str) -> String {
    let n = key_name(name);
    let s = match n {
        "Escape" => "Esc",
        "Backspace" => "⌫",
        "Caps Lock" => "Caps",
        "Left Shift" | "Right Shift" => "Shift",
        "Left Control" | "Right Control" => "Ctrl",
        "Left Alt" | "Right Alt" => "Alt",
        "Left Windows" | "Right Windows" => "Win",
        "Left Fn" | "Right Fn" | "Fn" => "Fn",
        "Print Screen" => "PrtSc",
        "Scroll Lock" => "ScrLk",
        "Pause/Break" => "Pause",
        "Insert" => "Ins",
        "Delete" => "Del",
        "Page Up" => "PgUp",
        "Page Down" => "PgDn",
        "Up Arrow" => "↑",
        "Down Arrow" => "↓",
        "Left Arrow" => "←",
        "Right Arrow" => "→",
        "Num Lock" => "Num",
        "Number Pad Enter" | "Enter" => "Enter",
        "\\ (ANSI)" | "\\ (ISO)" => "\\",
        "Media Previous" => "⏮",
        "Media Play/Pause" => "⏯",
        "Media Next" => "⏭",
        "Media Stop" => "⏹",
        "Media Mute" => "Mute",
        "Lighting" => "☀",
        other => {
            if let Some(rest) = other.strip_prefix("Number Pad ") {
                return rest.to_string();
            }
            // OpenRGB's generic "LED 12", "Zone name, LED 12" or "Zone name LED 12": the
            // number is the useful part.
            let number = other
                .strip_prefix("LED ")
                .or_else(|| other.rsplit_once(", LED ").map(|(_, n)| n))
                .or_else(|| other.rsplit_once(" LED ").map(|(_, n)| n));
            if let Some(n) = number
                && n.chars().all(|c| c.is_ascii_digit())
                && !n.is_empty()
            {
                return n.to_string();
            }
            other
        }
    };
    s.to_string()
}

// ---- standard keyboard -------------------------------------------------------------

/// `(name, x, y, w, h)` in key units.
type Place = (&'static str, f32, f32, f32, f32);

/// Keys that are the same on ANSI and ISO full-size boards.
#[rustfmt::skip]
const COMMON: &[Place] = &[
    ("Escape", 0., 0., 1., 1.),
    ("F1", 2., 0., 1., 1.), ("F2", 3., 0., 1., 1.), ("F3", 4., 0., 1., 1.), ("F4", 5., 0., 1., 1.),
    ("F5", 6.5, 0., 1., 1.), ("F6", 7.5, 0., 1., 1.), ("F7", 8.5, 0., 1., 1.), ("F8", 9.5, 0., 1., 1.),
    ("F9", 11., 0., 1., 1.), ("F10", 12., 0., 1., 1.), ("F11", 13., 0., 1., 1.), ("F12", 14., 0., 1., 1.),
    ("Print Screen", 15.25, 0., 1., 1.), ("Scroll Lock", 16.25, 0., 1., 1.), ("Pause/Break", 17.25, 0., 1., 1.),

    ("`", 0., 1.5, 1., 1.), ("1", 1., 1.5, 1., 1.), ("2", 2., 1.5, 1., 1.), ("3", 3., 1.5, 1., 1.),
    ("4", 4., 1.5, 1., 1.), ("5", 5., 1.5, 1., 1.), ("6", 6., 1.5, 1., 1.), ("7", 7., 1.5, 1., 1.),
    ("8", 8., 1.5, 1., 1.), ("9", 9., 1.5, 1., 1.), ("0", 10., 1.5, 1., 1.), ("-", 11., 1.5, 1., 1.),
    ("=", 12., 1.5, 1., 1.), ("Backspace", 13., 1.5, 2., 1.),
    ("Insert", 15.25, 1.5, 1., 1.), ("Home", 16.25, 1.5, 1., 1.), ("Page Up", 17.25, 1.5, 1., 1.),
    ("Num Lock", 18.5, 1.5, 1., 1.), ("Number Pad /", 19.5, 1.5, 1., 1.),
    ("Number Pad *", 20.5, 1.5, 1., 1.), ("Number Pad -", 21.5, 1.5, 1., 1.),

    ("Tab", 0., 2.5, 1.5, 1.), ("Q", 1.5, 2.5, 1., 1.), ("W", 2.5, 2.5, 1., 1.), ("E", 3.5, 2.5, 1., 1.),
    ("R", 4.5, 2.5, 1., 1.), ("T", 5.5, 2.5, 1., 1.), ("Y", 6.5, 2.5, 1., 1.), ("U", 7.5, 2.5, 1., 1.),
    ("I", 8.5, 2.5, 1., 1.), ("O", 9.5, 2.5, 1., 1.), ("P", 10.5, 2.5, 1., 1.), ("[", 11.5, 2.5, 1., 1.),
    ("]", 12.5, 2.5, 1., 1.),
    ("Delete", 15.25, 2.5, 1., 1.), ("End", 16.25, 2.5, 1., 1.), ("Page Down", 17.25, 2.5, 1., 1.),
    ("Number Pad 7", 18.5, 2.5, 1., 1.), ("Number Pad 8", 19.5, 2.5, 1., 1.),
    ("Number Pad 9", 20.5, 2.5, 1., 1.), ("Number Pad +", 21.5, 2.5, 1., 2.),

    ("Caps Lock", 0., 3.5, 1.75, 1.), ("A", 1.75, 3.5, 1., 1.), ("S", 2.75, 3.5, 1., 1.),
    ("D", 3.75, 3.5, 1., 1.), ("F", 4.75, 3.5, 1., 1.), ("G", 5.75, 3.5, 1., 1.), ("H", 6.75, 3.5, 1., 1.),
    ("J", 7.75, 3.5, 1., 1.), ("K", 8.75, 3.5, 1., 1.), ("L", 9.75, 3.5, 1., 1.), (";", 10.75, 3.5, 1., 1.),
    ("'", 11.75, 3.5, 1., 1.),
    ("Number Pad 4", 18.5, 3.5, 1., 1.), ("Number Pad 5", 19.5, 3.5, 1., 1.), ("Number Pad 6", 20.5, 3.5, 1., 1.),

    ("Z", 2.25, 4.5, 1., 1.), ("X", 3.25, 4.5, 1., 1.), ("C", 4.25, 4.5, 1., 1.), ("V", 5.25, 4.5, 1., 1.),
    ("B", 6.25, 4.5, 1., 1.), ("N", 7.25, 4.5, 1., 1.), ("M", 8.25, 4.5, 1., 1.), (",", 9.25, 4.5, 1., 1.),
    (".", 10.25, 4.5, 1., 1.), ("/", 11.25, 4.5, 1., 1.), ("Right Shift", 12.25, 4.5, 2.75, 1.),
    ("Up Arrow", 16.25, 4.5, 1., 1.),
    ("Number Pad 1", 18.5, 4.5, 1., 1.), ("Number Pad 2", 19.5, 4.5, 1., 1.),
    ("Number Pad 3", 20.5, 4.5, 1., 1.), ("Number Pad Enter", 21.5, 4.5, 1., 2.),

    ("Left Control", 0., 5.5, 1.25, 1.), ("Left Windows", 1.25, 5.5, 1.25, 1.), ("Left Alt", 2.5, 5.5, 1.25, 1.),
    ("Space", 3.75, 5.5, 6.25, 1.), ("Right Alt", 10., 5.5, 1.25, 1.), ("Right Windows", 11.25, 5.5, 1.25, 1.),
    ("Right Fn", 11.25, 5.5, 1.25, 1.), ("Menu", 12.5, 5.5, 1.25, 1.), ("Right Control", 13.75, 5.5, 1.25, 1.),
    ("Left Arrow", 15.25, 5.5, 1., 1.), ("Down Arrow", 16.25, 5.5, 1., 1.), ("Right Arrow", 17.25, 5.5, 1., 1.),
    ("Number Pad 0", 18.5, 5.5, 2., 1.), ("Number Pad .", 20.5, 5.5, 1., 1.),
];

#[rustfmt::skip]
const ANSI: &[Place] = &[
    ("\\ (ANSI)", 13.5, 2.5, 1.5, 1.),
    ("Enter", 12.75, 3.5, 2.25, 1.),
    ("Left Shift", 0., 4.5, 2.25, 1.),
];

#[rustfmt::skip]
const ISO: &[Place] = &[
    ("Enter", 13.75, 2.5, 1.25, 2.),
    ("#", 12.75, 3.5, 1., 1.),
    ("Left Shift", 0., 4.5, 1.25, 1.),
    ("\\ (ISO)", 1.25, 4.5, 1., 1.),
];

/// Keys that exist only on the other shape (hidden rather than drawn).
const ANSI_ONLY: &[&str] = &["\\ (ANSI)"];
const ISO_ONLY: &[&str] = &["#", "\\ (ISO)"];

/// Width of the G-key column (G-keys sit left of Escape and the main block).
const MACRO_COLUMN: f32 = 1.25;

/// A physical full-size keyboard, for devices whose LEDs are mostly standard key names.
#[derive(Debug, Clone, Copy)]
pub struct StandardKeyboard;

impl StandardKeyboard {
    fn place(name: &str, physical: PhysicalLayout) -> Option<Place> {
        let shape = match physical {
            PhysicalLayout::Ansi => ANSI,
            PhysicalLayout::Iso => ISO,
        };
        COMMON.iter().chain(shape).find(|p| p.0 == name).copied()
    }
}

impl StandardKeyboard {
    /// Is this (or one of its zones) mostly a standard keyboard, by its LEDs' key names?
    pub fn applies(device: &Device) -> bool {
        Self::key_zone(device).is_some()
    }

    /// Is `name` (without "Key: ") a key of either standard shape?
    fn is_standard_key(name: &str) -> bool {
        Self::place(name, PhysicalLayout::Ansi).is_some()
            || Self::place(name, PhysicalLayout::Iso).is_some()
    }

    /// The zone that is the keyboard: the one with the most standard key names, if at
    /// least 40 and at least half of its named LEDs are keys (OpenRGB names the empty
    /// spots of a keyboard's grid ""). `Some(None)` for a device without zones, judged
    /// as a whole.
    fn key_zone(device: &Device) -> Option<Option<usize>> {
        let c = &device.controller;
        let judge = |range: std::ops::Range<usize>| {
            let leds = c.leds.get(range).unwrap_or_default();
            let known = leds
                .iter()
                .filter(|l| Self::is_standard_key(key_name(&l.name)))
                .count();
            let named = leds.iter().filter(|l| !l.name.is_empty()).count();
            (known >= 40 && known * 2 >= named).then_some(known)
        };
        if c.zones.is_empty() {
            return judge(0..c.leds.len()).map(|_| None);
        }
        let starts = c.zone_start_indices();
        (0..c.zones.len())
            .filter_map(|zi| {
                let start = starts[zi];
                judge(start..start + c.zones[zi].leds_count as usize).map(|known| (known, zi))
            })
            // The first zone wins a tie.
            .max_by_key(|&(known, zi)| (known, std::cmp::Reverse(zi)))
            .map(|(_, zi)| Some(zi))
    }

    /// Is a zone other than the keyboard part of the keyboard's face, drawn around it?
    /// Only when it has keys or lights the board places by name (media keys, G-keys, a
    /// logo). Any other zone (an underglow, a light bar, indicators), whatever its size,
    /// is a zone of its own, with its own tab.
    fn on_board(device: &Device, zone: usize, start: usize) -> bool {
        let c = &device.controller;
        let count = c.zones[zone].leds_count as usize;
        let leds = c.leds.get(start..start + count).unwrap_or_default();
        leds.iter().any(|l| {
            let n = key_name(&l.name);
            Self::is_standard_key(n)
                || is_macro_key(n).is_some()
                || n.starts_with("Media")
                || n.eq_ignore_ascii_case("Logo")
        })
    }
}

/// The usual parts of a standard keyboard, by OpenRGB's key names: each with the LEDs
/// of `device` in it, leaving out keys of the other shape and parts the device lacks.
/// Empty for devices that aren't mostly a standard keyboard.
pub fn key_groups(device: &Device, physical: PhysicalLayout) -> Vec<(String, Vec<usize>)> {
    if !StandardKeyboard::applies(device) {
        return Vec::new();
    }
    let other_shape_only = match physical {
        PhysicalLayout::Ansi => ISO_ONLY,
        PhysicalLayout::Iso => ANSI_ONLY,
    };
    let leds = &device.controller.leds;
    KEY_GROUPS
        .iter()
        .map(|&group| {
            let members: Vec<usize> = leds
                .iter()
                .enumerate()
                .filter(|(_, l)| {
                    let n = key_name(&l.name);
                    !other_shape_only.contains(&n) && in_key_group(group, n, physical)
                })
                .map(|(i, _)| i)
                .collect();
            (group.to_string(), members)
        })
        .filter(|(_, m)| !m.is_empty())
        .collect()
}

/// The parts [`key_groups`] offers, in order.
const KEY_GROUPS: &[&str] = &[
    "Main keys",
    "Letters",
    "Number row",
    "Function keys",
    "Modifiers",
    "Navigation",
    "Arrows",
    "Number pad",
    "Media",
    "Macro keys",
];

/// Is the key named `n` (without "Key: ") in `group`?
fn in_key_group(group: &str, n: &str, physical: PhysicalLayout) -> bool {
    let single = |test: fn(char) -> bool| {
        let mut c = n.chars();
        c.next().is_some_and(test) && c.next().is_none()
    };
    match group {
        // The block from the number row down, left of the navigation keys.
        "Main keys" => {
            StandardKeyboard::place(n, physical).is_some_and(|(_, x, y, _, _)| x < 15. && y >= 1.5)
        }
        "Letters" => single(|c| c.is_ascii_uppercase()),
        "Number row" => matches!(n, "`" | "-" | "=") || single(|c| c.is_ascii_digit()),
        "Function keys" => n
            .strip_prefix('F')
            .is_some_and(|f| f.parse::<u32>().is_ok()),
        "Modifiers" => {
            let side = n
                .strip_prefix("Left ")
                .or_else(|| n.strip_prefix("Right "))
                .unwrap_or(n);
            matches!(
                side,
                "Control" | "Shift" | "Alt" | "Windows" | "Fn" | "Menu"
            )
        }
        "Navigation" => matches!(
            n,
            "Print Screen"
                | "Scroll Lock"
                | "Pause/Break"
                | "Insert"
                | "Home"
                | "Page Up"
                | "Delete"
                | "End"
                | "Page Down"
        ),
        "Arrows" => n.ends_with(" Arrow"),
        "Number pad" => n == "Num Lock" || n.starts_with("Number Pad "),
        "Media" => n.starts_with("Media "),
        "Macro keys" => is_macro_key(n).is_some(),
        _ => false,
    }
}

impl LayoutSource for StandardKeyboard {
    fn layout(&self, device: &Device, physical: PhysicalLayout) -> Option<DeviceLayout> {
        let c = &device.controller;
        let leds = &c.leds;
        // Only for things that are (or have a zone that is) mostly a standard keyboard.
        let key_zone = Self::key_zone(device)?;
        // The LEDs drawn as the keyboard, and the zones shown on their own.
        let mut board: Vec<usize> = Vec::new();
        let mut own_zones: Vec<usize> = Vec::new();
        match key_zone {
            None => board.extend(0..leds.len()),
            Some(kz) => {
                let starts = c.zone_start_indices();
                for (zi, z) in c.zones.iter().enumerate() {
                    let start = starts[zi];
                    let range = start..(start + z.leds_count as usize).min(leds.len());
                    if zi == kz || (z.leds_count > 0 && Self::on_board(device, zi, start)) {
                        board.extend(range);
                    } else if z.leds_count > 0 || c.zone_resizable(zi) {
                        own_zones.push(zi);
                    }
                }
            }
        }
        let other_shape_only = match physical {
            PhysicalLayout::Ansi => ISO_ONLY,
            PhysicalLayout::Iso => ANSI_ONLY,
        };
        let has_macro_keys = board
            .iter()
            .any(|&i| is_macro_key(key_name(&leds[i].name)).is_some());
        let dx = if has_macro_keys { MACRO_COLUMN } else { 0. };

        let mut out = DeviceLayout::default();
        let mut extras: Vec<usize> = Vec::new();
        for &i in &board {
            let led = &leds[i];
            let name = key_name(&led.name);
            // Keys of the other shape, and the empty spots of the keyboard's grid.
            if other_shape_only.contains(&name) || name.is_empty() {
                out.hidden.push(i);
            } else if let Some((_, x, y, w, h)) = Self::place(name, physical) {
                out.keys.push(KeyRect {
                    led: i,
                    label: short_label(&led.name),
                    x: x + dx,
                    y,
                    w,
                    h,
                });
            } else if let Some(n) = is_macro_key(name) {
                // G1 lines up with the number row, then one per row down.
                let y = 1.5 + (n.saturating_sub(1)) as f32;
                out.keys.push(KeyRect {
                    led: i,
                    label: name.to_string(),
                    x: 0.,
                    y,
                    w: 1.,
                    h: 1.,
                });
            } else {
                extras.push(i);
            }
        }
        place_extras(&mut out, device, &extras, dx);
        let out = out.finish("standard keyboard");
        let Some(kz) = key_zone.filter(|_| !own_zones.is_empty()) else {
            return Some(out);
        };
        // The keyboard is the first block, the other zones follow as in [`MatrixGrid`].
        let mut all = DeviceLayout {
            hidden: out.hidden,
            ..DeviceLayout::default()
        };
        all.keys = out
            .keys
            .into_iter()
            .map(|k| KeyRect {
                y: k.y + CAPTION_HEIGHT,
                ..k
            })
            .collect();
        all.blocks.push(Block {
            caption: c.zones[kz].name.clone(),
            zone: kz,
            keys: 0..all.keys.len(),
            x: 0.,
            y: 0.,
            w: out.width,
            h: out.height + CAPTION_HEIGHT,
        });
        let starts = c.zone_start_indices();
        let mut y0 = out.height + CAPTION_HEIGHT + BLOCK_GAP_Y;
        for zi in own_zones {
            y0 = zone_block(&mut all, device, zi, starts[zi], y0, true);
        }
        Some(all.finish("standard keyboard"))
    }
}

/// `Some(n)` for macro keys named G1, G2...
fn is_macro_key(name: &str) -> Option<u32> {
    name.strip_prefix('G').and_then(|n| n.parse().ok())
}

/// Places keys the standard table doesn't know: media keys above the number pad, the
/// logo top left, other indicators top right of the function row, the rest in a row
/// underneath.
fn place_extras(out: &mut DeviceLayout, device: &Device, extras: &[usize], dx: f32) {
    let leds = &device.controller.leds;
    let top = -1.25;
    let mut media_x = 18.5 + dx;
    let mut top_right_x = 15.25 + dx;
    let mut bottom_x = 0.;
    for &i in extras {
        let name = key_name(&leds[i].name);
        let label = short_label(&leds[i].name);
        let rect = if name.starts_with("Media") {
            let r = (media_x, top);
            media_x += 1.;
            r
        } else if name.eq_ignore_ascii_case("Logo") {
            (0., top)
        } else if top_right_x < 18.5 + dx {
            let r = (top_right_x, top);
            top_right_x += 1.;
            r
        } else {
            let r = (bottom_x, 7.);
            bottom_x += 1.;
            r
        };
        out.keys.push(KeyRect {
            led: i,
            label,
            x: rect.0,
            y: rect.1,
            w: 1.,
            h: 1.,
        });
    }
}

// ---- generic fallbacks ----------------------------------------------------------------

/// One cell per matrix map position, zones stacked vertically; zones without a map are
/// strips wrapped at [`STRIP_WRAP`]. With more than one zone, each zone is a block
/// captioned with its name.
#[derive(Debug, Clone, Copy)]
pub struct MatrixGrid;

impl LayoutSource for MatrixGrid {
    fn layout(&self, device: &Device, _: PhysicalLayout) -> Option<DeviceLayout> {
        let c = &device.controller;
        if !c
            .zones
            .iter()
            .any(|z| z.kind == ZoneType::Matrix && z.matrix_map.is_some())
        {
            return None;
        }
        let starts = c.zone_start_indices();
        let shown = (0..c.zones.len())
            .filter(|&zi| c.zones[zi].leds_count > 0 || c.zone_resizable(zi))
            .count();
        let captioned = shown > 1;
        let mut out = DeviceLayout::default();
        let mut y0 = 0.;
        for (zi, z) in c.zones.iter().enumerate() {
            // As in [`LedStrip`]: empty zones only when they can be sized.
            if z.leds_count == 0 && !c.zone_resizable(zi) {
                continue;
            }
            y0 = zone_block(&mut out, device, zi, starts[zi], y0, captioned);
        }
        Some(out.finish("matrix map"))
    }
}

/// Zone `zi` (its LEDs from `start`) at `y0`: a grid when it has a matrix map, else a
/// wrapped strip, under a caption and as a [`Block`] when `captioned`. Returns where the
/// next zone goes.
fn zone_block(
    out: &mut DeviceLayout,
    device: &Device,
    zi: usize,
    start: usize,
    y0: f32,
    captioned: bool,
) -> f32 {
    let z = &device.controller.zones[zi];
    let caption = if captioned { CAPTION_HEIGHT } else { 0. };
    let first = out.keys.len();
    let (w, h) = match &z.matrix_map {
        Some(m) if z.kind == ZoneType::Matrix => {
            grid(out, device, m, start, y0 + caption);
            (m.width as f32, m.height as f32)
        }
        _ => wrapped_strip(out, device, start, z.leds_count as usize, y0 + caption),
    };
    if captioned {
        out.blocks.push(Block {
            caption: z.name.clone(),
            zone: zi,
            keys: first..out.keys.len(),
            x: 0.,
            y: y0,
            w,
            h: h + caption,
        });
    }
    y0 + h + caption + BLOCK_GAP_Y
}

fn grid(out: &mut DeviceLayout, device: &Device, m: &MatrixMap, start: usize, y0: f32) {
    let leds = &device.controller.leds;
    for r in 0..m.height {
        for col in 0..m.width {
            if let Some(v) = m.get(col, r) {
                let i = start + v as usize;
                if i < leds.len() {
                    out.keys.push(KeyRect {
                        led: i,
                        label: short_label(&leds[i].name),
                        x: col as f32,
                        y: y0 + r as f32,
                        w: 1.,
                        h: 1.,
                    });
                }
            }
        }
    }
}

/// LEDs in a row before a strip wraps onto the next.
pub const STRIP_WRAP: usize = 20;
/// Width of a light drawn with its name (a zone of one LED).
const NAMED_LIGHT_WIDTH: f32 = 3.;
const NAMED_LIGHT_GAP: f32 = 0.25;

/// Everything without a matrix map. Each zone is a strip wrapped at [`STRIP_WRAP`] LEDs,
/// captioned with its name when there are several (so the page shows one zone at a
/// time); zones with no LEDs are left out unless they can be resized. A device whose zones are all single lights (a
/// graphics card's logos) is one row of lights, each named.
#[derive(Debug, Clone, Copy)]
pub struct LedStrip;

impl LayoutSource for LedStrip {
    fn layout(&self, device: &Device, _: PhysicalLayout) -> Option<DeviceLayout> {
        let c = &device.controller;
        let starts = c.zone_start_indices();
        let mut out = DeviceLayout::default();
        if c.zones.is_empty() {
            wrapped_strip(&mut out, device, 0, c.leds.len(), 0.);
            return Some(out.finish("LED strip"));
        }
        // Empty zones are left out, unless they can be sized (so they can grow again).
        let zones: Vec<usize> = (0..c.zones.len())
            .filter(|&zi| c.zones[zi].leds_count > 0 || c.zone_resizable(zi))
            .collect();
        if zones.iter().all(|&zi| c.zones[zi].leds_count == 1) {
            let mut x = 0.;
            for &zi in &zones {
                let led = starts[zi];
                if led < c.leds.len() {
                    out.keys.push(KeyRect {
                        led,
                        label: c.zones[zi].name.clone(),
                        x,
                        y: 0.,
                        w: NAMED_LIGHT_WIDTH,
                        h: 1.,
                    });
                    x += NAMED_LIGHT_WIDTH + NAMED_LIGHT_GAP;
                }
            }
            return Some(out.finish("LED strip"));
        }
        let captioned = zones.len() > 1;
        let caption = if captioned { CAPTION_HEIGHT } else { 0. };
        let mut y0 = 0.;
        for &zi in &zones {
            let z = &c.zones[zi];
            let first = out.keys.len();
            let (w, h) = wrapped_strip(
                &mut out,
                device,
                starts[zi],
                z.leds_count as usize,
                y0 + caption,
            );
            if captioned {
                out.blocks.push(Block {
                    caption: z.name.clone(),
                    zone: zi,
                    keys: first..out.keys.len(),
                    x: 0.,
                    y: y0,
                    w,
                    h: h + caption,
                });
            }
            y0 += h + caption + BLOCK_GAP_Y;
        }
        Some(out.finish("LED strip"))
    }
}

/// `count` LEDs from `start` in rows of [`STRIP_WRAP`], from `y`. Returns the size used.
fn wrapped_strip(
    out: &mut DeviceLayout,
    device: &Device,
    start: usize,
    count: usize,
    y: f32,
) -> (f32, f32) {
    let leds = &device.controller.leds;
    let count = count.min(leds.len().saturating_sub(start));
    for k in 0..count {
        out.keys.push(KeyRect {
            led: start + k,
            label: String::new(),
            x: (k % STRIP_WRAP) as f32,
            y: y + (k / STRIP_WRAP) as f32,
            w: 1.,
            h: 1.,
        });
    }
    (
        count.min(STRIP_WRAP) as f32,
        count.div_ceil(STRIP_WRAP) as f32,
    )
}
