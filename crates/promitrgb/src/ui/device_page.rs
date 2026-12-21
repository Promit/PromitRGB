//! The page for one device: header, then the device drawn with its current colours.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::device::Device;
use promitrgb_core::layout::{DeviceLayout, PhysicalLayout, layout_for, layout_with};

use super::keyboard::{KeyState, KeyboardView, unit_for};
use super::page::page;
use super::side_panel::device_icon;
use super::style::{DeviceColors, size};
use super::widgets::icon;
use crate::app::PromitApp;

pub fn render(
    app: &mut PromitApp,
    d: &Device,
    window: &mut Window,
    cx: &mut Context<PromitApp>,
) -> AnyElement {
    let theme = cx.theme().clone();
    let c = &d.controller;
    let physical = app.physical_layout(&d.key);
    let generated = layout_for(d, physical);
    let layout = layout_with(&[&app.layout_files], d, physical);
    let mode = usize::try_from(c.active_mode)
        .ok()
        .and_then(|i| c.modes.get(i))
        .map(|m| m.name.clone())
        .unwrap_or_default();

    let shape_toggle = (generated.source == "standard keyboard").then(|| {
        let key = d.key.clone();
        let button = |id: &'static str,
                      label: &'static str,
                      value: PhysicalLayout,
                      cx: &mut Context<PromitApp>| {
            let key = key.clone();
            Button::new(id)
                .label(label)
                .selected(physical == value)
                .on_click(
                    cx.listener(move |app, _, _, cx| app.set_physical_layout(&key, value, cx)),
                )
        };
        ButtonGroup::new("physical-layout")
            .outline()
            .small()
            .child(button("layout-ansi", "ANSI", PhysicalLayout::Ansi, cx))
            .child(button("layout-iso", "ISO", PhysicalLayout::Iso, cx))
    });

    let header = h_flex()
        .gap_3()
        .child(
            icon(device_icon(d.device_type()))
                .size_8()
                .text_color(theme.muted_foreground),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(d.name().to_string()),
                )
                .child(div().text_sm().text_color(theme.muted_foreground).child(
                    if d.led_count() == 0 {
                        c.vendor.clone()
                    } else {
                        format!("{} · {} LEDs · mode: {mode}", c.vendor, d.led_count())
                    },
                )),
        )
        .children(shape_toggle)
        .child(super::pause::button(
            app,
            &d.key,
            "device-pause",
            super::pause::Look::Labelled,
            cx,
        ));

    let settings = app.shown_settings();
    if d.led_count() == 0 {
        // No lights (a mouse kept for its DPI): nothing to draw or colour.
        return page()
            .child(header)
            .when(!settings.is_empty(), |p| {
                p.child(super::preset_bar::render(app, d, cx))
                    .child(super::device_settings::render(app, &settings, cx))
            })
            .when(settings.is_empty(), |p| {
                p.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("This device has no lights and no settings PromitRGB can change."),
                )
            })
            .into_any_element();
    }

    // Width left for the drawing: window minus the sidebar and page padding.
    let available = window.viewport_size().width
        - super::side_panel::width(app, window)
        - size::PAGE_PADDING * 2.;
    // Several zones: one at a time, picked by tab.
    let zone_names = layout.block_names();
    let zone_tab = app
        .zone_tabs
        .get(&d.key)
        .copied()
        .unwrap_or(0)
        .min(zone_names.len().saturating_sub(1));
    // The zone on show: the tab's, or the only one.
    let shown_zone = match layout.blocks.get(zone_tab) {
        Some(b) => Some(b.zone),
        None => (d.controller.zones.len() == 1).then_some(0),
    };
    let segment_zone = layout.blocks.get(zone_tab).map(|b| b.zone);
    let layout = layout.block_only(zone_tab);
    let size_target = shown_zone
        .filter(|&z| d.controller.zone_resizable(z))
        .map(|z| crate::zone_size::ZoneSizeTarget {
            key: d.key.clone(),
            zone: z,
            size: d.controller.zones[z].leds_count,
        });
    app.sync_zone_size(size_target.clone(), window, cx);
    let zone_size = size_target.map(|t| zone_size_row(app, d, t.zone, cx));
    let zone_tabs = (zone_names.len() > 1).then(|| {
        let key = d.key.clone();
        let this = cx.entity().downgrade();
        TabBar::new("zone-tabs")
            .underline()
            .menu(true)
            .selected_index(zone_tab)
            .children(zone_names.iter().map(|n| Tab::new().label(n.clone())))
            .on_click(move |i, _, cx| {
                let (key, i) = (key.clone(), *i);
                this.update(cx, |app, cx| {
                    app.zone_tabs.insert(key, i);
                    cx.notify();
                })
                .ok();
            })
    });
    let unit = unit_for(&layout, available);
    let colors = app.display_colors(d);
    let selection = app
        .editor(&d.key)
        .map(|e| e.selection.clone())
        .unwrap_or_default();
    let editable = app.per_led_active();
    let painting = app.painting();
    let hover_preview = app
        .paint_hover
        .and_then(|led| app.paint_preview(led, cx).map(|c| (led, c)));
    let key_state = |led: usize| KeyState {
        selected: editable && !painting && selection.contains(led),
        preview: hover_preview.and_then(|(l, c)| (l == led).then_some(c)),
    };
    let view = KeyboardView {
        device: d,
        layout: &layout,
        colors: &colors,
        unit,
        colors_theme: DeviceColors::from_theme(&theme),
        key_state: &key_state,
    };
    let board = view.render(|led, key| {
        key.when(painting, |k| k.cursor_default())
            .when(!painting, |k| k.cursor_pointer())
            .on_hover(
                cx.listener(move |app, hovered: &bool, _, cx| app.key_hover(led, *hovered, cx)),
            )
            .on_click(cx.listener(move |app, ev: &ClickEvent, window, cx| {
                cx.stop_propagation();
                app.click_key(led, ev.modifiers(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |app, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    app.clear_key(led, window, cx);
                }),
            )
    });
    // Remember where keys are, for drag selection.
    let pad = size::KEYBOARD_PADDING;
    app.board.keys = layout
        .keys
        .iter()
        .map(|k| {
            let b = Bounds::new(
                point(pad + unit * k.x, pad + unit * k.y),
                gpui_kit::size(unit * k.w, unit * k.h),
            );
            (k.led, b)
        })
        .collect();
    let origin = app.board.origin.clone();
    let band = app
        .drag
        .filter(|_| editable)
        .map(|d| d.local_bounds(&app.board));
    let selection_color = DeviceColors::from_theme(&theme).selection;
    let brush_dot = app.brush_dot(cx);
    // A mode whose colours the device picks: say so over the (unlit) keys. No handlers,
    // so clicks pass through to the board.
    let effect_label = app.device_effect(d).map(|name| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                h_flex()
                    .gap_1()
                    .px_3()
                    .py_1p5()
                    .rounded(theme.radius)
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_md()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Running on the device:")
                    .child(
                        div()
                            .text_color(theme.popover_foreground)
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    ),
            )
    });
    let board = div()
        .id("keyboard-board")
        .relative()
        .child(board)
        .children(effect_label)
        .child(
            canvas(
                move |bounds, _, _| origin.set(bounds.origin),
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .children(band.map(|b| {
            div()
                .absolute()
                .left(b.origin.x)
                .top(b.origin.y)
                .w(b.size.width)
                .h(b.size.height)
                .border_1()
                .border_color(selection_color)
                .bg(selection_color.opacity(0.15))
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, ev: &MouseDownEvent, _, cx| app.drag_start(ev, cx)),
        )
        // The brush colour, by the pointer's tip (below and right, clear of the hotspot).
        .children(brush_dot.map(|(p, c)| {
            div()
                .absolute()
                .left(p.x + size::BRUSH_DOT_OFFSET.x)
                .top(p.y + size::BRUSH_DOT_OFFSET.y)
                .size(size::BRUSH_DOT)
                .rounded_full()
                .bg(super::style::led(c))
                .border_2()
                .border_color(gpui_kit::white())
                .shadow(vec![BoxShadow {
                    color: hsla(0., 0., 0., 0.6),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.),
                    inset: false,
                }])
        }))
        .on_hover(cx.listener(|app, hovered: &bool, _, cx| {
            if !*hovered {
                app.board_pointer(None, cx);
            }
        }))
        .on_mouse_move(cx.listener(|app, ev: &MouseMoveEvent, window, cx| {
            app.board_pointer(Some(ev.position), cx);
            app.drag_move(ev, window, cx)
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|app, _: &MouseUpEvent, window, cx| app.drag_end(window, cx)),
        )
        .on_click(cx.listener(|app, ev: &ClickEvent, window, cx| {
            if std::mem::take(&mut app.suppress_board_click) {
                return;
            }
            // A click on the chassis (not a key) clears the selection.
            if !ev.modifiers().shift && !ev.modifiers().control {
                app.select_none(window, cx);
            }
        }));

    // Show the new device's colour in the picker when the device on screen changes.
    if app.picker_synced.as_ref() != Some(&d.key) {
        app.picker_synced = Some(d.key.clone());
        app.sync_picker(window, cx);
    }

    // Keep the speed slider on the active mode's speed when it changes elsewhere.
    if let Some((i, m)) = app.active_mode() {
        let tag = (d.key.clone(), i, m.speed);
        if app.speed_synced.as_ref() != Some(&tag) {
            app.sync_speed(&m, window, cx);
            app.speed_synced = Some(tag);
        }
    }

    page()
        .child(header)
        .child(super::preset_bar::render(app, d, cx))
        .child(super::mode_bar::render(app, d, cx))
        .children(zone_tabs)
        .children(zone_size)
        .when(editable, |p| {
            p.children(segment_buttons(
                d,
                segment_zone,
                &layout,
                physical,
                &selection,
                cx,
            ))
        })
        .map(|p| {
            if layout.keys.is_empty() {
                p.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("No LEDs in this zone. Set how many are connected above."),
                )
            } else {
                p.child(div().flex().justify_center().child(board))
            }
        })
        .when(editable || app.mode_color_slot().is_some(), |s| {
            s.child(super::palette::render(app, d, cx))
        })
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(format!(
                    "Layout: {}{}",
                    match &layout.file {
                        Some(f) => format!(
                            "layout file {}",
                            f.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        None => layout.source.to_string(),
                    },
                    if layout.hidden.is_empty() {
                        String::new()
                    } else {
                        format!(" · {} LEDs not shown", layout.hidden.len())
                    }
                )),
        )
        .child(layout_file_actions(&layout, d, physical, cx))
        .when(!settings.is_empty(), |p| {
            p.child(super::device_settings::render(app, &settings, cx))
        })
        .into_any_element()
}

/// One button per part of the zone on show: the driver's named segments, then the usual
/// parts of a standard keyboard (by key name). A click selects its LEDs,
/// Shift or Ctrl adds them. `None` when there are no parts.
fn segment_buttons(
    d: &Device,
    zone: Option<usize>,
    shown: &DeviceLayout,
    physical: PhysicalLayout,
    selection: &promitrgb_core::edit::Selection,
    cx: &mut Context<PromitApp>,
) -> Option<impl IntoElement> {
    let segments: Vec<(String, Vec<usize>)> = d
        .segments(zone)
        .into_iter()
        .map(|(name, leds)| (name, leds.collect()))
        .chain(key_groups_in(d, shown, physical))
        .collect();
    if segments.is_empty() {
        return None;
    }
    let theme = cx.theme().clone();
    Some(
        h_flex()
            .flex_wrap()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .mr_1()
                    .child("Parts"),
            )
            .children(segments.into_iter().enumerate().map(|(i, (name, leds))| {
                let all_selected = leds.iter().all(|&l| selection.contains(l));
                Button::new(("segment", i))
                    .label(name)
                    .outline()
                    .xsmall()
                    .selected(all_selected)
                    .tooltip("Select these LEDs (Shift or Ctrl adds)")
                    .on_click(cx.listener(move |app, ev: &ClickEvent, window, cx| {
                        app.select_segment(leds.clone(), ev.modifiers(), window, cx)
                    }))
            })),
    )
}

