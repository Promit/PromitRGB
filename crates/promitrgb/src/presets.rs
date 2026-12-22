//! Presets for the shown device, the working state kept between runs, and re-applying a
//! device's lighting when it connects.

use std::time::Duration;

/// How long after the computer wakes a new device list re-applies all lighting.
const AFTER_WAKE_WINDOW: Duration = Duration::from_secs(60);

use gpui_kit::*;
use promitrgb_core::backend::Command;
use promitrgb_core::device::DeviceKey;
use promitrgb_core::edit::DeviceEditor;
use promitrgb_core::modes::ModeControls;
use std::path::PathBuf;

use promitrgb_core::preset_file::{PresetFile, PresetFileError, SourceDevice};
use promitrgb_core::presets::{ModeSnapshot, Preset};
use promitrgb_core::settings::config_dir;

use crate::app::PromitApp;

/// Device files are written at most this often while editing.
pub(crate) const SAVE_INTERVAL: Duration = Duration::from_millis(500);

impl PromitApp {
    /// The working state of a device: its active mode and edited layer stack.
    pub(crate) fn working_state(&self, key: &DeviceKey) -> Option<Preset> {
        let d = self.store.by_key(key)?;
        let c = &d.controller;
        let mode = usize::try_from(c.active_mode)
            .ok()
            .and_then(|i| c.modes.get(i))
            .map(ModeSnapshot::of);
        let saved = self
            .files
            .get(key)
            .and_then(|f| f.lighting.current.as_ref());
        let lighting = match (self.editors.get(key), saved) {
            (Some(e), _) => e.lighting.clone(),
            (None, Some(p)) => p.lighting.clone(),
            // Nothing edited yet: what the device shows now.
            (None, None) => promitrgb_core::edit::Lighting::from_colors(d.colors()),
        };
        let settings = promitrgb_core::device_settings::values(&c.configuration);
        Some(Preset {
            id: String::new(),
            name: String::new(),
            mode,
            lighting,
            settings,
        })
    }

    /// True when a device's live or working state differs from its active preset
    /// (mode, layer stack, or device-specific settings such as DPI).
    pub fn is_device_preset_modified(&self, key: &DeviceKey) -> bool {
        let Some(f) = self.files.get(key) else {
            return false;
        };
        let dl = &f.lighting;
        let Some(p) = dl.active.as_deref().and_then(|n| dl.preset(n)) else {
            return false;
        };
        if dl.is_modified() {
            return true;
        }
        // Hardware buttons (e.g. DPI) can change live settings on the controller
        // without updating `dl.current`.
        self.store.by_key(key).is_some_and(|d| {
            promitrgb_core::device_settings::values(&d.controller.configuration) != p.settings
        })
    }

    /// Records the shown device's working state; written to disk shortly.
    pub fn note_working_state(&mut self) {
        if let Some(key) = self.selected.clone() {
            self.note_working_state_for(&key);
        }
    }

    /// Records a device's working state; written to disk shortly.
    pub(crate) fn note_working_state_for(&mut self, key: &DeviceKey) {
        let key = key.clone();
        let Some(state) = self.working_state(&key) else {
            return;
        };
        let f = self.device_file(&key);
        f.lighting.update_groups(&state.lighting);
        f.lighting.current = Some(state);
        self.unsaved_files.insert(key);
        // Saved after SAVE_INTERVAL by the task in PromitApp::new, so a drag of edits is
        // one write.
        let _ = self.save_soon.try_send(());
    }

    /// Records a device setting change in the working state so it is persisted and
    /// marks the active preset modified before the device replies.
    pub(crate) fn note_setting_change(
        &mut self,
        key: &DeviceKey,
        setting_key: &str,
        value: &promitrgb_core::device_settings::SettingValue,
    ) {
        let Some(mut state) = self.working_state(key) else {
            return;
        };
        state.settings.insert(setting_key.to_owned(), value.clone());
        let f = self.device_file(key);
        f.lighting.update_groups(&state.lighting);
        f.lighting.current = Some(state);
        self.unsaved_files.insert(key.clone());
        let _ = self.save_soon.try_send(());
    }

    /// Writes device files with pending changes now.
    pub fn flush_device_files(&mut self) {
        if self.unsaved_files.is_empty() {
            return;
        }
        for key in std::mem::take(&mut self.unsaved_files) {
            if let Some(f) = self.files.get(&key)
                && let Err(e) = f.save(&config_dir(), &key)
            {
                log::warn!("couldn't save device file: {e}");
            }
        }
    }

