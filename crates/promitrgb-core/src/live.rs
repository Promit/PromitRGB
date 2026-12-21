//! The live backend: an OpenRGB server over the SDK protocol.
//!
//! Runs on its own thread. Connects to the configured address, or launches OpenRGB there
//! when nothing answers (if allowed); keeps the device list current from the server's
//! notifications; reconnects when the connection drops. A server it launched is stopped
//! when the backend shuts down.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use orgb_client::{Client, ConnectOptions, Event};
use orgb_proto::{
    ClientFlags, ClientPacket, ControllerUpdate, PacketId, ServerFlags, ServerPacket,
};

use crate::backend::{
    BackendEvent, BackendHandle, Command, ConnectionStatus, MIN_WRITE_INTERVAL, NO_DEVICE_PAUSE,
    PauseError, drivers_from_settings, next_batch,
};
use crate::device::{Device, DeviceKey};
use crate::server::{self, LaunchedServer, WaitError};
use crate::settings::Settings;

/// The first wait before reconnecting; it doubles after each failed attempt, up to
/// [`RETRY_MAX`], and starts again after a connection.
const RETRY_FIRST: Duration = Duration::from_secs(3);
const RETRY_MAX: Duration = Duration::from_secs(15);
/// Commands that arrive within this window are written together (coalesced).
const BATCH_WINDOW: Duration = Duration::from_millis(4);
/// The longest a rescan (to pause or resume a device) is waited for.
const RESCAN_TIMEOUT: Duration = Duration::from_secs(20);
/// After a rescan's last device list update, with no detection events, how long a quiet
/// connection means the rescan is over.
const RESCAN_QUIET: Duration = Duration::from_secs(3);

#[derive(Debug)]
pub struct LiveBackend;

impl LiveBackend {
    pub fn spawn(settings: Settings) -> BackendHandle {
        BackendHandle::spawn("promitrgb-live-backend", move |rx, poke, tx| {
            Worker::new(settings, rx, poke, tx).run()
        })
    }
}

/// What ended a connected session.
enum Ended {
    Shutdown,
    Disconnected(String),
}

struct Worker {
    settings: Settings,
    rx: Receiver<Command>,
    /// Into `rx`, for the thread that passes server notifications on.
    poke: Sender<Command>,
    tx: Sender<BackendEvent>,
    launched: Option<LaunchedServer>,
    /// Devices to keep excluded on the server, kept in step with the UI's paused list.
    paused: Vec<DeviceKey>,
    /// When colours were last written to each device, to pace live drags to
    /// [`MIN_WRITE_INTERVAL`].
    last_color_write: HashMap<u32, Instant>,
}

impl Worker {
    fn new(
        settings: Settings,
        rx: Receiver<Command>,
        poke: Sender<Command>,
        tx: Sender<BackendEvent>,
    ) -> Self {
        let paused = settings
            .paused_devices
            .iter()
            .map(|p| p.key.clone())
            .collect();
        Self {
            settings,
            rx,
            poke,
            tx,
            launched: None,
            paused,
            last_color_write: HashMap::new(),
        }
    }

    fn emit(&self, ev: BackendEvent) {
        let _ = self.tx.send(ev);
    }

    fn status(&self, s: ConnectionStatus) {
        self.emit(BackendEvent::Status(s));
    }

    fn run(mut self) {
        let mut retry = RETRY_FIRST;
        loop {
            self.status(ConnectionStatus::Connecting);
            match self.connect() {
                Ok(client) => {
                    retry = RETRY_FIRST;
                    match self.session(client) {
                        Ended::Shutdown => break,
                        Ended::Disconnected(reason) => {
                            self.status(ConnectionStatus::Disconnected { reason });
                        }
                    }
                }
                Err(Some(reason)) => self.status(ConnectionStatus::Disconnected { reason }),
                Err(None) => break, // shut down while connecting
            }
            if self.sleep_or_shutdown(retry) {
                break;
            }
            retry = next_retry(retry);
        }
        // Dropping `launched` stops a server we started (and only that one).
        self.launched = None;
    }

