//! A blocking client for the OpenRGB SDK protocol (version 6), built on `std::net` and a
//! reader thread. No async runtime.
//!
//! [`Client::connect`] performs the handshake. Requests that expect a response
//! ([`Client::request`]) block until the matching response arrives or the timeout passes.
//! Everything else the server sends (device list changes, controller updates, ACKs) is
//! delivered on the event channel from [`Client::take_events`].

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use orgb_proto::{
    AckStatus, ClientFlags, ClientPacket, Color, Controller, ControllerUpdate, FrameDecoder, Mode,
    PROTOCOL_VERSION, PacketId, ServerFlags, ServerPacket, UpdateReason,
};

pub use orgb_proto;

/// Client errors.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Io(#[from] std::io::Error),
    #[error("protocol error: {0}")]
    Protocol(#[from] orgb_proto::Error),
    #[error("timed out waiting for {0:?}")]
    Timeout(PacketId),
    #[error("the server speaks protocol {0}; PromitRGB needs protocol 6 (OpenRGB 1.0 or later)")]
    UnsupportedServer(u32),
    #[error("the server didn't answer the protocol version request (protocol 0 server?)")]
    NoVersionResponse,
    #[error("unexpected response {0:?}")]
    Unexpected(Box<ServerPacket>),
    #[error("the server rejected {packet:?} with {status:?}")]
    Rejected { packet: PacketId, status: AckStatus },
    #[error("the server acknowledged {0:?} without sending a response (unknown device?)")]
    NoResponse(PacketId),
    #[error("disconnected")]
    Disconnected,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Options for [`Client::connect`].
#[derive(Debug, Clone)]
pub struct ConnectOptions {
    /// Sent to the server with `SET_CLIENT_NAME`; shown in OpenRGB's client list.
    pub client_name: String,
    /// Flags announced with `SET_CLIENT_FLAGS`. Announcing profile-manager support obliges
    /// the client to ACK `PROFILE_ABOUT_TO_LOAD`, which this client does automatically.
    pub client_flags: ClientFlags,
    pub connect_timeout: Duration,
    /// How long [`Client::request`] waits for a response.
    pub request_timeout: Duration,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            client_name: "PromitRGB".into(),
            client_flags: ClientFlags::SUPPORTS_RGBCONTROLLER,
            connect_timeout: Duration::from_secs(1),
            request_timeout: Duration::from_secs(5),
        }
    }
}

/// What the server told us about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerInfo {
    /// The server's highest protocol version.
    pub protocol: u32,
    /// From `SET_SERVER_NAME`, if the server sent one.
    pub name: Option<String>,
    /// From `SET_SERVER_FLAGS`, if the server sent them.
    pub flags: Option<ServerFlags>,
}

/// Something the server sent that wasn't the answer to a request.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The device list changed; call [`Client::controller_ids`] again.
    DeviceListUpdated,
    /// A controller changed on the server (another client, a profile load, a hotplug).
    ControllerUpdated {
        dev_id: u32,
        reason: UpdateReason,
        update: ControllerUpdate,
    },
    /// An ACK for one of our packets. Errors are worth surfacing; OKs mostly aren't.
    Ack {
        dev_id: u32,
        acked: PacketId,
        status: AckStatus,
    },
    DetectionStarted,
    DetectionProgress {
        percent: u32,
        text: String,
    },
    DetectionComplete,
    ServerName(String),
    ServerFlags(ServerFlags),
    /// Anything else, as decoded.
    Other(ServerPacket),
    /// The connection closed. `Some` carries the reason when it wasn't a clean close.
    Disconnected(Option<String>),
}

/// Where a request waits for its response.
#[derive(Debug, Default)]
struct Pending {
    /// The packet ID and device ID being waited for.
    want: Option<(PacketId, Option<u32>)>,
    got: Option<Reply>,
    /// The last request answered with a response: its ACK, if the server sends one, is
    /// still on its way. It arrives before anything for the next request (one connection,
    /// in order), and must not be taken as the next request's "ACK without response".
    trailing_ack: Option<(PacketId, Option<u32>)>,
}

/// How a request ended.
#[derive(Debug)]
enum Reply {
    Response(ServerPacket),
    /// The server ACKed the request without responding. Real servers send the response
    /// before the ACK, so an ACK first means no response is coming.
    AckOnly(AckStatus),
}

