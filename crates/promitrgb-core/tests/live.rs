//! The live backend against the fake server (launching disabled).

use std::time::{Duration, Instant};

use orgb_fake::{FakeConfig, FakeServer};
use orgb_proto::{Color, Controller, ServerFlags};
use promitrgb_core::backend::{
    BackendEvent, BackendHandle, Command, ConnectionStatus, Driver, MockBackend, PauseError,
};
use promitrgb_core::device::DeviceKey;
use promitrgb_core::live::LiveBackend;
use promitrgb_core::server;
use promitrgb_core::settings::{PausedDevice, Settings};
use promitrgb_core::store::DeviceStore;

const FIXTURE: &str = include_str!("../../../fixtures/g815.controllers.json");

fn g815() -> Controller {
    MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1
}

fn settings_for(addr: std::net::SocketAddr) -> Settings {
    Settings {
        server_address: addr.to_string(),
        launch_server: false,
        ..Settings::default()
    }
}

fn wait(
    backend: &BackendHandle,
    store: &mut DeviceStore,
    what: &str,
    pred: impl Fn(&DeviceStore) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Some(ev) = backend.recv_timeout(Duration::from_millis(20)) {
            store.apply(ev);
        }
        if pred(store) {
            return;
        }
    }
    panic!("timed out waiting for {what}; status {:?}", store.status);
}

