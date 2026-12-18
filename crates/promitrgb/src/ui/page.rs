//! The main area: the page for the selected section.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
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
            None if app.selected.as_ref().is_some_and(|k| app.is_paused(k)) => paused_page(app, cx),
            None if app.store.devices().is_empty() => no_devices(app, cx),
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

/// A paused device's page: what pausing means, and the way back.
fn paused_page(app: &PromitApp, cx: &mut Context<PromitApp>) -> AnyElement {
    let Some(key) = app.selected.clone() else {
        return div().into_any_element();
    };
    let theme = cx.theme().clone();
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .child(
            icon("icons/circle-pause.svg")
                .size_10()
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} is paused", key.name)),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(
                    "OpenRGB has let go of it, so other apps can control its lighting. \
                     Resume to control it here again.",
                ),
        )
        .child(super::pause::button(
            app,
            &key,
            "paused-resume",
            super::pause::Look::Outlined,
            cx,
        ))
        .into_any_element()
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
        .child(window_section(app, cx))
        .child(server_section(app, cx))
        .child(super::drivers::section(app, cx))
        .child(layout_files_section(app, cx))
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(format!(
                    "Settings folder: {}",
                    promitrgb_core::settings::config_dir().display()
                )),
        )
}

fn field_row(label: &'static str, field: impl IntoElement, cx: &App) -> impl IntoElement {
    h_flex()
        .gap(size::SECTION_GAP)
        .items_center()
        .child(
            div()
                .w(size::SETTINGS_LABEL)
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().w(size::SETTINGS_FIELD).child(field))
}

fn window_section(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let tray = crate::shell::has_tray(cx);
    let this = cx.entity().downgrade();
    let sign_in_this = this.clone();
    let muted = cx.theme().muted_foreground;
    let sign_in_note = if !app.live {
        Some("Not available with demo devices.".to_string())
    } else if let Some(e) = &app.sign_in_error {
        Some(format!("Couldn't change it: {e}"))
    } else if app.start_at_sign_in.is_none() {
        Some("Couldn't read whether PromitRGB starts at sign-in.".to_string())
    } else {
        None
    };
    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading("Window", cx))
        .child(
            Checkbox::new("close-to-tray")
                .checked(tray && app.settings.close_to_tray)
                .disabled(!tray)
                .label("Keep running in the tray when the window is closed")
                .on_click(move |checked: &bool, _, cx| {
                    let on = *checked;
                    this.update(cx, |app, cx| app.set_close_to_tray(on, cx))
                        .ok();
                }),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(if tray {
                    "Presets are kept on devices while the window is closed. \
                     Quit here or from the tray icon's menu."
                } else {
                    "No system tray was found, so closing the window quits."
                }),
        )
        .child(
            Checkbox::new("start-at-sign-in")
                .checked(app.start_at_sign_in == Some(true))
                .disabled(!app.live || app.start_at_sign_in.is_none())
                .label(if tray {
                    "Start PromitRGB in the tray when I sign in"
                } else {
                    "Start PromitRGB when I sign in"
                })
                .on_click(move |checked: &bool, _, cx| {
                    let on = *checked;
                    sign_in_this
                        .update(cx, |app, cx| app.set_start_at_sign_in(on, cx))
                        .ok();
                }),
        )
        .when_some(sign_in_note, |el, note| {
            el.child(div().text_xs().text_color(muted).child(note))
        })
        .child(
            h_flex().child(
                Button::new("quit-app")
                    .label("Quit PromitRGB")
                    .icon(icon("icons/power.svg"))
                    .small()
                    .outline()
                    .on_click(|_, _, cx| cx.quit()),
            ),
        )
}

fn server_section(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let launch = app.settings.launch_server;
    let this = cx.entity().downgrade();
    let changed = app.server_fields_changed(cx);
    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading("OpenRGB server", cx))
        .child(field_row(
            "Address",
            Input::new(&app.address_input).small(),
            cx,
        ))
        .child(field_row(
            "OpenRGB program",
            Input::new(&app.path_input).small(),
            cx,
        ))
        .child(field_row(
            "",
            Checkbox::new("launch-server")
                .checked(launch)
                .label("Start OpenRGB when no server is running")
                .on_click(move |checked: &bool, _, cx| {
                    let on = *checked;
                    this.update(cx, |app, cx| app.set_launch_server(on, cx))
                        .ok();
                }),
            cx,
        ))
        .child(field_row(
            "",
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    Button::new("server-apply")
                        .label(if changed {
                            "Apply and reconnect"
                        } else {
                            "Reconnect"
                        })
                        .small()
                        .when(changed, |b| b.primary())
                        .disabled(!app.live)
                        .on_click(
                            cx.listener(|app, _, window, cx| app.apply_server_settings(window, cx)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(if app.live {
                            "A server PromitRGB started is stopped first; others are left running."
                        } else {
                            "Showing demo devices (--mock)."
                        }),
                ),
            cx,
        ))
}

/// Shown on the Devices page when there's nothing to show: why, and what to do.
pub fn no_devices(app: &PromitApp, cx: &mut Context<PromitApp>) -> AnyElement {
    use promitrgb_core::backend::ConnectionStatus as S;
    let (title, text, show_settings) = match &app.store.status {
        S::Connecting => ("Connecting to OpenRGB…", String::new(), false),
        S::StartingServer => (
            "Starting OpenRGB…",
            "OpenRGB is looking for devices. This can take a little while.".to_string(),
            false,
        ),
        S::Connected { .. } => match app.store.detection {
            Some(p) if p < 100 => ("Looking for devices…", format!("OpenRGB is {p}% through detection."), false),
            _ => (
                "No devices",
                "OpenRGB found no devices it can control. Check that their drivers are on in Settings.".to_string(),
                true,
            ),
        },
        S::Disconnected { reason } => (
            "Can't reach OpenRGB",
            format!(
                "{reason}. PromitRGB needs OpenRGB 1.1 or later, either running as a server or installed so PromitRGB can start it. It tries again every few seconds."
            ),
            true,
        ),
    };
    let theme = cx.theme().clone();
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(size::SMALL_GAP)
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .max_w(size::SETTINGS_FIELD)
                .text_sm()
                .text_center()
                .text_color(theme.muted_foreground)
                .child(text),
        )
        .when(show_settings, |s| {
            s.child(
                Button::new("open-settings")
                    .label("Server settings")
                    .small()
                    .outline()
                    .on_click(
                        cx.listener(|app, _, _, cx| app.select_section(Section::Settings, cx)),
                    ),
            )
        })
        .into_any_element()
}

fn layout_files_section(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let lf = &app.layout_files;
    let dir =
        promitrgb_core::layout_file::LayoutFiles::dir(&promitrgb_core::settings::config_dir());
    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading("Layout files", cx))
        .child(
            div().text_sm().text_color(theme.muted_foreground).child(format!(
                "Hand-made keyboard drawings, used instead of the generated ones. {} loaded from {}. Start one with \"Save as layout file\" under a keyboard.",
                match lf.files.len() {
                    1 => "1 file".to_string(),
                    n => format!("{n} files"),
                },
                dir.display()
            )),
        )
        .children(lf.errors.iter().map(|(p, e)| {
            div().text_sm().text_color(theme.danger).child(format!(
                "{}: {e}",
                p.file_name().unwrap_or_default().to_string_lossy()
            ))
        }))
        .child(
            h_flex().child(
                Button::new("layouts-reload")
                    .label("Reload layout files")
                    .small()
                    .outline()
                    .on_click(cx.listener(|app, _, _, cx| app.reload_layout_files(cx))),
            ),
        )
}
