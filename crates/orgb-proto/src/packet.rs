//! Typed packets in both directions, with encode and decode for each.
//!
//! The same packet ID often means a request in one direction and its response in the
//! other, so packets are split by sender: [`ClientPacket`] (client to server) and
//! [`ServerPacket`] (server to client). Both can be encoded and decoded, so the same code
//! serves the real client, the fake server used in tests and the traffic dump tool.

use crate::Error;
use crate::flags::{ClientFlags, ServerFlags};
use crate::frame::{Frame, Header};
use crate::ids::{AckStatus, PacketId};
use crate::info::{HidDeviceInfo, LogEntry, Plugin, UsbDeviceInfo, UsbSerialPortInfo};
use crate::model::{
    Color, Controller, Mode, Segment, UpdateReason, Zone, read_colors, write_colors,
};
use crate::wire::{Reader, Writer, read_data_size};

/// The protocol version this crate speaks.
pub const PROTOCOL_VERSION: u32 = 6;

/// A packet sent by a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientPacket {
    RequestControllerCount,
    /// `dev_id` is the controller's unique ID; `protocol` is the version both sides agreed.
    RequestControllerData {
        dev_id: u32,
        protocol: u32,
    },
    /// Acknowledges a server packet (used for `PROFILE_ABOUT_TO_LOAD`).
    Ack {
        dev_id: u32,
        acked: PacketId,
        status: AckStatus,
    },
    RequestProtocolVersion {
        client_version: u32,
    },
    SetClientName(String),
    SetClientFlags(ClientFlags),
    /// Not in the SDK doc; assumed to be a NUL-terminated string like the name packets.
    SetClientHostname(String),
    GetI2cBusInfo,
    GetHidDeviceInfo,
    GetUsbDeviceInfo,
    GetSerialPorts,
    GetUsbSerialPorts,
    RequestRescanDevices,
    GetProfileList,
    SaveProfile(String),
    LoadProfile(String),
    DeleteProfile(String),
    UploadProfile(String),
    DownloadProfile(String),
    GetActiveProfile,
    ClearActiveProfile,
    GetPluginList,
    /// `plugin` is the plugin index; `packet_type` is the first payload word.
    PluginSpecific {
        plugin: u32,
        packet_type: u32,
        data: Vec<u8>,
    },
    GetSettings(String),
    GetSettingsSchema(String),
    ModifySettings(String),
    SetSettings(String),
    SaveSettings,
    ClearLogBuffer,
    GetLogBuffer,
    GetLogLevel,
    SetLogLevel(u32),
    ResizeZone {
        dev_id: u32,
        zone: i32,
        new_size: i32,
    },
    ClearSegments {
        dev_id: u32,
        zone: i32,
    },
    AddSegment {
        dev_id: u32,
        zone: u32,
        segment: Segment,
    },
    ConfigureZone {
        dev_id: u32,
        zone_idx: u32,
        zone: Box<Zone>,
    },
    ConfigureDevice {
        dev_id: u32,
        flags: u32,
        name: String,
    },
    SetHidden {
        dev_id: u32,
        hidden: bool,
    },
    UpdateLeds {
        dev_id: u32,
        colors: Vec<Color>,
    },
    UpdateZoneLeds {
        dev_id: u32,
        zone: u32,
        colors: Vec<Color>,
    },
    UpdateSingleLed {
        dev_id: u32,
        led: i32,
        color: Color,
    },
    SetCustomMode {
        dev_id: u32,
    },
    UpdateMode {
        dev_id: u32,
        mode_idx: i32,
        mode: Mode,
    },
    /// Writes the mode to the device's onboard memory. PromitRGB only sends this when the
    /// user explicitly asks.
    SaveMode {
        dev_id: u32,
        mode_idx: i32,
        mode: Mode,
    },
    UpdateZoneMode {
        dev_id: u32,
        zone: i32,
        mode_idx: i32,
        mode: Mode,
    },
    SetDeviceSpecificConfiguration {
        dev_id: u32,
        json: String,
    },
    SetDeviceSpecificZoneConfiguration {
        dev_id: u32,
        zone: i32,
        json: String,
    },
    /// An ID this crate doesn't model in this direction.
    Unknown(Frame),
}

