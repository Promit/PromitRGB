//! Backends: where devices come from and where changes go.
//!
//! The UI talks to a backend through a [`BackendHandle`]: it sends [`Command`]s and reads
//! [`BackendEvent`]s when the handle's waker tells it some have arrived. Each backend runs on its own thread, so the UI never blocks on the
//! network. [`MockBackend`] serves devices from JSON (tests, demos, UI work without
//! hardware); the live backend (in `live.rs`) talks to an OpenRGB server.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use orgb_proto::{Color, Controller, Mode};

use crate::device::{Device, DeviceKey};

/// Something the UI asks the backend to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Re-read the device list.
    Refresh,
    /// Set every LED of a device (one colour per LED).
    SetColors { id: u32, colors: Vec<Color> },
    /// Switch the device to its per-LED mode.
    SetCustomMode { id: u32 },
    /// Activate a mode with these settings (not saved to the device).
    SetMode { id: u32, mode_idx: u32, mode: Mode },
    /// Activate a zone's mode (`mode_idx` -1 returns the zone to the device mode).
    SetZoneMode {
        id: u32,
        zone: u32,
        mode_idx: i32,
        mode: Mode,
    },
    /// Write a mode to the device's onboard memory. Explicit user action only.
    SaveMode { id: u32, mode_idx: u32, mode: Mode },
    /// Change one of the device's own settings (DPI, polling rate), by its key in the
    /// device-specific configuration. See [`crate::device_settings`].
    SetDeviceSetting {
        id: u32,
        key: String,
        value: serde_json::Value,
    },
    /// Set how many LEDs a resizable zone has. The server saves it, and some devices
    /// store it themselves. Explicit user action only.
    ResizeZone { id: u32, zone: u32, size: u32 },
    /// Ask the server to read the device's settings again, in case its own buttons
    /// changed them. PromitRGB's OpenRGB build rereads on any settings request, so this
    /// sends an empty one; the answer comes back as a device update.
    RefreshDeviceSettings { id: u32 },
    /// Ask the server to let go of a device so other software can control it. Answered
    /// with [`BackendEvent::Paused`].
    Pause(DeviceKey),
    /// Take a paused device back. Answered with [`BackendEvent::Resumed`].
    Resume(DeviceKey),
    /// Read the server's drivers (OpenRGB's detectors). Answered with
    /// [`BackendEvent::Drivers`].
    GetDrivers,
    /// Turn drivers on or off by name, save that in the server's settings, and rescan
    /// so it takes effect. Answered with [`BackendEvent::Drivers`].
    SetDrivers(Vec<(String, bool)>),
    /// Stop the backend thread.
    Shutdown,
    /// Not from the UI: wakes the backend thread because something it waits on (a server
    /// notification) has arrived. Does nothing by itself.
    Wake,
}

/// The backend's connection state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    /// No server was running; PromitRGB launched OpenRGB and is waiting for it.
    StartingServer,
    /// Connected; carries the server's name when it gave one.
    Connected {
        server: String,
    },
    /// Not connected; carries a message for the user.
    Disconnected {
        reason: String,
    },
}

/// Something the backend tells the UI.
// Device descriptions are large but rare; boxing them buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum BackendEvent {
    Status(ConnectionStatus),
    /// The full device list (sent on connect and whenever the list changes).
    Devices(Vec<Device>),
    /// One device's description changed (mode, zones...).
    DeviceChanged(Device),
    /// One device's colours changed.
    Colors {
        id: u32,
        colors: Vec<Color>,
    },
    /// A problem worth showing the user that doesn't end the connection.
    Error(String),
    /// The server is detecting devices (`Some(percent)`) or has finished (`None`).
    Detection(Option<u32>),
    /// The outcome of [`Command::Pause`].
    Paused {
        key: DeviceKey,
        result: Result<(), PauseError>,
    },
    /// Paused devices can't be kept paused on this connection (found when connecting).
    /// Holds for the rest of the connection, like an unsupported [`PauseError`].
    PauseUnavailable(PauseError),
    /// The outcome of [`Command::Resume`].
    Resumed {
        key: DeviceKey,
        result: Result<(), PauseError>,
    },
    /// The server's drivers, sorted by name, or why they can't be shown or changed.
    Drivers(Result<Vec<Driver>, String>),
}

/// One of the server's drivers: an OpenRGB detector, which finds one kind of device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Driver {
    pub name: String,
    pub enabled: bool,
}

