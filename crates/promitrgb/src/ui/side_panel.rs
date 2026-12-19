//! The sidebar: one list with a heading per section (Devices, Profiles, Games) and the
//! section's items under it, and Settings across the bottom.

use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use orgb_proto::DeviceType;
use promitrgb_core::device::{Device, DeviceKey, category_name, category_rank};
use promitrgb_core::settings::PausedDevice;

use super::style::size;
use super::widgets::{heading, icon};
use crate::app::{PromitApp, Section};
use crate::pausing::PauseState;

pub fn device_icon(t: DeviceType) -> &'static str {
    use DeviceType as T;
    match t {
        T::Keyboard | T::Keypad => "icons/keyboard.svg",
        T::Mouse | T::Mousemat => "icons/mouse.svg",
        T::Headset | T::HeadsetStand | T::Microphone | T::Speaker => "icons/headphones.svg",
        T::LedStrip | T::Light => "icons/lightbulb.svg",
        T::Gamepad => "icons/gamepad-2.svg",
        _ => "icons/cpu.svg",
    }
}

/// `width` kept between the sidebar's limits, and narrower when the window can't fit it
/// beside the page's minimum width.
pub fn clamp_width(width: Pixels, window: &Window) -> Pixels {
    let room = window.viewport_size().width - size::PAGE_MIN_WIDTH;
    let max = size::SIDE_PANEL_MAX_WIDTH
        .min(room)
        .max(size::SIDE_PANEL_MIN_WIDTH);
    width.clamp(size::SIDE_PANEL_MIN_WIDTH, max)
}

/// The sidebar's width now: the user's, or the default, fitted to the window.
pub fn width(app: &PromitApp, window: &Window) -> Pixels {
    let wanted = app
        .settings
        .sidebar_width
        .map_or(size::SIDE_PANEL_WIDTH, |w| px(w as f32));
    clamp_width(wanted, window)
}