/// What a `RGBCONTROLLER_SIGNALUPDATE` carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControllerUpdate {
    /// Reason `UpdateLeds`: just the new colours.
    Colors(Vec<Color>),
    /// Any other reason: the whole controller description.
    Description(Box<Controller>),
}

/// A packet sent by a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerPacket {
    /// The controllers' unique IDs, in the server's list order.
    ControllerCount(Vec<u32>),
    ControllerData {
        dev_id: u32,
        controller: Box<Controller>,
    },
    ProtocolVersion(u32),
    Ack {
        dev_id: u32,
        acked: PacketId,
        status: AckStatus,
    },
    SetServerName(String),
    SetServerFlags(ServerFlags),
    /// Not in the SDK doc; assumed to be a NUL-terminated string like the name packets.
    SetServerHostname(String),
    DeviceListUpdated,
    DetectionStarted,
    DetectionProgress {
        percent: u32,
        text: String,
    },
    DetectionComplete,
    /// The `i2c_smbus_info` struct isn't documented, so entries are kept as raw bytes.
    I2cBusInfo {
        count: u16,
        raw: Vec<u8>,
    },
    HidDeviceInfo(Vec<HidDeviceInfo>),
    UsbDeviceInfo(Vec<UsbDeviceInfo>),
    SerialPorts(Vec<String>),
    UsbSerialPorts(Vec<UsbSerialPortInfo>),
    ProfileList(Vec<String>),
    DownloadedProfile(String),
    ActiveProfile(String),
    ActiveProfileChanged(String),
    ProfileLoaded(String),
    ProfileAboutToLoad,
    ProfileListUpdated(Vec<String>),
    PluginList(Vec<Plugin>),
    PluginSpecific {
        plugin: u32,
        data: Vec<u8>,
    },
    Settings(String),
    SettingsSchema(String),
    LogLevel(u32),
    LoggedEntry(LogEntry),
    SignalUpdate {
        dev_id: u32,
        reason: UpdateReason,
        update: ControllerUpdate,
    },
    /// An ID this crate doesn't model in this direction.
    Unknown(Frame),
}

// ---- shared payload helpers ----------------------------------------------------------

fn cstr_payload(s: &str) -> Vec<u8> {
    let mut w = Writer::new();
    w.cstr(s);
    w.into_bytes()
}

fn read_cstr_payload(payload: &[u8]) -> String {
    Reader::new(payload).string_rest()
}

