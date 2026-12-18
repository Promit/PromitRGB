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
    format!("PromitRGB - {}", shorten(view, TITLE_VIEW_MAX))
}

/// The longest the view part of the title gets, in characters.
const TITLE_VIEW_MAX: usize = 40;

/// `text` cut to at most `max` characters, at a word boundary where there is one, with
/// "…" when anything was cut.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max - 1).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if i > max / 2 => &cut[..i],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end())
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

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn shortens_long_names_at_a_word() {
        assert_eq!(shorten("Devices", 40), "Devices");
        let s = shorten("Logitech G815 RGB Mechanical Gaming Keyboard", 40);
        assert_eq!(s, "Logitech G815 RGB Mechanical Gaming…");
        assert!(s.chars().count() <= 40);
        assert_eq!(shorten("Averyveryverylongsingleword", 10), "Averyvery…");
    }
}
