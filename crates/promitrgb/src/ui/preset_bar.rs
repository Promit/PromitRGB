//! The shown device's presets: one button per preset (click to switch, double-click to
//! rename), Save into the active preset, New from the current lighting, Export and
//! Import a preset file, and Delete.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::device::Device;

use super::style::size;
use crate::app::PromitApp;

pub fn render(app: &PromitApp, d: &Device, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let file = app.files.get(&d.key);
    let empty = promitrgb_core::presets::DeviceLighting::default();
    let dl = file.map(|f| &f.lighting).unwrap_or(&empty);
    let active = dl.active.clone();
    let modified = dl.is_modified();

    let mut row = h_flex().gap_1().items_center().flex_wrap().child(
        div()
            .text_sm()
            .text_color(theme.muted_foreground)
            .mr_1()
            .child("Preset"),
    );

    for (i, p) in dl.presets.iter().enumerate() {
        let name = p.name.clone();
        if app.renaming == Some(crate::presets::Renaming::Preset(name.clone())) {
            row = row.child(
                div()
                    .w(size::PRESET_RENAME)
                    .child(Input::new(&app.rename_input).small()),
            );
            continue;
        }
        let is_active = active.as_deref() == Some(name.as_str());
        let label = if is_active && modified {
            format!("{name} •")
        } else {
            name.clone()
        };
        let (n1, n2) = (name.clone(), name.clone());
        row = row.child(
            Button::new(("preset", i))
                .label(label)
                .small()
                .when(is_active, |b| b.outline().selected(true))
                .when(!is_active, |b| b.ghost())
                .tooltip(if is_active && modified {
                    "Changed since saved: click to go back to the saved version (Ctrl+Z brings the changes back). Double-click to rename"
                } else {
                    "Click to switch. Double-click to rename"
                })
                .on_click(cx.listener(move |app, ev: &ClickEvent, window, cx| {
                    if ev.click_count() >= 2 {
                        app.start_rename(n1.clone(), window, cx);
                    } else if !is_active || modified {
                        app.switch_preset(&n2, window, cx);
                    }
                })),
        );
    }
    if dl.presets.is_empty() {
        row = row.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("None yet"),
        );
    }

    row.child(div().w(px(8.)))
        .child(
            Button::new("preset-save")
                .icon(IconName::Check)
                .label("Save")
                .small()
                .ghost()
                .tooltip("Save the current lighting into this preset")
                .disabled(active.is_none() || !modified)
                .on_click(cx.listener(|app, _, _, cx| app.save_preset(cx))),
        )
        .child(
            Button::new("preset-new")
                .icon(IconName::Plus)
                .label("New")
                .small()
                .ghost()
                .tooltip("Save the current lighting as a new preset")
                .on_click(cx.listener(|app, _, window, cx| app.new_preset(window, cx))),
        )
        .when_some(active, |r, name| {
            r.child(
                Button::new("preset-delete")
                    .icon(IconName::Delete)
                    .small()
                    .ghost()
                    .tooltip(format!("Delete \"{name}\" (the current lighting stays)"))
                    .on_click(cx.listener(move |app, _, _, cx| app.delete_preset(&name, cx))),
            )
        })
        .child(div().w(px(8.)))
        .child(
            Button::new("preset-export")
                .icon(IconName::ArrowUp)
                .label("Export…")
                .small()
                .ghost()
                .tooltip("Save the current lighting to a file, to share or keep")
                .on_click(cx.listener(|app, _, window, cx| app.export_preset(window, cx))),
        )
        .child(
            Button::new("preset-import")
                .icon(IconName::ArrowDown)
                .label("Import…")
                .small()
                .ghost()
                .tooltip("Add a preset from a file and switch to it (Ctrl+Z goes back)")
                .on_click(cx.listener(|app, _, window, cx| app.import_preset(window, cx))),
        )
}
