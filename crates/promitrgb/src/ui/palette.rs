//! The editing panel under the device: what's selected, the colour picker, and the
//! palette (colours in use, saved colours, recent colours).
//!
//! Swatch gestures: click paints the selection (or the base colour); Ctrl-click on a
//! colour in use selects every key with it (painting then replaces it everywhere);
//! right-click on a saved colour removes it.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::Color;
use promitrgb_core::device::Device;
use promitrgb_core::edit::colors_in_use;

use super::style::{led, size};
use super::widgets::heading;
use crate::app::PromitApp;
use crate::tools::Tool;

/// What a swatch does when clicked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SwatchKind {
    InUse,
    Saved,
    Recent,
}

fn swatch(
    kind: SwatchKind,
    idx: usize,
    c: Color,
    count: Option<usize>,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let tip = match (kind, count) {
        (SwatchKind::InUse, Some(n)) => format!(
            "{} · {n} LED{}\nClick: paint · Ctrl-click: select these keys",
            c.to_hex(),
            if n == 1 { "" } else { "s" }
        ),
        (SwatchKind::Saved, _) => format!("{}\nClick: paint · Right-click: remove", c.to_hex()),
        _ => format!("{}\nClick: paint", c.to_hex()),
    };
    let id = SharedString::from(format!(
        "swatch-{}-{idx}",
        match kind {
            SwatchKind::InUse => "use",
            SwatchKind::Saved => "saved",
            SwatchKind::Recent => "recent",
        }
    ));
    div()
        .id(id)
        .size(size::PALETTE_SWATCH)
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme.border)
        .bg(led(c))
        .cursor_pointer()
        .hover(|s| s.border_color(theme.foreground))
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
        .on_click(cx.listener(move |app, ev: &ClickEvent, window, cx| {
            let m = ev.modifiers();
            if kind == SwatchKind::InUse && (m.control || m.platform) {
                app.select_color(c, m.shift, window, cx);
            } else {
                app.paint(c, window, cx);
            }
        }))
        .when(kind == SwatchKind::Saved, |s| {
            s.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |app, _, _, cx| app.unsave_color(c, cx)),
            )
        })
}

fn swatch_row(
    title: &str,
    empty: &str,
    items: Vec<AnyElement>,
    extra: Option<AnyElement>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading(title.to_string(), cx))
        .child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .when(items.is_empty() && extra.is_none(), |s| {
                    s.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(empty.to_string()),
                    )
                })
                .children(items)
                .children(extra),
        )
}