#[test]
fn connects_lists_writes_and_follows_changes() {
    let server = FakeServer::start(vec![g815()]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    assert!(matches!(store.status, ConnectionStatus::Connected { .. }));

    let red = vec![Color::rgb(255, 0, 0); 117];
    backend.send(Command::SetColors {
        id: 1,
        colors: red.clone(),
    });
    wait(&backend, &mut store, "colour echo", |s| {
        s.device(1).unwrap().colors() == &red[..]
    });
    assert_eq!(server.controller(1).unwrap().colors, red);

    let static_mode = store.device(1).unwrap().controller.modes[1].clone();
    backend.send(Command::SetMode {
        id: 1,
        mode_idx: 1,
        mode: static_mode,
    });
    wait(&backend, &mut store, "mode change", |s| {
        s.device(1).unwrap().controller.active_mode == 1
    });

    // The server's device list changes (hotplug).
    server.set_controllers(vec![(1, g815()), (2, g815())]);
    wait(&backend, &mut store, "new list", |s| s.devices().len() == 2);
    assert!(server.with_state(|s| s.saved_modes.is_empty()));
}

#[test]
fn bursts_of_colour_writes_are_coalesced() {
    let server = FakeServer::start(vec![g815()]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    for i in 0..200u32 {
        let c = Color::rgb((i % 256) as u8, 0, 0);
        backend.send(Command::SetColors {
            id: 1,
            colors: vec![c; 117],
        });
    }
    let last = vec![Color::rgb(199, 0, 0); 117];
    wait(&backend, &mut store, "last colour", |s| {
        s.device(1).unwrap().colors() == &last[..]
    });
    let writes = server.with_state(|s| {
        s.received
            .iter()
            .filter(|p| matches!(p, orgb_proto::ClientPacket::UpdateLeds { .. }))
            .count()
    });
    assert!(writes < 200, "{writes} writes for 200 updates");
}

#[test]
fn reports_no_server_then_reconnects_when_one_appears() {
    // Find a free port, leave it closed.
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let backend = LiveBackend::spawn(settings_for(addr));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "disconnected", |s| {
        matches!(s.status, ConnectionStatus::Disconnected { .. })
    });
    let ConnectionStatus::Disconnected { reason } = &store.status else {
        unreachable!()
    };
    assert!(reason.contains("No OpenRGB server"), "{reason}");
}

#[test]
fn server_drop_is_noticed() {
    let server = FakeServer::start(vec![g815()]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    drop(server);
    wait(&backend, &mut store, "disconnect", |s| {
        matches!(s.status, ConnectionStatus::Disconnected { .. }) && s.devices().is_empty()
    });
}

#[test]
fn server_args_bind_the_given_address() {
    let args = server::server_args(
        "127.0.0.1:6742".parse().unwrap(),
        &["--config".into(), "x".into()],
    );
    assert_eq!(
        args,
        [
            "--server",
            "--server-host",
            "127.0.0.1",
            "--server-port",
            "6742",
            "--config",
            "x"
        ]
    );
}

// ---- pausing devices ----

/// A fake server with settings access; `honours` says whether it drops excluded
/// devices on a rescan (PromitRGB's OpenRGB build) or ignores the list (stock OpenRGB).
fn settings_server(honours: bool) -> FakeServer {
    FakeServer::start_with(
        vec![g815()],
        FakeConfig {
            server_flags: ServerFlags::SUPPORTS_RGBCONTROLLER
                | ServerFlags::SUPPORTS_SETTINGSMANAGER
                | ServerFlags::LOCAL_CLIENT,
            honour_exclusions: honours,
            ..FakeConfig::default()
        },
    )
}

/// Applies events to `store` until `pick` returns something.
fn wait_for<T>(
    backend: &BackendHandle,
    store: &mut DeviceStore,
    what: &str,
    pick: impl Fn(&BackendEvent) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(ev) = backend.recv_timeout(Duration::from_millis(20)) {
            if let Some(t) = pick(&ev) {
                store.apply(ev);
                return t;
            }
            store.apply(ev);
        }
    }
    panic!("timed out waiting for {what}");
}

fn paused(ev: &BackendEvent) -> Option<Result<(), PauseError>> {
    match ev {
        BackendEvent::Paused { result, .. } => Some(result.clone()),
        _ => None,
    }
}

fn resumed(ev: &BackendEvent) -> Option<Result<(), PauseError>> {
    match ev {
        BackendEvent::Resumed { result, .. } => Some(result.clone()),
        _ => None,
    }
}

#[test]
fn pause_releases_the_device_and_resume_brings_it_back() {
    let server = settings_server(true);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    let key = store.devices()[0].key.clone();

    backend.send(Command::Pause(key.clone()));
    let result = wait_for(&backend, &mut store, "pause result", paused);
    assert_eq!(result, Ok(()));
    assert!(store.devices().is_empty());
    let excluded = server.with_state(|s| s.excluded_devices.clone());
    assert_eq!(excluded, vec![key.exclusion_entry().unwrap()]);
    // Not started by PromitRGB: its settings aren't saved.
    assert_eq!(server.with_state(|s| s.settings_saves), 0);

    backend.send(Command::Resume(key));
    assert_eq!(
        wait_for(&backend, &mut store, "resume result", resumed),
        Ok(())
    );
    assert_eq!(store.devices().len(), 1);
    assert!(server.with_state(|s| s.excluded_devices.is_empty()));
}

#[test]
fn a_server_that_ignores_the_list_cant_pause() {
    let server = settings_server(false);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    let key = store.devices()[0].key.clone();

    backend.send(Command::Pause(key));
    let err = wait_for(&backend, &mut store, "pause result", paused).unwrap_err();
    assert!(err.unsupported, "{err:?}");
    // The list is put back as it was.
    assert!(server.with_state(|s| s.excluded_devices.is_empty()));
    assert_eq!(store.devices().len(), 1);
}

#[test]
fn a_server_without_settings_access_cant_pause() {
    let server = FakeServer::start(vec![g815()]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    let key = store.devices()[0].key.clone();

    backend.send(Command::Pause(key));
    let err = wait_for(&backend, &mut store, "pause result", paused).unwrap_err();
    assert!(err.unsupported, "{err:?}");
    assert!(server.with_state(|s| s.excluded_devices.is_empty()));
}

#[test]
fn paused_devices_are_restored_on_connect() {
    let server = settings_server(true);
    let key = DeviceKey::from_controller(&g815());
    let settings = Settings {
        paused_devices: vec![PausedDevice {
            key: key.clone(),
            device_type: g815().device_type,
        }],
        ..settings_for(server.addr())
    };
    let backend = LiveBackend::spawn(settings);
    let mut store = DeviceStore::default();
    wait(
        &backend,
        &mut store,
        "the list without the paused device",
        // The server gets the list and rescans; then the device is gone.
        |s| {
            !server.with_state(|st| st.excluded.is_empty())
                && matches!(s.status, ConnectionStatus::Connected { .. })
                && s.devices().is_empty()
        },
    );
    assert_eq!(
        server.with_state(|s| s.excluded_devices.clone()),
        vec![key.exclusion_entry().unwrap()]
    );
}

#[test]
fn paused_devices_on_a_server_that_cant_pause_are_reported() {
    let server = settings_server(false);
    let settings = Settings {
        paused_devices: vec![PausedDevice {
            key: DeviceKey::from_controller(&g815()),
            device_type: g815().device_type,
        }],
        ..settings_for(server.addr())
    };
    let backend = LiveBackend::spawn(settings);
    let mut store = DeviceStore::default();
    let err = wait_for(&backend, &mut store, "pause unavailable", |ev| match ev {
        BackendEvent::PauseUnavailable(e) => Some(e.clone()),
        _ => None,
    });
    assert!(err.unsupported);
}

fn drivers(ev: &BackendEvent) -> Option<Result<Vec<Driver>, String>> {
    match ev {
        BackendEvent::Drivers(r) => Some(r.clone()),
        _ => None,
    }
}

#[test]
fn drivers_are_listed_and_changed_with_a_rescan() {
    let server = settings_server(true);
    server.with_state(|s| {
        s.detectors.insert("Logitech G815".into(), true.into());
        s.detectors.insert("ASUS Aura".into(), false.into());
    });
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);

    backend.send(Command::GetDrivers);
    let list = wait_for(&backend, &mut store, "drivers", drivers).unwrap();
    assert_eq!(
        list,
        vec![
            Driver {
                name: "ASUS Aura".into(),
                enabled: false
            },
            Driver {
                name: "Logitech G815".into(),
                enabled: true
            },
        ]
    );

    backend.send(Command::SetDrivers(vec![("ASUS Aura".into(), true)]));
    let list = wait_for(&backend, &mut store, "drivers after change", drivers).unwrap();
    assert!(list.iter().all(|d| d.enabled));
    // Only the change is sent, saved, and a rescan follows.
    server.with_state(|s| {
        assert_eq!(s.detectors.len(), 2);
        assert_eq!(s.settings_saves, 1);
        assert!(
            s.received
                .iter()
                .any(|p| matches!(p, orgb_proto::ClientPacket::RequestRescanDevices))
        );
    });
}

#[test]
fn drivers_need_settings_access() {
    let server = FakeServer::start(vec![g815()]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    backend.send(Command::GetDrivers);
    let err = wait_for(&backend, &mut store, "drivers", drivers).unwrap_err();
    assert!(err.contains("doesn't share its settings"), "{err}");
    // Changing them is refused the same way, without touching the server.
    backend.send(Command::SetDrivers(vec![("X".into(), true)]));
    assert!(wait_for(&backend, &mut store, "drivers", drivers).is_err());
    assert_eq!(server.with_state(|s| s.settings_saves), 0);
}

#[test]
fn a_resizable_zone_is_resized_and_the_device_reread() {
    let board: Controller = MockBackend::parse_devices(include_str!(
        "../../../fixtures/asrock-x670e.controllers.json"
    ))
    .unwrap()
    .remove(0)
    .1;
    let header = board
        .zones
        .iter()
        .position(|z| z.name == "Addressable Header 1")
        .unwrap();
    let before = board.leds.len();
    let server = FakeServer::start(vec![board]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    let id = store.devices()[0].id;

    backend.send(Command::ResizeZone {
        id,
        zone: header as u32,
        size: 12,
    });
    wait(&backend, &mut store, "resized", |s| {
        s.devices()[0].controller.zones[header].leds_count == 12
    });
    let c = &store.devices()[0].controller;
    assert_eq!(c.leds.len(), before - 80 + 12);
    assert_eq!(c.colors.len(), c.leds.len());
    server.with_state(|s| assert_eq!(s.resized_zones, vec![(id, header as i32, 12)]));
}

#[test]
fn save_to_device_writes_the_colours_shown_then_saves() {
    let evga = MockBackend::parse_devices(include_str!(
        "../../../fixtures/evga-ampere-gpu.controllers.json"
    ))
    .unwrap()
    .remove(0)
    .1;
    let leds = evga.leds.len();
    let server = FakeServer::start(vec![evga]);
    let backend = LiveBackend::spawn(settings_for(server.addr()));
    let mut store = DeviceStore::default();
    wait(&backend, &mut store, "devices", |s| s.devices().len() == 1);
    let (idx, mode) = {
        let c = &store.device(1).unwrap().controller;
        let i = c
            .modes
            .iter()
            .position(|m| m.name == "Direct")
            .expect("Direct");
        (i, c.modes[i].clone())
    };
    // What the app sends for Save to device in a per-LED mode: the colours, then the save.
    let blue = vec![Color::rgb(0, 0, 255); leds];
    backend.send(Command::SetColors {
        id: 1,
        colors: blue.clone(),
    });
    backend.send(Command::SaveMode {
        id: 1,
        mode_idx: idx as u32,
        mode,
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.with_state(|s| s.saved_modes.is_empty()) {
        assert!(Instant::now() < deadline, "no save arrived");
        std::thread::sleep(Duration::from_millis(20));
    }
    server.with_state(|s| {
        assert_eq!(s.saved_modes, vec![(1, idx as i32)]);
        // The colours reached the device before the save.
        let colours = s
            .received
            .iter()
            .position(|p| matches!(p, orgb_proto::ClientPacket::UpdateLeds { .. }))
            .expect("colours sent");
        let save = s
            .received
            .iter()
            .position(|p| matches!(p, orgb_proto::ClientPacket::SaveMode { .. }))
            .unwrap();
        assert!(colours < save);
    });
    assert_eq!(server.controller(1).unwrap().colors, blue);
}
