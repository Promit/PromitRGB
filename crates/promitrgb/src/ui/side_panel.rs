//! The list panel beside the activity bar. For Devices: devices grouped by category.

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
    let body: AnyElement = match app.section {
        Section::Devices => device_list(app, cx).into_any_element(),
        other => div()
            .p_3()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(format!("{} will appear here.", other.title()))
            .into_any_element(),
    };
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
                .px_3()
                .pt_3()
                .pb_2()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(app.section.title()),
        )
        .child(
            div()
                .id("side-panel-scroll")
                .flex_1()
                .overflow_y_scroll()
                .child(body),
        )
}

fn device_list(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let groups = app.store.by_category();
    if groups.is_empty() {
        return v_flex()
            .p_3()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child("No devices.");
    }
    let mut list = v_flex().px_1().gap_3();
    for (cat, devices) in groups {
        let mut group = v_flex()
            .gap_px()
            .child(div().px_2().pb_1().child(heading(cat, cx)));
        for d in devices {
            let key = d.key.clone();
            let active = app.selected.as_ref() == Some(&d.key);
            group = group.child(
                h_flex()
                    .id(SharedString::from(format!("device-{}", d.key.file_stem())))
                    .h(size::ROW_HEIGHT)
                    .px_2()
                    .gap_2()
                    .rounded(theme.radius)
                    .text_sm()
                    .cursor_pointer()
                    .when(active, |s| {
                        s.bg(theme.sidebar_accent)
                            .text_color(theme.sidebar_accent_foreground)
                    })
                    .when(!active, |s| {
                        s.hover(|s| s.bg(theme.sidebar_accent.opacity(0.6)))
                    })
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
        list = list.child(group);
    }
    list
}
