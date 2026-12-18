//! The sidebar: one list with a heading per section (Devices, Profiles, Games) and the
//! section's items under it, and Settings across the bottom.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use orgb_proto::DeviceType;

use super::style::size;
use super::widgets::{heading, icon};
use crate::app::{PromitApp, Section};

pub fn device_icon(t: DeviceType) -> &'static str {
    use DeviceType as T;
    match t {
        T::Keyboard | T::Keypad => "icons/keyboard.svg",
        T::Mouse | T::Mousemat => "icons/mouse.svg",
        T::Headset | T::HeadsetStand | T::Microphone | T::Speaker => "icons/headphones.svg",
        T::LedStrip | T::Light => "icons/lightbulb.svg",
        T::Gamepad => "icons/gamepad-2.svg",
        _ => "icons/cpu.svg",
    }
}

pub fn render(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut sections = v_flex().px_1().py_2().gap_3();
    for s in Section::TOP {
        // A section's heading is highlighted when its own page is shown, not one of its items.
        let active = app.section == s && !(s == Section::Devices && app.selected.is_some());
        let mut block = v_flex().gap_px().child(
            row(
                SharedString::from(format!("section-{}", s.title())),
                active,
                cx,
            )
            .font_weight(FontWeight::MEDIUM)
            .child(icon(s.icon()).size_4().text_color(theme.muted_foreground))
            .child(s.title())
            .on_click(cx.listener(move |app, _, _, cx| app.select_section(s, cx))),
        );
        if s == Section::Devices {
            block = block.child(device_list(app, cx));
        }
        sections = sections.child(block);
    }

    let settings = Section::Settings;
    v_flex()
        .w(size::SIDE_PANEL_WIDTH)
        .h_full()
        .flex_none()
        .bg(theme.sidebar)
        .text_color(theme.sidebar_foreground)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .child(
            div()
                .id("side-panel-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(sections),
        )
        .child(
            div()
                .p_1()
                .border_t_1()
                .border_color(theme.sidebar_border)
                .child(
                    row("section-Settings".into(), app.section == settings, cx)
                        .child(
                            icon(settings.icon())
                                .size_4()
                                .text_color(theme.muted_foreground),
                        )
                        .child(settings.title())
                        .on_click(
                            cx.listener(move |app, _, _, cx| app.select_section(settings, cx)),
                        ),
                ),
        )
}

/// A clickable sidebar row, highlighted when `active`.
fn row(id: SharedString, active: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (accent, accent_fg) = (theme.sidebar_accent, theme.sidebar_accent_foreground);
    h_flex()
        .id(id)
        .w_full()
        .h(size::ROW_HEIGHT)
        .px_2()
        .gap_2()
        .rounded(theme.radius)
        .text_sm()
        .cursor_pointer()
        .when(active, |s| s.bg(accent).text_color(accent_fg))
        .when(!active, |s| s.hover(|s| s.bg(accent.opacity(0.6))))
}

/// The devices under the Devices heading, with category headings when there's more
/// than one category.
fn device_list(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let groups = app.store.by_category();
    let indent = size::SIDEBAR_INDENT;
    if groups.is_empty() {
        return v_flex().child(
            div()
                .pl(indent + px(8.))
                .h(size::ROW_HEIGHT)
                .flex()
                .items_center()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("No devices"),
        );
    }
    let show_categories = groups.len() > 1;
    let mut list = v_flex().gap_px().pl(indent);
    for (cat, devices) in groups {
        if show_categories {
            list = list.child(div().px_2().pt_2().pb_1().child(heading(cat, cx)));
        }
        for d in devices {
            let key = d.key.clone();
            let active = app.section == Section::Devices && app.selected.as_ref() == Some(&d.key);
            list = list.child(
                row(
                    SharedString::from(format!("device-{}", d.key.file_stem())),
                    active,
                    cx,
                )
                .child(
                    icon(device_icon(d.device_type()))
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(d.name().to_string()),
                )
                .on_click(cx.listener(move |app, _, _, cx| app.select_device(key.clone(), cx))),
            );
        }
    }
    list
}
