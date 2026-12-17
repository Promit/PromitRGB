//! An always-visible colour picker: a saturation/brightness square, a hue bar, and either
//! a hex field or H/S/V fields. It replaces gpui-kit's picker, which only comes as a
//! pop-up.
//!
//! Dragging in the square or the bar emits [`ColorFieldEvent::Change`] on every move, and
//! keeps tracking when the pointer leaves the control until the button is released.
//! [`ColorField::set_value`] moves the picker without emitting anything.
//!
//! The values show as plain text and turn into a text field only when clicked. Changing a
//! text field's contents from code makes the page scroll it into view, which would jump
//! the page every time a key was selected.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::style::size;

pub enum ColorFieldEvent {
    /// The user changed the colour (dragging, or a value typed in).
    Change(Hsla),
}

/// Which text fields show under the square: one hex field, or H, S and V.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum FieldMode {
    #[default]
    Hex,
    Hsv,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Square,
    Hue,
}

pub struct ColorField {
    /// Hue, saturation and value, each 0..=1. Hue is kept when the colour is grey or
    /// black, so dragging back out of a corner doesn't jump to red.
    hue: f32,
    sat: f32,
    val: f32,
    mode: FieldMode,
    /// Text fields for hex, hue (degrees), saturation and value (percent).
    inputs: [Entity<InputState>; 4],
    /// The field being typed in, if any.
    editing: Option<usize>,
    square: Rc<Cell<Bounds<Pixels>>>,
    hue_bar: Rc<Cell<Bounds<Pixels>>>,
    dragging: Option<Part>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ColorFieldEvent> for ColorField {}

impl ColorField {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inputs = [0, 1, 2, 3].map(|_| cx.new(|cx| InputState::new(window, cx)));
        let subs = inputs
            .iter()
            .enumerate()
            .map(|(i, input)| {
                cx.subscribe_in(input, window, move |this, _, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        this.commit(i, cx);
                    }
                })
            })
            .collect();
        Self {
            hue: 0.,
            sat: 0.,
            val: 0.,
            mode: FieldMode::default(),
            inputs,
            editing: None,
            square: Rc::default(),
            hue_bar: Rc::default(),
            dragging: None,
            _subs: subs,
        }
    }

    pub fn value(&self) -> Option<Hsla> {
        Some(self.rgb().into())
    }

    /// Shows `color` without emitting a change.
    pub fn set_value(&mut self, color: Hsla, _window: &mut Window, cx: &mut Context<Self>) {
        let c = color.to_rgb();
        let (h, s, v) = rgb_to_hsv(c.r, c.g, c.b);
        if s > 0. && v > 0. {
            self.hue = h;
        }
        if v > 0. {
            self.sat = s;
        }
        self.val = v;
        cx.notify();
    }

    fn rgb(&self) -> Rgba {
        let (r, g, b) = hsv_to_rgb(self.hue, self.sat, self.val);
        Rgba { r, g, b, a: 1. }
    }

    /// The text of each field: hex, then hue in degrees, saturation and value in percent.
    fn texts(&self) -> [String; 4] {
        let n = |v: f32| format!("{}", v.round() as i32);
        [
            hex_of(self.rgb()),
            n(self.hue * 360.),
            n(self.sat * 100.),
            n(self.val * 100.),
        ]
    }

    pub fn set_mode(&mut self, mode: FieldMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.editing = None;
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(ColorFieldEvent::Change(self.rgb().into()));
        cx.notify();
    }

    /// Turns field `i` into a text field holding its value, ready to type in.
    fn start_edit(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.texts()[i].clone();
        self.editing = Some(i);
        self.inputs[i].update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Applies what was typed in field `i` (Enter or leaving the field).
    fn commit(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.editing != Some(i) {
            return;
        }
        self.editing = None;
        cx.notify();
        let text = self.inputs[i].read(cx).value().to_string();
        if text.trim() == self.texts()[i] {
            return;
        }
        if i == 0 {
            if let Some(c) = parse_hex(&text) {
                let (h, s, v) = rgb_to_hsv(c.r, c.g, c.b);
                if s > 0. && v > 0. {
                    self.hue = h;
                }
                if v > 0. {
                    self.sat = s;
                }
                self.val = v;
                self.changed(cx);
            }
            return;
        }
        let max = if i == 1 { 360. } else { 100. };
        let Ok(n) = text.trim().trim_end_matches(['%', '°']).parse::<f32>() else {
            return; // not a number: the old value shows again
        };
        let f = n.clamp(0., max) / max;
        // Set exactly what was typed (not via RGB), so the hue survives grey colours.
        match i {
            1 => self.hue = f.min(0.9999),
            2 => self.sat = f,
            _ => self.val = f,
        }
        self.changed(cx);
    }

    fn drag_to(
        &mut self,
        part: Part,
        p: Point<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fraction = |b: Bounds<Pixels>| {
            let x = ((p.x - b.origin.x) / b.size.width).clamp(0., 1.);
            let y = ((p.y - b.origin.y) / b.size.height).clamp(0., 1.);
            (x, y)
        };
        match part {
            Part::Square => {
                let (x, y) = fraction(self.square.get());
                self.sat = x;
                self.val = 1. - y;
            }
            Part::Hue => {
                let (x, _) = fraction(self.hue_bar.get());
                self.hue = x.min(0.9999);
            }
        }
        self.changed(cx);
    }

    fn start_drag(
        &mut self,
        part: Part,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dragging = Some(part);
        self.drag_to(part, ev.position, window, cx);
    }
}

