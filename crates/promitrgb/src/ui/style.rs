//! Every size, spacing and app-specific colour the views use, in one place, so the look
//! can be retuned without touching view code. Colours the component library already
//! themes (background, borders, sidebar...) come from `cx.theme()`; the ones below are
//! PromitRGB's own (the keyboard view), derived from the active theme.

use gpui_kit::component::Theme;
use gpui_kit::{Hsla, Pixels, hsla, px};

/// Layout sizes.
pub mod size {
    use super::*;

    /// The sidebar: sections and their items, Settings at the bottom. Its default width;
    /// the user can drag it between the limits below.
    pub const SIDE_PANEL_WIDTH: Pixels = px(260.);
    pub const SIDE_PANEL_MIN_WIDTH: Pixels = px(200.);
    pub const SIDE_PANEL_MAX_WIDTH: Pixels = px(480.);
    /// The narrowest the page beside the sidebar gets: the sidebar gives way first when
    /// the window narrows. With the narrowest sidebar it must fit the minimum window.
    pub const PAGE_MIN_WIDTH: Pixels = px(740.);
    /// The grab area on the sidebar's edge, and the line shown while hovering it.
    pub const SIDE_PANEL_HANDLE: Pixels = px(8.);
    pub const SIDE_PANEL_HANDLE_LINE: Pixels = px(2.);
    /// How far a section's items are indented under its name (past its icon).
    pub const SIDEBAR_INDENT: Pixels = px(24.);
    pub const STATUS_BAR_HEIGHT: Pixels = px(24.);
    pub const PAGE_PADDING: Pixels = px(24.);
    pub const SECTION_GAP: Pixels = px(16.);
    pub const ROW_HEIGHT: Pixels = px(28.);
    pub const SMALL_GAP: Pixels = px(6.);
    /// Palette swatches.
    pub const PALETTE_SWATCH: Pixels = px(24.);
    /// At most this many colours in use are shown.
    pub const IN_USE_MAX: usize = 32;
    pub const PICKER_COLUMN: Pixels = px(240.);
    /// Narrower than this, the swatches move the layers column onto the next row.
    pub const SWATCH_COLUMN_MIN: Pixels = px(240.);
    /// The inline colour picker's saturation/brightness square, hue bar and drag handle.
    pub const PICKER_SQUARE_HEIGHT: Pixels = px(150.);
    pub const PICKER_HUE_HEIGHT: Pixels = px(14.);
    pub const PICKER_HANDLE: Pixels = px(14.);
    /// Height of the picker's value boxes, matching a small text field.
    pub const PICKER_FIELD_HEIGHT: Pixels = px(28.);
    pub const PANEL_PADDING: Pixels = px(16.);
    /// Layers column in the editing panel, and its colour chips.
    pub const LAYERS_COLUMN: Pixels = px(340.);
    pub const LAYER_CHIP: Pixels = px(16.);
    /// Width of the preset name field while renaming.
    pub const PRESET_RENAME: Pixels = px(160.);
    /// Width of a game's name field while renaming.
    pub const GAME_RENAME: Pixels = px(280.);
    /// Settings page: label column and field width.
    pub const SETTINGS_LABEL: Pixels = px(140.);
    pub const SETTINGS_FIELD: Pixels = px(480.);
    /// Width of the mode speed slider.
    pub const MODE_SLIDER: Pixels = px(200.);
    /// Keyboard view: pixels per key unit, scaled to fit between these.
    pub const KEY_UNIT_MIN: Pixels = px(26.);
    pub const KEY_UNIT_MAX: Pixels = px(58.);
    /// Tallest the drawing gets (tall shapes like fan rings shrink to it; keyboards are
    /// well under).
    pub const BOARD_MAX_HEIGHT: Pixels = px(420.);
    /// Space between keys, as a fraction of a key unit.
    pub const KEY_GAP_FRACTION: f32 = 0.08;
    pub const KEY_RADIUS: Pixels = px(5.);
    /// Selected keys: outline width, and the halo drawn around it.
    pub const SELECTION_WIDTH: Pixels = px(3.);
    pub const SELECTION_HALO: Pixels = px(2.);
    /// The outline on the key the paint tool is over (thinner than a selection, no halo).
    pub const PREVIEW_WIDTH: Pixels = px(2.);
    /// The line around the keyboard body.
    pub const KEYBOARD_OUTLINE: Pixels = px(1.5);
    /// The paint tool's brush-colour dot, and where it sits from the pointer's tip.
    pub const BRUSH_DOT: Pixels = px(14.);
    pub const BRUSH_DOT_OFFSET: gpui_kit::Point<Pixels> = gpui_kit::Point {
        x: px(14.),
        y: px(18.),
    };
    pub const KEYBOARD_PADDING: Pixels = px(14.);
    pub const KEYBOARD_RADIUS: Pixels = px(12.);
    /// Window size on first launch.
    pub const WINDOW_WIDTH: Pixels = px(1280.);
    pub const WINDOW_HEIGHT: Pixels = px(800.);
    /// The smallest window: the keyboard is at its smallest key size at this width, and
    /// the page scrolls below this height.
    pub const WINDOW_MIN_WIDTH: Pixels = px(1000.);
    pub const WINDOW_MIN_HEIGHT: Pixels = px(640.);
}

