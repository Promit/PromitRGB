//! What a device mode lets the user change, read from OpenRGB's mode flags.

use orgb_proto::{ColorMode, Direction, Mode, ModeFlags};

/// The controls a mode offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeControls {
    /// Per-LED colours: PromitRGB's own editor applies.
    pub per_led: bool,
    /// `Some((min, max))` when the mode has a speed. OpenRGB's min can be larger than its
    /// max (slower is a bigger number on some devices); [`speed_fraction`] hides that.
    pub speed: Option<(u32, u32)>,
    pub brightness: Option<(u32, u32)>,
    pub directions: Vec<Direction>,
    /// `Some((min, max))` colour count for modes with their own colours.
    pub mode_colors: Option<(u32, u32)>,
    pub random: bool,
}

impl ModeControls {
    pub fn of(mode: &Mode) -> Self {
        let f = mode.flags;
        let mut directions = Vec::new();
        if f.contains(ModeFlags::HAS_DIRECTION_LR) {
            directions.extend([Direction::Left, Direction::Right]);
        }
        if f.contains(ModeFlags::HAS_DIRECTION_UD) {
            directions.extend([Direction::Up, Direction::Down]);
        }
        if f.contains(ModeFlags::HAS_DIRECTION_HV) {
            directions.extend([Direction::Horizontal, Direction::Vertical]);
        }
        Self {
            per_led: f.contains(ModeFlags::HAS_PER_LED_COLOR)
                || mode.color_mode == ColorMode::PerLed,
            speed: f
                .contains(ModeFlags::HAS_SPEED)
                .then_some((mode.speed_min, mode.speed_max)),
            brightness: (f.contains(ModeFlags::HAS_BRIGHTNESS)
                && mode.brightness_min != mode.brightness_max)
                .then_some((mode.brightness_min, mode.brightness_max)),
            directions,
            mode_colors: f
                .contains(ModeFlags::HAS_MODE_SPECIFIC_COLOR)
                .then_some((mode.colors_min, mode.colors_max)),
            random: f.contains(ModeFlags::HAS_RANDOM_COLOR),
        }
    }

    /// Nothing to adjust (e.g. "Off").
    pub fn is_empty(&self) -> bool {
        !self.per_led
            && self.speed.is_none()
            && self.brightness.is_none()
            && self.directions.is_empty()
            && self.mode_colors.is_none()
            && !self.random
    }
}

/// How a mode can be kept in the device's own memory, so the device shows it without
/// any software running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveSupport {
    /// It can't be (or the driver doesn't know how).
    None,
    /// Only when asked (OpenRGB's "manual save"): PromitRGB's Save to device button.
    Manual,
    /// The device keeps whatever it's set to by itself.
    Automatic,
}

impl SaveSupport {
    pub fn of(mode: &Mode) -> Self {
        if mode.flags.contains(ModeFlags::MANUAL_SAVE) {
            Self::Manual
        } else if mode.flags.contains(ModeFlags::AUTOMATIC_SAVE) {
            Self::Automatic
        } else {
            Self::None
        }
    }
}

/// Whether the device picks the mode's colours itself: not per-LED, and its colour
/// setting is "none" or "random" (cycles, waves, onboard effects and so on). Neither the
/// device nor OpenRGB reports those colours. Decided from the colour setting alone, never
/// the mode's name, so it holds for any device.
pub fn device_picks_colors(mode: &Mode) -> bool {
    if ModeControls::of(mode).per_led {
        return false;
    }
    !(mode.color_mode == ColorMode::ModeSpecific && !mode.colors.is_empty())
}

/// A value in `min..=max` as 0..1, where 1 is always "fastest"/"brightest" even when
/// `min > max`.
pub fn to_fraction(value: u32, (min, max): (u32, u32)) -> f32 {
    if min == max {
        return 1.;
    }
    (value as f32 - min as f32) / (max as f32 - min as f32)
}

/// The inverse of [`to_fraction`].
pub fn from_fraction(f: f32, (min, max): (u32, u32)) -> u32 {
    let f = f.clamp(0., 1.);
    (min as f32 + f * (max as f32 - min as f32)).round() as u32
}

pub fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::Left => "Left",
        Direction::Right => "Right",
        Direction::Up => "Up",
        Direction::Down => "Down",
        Direction::Horizontal => "Horizontal",
        Direction::Vertical => "Vertical",
        Direction::Other(_) => "Other",
    }
}

#[cfg(test)]
mod device_colors_tests {
    use super::device_picks_colors;
    use crate::backend::MockBackend;

    #[test]
    fn g815_effects_whose_colours_the_device_picks() {
        let fixture = include_str!("../../../fixtures/g815.controllers.json");
        let g815 = MockBackend::parse_devices(fixture).unwrap().remove(0).1;
        let picked: Vec<&str> = g815
            .modes
            .iter()
            .filter(|m| device_picks_colors(m))
            .map(|m| m.name.as_str())
            .collect();
        let shown: Vec<&str> = g815
            .modes
            .iter()
            .filter(|m| !device_picks_colors(m))
            .map(|m| m.name.as_str())
            .collect();
        for name in ["Direct", "Static", "Breathing"] {
            assert!(shown.contains(&name), "{name} in {picked:?}");
        }
        for name in ["Cycle", "Off"] {
            assert!(picked.contains(&name), "{name} in {shown:?}");
        }
    }
}
