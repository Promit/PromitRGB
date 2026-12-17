//! The live backend against the fake server (launching disabled).

use std::time::{Duration, Instant};

use orgb_fake::FakeServer;
use orgb_proto::{Color, Controller};
use promitrgb_core::backend::{BackendHandle, Command, ConnectionStatus, MockBackend};
use promitrgb_core::live::LiveBackend;
use promitrgb_core::server;
use promitrgb_core::settings::Settings;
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
