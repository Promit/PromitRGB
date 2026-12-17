//! Hardware modes of the shown device: switching, and adjusting speed, direction and
//! mode colours. Mode changes are never saved to the device's memory.

use gpui_kit::*;
use orgb_proto::{Direction, Mode};
use promitrgb_core::Color;
use promitrgb_core::backend::Command;
use promitrgb_core::modes::{ModeControls, from_fraction, to_fraction};

use crate::app::PromitApp;
use crate::editing::to_hsla;

impl PromitApp {
    /// The shown device's active mode and its index.
    pub fn active_mode(&self) -> Option<(usize, Mode)> {
        let d = self.shown_device()?;
        let i = usize::try_from(d.controller.active_mode).ok()?;
        Some((i, d.controller.modes.get(i)?.clone()))
    }

    /// True when per-key editing applies (the device is in a per-LED mode).
    pub fn per_led_active(&self) -> bool {
        self.active_mode()
            .is_none_or(|(_, m)| ModeControls::of(&m).per_led)
    }

    /// The mode colour the picker edits, when the active mode has its own colours.
    pub fn mode_color_slot(&self) -> Option<usize> {
        let (_, m) = self.active_mode()?;
        let c = ModeControls::of(&m);
        (!c.per_led && c.mode_colors.is_some() && !m.colors.is_empty())
            .then(|| self.mode_color_index.min(m.colors.len() - 1))
    }

    pub fn set_mode(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.shown_device() else { return };
        let (id, key) = (d.id, d.key.clone());
        let Some(mode) = d.controller.modes.get(idx).cloned() else {
            return;
        };
        let per_led = ModeControls::of(&mode).per_led;
        self.send(Command::SetMode {
            id,
            mode_idx: idx as u32,
            mode: mode.clone(),
        });
        if per_led {
            self.direct_requested.insert(id);
            // Put the edited colours back.
            if let Some(e) = self.editors.get(&key) {
                self.send(Command::SetColors {
                    id,
                    colors: e.colors(),
                });
            }
        }
        if let Some(dev) = self.store.device_mut(id) {
            dev.controller.active_mode = idx as i32;
        }
        self.note_working_state();
        self.mode_color_index = 0;
        if let Some(c) = mode.colors.first().filter(|_| !per_led) {
            self.picker
                .update(cx, |p, cx| p.set_value(to_hsla(*c), window, cx));
        }
        self.sync_speed(&mode, window, cx);
        cx.notify();
    }

    /// Changes the active mode's settings and sends them.
    pub fn adjust_mode(&mut self, f: impl FnOnce(&mut Mode)) {
        let Some(d) = self.shown_device() else { return };
        let id = d.id;
        let Some((idx, mut mode)) = self.active_mode() else {
            return;
        };
        let before = mode.clone();
        f(&mut mode);
        if mode != before {
            // Show it straight away; the server's update confirms it.
            if let Some(key) = self.selected.clone()
                && let Some(dev) = self
                    .store
                    .by_key(&key)
                    .map(|d| d.id)
                    .and_then(|id| self.store.device_mut(id))
            {
                dev.controller.modes[idx] = mode.clone();
            }
            self.send(Command::SetMode {
                id,
                mode_idx: idx as u32,
                mode,
            });
            self.note_working_state();
        }
    }

    /// Brings the picker and sliders in line after the mode changed.
    pub fn after_mode_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mode_color_index = 0;
        self.speed_synced = None;
        self.sync_picker(window, cx);
        cx.notify();
    }

    pub fn set_mode_speed(&mut self, fraction: f32, cx: &mut Context<Self>) {
        self.adjust_mode(|m| m.speed = from_fraction(fraction, (m.speed_min, m.speed_max)));
        cx.notify();
    }

    pub fn set_mode_direction(&mut self, d: Direction, cx: &mut Context<Self>) {
        self.adjust_mode(|m| m.direction = d);
        cx.notify();
    }

    pub fn set_mode_color(&mut self, slot: usize, c: Color, cx: &mut Context<Self>) {
        self.adjust_mode(|m| {
            if let Some(x) = m.colors.get_mut(slot) {
                *x = c;
            }
        });
        cx.notify();
    }

    pub fn pick_mode_color(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.mode_color_index = slot;
        if let Some(c) = self
            .active_mode()
            .and_then(|(_, m)| m.colors.get(slot).copied())
        {
            self.picker
                .update(cx, |p, cx| p.set_value(to_hsla(c), window, cx));
        }
        cx.notify();
    }

    /// Points the speed slider at a mode's speed.
    pub fn sync_speed(&mut self, mode: &Mode, window: &mut Window, cx: &mut Context<Self>) {
        let f = to_fraction(mode.speed, (mode.speed_min, mode.speed_max));
        self.speed.update(cx, |s, cx| s.set_value(f, window, cx));
    }
}
