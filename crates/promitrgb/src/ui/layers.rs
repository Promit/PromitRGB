//! The layer stack, top to bottom: individual keys (always on top), the user's groups
//! in priority order, then the base colour. Clicking a group selects its keys and makes
//! the colour picker edit the group's colour.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::Color;
use promitrgb_core::device::Device;
use promitrgb_core::edit::Lighting;

use super::style::{led, size};
use super::widgets::heading;
use crate::app::PromitApp;

fn chip(c: Color, cx: &App) -> Div {
    div()
        .size(size::LAYER_CHIP)
        .flex_none()
        .rounded(px(3.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(led(c))
}

/// A fixed row (individual keys): no reordering.
fn fixed_row(label: String, detail: String, c: Option<Color>, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .h(size::ROW_HEIGHT)
        .px_2()
        .gap_2()
        .text_sm()
        .text_color(theme.muted_foreground)
        .children(c.map(|c| chip(c, cx)))
        .child(div().flex_1().truncate().child(label))
        .child(div().text_xs().child(detail))
}

pub fn render(app: &PromitApp, d: &Device, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let editor = app.editor(&d.key);
    let empty = Lighting::default();
    let lighting = editor.map(|e| &e.lighting).unwrap_or(&empty);
    let base = editor
        .map(|e| e.lighting.base)
        .unwrap_or_else(|| Lighting::from_colors(d.colors()).base);
    let active = editor.and_then(|e| e.active_group);
    let has_selection = editor.is_some_and(|e| !e.selection.is_empty());
    let n_individual = lighting.individual.len();

    let mut list = v_flex().gap_px().child(fixed_row(
        "Individual keys".into(),
        format!("{n_individual} · always on top"),
        None,
        cx,
    ));
    let count = lighting.groups.len();
    for (pos, g) in lighting.groups.iter().enumerate().rev() {
        let id = g.id;
        let is_active = active == Some(id);
        let row = h_flex()
            .id(("group", id))
            .h(size::ROW_HEIGHT)
            .px_2()
            .gap_1()
            .rounded(theme.radius)
            .text_sm()
            .cursor_pointer()
            .when(is_active, |s| {
                s.bg(theme.list_active)
                    .border_1()
                    .border_color(theme.list_active_border)
            })
            .when(!is_active, |s| s.hover(|s| s.bg(theme.list_hover)))
            .on_click(cx.listener(move |app, ev: &ClickEvent, window, cx| {
                if ev.click_count() >= 2 {
                    app.start_group_rename(id, window, cx);
                } else {
                    app.activate_group(id, window, cx);
                }
            }))
            .child(chip(g.color, cx))
            .child(
                if app.renaming == Some(crate::presets::Renaming::Group(id)) {
                    div()
                        .flex_1()
                        .min_w_0()
                        .on_key_down(cx.listener(|app, ev: &KeyDownEvent, window, cx| {
                            if ev.keystroke.key == "escape" {
                                app.on_escape(window, cx);
                            }
                        }))
                        .child(Input::new(&app.rename_input).xsmall())
                        .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(!g.visible, |s| {
                            s.text_color(theme.muted_foreground).line_through()
                        })
                        .child(g.name.clone())
                        .into_any_element()
                },
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("{}", g.leds.len())),
            )
            .child(
                Button::new(("group-vis", id))
                    .icon(if g.visible {
                        IconName::Eye
                    } else {
                        IconName::EyeOff
                    })
                    .ghost()
                    .xsmall()
                    .tooltip(if g.visible {
                        "Hide this group"
                    } else {
                        "Show this group"
                    })
                    .on_click(cx.listener(move |app, _, window, cx| {
                        cx.stop_propagation();
                        app.toggle_group_visible(id, window, cx)
                    })),
            )
            .child(
                Button::new(("group-up", id))
                    .icon(IconName::ChevronUp)
                    .ghost()
                    .xsmall()
                    .tooltip("Higher priority")
                    .disabled(pos + 1 == count)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        cx.stop_propagation();
                        app.move_group(id, 1, window, cx)
                    })),
            )
            .child(
                Button::new(("group-down", id))
                    .icon(IconName::ChevronDown)
                    .ghost()
                    .xsmall()
                    .tooltip("Lower priority")
                    .disabled(pos == 0)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        cx.stop_propagation();
                        app.move_group(id, -1, window, cx)
                    })),
            )
            .child(
                Button::new(("group-del", id))
                    .icon(IconName::Delete)
                    .ghost()
                    .xsmall()
                    .tooltip("Delete this group (its keys keep no colour of their own)")
                    .on_click(cx.listener(move |app, _, window, cx| {
                        cx.stop_propagation();
                        app.delete_group(id, window, cx)
                    })),
            );
        list = list.child(row);
    }
    if count == 0 {
        list = list.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("No groups. Select keys, then make a group to colour them together."),
        );
    }
    if count > 0 {
        list = list.child(
            div()
                .px_2()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("Click a group or the base to edit its colour; double-click a group to rename it."),
        );
    }
    // The base is what the picker edits when nothing is selected; clicking the row gets
    // there, so the base can be found without knowing to deselect first.
    let base_targeted = app.per_led_active() && !has_selection && active.is_none();
    list = list.child(
        h_flex()
            .id("layer-base")
            .h(size::ROW_HEIGHT)
            .px_2()
            .gap_2()
            .rounded(theme.radius)
            .text_sm()
            .cursor_pointer()
            .when(base_targeted, |s| {
                s.bg(theme.list_active)
                    .border_1()
                    .border_color(theme.list_active_border)
            })
            .when(!base_targeted, |s| s.hover(|s| s.bg(theme.list_hover)))
            .on_click(cx.listener(|app, _, window, cx| app.select_none(window, cx)))
            .child(chip(base, cx))
            .child(div().flex_1().truncate().child("Base colour"))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("everything else"),
            ),
    );

    let actions = h_flex()
        .gap_1()
        .flex_wrap()
        .child(
            Button::new("group-new")
                .icon(IconName::Plus)
                .label("Group from selection")
                .ghost()
                .small()
                .disabled(!has_selection || active.is_some())
                .on_click(cx.listener(|app, _, window, cx| app.group_from_selection(window, cx))),
        )
        .when_some(active, |s, id| {
            s.child(
                Button::new("group-add-keys")
                    .label("Add selected keys")
                    .ghost()
                    .small()
                    .tooltip("Click keys with Ctrl held to extend the selection first")
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.add_selection_to_group(id, window, cx)
                    })),
            )
            .child(
                Button::new("group-remove-keys")
                    .label("Remove selected keys")
                    .ghost()
                    .small()
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.remove_selection_from_group(id, window, cx)
                    })),
            )
        });

    v_flex()
        .gap(size::SMALL_GAP)
        .w(size::LAYERS_COLUMN)
        .flex_none()
        .child(heading("Layers", cx))
        .child(list)
        .child(actions)
}
