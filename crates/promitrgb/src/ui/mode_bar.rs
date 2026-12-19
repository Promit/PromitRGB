//! The device's hardware modes and the active mode's settings (speed, direction, its own
//! colours). Changes apply live; they reach the device's own memory only through Save
//! to device, for modes that can be saved.

use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use orgb_proto::DeviceType;
use promitrgb_core::device::Device;
use promitrgb_core::modes::{ModeControls, SaveSupport, direction_name};

use super::style::{led, size};
use super::widgets::heading;
use crate::app::PromitApp;

pub fn render(app: &PromitApp, d: &Device, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let c = &d.controller;
    let active = usize::try_from(c.active_mode).ok();
    // Separate buttons rather than a joined group, so a long list wraps onto more rows.
    let mut modes = h_flex().gap_1().flex_wrap();
    for (i, m) in c.modes.iter().enumerate() {
        modes = modes.child(
            Button::new(("mode", i))
                .label(m.name.clone())
                .outline()
                .small()
                .selected(active == Some(i))
                .on_click(cx.listener(move |app, _, window, cx| app.set_mode(i, window, cx))),
        );
    }

    let mut controls = h_flex()
        .gap(size::SECTION_GAP * 1.5)
        .items_center()
        .flex_wrap();
    if let Some(m) = active.and_then(|i| c.modes.get(i)) {
        let ctl = ModeControls::of(m);
        if let Some(n) = ctl.mode_colors.map(|_| m.colors.len()).filter(|n| *n > 0) {
            let current = app.mode_color_index.min(n - 1);
            let mut row = h_flex().gap_1().child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Colour"),
            );
            for (slot, col) in m.colors.iter().enumerate() {
                row = row.child(
                    div()
                        .id(("mode-color", slot))
                        .size(size::PALETTE_SWATCH)
                        .rounded(px(4.))
                        .border_2()
                        .border_color(if slot == current {
                            theme.primary
                        } else {
                            theme.border
                        })
                        .bg(led(*col))
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.pick_mode_color(slot, window, cx)
                        })),
                );
            }
            controls = controls.child(
                row.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Set it with the colour picker or palette below"),
                ),
            );
        }
        if ctl.speed.is_some() {
            controls = controls.child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("Speed"),
                    )
                    .child(div().w(size::MODE_SLIDER).child(Slider::new(&app.speed))),
            );
        }
        if !ctl.directions.is_empty() {
            let mut g = ButtonGroup::new("directions").outline().xsmall();
            for (i, dir) in ctl.directions.iter().enumerate() {
                let dir = *dir;
                g = g.child(
                    Button::new(("dir", i))
                        .label(direction_name(dir))
                        .selected(m.direction == dir)
                        .on_click(
                            cx.listener(move |app, _, _, cx| app.set_mode_direction(dir, cx)),
                        ),
                );
            }
            controls = controls.child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("Direction"),
                    )
                    .child(g),
            );
        }
        match SaveSupport::of(m) {
            SaveSupport::Manual if !app.is_paused(&d.key) => {
                let saved = app.saved_to_device_now();
                controls = controls.child(
                    Button::new("save-to-device")
                        .label(if saved {
                            "Saved to device"
                        } else {
                            "Save to device"
                        })
                        .outline()
                        .small()
                        .disabled(saved)
                        .tooltip(
                            "Keep this in the device's own memory, so it shows without PromitRGB",
                        )
                        .on_click(
                            cx.listener(|app, _, window, cx| {
                                app.confirm_save_to_device(window, cx)
                            }),
                        ),
                );
            }
            SaveSupport::Automatic => {
                controls = controls.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("The device keeps this mode by itself."),
                );
            }
            _ => {}
        }
        if !ctl.per_led && ctl.is_empty() {
            controls = controls.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Nothing to adjust in this mode."),
            );
        }
    }

    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading("Mode", cx))
        .child(modes)
        .child(controls)
        .when(!app.per_led_active(), |s| {
            s.children(per_led_hint(d).map(|hint| {
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint)
            }))
        })
}

/// Where per-LED editing works, named from the device's own modes: "Per-key colours and
/// layers apply in Direct." (keys on keyboards, LEDs elsewhere). `None` when the device
/// has no per-LED mode.
fn per_led_hint(d: &Device) -> Option<String> {
    let names: Vec<&str> = d
        .controller
        .modes
        .iter()
        .filter(|m| ModeControls::of(m).per_led)
        .map(|m| m.name.as_str())
        .collect();
    let modes = match names.as_slice() {
        [] => return None,
        [one] => format!("{one} mode"),
        [rest @ .., last] => format!("{} or {last} modes", rest.join(", ")),
    };
    let unit = if d.device_type() == DeviceType::Keyboard {
        "key"
    } else {
        "LED"
    };
    Some(format!("Per-{unit} colours and layers apply in {modes}."))
}
