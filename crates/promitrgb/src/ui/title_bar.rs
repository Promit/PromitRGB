//! The window's title bar, drawn by us so it matches the theme.

use gpui_kit::component::{ActiveTheme as _, TitleBar};
use gpui_kit::*;

use crate::app::PromitApp;

/// The window's title, as drawn here and given to the system (taskbar, Alt+Tab): the
/// device on screen in Devices, else the section.
pub fn title(app: &PromitApp) -> String {
    let view = match (app.section, &app.selected) {
        (crate::app::Section::Devices, Some(key)) => key.name.as_str(),
        (section, _) => section.title(),
    };
    format!("PromitRGB — {view}")
}

pub fn render(
    app: &PromitApp,
    _window: &mut Window,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let theme = cx.theme();
    TitleBar::new()
        .bg(theme.title_bar)
        .border_b_1()
        .border_color(theme.title_bar_border)
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(title(app)),
        )
}
