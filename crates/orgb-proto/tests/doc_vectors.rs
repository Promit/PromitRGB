//! Byte-exact checks built by hand from the SDK doc's tables, plus error handling.

mod common;

use orgb_proto::*;

fn le(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

#[test]
fn header_layout() {
    let f = ClientPacket::RequestProtocolVersion { client_version: 6 }.to_frame();
    let bytes = f.to_bytes();
    assert_eq!(&bytes[0..4], b"ORGB");
    assert_eq!(&bytes[4..8], &le(0)); // dev_id
    assert_eq!(&bytes[8..12], &le(40)); // REQUEST_PROTOCOL_VERSION
    assert_eq!(&bytes[12..16], &le(4)); // size
    assert_eq!(&bytes[16..20], &le(6)); // client version
    assert_eq!(bytes.len(), 20);
}

#[test]
fn controller_count_response_protocol_6() {
    let mut payload = Vec::new();
    payload.extend_from_slice(&le(2));
    payload.extend_from_slice(&le(100));
    payload.extend_from_slice(&le(205));
    let f = Frame::new(0, PacketId::RequestControllerCount, payload);
    assert_eq!(
        ServerPacket::decode(&f).unwrap(),
        ServerPacket::ControllerCount(vec![100, 205])
    );
}

#[test]
fn controller_count_with_short_id_list_is_rejected() {
    let mut payload = Vec::new();
    payload.extend_from_slice(&le(3));
    payload.extend_from_slice(&le(1));
    let f = Frame::new(0, PacketId::RequestControllerCount, payload);
    assert!(ServerPacket::decode(&f).is_err());
}

#[test]
fn color_wire_format_is_0x00bbggrr() {
    let c = Color::rgb(0x11, 0x22, 0x33);
    assert_eq!(c.to_wire(), 0x0033_2211);
    assert_eq!(c.to_wire().to_le_bytes(), [0x11, 0x22, 0x33, 0x00]);
    assert_eq!(Color::from_wire(0xAA33_2211), c, "top byte is ignored");
    assert_eq!(c.to_hex(), "#112233");
    assert_eq!(Color::from_hex("#112233"), Some(c));
    assert_eq!(Color::from_hex("112233"), Some(c));
    assert_eq!(Color::from_hex("#11223"), None);
    assert_eq!(Color::from_hex("#11223g"), None);
}

#[test]
fn update_single_led_layout() {
    let p = ClientPacket::UpdateSingleLed {
        dev_id: 9,
        led: 4,
        color: Color::rgb(1, 2, 3),
    };
    let f = p.to_frame();
    assert_eq!(f.header.dev_id, 9);
    assert_eq!(f.header.id.as_u32(), 1052);
    assert_eq!(f.payload, [4, 0, 0, 0, 1, 2, 3, 0]);
}

#[test]
fn update_leds_layout() {
    let p = ClientPacket::UpdateLeds {
        dev_id: 9,
        colors: vec![Color::rgb(1, 2, 3), Color::rgb(4, 5, 6)],
    };
    let f = p.to_frame();
    // data_size (counts itself: 4 + 2 + 8 = 14), num_colors, colors
    assert_eq!(f.payload, [14, 0, 0, 0, 2, 0, 1, 2, 3, 0, 4, 5, 6, 0]);
}

#[test]
fn data_size_accepts_both_conventions() {
    // Same UpdateLeds body, with data_size counting itself (14) and not (10).
    for size in [14u32, 10] {
        let mut payload = Vec::new();
        payload.extend_from_slice(&le(size));
        payload.extend_from_slice(&[2, 0, 1, 2, 3, 0, 4, 5, 6, 0]);
        let f = Frame::new(9, PacketId::RgbControllerUpdateLeds, payload);
        assert!(ClientPacket::decode(&f).is_ok(), "data_size {size}");
    }
    let mut payload = Vec::new();
    payload.extend_from_slice(&le(99));
    payload.extend_from_slice(&[2, 0, 1, 2, 3, 0, 4, 5, 6, 0]);
    let f = Frame::new(9, PacketId::RgbControllerUpdateLeds, payload);
    assert!(ClientPacket::decode(&f).is_err());
}

#[test]
fn strings_count_their_nul() {
    let f = ClientPacket::SetClientName("abc".into()).to_frame();
    assert_eq!(f.payload, b"abc\0");
    // Strings inside blocks: u16 length including NUL.
    let mut w = wire::Writer::new();
    w.string16("abc");
    assert_eq!(w.into_bytes(), [4, 0, b'a', b'b', b'c', 0]);
}

#[test]
fn device_data_starts_as_documented() {
    let c = common::sample_controller();
    let f = ServerPacket::ControllerData {
        dev_id: 1,
        controller: Box::new(c.clone()),
    }
    .to_frame();
    let p = &f.payload;
    let data_size = u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as usize;
    assert_eq!(data_size, p.len());
    assert_eq!(&p[4..8], &le(5)); // type: keyboard
    let name_len = u16::from_le_bytes([p[8], p[9]]) as usize;
    assert_eq!(name_len, c.name.len() + 1);
    assert_eq!(&p[10..10 + name_len], b"Test Keyboard\0");
    // vendor follows the name in protocol 1+
    let v = 10 + name_len;
    let vendor_len = u16::from_le_bytes([p[v], p[v + 1]]) as usize;
    assert_eq!(&p[v + 2..v + 2 + vendor_len], b"Example\0");
}

#[test]
fn matrix_map_length_counts_height_and_width() {
    let c = common::sample_controller();
    let mut w = wire::Writer::new();
    c.zones[0].write(&mut w);
    let b = w.into_bytes();
    // name (2 + 9), type 4, min/max/count 12 -> matrix length at 27
    let at = 2 + "Keyboard".len() + 1 + 4 + 12;
    let len = u16::from_le_bytes([b[at], b[at + 1]]);
    assert_eq!(len, 8 + 4 * 6);
}

#[test]
fn matrix_map_lookup() {
    let m = MatrixMap {
        height: 2,
        width: 3,
        cells: vec![0, 1, MatrixMap::EMPTY, 2, 3, 4],
    };
    assert_eq!(m.get(1, 0), Some(1));
    assert_eq!(m.get(2, 0), None);
    assert_eq!(m.get(2, 1), Some(4));
    assert_eq!(m.get(3, 0), None);
}

#[test]
fn bad_magic_is_an_error() {
    let mut bytes = ClientPacket::RequestControllerCount.encode();
    bytes[0] = b'X';
    let mut d = FrameDecoder::new();
    d.push(&bytes);
    assert!(matches!(d.next_frame(), Err(Error::BadMagic(_))));
}

#[test]
fn oversized_payload_is_refused_before_buffering() {
    let mut d = FrameDecoder::with_max_payload(10);
    let h = Header {
        dev_id: 0,
        id: PacketId::RequestControllerData,
        size: 11,
    };
    d.push(&h.encode());
    assert!(matches!(d.next_frame(), Err(Error::TooLarge { .. })));
}

#[test]
fn truncated_controller_is_an_error_not_a_panic() {
    let full = ServerPacket::ControllerData {
        dev_id: 1,
        controller: Box::new(common::sample_controller()),
    }
    .to_frame();
    for cut in 0..full.payload.len() {
        let mut payload = full.payload[..cut].to_vec();
        if cut >= 4 {
            // keep data_size consistent so we exercise the body parser
            let n = cut as u32;
            payload[0..4].copy_from_slice(&n.to_le_bytes());
        }
        let f = Frame::new(1, PacketId::RequestControllerData, payload);
        assert!(ServerPacket::decode(&f).is_err(), "cut at {cut}");
    }
}

#[test]
fn unknown_ids_are_kept() {
    let f = Frame::new(3, PacketId::from_u32(9999), vec![1, 2, 3]);
    assert_eq!(
        ServerPacket::decode(&f).unwrap(),
        ServerPacket::Unknown(f.clone())
    );
    assert_eq!(
        ClientPacket::decode(&f).unwrap(),
        ClientPacket::Unknown(f.clone())
    );
    assert_eq!(ServerPacket::Unknown(f.clone()).to_frame(), f);
}

#[test]
fn unknown_enum_values_round_trip() {
    let mut c = common::sample_controller();
    c.device_type = DeviceType::from_wire(77);
    c.zones[0].kind = ZoneType::from_wire(42);
    c.modes[0].flags = ModeFlags::from_bits_retain(1 << 30);
    let f = ServerPacket::ControllerData {
        dev_id: 1,
        controller: Box::new(c.clone()),
    }
    .to_frame();
    match ServerPacket::decode(&f).unwrap() {
        ServerPacket::ControllerData { controller, .. } => {
            assert_eq!(controller.device_type, DeviceType::Other(77));
            assert_eq!(*controller, c);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn zone_start_indices_and_mode_lookup() {
    let c = common::sample_controller();
    assert_eq!(c.zone_start_indices(), vec![0, 5]);
    assert_eq!(c.find_mode("direct"), Some(0));
    assert_eq!(c.find_mode("nope"), None);
    assert_eq!(c.zones[1].shown_name(), "G Logo");
    assert_eq!(c.shown_name(), "Test Keyboard");
}

#[test]
fn resize_zone_keeps_led_display_names_aligned() {
    let mut c = common::sample_controller();
    c.zones[0].flags |= ZoneFlags::MANUALLY_CONFIGURABLE_SIZE;
    c.zones[0].leds_min = 2;
    c.zones[0].leds_max = 10;
    c.led_display_names = (0..c.leds.len()).map(|i| format!("Display {i}")).collect();
    assert!(c.resize_zone(0, 7));
    assert_eq!(c.leds.len(), 8);
    assert_eq!(c.colors.len(), 8);
    assert_eq!(c.led_display_names.len(), 8);
    assert_eq!(c.led_display_names[7], "Display 5", "zone 1 shifted up");
    assert!(c.resize_zone(0, 3));
    assert_eq!(c.leds.len(), 4);
    assert_eq!(c.colors.len(), 4);
    assert_eq!(c.led_display_names.len(), 4);
    assert_eq!(c.led_display_names[3], "Display 5", "zone 1 shifted down");
}
