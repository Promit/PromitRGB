//! Small building blocks shared by the views.

use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::*;

/// An icon from PromitRGB's own set (`assets/icons`) or the library's.
pub fn icon(path: &'static str) -> Icon {
    Icon::empty().path(path)
}

/// A section heading on a page.
pub fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text.into().to_uppercase())
}
