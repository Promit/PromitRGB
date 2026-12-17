//! The main area: the page for the selected section.

use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, h_flex, v_flex};
use gpui_kit::*;
use promitrgb_core::device::Device;
use promitrgb_core::settings::ThemeChoice;

use super::side_panel::device_icon;
use super::style::size;
use super::widgets::{heading, icon, swatch};
use crate::app::{PromitApp, Section};

pub fn render(
    app: &PromitApp,
    window: &mut Window,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let _ = window;
    let body: AnyElement = match app.section {
        Section::Devices => match app.selected.as_ref().and_then(|k| app.store.by_key(k)) {
            Some(d) => device_page(d, cx).into_any_element(),
            None => empty(
                "No device selected",
                "Devices found by OpenRGB appear on the left.",
                cx,
            )
            .into_any_element(),
        },
        Section::Profiles => empty(
            "Profiles",
            "Coming later: lighting for every device, saved together.",
            cx,
        )
        .into_any_element(),
        Section::Games => {
            empty("Games", "Coming later: lighting that reacts to games.", cx).into_any_element()
        }
        Section::Settings => settings_page(app, cx).into_any_element(),
    };
    div()
        .id("page-scroll")
        .size_full()
        .overflow_y_scroll()
        .child(body)
}

fn empty(title: &str, text: &str, cx: &App) -> impl IntoElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_1()
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text.to_string()),
        )
}

fn page() -> Div {
    v_flex().p(size::PAGE_PADDING).gap(size::SECTION_GAP)
}

fn device_page(d: &Device, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let c = &d.controller;
    let mode = usize::try_from(c.active_mode)
        .ok()
        .and_then(|i| c.modes.get(i))
        .map(|m| m.name.clone())
        .unwrap_or_default();
    let header = h_flex()
        .gap_3()
        .child(
            icon(device_icon(d.device_type()))
                .size_8()
                .text_color(theme.muted_foreground),
        )
        .child(
            v_flex()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(d.name().to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "{} · {} LEDs · mode: {mode}",
                            c.vendor,
                            d.led_count()
                        )),
                ),
        );
    let mut zones = v_flex().gap(size::SECTION_GAP);
    let starts = c.zone_start_indices();
    for (zi, z) in c.zones.iter().enumerate() {
        let start = starts[zi];
        let end = (start + z.leds_count as usize).min(c.colors.len());
        let swatches = h_flex()
            .flex_wrap()
            .gap_1()
            .children(c.colors[start..end].iter().map(|col| swatch(*col, cx)));
        zones = zones.child(
            v_flex()
                .gap(size::SMALL_GAP)
                .child(heading(
                    format!("{} · {} LEDs", z.shown_name(), z.leds_count),
                    cx,
                ))
                .child(swatches),
        );
    }
    page().child(header).child(zones)
}

fn settings_page(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let choice = app.settings.theme;
    let theme_button = |id: &'static str,
                        label: &'static str,
                        ic: &'static str,
                        value: ThemeChoice,
                        cx: &mut Context<PromitApp>| {
        Button::new(id)
            .label(label)
            .icon(icon(ic))
            .selected(choice == value)
            .on_click(cx.listener(move |app, _, window, cx| app.set_theme(value, window, cx)))
    };
    page()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Settings"),
        )
        .child(
            v_flex()
                .gap(size::SMALL_GAP)
                .child(heading("Appearance", cx))
                .child(
                    ButtonGroup::new("theme-choice")
                        .outline()
                        .child(theme_button(
                            "theme-system",
                            "System",
                            "icons/monitor.svg",
                            ThemeChoice::System,
                            cx,
                        ))
                        .child(theme_button(
                            "theme-light",
                            "Light",
                            "icons/sun.svg",
                            ThemeChoice::Light,
                            cx,
                        ))
                        .child(theme_button(
                            "theme-dark",
                            "Dark",
                            "icons/moon.svg",
                            ThemeChoice::Dark,
                            cx,
                        )),
                ),
        )
        .child(
            v_flex()
                .gap(size::SMALL_GAP)
                .child(heading("OpenRGB server", cx))
                .child(
                    div()
                        .text_sm()
                        .child(format!("Address: {}", app.settings.server_address)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "Settings folder: {}",
                            promitrgb_core::settings::config_dir().display()
                        )),
                ),
        )
}
