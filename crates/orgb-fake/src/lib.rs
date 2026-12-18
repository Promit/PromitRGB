//! An in-process fake OpenRGB SDK server (protocol 6) for tests.
//!
//! It serves a fixed set of controllers over real TCP on `127.0.0.1`, applies colour and
//! mode changes to its copies, records every packet clients send, and can push
//! notifications. By default it behaves like the real server we captured (OpenRGB built
//! from `master`, see `docs/protocol-notes.md`):
//!
//! - the protocol version response is followed by `SET_SERVER_NAME`;
//! - `SET_CLIENT_FLAGS` is answered with `SET_SERVER_FLAGS`;
//! - every client packet is ACKed, after its response if it has one;
//! - a request for an unknown controller gets only the ACK;
//! - every change is echoed to all clients, the sender included, as `SIGNALUPDATE`.

pub mod capture;

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use orgb_proto::{
    AckStatus, ClientPacket, Controller, ControllerUpdate, FrameDecoder, PacketId, ServerFlags,
    ServerPacket, UpdateReason,
};

/// How the fake server behaves.
#[derive(Debug, Clone)]
pub struct FakeConfig {
    /// Protocol version to report. `None` means "don't answer" (like a protocol 0 server).
    pub protocol: Option<u32>,
    pub server_name: String,
    pub server_flags: ServerFlags,
    /// Send `SET_SERVER_NAME` after the version response and `SET_SERVER_FLAGS` in
    /// answer to the client's flags.
    pub announce: bool,
    /// ACK every client packet.
    pub ack_all: bool,
    /// Wait this long before sending an ACK that follows a response, so it reaches the
    /// client late (as it can over a slow link). Tests the client's reply matching.
    pub ack_delay: Option<std::time::Duration>,
    /// Drop devices listed in the `Detectors` setting's `excluded_devices` on a rescan,
    /// as PromitRGB's OpenRGB build does. Stock OpenRGB ignores that list.
    pub honour_exclusions: bool,
    /// After a change, send `RGBCONTROLLER_SIGNALUPDATE` to every connected client.
    pub signal_updates: bool,
}

impl Default for FakeConfig {
    fn default() -> Self {
        Self {
            protocol: Some(6),
            server_name: "Fake OpenRGB".into(),
            server_flags: ServerFlags::SUPPORTS_RGBCONTROLLER,
            announce: true,
            ack_all: true,
            ack_delay: None,
            honour_exclusions: false,
            signal_updates: true,
        }
    }
}

/// The server's state, shared with the test.
#[derive(Debug, Default)]
pub struct State {
    /// `(unique ID, controller)` in list order.
    pub controllers: Vec<(u32, Controller)>,
    /// Every zone resize asked for: `(device, zone, size)`.
    pub resized_zones: Vec<(u32, i32, i32)>,
    /// Every packet received, from all clients, in arrival order.
    pub received: Vec<ClientPacket>,
    /// Packets written to the device's onboard memory (SaveMode).
    pub saved_modes: Vec<(u32, i32)>,
    /// The `Detectors` setting's `excluded_devices`, as last set by a client.
    pub excluded_devices: Vec<serde_json::Value>,
    /// Devices a rescan left out because they're excluded (back on a later rescan).
    pub excluded: Vec<(u32, Controller)>,
    /// `SaveSettings` requests received.
    pub settings_saves: u32,
    /// The `Detectors` setting's `detectors` map (detector name -> on), merged from
    /// clients' changes like OpenRGB's settings.
    pub detectors: serde_json::Map<String, serde_json::Value>,
}

impl State {
    fn controller_mut(&mut self, id: u32) -> Option<&mut Controller> {
        self.controllers
            .iter_mut()
            .find(|(i, _)| *i == id)
            .map(|(_, c)| c)
    }
}

#[derive(Debug)]
struct Inner {
    config: FakeConfig,
    state: Mutex<State>,
    clients: Mutex<Vec<TcpStream>>,
    stop: AtomicBool,
}

/// A running fake server. Stops when dropped.
#[derive(Debug)]
pub struct FakeServer {
    addr: SocketAddr,
    inner: Arc<Inner>,
    accept: Option<JoinHandle<()>>,
}

