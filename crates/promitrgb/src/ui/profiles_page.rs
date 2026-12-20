//! The Profiles page: with no profile picked, what profiles are and New profile from the
//! current lighting; with one picked, Apply, Rename, Delete and a row per device choosing
//! which of its presets the profile applies (or leaving it out).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::device::DeviceRef;
use promitrgb_core::profiles::Profile;

use super::page::page;
use super::style::size;
use super::widgets::{heading, icon};
use crate::app::PromitApp;
use crate::presets::Renaming;
use crate::profiles::EntryState;

pub fn render(app: &PromitApp, cx: &mut Context<PromitApp>) -> AnyElement {
    match app
        .selected_profile
        .as_deref()
        .and_then(|n| app.profiles.get(n))
        .cloned()
    {
        Some(p) => profile_page(app, &p, cx),
        None => overview(app, cx),
    }
}

fn error_line(app: &PromitApp, cx: &App) -> Option<Div> {
    app.profile_error.as_ref().map(|e| {
        div()
            .text_sm()
            .text_color(cx.theme().danger)
            .child(e.clone())
    })
}

/// No profile picked: what profiles do, and making one.
fn overview(app: &PromitApp, cx: &mut Context<PromitApp>) -> AnyElement {
    let theme = cx.theme().clone();
    let create = {
        h_flex()
            .gap_1()
            .child(
                Button::new("new-profile")
                    .label("New profile from current lighting")
                    .primary()
                    .small()
                    .on_click(cx.listener(|app, _, window, cx| app.start_new_profile(window, cx))),
            )
            .child(
                Button::new("blank-profile")
                    .icon(IconName::Plus)
                    .label("New blank profile")
                    .ghost()
                    .small()
                    .tooltip("Make an empty profile, then pick each device's preset")
                    .on_click(cx.listener(|app, _, window, cx| app.new_blank_profile(window, cx))),
            )
            .child(
                Button::new("import-profile")
                    .icon(IconName::ArrowDown)
                    .label("Import…")
                    .ghost()
                    .small()
                    .tooltip("Add a profile and its presets from a file")
                    .on_click(cx.listener(|app, _, window, cx| app.import_profile(window, cx))),
            )
    };
    page()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Profiles"),
        )
        .child(
            div()
                .max_w(px(560.))
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(
                    "A profile switches several devices to chosen presets at once. Devices it \
                     leaves out keep their lighting. A profile from current lighting takes \
                     each device's preset as shown now; a device whose lighting isn't saved \
                     as a preset gets one, named after the profile.",
                ),
        )
        .child(create)
        .children(error_line(app, cx))
        .when(app.profiles.is_empty(), |p| {
            p.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No profiles yet."),
            )
        })
        .into_any_element()
}

/// One profile: its name and actions, then its devices.
fn profile_page(app: &PromitApp, profile: &Profile, cx: &mut Context<PromitApp>) -> AnyElement {
    let theme = cx.theme().clone();
    let renaming = app.renaming == Some(Renaming::Profile(profile.id.clone()));
    let in_effect = app.profile_in_effect(profile);
    let title = if renaming {
        div()
            .w(size::PRESET_RENAME)
            .child(Input::new(&app.rename_input).small())
            .into_any_element()
    } else {
        div()
            .text_xl()
            .font_weight(FontWeight::SEMIBOLD)
            .child(profile.name.clone())
            .into_any_element()
    };
    let id = profile.id.clone();
    let actions = h_flex()
        .gap_1()
        .items_center()
        .child(
            Button::new("apply-profile")
                .label("Apply")
                .primary()
                .small()
                .on_click(
                    cx.listener(move |app, _, window, cx| app.apply_profile(&id, Some(window), cx)),
                ),
        )
        .child(
            Button::new("rename-profile")
                .label("Rename")
                .ghost()
                .small()
                .on_click(cx.listener(|app, _, window, cx| app.start_profile_rename(window, cx))),
        )
        .child(
            Button::new("delete-profile")
                .label("Delete")
                .ghost()
                .small()
                .on_click(cx.listener(|app, _, window, cx| app.confirm_delete_profile(window, cx))),
        )
        .child(
            Button::new("export-profile")
                .icon(IconName::ArrowUp)
                .label("Export…")
                .ghost()
                .small()
                .tooltip("Save this profile and its presets to a file, to share or keep")
                .on_click(cx.listener(|app, _, window, cx| app.export_profile(window, cx))),
        );

    let mut rows = v_flex().gap_1();
    for key in app.profile_devices(profile) {
        rows = rows.child(device_row(app, profile, &key, cx));
    }

    page()
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .flex_wrap()
                .child(title)
                .when(in_effect, |r| {
                    r.child(
                        div()
                            .text_xs()
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.))
                            .bg(theme.secondary)
                            .text_color(theme.secondary_foreground)
                            .child("In effect"),
                    )
                })
                .child(actions),
        )
        .children(error_line(app, cx))
        .child(
            v_flex()
                .gap(size::SMALL_GAP)
                .child(heading("Devices", cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Pick each device's preset, or leave the device out."),
                )
                .child(rows),
        )
        .into_any_element()
}