fn u32_payload(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn read_u32_payload(payload: &[u8]) -> Result<u32, Error> {
    let mut r = Reader::new(payload);
    let v = r.u32()?;
    r.finish()?;
    Ok(v)
}

fn expect_empty(payload: &[u8]) -> Result<(), Error> {
    Reader::new(payload).finish()
}

fn ack_payload(acked: PacketId, status: AckStatus) -> Vec<u8> {
    let mut w = Writer::new();
    w.u32(acked.as_u32());
    w.u32(status.as_u32());
    w.into_bytes()
}

fn read_ack(payload: &[u8]) -> Result<(PacketId, AckStatus), Error> {
    let mut r = Reader::new(payload);
    let acked = PacketId::from_u32(r.u32()?);
    let status = AckStatus::from_u32(r.u32()?);
    r.finish()?;
    Ok((acked, status))
}

/// Wraps `body` in a leading `data_size` field.
fn sized(body: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut w = Writer::new();
    let at = w.begin_size();
    body(&mut w);
    w.finish_size(at);
    w.into_bytes()
}

/// Runs `body` on a payload that starts with `data_size`, checking the size and that the
/// body consumes everything.
fn read_sized<T>(
    payload: &[u8],
    body: impl FnOnce(&mut Reader<'_>) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut r = Reader::new(payload);
    read_data_size(&mut r)?;
    let v = body(&mut r)?;
    r.finish()?;
    Ok(v)
}

fn write_list<T>(w: &mut Writer, items: &[T], item: impl Fn(&T, &mut Writer)) {
    w.count16(items.len());
    for i in items {
        item(i, w);
    }
}

fn read_list<T>(
    r: &mut Reader<'_>,
    item: impl Fn(&mut Reader<'_>) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    let n = r.u16()? as usize;
    (0..n).map(|_| item(r)).collect()
}

fn write_strings(w: &mut Writer, items: &[String]) {
    write_list(w, items, |s, w| w.string16(s));
}

fn read_strings(r: &mut Reader<'_>) -> Result<Vec<String>, Error> {
    read_list(r, |r| r.string16())
}

fn mode_payload(mode_idx: i32, mode: &Mode) -> Vec<u8> {
    sized(|w| {
        w.i32(mode_idx);
        mode.write(w);
    })
}

fn read_mode_payload(payload: &[u8]) -> Result<(i32, Mode), Error> {
    read_sized(payload, |r| Ok((r.i32()?, Mode::read(r)?)))
}

// ---- ClientPacket --------------------------------------------------------------------

impl ClientPacket {
    /// The framed packet, ready to send.
    pub fn to_frame(&self) -> Frame {
        use ClientPacket as P;
        use PacketId as I;
        let (dev, id, payload): (u32, PacketId, Vec<u8>) = match self {
            P::RequestControllerCount => (0, I::RequestControllerCount, vec![]),
            P::RequestControllerData { dev_id, protocol } => {
                (*dev_id, I::RequestControllerData, u32_payload(*protocol))
            }
            P::Ack {
                dev_id,
                acked,
                status,
            } => (*dev_id, I::Ack, ack_payload(*acked, *status)),
            P::RequestProtocolVersion { client_version } => {
                (0, I::RequestProtocolVersion, u32_payload(*client_version))
            }
            P::SetClientName(s) => (0, I::SetClientName, cstr_payload(s)),
            P::SetClientFlags(f) => (0, I::SetClientFlags, u32_payload(f.bits())),
            P::SetClientHostname(s) => (0, I::SetClientHostname, cstr_payload(s)),
            P::GetI2cBusInfo => (0, I::GetI2cBusInfo, vec![]),
            P::GetHidDeviceInfo => (0, I::GetHidDeviceInfo, vec![]),
            P::GetUsbDeviceInfo => (0, I::GetUsbDeviceInfo, vec![]),
            P::GetSerialPorts => (0, I::GetSerialPorts, vec![]),
            P::GetUsbSerialPorts => (0, I::GetUsbSerialPorts, vec![]),
            P::RequestRescanDevices => (0, I::RequestRescanDevices, vec![]),
            P::GetProfileList => (0, I::ProfileManagerGetProfileList, vec![]),
            P::SaveProfile(s) => (0, I::ProfileManagerSaveProfile, cstr_payload(s)),
            P::LoadProfile(s) => (0, I::ProfileManagerLoadProfile, cstr_payload(s)),
            P::DeleteProfile(s) => (0, I::ProfileManagerDeleteProfile, cstr_payload(s)),
            P::UploadProfile(s) => (0, I::ProfileManagerUploadProfile, cstr_payload(s)),
            P::DownloadProfile(s) => (0, I::ProfileManagerDownloadProfile, cstr_payload(s)),
            P::GetActiveProfile => (0, I::ProfileManagerGetActiveProfile, vec![]),
            P::ClearActiveProfile => (0, I::ProfileManagerClearActiveProfile, vec![]),
            P::GetPluginList => (0, I::PluginManagerGetPluginList, vec![]),
            P::PluginSpecific {
                plugin,
                packet_type,
                data,
            } => {
                let mut w = Writer::new();
                w.u32(*packet_type);
                w.bytes(data);
                (*plugin, I::PluginManagerPluginSpecific, w.into_bytes())
            }
            P::GetSettings(s) => (0, I::SettingsManagerGetSettings, cstr_payload(s)),
            P::GetSettingsSchema(s) => (0, I::SettingsManagerGetSettingsSchema, cstr_payload(s)),
            P::ModifySettings(s) => (0, I::SettingsManagerModifySettings, cstr_payload(s)),
            P::SetSettings(s) => (0, I::SettingsManagerSetSettings, cstr_payload(s)),
            P::SaveSettings => (0, I::SettingsManagerSaveSettings, vec![]),
            P::ClearLogBuffer => (0, I::LogManagerClearLogBuffer, vec![]),
            P::GetLogBuffer => (0, I::LogManagerGetLogBuffer, vec![]),
            P::GetLogLevel => (0, I::LogManagerGetLogLevel, vec![]),
            P::SetLogLevel(v) => (0, I::LogManagerSetLogLevel, u32_payload(*v)),
            P::ResizeZone {
                dev_id,
                zone,
                new_size,
            } => {
                let mut w = Writer::new();
                w.i32(*zone);
                w.i32(*new_size);
                (*dev_id, I::RgbControllerResizeZone, w.into_bytes())
            }
            P::ClearSegments { dev_id, zone } => (
                *dev_id,
                I::RgbControllerClearSegments,
                zone.to_le_bytes().to_vec(),
            ),
            P::AddSegment {
                dev_id,
                zone,
                segment,
            } => (
                *dev_id,
                I::RgbControllerAddSegment,
                sized(|w| {
                    w.u32(*zone);
                    segment.write(w);
                }),
            ),
            P::ConfigureZone {
                dev_id,
                zone_idx,
                zone,
            } => (
                *dev_id,
                I::RgbControllerConfigureZone,
                sized(|w| {
                    w.u32(*zone_idx);
                    zone.write(w);
                }),
            ),
            P::ConfigureDevice {
                dev_id,
                flags,
                name,
            } => (
                *dev_id,
                I::RgbControllerConfigureDevice,
                sized(|w| {
                    w.u32(*flags);
                    w.string16(name);
                }),
            ),
            P::SetHidden { dev_id, hidden } => {
                (*dev_id, I::RgbControllerSetHidden, vec![*hidden as u8])
            }
            P::UpdateLeds { dev_id, colors } => (
                *dev_id,
                I::RgbControllerUpdateLeds,
                sized(|w| write_colors(w, colors)),
            ),
            P::UpdateZoneLeds {
                dev_id,
                zone,
                colors,
            } => (
                *dev_id,
                I::RgbControllerUpdateZoneLeds,
                sized(|w| {
                    w.u32(*zone);
                    write_colors(w, colors);
                }),
            ),
            P::UpdateSingleLed { dev_id, led, color } => {
                let mut w = Writer::new();
                w.i32(*led);
                w.u32(color.to_wire());
                (*dev_id, I::RgbControllerUpdateSingleLed, w.into_bytes())
            }
            P::SetCustomMode { dev_id } => (*dev_id, I::RgbControllerSetCustomMode, vec![]),
            P::UpdateMode {
                dev_id,
                mode_idx,
                mode,
            } => (
                *dev_id,
                I::RgbControllerUpdateMode,
                mode_payload(*mode_idx, mode),
            ),
            P::SaveMode {
                dev_id,
                mode_idx,
                mode,
            } => (
                *dev_id,
                I::RgbControllerSaveMode,
                mode_payload(*mode_idx, mode),
            ),
            P::UpdateZoneMode {
                dev_id,
                zone,
                mode_idx,
                mode,
            } => (
                *dev_id,
                I::RgbControllerUpdateZoneMode,
                sized(|w| {
                    w.i32(*zone);
                    w.i32(*mode_idx);
                    mode.write(w);
                }),
            ),
            P::SetDeviceSpecificConfiguration { dev_id, json } => (
                *dev_id,
                I::RgbControllerSetDeviceSpecificConfiguration,
                cstr_payload(json),
            ),
            P::SetDeviceSpecificZoneConfiguration { dev_id, zone, json } => {
                let mut w = Writer::new();
                w.i32(*zone);
                w.string32(json);
                (
                    *dev_id,
                    I::RgbControllerSetDeviceSpecificZoneConfiguration,
                    w.into_bytes(),
                )
            }
            P::Unknown(frame) => return frame.clone(),
        };
        Frame::new(dev, id, payload)
    }

    /// Header and payload as bytes.
    pub fn encode(&self) -> Vec<u8> {
        self.to_frame().to_bytes()
    }

    /// Decodes a frame received from a client.
    pub fn decode(frame: &Frame) -> Result<Self, Error> {
        Self::decode_parts(&frame.header, &frame.payload).map_err(|e| e.in_packet(frame.header.id))
    }

    fn decode_parts(h: &Header, p: &[u8]) -> Result<Self, Error> {
        use ClientPacket as P;
        use PacketId as I;
        let dev_id = h.dev_id;
        let empty = |v: ClientPacket| expect_empty(p).map(|_| v);
        Ok(match h.id {
            I::RequestControllerCount => empty(P::RequestControllerCount)?,
            I::RequestControllerData => P::RequestControllerData {
                dev_id,
                protocol: read_u32_payload(p)?,
            },
            I::Ack => {
                let (acked, status) = read_ack(p)?;
                P::Ack {
                    dev_id,
                    acked,
                    status,
                }
            }
            I::RequestProtocolVersion => P::RequestProtocolVersion {
                client_version: read_u32_payload(p)?,
            },
            I::SetClientName => P::SetClientName(read_cstr_payload(p)),
            I::SetClientFlags => {
                P::SetClientFlags(ClientFlags::from_bits_retain(read_u32_payload(p)?))
            }
            I::SetClientHostname => P::SetClientHostname(read_cstr_payload(p)),
            I::GetI2cBusInfo => empty(P::GetI2cBusInfo)?,
            I::GetHidDeviceInfo => empty(P::GetHidDeviceInfo)?,
            I::GetUsbDeviceInfo => empty(P::GetUsbDeviceInfo)?,
            I::GetSerialPorts => empty(P::GetSerialPorts)?,
            I::GetUsbSerialPorts => empty(P::GetUsbSerialPorts)?,
            I::RequestRescanDevices => empty(P::RequestRescanDevices)?,
            I::ProfileManagerGetProfileList => empty(P::GetProfileList)?,
            I::ProfileManagerSaveProfile => P::SaveProfile(read_cstr_payload(p)),
            I::ProfileManagerLoadProfile => P::LoadProfile(read_cstr_payload(p)),
            I::ProfileManagerDeleteProfile => P::DeleteProfile(read_cstr_payload(p)),
            I::ProfileManagerUploadProfile => P::UploadProfile(read_cstr_payload(p)),
            I::ProfileManagerDownloadProfile => P::DownloadProfile(read_cstr_payload(p)),
            I::ProfileManagerGetActiveProfile => empty(P::GetActiveProfile)?,
            I::ProfileManagerClearActiveProfile => empty(P::ClearActiveProfile)?,
            I::PluginManagerGetPluginList => empty(P::GetPluginList)?,
            I::PluginManagerPluginSpecific => {
                let mut r = Reader::new(p);
                let packet_type = r.u32()?;
                P::PluginSpecific {
                    plugin: dev_id,
                    packet_type,
                    data: r.rest().to_vec(),
                }
            }
            I::SettingsManagerGetSettings => P::GetSettings(read_cstr_payload(p)),
            I::SettingsManagerGetSettingsSchema => P::GetSettingsSchema(read_cstr_payload(p)),
            I::SettingsManagerModifySettings => P::ModifySettings(read_cstr_payload(p)),
            I::SettingsManagerSetSettings => P::SetSettings(read_cstr_payload(p)),
            I::SettingsManagerSaveSettings => empty(P::SaveSettings)?,
            I::LogManagerClearLogBuffer => empty(P::ClearLogBuffer)?,
            I::LogManagerGetLogBuffer => empty(P::GetLogBuffer)?,
            I::LogManagerGetLogLevel => empty(P::GetLogLevel)?,
            I::LogManagerSetLogLevel => P::SetLogLevel(read_u32_payload(p)?),
            I::RgbControllerResizeZone => {
                let mut r = Reader::new(p);
                let zone = r.i32()?;
                let new_size = r.i32()?;
                r.finish()?;
                P::ResizeZone {
                    dev_id,
                    zone,
                    new_size,
                }
            }
            I::RgbControllerClearSegments => P::ClearSegments {
                dev_id,
                zone: read_u32_payload(p)? as i32,
            },
            I::RgbControllerAddSegment => read_sized(p, |r| {
                Ok(P::AddSegment {
                    dev_id,
                    zone: r.u32()?,
                    segment: Segment::read(r)?,
                })
            })?,
            I::RgbControllerConfigureZone => read_sized(p, |r| {
                Ok(P::ConfigureZone {
                    dev_id,
                    zone_idx: r.u32()?,
                    zone: Box::new(Zone::read(r)?),
                })
            })?,
            I::RgbControllerConfigureDevice => read_sized(p, |r| {
                Ok(P::ConfigureDevice {
                    dev_id,
                    flags: r.u32()?,
                    name: r.string16()?,
                })
            })?,
            I::RgbControllerSetHidden => {
                let mut r = Reader::new(p);
                let hidden = r.bool()?;
                r.finish()?;
                P::SetHidden { dev_id, hidden }
            }
            I::RgbControllerUpdateLeds => read_sized(p, |r| {
                Ok(P::UpdateLeds {
                    dev_id,
                    colors: read_colors(r)?,
                })
            })?,
            I::RgbControllerUpdateZoneLeds => read_sized(p, |r| {
                Ok(P::UpdateZoneLeds {
                    dev_id,
                    zone: r.u32()?,
                    colors: read_colors(r)?,
                })
            })?,
            I::RgbControllerUpdateSingleLed => {
                let mut r = Reader::new(p);
                let led = r.i32()?;
                let color = Color::from_wire(r.u32()?);
                r.finish()?;
                P::UpdateSingleLed { dev_id, led, color }
            }
            I::RgbControllerSetCustomMode => empty(P::SetCustomMode { dev_id })?,
            I::RgbControllerUpdateMode => {
                let (mode_idx, mode) = read_mode_payload(p)?;
                P::UpdateMode {
                    dev_id,
                    mode_idx,
                    mode,
                }
            }
            I::RgbControllerSaveMode => {
                let (mode_idx, mode) = read_mode_payload(p)?;
                P::SaveMode {
                    dev_id,
                    mode_idx,
                    mode,
                }
            }
            I::RgbControllerUpdateZoneMode => read_sized(p, |r| {
                Ok(P::UpdateZoneMode {
                    dev_id,
                    zone: r.i32()?,
                    mode_idx: r.i32()?,
                    mode: Mode::read(r)?,
                })
            })?,
            I::RgbControllerSetDeviceSpecificConfiguration => P::SetDeviceSpecificConfiguration {
                dev_id,
                json: read_cstr_payload(p),
            },
            I::RgbControllerSetDeviceSpecificZoneConfiguration => {
                let mut r = Reader::new(p);
                let zone = r.i32()?;
                let json = r.string32()?;
                r.finish()?;
                P::SetDeviceSpecificZoneConfiguration { dev_id, zone, json }
            }
            _ => P::Unknown(Frame {
                header: *h,
                payload: p.to_vec(),
            }),
        })
    }
}

// ---- ServerPacket --------------------------------------------------------------------

impl ServerPacket {
    /// The framed packet, ready to send.
    pub fn to_frame(&self) -> Frame {
        use PacketId as I;
        use ServerPacket as S;
        let (dev, id, payload): (u32, PacketId, Vec<u8>) = match self {
            S::ControllerCount(ids) => {
                let mut w = Writer::new();
                w.u32(ids.len() as u32);
                for id in ids {
                    w.u32(*id);
                }
                (0, I::RequestControllerCount, w.into_bytes())
            }
            S::ControllerData { dev_id, controller } => (
                *dev_id,
                I::RequestControllerData,
                sized(|w| controller.write(w)),
            ),
            S::ProtocolVersion(v) => (0, I::RequestProtocolVersion, u32_payload(*v)),
            S::Ack {
                dev_id,
                acked,
                status,
            } => (*dev_id, I::Ack, ack_payload(*acked, *status)),
            S::SetServerName(s) => (0, I::SetServerName, cstr_payload(s)),
            S::SetServerFlags(f) => (0, I::SetServerFlags, u32_payload(f.bits())),
            S::SetServerHostname(s) => (0, I::SetServerHostname, cstr_payload(s)),
            S::DeviceListUpdated => (0, I::DeviceListUpdated, vec![]),
            S::DetectionStarted => (0, I::DetectionStarted, vec![]),
            S::DetectionProgress { percent, text } => (
                0,
                I::DetectionProgressChanged,
                sized(|w| {
                    w.u32(*percent);
                    w.string16(text);
                }),
            ),
            S::DetectionComplete => (0, I::DetectionComplete, vec![]),
            S::I2cBusInfo { count, raw } => (
                0,
                I::GetI2cBusInfo,
                sized(|w| {
                    w.u16(*count);
                    w.bytes(raw);
                }),
            ),
            S::HidDeviceInfo(list) => (
                0,
                I::GetHidDeviceInfo,
                sized(|w| write_list(w, list, HidDeviceInfo::write)),
            ),
            S::UsbDeviceInfo(list) => (
                0,
                I::GetUsbDeviceInfo,
                sized(|w| write_list(w, list, UsbDeviceInfo::write)),
            ),
            S::SerialPorts(list) => (0, I::GetSerialPorts, sized(|w| write_strings(w, list))),
            S::UsbSerialPorts(list) => (
                0,
                I::GetUsbSerialPorts,
                sized(|w| write_list(w, list, UsbSerialPortInfo::write)),
            ),
            S::ProfileList(list) => (
                0,
                I::ProfileManagerGetProfileList,
                sized(|w| write_strings(w, list)),
            ),
            S::DownloadedProfile(s) => (0, I::ProfileManagerDownloadProfile, cstr_payload(s)),
            S::ActiveProfile(s) => (0, I::ProfileManagerGetActiveProfile, cstr_payload(s)),
            S::ActiveProfileChanged(s) => {
                (0, I::ProfileManagerActiveProfileChanged, cstr_payload(s))
            }
            S::ProfileLoaded(s) => (0, I::ProfileManagerProfileLoaded, cstr_payload(s)),
            S::ProfileAboutToLoad => (0, I::ProfileManagerProfileAboutToLoad, vec![]),
            S::ProfileListUpdated(list) => (
                0,
                I::ProfileManagerProfileListUpdated,
                sized(|w| write_strings(w, list)),
            ),
            S::PluginList(list) => (
                0,
                I::PluginManagerGetPluginList,
                sized(|w| write_list(w, list, Plugin::write)),
            ),
            S::PluginSpecific { plugin, data } => {
                (*plugin, I::PluginManagerPluginSpecific, data.clone())
            }
            S::Settings(s) => (0, I::SettingsManagerGetSettings, cstr_payload(s)),
            S::SettingsSchema(s) => (0, I::SettingsManagerGetSettingsSchema, cstr_payload(s)),
            S::LogLevel(v) => (0, I::LogManagerGetLogLevel, u32_payload(*v)),
            S::LoggedEntry(e) => (
                0,
                I::LogManagerLoggedEntry,
                sized(|w| {
                    w.u32(e.level);
                    w.u32(e.line);
                    w.u32(e.timestamp);
                    w.string16(&e.filename);
                    w.string16(&e.text);
                }),
            ),
            S::SignalUpdate {
                dev_id,
                reason,
                update,
            } => (
                *dev_id,
                I::RgbControllerSignalUpdate,
                sized(|w| {
                    w.u32(reason.to_wire());
                    match update {
                        ControllerUpdate::Colors(c) => write_colors(w, c),
                        ControllerUpdate::Description(d) => d.write(w),
                    }
                }),
            ),
            S::Unknown(frame) => return frame.clone(),
        };
        Frame::new(dev, id, payload)
    }

    /// Header and payload as bytes.
    pub fn encode(&self) -> Vec<u8> {
        self.to_frame().to_bytes()
    }

    /// Decodes a frame received from a server.
    pub fn decode(frame: &Frame) -> Result<Self, Error> {
        Self::decode_parts(&frame.header, &frame.payload).map_err(|e| e.in_packet(frame.header.id))
    }

    fn decode_parts(h: &Header, p: &[u8]) -> Result<Self, Error> {
        use PacketId as I;
        use ServerPacket as S;
        let dev_id = h.dev_id;
        let empty = |v: ServerPacket| expect_empty(p).map(|_| v);
        Ok(match h.id {
            I::RequestControllerCount => {
                let mut r = Reader::new(p);
                let n = r.u32()? as usize;
                if n > r.remaining() / 4 {
                    return Err(Error::Invalid {
                        at: 0,
                        what: "controller count exceeds the ID list",
                    });
                }
                let ids = (0..n).map(|_| r.u32()).collect::<Result<_, _>>()?;
                r.finish()?;
                S::ControllerCount(ids)
            }
            I::RequestControllerData => read_sized(p, |r| {
                Ok(S::ControllerData {
                    dev_id,
                    controller: Box::new(Controller::read(r)?),
                })
            })?,
            I::RequestProtocolVersion => S::ProtocolVersion(read_u32_payload(p)?),
            I::Ack => {
                let (acked, status) = read_ack(p)?;
                S::Ack {
                    dev_id,
                    acked,
                    status,
                }
            }
            I::SetServerName => S::SetServerName(read_cstr_payload(p)),
            I::SetServerFlags => {
                S::SetServerFlags(ServerFlags::from_bits_retain(read_u32_payload(p)?))
            }
            I::SetServerHostname => S::SetServerHostname(read_cstr_payload(p)),
            I::DeviceListUpdated => empty(S::DeviceListUpdated)?,
            I::DetectionStarted => empty(S::DetectionStarted)?,
            I::DetectionProgressChanged => read_sized(p, |r| {
                Ok(S::DetectionProgress {
                    percent: r.u32()?,
                    text: r.string16()?,
                })
            })?,
            I::DetectionComplete => empty(S::DetectionComplete)?,
            I::GetI2cBusInfo => read_sized(p, |r| {
                Ok(S::I2cBusInfo {
                    count: r.u16()?,
                    raw: r.rest().to_vec(),
                })
            })?,
            I::GetHidDeviceInfo => read_sized(p, |r| {
                Ok(S::HidDeviceInfo(read_list(r, HidDeviceInfo::read)?))
            })?,
            I::GetUsbDeviceInfo => read_sized(p, |r| {
                Ok(S::UsbDeviceInfo(read_list(r, UsbDeviceInfo::read)?))
            })?,
            I::GetSerialPorts => read_sized(p, |r| Ok(S::SerialPorts(read_strings(r)?)))?,
            I::GetUsbSerialPorts => read_sized(p, |r| {
                Ok(S::UsbSerialPorts(read_list(r, UsbSerialPortInfo::read)?))
            })?,
            I::ProfileManagerGetProfileList => {
                read_sized(p, |r| Ok(S::ProfileList(read_strings(r)?)))?
            }
            I::ProfileManagerDownloadProfile => S::DownloadedProfile(read_cstr_payload(p)),
            I::ProfileManagerGetActiveProfile => S::ActiveProfile(read_cstr_payload(p)),
            I::ProfileManagerActiveProfileChanged => S::ActiveProfileChanged(read_cstr_payload(p)),
            I::ProfileManagerProfileLoaded => S::ProfileLoaded(read_cstr_payload(p)),
            I::ProfileManagerProfileAboutToLoad => empty(S::ProfileAboutToLoad)?,
            I::ProfileManagerProfileListUpdated => {
                read_sized(p, |r| Ok(S::ProfileListUpdated(read_strings(r)?)))?
            }
            I::PluginManagerGetPluginList => {
                read_sized(p, |r| Ok(S::PluginList(read_list(r, Plugin::read)?)))?
            }
            I::PluginManagerPluginSpecific => S::PluginSpecific {
                plugin: dev_id,
                data: p.to_vec(),
            },
            I::SettingsManagerGetSettings => S::Settings(read_cstr_payload(p)),
            I::SettingsManagerGetSettingsSchema => S::SettingsSchema(read_cstr_payload(p)),
            I::LogManagerGetLogLevel => S::LogLevel(read_u32_payload(p)?),
            I::LogManagerLoggedEntry => read_sized(p, |r| {
                Ok(S::LoggedEntry(LogEntry {
                    level: r.u32()?,
                    line: r.u32()?,
                    timestamp: r.u32()?,
                    filename: r.string16()?,
                    text: r.string16()?,
                }))
            })?,
            I::RgbControllerSignalUpdate => read_sized(p, |r| {
                let reason = UpdateReason::from_wire(r.u32()?);
                let update = if reason == UpdateReason::UpdateLeds {
                    ControllerUpdate::Colors(read_colors(r)?)
                } else {
                    ControllerUpdate::Description(Box::new(Controller::read(r)?))
                };
                Ok(S::SignalUpdate {
                    dev_id,
                    reason,
                    update,
                })
            })?,
            _ => S::Unknown(Frame {
                header: *h,
                payload: p.to_vec(),
            }),
        })
    }
}
