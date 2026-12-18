//! Editing a device's colours: the colour model, selection and undo.
//!
//! A device's lighting is a [`Lighting`], a priority stack:
//!
//! 1. the base colour, for every LED;
//! 2. user groups, in the user's order (later groups win where they overlap);
//! 3. individual key colours, always on top.
//!
//! [`Lighting::flatten`] turns that into one colour per LED, which is what gets written
//! to the device.

use std::collections::{BTreeMap, BTreeSet};

use orgb_proto::Color;
use serde::{Deserialize, Serialize};

/// A named set of LEDs with one colour: a layer in the stack.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    /// Stable within a device (survives reordering and renaming).
    pub id: u32,
    pub name: String,
    /// LED indices (the device's own numbering, from 0).
    pub leds: BTreeSet<usize>,
    pub color: Color,
    /// Hidden groups don't contribute (a quick way to compare with and without).
    #[serde(default = "yes")]
    pub visible: bool,
}

fn yes() -> bool {
    true
}

/// The colour model for one device.
#[derive(schemars::JsonSchema, Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    /// Colour for every LED nothing else sets.
    pub base: Color,
    /// Groups, lowest priority first.
    pub groups: Vec<Group>,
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
        Self {
            base,
            groups: Vec::new(),
            individual,
        }
    }

    /// One colour per LED.
    pub fn flatten(&self, led_count: usize) -> Vec<Color> {
        let mut out = vec![self.base; led_count];
        for g in self.groups.iter().filter(|g| g.visible) {
            for &i in &g.leds {
                if let Some(slot) = out.get_mut(i) {
                    *slot = g.color;
                }
            }
        }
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

    /// Removes these LEDs' individual colours (they show their group or the base again).
    pub fn clear_leds(&mut self, leds: impl IntoIterator<Item = usize>) {
        for i in leds {
            self.individual.remove(&i);
        }
    }

    /// Which layer decides an LED's colour.
    pub fn source_of(&self, led: usize) -> Source {
        if self.individual.contains_key(&led) {
            return Source::Individual;
        }
        match self
            .groups
            .iter()
            .rev()
            .find(|g| g.visible && g.leds.contains(&led))
        {
            Some(g) => Source::Group(g.id),
            None => Source::Base,
        }
    }

    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: u32) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    /// Adds a group on top of the others. Returns its id.
    pub fn add_group(
        &mut self,
        name: impl Into<String>,
        leds: impl IntoIterator<Item = usize>,
        color: Color,
    ) -> u32 {
        let id = self.groups.iter().map(|g| g.id + 1).max().unwrap_or(1);
        self.groups.push(Group {
            id,
            name: name.into(),
            leds: leds.into_iter().collect(),
            color,
            visible: true,
        });
        id
    }

    pub fn remove_group(&mut self, id: u32) {
        self.groups.retain(|g| g.id != id);
    }

    /// Moves a group up (towards the top of the stack, `delta` > 0) or down.
    pub fn move_group(&mut self, id: u32, delta: i32) {
        let Some(i) = self.groups.iter().position(|g| g.id == id) else {
            return;
        };
        let j = (i as i32 + delta).clamp(0, self.groups.len() as i32 - 1) as usize;
        let g = self.groups.remove(i);
        self.groups.insert(j, g);
    }

    /// A name like "Group 3" that isn't taken.
    pub fn next_group_name(&self) -> String {
        (1..)
            .map(|n| format!("Group {n}"))
            .find(|n| !self.groups.iter().any(|g| &g.name == n))
            .unwrap()
    }

    /// Changes every use of `from` (base, groups and individual) to `to`.
    pub fn replace_everywhere(&mut self, from: Color, to: Color) {
        if self.base == from {
            self.base = to;
        }
        for g in &mut self.groups {
            if g.color == from {
                g.color = to;
            }
        }
        for c in self.individual.values_mut() {
            if *c == from {
                *c = to;
            }
        }
        self.simplify();
    }

    /// Drops individual colours that change nothing (equal to what's under them).
    pub fn simplify(&mut self) {
        let under = {
            let mut copy = self.clone();
            copy.individual.clear();
            copy
        };
        let max = self.individual.keys().max().map_or(0, |m| m + 1);
        let below = under.flatten(max);
        self.individual.retain(|i, c| below.get(*i) != Some(c));
    }
}

/// Which layer an LED's colour comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Base,
    Group(u32),
    Individual,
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
    /// The group being edited: painting sets its colour instead of key colours.
    pub active_group: Option<u32>,
    history: History<Lighting>,
    led_count: usize,
}

/// How many steps undo keeps.
pub const UNDO_LIMIT: usize = 200;

impl DeviceEditor {
    /// An editor that starts from a saved layer stack.
    pub fn with_lighting(lighting: Lighting, led_count: usize) -> Self {
        let mut e = Self::new(&lighting.flatten(led_count));
        e.lighting = lighting;
        e
    }

    /// Starts editing from the device's current colours.
    pub fn new(colors: &[Color]) -> Self {
        Self {
            lighting: Lighting::from_colors(colors),
            selection: Selection::default(),
            active_group: None,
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

    /// The colour to edit: the active group's, the selected LEDs', or the base colour
    /// with nothing selected.
    pub fn target_color(&self) -> Color {
        if let Some(g) = self.active_group.and_then(|id| self.lighting.group(id)) {
            return g.color;
        }
        let colors = self.colors();
        self.selection
            .iter()
            .next()
            .and_then(|i| colors.get(i).copied())
            .unwrap_or(self.lighting.base)
    }

    /// Paints the active group, else the selection, else the base colour.
    pub fn paint(&mut self, color: Color, continuous: bool) -> bool {
        let sel: Vec<usize> = self.selection.iter().collect();
        let group = self.active_group;
        let f = |l: &mut Lighting| {
            if let Some(g) = group.and_then(|id| l.group_mut(id)) {
                g.color = color;
            } else if sel.is_empty() {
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

    /// Makes the current selection a new group on top, in `color`. The keys' individual
    /// colours are removed so the group shows. Returns the group's id.
    pub fn group_from_selection(&mut self, color: Color) -> Option<u32> {
        if self.selection.is_empty() {
            return None;
        }
        let leds: Vec<usize> = self.selection.iter().collect();
        let mut id = None;
        self.change(|l| {
            l.clear_leds(leds.iter().copied());
            let name = l.next_group_name();
            id = Some(l.add_group(name, leds, color));
        });
        self.active_group = id;
        id
    }

    /// Drops the active group if it no longer exists (after undo, say).
    fn fix_active_group(&mut self) {
        if let Some(id) = self.active_group
            && self.lighting.group(id).is_none()
        {
            self.active_group = None;
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo(self.lighting.clone()) {
            Some(prev) => {
                self.lighting = prev;
                self.fix_active_group();
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo(self.lighting.clone()) {
            Some(next) => {
                self.lighting = next;
                self.fix_active_group();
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
