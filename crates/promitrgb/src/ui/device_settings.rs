//! The device's own settings (DPI, polling rate and the like), drawn from whatever its
//! driver describes: a row of choices for a list, a stepper with a typed value for a
//! number range, a switch for on/off, plain text for the rest.

use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::input::Input;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::*;
use promitrgb_core::device_settings::{Setting, SettingKind, SettingValue};

use super::style::size;
use super::widgets::heading;
use crate::app::PromitApp;

pub fn render(
    app: &PromitApp,
    settings: &[Setting],
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut rows = v_flex().gap(size::SECTION_GAP);
    for (i, s) in settings.iter().enumerate() {
        let control = control(app, i, s, cx);
        let mut row = v_flex().gap_1().child(
            h_flex()
                .gap_3()
                .items_center()
                .flex_wrap()
                .child(
                    div()
                        .w(px(150.))
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(s.title.clone()),
                )
                .child(control),
        );
        if !s.description.is_empty() {
            row = row.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(s.description.clone()),
            );
        }
        rows = rows.child(row);
    }
    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading("Device settings", cx))
        .child(rows)
}

fn control(app: &PromitApp, i: usize, s: &Setting, cx: &mut Context<PromitApp>) -> AnyElement {
    let theme = cx.theme().clone();
    match (&s.kind, &s.value) {
        (SettingKind::StringChoice(list), SettingValue::Text(v)) => {
            let mut g = ButtonGroup::new(("setting", i)).outline().small();
            for (j, choice) in list.iter().enumerate() {
                let key = s.key.clone();
                let value = SettingValue::Text(choice.clone());
                g = g.child(
                    Button::new(("choice", j))
                        .label(choice.clone())
                        .selected(choice == v)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.set_device_setting(&key, value.clone(), cx)
                        })),
                );
            }
            g.into_any_element()
        }
        (SettingKind::IntegerChoice(list), SettingValue::Integer(v)) => {
            let mut g = ButtonGroup::new(("setting", i)).outline().small();
            for (j, choice) in list.iter().enumerate() {
                let key = s.key.clone();
                let value = SettingValue::Integer(*choice);
                g = g.child(
                    Button::new(("choice", j))
                        .label(choice.to_string())
                        .selected(choice == v)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.set_device_setting(&key, value.clone(), cx)
                        })),
                );
            }
            g.into_any_element()
        }
        (SettingKind::Integer { min, max, .. }, SettingValue::Integer(v)) => {
            let step = |id: &'static str,
                        label: &'static str,
                        dir: i64,
                        cx: &mut Context<PromitApp>| {
                let key = s.key.clone();
                Button::new((id, i))
                    .label(label)
                    .outline()
                    .small()
                    .disabled(s.stepped(dir).is_none())
                    .on_click(
                        cx.listener(move |app, _, _, cx| app.step_device_setting(&key, dir, cx)),
                    )
            };
            let value = if app.editing_setting(&s.key) {
                div()
                    .w(px(90.))
                    .on_key_down(cx.listener(|app, ev: &KeyDownEvent, window, cx| {
                        if ev.keystroke.key == "escape" {
                            app.on_escape(window, cx);
                        }
                    }))
                    .child(Input::new(&app.setting_input).small())
                    .into_any_element()
            } else {
                let key = s.key.clone();
                div()
                    .id(("setting-value", i))
                    .w(px(90.))
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme.border)
                    .text_sm()
                    .text_center()
                    .cursor_text()
                    .child(v.to_string())
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.edit_device_setting(&key, window, cx)
                    }))
                    .into_any_element()
            };
            h_flex()
                .gap_1()
                .items_center()
                .child(step("setting-down", "−", -1, cx))
                .child(value)
                .child(step("setting-up", "+", 1, cx))
                .child(
                    div()
                        .pl_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("{min}–{max}")),
                )
                .into_any_element()
        }
        (SettingKind::Bool, SettingValue::Bool(on)) => {
            let key = s.key.clone();
            let next = SettingValue::Bool(!on);
            Button::new(("setting-toggle", i))
                .label(if *on { "On" } else { "Off" })
                .outline()
                .small()
                .selected(*on)
                .on_click(
                    cx.listener(move |app, _, _, cx| {
                        app.set_device_setting(&key, next.clone(), cx)
                    }),
                )
                .into_any_element()
        }
        (_, v) => div()
            .text_sm()
            .child(match v {
                SettingValue::Integer(n) => n.to_string(),
                SettingValue::Text(t) => t.clone(),
                SettingValue::Bool(b) => b.to_string(),
            })
            .into_any_element(),
    }
}
