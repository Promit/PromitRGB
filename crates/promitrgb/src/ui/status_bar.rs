//! The strip along the bottom: connection state and device count.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::backend::ConnectionStatus;

use super::style::size;
use super::widgets::icon;
use crate::app::PromitApp;

pub fn render(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let (ic, text, color) = match &app.store.status {
        ConnectionStatus::Connecting => (
            "icons/plug.svg",
            "Connecting…".to_string(),
            theme.muted_foreground,
        ),
        ConnectionStatus::StartingServer => (
            "icons/server.svg",
            "Starting OpenRGB…".to_string(),
            theme.muted_foreground,
        ),
        ConnectionStatus::Connected { server } => (
            "icons/plug.svg",
            format!("Connected to {server}"),
            theme.success,
        ),
        ConnectionStatus::Disconnected { reason } => {
            ("icons/unplug.svg", reason.clone(), theme.danger)
        }
    };
    let n = app.store.devices().len();
    h_flex()
        .h(size::STATUS_BAR_HEIGHT)
        .flex_none()
        .px_3()
        .gap_3()
        .text_xs()
        .bg(theme.status_bar)
        .border_t_1()
        .border_color(theme.status_bar_border)
        .text_color(theme.muted_foreground)
        .child(
            h_flex()
                .gap_1()
                .child(icon(ic).size_3().text_color(color))
                .child(text),
        )
        .when_some(app.store.detection, |s, p| {
            s.child(format!("Detecting devices… {p}%"))
        })
        .child(div().flex_1())
        .when_some(app.store.errors.last(), |s, e| {
            s.child(div().text_color(theme.warning).truncate().child(e.clone()))
        })
        .child(format!("{n} device{}", if n == 1 { "" } else { "s" }))
}