    /// Puts a saved state on a device: its settings, its mode, and its colours in
    /// per-key modes. Makes an editor for it, replacing undo history with one step back
    /// to before.
    pub(crate) fn apply_state(&mut self, key: &DeviceKey, state: &Preset, undoable: bool) {
        let Some(d) = self.store.by_key(key) else {
            return;
        };
        let (id, n) = (d.id, d.led_count());
        let modes = d.controller.modes.clone();
        if !state.settings.is_empty() {
            let current = promitrgb_core::device_settings::parse(&d.controller.configuration);
            for s in current {
                if let Some(target) = state.settings.get(&s.key)
                    && &s.value != target
                {
                    self.send(Command::SetDeviceSetting {
                        id,
                        key: s.key,
                        value: target.to_json(),
                    });
                }
            }
        }
        if n == 0 {
            return;
        }
        let fits = state
            .lighting
            .groups
            .iter()
            .flat_map(|g| g.leds.iter())
            .chain(state.lighting.individual.keys())
            .all(|&i| i < n);
        if !fits {
            log::warn!(
                "saved lighting for {} doesn't fit its {n} LEDs; not applied",
                key.name
            );
            return;
        }
        let resolved = state.mode.as_ref().and_then(|m| m.resolve(&modes));
        let per_led = resolved
            .as_ref()
            .is_none_or(|(_, m)| ModeControls::of(m).per_led);
        match self.editors.get_mut(key) {
            Some(e) if e.lighting == state.lighting => {}
            Some(e) if undoable => {
                let l = state.lighting.clone();
                e.change(|x| *x = l);
                e.active_group = None;
            }
            _ => {
                self.editors.insert(
                    key.clone(),
                    DeviceEditor::with_lighting(state.lighting.clone(), n),
                );
            }
        }
        if let Some((idx, mode)) = resolved {
            if self.store.by_key(key).is_some_and(|d| {
                d.controller.active_mode != idx as i32 || d.controller.modes[idx] != mode
            }) {
                if let Some(dev) = self.store.device_mut(id) {
                    dev.controller.active_mode = idx as i32;
                    dev.controller.modes[idx] = mode.clone();
                }
                self.send(Command::SetMode {
                    id,
                    mode_idx: idx as u32,
                    mode,
                });
            }
            if per_led {
                self.direct_requested.insert(id);
            }
        }
        if per_led {
            let colors = self.editors[key].colors();
            if resolved_is_none_and_not_direct(self, key) {
                // No mode saved: make sure the device takes per-key colours.
                self.send(Command::SetCustomMode { id });
                self.direct_requested.insert(id);
            }
            self.send(Command::SetColors { id, colors });
        }
    }

    /// Re-applies the working state of devices that just appeared on this connection.
    pub fn reapply_on_connect(&mut self) {
        let keys: Vec<(DeviceKey, u32)> = self
            .store
            .devices()
            .iter()
            .filter(|d| !self.reapplied.contains(&d.id))
            .map(|d| (d.key.clone(), d.id))
            .collect();
        for (key, id) in keys {
            self.reapplied.insert(id);
            // After a reconnect the editor holds the latest state; on start, the file does.
            let state = if self.editors.contains_key(&key) {
                self.working_state(&key)
            } else {
                self.device_file(&key).lighting.current.clone()
            };
            if let Some(state) = state {
                log::info!("re-applying saved lighting to {}", key.name);
                self.apply_state(&key, &state, false);
            }
        }
    }

    /// After the computer wakes: reads the devices again, and the update that follows
    /// re-applies saved lighting to every device. For [`AFTER_WAKE_WINDOW`], later device
    /// lists do the same: OpenRGB's hotplug detection brings back devices that
    /// re-connect late.
    pub fn reapply_after_wake(&mut self) {
        self.after_wake = Some(std::time::Instant::now() + AFTER_WAKE_WINDOW);
        self.reapplied.clear();
        self.send(promitrgb_core::backend::Command::Refresh);
    }

    // ---- presets of the shown device ----

    pub fn switch_preset(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let f = self.device_file(&key);
        let Some(p) = f.lighting.preset(name).cloned() else {
            return;
        };
        let state = Preset {
            lighting: f.lighting.lighting_for(&p),
            ..p
        };
        f.lighting.active = Some(name.to_string());
        self.apply_state(&key, &state, true);
        self.color_selection = None;
        self.note_working_state_with_settings(&key, &state.settings);
        self.after_mode_change(window, cx);
    }

