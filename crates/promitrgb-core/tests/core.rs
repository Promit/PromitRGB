use std::time::Duration;

use orgb_proto::{Color, Controller, DeviceType};
use promitrgb_core::backend::{BackendEvent, Command, ConnectionStatus, MockBackend, coalesce};
use promitrgb_core::device::{Device, DeviceKey};
use promitrgb_core::store::DeviceStore;

const FIXTURE: &str = include_str!("../../../fixtures/g815.controllers.json");

fn g815() -> Controller {
    MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1
}

#[test]
fn device_key_is_stable_and_file_safe() {
    let c = g815();
    let k = DeviceKey::from_controller(&c);
    assert_eq!(
        k.location, None,
        "serial present, so location isn't part of the key"
    );
    let stem = k.file_stem();
    assert!(
        stem.starts_with("logitech-g815-rgb-mechanical-gaming-"),
        "{stem}"
    );
    assert!(
        stem.chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    );
    assert_eq!(stem, DeviceKey::from_controller(&c).file_stem());
    let mut other = c.clone();
    other.serial = "different".into();
    assert_ne!(stem, DeviceKey::from_controller(&other).file_stem());
    let mut no_serial = c;
    no_serial.serial.clear();
    let k_no_serial = DeviceKey::from_controller(&no_serial);
    assert!(k_no_serial.location.is_some());
    // Pin exact FNV-1a hashes (matching docs/file-formats.md) so canonical formatting
    // never drifts from existing user files.
    assert_eq!(k.id(), "9d82d94459089eab");
    assert_eq!(
        DeviceKey {
            vendor: "Logitech".into(),
            name: "Logitech G815 RGB Mechanical Gaming Keyboard".into(),
            serial: String::new(),
            location: Some("HID: \\\\?\\hid#vid_046d".into()),
        }
        .id(),
        "754ed878df0d4a52"
    );
}

#[test]
fn direct_mode_is_found() {
    let d = Device::new(0, g815());
    assert_eq!(d.direct_mode(), Some(0));
    assert!(d.is_in_direct_mode());
}

#[test]
fn coalesce_keeps_latest_colours_but_not_across_mode_changes() {
    let red = vec![Color::rgb(255, 0, 0)];
    let blue = vec![Color::rgb(0, 0, 255)];
    let green = vec![Color::rgb(0, 255, 0)];
    let out = coalesce(vec![
        Command::SetColors {
            id: 1,
            colors: red.clone(),
        },
        Command::SetColors {
            id: 2,
            colors: red.clone(),
        },
        Command::SetColors {
            id: 1,
            colors: blue.clone(),
        },
        Command::SetCustomMode { id: 1 },
        Command::SetColors {
            id: 1,
            colors: green.clone(),
        },
        Command::SetColors {
            id: 2,
            colors: blue.clone(),
        },
    ]);
    assert_eq!(
        out,
        vec![
            Command::SetColors {
                id: 1,
                colors: blue
            },
            Command::SetColors {
                id: 2,
                colors: vec![Color::rgb(0, 0, 255)]
            },
            Command::SetCustomMode { id: 1 },
            Command::SetColors {
                id: 1,
                colors: green
            },
        ]
    );
}

#[test]
fn store_tracks_events_and_groups_devices() {
    let mut store = DeviceStore::default();
    let mut mouse = g815();
    mouse.name = "A mouse".into();
    mouse.device_type = DeviceType::Mouse;
    let mut strip = g815();
    strip.name = "Strip".into();
    strip.device_type = DeviceType::LedStrip;
    assert!(store.apply(BackendEvent::Devices(vec![
        Device::new(3, strip),
        Device::new(1, mouse),
        Device::new(0, g815()),
    ])));
    let cats: Vec<_> = store
        .by_category()
        .iter()
        .map(|(c, d)| (*c, d.len()))
        .collect();
    assert_eq!(cats, vec![("Keyboards", 1), ("Mice", 1), ("Lights", 1)]);

    let colors = vec![Color::rgb(1, 2, 3); 117];
    assert!(store.apply(BackendEvent::Colors {
        id: 0,
        colors: colors.clone()
    }));
    assert!(
        !store.apply(BackendEvent::Colors {
            id: 0,
            colors: colors.clone()
        }),
        "no change"
    );
    assert_eq!(store.device(0).unwrap().colors(), &colors[..]);

    store.apply(BackendEvent::Status(ConnectionStatus::Disconnected {
        reason: "gone".into(),
    }));
    assert!(store.devices().is_empty());
}

#[test]
fn mock_backend_applies_and_echoes() {
    let backend = MockBackend::spawn(vec![(0, g815())]);
    let mut store = DeviceStore::default();
    let wait = |pred: &dyn Fn(&DeviceStore) -> bool, store: &mut DeviceStore| {
        for _ in 0..100 {
            if let Some(ev) = backend.recv_timeout(Duration::from_millis(20)) {
                store.apply(ev);
            }
            if pred(store) {
                return;
            }
        }
        panic!("timed out");
    };
    wait(&|s| s.devices().len() == 1, &mut store);
    let red = vec![Color::rgb(255, 0, 0); 117];
    backend.send(Command::SetColors {
        id: 0,
        colors: red.clone(),
    });
    wait(&|s| s.device(0).unwrap().colors() == &red[..], &mut store);
    let static_mode = store.device(0).unwrap().controller.modes[1].clone();
    backend.send(Command::SetMode {
        id: 0,
        mode_idx: 1,
        mode: static_mode,
    });
    wait(
        &|s| s.device(0).unwrap().controller.active_mode == 1,
        &mut store,
    );
    backend.send(Command::SetColors {
        id: 0,
        colors: vec![Color::BLACK; 3],
    });
    wait(&|s| !s.errors.is_empty(), &mut store);
}

#[test]
fn coalesce_keeps_the_last_value_of_a_device_setting() {
    let set = |id, key: &str, v: i64| Command::SetDeviceSetting {
        id,
        key: key.into(),
        value: serde_json::Value::from(v),
    };
    let out = coalesce(vec![
        set(1, "dpi", 1650),
        set(1, "dpi", 1700),
        set(1, "report_rate", 500),
        set(1, "dpi", 1750),
        set(2, "dpi", 800),
        set(1, "report_rate", 250),
    ]);
    assert_eq!(
        out,
        vec![
            set(1, "dpi", 1700),
            set(1, "report_rate", 500),
            set(1, "dpi", 1750),
            set(2, "dpi", 800),
            set(1, "report_rate", 250),
        ]
    );
}

#[test]
fn the_waker_is_called_when_events_arrive() {
    let backend = MockBackend::spawn(vec![(0, g815())]);
    let (tx, rx) = std::sync::mpsc::channel();
    backend.set_waker(move || {
        let _ = tx.send(());
    });
    // Once at once, for anything already queued.
    rx.recv_timeout(Duration::from_secs(1)).unwrap();
    let mut seen = backend.drain();
    while !seen.iter().any(|e| matches!(e, BackendEvent::Devices(_))) {
        rx.recv_timeout(Duration::from_secs(2))
            .expect("woken for each event");
        seen.extend(backend.drain());
    }
    // A command's reply wakes it again.
    while rx.try_recv().is_ok() {}
    backend.send(Command::Refresh);
    rx.recv_timeout(Duration::from_secs(2))
        .expect("woken by the reply");
}
