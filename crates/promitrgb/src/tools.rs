//! Editing tools for the keyboard. Select picks keys (click, Ctrl-click, rubber band) and
//! the colour picker recolours what's selected. Paint gives each key clicked or dragged
//! across the picker's colour; the picker then only chooses the brush colour.

use gpui_kit::*;
use promitrgb_core::Color;

use crate::app::PromitApp;
use crate::editing::from_hsla;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Paint,
}

/// A paint stroke in progress.
#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    color: Color,
    /// The last key painted, so moving within a key doesn't repaint it.
    last: Option<usize>,
    /// Whether the stroke has made an undo step yet; later keys merge into it.
    recorded: bool,
}

impl PromitApp {
    pub fn set_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool == tool {
            return;
        }
        self.tool = tool;
        self.stroke = None;
        self.drag = None;
        if tool == Tool::Select {
            // Back to editing the selection: show its colour again.
            self.sync_picker(window, cx);
        }
        cx.notify();
    }

    /// Whether the board is in paint mode (and painting makes sense in this mode).
    pub fn painting(&self) -> bool {
        self.tool == Tool::Paint && self.per_led_active()
    }

    /// The pointer entered or left a key; the paint tool previews its colour there.
    pub fn key_hover(&mut self, led: usize, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(led)
        } else if self.paint_hover == Some(led) {
            None
        } else {
            return;
        };
        if next != self.paint_hover {
            self.paint_hover = next;
            if self.painting() {
                cx.notify();
            }
        }
    }

    /// The pointer moved over the keyboard (`None`: it left). Moves the brush dot.
    pub fn board_pointer(&mut self, p: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if self.paint_pointer != p {
            self.paint_pointer = p;
            if self.painting() {
                cx.notify();
            }
        }
    }

    /// The brush colour and where to draw its dot (relative to the board), while painting
    /// with the pointer over the keyboard.
    pub fn brush_dot(&self, cx: &App) -> Option<(Point<Pixels>, Color)> {
        if !self.painting() {
            return None;
        }
        let p = self.paint_pointer? - self.board.origin.get();
        let c = self.picker.read(cx).value().map(from_hsla)?;
        Some((p, c))
    }

    /// The colour the paint tool would put on `led` (the brush, while the pointer is on it).
    pub fn paint_preview(&self, led: usize, cx: &App) -> Option<Color> {
        if !self.painting() || self.paint_hover != Some(led) {
            return None;
        }
        self.picker.read(cx).value().map(from_hsla)
    }

    pub fn stroke_start(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(color) = self.picker.read(cx).value().map(from_hsla) else {
            return;
        };
        self.stroke = Some(Stroke {
            color,
            last: None,
            recorded: false,
        });
        self.stroke_to(p, cx);
    }

    pub fn stroke_to(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(led) = self.board.key_at(p) else {
            return;
        };
        let Some(mut s) = self.stroke else { return };
        if s.last == Some(led) {
            return;
        }
        s.last = Some(led);
        let Some((_, e)) = self.editor_mut() else {
            return;
        };
        let paint = |l: &mut promitrgb_core::edit::Lighting| l.set_leds([led], s.color);
        let changed = if s.recorded {
            e.change_continuous(paint)
        } else {
            e.change(paint)
        };
        s.recorded |= changed;
        self.stroke = Some(s);
        if changed {
            self.write_shown();
            cx.notify();
        }
    }

    pub fn stroke_end(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.stroke.take() else { return };
        // The click that ends a stroke mustn't also clear the selection.
        self.suppress_board_click = true;
        if s.recorded
            && let Some(key) = self.selected.clone()
        {
            self.device_file(&key).palette.used(s.color);
            self.save_device_file(&key);
        }
        cx.notify();
    }
}
