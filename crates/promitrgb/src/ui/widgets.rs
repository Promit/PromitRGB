//! Small building blocks shared by the views.

use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::*;
use promitrgb_core::Color;

use super::style::{led, size};

/// An icon from PromitRGB's own set (`assets/icons`) or the library's.
pub fn icon(path: &'static str) -> Icon {
    Icon::empty().path(path)
}

/// A small square showing one colour.
#[allow(dead_code)] // palette (M5)
pub fn swatch(c: Color, cx: &App) -> Div {
    div()
        .size(size::SWATCH)
        .flex_none()
        .rounded(px(3.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(led(c))
}

/// A section heading on a page.
pub fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text.into().to_uppercase())
}
