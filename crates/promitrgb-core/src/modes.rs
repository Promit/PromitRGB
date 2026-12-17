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
