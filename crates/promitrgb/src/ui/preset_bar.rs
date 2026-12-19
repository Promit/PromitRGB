//! The shown device's presets: a dropdown to switch, then Save into the active preset,
//! New from the current lighting, Revert (when changed), Rename, Delete, and Export and
//! Import a preset file.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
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
    // Saved before presets had ids: profiles can't use it until it's saved again.
    let needs_id = active
        .as_deref()
        .and_then(|n| dl.preset(n))
        .is_some_and(|p| p.id.is_none());

    let mut row = h_flex().gap_1().items_center().flex_wrap().child(
        div()
            .text_sm()
            .text_color(theme.muted_foreground)
            .mr_1()
            .child("Preset"),
    );

    let renaming_active = active
        .as_ref()
        .is_some_and(|n| app.renaming == Some(crate::presets::Renaming::Preset(n.clone())));
    if renaming_active {
        row = row.child(
            div()
                .w(size::PRESET_RENAME)
                .child(Input::new(&app.rename_input).small()),
        );
    } else {
        // The preset dropdown: the active preset's name (with a dot when changed since
        // saved), opening a list of the device's presets.
        let label = match (&active, dl.presets.is_empty()) {
            (_, true) => "None yet".to_string(),
            (Some(n), _) if modified => format!("{n} •"),
            (Some(n), _) => n.clone(),
            (None, _) => "Choose a preset".to_string(),
        };
        let names: Vec<String> = dl.presets.iter().map(|p| p.name.clone()).collect();
        let current = active.clone();
        let this = cx.entity().downgrade();
        row = row.child(
            Button::new("preset-select")
                .label(label)
                .dropdown_caret(true)
                .small()
                .outline()
                .disabled(dl.presets.is_empty())
                .tooltip(if modified {
                    "Switch preset. The dot means the lighting has changed since this preset was saved"
                } else {
                    "Switch preset"
                })
                .dropdown_menu(move |mut menu, _, _| {
                    for name in &names {
                        let (n, this) = (name.clone(), this.clone());
                        menu = menu.item(
                            PopupMenuItem::new(name.clone())
                                .checked(current.as_deref() == Some(name.as_str()))
                                .on_click(move |_, window, cx| {
                                    this.update(cx, |app, cx| app.switch_preset(&n, window, cx))
                                        .ok();
                                }),
                        );
                    }
                    menu
                }),
        );
    }

    let row = row
        .child(div().w(px(8.)))
        .child(
            Button::new("preset-save")
                .icon(IconName::Check)
                .label("Save")
                .small()
                .ghost()
                .tooltip(if needs_id {
                    "Save this preset again, so profiles can use it"
                } else {
                    "Save the current lighting into this preset"
                })
                .disabled(active.is_none() || !(modified || needs_id))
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
        .when_some(active.clone().filter(|_| modified), |r, name| {
            r.child(
                Button::new("preset-revert")
                    .icon(IconName::Undo2)
                    .label("Revert")
                    .small()
                    .ghost()
                    .tooltip("Go back to the saved version (Ctrl+Z brings the changes back)")
                    .on_click(
                        cx.listener(move |app, _, window, cx| app.switch_preset(&name, window, cx)),
                    ),
            )
        })
        .when_some(active.clone(), |r, name| {
            r.child(
                Button::new("preset-rename")
                    .label("Rename")
                    .small()
                    .ghost()
                    .tooltip("Rename this preset (Enter to finish)")
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.start_rename(name.clone(), window, cx)
                    })),
            )
        })
        .when_some(active, |r, name| {
            r.child(
                Button::new("preset-delete")
                    .icon(IconName::Delete)
                    .label("Delete")
                    .small()
                    .ghost()
                    .tooltip(format!("Delete \"{name}\" (the current lighting stays)"))
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.confirm_delete_preset(name.clone(), window, cx)
                    })),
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
                .tooltip("Add presets from files (you can pick several) and switch to the last one")
                .on_click(cx.listener(|app, _, window, cx| app.import_presets(window, cx))),
        );
    v_flex().gap_1().child(row).when(needs_id, |c| {
        c.child(
            div()
                .text_sm()
                .text_color(theme.danger)
                .child("Saved by an older PromitRGB: save it again to use it in profiles."),
        )
    })
}
