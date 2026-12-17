//! Sample data shared by the tests.

#![allow(dead_code)]

use orgb_proto::*;

pub fn sample_mode(name: &str, flags: ModeFlags, color_mode: ColorMode) -> Mode {
    Mode {
        name: name.into(),
        flags,
        speed_min: 1000,
        speed_max: 20000,
        brightness_min: 0,
        brightness_max: 100,
        colors_min: 1,
        colors_max: 2,
        speed: 5000,
        brightness: 100,
        direction: Direction::Right,
        color_mode,
        colors: vec![Color::rgb(0x11, 0x22, 0x33), Color::rgb(0xFF, 0x00, 0x80)],
    }
}

/// A small keyboard-like controller exercising every field: two device modes, a matrix
/// zone with a segment that has its own map, a linear zone with per-zone modes, LED
/// display names and a configuration string.
pub fn sample_controller() -> Controller {
    let matrix = MatrixMap {
        height: 2,
        width: 3,
        cells: vec![0, 1, MatrixMap::EMPTY, 2, 3, 4],
    };
    let keys = Zone {
        name: "Keyboard".into(),
        kind: ZoneType::Matrix,
        leds_min: 5,
        leds_max: 5,
        leds_count: 5,
        matrix_map: Some(matrix.clone()),
        segments: vec![Segment {
            name: "Left half".into(),
            kind: ZoneType::Matrix,
            start_idx: 0,
            leds_count: 2,
            matrix_map: Some(MatrixMap {
                height: 1,
                width: 2,
                cells: vec![0, 1],
            }),
            flags: SegmentFlags::GROUP_START,
        }],
        flags: ZoneFlags::empty(),
        active_mode: -1,
        modes: vec![],
        display_name: String::new(),
    };
    let logo = Zone {
        name: "Logo".into(),
        kind: ZoneType::Single,
        leds_min: 1,
        leds_max: 1,
        leds_count: 1,
        matrix_map: None,
        segments: vec![],
        flags: ZoneFlags::MANUALLY_CONFIGURABLE_NAME | ZoneFlags::MANUALLY_CONFIGURED_NAME,
        active_mode: 0,
        modes: vec![sample_mode(
            "Breathing",
            ModeFlags::HAS_SPEED,
            ColorMode::ModeSpecific,
        )],
        display_name: "G Logo".into(),
    };
    Controller {
        device_type: DeviceType::Keyboard,
        name: "Test Keyboard".into(),
        vendor: "Example".into(),
        description: "A keyboard for tests".into(),
        version: "1.2.3".into(),
        serial: "SN0001".into(),
        location: "HID: \\\\?\\hid#vid_046d".into(),
        active_mode: 1,
        modes: vec![
            sample_mode("Direct", ModeFlags::HAS_PER_LED_COLOR, ColorMode::PerLed),
            sample_mode(
                "Wave",
                ModeFlags::HAS_SPEED | ModeFlags::HAS_DIRECTION_LR | ModeFlags::HAS_BRIGHTNESS,
                ColorMode::None,
            ),
        ],
        zones: vec![keys, logo],
        leds: ["Key: Q", "Key: W", "Key: A", "Key: S", "Key: D", "Logo"]
            .iter()
            .map(|n| Led { name: (*n).into() })
            .collect(),
        colors: (0..6).map(|i| Color::rgb(i * 10, i * 20, i * 30)).collect(),
        led_display_names: vec![String::new(); 6],
        flags: ControllerFlags::LOCAL | ControllerFlags::MANUALLY_CONFIGURABLE_NAME,
        display_name: String::new(),
        configuration: "{\"layout\":\"ANSI\"}".into(),
    }
}
