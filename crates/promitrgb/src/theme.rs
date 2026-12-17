//! PromitRGB's themes on top of the component library's theme system.
//!
//! Our own light and dark themes are built in (`themes/promitrgb.json`). Users can drop
//! more theme files (the gpui-kit theme format) into `<config>/themes` and pick them by
//! name in settings. "System" follows the operating system's light or dark setting.

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Window};
use promitrgb_core::settings::{Settings, ThemeChoice};

const BUILT_IN: &str = include_str!("../themes/promitrgb.json");
pub const LIGHT: &str = "PromitRGB Light";
pub const DARK: &str = "PromitRGB Dark";

/// Registers the built-in themes and any in the user's themes folder. Call once at start.
pub fn init(cx: &mut App, settings: &Settings) {
    if let Err(e) = ThemeRegistry::global_mut(cx).load_themes_from_str(BUILT_IN) {
        log::error!("built-in themes failed to load: {e}");
    }
    let dir = promitrgb_core::settings::config_dir().join("themes");
    if dir.is_dir() {
        let settings = settings.clone();
        // Reloads (and re-applies) whenever a file in the folder changes.
        if let Err(e) = ThemeRegistry::watch_dir(dir, cx, move |cx| apply(&settings, None, cx)) {
            log::warn!("could not watch the themes folder: {e}");
        }
    }
    apply(settings, None, cx);
}

fn find(cx: &App, name: &str) -> Option<Rc<ThemeConfig>> {
    ThemeRegistry::global(cx).themes().get(name).cloned()
}

/// Applies the theme choice from settings. With a window, "System" reads that window's
/// appearance (more reliable on Linux); without one, the app's.
pub fn apply(settings: &Settings, window: Option<&mut Window>, cx: &mut App) {
    let light = settings
        .light_theme
        .as_deref()
        .and_then(|n| find(cx, n))
        .or_else(|| find(cx, LIGHT));
    let dark = settings
        .dark_theme
        .as_deref()
        .and_then(|n| find(cx, n))
        .or_else(|| find(cx, DARK));
    Theme::update(cx, |t| {
        if let Some(l) = light {
            t.light_theme = l;
        }
        if let Some(d) = dark {
            t.dark_theme = d;
        }
    });
    match settings.theme {
        ThemeChoice::System => Theme::sync_system_appearance(window, cx),
        ThemeChoice::Light => Theme::change(ThemeMode::Light, window, cx),
        ThemeChoice::Dark => Theme::change(ThemeMode::Dark, window, cx),
    }
}
