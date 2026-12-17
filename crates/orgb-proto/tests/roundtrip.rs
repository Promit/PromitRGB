//! Every packet variant encodes, frames and decodes back to itself.

mod common;

use common::{sample_controller, sample_mode};
use orgb_proto::*;

fn client_packets() -> Vec<ClientPacket> {
    use ClientPacket as P;
    let c = sample_controller();
    let mode = sample_mode(
        "Static",
        ModeFlags::HAS_MODE_SPECIFIC_COLOR,
        ColorMode::ModeSpecific,
    );
    vec![
        P::RequestControllerCount,
        P::RequestControllerData {
            dev_id: 7,
            protocol: 6,
        },
        P::Ack {
            dev_id: 0,
            acked: PacketId::ProfileManagerProfileAboutToLoad,
            status: AckStatus::Ok,
        },
        P::RequestProtocolVersion { client_version: 6 },
        P::SetClientName("PromitRGB".into()),
        P::SetClientFlags(ClientFlags::SUPPORTS_RGBCONTROLLER | ClientFlags::REQUEST_LOCAL_CLIENT),
        P::SetClientHostname("desk".into()),
        P::GetI2cBusInfo,
        P::GetHidDeviceInfo,
        P::GetUsbDeviceInfo,
        P::GetSerialPorts,
        P::GetUsbSerialPorts,
        P::RequestRescanDevices,
        P::GetProfileList,
        P::SaveProfile("Gaming".into()),
        P::LoadProfile("Gaming".into()),
        P::DeleteProfile("Old".into()),
        P::UploadProfile("{\"a\":1}".into()),
        P::DownloadProfile("Gaming".into()),
        P::GetActiveProfile,
        P::ClearActiveProfile,
        P::GetPluginList,
        P::PluginSpecific {
            plugin: 2,
            packet_type: 9,
            data: vec![1, 2, 3],
        },
        P::GetSettings("Detectors".into()),
        P::GetSettingsSchema("Detectors".into()),
        P::ModifySettings("{}".into()),
        P::SetSettings("{}".into()),
        P::SaveSettings,
        P::ClearLogBuffer,
        P::GetLogBuffer,
        P::GetLogLevel,
        P::SetLogLevel(3),
        P::ResizeZone {
            dev_id: 1,
            zone: 0,
            new_size: 30,
        },
        P::ClearSegments { dev_id: 1, zone: 0 },
        P::AddSegment {
            dev_id: 1,
            zone: 0,
            segment: c.zones[0].segments[0].clone(),
        },
        P::ConfigureZone {
            dev_id: 1,
            zone_idx: 1,
            zone: Box::new(c.zones[1].clone()),
        },
        P::ConfigureDevice {
            dev_id: 1,
            flags: 0x1_0000,
            name: "Renamed".into(),
        },
        P::SetHidden {
            dev_id: 1,
            hidden: true,
        },
        P::UpdateLeds {
            dev_id: 1,
            colors: c.colors.clone(),
        },
        P::UpdateZoneLeds {
            dev_id: 1,
            zone: 0,
            colors: c.colors[..5].to_vec(),
        },
        P::UpdateSingleLed {
            dev_id: 1,
            led: 3,
            color: Color::rgb(1, 2, 3),
        },
        P::SetCustomMode { dev_id: 1 },
        P::UpdateMode {
            dev_id: 1,
            mode_idx: 2,
            mode: mode.clone(),
        },
        P::SaveMode {
            dev_id: 1,
            mode_idx: 2,
            mode: mode.clone(),
        },
        P::UpdateZoneMode {
            dev_id: 1,
            zone: 1,
            mode_idx: 0,
            mode,
        },
        P::SetDeviceSpecificConfiguration {
            dev_id: 1,
            json: "{\"x\":true}".into(),
        },
        P::SetDeviceSpecificZoneConfiguration {
            dev_id: 1,
            zone: 0,
            json: "{}".into(),
        },
    ]
}