pub fn render(app: &PromitApp, d: &Device, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let key = d.key.clone();
    let colors = app.display_colors(d);
    let (selected, can_undo, can_redo) = match app.editor(&key) {
        Some(e) => (e.selection.len(), e.can_undo(), e.can_redo()),
        None => (0, false, false),
    };
    // Whether any selected key has a colour of its own to remove.
    let selection_has_own = app.editor(&key).is_some_and(|e| {
        e.selection
            .iter()
            .any(|led| e.lighting.individual.contains_key(&led))
    });
    let per_led = app.per_led_active();
    let active_group = app.editor(&key).and_then(|e| {
        e.active_group
            .and_then(|id| e.lighting.group(id).map(|g| g.name.clone()))
    });
    let painting = app.painting();
    let target = if let Some(slot) = app.mode_color_slot() {
        format!("Mode colour {}", slot + 1)
    } else if !per_led {
        "This mode has no colours to set".to_string()
    } else if painting {
        "Brush colour: click or drag across keys to paint them. Right-click a key to clear it."
            .to_string()
    } else if let Some(name) = active_group {
        format!("Group \"{name}\" ({selected} keys)")
    } else if selected == 0 {
        "Base colour: every key without a colour of its own".to_string()
    } else if let Some(c) = app.color_selection {
        format!(
            "All {} keys that were {} (replaces it everywhere)",
            selected,
            c.to_hex()
        )
    } else {
        format!(
            "{selected} selected key{}",
            if selected == 1 { "" } else { "s" }
        )
    };

    let in_use: Vec<AnyElement> = colors_in_use(&colors)
        .into_iter()
        .take(size::IN_USE_MAX)
        .enumerate()
        .map(|(i, (c, n))| swatch(SwatchKind::InUse, i, c, Some(n), cx).into_any_element())
        .collect();
    let empty_palette = promitrgb_core::palette::Palette::default();
    let palette = app
        .files
        .get(&key)
        .map(|f| &f.palette)
        .unwrap_or(&empty_palette);
    let saved: Vec<AnyElement> = palette
        .saved
        .iter()
        .enumerate()
        .map(|(i, c)| swatch(SwatchKind::Saved, i, *c, None, cx).into_any_element())
        .collect();
    let add = Button::new("save-color")
        .icon(gpui_kit::component::IconName::Plus)
        .ghost()
        .xsmall()
        .tooltip("Save the current colour")
        .on_click(cx.listener(|app, _, _, cx| app.save_current_color(cx)))
        .into_any_element();
    let recent: Vec<AnyElement> = palette
        .recent
        .iter()
        .enumerate()
        .map(|(i, c)| swatch(SwatchKind::Recent, i, *c, None, cx).into_any_element())
        .collect();

    let tool = |id: &'static str, label: &'static str, t: Tool, tip: &'static str| {
        Button::new(id)
            .label(label)
            .selected(app.tool == t)
            .tooltip(tip)
            .on_click(cx.listener(move |app, _, window, cx| app.set_tool(t, window, cx)))
    };
    let tools = ButtonGroup::new("tools")
        .outline()
        .small()
        .child(tool(
            "tool-select",
            "Select",
            Tool::Select,
            "Pick keys, then set their colour with the picker",
        ))
        .child(tool(
            "tool-paint",
            "Paint",
            Tool::Paint,
            "Click or drag across keys to paint them with the picker's colour",
        ));
    let toolbar = h_flex()
        .gap_1()
        .child(tools)
        .child(div().w(px(8.)))
        .child(
            Button::new("undo")
                .icon(gpui_kit::component::IconName::Undo2)
                .ghost()
                .small()
                .tooltip("Undo (Ctrl+Z)")
                .disabled(!can_undo)
                .on_click(cx.listener(|app, _, window, cx| app.undo(window, cx))),
        )
        .child(
            Button::new("redo")
                .icon(gpui_kit::component::IconName::Redo2)
                .ghost()
                .small()
                .tooltip("Redo (Ctrl+Y)")
                .disabled(!can_redo)
                .on_click(cx.listener(|app, _, window, cx| app.redo(window, cx))),
        )
        .when(!painting, |s| {
            s.child(div().w(px(8.)))
                .child(
                    Button::new("select-all")
                        .label("Select all")
                        .ghost()
                        .small()
                        .tooltip("Ctrl+A")
                        .on_click(cx.listener(|app, _, window, cx| app.select_all(window, cx))),
                )
                .child(
                    Button::new("select-none")
                        .label("Select none")
                        .ghost()
                        .small()
                        .tooltip("Esc")
                        .disabled(selected == 0)
                        .on_click(cx.listener(|app, _, window, cx| app.select_none(window, cx))),
                )
                .when(selection_has_own, |row| {
                    row.child(
                        Button::new("clear-keys")
                            .label("Remove colour")
                            .ghost()
                            .small()
                            .tooltip(
                                "Remove the selected keys' own colours; they show their \
                                 group or base colour again (right-click: one key)",
                            )
                            .on_click(
                                cx.listener(|app, _, window, cx| app.clear_selected(window, cx)),
                            ),
                    )
                })
        });

    let picker_col = v_flex()
        .gap(size::SMALL_GAP)
        .w(size::PICKER_COLUMN)
        .flex_none()
        .child(heading("Colour", cx))
        .child(app.picker.clone())
        .child(
            div()
                .w_full()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(target),
        );

    v_flex()
        .gap(size::SECTION_GAP)
        .p(size::PANEL_PADDING)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .when(per_led, |s| s.child(toolbar))
        .child(
            h_flex()
                .items_start()
                .flex_wrap()
                .gap(size::SECTION_GAP * 2.)
                .child(picker_col)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(size::SWATCH_COLUMN_MIN)
                        .gap(size::SECTION_GAP)
                        .child(swatch_row("In use", "", in_use, None, cx))
                        .child(swatch_row(
                            "Saved for this device",
                            "",
                            saved,
                            Some(add),
                            cx,
                        ))
                        .child(swatch_row(
                            "Recent",
                            "Colours you apply appear here.",
                            recent,
                            None,
                            cx,
                        )),
                )
                .when(per_led, |s| s.child(super::layers::render(app, d, cx))),
        )
}