impl FakeServer {
    /// Serves `controllers` with IDs 1, 2, 3... and the default config.
    pub fn start(controllers: Vec<Controller>) -> Self {
        Self::start_with(controllers, FakeConfig::default())
    }

    pub fn start_with(controllers: Vec<Controller>, config: FakeConfig) -> Self {
        let state = State {
            controllers: controllers
                .into_iter()
                .enumerate()
                .map(|(i, c)| (i as u32 + 1, c))
                .collect(),
            ..State::default()
        };
        Self::start_with_state(state, config)
    }

    pub fn start_with_state(state: State, config: FakeConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fake server");
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let inner = Arc::new(Inner {
            config,
            state: Mutex::new(state),
            clients: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        });
        let accept = {
            let inner = inner.clone();
            std::thread::Builder::new()
                .name("orgb-fake-accept".into())
                .spawn(move || accept_loop(listener, inner))
                .unwrap()
        };
        Self {
            addr,
            inner,
            accept: Some(accept),
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Runs `f` with the state locked.
    pub fn with_state<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.inner.state.lock().unwrap())
    }

    /// A copy of every packet received so far.
    pub fn received(&self) -> Vec<ClientPacket> {
        self.with_state(|s| s.received.clone())
    }

    pub fn controller(&self, id: u32) -> Option<Controller> {
        self.with_state(|s| {
            s.controllers
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, c)| c.clone())
        })
    }

    /// Sends a packet to every connected client.
    pub fn broadcast(&self, packet: &ServerPacket) {
        broadcast(&self.inner, packet);
    }

    /// Replaces the controller list and tells clients the list changed.
    pub fn set_controllers(&self, controllers: Vec<(u32, Controller)>) {
        self.with_state(|s| s.controllers = controllers);
        self.broadcast(&ServerPacket::DeviceListUpdated);
    }

    /// Number of currently connected clients.
    pub fn client_count(&self) -> usize {
        self.inner.clients.lock().unwrap().len()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        for c in self.inner.clients.lock().unwrap().drain(..) {
            let _ = c.shutdown(Shutdown::Both);
        }
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

fn accept_loop(listener: TcpListener, inner: Arc<Inner>) {
    while !inner.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream.set_nodelay(true).ok();
                inner
                    .clients
                    .lock()
                    .unwrap()
                    .push(stream.try_clone().unwrap());
                let inner = inner.clone();
                std::thread::spawn(move || client_loop(stream, inner));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break,
        }
    }
}

fn client_loop(mut stream: TcpStream, inner: Arc<Inner>) {
    let mut decoder = FrameDecoder::new();
    let mut buf = vec![0u8; 64 * 1024];
    let peer = stream.peer_addr().ok();
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        decoder.push(&buf[..n]);
        while let Ok(Some(frame)) = decoder.next_frame() {
            let Ok(packet) = ClientPacket::decode(&frame) else {
                continue;
            };
            let mut replies = handle(&inner, &packet);
            let has_ack = replies
                .iter()
                .any(|(_, r)| matches!(r, ServerPacket::Ack { .. }));
            if inner.config.ack_all && !has_ack {
                replies.push((
                    false,
                    ServerPacket::Ack {
                        dev_id: frame.header.dev_id,
                        acked: frame.header.id,
                        status: AckStatus::Ok,
                    },
                ));
            }
            inner.state.lock().unwrap().received.push(packet);
            let mut answered = false;
            for (to_all, reply) in replies {
                let is_ack = matches!(reply, ServerPacket::Ack { .. });
                if is_ack
                    && answered
                    && let Some(delay) = inner.config.ack_delay
                {
                    std::thread::sleep(delay);
                }
                answered |= !is_ack;
                if to_all {
                    broadcast(&inner, &reply);
                } else if stream.write_all(&reply.encode()).is_err() {
                    break;
                }
            }
        }
    }
    let mut clients = inner.clients.lock().unwrap();
    clients.retain(|c| c.peer_addr().ok() != peer);
}

