//! Draws a device's layout: each LED as a key (or dot) in its current colour.
//!
//! Positions come from `promitrgb_core::layout`, in key units; this module only scales
//! them to pixels and paints. Selection and editing attach to the keys by LED index.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::Color;
use promitrgb_core::device::Device;
use promitrgb_core::layout::{CAPTION_HEIGHT, DeviceLayout};

use super::style::{DeviceColors, led, size};

/// Pixels per key unit, chosen to fit `available` width within the style's limits.
pub fn unit_for(layout: &DeviceLayout, available: Pixels) -> Pixels {
    if layout.width <= 0. {
        return size::KEY_UNIT_MAX;
    }
    let fit = (available - size::KEYBOARD_PADDING * 2.) / layout.width;
    // Captioned zones were packed for BLOCK_UNIT: don't blow them up to fill the width.
    let max = if layout.blocks.is_empty() {
        size::KEY_UNIT_MAX
    } else {
        size::BLOCK_UNIT
    };
    fit.clamp(size::KEY_UNIT_MIN, max)
}

/// Relative brightness, 0..1, for choosing a readable label colour.
fn luminance(c: Color) -> f32 {
    (0.2126 * c.r as f32 + 0.7152 * c.g as f32 + 0.0722 * c.b as f32) / 255.
}

/// What the keyboard view needs to know about each key besides its colour.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyState {
    pub selected: bool,
    /// Paint tool: the brush colour this key would get, shown while the pointer is on it.
    pub preview: Option<Color>,
}

pub struct KeyboardView<'a> {
    pub device: &'a Device,
    pub layout: &'a DeviceLayout,
    /// The colours to show (the device's, or an edited preview).
    pub colors: &'a [Color],
    pub unit: Pixels,
    pub colors_theme: DeviceColors,
    pub key_state: &'a dyn Fn(usize) -> KeyState,
}

impl KeyboardView<'_> {
    /// The keyboard as an element. `on_key` builds each key's interactive wrapper.
    pub fn render(
        self,
        mut wrap: impl FnMut(usize, Stateful<Div>) -> Stateful<Div>,
    ) -> impl IntoElement {
        let u = self.unit;
        let gap = (u * size::KEY_GAP_FRACTION).max(px(2.));
        let t = self.colors_theme;
        let mut board = div()
            .relative()
            .w(u * self.layout.width + size::KEYBOARD_PADDING * 2.)
            .h(u * self.layout.height + size::KEYBOARD_PADDING * 2.)
            .rounded(size::KEYBOARD_RADIUS)
            .bg(t.chassis)
            // Drawn as a shadow so it takes no space: key positions (and hit-testing) stay put.
            .shadow(vec![BoxShadow {
                color: t.chassis_outline,
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: size::KEYBOARD_OUTLINE,
                inset: false,
            }])
            .flex_none();
        if let Some(bg) = &self.layout.background {
            board = board.child(
                img(bg.clone())
                    .absolute()
                    .left(size::KEYBOARD_PADDING)
                    .top(size::KEYBOARD_PADDING)
                    .w(u * self.layout.width)
                    .h(u * self.layout.height),
            );
        }
        for (i, b) in self.layout.blocks.iter().enumerate() {
            board = board.child(
                div()
                    .id(("block-caption", i))
                    .absolute()
                    .left(size::KEYBOARD_PADDING + u * b.x)
                    .top(size::KEYBOARD_PADDING + u * b.y)
                    .w(u * b.w)
                    .h(u * CAPTION_HEIGHT)
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size((u * 0.36).clamp(px(11.), px(14.)))
                    .text_color(t.key_label)
                    .child(b.caption.clone()),
            );
        }
        let key_opacity = self.layout.key_opacity;
        let label_size = (u * 0.28).clamp(px(9.), px(14.));
        for k in &self.layout.keys {
            let state = (self.key_state)(k.led);
            let color = state
                .preview
                .or_else(|| self.colors.get(k.led).copied())
                .unwrap_or(Color::BLACK);
            let off = color == Color::BLACK;
            let label_color = if off || luminance(color) < 0.55 {
                t.key_label
            } else {
                hsla(0., 0., 0.08, 1.)
            };
            let top = if off { t.led_off } else { led(color) };
            let key = div()
                .id(("key", k.led))
                .opacity(key_opacity)
                .absolute()
                .left(size::KEYBOARD_PADDING + u * k.x + gap / 2.)
                .top(size::KEYBOARD_PADDING + u * k.y + gap / 2.)
                .w(u * k.w - gap)
                .h(u * k.h - gap)
                .rounded(size::KEY_RADIUS)
                .bg(t.keycap)
                .border_1()
                .border_color(t.keycap_border)
                .p(px(2.))
                .when(state.preview.is_some(), |s| {
                    s.border(size::PREVIEW_WIDTH).border_color(t.selection)
                })
                .when(state.selected, |s| {
                    s.border(size::SELECTION_WIDTH)
                        .border_color(t.selection)
                        .shadow(vec![BoxShadow {
                            color: t.selection_halo,
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(0.),
                            spread_radius: size::SELECTION_HALO,
                            inset: false,
                        }])
                })
                .child(
                    div()
                        .size_full()
                        .rounded(size::KEY_RADIUS * 0.75)
                        .bg(top)
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .text_size(label_size)
                        .text_color(label_color)
                        .child(k.label.clone()),
                );
            board = board.child(wrap(k.led, key));
        }
        let _ = self.device;
        board
    }
}
