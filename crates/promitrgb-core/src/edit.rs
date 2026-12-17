//! Editing a device's colours: the colour model, selection and undo.
//!
//! A device's lighting is a [`Lighting`]: a base colour for every LED, then individual
//! key colours on top. (M6 adds user groups between the two, in a priority stack.)
//! [`Lighting::flatten`] turns that into one colour per LED, which is what gets written
//! to the device.

use std::collections::{BTreeMap, BTreeSet};

use orgb_proto::Color;
use serde::{Deserialize, Serialize};

/// The colour model for one device.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Lighting {
    /// Colour for every LED nothing else sets.
    pub base: Color,
    /// Individual LED colours, by LED index. Always on top.
    pub individual: BTreeMap<usize, Color>,
}

impl Lighting {
    /// A model that reproduces `colors` exactly: the most common colour becomes the base,
    /// the rest become individual colours.
    pub fn from_colors(colors: &[Color]) -> Self {
        let mut counts: BTreeMap<Color, usize> = BTreeMap::new();
        for c in colors {
            *counts.entry(*c).or_default() += 1;
        }
        // Most common; ties go to the darker (lower) colour, so all-black stays black.
        let base = counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(c, _)| *c)
            .unwrap_or(Color::BLACK);
        let individual = colors
            .iter()
            .enumerate()
            .filter(|(_, c)| **c != base)
            .map(|(i, c)| (i, *c))
            .collect();
        Self { base, individual }
    }

    /// One colour per LED.
    pub fn flatten(&self, led_count: usize) -> Vec<Color> {
        let mut out = vec![self.base; led_count];
        for (&i, &c) in &self.individual {
            if let Some(slot) = out.get_mut(i) {
                *slot = c;
            }
        }
        out
    }

    /// Sets these LEDs' individual colour.
    pub fn set_leds(&mut self, leds: impl IntoIterator<Item = usize>, color: Color) {
        for i in leds {
            self.individual.insert(i, color);
        }
    }

    /// Removes these LEDs' individual colours (they show the base again).
    pub fn clear_leds(&mut self, leds: impl IntoIterator<Item = usize>) {
        for i in leds {
            self.individual.remove(&i);
        }
    }

    /// Changes every use of `from` (base and individual) to `to`.
    pub fn replace_everywhere(&mut self, from: Color, to: Color) {
        if self.base == from {
            self.base = to;
        }
        for c in self.individual.values_mut() {
            if *c == from {
                *c = to;
            }
        }
        self.simplify();
    }

    /// Drops individual colours equal to the base (they change nothing).
    pub fn simplify(&mut self) {
        let base = self.base;
        self.individual.retain(|_, c| *c != base);
    }
}

/// Colours in use on a device, most used first: `(colour, LED count)`.
pub fn colors_in_use(colors: &[Color]) -> Vec<(Color, usize)> {
    let mut counts: BTreeMap<Color, usize> = BTreeMap::new();
    for c in colors {
        *counts.entry(*c).or_default() += 1;
    }
    let mut v: Vec<(Color, usize)> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// Selected LEDs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selection(BTreeSet<usize>);

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn contains(&self, led: usize) -> bool {
        self.0.contains(&led)
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().copied()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Plain click: just this LED.
    pub fn select_only(&mut self, led: usize) {
        self.0.clear();
        self.0.insert(led);
    }

    /// Ctrl- or Shift-click: add or remove this LED.
    pub fn toggle(&mut self, led: usize) {
        if !self.0.remove(&led) {
            self.0.insert(led);
        }
    }

    pub fn add(&mut self, leds: impl IntoIterator<Item = usize>) {
        self.0.extend(leds);
    }

    pub fn set(&mut self, leds: impl IntoIterator<Item = usize>) {
        self.0 = leds.into_iter().collect();
    }

    /// Every LED showing `color` (Ctrl-click on a colour in use).
    pub fn select_color(&mut self, colors: &[Color], color: Color, add: bool) {
        if !add {
            self.0.clear();
        }
        self.0.extend(
            colors
                .iter()
                .enumerate()
                .filter(|(_, c)| **c == color)
                .map(|(i, _)| i),
        );
    }
}

/// Undo and redo for one value.
#[derive(Debug, Clone)]
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    limit: usize,
}

impl<T: Clone + PartialEq> History<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit,
        }
    }

    /// Records `before` (the state prior to a change). Clears redo.
    pub fn record(&mut self, before: T) {
        if self.undo.last() == Some(&before) {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Steps back: returns the state to restore, given the current one.
    pub fn undo(&mut self, current: T) -> Option<T> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        Some(prev)
    }

    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// Everything being edited on one device.
#[derive(Debug, Clone)]
pub struct DeviceEditor {
    pub lighting: Lighting,
    pub selection: Selection,
    history: History<Lighting>,
    led_count: usize,
}

/// How many steps undo keeps.
pub const UNDO_LIMIT: usize = 200;

impl DeviceEditor {
    /// Starts editing from the device's current colours.
    pub fn new(colors: &[Color]) -> Self {
        Self {
            lighting: Lighting::from_colors(colors),
            selection: Selection::default(),
            history: History::new(UNDO_LIMIT),
            led_count: colors.len(),
        }
    }

    pub fn colors(&self) -> Vec<Color> {
        self.lighting.flatten(self.led_count)
    }

    /// Applies a change as one undo step. Returns true if anything changed.
    pub fn change(&mut self, f: impl FnOnce(&mut Lighting)) -> bool {
        let before = self.lighting.clone();
        f(&mut self.lighting);
        self.lighting.simplify();
        if self.lighting == before {
            return false;
        }
        self.history.record(before);
        true
    }

    /// Like [`change`](Self::change), but merges into the previous undo step: for live
    /// drags (the colour picker), so a whole drag is one undo step. Use `change` for the
    /// first update of a drag and this for the rest.
    pub fn change_continuous(&mut self, f: impl FnOnce(&mut Lighting)) -> bool {
        let before = self.lighting.clone();
        f(&mut self.lighting);
        self.lighting.simplify();
        self.lighting != before
    }

    /// The colour to edit: the selected LEDs', or the base colour with nothing selected.
    pub fn target_color(&self) -> Color {
        let colors = self.colors();
        self.selection
            .iter()
            .next()
            .and_then(|i| colors.get(i).copied())
            .unwrap_or(self.lighting.base)
    }

    /// Paints the selection, or the base colour with nothing selected.
    pub fn paint(&mut self, color: Color, continuous: bool) -> bool {
        let sel: Vec<usize> = self.selection.iter().collect();
        let f = |l: &mut Lighting| {
            if sel.is_empty() {
                l.base = color;
            } else {
                l.set_leds(sel.iter().copied(), color);
            }
        };
        if continuous {
            self.change_continuous(f)
        } else {
            self.change(f)
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo(self.lighting.clone()) {
            Some(prev) => {
                self.lighting = prev;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo(self.lighting.clone()) {
            Some(next) => {
                self.lighting = next;
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }
}
