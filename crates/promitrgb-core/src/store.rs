//! The UI's view of the backend: connection status and the current device list, kept
//! up to date by applying [`BackendEvent`]s.

use crate::backend::{BackendEvent, ConnectionStatus};
use crate::device::{Device, DeviceKey, category_name, category_rank};

/// Devices and connection state.
#[derive(Debug, Clone)]
pub struct DeviceStore {
    pub status: ConnectionStatus,
    devices: Vec<Device>,
    /// The last few non-fatal errors, newest last.
    pub errors: Vec<String>,
    /// Device detection progress on the server, while it runs.
    pub detection: Option<u32>,
}

impl Default for DeviceStore {
    fn default() -> Self {
        Self {
            status: ConnectionStatus::Connecting,
            devices: Vec::new(),
            errors: Vec::new(),
            detection: None,
        }
    }
}

const MAX_ERRORS: usize = 20;

impl DeviceStore {
    /// Applies one event. Returns `true` if anything visible changed.
    pub fn apply(&mut self, event: BackendEvent) -> bool {
        match event {
            BackendEvent::Status(s) => {
                let changed = self.status != s;
                if matches!(s, ConnectionStatus::Disconnected { .. }) {
                    self.devices.clear();
                }
                self.status = s;
                changed
            }
            BackendEvent::Devices(list) => {
                self.devices = list;
                true
            }
            BackendEvent::DeviceChanged(d) => {
                // The settings refresh sends the same description every few seconds
                // while a device page is open; only a real change needs a redraw.
                match self.devices.iter_mut().find(|x| x.id == d.id) {
                    Some(slot) if *slot == d => false,
                    Some(slot) => {
                        *slot = d;
                        true
                    }
                    None => {
                        self.devices.push(d);
                        true
                    }
                }
            }
            BackendEvent::Colors { id, colors } => match self.device_mut(id) {
                Some(d) if d.controller.colors != colors => {
                    d.controller.colors = colors;
                    true
                }
                _ => false,
            },
            BackendEvent::Detection(d) => {
                let changed = self.detection != d;
                self.detection = d;
                changed
            }
            // The app handles these; the device list follows from the server.
            BackendEvent::Paused { .. }
            | BackendEvent::Resumed { .. }
            | BackendEvent::PauseUnavailable(_)
            | BackendEvent::Drivers(_) => false,
            BackendEvent::Error(e) => {
                self.errors.push(e);
                if self.errors.len() > MAX_ERRORS {
                    self.errors.remove(0);
                }
                true
            }
        }
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn device(&self, id: u32) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn device_mut(&mut self, id: u32) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.id == id)
    }

    pub fn by_key(&self, key: &DeviceKey) -> Option<&Device> {
        self.devices.iter().find(|d| &d.key == key)
    }

    /// Devices grouped for the sidebar: `(category, devices)` in display order, devices
    /// sorted by name within each category.
    pub fn by_category(&self) -> Vec<(&'static str, Vec<&Device>)> {
        let mut sorted: Vec<&Device> = self.devices.iter().collect();
        sorted.sort_by(|a, b| {
            category_rank(a.device_type())
                .cmp(&category_rank(b.device_type()))
                .then_with(|| a.name().cmp(b.name()))
        });
        let mut out: Vec<(&'static str, Vec<&Device>)> = Vec::new();
        for d in sorted {
            let cat = category_name(d.device_type());
            match out.last_mut() {
                Some((c, list)) if *c == cat => list.push(d),
                _ => out.push((cat, vec![d])),
            }
        }
        out
    }
}