/// The drivers in a `Detectors` settings object (`{"detectors": {name: on}}`), by name.
pub fn drivers_from_settings(detectors: &serde_json::Value) -> Vec<Driver> {
    let mut list: Vec<Driver> = detectors
        .get("detectors")
        .and_then(|d| d.as_object())
        .map(|map| {
            map.iter()
                .map(|(name, on)| Driver {
                    name: name.clone(),
                    enabled: on.as_bool().unwrap_or(true),
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by_key(|d| d.name.to_lowercase());
    list
}

/// Why a device couldn't be paused or resumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PauseError {
    pub message: String,
    /// The server can't pause single devices at all (as opposed to this device or this
    /// attempt failing). Holds for the rest of the connection.
    pub unsupported: bool,
}

impl PauseError {
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            unsupported: true,
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            unsupported: false,
        }
    }
}

/// The UI's end of a running backend.
pub struct BackendHandle {
    tx: Sender<Command>,
    rx: Receiver<BackendEvent>,
    waker: Waker,
    thread: Option<JoinHandle<()>>,
}

/// Called after each event is queued, from a backend thread.
type Waker = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

impl std::fmt::Debug for BackendHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackendHandle").finish_non_exhaustive()
    }
}

impl BackendHandle {
    /// Runs `worker` on a new thread with the other ends of the channels.
    pub fn spawn(
        name: &str,
        worker: impl FnOnce(Receiver<Command>, Sender<Command>, Sender<BackendEvent>) + Send + 'static,
    ) -> Self {
        let (tx, cmd_rx) = mpsc::channel();
        let (worker_tx, worker_rx) = mpsc::channel::<BackendEvent>();
        let (ev_tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn({
                // The worker's own way into its command queue, for its other threads.
                let poke = tx.clone();
                move || worker(cmd_rx, poke, worker_tx)
            })
            .expect("spawn backend thread");
        // Passes events on and wakes the UI. It blocks while there are none, and ends when
        // the worker's senders are gone.
        let waker: Waker = Arc::default();
        let wake = waker.clone();
        std::thread::Builder::new()
            .name(format!("{name} events"))
            .spawn(move || {
                for ev in worker_rx {
                    if ev_tx.send(ev).is_err() {
                        break;
                    }
                    if let Some(w) = wake.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        w();
                    }
                }
            })
            .expect("spawn backend event thread");
        Self {
            tx,
            rx,
            waker,
            thread: Some(thread),
        }
    }

    /// Calls `wake` (on a backend thread) whenever an event arrives, and once now for any
    /// already waiting. Replaces an earlier waker.
    pub fn set_waker(&self, wake: impl Fn() + Send + 'static) {
        wake();
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(wake));
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }

    /// The next event, if one is waiting.
    pub fn try_recv(&self) -> Option<BackendEvent> {
        self.rx.try_recv().ok()
    }

    /// Everything waiting, in order.
    pub fn drain(&self) -> Vec<BackendEvent> {
        self.rx.try_iter().collect()
    }

    /// Waits up to `timeout` for an event (tests).
    pub fn recv_timeout(&self, timeout: Duration) -> Option<BackendEvent> {
        self.rx.recv_timeout(timeout).ok()
    }
}

impl Drop for BackendHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Merges a burst of commands so only the latest colours per device are written.
/// Order is otherwise kept: a mode change between two colour updates stays between them,
/// so per-device writes never reorder across a mode change.
pub fn coalesce(cmds: Vec<Command>) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::with_capacity(cmds.len());
    for cmd in cmds {
        if let Command::SetColors { id, .. } = &cmd {
            // Replace a pending SetColors for the same device if nothing for that device
            // came after it.
            if let Some(pos) = out.iter().rposition(|c| command_device(c) == Some(*id))
                && matches!(out[pos], Command::SetColors { .. })
            {
                out[pos] = cmd;
                continue;
            }
        }
        if let Command::SetDeviceSetting { id, key, .. } = &cmd {
            // Same for a setting clicked through quickly: only the last value matters.
            if let Some(pos) = out.iter().rposition(|c| command_device(c) == Some(*id))
                && matches!(&out[pos], Command::SetDeviceSetting { key: k, .. } if k == key)
            {
                out[pos] = cmd;
                continue;
            }
        }
        out.push(cmd);
    }
    out
}

fn command_device(c: &Command) -> Option<u32> {
    match c {
        Command::SetColors { id, .. }
        | Command::SetCustomMode { id }
        | Command::SetMode { id, .. }
        | Command::SetZoneMode { id, .. }
        | Command::SaveMode { id, .. }
        | Command::SetDeviceSetting { id, .. }
        | Command::ResizeZone { id, .. }
        | Command::RefreshDeviceSettings { id } => Some(*id),
        Command::Refresh
        | Command::Shutdown
        | Command::Pause(_)
        | Command::Resume(_)
        | Command::GetDrivers
        | Command::SetDrivers(_)
        | Command::Wake => None,
    }
}