fn server_packets() -> Vec<ServerPacket> {
    use ServerPacket as S;
    let c = sample_controller();
    vec![
        S::ControllerCount(vec![]),
        S::ControllerCount(vec![10, 11, 42]),
        S::ControllerData {
            dev_id: 42,
            controller: Box::new(c.clone()),
        },
        S::ControllerData {
            dev_id: 1,
            controller: Box::default(),
        },
        S::ProtocolVersion(6),
        S::Ack {
            dev_id: 3,
            acked: PacketId::RgbControllerUpdateLeds,
            status: AckStatus::ErrorInvalidId,
        },
        S::SetServerName("OpenRGB".into()),
        S::SetServerFlags(ServerFlags::SUPPORTS_RGBCONTROLLER | ServerFlags::LOCAL_CLIENT),
        S::SetServerHostname("desk".into()),
        S::DeviceListUpdated,
        S::DetectionStarted,
        S::DetectionProgress {
            percent: 42,
            text: "Logitech G815".into(),
        },
        S::DetectionComplete,
        S::I2cBusInfo {
            count: 2,
            raw: vec![9; 12],
        },
        S::HidDeviceInfo(vec![HidDeviceInfo {
            vendor_id: 0x046D,
            product_id: 0xC33F,
            release_number: 1,
            usage_page: 0xFF43,
            usage: 0x0602,
            interface_number: 1,
            serial_number: "abc".into(),
            manufacturer: "Logitech".into(),
            product: "G815".into(),
            path: "\\\\?\\hid".into(),
        }]),
        S::UsbDeviceInfo(vec![UsbDeviceInfo {
            vendor_id: 1,
            product_id: 2,
            serial_number: "s".into(),
            manufacturer: "m".into(),
            product: "p".into(),
        }]),
        S::SerialPorts(vec!["COM3".into(), "COM4".into()]),
        S::UsbSerialPorts(vec![UsbSerialPortInfo {
            vendor_id: 1,
            product_id: 2,
            port_path: "COM3".into(),
            usb_path: "usb1".into(),
        }]),
        S::ProfileList(vec!["A".into(), "B".into()]),
        S::DownloadedProfile("{}".into()),
        S::ActiveProfile(String::new()),
        S::ActiveProfileChanged("A".into()),
        S::ProfileLoaded("{}".into()),
        S::ProfileAboutToLoad,
        S::ProfileListUpdated(vec!["A".into()]),
        S::PluginList(vec![Plugin {
            name: "Effects".into(),
            description: "Effects engine".into(),
            version: "1.0".into(),
            index: 0,
            protocol_version: 5,
        }]),
        S::PluginSpecific {
            plugin: 0,
            data: vec![1, 2, 3, 4, 5],
        },
        S::Settings("{}".into()),
        S::SettingsSchema("{}".into()),
        S::LogLevel(2),
        S::LoggedEntry(LogEntry {
            level: 1,
            line: 99,
            timestamp: 12345,
            filename: "main.cpp".into(),
            text: "hello".into(),
        }),
        S::SignalUpdate {
            dev_id: 42,
            reason: UpdateReason::UpdateLeds,
            update: ControllerUpdate::Colors(c.colors.clone()),
        },
        S::SignalUpdate {
            dev_id: 42,
            reason: UpdateReason::UpdateMode,
            update: ControllerUpdate::Description(Box::new(c)),
        },
    ]
}

#[test]
fn client_packets_round_trip() {
    for p in client_packets() {
        let bytes = p.encode();
        let mut dec = FrameDecoder::new();
        dec.push(&bytes);
        let frame = dec.next_frame().unwrap().expect("one whole frame");
        assert_eq!(dec.buffered(), 0);
        let back = ClientPacket::decode(&frame).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        assert_eq!(back, p);
    }
}

#[test]
fn server_packets_round_trip() {
    for p in server_packets() {
        let bytes = p.encode();
        let mut dec = FrameDecoder::new();
        dec.push(&bytes);
        let frame = dec.next_frame().unwrap().expect("one whole frame");
        let back = ServerPacket::decode(&frame).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        assert_eq!(back, p);
    }
}

#[test]
fn every_documented_id_is_covered_by_a_direction() {
    // Each known ID must decode to a typed packet in at least one direction.
    let mut covered = std::collections::HashSet::new();
    for p in client_packets() {
        covered.insert(p.to_frame().header.id);
    }
    for p in server_packets() {
        covered.insert(p.to_frame().header.id);
    }
    let missing: Vec<_> = PacketId::ALL
        .iter()
        .filter(|id| !covered.contains(id))
        .collect();
    assert!(missing.is_empty(), "no typed packet for {missing:?}");
}

#[test]
fn stream_split_byte_by_byte_yields_all_frames() {
    let packets = server_packets();
    let stream: Vec<u8> = packets.iter().flat_map(|p| p.encode()).collect();
    let mut dec = FrameDecoder::new();
    let mut got = Vec::new();
    for b in stream {
        dec.push(&[b]);
        while let Some(f) = dec.next_frame().unwrap() {
            got.push(ServerPacket::decode(&f).unwrap());
        }
    }
    assert_eq!(got, packets);
}

#[cfg(feature = "serde")]
#[test]
fn controller_serde_round_trip() {
    let c = sample_controller();
    let json = serde_json::to_string_pretty(&c).unwrap();
    let back: Controller = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}