/// Export the generated layout as a file to edit, or reload files after editing.
fn layout_file_actions(
    layout: &DeviceLayout,
    d: &Device,
    physical: PhysicalLayout,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let key = d.key.clone();
    h_flex()
        .gap_1()
        .when(layout.file.is_none() && !layout.keys.is_empty(), |s| {
            s.child(
                Button::new("layout-export")
                    .label("Save as layout file")
                    .ghost()
                    .xsmall()
                    .tooltip("Write this drawing to a file you can edit (key positions, a background image)")
                    .on_click(cx.listener(move |app, _, _, cx| app.export_layout(&key, physical, cx))),
            )
        })
        .child(
            Button::new("layout-reload")
                .label("Reload layout files")
                .ghost()
                .xsmall()
                .on_click(cx.listener(|app, _, _, cx| app.reload_layout_files(cx))),
        )
}

/// The LED count of a resizable zone: a field, "Set", the allowed range and what a
/// change does.
fn zone_size_row(
    app: &PromitApp,
    d: &Device,
    zone: usize,
    cx: &mut Context<PromitApp>,
) -> AnyElement {
    let theme = cx.theme().clone();
    let z = &d.controller.zones[zone];
    h_flex()
        .gap_2()
        .items_center()
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("LEDs connected"),
        )
        .child(
            div()
                .w(px(72.))
                .child(Input::new(&app.zone_size_input).small()),
        )
        .child(
            Button::new("zone-size-set")
                .label("Set")
                .small()
                .outline()
                .on_click(cx.listener(|app, _, _, cx| app.commit_zone_size(cx))),
        )
        .child(
            div()
                .text_xs()
                .text_color(if app.zone_size_error.is_some() {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(app.zone_size_error.clone().unwrap_or_else(|| {
                    format!(
                        "{} to {}. OpenRGB keeps this size; some devices also store it themselves.",
                        z.leds_min, z.leds_max
                    )
                })),
        )
        .into_any_element()
}

/// The keyboard's parts, keeping only the LEDs drawn on the tab on show (none on an
/// underglow's tab, say).
fn key_groups_in(
    d: &Device,
    shown: &DeviceLayout,
    physical: PhysicalLayout,
) -> Vec<(String, Vec<usize>)> {
    let drawn: std::collections::HashSet<usize> = shown.keys.iter().map(|k| k.led).collect();
    promitrgb_core::layout::key_groups(d, physical)
        .into_iter()
        .map(|(name, leds)| {
            let leds: Vec<usize> = leds.into_iter().filter(|l| drawn.contains(l)).collect();
            (name, leds)
        })
        .filter(|(_, leds)| !leds.is_empty())
        .collect()
}