fn broadcast(inner: &Inner, packet: &ServerPacket) {
    let bytes = packet.encode();
    for c in inner.clients.lock().unwrap().iter_mut() {
        let _ = c.write_all(&bytes);
    }
}

/// Applies a client packet; returns `(send to everyone, reply)` pairs.
fn handle(inner: &Inner, packet: &ClientPacket) -> Vec<(bool, ServerPacket)> {
    use ClientPacket as P;
    let cfg = &inner.config;
    let mut st = inner.state.lock().unwrap();
    let ack = |dev_id: u32, acked: PacketId, status: AckStatus| ServerPacket::Ack {
        dev_id,
        acked,
        status,
    };
    let mut out = Vec::new();
    // After a controller changes: optional ACK and optional update notification.
    let mut changed = |st: &mut State, dev_id: u32, reason: UpdateReason| {
        if cfg.signal_updates
            && let Some(c) = st.controller_mut(dev_id)
        {
            let update = if reason == UpdateReason::UpdateLeds {
                ControllerUpdate::Colors(c.colors.clone())
            } else {
                ControllerUpdate::Description(Box::new(c.clone()))
            };
            out.push((
                true,
                ServerPacket::SignalUpdate {
                    dev_id,
                    reason,
                    update,
                },
            ));
        }
    };
    let invalid =
        |dev_id: u32, acked: PacketId, status: AckStatus| vec![(false, ack(dev_id, acked, status))];

    match packet {
        P::RequestProtocolVersion { .. } => {
            let mut out = Vec::new();
            if let Some(v) = cfg.protocol {
                out.push((false, ServerPacket::ProtocolVersion(v)));
                if cfg.announce {
                    out.push((false, ServerPacket::SetServerName(cfg.server_name.clone())));
                }
            }
            return out;
        }
        P::SetClientFlags(_) if cfg.announce => {
            return vec![(false, ServerPacket::SetServerFlags(cfg.server_flags))];
        }
        P::ModifySettings(json) | P::SetSettings(json) => {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
                if let Some(list) = v
                    .pointer("/Detectors/excluded_devices")
                    .and_then(|l| l.as_array())
                {
                    st.excluded_devices = list.clone();
                }
                if let Some(map) = v
                    .pointer("/Detectors/detectors")
                    .and_then(|m| m.as_object())
                {
                    for (name, on) in map {
                        st.detectors.insert(name.clone(), on.clone());
                    }
                }
            }
        }
        P::GetSettings(key) => {
            let value = if key == "Detectors" {
                serde_json::json!({ "detectors": st.detectors, "excluded_devices": st.excluded_devices })
            } else {
                serde_json::json!({})
            };
            return vec![(false, ServerPacket::Settings(value.to_string()))];
        }
        P::SaveSettings => st.settings_saves += 1,
        P::RequestRescanDevices => {
            if cfg.honour_exclusions {
                let mut all = std::mem::take(&mut st.controllers);
                all.append(&mut st.excluded);
                all.sort_by_key(|(id, _)| *id);
                let list = st.excluded_devices.clone();
                let (out_, keep): (Vec<_>, Vec<_>) =
                    all.into_iter().partition(|(_, c)| is_excluded(&list, c));
                st.controllers = keep;
                st.excluded = out_;
            }
            out.push((true, ServerPacket::DetectionStarted));
            out.push((true, ServerPacket::DeviceListUpdated));
            out.push((true, ServerPacket::DetectionComplete));
        }
        P::RequestControllerCount => {
            let ids = st.controllers.iter().map(|(i, _)| *i).collect();
            return vec![(false, ServerPacket::ControllerCount(ids))];
        }
        P::RequestControllerData { dev_id, .. } => {
            return match st.controller_mut(*dev_id) {
                Some(c) => vec![(
                    false,
                    ServerPacket::ControllerData {
                        dev_id: *dev_id,
                        controller: Box::new(c.clone()),
                    },
                )],
                // The real server answers an unknown ID with only its usual ACK.
                None => vec![],
            };
        }
        P::GetProfileList => return vec![(false, ServerPacket::ProfileList(vec![]))],
        P::GetActiveProfile => return vec![(false, ServerPacket::ActiveProfile(String::new()))],
        P::UpdateLeds { dev_id, colors } => {
            let id = PacketId::RgbControllerUpdateLeds;
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidId);
            };
            if colors.len() != c.colors.len() {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
            }
            c.colors.clone_from(colors);
            changed(&mut st, *dev_id, UpdateReason::UpdateLeds);
        }
        P::UpdateZoneLeds {
            dev_id,
            zone,
            colors,
        } => {
            let id = PacketId::RgbControllerUpdateZoneLeds;
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidId);
            };
            let starts = c.zone_start_indices();
            let Some(&start) = starts.get(*zone as usize) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
            };
            if colors.len() != c.zones[*zone as usize].leds_count as usize {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
            }
            c.colors[start..start + colors.len()].copy_from_slice(colors);
            changed(&mut st, *dev_id, UpdateReason::UpdateLeds);
        }
        P::UpdateSingleLed { dev_id, led, color } => {
            let id = PacketId::RgbControllerUpdateSingleLed;
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidId);
            };
            let Some(slot) = c.colors.get_mut(*led as usize) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
            };
            *slot = *color;
            changed(&mut st, *dev_id, UpdateReason::UpdateLeds);
        }
        P::SetCustomMode { dev_id } => {
            let id = PacketId::RgbControllerSetCustomMode;
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidId);
            };
            if let Some(m) = c.find_mode("Direct").or_else(|| c.find_mode("Custom")) {
                c.active_mode = m as i32;
            }
            changed(&mut st, *dev_id, UpdateReason::UpdateMode);
        }
        P::UpdateMode {
            dev_id,
            mode_idx,
            mode,
        }
        | P::SaveMode {
            dev_id,
            mode_idx,
            mode,
        } => {
            let save = matches!(packet, P::SaveMode { .. });
            let id = if save {
                PacketId::RgbControllerSaveMode
            } else {
                PacketId::RgbControllerUpdateMode
            };
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidId);
            };
            let Some(slot) = c.modes.get_mut(*mode_idx as usize) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
            };
            *slot = mode.clone();
            c.active_mode = *mode_idx;
            if save {
                st.saved_modes.push((*dev_id, *mode_idx));
            }
            let reason = if save {
                UpdateReason::SaveMode
            } else {
                UpdateReason::UpdateMode
            };
            changed(&mut st, *dev_id, reason);
        }
        P::UpdateZoneMode {
            dev_id,
            zone,
            mode_idx,
            mode,
        } => {
            let id = PacketId::RgbControllerUpdateZoneMode;
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidId);
            };
            let Some(z) = c.zones.get_mut(*zone as usize) else {
                return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
            };
            if *mode_idx >= 0 {
                let Some(slot) = z.modes.get_mut(*mode_idx as usize) else {
                    return invalid(*dev_id, id, AckStatus::ErrorInvalidData);
                };
                *slot = mode.clone();
            }
            z.active_mode = *mode_idx;
            changed(&mut st, *dev_id, UpdateReason::UpdateMode);
        }
        P::ResizeZone {
            dev_id,
            zone,
            new_size,
        } => {
            st.resized_zones.push((*dev_id, *zone, *new_size));
            let Some(c) = st.controller_mut(*dev_id) else {
                return invalid(
                    *dev_id,
                    PacketId::RgbControllerResizeZone,
                    AckStatus::ErrorInvalidId,
                );
            };
            // Like OpenRGB: sizes it can't use are ignored, not refused.
            if *zone >= 0 && *new_size >= 0 && c.resize_zone(*zone as usize, *new_size as u32) {
                changed(&mut st, *dev_id, UpdateReason::ConfigureZone);
            }
        }
        _ => {}
    }
    out
}

/// Whether `excluded_devices` lists `c`: same name, and the same serial, or the same
/// location when the entry has no serial (as PromitRGB's OpenRGB build matches them).
fn is_excluded(list: &[serde_json::Value], c: &Controller) -> bool {
    list.iter().any(|e| {
        let field = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("");
        if field("name") != c.name {
            return false;
        }
        if !field("serial").is_empty() {
            field("serial") == c.serial
        } else {
            !field("location").is_empty() && field("location") == c.location
        }
    })
}
