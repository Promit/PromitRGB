//! The icon strip on the far left: one button per section, Settings at the bottom.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, v_flex};
use gpui_kit::*;

use super::style::size;
use super::widgets::icon;
use crate::app::{PromitApp, Section};

fn section_icon(s: Section) -> &'static str {
    match s {
        Section::Devices => "icons/keyboard.svg",
        Section::Profiles => "icons/bookmark.svg",
        Section::Games => "icons/gamepad-2.svg",
        Section::Settings => "icons/settings.svg",
    }
}

fn button(app: &PromitApp, s: Section, cx: &mut Context<PromitApp>) -> Button {
    Button::new(SharedString::from(format!("activity-{}", s.title())))
        .ghost()
        .icon(icon(section_icon(s)).size(size::ACTIVITY_ICON))
        .tooltip(s.title())
        .selected(app.section == s)
        .on_click(cx.listener(move |app, _, _, cx| app.select_section(s, cx)))
}

pub fn render(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    v_flex()
        .w(size::ACTIVITY_BAR_WIDTH)
        .h_full()
        .flex_none()
        .items_center()
        .py_2()
        .gap_1()
        .bg(theme.sidebar)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .children(Section::TOP.map(|s| button(app, s, cx)))
        .child(div().flex_1())
        .child(button(app, Section::Settings, cx))
}
