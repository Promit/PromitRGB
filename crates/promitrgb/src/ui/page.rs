//! The main area: the page for the selected section.

use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, v_flex};
use gpui_kit::*;
use promitrgb_core::settings::ThemeChoice;

use super::style::size;
use super::widgets::{heading, icon};
use crate::app::{PromitApp, Section};

pub fn render(
    app: &mut PromitApp,
    window: &mut Window,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let body: AnyElement = match app.section {
        Section::Devices => match app.shown_device().cloned() {
            Some(d) => super::device_page::render(app, &d, window, cx).into_any_element(),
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

pub fn page() -> Div {
    v_flex().p(size::PAGE_PADDING).gap(size::SECTION_GAP)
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