pub fn render(
    app: &PromitApp,
    window: &mut Window,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut sections = v_flex().px_1().py_2().gap_3();
    for s in Section::TOP {
        // A section's heading is highlighted when its own page is shown, not one of its items.
        let active = app.section == s
            && !(s == Section::Devices && app.selected.is_some())
            && !(s == Section::Profiles && app.selected_profile.is_some());
        let mut block = v_flex().gap_px().child(
            row(
                SharedString::from(format!("section-{}", s.title())),
                active,
                cx,
            )
            .font_weight(FontWeight::MEDIUM)
            .child(icon(s.icon()).size_4().text_color(theme.muted_foreground))
            .child(s.title())
            .on_click(cx.listener(move |app, _, _, cx| app.select_section(s, cx))),
        );
        if s == Section::Devices {
            block = block.child(device_list(app, cx));
        }
        if s == Section::Profiles {
            block = block.child(profile_list(app, cx));
        }
        sections = sections.child(block);
    }

    let settings = Section::Settings;
    v_flex()
        .relative()
        .w(width(app, window))
        .h_full()
        .flex_none()
        .bg(theme.sidebar)
        .text_color(theme.sidebar_foreground)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .child(
            div()
                .id("side-panel-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(sections),
        )
        .child(
            div()
                .p_1()
                .border_t_1()
                .border_color(theme.sidebar_border)
                .child(
                    row("section-Settings".into(), app.section == settings, cx)
                        .child(
                            icon(settings.icon())
                                .size_4()
                                .text_color(theme.muted_foreground),
                        )
                        .child(settings.title())
                        .on_click(
                            cx.listener(move |app, _, _, cx| app.select_section(settings, cx)),
                        ),
                ),
        )
        .child(resize_handle(app, cx))
}

/// The grab area along the inside of the sidebar's right edge. A line shows while it's hovered or
/// dragged; double-click restores the default width.
fn resize_handle(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let line = cx.theme().ring;
    let resizing = app.sidebar_resizing;
    // While dragging, follow the pointer anywhere in the window until release.
    let follow = resizing.then(|| {
        let entity = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let e = entity.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    e.update(cx, |app, cx| {
                        if ev.pressed_button == Some(MouseButton::Left) {
                            app.resize_sidebar(ev.position.x, window, cx);
                        } else {
                            app.end_sidebar_resize(cx);
                        }
                    });
                });
                let e = entity.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        e.update(cx, |app, cx| app.end_sidebar_resize(cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    });
    div()
        .id("sidebar-resize")
        .absolute()
        .top_0()
        .bottom_0()
        // Inside the sidebar: the page, drawn after it, would cover anything past its edge.
        .right_0()
        .w(size::SIDE_PANEL_HANDLE)
        .flex()
        .justify_end()
        .cursor(CursorStyle::ResizeLeftRight)
        .group("sidebar-resize")
        .child(
            div()
                .w(size::SIDE_PANEL_HANDLE_LINE)
                .h_full()
                .when(resizing, |s| s.bg(line))
                .group_hover("sidebar-resize", |s| s.bg(line)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    app.settings.sidebar_width = None;
                    app.save_settings();
                } else {
                    app.sidebar_resizing = true;
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .children(follow)
}

/// A clickable sidebar row, highlighted when `active`.
fn row(id: SharedString, active: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (accent, accent_fg) = (theme.sidebar_accent, theme.sidebar_accent_foreground);
    h_flex()
        .id(id)
        .w_full()
        .h(size::ROW_HEIGHT)
        .px_2()
        .gap_2()
        .rounded(theme.radius)
        .text_sm()
        .cursor_pointer()
        .when(active, |s| s.bg(accent).text_color(accent_fg))
        .when(!active, |s| s.hover(|s| s.bg(accent.opacity(0.6))))
}

/// The profiles under the Profiles heading, the ones in effect marked.
fn profile_list(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut list = v_flex().gap_px().pl(size::SIDEBAR_INDENT);
    for p in app.profiles.iter() {
        let name = p.name.clone();
        let active =
            app.section == Section::Profiles && app.selected_profile.as_deref() == Some(&name);
        let in_effect = app.profile_in_effect(p);
        list = list.child(
            row(
                SharedString::from(format!(
                    "profile-{}",
                    promitrgb_core::profiles::file_stem(&name)
                )),
                active,
                cx,
            )
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .when(in_effect, |r| {
                r.child(
                    Icon::new(IconName::Check)
                        .size_3p5()
                        .text_color(theme.muted_foreground),
                )
            })
            .on_click(cx.listener(move |app, _, _, cx| app.select_profile(Some(name.clone()), cx))),
        );
    }
    list
}

/// One sidebar entry under Devices: a device the server lists, or a paused one it
/// doesn't (it let go of it).
enum Entry<'a> {
    Live(&'a Device),
    Released(&'a PausedDevice),
}

impl Entry<'_> {
    fn key(&self) -> &DeviceKey {
        match self {
            Entry::Live(d) => &d.key,
            Entry::Released(p) => &p.key,
        }
    }

    fn name(&self) -> &str {
        match self {
            Entry::Live(d) => d.name(),
            Entry::Released(p) => &p.key.name,
        }
    }

    fn device_type(&self) -> DeviceType {
        match self {
            Entry::Live(d) => d.device_type(),
            Entry::Released(p) => p.device_type,
        }
    }
}

/// The devices under the Devices heading, paused ones included, with category headings
/// when there's more than one category.
fn device_list(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut entries: Vec<Entry> = app.store.devices().iter().map(Entry::Live).collect();
    entries.extend(app.released_devices().map(Entry::Released));
    entries.sort_by(|a, b| {
        category_rank(a.device_type())
            .cmp(&category_rank(b.device_type()))
            .then_with(|| a.name().cmp(b.name()))
    });
    let indent = size::SIDEBAR_INDENT;
    if entries.is_empty() {
        return v_flex().child(
            div()
                .pl(indent + px(8.))
                .h(size::ROW_HEIGHT)
                .flex()
                .items_center()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("No devices"),
        );
    }
    let categories = {
        let mut c: Vec<&str> = entries
            .iter()
            .map(|e| category_name(e.device_type()))
            .collect();
        c.dedup();
        c
    };
    let show_categories = categories.len() > 1;
    let mut list = v_flex().gap_px().pl(indent);
    let mut last_category = None;
    for entry in entries {
        let category = category_name(entry.device_type());
        if show_categories && last_category != Some(category) {
            list = list.child(div().px_2().pt_2().pb_1().child(heading(category, cx)));
        }
        last_category = Some(category);
        list = list.child(device_row(app, &entry, cx));
    }
    list
}

/// A device's row: icon, name, and the pause control (shown on hover, or always while
/// paused or busy). Right-click for the same as a menu.
fn device_row(app: &PromitApp, entry: &Entry, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let key = entry.key().clone();
    let stem = key.file_stem();
    let released = matches!(entry, Entry::Released(_));
    let active = app.section == Section::Devices && app.selected.as_ref() == Some(&key);
    let state = app.pause_state(&key);
    let always = released || matches!(state, PauseState::Busy(_));
    let group = SharedString::from(format!("device-row-{stem}"));
    let weak = cx.entity().downgrade();
    let select = key.clone();
    let menu_key = key.clone();
    row(SharedString::from(format!("device-{stem}")), active, cx)
        .group(group.clone())
        .child(
            icon(device_icon(entry.device_type()))
                .size_4()
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(released, |s| s.text_color(theme.muted_foreground))
                .child(entry.name().to_string()),
        )
        .child(
            div()
                .flex_none()
                .when(!always, |s| {
                    s.opacity(0.).group_hover(group, |s| s.opacity(1.))
                })
                .child(super::pause::button(
                    app,
                    &key,
                    &format!("pause-{stem}"),
                    super::pause::Look::Icon,
                    cx,
                )),
        )
        .on_click(cx.listener(move |app, _, _, cx| app.select_device(select.clone(), cx)))
        .context_menu(move |menu, _, _| {
            super::pause::menu_item(menu, &state, &menu_key, weak.clone())
        })
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn narrowest_sidebar_and_page_fit_the_minimum_window() {
        assert!(size::SIDE_PANEL_MIN_WIDTH + size::PAGE_MIN_WIDTH <= size::WINDOW_MIN_WIDTH);
        assert!(size::SIDE_PANEL_MIN_WIDTH <= size::SIDE_PANEL_WIDTH);
        assert!(size::SIDE_PANEL_WIDTH <= size::SIDE_PANEL_MAX_WIDTH);
    }
}
