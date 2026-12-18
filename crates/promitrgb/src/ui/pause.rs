//! The pause control, shared by the sidebar rows, the device page header and the
//! right-click menu. See `crate::pausing` for what pausing does.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::*;
use promitrgb_core::device::DeviceKey;

use super::widgets::icon;
use crate::app::PromitApp;
use crate::pausing::{PauseState, Pending};

const PAUSE_ICON: &str = "icons/pause.svg";
const RESUME_ICON: &str = "icons/play.svg";

/// What a control says and does in each state: (label, tooltip, icon, resume?).
fn describe(state: &PauseState) -> (&'static str, SharedString, &'static str, bool) {
    match state {
        PauseState::Running => (
            "Pause",
            "Pause: OpenRGB lets go of this device, so other apps can control it".into(),
            PAUSE_ICON,
            false,
        ),
        PauseState::Paused => (
            "Resume",
            "Resume: PromitRGB controls this device again".into(),
            RESUME_ICON,
            true,
        ),
        PauseState::Busy(Pending::Pausing(_)) => ("Pausing…", "Pausing…".into(), PAUSE_ICON, false),
        PauseState::Busy(Pending::Resuming) => ("Resuming…", "Resuming…".into(), RESUME_ICON, true),
        PauseState::Unavailable(reason) => ("Pause", reason.clone().into(), PAUSE_ICON, false),
    }
}

/// Pauses or resumes, as the state offers.
fn act(key: DeviceKey, resume: bool, app: &mut PromitApp, cx: &mut Context<PromitApp>) {
    if resume {
        app.resume_device(key, cx);
    } else {
        app.pause_device(key, cx);
    }
}

/// How a control looks where it's placed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// An icon only (sidebar rows).
    Icon,
    /// Icon and text (the device page header).
    Labelled,
    /// Icon and text, outlined (the paused page).
    Outlined,
}

/// The control.
pub fn button(
    app: &PromitApp,
    key: &DeviceKey,
    id: &str,
    look: Look,
    cx: &mut Context<PromitApp>,
) -> AnyElement {
    let state = app.pause_state(key);
    let (label, tooltip, icon_path, resume) = describe(&state);
    let unavailable = matches!(state, PauseState::Unavailable(_));
    let key = key.clone();
    let mut button = Button::new(SharedString::from(id.to_string()))
        .ghost()
        .icon(icon(icon_path))
        .loading(matches!(state, PauseState::Busy(_)))
        .disabled(unavailable)
        .on_click(cx.listener(move |app, _, _, cx| {
            cx.stop_propagation();
            act(key.clone(), resume, app, cx);
        }));
    button = match look {
        Look::Icon => button.xsmall(),
        Look::Labelled => button.small().label(label),
        Look::Outlined => button.small().label(label).outline(),
    };
    if !unavailable {
        return button.tooltip(tooltip).into_any_element();
    }
    // A disabled button has no hover, so the reason goes on a wrapper.
    div()
        .id(SharedString::from(format!("{id}-why")))
        .child(button)
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .into_any_element()
}

/// The right-click menu's entry, for `state` (taken at render time: the menu is built
/// later, away from the app).
pub fn menu_item(
    menu: PopupMenu,
    state: &PauseState,
    key: &DeviceKey,
    app: WeakEntity<PromitApp>,
) -> PopupMenu {
    let (label, _, icon_path, resume) = describe(state);
    let key = key.clone();
    menu.item(
        PopupMenuItem::new(label)
            .icon(icon(icon_path))
            .disabled(!matches!(state, PauseState::Running | PauseState::Paused))
            .on_click(move |_, _, cx| {
                app.update(cx, |app, cx| act(key.clone(), resume, app, cx))
                    .ok();
            }),
    )
}