/// Waits for the next command (blocking, or for at most `idle`), then gathers whatever
/// else arrives within `window` so it can be coalesced. Returns `None` when the UI has
/// gone away.
pub(crate) fn next_batch(
    rx: &Receiver<Command>,
    idle: Option<Duration>,
    window: Duration,
) -> Option<Vec<Command>> {
    let first = match idle {
        None => rx.recv().ok()?,
        Some(idle) => match rx.recv_timeout(idle) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => return Some(vec![]),
            Err(RecvTimeoutError::Disconnected) => return None,
        },
    };
    let mut batch = vec![first];
    let deadline = Instant::now() + window;
    while let Ok(c) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        batch.push(c);
    }
    Some(coalesce(batch))
}

/// Minimum time between two colour writes to one device (about 60 per second).
pub const MIN_WRITE_INTERVAL: Duration = Duration::from_millis(16);

/// A backend that serves devices from memory. Changes are applied to its copies and
/// echoed back, the way the real server echoes them.
#[derive(Debug)]
pub struct MockBackend;

impl MockBackend {
    /// Starts a mock backend serving `devices` (`(id, controller)` pairs). It can pause
    /// devices, like PromitRGB's OpenRGB build, unless `PROMITRGB_MOCK_NO_PAUSE` is set,
    /// when it answers like a stock OpenRGB.
    pub fn spawn(devices: Vec<(u32, Controller)>) -> BackendHandle {
        let can_pause = std::env::var_os("PROMITRGB_MOCK_NO_PAUSE").is_none();
        Self::spawn_with(devices, can_pause)
    }

    pub fn spawn_with(devices: Vec<(u32, Controller)>, can_pause: bool) -> BackendHandle {
        BackendHandle::spawn("promitrgb-mock-backend", move |rx, _poke, tx| {
            let mut devices: Vec<Device> = devices
                .into_iter()
                .map(|(id, c)| Device::new(id, c))
                .collect();
            // One driver per demo device, plus a couple with nothing to find.
            let mut drivers: Vec<Driver> = devices
                .iter()
                .map(|d| Driver {
                    name: d.name().to_string(),
                    enabled: true,
                })
                .chain(["Demo Light Strip", "Demo Mousemat"].map(|n| Driver {
                    name: n.into(),
                    enabled: false,
                }))
                .collect();
            drivers.sort_by_key(|d| d.name.to_lowercase());
            let mut mock = Mock {
                paused: Vec::new(),
                can_pause,
                drivers,
                disabled: Vec::new(),
            };
            let _ = tx.send(BackendEvent::Status(ConnectionStatus::Connected {
                server: "Mock devices".into(),
            }));
            let _ = tx.send(BackendEvent::Devices(devices.clone()));
            while let Some(batch) = next_batch(&rx, None, Duration::from_millis(2)) {
                for cmd in batch {
                    if !mock.apply(&mut devices, &cmd, &tx) {
                        return;
                    }
                }
            }
        })
    }

    /// Parses a device list in the `promitrgb-dump` `controllers.json` format.
    pub fn parse_devices(json: &str) -> serde_json::Result<Vec<(u32, Controller)>> {
        serde_json::from_str(json)
    }
}

/// The mock backend's own state.
struct Mock {
    /// Paused devices, set aside until resumed.
    paused: Vec<Device>,
    can_pause: bool,
    /// One driver per device (named after it); a device whose driver is off is set
    /// aside in `disabled`.
    drivers: Vec<Driver>,
    disabled: Vec<Device>,
}

impl Mock {
    /// Pause and resume, like PromitRGB's OpenRGB build (or a stock one, which can't).
    fn apply(
        &mut self,
        devices: &mut Vec<Device>,
        cmd: &Command,
        tx: &Sender<BackendEvent>,
    ) -> bool {
        match cmd {
            Command::Pause(key) => {
                let result = if !self.can_pause {
                    Err(PauseError::unsupported(NO_DEVICE_PAUSE))
                } else if let Some(i) = devices.iter().position(|d| &d.key == key) {
                    self.paused.push(devices.remove(i));
                    let _ = tx.send(BackendEvent::Devices(devices.clone()));
                    Ok(())
                } else {
                    Err(PauseError::failed("The device isn't connected"))
                };
                let _ = tx.send(BackendEvent::Paused {
                    key: key.clone(),
                    result,
                });
                true
            }
            Command::Resume(key) => {
                if let Some(i) = self.paused.iter().position(|d| &d.key == key) {
                    devices.push(self.paused.remove(i));
                    devices.sort_by_key(|d| d.id);
                    let _ = tx.send(BackendEvent::Devices(devices.clone()));
                }
                let _ = tx.send(BackendEvent::Resumed {
                    key: key.clone(),
                    result: Ok(()),
                });
                true
            }
            Command::GetDrivers => {
                let _ = tx.send(BackendEvent::Drivers(Ok(self.drivers.clone())));
                true
            }
            Command::SetDrivers(changes) => {
                for (name, on) in changes {
                    if let Some(d) = self.drivers.iter_mut().find(|d| &d.name == name) {
                        d.enabled = *on;
                    }
                }
                let off = |d: &Device, drivers: &[Driver]| {
                    drivers.iter().any(|v| v.name == d.name() && !v.enabled)
                };
                devices.append(&mut self.disabled);
                let (gone, keep): (Vec<Device>, Vec<Device>) = std::mem::take(devices)
                    .into_iter()
                    .partition(|d| off(d, &self.drivers));
                *devices = keep;
                devices.sort_by_key(|d| d.id);
                self.disabled = gone;
                let _ = tx.send(BackendEvent::Devices(devices.clone()));
                let _ = tx.send(BackendEvent::Drivers(Ok(self.drivers.clone())));
                true
            }
            other => apply_to_devices(devices, other, tx),
        }
    }
}

