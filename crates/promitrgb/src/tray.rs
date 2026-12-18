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

/// PromitRGB's mark, drawn rather than loaded: a ring of hues.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let c = size as f32 / 2.;
    let (outer, inner) = (c - 0.5, c * 0.5);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = (dx * dx + dy * dy).sqrt();
            // Soft edges: one pixel of falloff inside and out.
            let alpha = (outer - r + 0.5).clamp(0., 1.) * (r - inner + 0.5).clamp(0., 1.);
            let hue = (dy.atan2(dx).to_degrees() + 450.) % 360.;
            let [red, green, blue] = hue_rgb(hue);
            out.extend_from_slice(&[red, green, blue, (alpha * 255.).round() as u8]);
        }
    }
    out
}

/// Full saturation and value.
fn hue_rgb(h: f32) -> [u8; 3] {
    let f = |n: f32| {
        let k = (n + h / 60.) % 6.;
        let v = 1. - (k.min(4. - k).clamp(0., 1.));
        (v * 255.).round() as u8
    };
    [f(5.), f(3.), f(1.)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hues_are_primary_at_their_angles() {
        assert_eq!(hue_rgb(0.), [255, 0, 0]);
        assert_eq!(hue_rgb(120.), [0, 255, 0]);
        assert_eq!(hue_rgb(240.), [0, 0, 255]);
    }

    #[test]
    fn the_icon_is_a_ring() {
        let px = icon_rgba(ICON_SIZE);
        assert_eq!(px.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        let alpha = |x: u32, y: u32| px[((y * ICON_SIZE + x) * 4 + 3) as usize];
        assert_eq!(alpha(16, 16), 0, "hole in the middle");
        assert_eq!(alpha(0, 0), 0, "corners clear");
        assert_eq!(alpha(16, 3), 255, "ring is solid");
    }
}