    /// Records a device's working state using `settings` as the target values (for
    /// when a preset switch just sent `SetDeviceSetting` and the device hasn't replied).
    pub(crate) fn note_working_state_with_settings(
        &mut self,
        key: &DeviceKey,
        settings: &std::collections::BTreeMap<
            String,
            promitrgb_core::device_settings::SettingValue,
        >,
    ) {
        let Some(mut state) = self.working_state(key) else {
            return;
        };
        if !settings.is_empty() {
            state.settings = settings.clone();
        }
        let f = self.device_file(key);
        f.lighting.update_groups(&state.lighting);
        f.lighting.current = Some(state);
        self.unsaved_files.insert(key.clone());
        let _ = self.save_soon.try_send(());
    }

    /// Saves the working state into the active preset.
    pub fn save_preset(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(state) = self.working_state(&key) else {
            return;
        };
        let f = self.device_file(&key);
        let Some(name) = f.lighting.active.clone() else {
            return;
        };
        f.lighting.save_preset(&name, state);
        self.note_working_state();
        self.flush_device_files();
        cx.notify();
    }

    /// Saves the working state as a new preset and starts renaming it.
    pub fn new_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(state) = self.working_state(&key) else {
            return;
        };
        let f = self.device_file(&key);
        let name = f.lighting.next_preset_name();
        f.lighting.save_preset(&name, state);
        self.note_working_state();
        self.flush_device_files();
        self.start_rename(name, window, cx);
    }

    pub fn delete_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        self.device_file(&key).lighting.delete_preset(name);
        self.unsaved_files.insert(key);
        self.flush_device_files();
        cx.notify();
    }

    pub fn start_rename(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_rename(Renaming::Preset(name.clone()), name, window, cx);
    }

    pub fn start_group_rename(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(name) = self
            .editors
            .get(&key)
            .and_then(|e| e.lighting.group(id))
            .map(|g| g.name.clone())
        else {
            return;
        };
        self.begin_rename(Renaming::Group(id), name, window, cx);
    }

    pub(crate) fn begin_rename(
        &mut self,
        what: Renaming,
        current: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.renaming = Some(what);
        self.rename_input.update(cx, |s, cx| {
            s.set_value(current, window, cx);
            s.focus(window, cx);
            // Select the old name, so typing replaces it.
            s.select_all(window, cx);
        });
        cx.notify();
    }

    /// Finishes renaming (on Enter or when the field loses focus).
    pub fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(what) = self.renaming.take() else {
            return;
        };
        let to = self.rename_input.read(cx).value().trim().to_string();
        if let Renaming::Profile(id) = &what {
            let id = id.clone();
            self.rename_profile(&id, &to, cx);
            cx.notify();
            return;
        }
        if let Renaming::Game(id) = &what {
            if !to.is_empty() {
                self.edit_game(id, |g| g.name = to, cx);
            }
            cx.notify();
            return;
        }
        let Some(key) = self.selected.clone() else {
            return;
        };
        match what {
            Renaming::Profile(_) | Renaming::Game(_) => {}
            Renaming::Preset(from) => {
                if to != from && self.device_file(&key).lighting.rename_preset(&from, &to) {
                    self.unsaved_files.insert(key.clone());
                    self.flush_device_files();
                    self.follow_preset_rename(&key, &to);
                }
            }
            Renaming::Group(id) => {
                if let Some(e) = self.editors.get_mut(&key)
                    && !to.is_empty()
                    && e.lighting.group(id).is_some_and(|g| g.name != to)
                {
                    e.change(|l| {
                        if let Some(g) = l.group_mut(id) {
                            g.name = to;
                        }
                    });
                    self.note_working_state();
                }
            }
        }
        cx.notify();
    }
}

/// What the rename field is renaming.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renaming {
    Preset(String),
    Group(u32),
    /// A profile, by its id.
    Profile(String),
    /// A game, by its id.
    Game(String),
}

fn resolved_is_none_and_not_direct(app: &PromitApp, key: &DeviceKey) -> bool {
    let Some(d) = app.store.by_key(key) else {
        return false;
    };
    !d.is_in_direct_mode() && !app.direct_requested.contains(&d.id)
}

// ---- exporting and importing one preset as a file ----

/// Where the file dialogs open: Documents if there is one, else the home folder.
pub(crate) fn dialog_dir() -> std::path::PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config_dir);
    let docs = home.join("Documents");
    if docs.is_dir() { docs } else { home }
}

/// A file name for a preset: characters Windows doesn't allow become `_`.
fn file_name_for(preset: &str) -> String {
    safe_file_name(preset, "Preset", "promitrgb-preset.json")
}