/// Why pausing failed on a server that ignores PromitRGB's exclusion list.
pub const NO_DEVICE_PAUSE: &str = "This OpenRGB server can't pause single devices. Pausing needs the OpenRGB build that comes with PromitRGB.";

/// Applies a command to in-memory devices, emitting events like a server would.
/// Returns `false` on shutdown.
fn apply_to_devices(devices: &mut [Device], cmd: &Command, tx: &Sender<BackendEvent>) -> bool {
    let find = |devices: &mut [Device], id: u32| devices.iter_mut().position(|d| d.id == id);
    match cmd {
        Command::Shutdown => return false,
        Command::Wake => {}
        // Handled by `Mock::apply`; the mock's settings only change when set.
        Command::Pause(_)
        | Command::Resume(_)
        | Command::GetDrivers
        | Command::SetDrivers(_)
        | Command::RefreshDeviceSettings { .. } => {}
        Command::Refresh => {
            let _ = tx.send(BackendEvent::Devices(devices.to_vec()));
        }
        Command::SetColors { id, colors } => {
            if let Some(i) = find(devices, *id) {
                let d = &mut devices[i];
                if colors.len() == d.controller.colors.len() {
                    d.controller.colors.clone_from(colors);
                    let _ = tx.send(BackendEvent::Colors {
                        id: *id,
                        colors: colors.clone(),
                    });
                } else {
                    let _ = tx.send(BackendEvent::Error(format!(
                        "{} colours sent for {} LEDs",
                        colors.len(),
                        d.controller.colors.len()
                    )));
                }
            }
        }
        Command::SetCustomMode { id } => {
            if let Some(i) = find(devices, *id) {
                if let Some(m) = devices[i].direct_mode() {
                    devices[i].controller.active_mode = m as i32;
                }
                let _ = tx.send(BackendEvent::DeviceChanged(devices[i].clone()));
            }
        }
        Command::SetMode { id, mode_idx, mode } | Command::SaveMode { id, mode_idx, mode } => {
            if let Some(i) = find(devices, *id) {
                let c = &mut devices[i].controller;
                if let Some(slot) = c.modes.get_mut(*mode_idx as usize) {
                    *slot = mode.clone();
                    c.active_mode = *mode_idx as i32;
                }
                let _ = tx.send(BackendEvent::DeviceChanged(devices[i].clone()));
            }
        }
        Command::SetZoneMode {
            id,
            zone,
            mode_idx,
            mode,
        } => {
            if let Some(i) = find(devices, *id) {
                if let Some(z) = devices[i].controller.zones.get_mut(*zone as usize) {
                    if *mode_idx >= 0
                        && let Some(slot) = z.modes.get_mut(*mode_idx as usize)
                    {
                        *slot = mode.clone();
                    }
                    z.active_mode = *mode_idx;
                }
                let _ = tx.send(BackendEvent::DeviceChanged(devices[i].clone()));
            }
        }
        Command::SetDeviceSetting { id, key, value } => {
            if let Some(i) = find(devices, *id) {
                let c = &mut devices[i].controller;
                c.configuration = crate::device_settings::with_value(&c.configuration, key, value);
                let _ = tx.send(BackendEvent::DeviceChanged(devices[i].clone()));
            }
        }
        Command::ResizeZone { id, zone, size } => {
            if let Some(i) = find(devices, *id)
                && devices[i].controller.resize_zone(*zone as usize, *size)
            {
                let _ = tx.send(BackendEvent::DeviceChanged(devices[i].clone()));
            }
        }
    }
    true
}