/// Colours for the keyboard view and LED swatches, which the component theme doesn't
/// cover. Built from the active theme each render, so they follow light and dark.
#[derive(Debug, Clone, Copy)]
pub struct DeviceColors {
    /// The keyboard body behind the keys.
    pub chassis: Hsla,
    /// The line around the keyboard body, contrasting with the page in each theme.
    pub chassis_outline: Hsla,
    /// A key's cap (drawn under the LED colour).
    pub keycap: Hsla,
    pub keycap_border: Hsla,
    pub key_label: Hsla,
    /// Outline of selected keys.
    pub selection: Hsla,
    /// A thin contrasting ring outside the selection outline, so it reads on any key colour.
    pub selection_halo: Hsla,
    /// Outline of the key under the pointer.
    #[allow(dead_code)] // hover highlight arrives with editing (M5)
    pub hover: Hsla,
    /// How an LED that is off (black) is shown, so it stays visible against the chassis.
    pub led_off: Hsla,
}

impl DeviceColors {
    pub fn from_theme(theme: &Theme) -> Self {
        if theme.is_dark() {
            Self {
                chassis: hsla(30. / 360., 0.04, 0.09, 1.),
                chassis_outline: hsla(30. / 360., 0.04, 0.34, 1.),
                keycap: hsla(30. / 360., 0.03, 0.14, 1.),
                keycap_border: hsla(30. / 360., 0.04, 0.42, 1.),
                key_label: hsla(0., 0., 0.92, 1.),
                selection: theme.primary,
                selection_halo: hsla(0., 0., 1., 0.95),
                hover: hsla(0., 0., 1., 0.5),
                led_off: hsla(30. / 360., 0.03, 0.18, 1.),
            }
        } else {
            Self {
                chassis: hsla(30. / 360., 0.06, 0.82, 1.),
                chassis_outline: hsla(30. / 360., 0.05, 0.6, 1.),
                keycap: hsla(30. / 360., 0.04, 0.22, 1.),
                keycap_border: hsla(30. / 360., 0.05, 0.12, 1.),
                key_label: hsla(0., 0., 0.95, 1.),
                selection: theme.primary,
                selection_halo: hsla(0., 0., 0.05, 0.95),
                hover: hsla(0., 0., 1., 0.6),
                led_off: hsla(30. / 360., 0.03, 0.28, 1.),
            }
        }
    }
}

/// An LED colour as a GPUI colour.
pub fn led(c: promitrgb_core::Color) -> Hsla {
    gpui_kit::rgb(((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32).into()
}