/// `<name>.<extension>`, with characters Windows doesn't allow in `name` as `_`, and
/// `fallback` for a blank name.
pub(crate) fn safe_file_name(name: &str, fallback: &str, extension: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let stem = stem.trim().trim_end_matches('.');
    format!(
        "{}.{extension}",
        if stem.is_empty() { fallback } else { stem }
    )
}

impl PromitApp {
    /// Asks where to save, then writes the current lighting as a preset file, named
    /// after the active preset.
    pub fn export_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(d) = self.store.by_key(&key) else {
            return;
        };
        let source = SourceDevice {
            vendor: key.vendor.clone(),
            name: key.name.clone(),
            led_count: d.led_count(),
        };
        let Some(mut state) = self.working_state(&key) else {
            return;
        };
        let f = self.device_file(&key);
        state.name = f.lighting.active.clone().unwrap_or_else(|| "Preset".into());
        // The editor's groups already carry their keys, so the file is complete.
        let file = PresetFile::new(source, state);
        let answer = cx.prompt_for_new_path(&dialog_dir(), Some(&file_name_for(&file.preset.name)));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = answer.await else {
                return;
            };
            let result = file.save(&path);
            this.update(cx, |app, cx| match result {
                Ok(()) => log::info!("exported preset to {}", path.display()),
                Err(e) => {
                    app.store
                        .errors
                        .push(format!("Couldn't export the preset: {e}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Asks for preset files, adds them to the shown device's presets and switches to
    /// the last one (undoable). Files that can't be imported are listed in one message.
    pub fn import_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = answer.await else {
                return;
            };
            let loaded: Vec<_> = paths
                .into_iter()
                .map(|p| {
                    let f = PresetFile::load(&p);
                    (p, f)
                })
                .collect();
            this.update_in(cx, |app, window, cx| {
                app.finish_import(&key, loaded, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn finish_import(
        &mut self,
        key: &DeviceKey,
        loaded: Vec<(PathBuf, Result<PresetFile, PresetFileError>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(count) = self.store.by_key(key).map(|d| d.led_count()) else {
            return;
        };
        let total = loaded.len();
        let file_name = |p: &PathBuf| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        };
        let mut failed = Vec::new();
        let mut notes = Vec::new();
        let mut last = None;
        // Keep edits to groups made since the last change before adding new ones.
        self.note_working_state();
        for (path, result) in loaded {
            let file = match result.and_then(|f| f.check_fits(count).map(|()| f)) {
                Ok(f) => f,
                Err(e) => {
                    failed.push(format!("{}: {e}", file_name(&path)));
                    continue;
                }
            };
            if file.device.name != key.name || file.device.led_count != count {
                notes.push(format!(
                    "{}: made for {}, so keys may not line up",
                    file_name(&path),
                    file.device.name
                ));
            }
            last = Some(self.device_file(key).lighting.import_preset(file.preset));
        }
        self.unsaved_files.insert(key.clone());
        if let Some(name) = last
            && self.selected.as_ref() == Some(key)
        {
            self.switch_preset(&name, window, cx);
        }
        self.flush_device_files();
        cx.notify();

        if failed.is_empty() && notes.is_empty() {
            return;
        }
        let (level, message) = if failed.is_empty() {
            (
                PromptLevel::Info,
                "Presets imported, with a warning".to_string(),
            )
        } else if failed.len() == total {
            (
                PromptLevel::Warning,
                if total == 1 {
                    "The preset couldn't be imported".to_string()
                } else {
                    "None of the presets could be imported".to_string()
                },
            )
        } else {
            (
                PromptLevel::Warning,
                format!(
                    "{} of {total} presets couldn't be imported; {} added",
                    failed.len(),
                    if total - failed.len() == 1 {
                        "the other was"
                    } else {
                        "the others were"
                    }
                ),
            )
        };
        let detail = failed
            .into_iter()
            .chain(notes)
            .collect::<Vec<_>>()
            .join("\n");
        // The message only reports; wait for it to be closed and ignore the answer.
        let answer = window.prompt(level, &message, Some(&detail), &["OK"], cx);
        cx.spawn(async move |_, _| {
            answer.await.ok();
        })
        .detach();
    }

    /// Asks before deleting a preset; deleting can't be undone.
    pub fn confirm_delete_preset(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete the preset \"{name}\"?"),
            Some("The device keeps its current lighting and settings. This can't be undone."),
            &[
                PromptButton::Other("Delete".into()),
                PromptButton::Cancel("Cancel".into()),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |app, cx| app.delete_preset(&name, cx)).ok();
            }
        })
        .detach();
    }
}
