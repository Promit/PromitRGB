//! Presets for the shown device, the working state kept between runs, and re-applying a
//! device's lighting when it connects.

use std::time::{Duration, Instant};

use gpui_kit::*;
use promitrgb_core::backend::Command;
use promitrgb_core::device::DeviceKey;
use promitrgb_core::edit::DeviceEditor;
use promitrgb_core::modes::ModeControls;
use promitrgb_core::presets::{ModeSnapshot, Preset};
use promitrgb_core::settings::config_dir;

use crate::app::PromitApp;

/// Device files are written at most this often while editing.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

impl PromitApp {
    /// The working state of a device: its active mode and edited layer stack.
    fn working_state(&self, key: &DeviceKey) -> Option<Preset> {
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
        Some(Preset {
            name: String::new(),
            mode,
            lighting,
        })
    }

    /// Records the shown device's working state; written to disk shortly.
    pub fn note_working_state(&mut self) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(state) = self.working_state(&key) else {
            return;
        };
        let f = self.device_file(&key);
        f.lighting.update_groups(&state.lighting);
        f.lighting.current = Some(state);
        self.unsaved_files.insert(key);
    }

    /// Writes device files with pending changes (at most every [`SAVE_INTERVAL`], or now
    /// with `force`).
    pub fn flush_device_files(&mut self, force: bool) {
        if self.unsaved_files.is_empty()
            || (!force && self.last_file_save.elapsed() < SAVE_INTERVAL)
        {
            return;
        }
        for key in std::mem::take(&mut self.unsaved_files) {
            if let Some(f) = self.files.get(&key)
                && let Err(e) = f.save(&config_dir(), &key)
            {
                log::warn!("couldn't save device file: {e}");
            }
        }
        self.last_file_save = Instant::now();
    }

    /// Puts a saved state on a device: its mode, and its colours in per-key modes.
    /// Makes an editor for it, replacing undo history with one step back to before.
    fn apply_state(&mut self, key: &DeviceKey, state: &Preset, undoable: bool) {
        let Some(d) = self.store.by_key(key) else {
            return;
        };
        let (id, n) = (d.id, d.led_count());
        let modes = d.controller.modes.clone();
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
        self.note_working_state();
        self.after_mode_change(window, cx);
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
        self.flush_device_files(true);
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
        self.flush_device_files(true);
        self.start_rename(name, window, cx);
    }

    pub fn delete_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        self.device_file(&key).lighting.delete_preset(name);
        self.unsaved_files.insert(key);
        self.flush_device_files(true);
        cx.notify();
    }

    pub fn start_rename(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = Some(name.clone());
        self.rename_input.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Finishes renaming (on Enter or when the field loses focus).
    pub fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(from) = self.renaming.take() else {
            return;
        };
        let to = self.rename_input.read(cx).value().to_string();
        let Some(key) = self.selected.clone() else {
            return;
        };
        if to.trim() != from && self.device_file(&key).lighting.rename_preset(&from, &to) {
            self.unsaved_files.insert(key);
            self.flush_device_files(true);
        }
        cx.notify();
    }
}

fn resolved_is_none_and_not_direct(app: &PromitApp, key: &DeviceKey) -> bool {
    let Some(d) = app.store.by_key(key) else {
        return false;
    };
    !d.is_in_direct_mode() && !app.direct_requested.contains(&d.id)
}
