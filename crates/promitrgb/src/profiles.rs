//! Profiles: applying several devices' presets together, making a profile from the
//! lighting shown now, and keeping profiles in step with renamed presets. Profiles hold
//! no lighting of their own (see [`promitrgb_core::profiles`]).

use gpui_kit::*;
use orgb_proto::DeviceType;
use std::collections::BTreeSet;

use promitrgb_core::device::{DeviceKey, DeviceRef, category_rank};
use promitrgb_core::presets::Preset;
use promitrgb_core::profiles::{Profile, ProfileEntry, Profiles};
use promitrgb_core::settings::config_dir;

use crate::app::{PromitApp, Section};
use crate::presets::Renaming;

/// The new-profile dialog: the devices it would include (all connected ones to start).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProfile {
    pub include: BTreeSet<DeviceKey>,
}

/// How one device of a profile stands right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryState {
    /// Connected, with the preset: applying the profile applies it.
    Ready,
    /// The device isn't connected now; it's skipped.
    NotConnected,
    /// The device is paused; it's skipped.
    Paused,
    /// The device no longer has the preset; it's skipped.
    PresetMissing,
}

impl PromitApp {
    /// Devices in the sidebar's order (by category, then name), paused ones included.
    pub fn sidebar_order(&self) -> Vec<DeviceKey> {
        let mut v: Vec<(DeviceType, String, DeviceKey)> = self
            .store
            .devices()
            .iter()
            .map(|d| (d.device_type(), d.name().to_string(), d.key.clone()))
            .chain(
                self.released_devices()
                    .map(|p| (p.device_type, p.key.name.clone(), p.key.clone())),
            )
            .collect();
        v.sort_by(|a, b| {
            category_rank(a.0)
                .cmp(&category_rank(b.0))
                .then_with(|| a.1.cmp(&b.1))
        });
        v.into_iter().map(|(_, _, k)| k).collect()
    }

    /// A device's type, when it's connected or paused.
    pub fn device_type_of(&self, key: &DeviceKey) -> Option<DeviceType> {
        self.store.by_key(key).map(|d| d.device_type()).or_else(|| {
            self.released_devices()
                .find(|p| &p.key == key)
                .map(|p| p.device_type)
        })
    }

    pub fn load_profiles() -> Profiles {
        Profiles::load(&Profiles::dir_in(&config_dir()))
    }

    /// Shows the profile with the id `id` on the Profiles page.
    pub fn select_profile(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.selected_profile = id;
        self.profile_error = None;
        self.section = Section::Profiles;
        self.load_profile_device_files();
        cx.notify();
    }

    /// Loads the files (and so the presets) of every device the Profiles page can
    /// use: the connected and paused ones.
    pub fn load_profile_device_files(&mut self) {
        for k in self.sidebar_order() {
            self.device_file(&k);
        }
    }

    /// The connected or paused device a profile entry's device is.
    pub fn key_for(&self, device: &DeviceRef) -> Option<DeviceKey> {
        self.store
            .devices()
            .iter()
            .map(|d| &d.key)
            .chain(self.released_devices().map(|p| &p.key))
            .find(|k| k.id() == device.id)
            .cloned()
    }

    /// The devices a profile's page lists: connected and paused ones in the sidebar's
    /// order, then the ones it names that aren't here.
    pub fn profile_devices(&self, profile: &Profile) -> Vec<DeviceRef> {
        let mut out: Vec<DeviceRef> = self.sidebar_order().iter().map(|k| k.to_ref()).collect();
        for e in &profile.entries {
            if !out.iter().any(|d| d.id == e.device.id) {
                out.push(e.device.clone());
            }
        }
        out
    }