#[derive(Debug)]
struct Shared {
    writer: Mutex<TcpStream>,
    pending: Mutex<Pending>,
    pending_cv: Condvar,
    /// Serialises request/response pairs: the protocol has no request IDs.
    request_lock: Mutex<()>,
    info: Mutex<ServerInfo>,
    connected: Mutex<bool>,
}

/// A connection to an OpenRGB SDK server.
#[derive(Debug)]
pub struct Client {
    shared: Arc<Shared>,
    events: Mutex<Option<Receiver<Event>>>,
    reader: Option<JoinHandle<()>>,
    options: ConnectOptions,
    protocol: u32,
    peer: SocketAddr,
}

impl Client {
    /// Connects and performs the protocol 6 handshake:
    /// version request, client name, client flags.
    pub fn connect(addr: impl ToSocketAddrs, options: ConnectOptions) -> Result<Self> {
        let mut last_err = None;
        let mut stream = None;
        for a in addr.to_socket_addrs()? {
            match TcpStream::connect_timeout(&a, options.connect_timeout) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }
        let stream = match stream {
            Some(s) => s,
            None => {
                return Err(Error::Io(last_err.unwrap_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::NotFound, "no address to connect to")
                })));
            }
        };
        stream.set_nodelay(true)?;
        let peer = stream.peer_addr()?;
        let read_half = stream.try_clone()?;
        let shared = Arc::new(Shared {
            writer: Mutex::new(stream),
            pending: Mutex::new(Pending::default()),
            pending_cv: Condvar::new(),
            request_lock: Mutex::new(()),
            info: Mutex::new(ServerInfo::default()),
            connected: Mutex::new(true),
        });
        let (tx, rx) = mpsc::channel();
        let reader = {
            let shared = shared.clone();
            let ack_profiles = options
                .client_flags
                .contains(ClientFlags::SUPPORTS_PROFILEMANAGER);
            std::thread::Builder::new()
                .name("orgb-client-reader".into())
                .spawn(move || reader_loop(read_half, shared, tx, ack_profiles))?
        };
        let mut client = Self {
            shared,
            events: Mutex::new(Some(rx)),
            reader: Some(reader),
            options,
            protocol: 0,
            peer,
        };
        client.handshake()?;
        Ok(client)
    }

    fn handshake(&mut self) -> Result<()> {
        let server_version = match self.request(
            ClientPacket::RequestProtocolVersion {
                client_version: PROTOCOL_VERSION,
            },
            PacketId::RequestProtocolVersion,
        ) {
            Ok(ServerPacket::ProtocolVersion(v)) => v,
            Ok(other) => return Err(Error::Unexpected(Box::new(other))),
            Err(Error::Timeout(_) | Error::NoResponse(_)) => return Err(Error::NoVersionResponse),
            Err(e) => return Err(e),
        };
        if server_version < PROTOCOL_VERSION {
            return Err(Error::UnsupportedServer(server_version));
        }
        self.protocol = PROTOCOL_VERSION;
        self.shared.info.lock().unwrap().protocol = server_version;
        self.send(&ClientPacket::SetClientName(
            self.options.client_name.clone(),
        ))?;
        self.send(&ClientPacket::SetClientFlags(self.options.client_flags))?;
        Ok(())
    }

    /// The negotiated protocol version (always 6 today).
    pub fn protocol(&self) -> u32 {
        self.protocol
    }

    pub fn peer(&self) -> SocketAddr {
        self.peer
    }

    pub fn server_info(&self) -> ServerInfo {
        self.shared.info.lock().unwrap().clone()
    }

    pub fn is_connected(&self) -> bool {
        *self.shared.connected.lock().unwrap()
    }

    /// Takes the channel of server notifications (once). Poll it with `try_recv` or block
    /// with `recv_timeout`, from any thread. Events sent before it's taken are kept.
    pub fn take_events(&self) -> Option<Receiver<Event>> {
        self.events.lock().unwrap().take()
    }

    /// Sends a packet without waiting for anything.
    pub fn send(&self, packet: &ClientPacket) -> Result<()> {
        if !self.is_connected() {
            return Err(Error::Disconnected);
        }
        let bytes = packet.encode();
        let mut w = self.shared.writer.lock().unwrap();
        w.write_all(&bytes)?;
        Ok(())
    }

    /// Sends a packet and waits for the server packet with ID `expect` (and, for
    /// controller requests, the same device ID).
    pub fn request(&self, packet: ClientPacket, expect: PacketId) -> Result<ServerPacket> {
        let _one_at_a_time = self.shared.request_lock.lock().unwrap();
        let frame = packet.to_frame();
        let dev = match expect {
            PacketId::RequestControllerData => Some(frame.header.dev_id),
            _ => None,
        };
        {
            let mut p = self.shared.pending.lock().unwrap();
            p.want = Some((expect, dev));
            p.got = None;
        }
        if let Err(e) = self.send(&packet) {
            self.shared.pending.lock().unwrap().want = None;
            return Err(e);
        }
        let deadline = Instant::now() + self.options.request_timeout;
        let mut p = self.shared.pending.lock().unwrap();
        loop {
            if let Some(got) = p.got.take() {
                p.want = None;
                return match got {
                    Reply::Response(packet) => Ok(packet),
                    Reply::AckOnly(status) if status.is_ok() => Err(Error::NoResponse(expect)),
                    Reply::AckOnly(status) => Err(Error::Rejected {
                        packet: expect,
                        status,
                    }),
                };
            }
            if !*self.shared.connected.lock().unwrap() {
                p.want = None;
                return Err(Error::Disconnected);
            }
            let now = Instant::now();
            if now >= deadline {
                p.want = None;
                return Err(Error::Timeout(expect));
            }
            p = self
                .shared
                .pending_cv
                .wait_timeout(p, deadline - now)
                .unwrap()
                .0;
        }
    }

    /// The unique IDs of the server's controllers, in its list order.
    pub fn controller_ids(&self) -> Result<Vec<u32>> {
        match self.request(
            ClientPacket::RequestControllerCount,
            PacketId::RequestControllerCount,
        )? {
            ServerPacket::ControllerCount(ids) => Ok(ids),
            other => Err(Error::Unexpected(Box::new(other))),
        }
    }

    /// One controller's full description.
    pub fn controller(&self, dev_id: u32) -> Result<Controller> {
        match self.request(
            ClientPacket::RequestControllerData {
                dev_id,
                protocol: self.protocol,
            },
            PacketId::RequestControllerData,
        )? {
            ServerPacket::ControllerData { controller, .. } => Ok(*controller),
            other => Err(Error::Unexpected(Box::new(other))),
        }
    }

    /// Every controller, as `(unique ID, description)`.
    pub fn controllers(&self) -> Result<Vec<(u32, Controller)>> {
        self.controller_ids()?
            .into_iter()
            .map(|id| Ok((id, self.controller(id)?)))
            .collect()
    }

    /// Sets every LED of a controller. `colors` must have one entry per LED.
    pub fn update_leds(&self, dev_id: u32, colors: &[Color]) -> Result<()> {
        self.send(&ClientPacket::UpdateLeds {
            dev_id,
            colors: colors.to_vec(),
        })
    }

    pub fn update_zone_leds(&self, dev_id: u32, zone: u32, colors: &[Color]) -> Result<()> {
        self.send(&ClientPacket::UpdateZoneLeds {
            dev_id,
            zone,
            colors: colors.to_vec(),
        })
    }

    pub fn update_single_led(&self, dev_id: u32, led: u32, color: Color) -> Result<()> {
        self.send(&ClientPacket::UpdateSingleLed {
            dev_id,
            led: led as i32,
            color,
        })
    }

    /// Asks the server to switch the controller to its software-controlled mode.
    pub fn set_custom_mode(&self, dev_id: u32) -> Result<()> {
        self.send(&ClientPacket::SetCustomMode { dev_id })
    }

    /// Activates `mode_idx` with the given settings (not saved to the device).
    pub fn update_mode(&self, dev_id: u32, mode_idx: u32, mode: &Mode) -> Result<()> {
        self.send(&ClientPacket::UpdateMode {
            dev_id,
            mode_idx: mode_idx as i32,
            mode: mode.clone(),
        })
    }

    pub fn update_zone_mode(
        &self,
        dev_id: u32,
        zone: u32,
        mode_idx: i32,
        mode: &Mode,
    ) -> Result<()> {
        self.send(&ClientPacket::UpdateZoneMode {
            dev_id,
            zone: zone as i32,
            mode_idx,
            mode: mode.clone(),
        })
    }

    /// Sets how many LEDs a resizable zone has. The server saves the size in its own
    /// configuration, and some devices also store it themselves (the ASRock Polychrome
    /// boards rewrite their LED-count table), so only call this on an explicit user
    /// action. The server announces the new shape with a controller update.
    pub fn resize_zone(&self, dev_id: u32, zone: u32, size: u32) -> Result<()> {
        self.send(&ClientPacket::ResizeZone {
            dev_id,
            zone: zone as i32,
            new_size: size as i32,
        })
    }

    /// Sends new values for some of a device's device-specific settings, as a JSON
    /// object of key to value (protocol 6). The server keeps only keys its schema
    /// lists, applies them, and announces the change with `SIGNALUPDATE`.
    pub fn set_device_specific_configuration(&self, dev_id: u32, json: &str) -> Result<()> {
        self.send(&ClientPacket::SetDeviceSpecificConfiguration {
            dev_id,
            json: json.to_owned(),
        })
    }

    /// Writes the mode to the device's onboard memory. Only call this on an explicit
    /// user action: it wears the device's flash.
    pub fn save_mode(&self, dev_id: u32, mode_idx: u32, mode: &Mode) -> Result<()> {
        self.send(&ClientPacket::SaveMode {
            dev_id,
            mode_idx: mode_idx as i32,
            mode: mode.clone(),
        })
    }

    /// Closes the connection and waits for the reader thread.
    pub fn close(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Ok(w) = self.shared.writer.lock() {
            let _ = w.shutdown(Shutdown::Both);
        }
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn reader_loop(mut stream: TcpStream, shared: Arc<Shared>, tx: Sender<Event>, ack_profiles: bool) {
    let mut decoder = FrameDecoder::new();
    let mut buf = vec![0u8; 64 * 1024];
    let reason = loop {
        let n = match stream.read(&mut buf) {
            Ok(0) => break None,
            Ok(n) => n,
            Err(e) => break Some(e.to_string()),
        };
        decoder.push(&buf[..n]);
        let mut failed = None;
        loop {
            match decoder.next_frame() {
                Ok(Some(frame)) => match ServerPacket::decode(&frame) {
                    Ok(packet) => route(packet, &shared, &tx, ack_profiles),
                    Err(e) => {
                        // A packet we can't parse: report it, keep the stream (framing is intact).
                        log::warn!("undecodable server packet: {e}");
                        let _ = tx.send(Event::Other(ServerPacket::Unknown(frame)));
                    }
                },
                Ok(None) => break,
                Err(e) => {
                    failed = Some(e.to_string());
                    break;
                }
            }
        }
        if let Some(e) = failed {
            break Some(e);
        }
    };
    *shared.connected.lock().unwrap() = false;
    shared.pending_cv.notify_all();
    let _ = tx.send(Event::Disconnected(reason));
}

fn route(packet: ServerPacket, shared: &Shared, tx: &Sender<Event>, ack_profiles: bool) {
    // A waiting request gets its response first.
    {
        let mut p = shared.pending.lock().unwrap();
        // The ACK for an already answered request: only an event.
        if let (ServerPacket::Ack { dev_id, acked, .. }, Some((t_id, t_dev))) =
            (&packet, p.trailing_ack)
            && *acked == t_id
            && (t_dev.is_none() || t_dev == Some(*dev_id))
        {
            p.trailing_ack = None;
        } else if let Some((want, dev)) = p.want {
            let frame_dev = packet_dev_id(&packet);
            let id_matches = response_id(&packet) == Some(want);
            let dev_matches = dev.is_none() || dev == frame_dev;
            if id_matches && dev_matches && p.got.is_none() {
                p.trailing_ack = Some((want, dev));
                p.got = Some(Reply::Response(packet));
                shared.pending_cv.notify_all();
                return;
            }
            if let ServerPacket::Ack {
                dev_id,
                acked,
                status,
            } = &packet
                && *acked == want
                && (dev.is_none() || dev == Some(*dev_id))
                && p.got.is_none()
            {
                p.got = Some(Reply::AckOnly(*status));
                shared.pending_cv.notify_all();
                // Fall through: the ACK is also reported as an event.
            }
        }
    }
    let event = match packet {
        ServerPacket::DeviceListUpdated => Event::DeviceListUpdated,
        ServerPacket::SignalUpdate {
            dev_id,
            reason,
            update,
        } => Event::ControllerUpdated {
            dev_id,
            reason,
            update,
        },
        ServerPacket::Ack {
            dev_id,
            acked,
            status,
        } => {
            if !status.is_ok() {
                log::warn!("server rejected {acked:?} for device {dev_id}: {status:?}");
            }
            Event::Ack {
                dev_id,
                acked,
                status,
            }
        }
        ServerPacket::DetectionStarted => Event::DetectionStarted,
        ServerPacket::DetectionProgress { percent, text } => {
            Event::DetectionProgress { percent, text }
        }
        ServerPacket::DetectionComplete => Event::DetectionComplete,
        ServerPacket::SetServerName(name) => {
            shared.info.lock().unwrap().name = Some(name.clone());
            Event::ServerName(name)
        }
        ServerPacket::SetServerFlags(flags) => {
            shared.info.lock().unwrap().flags = Some(flags);
            Event::ServerFlags(flags)
        }
        ServerPacket::ProfileAboutToLoad if ack_profiles => {
            let ack = ClientPacket::Ack {
                dev_id: 0,
                acked: PacketId::ProfileManagerProfileAboutToLoad,
                status: AckStatus::Ok,
            };
            if let Ok(mut w) = shared.writer.lock() {
                let _ = w.write_all(&ack.encode());
            }
            Event::Other(ServerPacket::ProfileAboutToLoad)
        }
        other => Event::Other(other),
    };
    let _ = tx.send(event);
}

/// The packet ID a server packet answers, for matching it to a request.
fn response_id(p: &ServerPacket) -> Option<PacketId> {
    Some(match p {
        ServerPacket::ControllerCount(_) => PacketId::RequestControllerCount,
        ServerPacket::ControllerData { .. } => PacketId::RequestControllerData,
        ServerPacket::ProtocolVersion(_) => PacketId::RequestProtocolVersion,
        ServerPacket::I2cBusInfo { .. } => PacketId::GetI2cBusInfo,
        ServerPacket::HidDeviceInfo(_) => PacketId::GetHidDeviceInfo,
        ServerPacket::UsbDeviceInfo(_) => PacketId::GetUsbDeviceInfo,
        ServerPacket::SerialPorts(_) => PacketId::GetSerialPorts,
        ServerPacket::UsbSerialPorts(_) => PacketId::GetUsbSerialPorts,
        ServerPacket::ProfileList(_) => PacketId::ProfileManagerGetProfileList,
        ServerPacket::DownloadedProfile(_) => PacketId::ProfileManagerDownloadProfile,
        ServerPacket::ActiveProfile(_) => PacketId::ProfileManagerGetActiveProfile,
        ServerPacket::PluginList(_) => PacketId::PluginManagerGetPluginList,
        ServerPacket::PluginSpecific { .. } => PacketId::PluginManagerPluginSpecific,
        ServerPacket::Settings(_) => PacketId::SettingsManagerGetSettings,
        ServerPacket::SettingsSchema(_) => PacketId::SettingsManagerGetSettingsSchema,
        ServerPacket::LogLevel(_) => PacketId::LogManagerGetLogLevel,
        _ => return None,
    })
}

fn packet_dev_id(p: &ServerPacket) -> Option<u32> {
    match p {
        ServerPacket::ControllerData { dev_id, .. } => Some(*dev_id),
        _ => None,
    }
}

/// Tries to connect to an SDK server at `addr`, returning quickly when nothing listens.
/// Used to decide whether to launch OpenRGB.
pub fn probe(addr: SocketAddr, timeout: Duration) -> bool {
    TcpStream::connect_timeout(&addr, timeout).is_ok()
}

/// Waits on an event receiver until `pred` matches or the timeout passes. Returns the
/// matching event; events that don't match are kept in `skipped` in arrival order.
pub fn wait_for_event(
    events: &Receiver<Event>,
    timeout: Duration,
    skipped: &mut VecDeque<Event>,
    mut pred: impl FnMut(&Event) -> bool,
) -> Option<Event> {
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(e) if pred(&e) => return Some(e),
            Ok(e) => skipped.push_back(e),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}