impl Render for ColorField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let pure_hue: Hsla = {
            let (r, g, b) = hsv_to_rgb(self.hue, 1., 1.);
            Rgba { r, g, b, a: 1. }.into()
        };
        let current: Hsla = self.rgb().into();
        let texts = self.texts();
        let white = hsla(0., 0., 1., 1.);
        let black = hsla(0., 0., 0., 1.);
        let clear = |c: Hsla| Hsla { a: 0., ..c };
        let capture = |cell: Rc<Cell<Bounds<Pixels>>>| {
            canvas(move |b, _, _| cell.set(b), |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full()
        };
        let handle_border = if self.val > 0.5 && self.sat < 0.5 {
            black
        } else {
            white
        };

        let square = div()
            .id("color-square")
            .relative()
            .w_full()
            .h(size::PICKER_SQUARE_HEIGHT)
            .rounded(theme.radius)
            .overflow_hidden()
            .cursor_crosshair()
            .bg(pure_hue)
            .child(div().absolute().size_full().bg(linear_gradient(
                90.,
                linear_color_stop(white, 0.),
                linear_color_stop(clear(white), 1.),
            )))
            .child(div().absolute().size_full().bg(linear_gradient(
                180.,
                linear_color_stop(clear(black), 0.),
                linear_color_stop(black, 1.),
            )))
            .child(capture(self.square.clone()))
            .child(
                div()
                    .absolute()
                    .left(relative(self.sat))
                    .top(relative(1. - self.val))
                    .ml(-size::PICKER_HANDLE / 2.)
                    .mt(-size::PICKER_HANDLE / 2.)
                    .size(size::PICKER_HANDLE)
                    .rounded_full()
                    .border_2()
                    .border_color(handle_border)
                    .bg(current),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.start_drag(Part::Square, ev, window, cx)
                }),
            );

        let stops: Vec<Hsla> = (0..=6)
            .map(|i| {
                let (r, g, b) = hsv_to_rgb(i as f32 / 6., 1., 1.);
                Rgba { r, g, b, a: 1. }.into()
            })
            .collect();
        let hue_bar = div()
            .id("color-hue")
            .relative()
            .w_full()
            .h(size::PICKER_HUE_HEIGHT)
            .cursor_pointer()
            .child(
                h_flex()
                    .size_full()
                    .rounded(theme.radius)
                    .overflow_hidden()
                    .children(stops.windows(2).map(|w| {
                        div().flex_1().h_full().bg(linear_gradient(
                            90.,
                            linear_color_stop(w[0], 0.),
                            linear_color_stop(w[1], 1.),
                        ))
                    })),
            )
            .child(capture(self.hue_bar.clone()))
            .child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .bottom(px(-2.))
                    .left(relative(self.hue))
                    .ml(px(-3.))
                    .w(px(6.))
                    .rounded(px(2.))
                    .border_2()
                    .border_color(white)
                    .shadow_sm(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.start_drag(Part::Hue, ev, window, cx)
                }),
            );

        // While dragging, follow the pointer anywhere in the window until release.
        let follow = self.dragging.map(|part| {
            let entity = cx.entity();
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let e = entity.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        e.update(cx, |this, cx| {
                            if ev.pressed_button == Some(MouseButton::Left) {
                                this.drag_to(part, ev.position, window, cx);
                            } else {
                                this.dragging = None;
                                cx.notify();
                            }
                        });
                    });
                    let e = entity.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            e.update(cx, |this, cx| {
                                this.dragging = None;
                                cx.notify();
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        v_flex()
            .w_full()
            .gap(size::SMALL_GAP)
            .child(square)
            .child(hue_bar)
            .child(
                h_flex()
                    .gap(size::SMALL_GAP)
                    .child(
                        div()
                            .size(size::PALETTE_SWATCH)
                            .flex_none()
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .bg(current),
                    )
                    .child(match self.mode {
                        FieldMode::Hex => field(self, 0, None, &texts, cx).flex_1(),
                        FieldMode::Hsv => h_flex().flex_1().min_w_0().gap_1().children(
                            [(1, "H"), (2, "S"), (3, "V")].map(|(i, label)| {
                                field(self, i, Some(label), &texts, cx).flex_1().min_w_0()
                            }),
                        ),
                    })
                    .child({
                        let mode_button = |id: &'static str, label: &'static str, m: FieldMode| {
                            Button::new(id)
                                .label(label)
                                .selected(self.mode == m)
                                .on_click(cx.listener(move |this, _, _, cx| this.set_mode(m, cx)))
                        };
                        ButtonGroup::new("color-field-mode")
                            .outline()
                            .xsmall()
                            .child(mode_button("color-mode-hex", "Hex", FieldMode::Hex))
                            .child(mode_button("color-mode-hsv", "HSV", FieldMode::Hsv))
                    }),
            )
            .when_some(follow, |s, f| s.child(f))
    }
}

