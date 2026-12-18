//! The tray icon: open the window, or quit. Clicks arrive on the tray's own callbacks and
//! are passed to the app over a channel, so nothing runs while the icon is idle.

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// What a click on the tray (or a later launch) asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Quit,
}

/// Keeps the icon in the tray while held.
pub struct Tray {
    _icon: TrayIcon,
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray").finish_non_exhaustive()
    }
}

impl Tray {
    /// Puts the icon in the tray, sending clicks to `actions`. `None` when there is no
    /// tray to put it in (or it couldn't be made): then closing the window must quit.
    pub fn new(actions: async_channel::Sender<TrayAction>) -> Option<Self> {
        let open = MenuItem::with_id(MenuId::new("open"), "Open PromitRGB", true, None);
        let quit = MenuItem::with_id(MenuId::new("quit"), "Quit PromitRGB", true, None);
        let menu = Menu::new();
        if let Err(e) = menu.append_items(&[&open, &PredefinedMenuItem::separator(), &quit]) {
            log::warn!("tray menu: {e}");
            return None;
        }
        let tx = actions.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let action = match e.id().as_ref() {
                "open" => TrayAction::Show,
                "quit" => TrayAction::Quit,
                _ => return,
            };
            let _ = tx.try_send(action);
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            let show = matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if show {
                let _ = actions.try_send(TrayAction::Show);
            }
        }));
        let icon = match Icon::from_rgba(icon_rgba(ICON_SIZE), ICON_SIZE, ICON_SIZE) {
            Ok(i) => i,
            Err(e) => {
                log::warn!("tray icon image: {e}");
                return None;
            }
        };
        match TrayIconBuilder::new()
            .with_tooltip("PromitRGB")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            // The left click opens the window; the menu is on the right click.
            .with_menu_on_left_click(false)
            .build()
        {
            Ok(icon) => {
                log::info!("tray icon added");
                Some(Self { _icon: icon })
            }
            Err(e) => {
                log::warn!("no tray icon: {e}");
                None
            }
        }
    }
}

const ICON_SIZE: u32 = 32;

/// PromitRGB's mark (`assets/promitrgb.svg`): six lights, red green blue twice over,
/// around a grey gear.
pub const MARK_SVG: &[u8] = include_bytes!("../assets/promitrgb.svg");

/// The mark as `size` x `size` straight (not premultiplied) RGBA.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let tree = resvg::usvg::Tree::from_data(MARK_SVG, &resvg::usvg::Options::default())
        .expect("the mark is valid SVG");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).expect("non-zero size");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(px: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn the_mark_renders_as_lights_around_a_gear() {
        let px = icon_rgba(64);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_eq!(pixel(&px, 64, 32, 32)[3], 0, "hole in the middle");
        assert_eq!(pixel(&px, 64, 0, 0)[3], 0, "corners clear");
        // The top light and the one opposite are both red.
        assert_eq!(pixel(&px, 64, 32, 8), [0xe8, 0x3a, 0x3a, 255]);
        assert_eq!(pixel(&px, 64, 32, 56), [0xe8, 0x3a, 0x3a, 255]);
        // The gear between the hole and the teeth.
        assert_eq!(pixel(&px, 64, 40, 32), [0x9a, 0x9a, 0x9a, 255]);
        // Small sizes work too.
        assert_eq!(
            icon_rgba(ICON_SIZE).len(),
            (ICON_SIZE * ICON_SIZE * 4) as usize
        );
    }

    /// Writes PNG previews to the folder in PROMITRGB_ICON_PREVIEW.
    #[test]
    #[ignore]
    fn write_icon_preview() {
        let dir = std::path::PathBuf::from(std::env::var("PROMITRGB_ICON_PREVIEW").unwrap());
        for size in [16, 24, 32, 256] {
            let tree =
                resvg::usvg::Tree::from_data(MARK_SVG, &resvg::usvg::Options::default()).unwrap();
            let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).unwrap();
            let s = size as f32 / tree.size().width();
            resvg::render(
                &tree,
                resvg::tiny_skia::Transform::from_scale(s, s),
                &mut pixmap.as_mut(),
            );
            pixmap
                .save_png(dir.join(format!("icon-{size}.png")))
                .unwrap();
        }
    }
}
