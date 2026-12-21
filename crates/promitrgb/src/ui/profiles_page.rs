//! The Profiles page: with no profile picked, what profiles are and New profile from the
//! current lighting; with one picked, Apply, Rename, Delete and a row per device choosing
//! which of its presets the profile applies (or leaving it out).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::device::{DeviceKey, DeviceRef};
use promitrgb_core::profiles::Profile;

use super::page::page;
use super::style::size;
use super::widgets::{heading, icon};
use crate::app::PromitApp;
use crate::presets::Renaming;
use crate::profiles::{DraftChoice, EntryState, NewProfile};

pub fn render(app: &PromitApp, cx: &mut Context<PromitApp>) -> AnyElement {
    if let Some(np) = app.new_profile.clone() {
        return draft_profile_page(app, &np, cx);
    }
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
                    .on_click(
                        cx.listener(|app, _, window, cx| app.start_new_profile(true, window, cx)),
                    ),
            )
            .child(
                Button::new("blank-profile")
                    .icon(IconName::Plus)
                    .label("New blank profile")
                    .ghost()
                    .small()
                    .tooltip("Start an empty profile, then pick each device's preset")
                    .on_click(
                        cx.listener(|app, _, window, cx| app.start_new_profile(false, window, cx)),
                    ),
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
            .on_key_down(cx.listener(|app, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    app.on_escape(window, cx);
                }
            }))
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

/// A draft profile being created on the Profiles page: editable name, Create / Cancel,
/// and per-device preset dropdowns (including "Current lighting (new preset)"). Nothing
/// is written to disk until Create is clicked.
fn draft_profile_page(app: &PromitApp, np: &NewProfile, cx: &mut Context<PromitApp>) -> AnyElement {
    let theme = cx.theme().clone();
    let draft_name = app.new_profile_input.read(cx).value().to_string();
    let problem = app.new_profile_problem(cx);
    let actions = h_flex()
        .gap_1()
        .items_center()
        .child(
            Button::new("new-profile-create")
                .label("Create")
                .primary()
                .small()
                .disabled(problem.is_some())
                .on_click(cx.listener(|app, _, _, cx| app.create_new_profile(cx))),
        )
        .child(
            Button::new("new-profile-cancel")
                .label("Cancel")
                .ghost()
                .small()
                .on_click(cx.listener(|app, _, _, cx| app.cancel_new_profile(cx))),
        );

    let candidates = app.profile_candidates();
    let mut rows = v_flex().gap_1();
    for key in &candidates {
        rows = rows.child(draft_device_row(app, np, key, &draft_name, cx));
    }

    page()
        .on_key_down(cx.listener(|app, ev: &KeyDownEvent, _, cx| {
            if ev.keystroke.key == "escape" {
                app.cancel_new_profile(cx);
            }
        }))
        .child(
            h_flex()
                .gap_3()
                .items_center()
                .flex_wrap()
                .child(
                    div()
                        .w(size::PRESET_RENAME)
                        .child(Input::new(&app.new_profile_input).small()),
                )
                .child(actions),
        )
        .children(
            problem
                .clone()
                .map(|p| div().text_sm().text_color(theme.danger).child(p)),
        )
        .children(error_line(app, cx))
        .child(
            v_flex()
                .gap(size::SMALL_GAP)
                .child(heading("Devices", cx))
                .child(div().text_xs().text_color(theme.muted_foreground).child(
                    "Pick each device's preset, save its current lighting as a new \
                             preset, or leave it out.",
                ))
                .when(candidates.is_empty(), |v| {
                    v.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("No connected devices."),
                    )
                })
                .child(rows),
        )
        .into_any_element()
}

/// One device row on the draft profile page: icon, name, optional note showing the preset
/// that will be created, and a dropdown with Not included / Current lighting / saved presets.
fn draft_device_row(
    app: &PromitApp,
    np: &NewProfile,
    key: &DeviceKey,
    draft_name: &str,
    cx: &mut Context<PromitApp>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let choice = np.choices.get(key).cloned();
    let dev_ref = key.to_ref();
    let presets = app.preset_choices(&dev_ref);
    let can_capture_new = app.unchanged_preset(key).is_none();
    let note = match &choice {
        Some(DraftChoice::CurrentLighting) => {
            if draft_name.trim().is_empty() {
                Some("Will save a new preset".to_string())
            } else {
                Some(format!(
                    "Will save preset \"{}\"",
                    app.draft_preset_name(key, draft_name)
                ))
            }
        }
        None if presets.is_empty() && !can_capture_new => Some("No presets yet".to_string()),
        _ => None,
    };
    let label = match &choice {
        None => "Not included".to_string(),
        Some(DraftChoice::CurrentLighting) => "Current lighting (new preset)".to_string(),
        Some(DraftChoice::Preset(id, saved_name)) => presets
            .iter()
            .find(|(pid, _)| pid == id)
            .map_or_else(|| saved_name.clone(), |(_, n)| n.clone()),
    };
    let device_icon = app
        .device_type_of(key)
        .map_or("icons/cpu.svg", super::side_panel::device_icon);
    let this = cx.entity().downgrade();
    let (k, current) = (key.clone(), choice.clone());
    let picker = Button::new(SharedString::from(format!("draft-preset-{}", key.id())))
        .label(label)
        .dropdown_caret(true)
        .small()
        .outline()
        .when(choice.is_none(), |b| b.ghost())
        .dropdown_menu(move |mut menu, _, _| {
            let (k2, this2) = (k.clone(), this.clone());
            menu = menu.item(
                PopupMenuItem::new("Not included")
                    .checked(current.is_none())
                    .on_click(move |_, _, cx| {
                        this2
                            .update(cx, |app, cx| app.set_new_profile_choice(&k2, None, cx))
                            .ok();
                    }),
            );
            if can_capture_new {
                let (k2, this2) = (k.clone(), this.clone());
                menu = menu.item(
                    PopupMenuItem::new("Current lighting (new preset)")
                        .checked(matches!(current, Some(DraftChoice::CurrentLighting)))
                        .on_click(move |_, _, cx| {
                            this2
                                .update(cx, |app, cx| {
                                    app.set_new_profile_choice(
                                        &k2,
                                        Some(DraftChoice::CurrentLighting),
                                        cx,
                                    )
                                })
                                .ok();
                        }),
                );
            }
            if !presets.is_empty() {
                menu = menu.separator();
            }
            for (id, name) in &presets {
                let checked = matches!(
                    &current,
                    Some(DraftChoice::Preset(cid, _)) if cid == id
                );
                let (k2, this2, pick) = (
                    k.clone(),
                    this.clone(),
                    DraftChoice::Preset(id.clone(), name.clone()),
                );
                menu = menu.item(PopupMenuItem::new(name.clone()).checked(checked).on_click(
                    move |_, _, cx| {
                        this2
                            .update(cx, |app, cx| {
                                app.set_new_profile_choice(&k2, Some(pick.clone()), cx)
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