/// One value: plain text that turns into a text field when clicked (see the module docs).
fn field(
    this: &ColorField,
    i: usize,
    label: Option<&'static str>,
    texts: &[String; 4],
    cx: &mut Context<ColorField>,
) -> Div {
    let theme = cx.theme().clone();
    let body = if this.editing == Some(i) {
        div()
            .flex_1()
            .min_w_0()
            .child(Input::new(&this.inputs[i]).small())
            .into_any_element()
    } else {
        div()
            .id(("color-value", i))
            .flex_1()
            .min_w_0()
            .h(size::PICKER_FIELD_HEIGHT)
            .px_2()
            .flex()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.input)
            .bg(theme.background)
            .text_sm()
            .cursor_text()
            .truncate()
            .child(texts[i].clone())
            .on_click(cx.listener(move |this, _, window, cx| this.start_edit(i, window, cx)))
            .into_any_element()
    };
    h_flex()
        .gap_0p5()
        .when_some(label, |s, l| {
            s.child(div().text_xs().text_color(theme.muted_foreground).child(l))
        })
        .child(body)
}

fn hex_of(c: Rgba) -> String {
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02X}{:02X}{:02X}", byte(c.r), byte(c.g), byte(c.b))
}

/// `#RRGGBB`, `RRGGBB`, `#RGB` or `RGB`.
fn parse_hex(s: &str) -> Option<Rgba> {
    let s = s.trim().trim_start_matches('#');
    let digits: Vec<u8> = s
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()?;
    let (r, g, b) = match digits.as_slice() {
        [r, g, b] => (r * 17, g * 17, b * 17),
        [r1, r2, g1, g2, b1, b2] => (r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2),
        _ => return None,
    };
    let f = |v: u8| v as f32 / 255.;
    Some(Rgba {
        r: f(r),
        g: f(g),
        b: f(b),
        a: 1.,
    })
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0. {
        0.
    } else if max == r {
        ((g - b) / d).rem_euclid(6.) / 6.
    } else if max == g {
        ((b - r) / d + 2.) / 6.
    } else {
        ((r - g) / d + 4.) / 6.
    };
    let s = if max == 0. { 0. } else { d / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h6 = (h.rem_euclid(1.)) * 6.;
    let c = v * s;
    let x = c * (1. - (h6 % 2. - 1.).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = v - c;
    (r + m, g + m, b + m)
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings in GPUI's own `test` macro.
    use super::{hex_of, hsv_to_rgb, parse_hex, rgb_to_hsv};

    #[test]
    fn hsv_round_trips() {
        for &(r, g, b) in &[(1., 0., 0.), (0.2, 0.6, 0.4), (0., 0., 1.), (0.5, 0.5, 0.5)] {
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let (r2, g2, b2) = hsv_to_rgb(h, s, v);
            assert!((r - r2).abs() < 1e-5 && (g - g2).abs() < 1e-5 && (b - b2).abs() < 1e-5);
        }
    }

    #[test]
    fn parses_hex() {
        assert_eq!(hex_of(parse_hex("#ff8000").unwrap()), "#FF8000");
        assert_eq!(hex_of(parse_hex("0f0").unwrap()), "#00FF00");
        assert!(parse_hex("#12345").is_none());
        assert!(parse_hex("zzzzzz").is_none());
    }
}
