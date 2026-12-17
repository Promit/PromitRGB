//! The live backend: an OpenRGB server over the SDK protocol.
//!
//! Runs on its own thread. Connects to the configured address, or launches OpenRGB there
//! when nothing answers (if allowed); keeps the device list current from the server's
//! notifications; reconnects when the connection drops. A server it launched is stopped
//! when the backend shuts down.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use orgb_client::{Client, ConnectOptions, Event};
use orgb_proto::ControllerUpdate;

use crate::backend::{BackendEvent, BackendHandle, Command, ConnectionStatus, next_batch};
use crate::device::Device;
use crate::server::{self, LaunchedServer, WaitError};
use crate::settings::Settings;

/// Wait between reconnection attempts.
const RETRY_INTERVAL: Duration = Duration::from_secs(3);
/// How long the command loop waits for work before checking server events.
const IDLE: Duration = Duration::from_millis(10);
/// Commands that arrive within this window are written together (coalesced).
const BATCH_WINDOW: Duration = Duration::from_millis(4);

#[derive(Debug)]
pub struct LiveBackend;

impl LiveBackend {
    pub fn spawn(settings: Settings) -> BackendHandle {
        BackendHandle::spawn("promitrgb-live-backend", move |rx, tx| {
            Worker::new(settings, rx, tx).run()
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
    tx: Sender<BackendEvent>,
    launched: Option<LaunchedServer>,
}

impl Worker {
    fn new(settings: Settings, rx: Receiver<Command>, tx: Sender<BackendEvent>) -> Self {
        Self {
            settings,
            rx,
            tx,
            launched: None,
        }
    }

    fn emit(&self, ev: BackendEvent) {
        let _ = self.tx.send(ev);
    }

    fn status(&self, s: ConnectionStatus) {
        self.emit(BackendEvent::Status(s));
    }

    fn run(mut self) {
        loop {
            self.status(ConnectionStatus::Connecting);
            match self.connect() {
                Ok(client) => match self.session(client) {
                    Ended::Shutdown => break,
                    Ended::Disconnected(reason) => {
                        self.status(ConnectionStatus::Disconnected { reason });
                    }
                },
                Err(Some(reason)) => self.status(ConnectionStatus::Disconnected { reason }),
                Err(None) => break, // shut down while connecting
            }
            if self.sleep_or_shutdown(RETRY_INTERVAL) {
                break;
            }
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
        Client::connect(addr, ConnectOptions::default())
            .map_err(|e| Some(format!("Couldn't connect to {addr}: {e}")))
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
        let events = client.take_events().expect("fresh client");
        let info = client.server_info();
        let mut name = info.name.clone().unwrap_or_else(|| "OpenRGB".into());
        if self.launched.is_some() {
            name.push_str(" (started by PromitRGB)");
        }
        self.status(ConnectionStatus::Connected { server: name });
        if let Err(e) = self.refresh(&client) {
            return Ended::Disconnected(format!("Couldn't read devices: {e}"));
        }
        loop {
            // Server notifications first.
            while let Ok(ev) = events.try_recv() {
                match ev {
                    Event::Disconnected(reason) => {
                        return Ended::Disconnected(
                            reason.unwrap_or_else(|| "The server closed the connection".into()),
                        );
                    }
                    Event::DeviceListUpdated => {
                        if let Err(e) = self.refresh(&client) {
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
            }
            // Then commands.
            let Some(batch) = next_batch(&self.rx, IDLE, BATCH_WINDOW) else {
                return Ended::Shutdown;
            };
            for cmd in batch {
                if cmd == Command::Shutdown {
                    return Ended::Shutdown;
                }
                if let Err(e) = self.apply(&client, cmd) {
                    if matches!(e, orgb_client::Error::Disconnected) {
                        break; // the Disconnected event arrives next
                    }
                    self.emit(BackendEvent::Error(e.to_string()));
                }
            }
        }
    }

    fn apply(&self, client: &Client, cmd: Command) -> Result<(), orgb_client::Error> {
        match cmd {
            Command::Shutdown => {}
            Command::Refresh => self.refresh(client)?,
            Command::SetColors { id, colors } => client.update_leds(id, &colors)?,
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
        }
        Ok(())
    }
}