    /// Waits, discarding commands (nothing to send them to). True on shutdown.
    fn sleep_or_shutdown(&self, d: Duration) -> bool {
        let deadline = Instant::now() + d;
        loop {
            match self
                .rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => return true,
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return false,
            }
        }
    }

    /// True if a shutdown is waiting (other commands are dropped: not connected).
    fn shutdown_requested(&self) -> bool {
        loop {
            match self.rx.try_recv() {
                Ok(Command::Shutdown) => return true,
                Ok(_) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => return false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return true,
            }
        }
    }

    /// Connects, launching a server first if needed. `Err(None)` means shut down.
    fn connect(&mut self) -> Result<Client, Option<String>> {
        let addr = server::resolve(&self.settings.server_address)
            .ok_or_else(|| Some(format!("Can't resolve {}", self.settings.server_address)))?;
        if !server::is_listening(addr) {
            if let Some(l) = &mut self.launched
                && let Some(how) = l.exited()
            {
                log::warn!("the OpenRGB server PromitRGB started has exited ({how})");
                self.launched = None;
            }
            if self.launched.is_none() {
                if !self.settings.launch_server {
                    return Err(Some(format!("No OpenRGB server at {addr}")));
                }
                let exe = server::find_openrgb(&self.settings).ok_or_else(|| {
                    Some("No OpenRGB server running, and OpenRGB wasn't found".to_string())
                })?;
                self.status(ConnectionStatus::StartingServer);
                let launched = server::launch(&exe, addr, &self.settings.openrgb_args)
                    .map_err(|e| Some(format!("Couldn't start {}: {e}", exe.display())))?;
                self.launched = Some(launched);
            }
            let rx = &self.rx;
            let mut shutdown = false;
            let mut cancel = || {
                shutdown = shutdown
                    || matches!(
                        rx.try_recv(),
                        Ok(Command::Shutdown) | Err(std::sync::mpsc::TryRecvError::Disconnected)
                    );
                shutdown
            };
            let launched = self.launched.as_mut().expect("just set");
            match server::wait_until_listening(launched, addr, server::LAUNCH_TIMEOUT, &mut cancel)
            {
                Ok(()) => {}
                Err(WaitError::Cancelled) => return Err(None),
                Err(WaitError::Exited(how)) => {
                    self.launched = None;
                    return Err(Some(format!(
                        "OpenRGB exited before it started its server ({how})"
                    )));
                }
                Err(WaitError::TimedOut) => {
                    return Err(Some("OpenRGB didn't start its server in time".into()));
                }
            }
        }
        if self.shutdown_requested() {
            return Err(None);
        }
        // Local client status lets PromitRGB change the server's settings, which pausing
        // devices needs; a server on another computer won't grant it.
        let options = ConnectOptions {
            client_flags: ClientFlags::SUPPORTS_RGBCONTROLLER
                | ClientFlags::SUPPORTS_SETTINGSMANAGER
                | ClientFlags::REQUEST_LOCAL_CLIENT,
            ..ConnectOptions::default()
        };
        Client::connect(addr, options).map_err(|e| Some(format!("Couldn't connect to {addr}: {e}")))
    }

    fn refresh(&self, client: &Client) -> Result<(), orgb_client::Error> {
        let list = client.controllers()?;
        self.emit(BackendEvent::Devices(
            list.into_iter().map(|(id, c)| Device::new(id, c)).collect(),
        ));
        Ok(())
    }

    fn refresh_one(&self, client: &Client, id: u32) {
        match client.controller(id) {
            Ok(c) => self.emit(BackendEvent::DeviceChanged(Device::new(id, c))),
            Err(e) => self.emit(BackendEvent::Error(format!(
                "Couldn't read device {id}: {e}"
            ))),
        }
    }

    fn session(&mut self, client: Client) -> Ended {
        self.last_color_write.clear();
        // Server notifications are passed on by a thread of their own, which wakes the
        // command loop below; so that loop sleeps until there's something to do. The
        // thread ends with the connection.
        let (forward, events) = mpsc::channel();
        let raw = client.take_events().expect("fresh client");
        let poke = self.poke.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("promitrgb-server-events".into())
            .spawn(move || {
                for ev in raw {
                    if forward.send(ev).is_err() || poke.send(Command::Wake).is_err() {
                        break;
                    }
                }
            })
        {
            return Ended::Disconnected(format!("Couldn't start reading notifications: {e}"));
        }
        let info = client.server_info();
        let mut name = info.name.clone().unwrap_or_else(|| "OpenRGB".into());
        if self.launched.is_some() {
            name.push_str(" (started by PromitRGB)");
        }
        self.status(ConnectionStatus::Connected { server: name });
        if let Err(e) = self.refresh(&client) {
            return Ended::Disconnected(format!("Couldn't read devices: {e}"));
        }
        if let Err(ended) = self.restore_paused(&client, &events) {
            return ended;
        }
        loop {
            // Server notifications first.
            while let Ok(ev) = events.try_recv() {
                if let Err(ended) = self.handle_event(&client, ev) {
                    return ended;
                }
            }
            // If any device had a colour write very recently, give the next batch window
            // the remaining time up to MIN_WRITE_INTERVAL so drags coalesce to ~60 Hz
            // instead of flooding slower USB devices.
            let window = self
                .last_color_write
                .values()
                .filter_map(|t| MIN_WRITE_INTERVAL.checked_sub(t.elapsed()))
                .max()
                .unwrap_or(BATCH_WINDOW)
                .max(BATCH_WINDOW);
            // Then commands.
            let Some(batch) = next_batch(&self.rx, None, window) else {
                return Ended::Shutdown;
            };
            for cmd in batch {
                let result = match cmd {
                    Command::Shutdown => return Ended::Shutdown,
                    // Notifications are read at the top of the loop.
                    Command::Wake => Ok(()),
                    Command::Pause(key) => match self.pause(&client, &events, &key) {
                        Ok(result) => {
                            self.emit(BackendEvent::Paused { key, result });
                            Ok(())
                        }
                        Err(ended) => return ended,
                    },
                    Command::Resume(key) => match self.resume(&client, &events, &key) {
                        Ok(result) => {
                            self.emit(BackendEvent::Resumed { key, result });
                            Ok(())
                        }
                        Err(ended) => return ended,
                    },
                    Command::GetDrivers => {
                        self.emit(BackendEvent::Drivers(Self::drivers(&client)));
                        Ok(())
                    }
                    Command::SetDrivers(changes) => {
                        if let Err(ended) = self.set_drivers(&client, &events, &changes) {
                            return ended;
                        }
                        Ok(())
                    }
                    cmd => self.apply(&client, cmd),
                };
                if let Err(e) = result {
                    if matches!(e, orgb_client::Error::Disconnected) {
                        break; // the Disconnected event arrives next
                    }
                    self.emit(BackendEvent::Error(e.to_string()));
                }
            }
        }
    }

    /// Passes a server notification on to the UI. `Err` when the connection ended.
    fn handle_event(&self, client: &Client, ev: Event) -> Result<(), Ended> {
        match ev {
            Event::Disconnected(reason) => {
                return Err(Ended::Disconnected(
                    reason.unwrap_or_else(|| "The server closed the connection".into()),
                ));
            }
            Event::DeviceListUpdated => {
                if let Err(e) = self.refresh(client) {
                    self.emit(BackendEvent::Error(format!("Couldn't read devices: {e}")));
                }
            }
            Event::ControllerUpdated { dev_id, update, .. } => match update {
                ControllerUpdate::Colors(colors) => {
                    self.emit(BackendEvent::Colors { id: dev_id, colors })
                }
                ControllerUpdate::Description(c) => {
                    self.emit(BackendEvent::DeviceChanged(Device::new(dev_id, *c)))
                }
            },
            Event::DetectionStarted => self.emit(BackendEvent::Detection(Some(0))),
            Event::DetectionProgress { percent, .. } => {
                self.emit(BackendEvent::Detection(Some(percent)))
            }
            Event::DetectionComplete => self.emit(BackendEvent::Detection(None)),
            Event::Ack { acked, status, .. } if status != orgb_proto::AckStatus::Ok => {
                self.emit(BackendEvent::Error(format!(
                    "The server refused {acked:?} ({status:?})"
                )));
            }
            _ => {}
        }
        Ok(())
    }

    // ---- pausing devices ----
    //
    // PromitRGB's OpenRGB build drops devices listed in the Detectors setting's
    // "excluded_devices" when it detects them, which releases them to other software.
    // Pausing adds a device to that list and rescans; a server that still lists the
    // device afterwards doesn't support it.

    // ---- drivers ----
    //
    // OpenRGB's detectors, each turned on or off in the Detectors setting's "detectors"
    // map. Detection reads the map every time, so a change takes effect on a rescan.

    /// Why this connection can't change the server's drivers, if it can't.
    fn driver_access(client: &Client) -> Result<(), String> {
        let flags = client.server_info().flags.unwrap_or(ServerFlags::empty());
        if !flags.contains(ServerFlags::SUPPORTS_SETTINGSMANAGER) {
            return Err(
                "This OpenRGB server doesn't share its settings, so its drivers can't be changed from PromitRGB. Use OpenRGB's own settings."
                    .into(),
            );
        }
        if !flags.contains(ServerFlags::LOCAL_CLIENT) {
            return Err(
                "Only programs on the OpenRGB server's own computer can change its drivers.".into(),
            );
        }
        Ok(())
    }

    /// The server's drivers, sorted by name.
    fn drivers(client: &Client) -> Result<Vec<crate::backend::Driver>, String> {
        Self::driver_access(client)?;
        match client.request(
            ClientPacket::GetSettings("Detectors".into()),
            PacketId::SettingsManagerGetSettings,
        ) {
            Ok(ServerPacket::Settings(s)) => {
                let v: serde_json::Value = serde_json::from_str(&s)
                    .map_err(|e| format!("The server's driver list couldn't be read: {e}"))?;
                Ok(drivers_from_settings(&v))
            }
            Ok(other) => Err(format!("The server answered {other:?}")),
            Err(e) => Err(format!("Couldn't read the server's drivers: {e}")),
        }
    }

    /// Turns drivers on or off, saves that, rescans, and reports the list as it is now.
    fn set_drivers(
        &self,
        client: &Client,
        events: &Receiver<Event>,
        changes: &[(String, bool)],
    ) -> Result<(), Ended> {
        if let Err(e) = Self::driver_access(client) {
            self.emit(BackendEvent::Drivers(Err(e)));
            return Ok(());
        }
        let map: serde_json::Map<String, serde_json::Value> = changes
            .iter()
            .map(|(name, on)| (name.clone(), serde_json::Value::Bool(*on)))
            .collect();
        let json = serde_json::json!({ "Detectors": { "detectors": map } });
        let sent = client
            .send(&ClientPacket::ModifySettings(json.to_string()))
            .and_then(|()| client.send(&ClientPacket::SaveSettings));
        if let Err(e) = sent {
            self.emit(BackendEvent::Error(format!("Couldn't change drivers: {e}")));
        } else {
            self.rescan(client, events)?;
        }
        self.emit(BackendEvent::Drivers(Self::drivers(client)));
        Ok(())
    }

    /// Whether this connection may change the server's settings.
    fn settings_access(client: &Client) -> Result<(), PauseError> {
        let flags = client.server_info().flags.unwrap_or(ServerFlags::empty());
        if !flags.contains(ServerFlags::SUPPORTS_SETTINGSMANAGER) {
            return Err(PauseError::unsupported(NO_DEVICE_PAUSE));
        }
        if !flags.contains(ServerFlags::LOCAL_CLIENT) {
            return Err(PauseError::unsupported(
                "This OpenRGB server only lets programs on its own computer pause devices.",
            ));
        }
        Ok(())
    }

    /// The exclusion list for the paused devices.
    fn exclusions(&self) -> Vec<serde_json::Value> {
        self.paused
            .iter()
            .filter_map(DeviceKey::exclusion_entry)
            .collect()
    }

    /// Sends the exclusion list. Saved too when PromitRGB started the server, so it
    /// leaves the devices alone from the start next time.
    fn write_exclusions(&self, client: &Client) -> Result<(), orgb_client::Error> {
        let json = serde_json::json!({ "Detectors": { "excluded_devices": self.exclusions() } });
        client.send(&ClientPacket::ModifySettings(json.to_string()))?;
        if self.launched.is_some() {
            client.send(&ClientPacket::SaveSettings)?;
        }
        Ok(())
    }

    /// The server's exclusion list, if it has settings.
    fn server_exclusions(client: &Client) -> Option<Vec<serde_json::Value>> {
        match client.request(
            ClientPacket::GetSettings("Detectors".into()),
            PacketId::SettingsManagerGetSettings,
        ) {
            Ok(ServerPacket::Settings(s)) => {
                let v: serde_json::Value = serde_json::from_str(&s).ok()?;
                Some(
                    v.get("excluded_devices")
                        .and_then(|l| l.as_array())
                        .cloned()
                        .unwrap_or_default(),
                )
            }
            _ => None,
        }
    }

    /// Asks the server to rescan and passes its notifications on until it has finished.
    fn rescan(&self, client: &Client, events: &Receiver<Event>) -> Result<(), Ended> {
        if let Err(e) = client.send(&ClientPacket::RequestRescanDevices) {
            self.emit(BackendEvent::Error(format!("Couldn't rescan devices: {e}")));
            return Ok(());
        }
        let start = Instant::now();
        let mut complete: Option<Instant> = None;
        let mut listed: Option<Instant> = None;
        while start.elapsed() < RESCAN_TIMEOUT {
            // Detection reports when it's done; a server that doesn't is done when quiet.
            if complete.is_some_and(|t| t.elapsed() > Duration::from_millis(300))
                || (complete.is_none() && listed.is_some_and(|t| t.elapsed() > RESCAN_QUIET))
            {
                break;
            }
            match events.recv_timeout(Duration::from_millis(50)) {
                Ok(ev) => {
                    match ev {
                        Event::DetectionComplete => complete = Some(Instant::now()),
                        Event::DeviceListUpdated => listed = Some(Instant::now()),
                        _ => {}
                    }
                    self.handle_event(client, ev)?;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Ended::Disconnected(
                        "The server closed the connection".into(),
                    ));
                }
            }
        }
        if let Err(e) = self.refresh(client) {
            self.emit(BackendEvent::Error(format!("Couldn't read devices: {e}")));
        }
        Ok(())
    }

    /// Whether the server lists `key` now.
    fn is_listed(client: &Client, key: &DeviceKey) -> bool {
        client
            .controllers()
            .map(|list| {
                list.iter()
                    .any(|(_, c)| &DeviceKey::from_controller(c) == key)
            })
            .unwrap_or(false)
    }

    fn pause(
        &mut self,
        client: &Client,
        events: &Receiver<Event>,
        key: &DeviceKey,
    ) -> Result<Result<(), PauseError>, Ended> {
        if let Err(e) = Self::settings_access(client) {
            return Ok(Err(e));
        }
        if key.exclusion_entry().is_none() {
            return Ok(Err(PauseError::failed(
                "This device has no serial number or location, so OpenRGB can't tell it apart from others like it.",
            )));
        }
        if !self.paused.contains(key) {
            self.paused.push(key.clone());
        }
        if let Err(e) = self.write_exclusions(client) {
            self.paused.retain(|k| k != key);
            return Ok(Err(PauseError::failed(format!(
                "Couldn't pause the device: {e}"
            ))));
        }
        self.rescan(client, events)?;
        if Self::is_listed(client, key) {
            // The server ignored the list: put it back as it was.
            self.paused.retain(|k| k != key);
            let _ = self.write_exclusions(client);
            return Ok(Err(PauseError::unsupported(NO_DEVICE_PAUSE)));
        }
        Ok(Ok(()))
    }

    fn resume(
        &mut self,
        client: &Client,
        events: &Receiver<Event>,
        key: &DeviceKey,
    ) -> Result<Result<(), PauseError>, Ended> {
        self.paused.retain(|k| k != key);
        if Self::settings_access(client).is_err() {
            // Nothing to undo on a server that can't pause: just forget it.
            return Ok(Ok(()));
        }
        if let Err(e) = self.write_exclusions(client) {
            return Ok(Err(PauseError::failed(format!(
                "Couldn't resume the device: {e}"
            ))));
        }
        self.rescan(client, events)?;
        Ok(Ok(()))
    }

    /// On connecting, makes the server's exclusion list match the paused devices (a
    /// restarted or different server may not have it), and checks it's honoured.
    fn restore_paused(&mut self, client: &Client, events: &Receiver<Event>) -> Result<(), Ended> {
        if self.paused.is_empty() {
            return Ok(());
        }
        if let Err(e) = Self::settings_access(client) {
            self.emit(BackendEvent::PauseUnavailable(e));
            return Ok(());
        }
        if Self::server_exclusions(client).as_ref() != Some(&self.exclusions()) {
            if let Err(e) = self.write_exclusions(client) {
                self.emit(BackendEvent::Error(format!(
                    "Couldn't restore paused devices: {e}"
                )));
                return Ok(());
            }
            self.rescan(client, events)?;
        }
        if self.paused.iter().any(|k| Self::is_listed(client, k)) {
            self.emit(BackendEvent::PauseUnavailable(PauseError::unsupported(
                NO_DEVICE_PAUSE,
            )));
        }
        Ok(())
    }

    fn apply(&mut self, client: &Client, cmd: Command) -> Result<(), orgb_client::Error> {
        match cmd {
            // Handled in `session`.
            Command::Shutdown
            | Command::Pause(_)
            | Command::Resume(_)
            | Command::GetDrivers
            | Command::SetDrivers(_)
            | Command::Wake => {}
            Command::Refresh => self.refresh(client)?,
            Command::SetColors { id, colors } => {
                self.last_color_write.insert(id, Instant::now());
                client.update_leds(id, &colors)?;
            }
            Command::SetCustomMode { id } => {
                client.set_custom_mode(id)?;
                self.refresh_one(client, id);
            }
            Command::SetMode { id, mode_idx, mode } => {
                client.update_mode(id, mode_idx, &mode)?;
                self.refresh_one(client, id);
            }
            Command::SetZoneMode {
                id,
                zone,
                mode_idx,
                mode,
            } => {
                client.update_zone_mode(id, zone, mode_idx, &mode)?;
                self.refresh_one(client, id);
            }
            Command::SaveMode { id, mode_idx, mode } => {
                log::info!("saving mode {mode_idx} to device {id}'s onboard memory (user request)");
                client.save_mode(id, mode_idx, &mode)?;
            }
            Command::SetDeviceSetting { id, key, value } => {
                let json = crate::device_settings::change_json_value(&key, value);
                log::info!("device {id}: setting {json}");
                client.set_device_specific_configuration(id, &json)?;
                self.refresh_one(client, id);
            }
            // The server answers with a controller update, handled as an event.
            Command::ResizeZone { id, zone, size } => {
                log::info!("device {id}: zone {zone} resized to {size} LEDs (user request)");
                client.resize_zone(id, zone, size)?;
                self.refresh_one(client, id);
            }
            Command::RefreshDeviceSettings { id } => {
                client.set_device_specific_configuration(id, "{}")?
            }
        }
        Ok(())
    }
}

/// The wait before the next reconnection attempt.
fn next_retry(d: Duration) -> Duration {
    (d * 2).min(RETRY_MAX)
}

#[cfg(test)]
mod retry_tests {
    use super::*;

    #[test]
    fn reconnecting_backs_off_to_fifteen_seconds() {
        let mut d = RETRY_FIRST;
        let mut waits = vec![d];
        for _ in 0..4 {
            d = next_retry(d);
            waits.push(d);
        }
        let secs: Vec<u64> = waits.iter().map(Duration::as_secs).collect();
        assert_eq!(secs, [3, 6, 12, 15, 15]);
    }
}
