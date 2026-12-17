//! Editing the shown device: selection, painting, palette and undo. The colour model
//! itself is `promitrgb_core::edit`; this glues it to the window and the backend.

use std::time::{Duration, Instant};

use gpui_kit::*;
use promitrgb_core::Color;
use promitrgb_core::backend::Command;
use promitrgb_core::device::{Device, DeviceKey};
use promitrgb_core::edit::DeviceEditor;
use promitrgb_core::palette::DeviceFile;
use promitrgb_core::settings::config_dir;

use crate::app::PromitApp;

/// Picker changes closer together than this count as one drag (one undo step).
const DRAG_MERGE: Duration = Duration::from_millis(600);

pub fn to_hsla(c: Color) -> Hsla {
    rgb(((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32).into()
}

pub fn from_hsla(h: Hsla) -> Color {
    let c = h.to_rgb();
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    Color::rgb(byte(c.r), byte(c.g), byte(c.b))
}

impl PromitApp {
    /// The device on screen.
    pub fn shown_device(&self) -> Option<&Device> {
        self.selected.as_ref().and_then(|k| self.store.by_key(k))
    }

    /// The colours to draw for a device: the edited ones while editing, else the device's.
    pub fn display_colors(&self, d: &Device) -> Vec<Color> {
        match self.editors.get(&d.key) {
            Some(e) if e.colors().len() == d.led_count() => e.colors(),
            _ => d.colors().to_vec(),
        }
    }

    pub fn editor(&self, key: &DeviceKey) -> Option<&DeviceEditor> {
        self.editors.get(key)
    }

    /// The shown device's editor, created from its current colours if needed.
    fn editor_mut(&mut self) -> Option<(&Device, &mut DeviceEditor)> {
        let key = self.selected.clone()?;
        let device = self.store.by_key(&key)?;
        let n = device.led_count();
        let editor = self
            .editors
            .entry(key)
            .or_insert_with(|| DeviceEditor::new(device.colors()));
        // The device changed shape under us (e.g. a different firmware): start over.
        if editor.colors().len() != n {
            *editor = DeviceEditor::new(device.colors());
        }
        Some((device, editor))
    }

    /// The shown device's file (palette), loaded on first use.
    pub fn device_file(&mut self, key: &DeviceKey) -> &mut DeviceFile {
        self.files
            .entry(key.clone())
            .or_insert_with(|| DeviceFile::load(&config_dir(), key))
    }

    fn save_device_file(&self, key: &DeviceKey) {
        if let Some(f) = self.files.get(key)
            && let Err(e) = f.save(&config_dir(), key)
        {
            log::warn!("couldn't save device file: {e}");
        }
    }

    /// Sends the shown device's edited colours (switching it to per-LED mode first).
    fn write_shown(&mut self) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(device) = self.store.by_key(&key) else {
            return;
        };
        let Some(editor) = self.editors.get(&key) else {
            return;
        };
        let id = device.id;
        let needs_direct = !device.is_in_direct_mode() && !self.direct_requested.contains(&id);
        let colors = editor.colors();
        if needs_direct {
            self.direct_requested.insert(id);
            self.send(Command::SetCustomMode { id });
        }
        self.send(Command::SetColors { id, colors });
    }

    /// Points the picker at the current target's colour (without painting).
    fn sync_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .selected
            .as_ref()
            .and_then(|k| self.editors.get(k))
            .map(|e| e.target_color());
        let target = target.or_else(|| {
            let d = self.shown_device()?;
            let colors = d.colors();
            Some(promitrgb_core::edit::Lighting::from_colors(colors).base)
        });
        if let Some(c) = target {
            self.picker
                .update(cx, |p, cx| p.set_value(to_hsla(c), window, cx));
        }
    }

    // ---- selection ----

    pub fn click_key(
        &mut self,
        led: usize,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        if modifiers.shift || modifiers.control || modifiers.platform {
            e.selection.toggle(led);
        } else {
            e.selection.select_only(led);
        }
        self.color_selection = None;
        self.sync_picker(window, cx);
        cx.notify();
    }

    pub fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((d, e)) = self.editor_mut() else {
            return;
        };
        let n = d.led_count();
        e.selection.set(0..n);
        self.color_selection = None;
        self.sync_picker(window, cx);
        cx.notify();
    }

    pub fn select_none(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        e.selection.clear();
        self.color_selection = None;
        self.sync_picker(window, cx);
        cx.notify();
    }

    /// Selects every LED showing `color` (Ctrl-click on a colour in use).
    pub fn select_color(
        &mut self,
        color: Color,
        add: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        let colors = e.colors();
        e.selection.select_color(&colors, color, add);
        self.color_selection = (!add).then_some(color);
        self.sync_picker(window, cx);
        cx.notify();
    }

    // ---- painting ----

    /// Paints the target with `color` as its own undo step (palette clicks).
    pub fn paint(&mut self, color: Color, window: &mut Window, cx: &mut Context<Self>) {
        self.last_paint = None;
        self.apply_paint(color, false, cx);
        self.sync_picker(window, cx);
    }

    /// Paints from the picker, merging a drag into one undo step.
    pub fn paint_from_picker(&mut self, color: Hsla, _window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let continuous = self.last_paint.is_some_and(|t| now - t < DRAG_MERGE);
        self.last_paint = Some(now);
        self.apply_paint(from_hsla(color), continuous, cx);
    }

    fn apply_paint(&mut self, color: Color, continuous: bool, cx: &mut Context<Self>) {
        let from = self.color_selection;
        let Some((d, e)) = self.editor_mut() else {
            return;
        };
        let key = d.key.clone();
        let changed = match from {
            // The selection is "everything that was this colour": recolour it everywhere,
            // keeping the base as the base.
            Some(from) => {
                let f = |l: &mut promitrgb_core::edit::Lighting| l.replace_everywhere(from, color);
                if continuous {
                    e.change_continuous(f)
                } else {
                    e.change(f)
                }
            }
            None => e.paint(color, continuous),
        };
        if from.is_some() {
            self.color_selection = Some(color);
        }
        if changed {
            let palette = &mut self.device_file(&key).palette;
            if continuous && !palette.recent.is_empty() {
                palette.recent[0] = color;
            } else {
                palette.used(color);
            }
            self.save_device_file(&key);
            self.write_shown();
            cx.notify();
        }
    }

    /// Removes the selected keys' own colours, so they show the base colour again.
    pub fn clear_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        let sel: Vec<usize> = e.selection.iter().collect();
        if e.change(|l| l.clear_leds(sel)) {
            self.write_shown();
            self.sync_picker(window, cx);
            cx.notify();
        }
    }

    pub fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        if e.undo() {
            self.color_selection = None;
            self.write_shown();
            self.sync_picker(window, cx);
            cx.notify();
        }
    }

    pub fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        if e.redo() {
            self.color_selection = None;
            self.write_shown();
            self.sync_picker(window, cx);
            cx.notify();
        }
    }

    // ---- palette ----

    /// Saves the current target colour to the device's palette.
    pub fn save_current_color(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.picker.read(cx).value().map(from_hsla) else {
            return;
        };
        let Some(key) = self.selected.clone() else {
            return;
        };
        if self.device_file(&key).palette.save(c) {
            self.save_device_file(&key);
            cx.notify();
        }
    }

    pub fn unsave_color(&mut self, c: Color, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        self.device_file(&key).palette.unsave(c);
        self.save_device_file(&key);
        cx.notify();
    }
}
