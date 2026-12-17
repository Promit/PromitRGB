//! Rubber-band selection: drag on the keyboard's chassis to select every key the
//! rectangle touches. Ctrl or Shift adds to the selection.

use gpui_kit::*;

use crate::app::PromitApp;

/// Drags shorter than this are clicks.
const MIN_DRAG: Pixels = px(4.);

/// Where the keyboard was drawn last frame, to map mouse positions to keys.
#[derive(Default, Clone)]
pub struct BoardGeometry {
    /// The board's top-left corner in window coordinates (set while painting).
    pub origin: std::rc::Rc<std::cell::Cell<Point<Pixels>>>,
    /// Each key's LED and rectangle, relative to the board.
    pub keys: Vec<(usize, Bounds<Pixels>)>,
}

impl BoardGeometry {
    fn local(&self, p: Point<Pixels>) -> Point<Pixels> {
        p - self.origin.get()
    }

    pub(crate) fn key_at(&self, p: Point<Pixels>) -> Option<usize> {
        let p = self.local(p);
        self.keys
            .iter()
            .find(|(_, b)| b.contains(&p))
            .map(|(l, _)| *l)
    }
}

/// A drag in progress, in window coordinates.
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    pub start: Point<Pixels>,
    pub end: Point<Pixels>,
    pub add: bool,
}

impl Drag {
    fn is_drag(&self) -> bool {
        (self.end.x - self.start.x).abs() > MIN_DRAG || (self.end.y - self.start.y).abs() > MIN_DRAG
    }

    /// The rectangle relative to the board.
    pub fn local_bounds(&self, g: &BoardGeometry) -> Bounds<Pixels> {
        let (a, b) = (g.local(self.start), g.local(self.end));
        Bounds::from_corners(
            point(a.x.min(b.x), a.y.min(b.y)),
            point(a.x.max(b.x), a.y.max(b.y)),
        )
    }
}

impl PromitApp {
    pub fn drag_start(&mut self, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.suppress_board_click = false;
        log::debug!(
            "drag start at {:?}, board origin {:?}, key {:?}",
            ev.position,
            self.board.origin.get(),
            self.board.key_at(ev.position)
        );
        if self.painting() {
            self.stroke_start(ev.position, cx);
            return;
        }
        if !self.per_led_active() || self.board.key_at(ev.position).is_some() {
            return;
        }
        let m = ev.modifiers;
        self.drag = Some(Drag {
            start: ev.position,
            end: ev.position,
            add: m.shift || m.control || m.platform,
        });
        cx.notify();
    }

    pub fn drag_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.stroke.is_some() {
            if ev.pressed_button == Some(MouseButton::Left) {
                self.stroke_to(ev.position, cx);
            } else {
                self.stroke_end(cx);
            }
            return;
        }
        let Some(d) = &mut self.drag else { return };
        if ev.pressed_button != Some(MouseButton::Left) {
            // Released outside the board: finish there.
            self.drag_end(window, cx);
            return;
        }
        d.end = ev.position;
        cx.notify();
    }

    pub fn drag_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stroke.is_some() {
            self.stroke_end(cx);
            return;
        }
        let Some(d) = self.drag.take() else { return };
        log::debug!("drag end {d:?}");
        cx.notify();
        if !d.is_drag() {
            return;
        }
        let rect = d.local_bounds(&self.board);
        let hit: Vec<usize> = self
            .board
            .keys
            .iter()
            .filter(|(_, b)| b.intersects(&rect))
            .map(|(l, _)| *l)
            .collect();
        // The click that ends a drag mustn't clear what it selected.
        self.suppress_board_click = true;
        self.select_leds(hit, d.add, window, cx);
    }
}