/// A device in a profile: icon, name, how it stands, and its preset (or "Not included").
fn device_row(
    app: &PromitApp,
    profile: &Profile,
    key: &DeviceRef,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let entry = profile.entry_for(&key.id);
    let chosen = entry.map(|e| e.preset_id.clone());
    let presets = app.preset_choices(key);
    let state = entry.map(|e| app.entry_state(e));
    let note = match state {
        Some(EntryState::NotConnected) => Some("Not connected: skipped"),
        Some(EntryState::Paused) => Some("Paused: skipped"),
        Some(EntryState::PresetMissing) => Some("This preset no longer exists: skipped"),
        _ if chosen.is_none() && presets.is_empty() => Some("No presets yet"),
        _ => None,
    };
    let label = entry.map_or_else(|| "Not included".to_string(), |e| app.entry_preset_name(e));
    let device_icon = app
        .key_for(key)
        .and_then(|k| app.device_type_of(&k))
        .map_or("icons/cpu.svg", super::side_panel::device_icon);
    let this = cx.entity().downgrade();
    let (k, current) = (key.clone(), chosen.clone());
    let picker = Button::new(SharedString::from(format!("profile-preset-{}", key.id)))
        .label(label)
        .dropdown_caret(true)
        .small()
        .outline()
        .when(chosen.is_none(), |b| b.ghost())
        .dropdown_menu(move |mut menu, _, _| {
            let (k2, this2) = (k.clone(), this.clone());
            menu = menu.item(
                PopupMenuItem::new("Not included")
                    .checked(current.is_none())
                    .on_click(move |_, _, cx| {
                        this2
                            .update(cx, |app, cx| app.set_profile_preset(&k2, None, cx))
                            .ok();
                    }),
            );
            if !presets.is_empty() {
                menu = menu.separator();
            }
            for (id, name) in &presets {
                let checked = current.as_deref() == Some(id.as_str());
                let (k2, this2, choice) = (k.clone(), this.clone(), (id.clone(), name.clone()));
                menu = menu.item(PopupMenuItem::new(name.clone()).checked(checked).on_click(
                    move |_, _, cx| {
                        this2
                            .update(cx, |app, cx| {
                                app.set_profile_preset(&k2, Some(choice.clone()), cx)
                            })
                            .ok();
                    },
                ));
            }
            menu
        });
    h_flex()
        .gap_3()
        .items_center()
        .min_h(size::ROW_HEIGHT)
        .child(
            icon(device_icon)
                .size_4()
                .text_color(theme.muted_foreground),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_sm().truncate().child(key.name.clone()))
                .children(
                    note.map(|n| div().text_xs().text_color(theme.muted_foreground).child(n)),
                ),
        )
        .child(picker)
}

/// The new-profile dialog, over the whole window while it's open: the profile's name,
/// and a tick for each connected device saying which preset it would use.
pub fn new_profile_dialog(app: &PromitApp, cx: &mut Context<PromitApp>) -> Option<AnyElement> {
    let np = app.new_profile.as_ref()?;
    let theme = cx.theme().clone();
    let this = cx.entity().downgrade();
    let mut rows = v_flex().gap_1();
    for key in app.profile_candidates() {
        let checked = np.include.contains(&key);
        let note = match app.unchanged_preset(&key) {
            Some((_, name)) => format!("Preset: {name}"),
            None => "New preset".to_string(),
        };
        let device_icon = app
            .device_type_of(&key)
            .map_or("icons/cpu.svg", super::side_panel::device_icon);
        let (k, this) = (key.clone(), this.clone());
        rows = rows.child(
            h_flex()
                .gap_3()
                .items_center()
                .h(size::ROW_HEIGHT)
                .child(
                    Checkbox::new(SharedString::from(format!("new-profile-{}", key.id())))
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |app, cx| app.toggle_new_profile_device(&k, cx))
                                .ok();
                        }),
                )
                .child(
                    icon(device_icon)
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .child(key.name.clone()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(note),
                ),
        );
    }
    let problem = app.new_profile_problem(cx);
    let panel = v_flex()
        .w(px(560.))
        .max_w_full()
        .gap_3()
        .p_5()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .text_color(theme.popover_foreground)
        .shadow_lg()
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child("New profile from current lighting"),
        )
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .child(div().text_sm().child("Name"))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&app.new_profile_input).small()),
                ),
        )
        .child(heading("Devices", cx))
        .child(div().text_sm().text_color(theme.muted_foreground).child(
            "Each ticked device is included with the preset it shows now. One whose \
                     lighting isn't saved as a preset gets a new one, named after the profile.",
        ))
        .child(rows)
        .children(
            problem
                .clone()
                .map(|p| div().text_sm().text_color(theme.danger).child(p)),
        )
        .child(
            h_flex()
                .gap_2()
                .justify_end()
                .child(
                    Button::new("new-profile-cancel")
                        .label("Cancel")
                        .ghost()
                        .small()
                        .on_click(cx.listener(|app, _, _, cx| app.cancel_new_profile(cx))),
                )
                .child(
                    Button::new("new-profile-create")
                        .label("Create")
                        .primary()
                        .small()
                        .disabled(problem.is_some())
                        .on_click(cx.listener(|app, _, _, cx| app.create_new_profile(cx))),
                ),
        );
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.overlay)
            // Nothing under the dialog takes clicks or scrolls while it's open.
            .occlude()
            .on_key_down(cx.listener(|app, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    app.cancel_new_profile(cx);
                }
            }))
            .child(panel)
            .into_any_element(),
    )
}