    /// A device's presets as `(id, name)`, from its file (none when it isn't here).
    pub fn preset_choices(&self, device: &DeviceRef) -> Vec<(String, String)> {
        self.key_for(device)
            .and_then(|k| self.files.get(&k))
            .map(|f| {
                f.lighting
                    .presets
                    .iter()
                    .map(|p| (p.id.clone(), p.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The name of the preset an entry points at: as the device has it now, or as the
    /// profile last saw it when the device's file doesn't have it.
    pub fn entry_preset_name(&self, entry: &ProfileEntry) -> String {
        self.key_for(&entry.device)
            .and_then(|k| self.files.get(&k))
            .and_then(|f| f.lighting.preset_by_id(&entry.preset_id))
            .map_or_else(|| entry.preset.clone(), |p| p.name.clone())
    }

    pub fn entry_state(&self, entry: &ProfileEntry) -> EntryState {
        let Some(key) = self.key_for(&entry.device) else {
            return EntryState::NotConnected;
        };
        if self.is_paused(&key) {
            EntryState::Paused
        } else if self.store.by_key(&key).is_none() {
            EntryState::NotConnected
        } else if self
            .files
            .get(&key)
            .and_then(|f| f.lighting.preset_by_id(&entry.preset_id))
            .is_none()
        {
            EntryState::PresetMissing
        } else {
            EntryState::Ready
        }
    }

    /// Is the profile what the devices show now: every connected device it names on its
    /// preset, unchanged?
    pub fn profile_in_effect(&self, profile: &Profile) -> bool {
        let mut any = false;
        for e in &profile.entries {
            match self.entry_state(e) {
                EntryState::Ready => {}
                EntryState::NotConnected | EntryState::Paused => continue,
                EntryState::PresetMissing => return false,
            }
            let Some(f) = self.key_for(&e.device).and_then(|k| self.files.get(&k)) else {
                return false;
            };
            let active = f
                .lighting
                .active
                .as_deref()
                .and_then(|a| f.lighting.preset(a));
            if active.map(|p| p.id.as_str()) != Some(e.preset_id.as_str())
                || f.lighting.is_modified()
            {
                return false;
            }
            any = true;
        }
        any
    }

    /// Applies a profile: each connected device it names switches to its preset. Devices
    /// it doesn't name, and ones it can't reach, are left as they are. `window` is the
    /// window's, when there is one, to bring the shown device's controls up to date.
    pub fn apply_profile(&mut self, id: &str, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(profile) = self.profiles.get(id).cloned() else {
            return;
        };
        self.load_profile_device_files();
        let mut applied = 0;
        let mut shown_changed = false;
        for e in &profile.entries {
            if self.entry_state(e) != EntryState::Ready {
                continue;
            }
            let Some(key) = self.key_for(&e.device) else {
                continue;
            };
            let f = self.device_file(&key);
            let Some(p) = f.lighting.preset_by_id(&e.preset_id).cloned() else {
                continue;
            };
            f.lighting.active = Some(p.name.clone());
            let state = Preset {
                lighting: f.lighting.lighting_for(&p),
                ..p
            };
            self.apply_state(&key, &state, true);
            self.note_working_state_for(&key);
            applied += 1;
            shown_changed |= self.selected.as_ref() == Some(&key);
        }
        log::info!("applied profile {}: {applied} device(s)", profile.name);
        if shown_changed {
            self.color_selection = None;
            match window {
                Some(window) => self.after_mode_change(window, cx),
                None => {
                    self.mode_color_index = 0;
                    self.speed_synced = None;
                }
            }
        }
        self.flush_device_files();
        cx.notify();
    }

    /// The devices a profile can be made from now: connected and not paused, in the
    /// sidebar's order.
    pub fn profile_candidates(&self) -> Vec<DeviceKey> {
        self.sidebar_order()
            .into_iter()
            .filter(|k| self.store.by_key(k).is_some() && !self.is_paused(k))
            .collect()
    }

    /// The preset a device shows unchanged now, as `(id, name)`: what a profile from
    /// current lighting uses for it. `None` means it would get a new preset.
    pub fn unchanged_preset(&self, key: &DeviceKey) -> Option<(String, String)> {
        let state = self.working_state(key)?;
        let f = self.files.get(key)?;
        f.lighting
            .active
            .as_ref()
            .and_then(|a| f.lighting.preset(a))
            .filter(|p| p.mode == state.mode && f.lighting.lighting_for(p) == state.lighting)
            .map(|p| (p.id.clone(), p.name.clone()))
    }

    /// Opens the dialog for a profile from the lighting shown now: its name, and which
    /// devices it includes.
    pub fn start_new_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_profile_device_files();
        self.profile_error = None;
        self.new_profile = Some(NewProfile {
            include: self.profile_candidates().into_iter().collect(),
        });
        let name = self.profiles.next_name();
        self.new_profile_input.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }

    /// Ticks or unticks a device in the new-profile dialog.
    pub fn toggle_new_profile_device(&mut self, key: &DeviceKey, cx: &mut Context<Self>) {
        if let Some(np) = &mut self.new_profile
            && !np.include.remove(key)
        {
            np.include.insert(key.clone());
        }
        cx.notify();
    }

    pub fn cancel_new_profile(&mut self, cx: &mut Context<Self>) {
        self.new_profile = None;
        cx.notify();
    }

    /// Why the dialog's Create can't go ahead now, if it can't.
    pub fn new_profile_problem(&self, cx: &App) -> Option<String> {
        let np = self.new_profile.as_ref()?;
        let name = self.new_profile_input.read(cx).value();
        if let Err(e) = self.profiles.check_name(name.trim(), None) {
            return Some(e.to_string());
        }
        np.include
            .is_empty()
            .then(|| "Pick at least one device".to_string())
    }

    /// The dialog's Create: makes the profile and closes the dialog.
    pub fn create_new_profile(&mut self, cx: &mut Context<Self>) {
        if self.new_profile.is_none() || self.new_profile_problem(cx).is_some() {
            cx.notify();
            return;
        }
        let Some(np) = self.new_profile.take() else {
            return;
        };
        let name = self.new_profile_input.read(cx).value().trim().to_string();
        self.section = Section::Profiles;
        self.create_profile_from_current(&name, &np.include, cx);
    }

    /// Makes an empty profile ("Profile N"), shows it and starts renaming it; devices
    /// are then added one by one from its page.
    pub fn new_blank_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let profile = Profile::new(&self.profiles.next_name());
        let (id, name) = (profile.id.clone(), profile.name.clone());
        if let Err(e) = self.profiles.add(profile) {
            self.profile_error = Some(format!("Couldn't save the profile: {e}"));
            cx.notify();
            return;
        }
        self.section = Section::Profiles;
        self.selected_profile = Some(id.clone());
        self.profile_error = None;
        self.profiles_changed(cx);
        self.begin_rename(Renaming::Profile(id), name, window, cx);
    }

    /// Makes the profile `name` from what the devices in `include` show now. A device
    /// showing one of its presets unchanged is included with that preset; any other
    /// gets a new preset of what it shows, named after the profile.
    pub(crate) fn create_profile_from_current(
        &mut self,
        name: &str,
        include: &BTreeSet<DeviceKey>,
        cx: &mut Context<Self>,
    ) {
        let name = name.trim().to_string();
        if let Err(e) = self.profiles.check_name(&name, None) {
            self.profile_error = Some(e.to_string());
            cx.notify();
            return;
        }
        let keys: Vec<DeviceKey> = self
            .profile_candidates()
            .into_iter()
            .filter(|k| include.contains(k))
            .collect();
        let mut entries = Vec::new();
        for key in keys {
            let Some(state) = self.working_state(&key) else {
                continue;
            };
            self.device_file(&key);
            let unchanged = self.unchanged_preset(&key);
            let f = self.device_file(&key);
            let (preset_id, preset) = match unchanged {
                Some(p) => p,
                None => {
                    let preset = free_preset_name(&name, |n| f.lighting.preset(n).is_some());
                    f.lighting.save_preset(&preset, state);
                    let id = f.lighting.preset(&preset).map(|p| p.id.clone());
                    (id.expect("the preset was just saved"), preset)
                }
            };
            self.note_working_state_for(&key);
            entries.push(ProfileEntry {
                device: key.to_ref(),
                preset_id,
                preset,
            });
        }
        self.flush_device_files();
        let profile = Profile {
            entries,
            ..Profile::new(&name)
        };
        let id = profile.id.clone();
        match self.profiles.add(profile) {
            Ok(()) => {
                self.selected_profile = Some(id);
                self.profile_error = None;
                self.profiles_changed(cx);
            }
            Err(e) => self.profile_error = Some(format!("Couldn't save the profile: {e}")),
        }
        cx.notify();
    }

    /// Includes a device in the shown profile with the preset `(id, name)`, or leaves it
    /// out.
    pub fn set_profile_preset(
        &mut self,
        device: &DeviceRef,
        preset: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut p) = self
            .selected_profile
            .as_deref()
            .and_then(|n| self.profiles.get(n))
            .cloned()
        else {
            return;
        };
        p.set_preset(device, preset);
        if let Err(e) = self.profiles.update(p) {
            self.profile_error = Some(format!("Couldn't save the profile: {e}"));
        }
        cx.notify();
    }

    pub fn start_profile_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self
            .selected_profile
            .as_deref()
            .and_then(|id| self.profiles.get(id))
        else {
            return;
        };
        let (id, name) = (p.id.clone(), p.name.clone());
        self.profile_error = None;
        self.begin_rename(Renaming::Profile(id), name, window, cx);
    }

    /// Renames the profile with the id `id`.
    pub(crate) fn rename_profile(&mut self, id: &str, to: &str, cx: &mut Context<Self>) {
        let to = to.trim();
        if self.profiles.get(id).is_none_or(|p| p.name == to) {
            return;
        }
        match self.profiles.rename(id, to) {
            Ok(()) => {
                self.profile_error = None;
                self.profiles_changed(cx);
            }
            Err(e) => self.profile_error = Some(e.to_string()),
        }
    }

    /// Asks before deleting the shown profile. Its presets stay with their devices.
    pub fn confirm_delete_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self
            .selected_profile
            .as_deref()
            .and_then(|id| self.profiles.get(id))
        else {
            return;
        };
        let (id, name) = (p.id.clone(), p.name.clone());
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete the profile \"{name}\"?"),
            Some("Devices keep their presets and their current lighting."),
            &[
                PromptButton::Other("Delete".into()),
                PromptButton::Cancel("Cancel".into()),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |app, cx| {
                    match app.profiles.delete(&id) {
                        Ok(()) => {
                            app.selected_profile = None;
                            app.profiles_changed(cx);
                        }
                        Err(e) => {
                            app.profile_error = Some(format!("Couldn't delete the profile: {e}"))
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// A device's preset was renamed: profiles using it get the new name as their
    /// label. They find it by id, so a failure here only leaves an old label.
    pub(crate) fn follow_preset_rename(&mut self, device: &DeviceKey, to: &str) {
        let Some(id) = self
            .files
            .get(device)
            .and_then(|f| f.lighting.preset(to))
            .map(|p| p.id.clone())
        else {
            return;
        };
        if let Err(e) = self.profiles.preset_renamed(&device.id(), &id, to) {
            log::warn!("couldn't update profile labels for the renamed preset: {e}");
        }
    }

    /// The list of profiles changed: the tray menu follows.
    pub(crate) fn profiles_changed(&mut self, cx: &mut Context<Self>) {
        crate::shell::set_tray_profiles(self.profiles.list(), cx);
    }
}

/// `name`, or "name (2)" and so on when the device already has a preset called that.
fn free_preset_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| {
            if n == 1 {
                name.to_string()
            } else {
                format!("{name} ({n})")
            }
        })
        .find(|n| !taken(n))
        .unwrap()
}
