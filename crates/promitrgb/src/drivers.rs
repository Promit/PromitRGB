//! Drivers: OpenRGB's detectors, each of which finds one kind of device.
//!
//! The backend reads and changes them (see `promitrgb_core::live`); this keeps the UI's
//! side: the list as the server last reported it, the switches changed but not yet
//! applied, and whether an apply (a save and a rescan) is in flight.

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::*;
use promitrgb_core::backend::{BackendEvent, Command, Driver};
use promitrgb_core::drivers::{Brand, by_brand};

use crate::app::PromitApp;

#[derive(Debug, Default)]
pub struct DriverState {
    /// The server's drivers, or why they can't be shown. `None` until read.
    pub list: Option<Result<Vec<Driver>, String>>,
    /// Switches changed and not applied yet: name -> on.
    pub edits: BTreeMap<String, bool>,
    /// Applying (saving and rescanning).
    pub busy: bool,
    /// Show every driver, not just the ones that are on.
    pub show_all: bool,
    /// The list grouped by brand, made when the list arrives.
    pub brands: Vec<Brand>,
    /// Brands opened or closed by hand, against how the view shows them: open when
    /// searching or showing the ones that are on, closed when showing all. Forgotten
    /// when the view or the search changes.
    pub toggled: BTreeSet<String>,
    pub scroll: UniformListScrollHandle,
}

impl DriverState {
    /// Whether a brand's drivers are shown, in the current view.
    pub fn is_open(&self, brand: &str, searching: bool) -> bool {
        let open_by_default = searching || !self.show_all;
        open_by_default != self.toggled.contains(brand)
    }

    /// Whether `driver` is on, counting changes not applied yet.
    pub fn is_on(&self, driver: &Driver) -> bool {
        self.edits
            .get(&driver.name)
            .copied()
            .unwrap_or(driver.enabled)
    }
}

impl PromitApp {
    /// Asks the server for its drivers (on opening Settings, and after reconnecting
    /// while it's open).
    pub fn request_drivers(&self) {
        self.send(Command::GetDrivers);
    }

    /// Takes a driver list from the backend. `true` when it was one.
    pub fn on_drivers_event(&mut self, ev: &BackendEvent) -> bool {
        let BackendEvent::Drivers(result) = ev else {
            return false;
        };
        self.drivers.busy = false;
        // Changes that now match the server are done.
        if let Ok(list) = result {
            self.drivers
                .edits
                .retain(|name, on| list.iter().any(|d| &d.name == name && d.enabled != *on));
        }
        self.drivers.brands = match result {
            Ok(list) => by_brand(list),
            Err(_) => Vec::new(),
        };
        self.drivers.list = Some(result.clone());
        true
    }

    /// Forgets the list when the connection changes; it's read again when needed.
    pub fn reset_drivers(&mut self) {
        self.drivers.list = None;
        self.drivers.edits.clear();
        self.drivers.busy = false;
    }

    pub fn toggle_driver(&mut self, name: &str, on: bool, cx: &mut Context<Self>) {
        self.set_driver(name, on);
        cx.notify();
    }

    /// Turns every named driver on or off (not applied until "Apply and rescan").
    pub fn set_drivers(&mut self, names: &[String], on: bool, cx: &mut Context<Self>) {
        for name in names {
            self.set_driver(name, on);
        }
        cx.notify();
    }

    fn set_driver(&mut self, name: &str, on: bool) {
        let reported = self
            .drivers
            .list
            .as_ref()
            .and_then(|l| l.as_ref().ok())
            .and_then(|l| l.iter().find(|d| d.name == name))
            .map(|d| d.enabled);
        if reported == Some(on) {
            self.drivers.edits.remove(name);
        } else {
            self.drivers.edits.insert(name.to_string(), on);
        }
    }

    /// Saves the changed switches on the server and rescans.
    pub fn apply_drivers(&mut self, cx: &mut Context<Self>) {
        if self.drivers.edits.is_empty() || self.drivers.busy {
            return;
        }
        self.drivers.busy = true;
        let changes = self
            .drivers
            .edits
            .iter()
            .map(|(n, on)| (n.clone(), *on))
            .collect();
        self.send(Command::SetDrivers(changes));
        cx.notify();
    }

    pub fn discard_driver_edits(&mut self, cx: &mut Context<Self>) {
        self.drivers.edits.clear();
        cx.notify();
    }

    pub fn show_all_drivers(&mut self, all: bool, cx: &mut Context<Self>) {
        if self.drivers.show_all != all {
            self.drivers.show_all = all;
            self.drivers.toggled.clear();
            self.drivers.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    pub fn toggle_brand(&mut self, brand: &str, cx: &mut Context<Self>) {
        if !self.drivers.toggled.remove(brand) {
            self.drivers.toggled.insert(brand.to_string());
        }
        cx.notify();
    }

    /// Opens or closes every listed brand.
    pub fn open_brands(
        &mut self,
        brands: &[String],
        open: bool,
        searching: bool,
        cx: &mut Context<Self>,
    ) {
        for brand in brands {
            if self.drivers.is_open(brand, searching) != open && !self.drivers.toggled.remove(brand)
            {
                self.drivers.toggled.insert(brand.clone());
            }
        }
        cx.notify();
    }

    /// The search changed: brands go back to how the view shows them, from the top.
    pub fn driver_search_changed(&mut self, cx: &mut Context<Self>) {
        self.drivers.toggled.clear();
        self.drivers.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }
}
