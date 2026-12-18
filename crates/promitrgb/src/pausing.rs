//! Pausing devices: OpenRGB lets go of a paused device, so other software can control it.
//!
//! The backend does the work (see `promitrgb_core::live`); this keeps the UI's side: which
//! devices are paused (saved in settings, so they can be listed while the server doesn't
//! report them), which requests are in flight, and whether this connection can pause at
//! all. A server that can't is remembered until the connection ends, and every pause
//! control is greyed meanwhile.

use gpui_kit::*;
use orgb_proto::DeviceType;
use promitrgb_core::backend::{BackendEvent, Command, PauseError};
use promitrgb_core::device::DeviceKey;
use promitrgb_core::settings::PausedDevice;

use crate::app::PromitApp;

/// A pause or resume waiting for the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    Pausing(DeviceType),
    Resuming,
}

/// What a device's pause control should offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PauseState {
    /// Running: offer Pause.
    ///
    /// A device stays [`PauseState::Paused`] even on a server that can't pause, so the
    /// pause can still be forgotten.
    Running,
    /// Paused: offer Resume.
    Paused,
    /// Waiting for the backend.
    Busy(Pending),
    /// This connection can't pause devices (the reason).
    Unavailable(String),
}

/// A message to show in a message box at the next render.
#[derive(Debug, Clone)]
pub struct Alert {
    pub title: String,
    pub detail: String,
}

impl PromitApp {
    pub fn is_paused(&self, key: &DeviceKey) -> bool {
        self.settings.paused_devices.iter().any(|p| &p.key == key)
    }

    /// Paused devices the server isn't listing (it let go of them), for the sidebar.
    pub fn released_devices(&self) -> impl Iterator<Item = &PausedDevice> {
        self.settings
            .paused_devices
            .iter()
            .filter(|p| self.store.by_key(&p.key).is_none())
    }

    pub fn pause_state(&self, key: &DeviceKey) -> PauseState {
        if let Some(p) = self.pause_pending.get(key) {
            return PauseState::Busy(*p);
        }
        // Resume stays available on a server that can't pause, to forget the pause.
        if self.is_paused(key) {
            return PauseState::Paused;
        }
        match &self.pause_unavailable {
            Some(reason) => PauseState::Unavailable(reason.clone()),
            None => PauseState::Running,
        }
    }

    pub fn pause_device(&mut self, key: DeviceKey, cx: &mut Context<Self>) {
        if self.pause_unavailable.is_some() || self.pause_pending.contains_key(&key) {
            return;
        }
        let device_type = self
            .store
            .by_key(&key)
            .map(|d| d.device_type())
            .unwrap_or_default();
        self.pause_pending
            .insert(key.clone(), Pending::Pausing(device_type));
        self.send(Command::Pause(key));
        cx.notify();
    }

    pub fn resume_device(&mut self, key: DeviceKey, cx: &mut Context<Self>) {
        if self.pause_pending.contains_key(&key) {
            return;
        }
        self.pause_pending.insert(key.clone(), Pending::Resuming);
        self.send(Command::Resume(key));
        cx.notify();
    }

    /// The device's display name, from the server or the paused list.
    fn device_name(&self, key: &DeviceKey) -> String {
        self.store
            .by_key(key)
            .map(|d| d.name().to_string())
            .unwrap_or_else(|| key.name.clone())
    }

    /// Takes a pause event from the backend. Returns `false` for other events.
    pub(crate) fn on_pause_event(&mut self, ev: &BackendEvent) -> bool {
        match ev {
            BackendEvent::Paused { key, result } => {
                let pending = self.pause_pending.remove(key);
                match result {
                    Ok(()) => {
                        if !self.is_paused(key) {
                            let device_type = match pending {
                                Some(Pending::Pausing(t)) => t,
                                _ => DeviceType::default(),
                            };
                            self.settings.paused_devices.push(PausedDevice {
                                key: key.clone(),
                                device_type,
                            });
                            self.save_settings();
                        }
                    }
                    Err(e) => {
                        self.pause_failed(&format!("Couldn't pause {}", self.device_name(key)), e)
                    }
                }
                true
            }
            BackendEvent::Resumed { key, result } => {
                self.pause_pending.remove(key);
                match result {
                    Ok(()) => {
                        self.settings.paused_devices.retain(|p| &p.key != key);
                        self.save_settings();
                    }
                    Err(e) => {
                        self.pause_failed(&format!("Couldn't resume {}", self.device_name(key)), e)
                    }
                }
                true
            }
            BackendEvent::PauseUnavailable(e) => {
                self.pause_failed("Paused devices aren't paused on this server", e);
                true
            }
            _ => false,
        }
    }

    fn pause_failed(&mut self, title: &str, e: &PauseError) {
        if e.unsupported {
            self.pause_unavailable = Some(e.message.clone());
        }
        self.alert = Some(Alert {
            title: title.to_string(),
            detail: e.message.clone(),
        });
    }

    /// A new connection may be to a different server: forget what the last one could do.
    pub(crate) fn reset_pause_state(&mut self) {
        self.pause_unavailable = None;
        self.pause_pending.clear();
    }

    /// Shows a waiting alert, if any.
    pub(crate) fn show_alert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(alert) = self.alert.take() else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &alert.title,
            Some(&alert.detail),
            &["OK"],
            cx,
        );
        cx.spawn(async move |_, _| {
            answer.await.ok();
        })
        .detach();
    }
}
