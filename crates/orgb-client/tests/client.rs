//! The client against the fake server, and the recorded G815 captures replayed.

use std::collections::VecDeque;
use std::time::Duration;

use orgb_client::{Client, ConnectOptions, Error, Event, wait_for_event};
use orgb_fake::capture::{Capture, Direction};
use orgb_fake::{FakeConfig, FakeServer};
use orgb_proto::*;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

fn g815() -> Controller {
    let json = std::fs::read_to_string(format!("{FIXTURES}/g815.controllers.json")).unwrap();
    let list: Vec<(u32, Controller)> = serde_json_from(&json);
    list.into_iter().next().unwrap().1
}

// orgb-proto's serde feature is on in the workspace build (the dump tool enables it).
fn serde_json_from<T: serde::de::DeserializeOwned>(s: &str) -> T {
    serde_json::from_str(s).unwrap()
}

fn opts() -> ConnectOptions {
    ConnectOptions {
        request_timeout: Duration::from_millis(500),
        ..ConnectOptions::default()
    }
}

#[test]
fn handshake_and_device_list() {
    let server = FakeServer::start(vec![g815()]);
    let client = Client::connect(server.addr(), opts()).unwrap();
    let events = client.take_events().unwrap();
    assert_eq!(client.protocol(), 6);
    let ids = client.controller_ids().unwrap();
    assert_eq!(ids, vec![1]);
    let c = client.controller(1).unwrap();
    assert_eq!(c.name, "Logitech G815 RGB Mechanical Gaming Keyboard");
    assert_eq!(c.leds.len(), 117);
    // The server announced itself.
    let mut skipped = VecDeque::new();
    wait_for_event(&events, Duration::from_secs(1), &mut skipped, |e| {
        matches!(e, Event::ServerFlags(_))
    })
    .expect("server flags");
    let info = client.server_info();
    assert_eq!(info.name.as_deref(), Some("Fake OpenRGB"));
    assert_eq!(info.protocol, 6);
    // Handshake order seen by the server.
    let got = server.received();
    assert!(matches!(
        got[0],
        ClientPacket::RequestProtocolVersion { client_version: 6 }
    ));
    assert!(matches!(got[1], ClientPacket::SetClientName(ref n) if n == "PromitRGB"));
    assert!(matches!(got[2], ClientPacket::SetClientFlags(_)));
}

#[test]
fn old_server_is_refused() {
    let server = FakeServer::start_with(
        vec![],
        FakeConfig {
            protocol: Some(5),
            ..FakeConfig::default()
        },
    );
    match Client::connect(server.addr(), opts()) {
        Err(Error::UnsupportedServer(5)) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn silent_server_is_protocol_zero() {
    let server = FakeServer::start_with(
        vec![],
        FakeConfig {
            protocol: None,
            ack_all: false,
            ..FakeConfig::default()
        },
    );
    match Client::connect(server.addr(), opts()) {
        Err(Error::NoVersionResponse) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn unknown_controller_is_no_response_not_a_timeout() {
    let server = FakeServer::start(vec![g815()]);
    let client = Client::connect(server.addr(), opts()).unwrap();
    let _events = client.take_events().unwrap();
    let start = std::time::Instant::now();
    match client.controller(0xDEAD) {
        Err(Error::NoResponse(PacketId::RequestControllerData)) => {}
        other => panic!("{other:?}"),
    }
    assert!(
        start.elapsed() < Duration::from_millis(400),
        "answered by the ACK, not the timeout"
    );
}

#[test]
fn writes_reach_the_server_and_echo_back() {
    let server = FakeServer::start(vec![g815()]);
    let client = Client::connect(server.addr(), opts()).unwrap();
    let events = client.take_events().unwrap();
    let red = vec![Color::rgb(255, 0, 0); 117];
    client.update_leds(1, &red).unwrap();
    let mut skipped = VecDeque::new();
    let ev = wait_for_event(&events, Duration::from_secs(1), &mut skipped, |e| {
        matches!(e, Event::ControllerUpdated { .. })
    })
    .expect("update echoed");
    match ev {
        Event::ControllerUpdated {
            dev_id: 1,
            reason: UpdateReason::UpdateLeds,
            update: ControllerUpdate::Colors(c),
        } => assert_eq!(c, red),
        other => panic!("{other:?}"),
    }
    assert_eq!(server.controller(1).unwrap().colors, red);

    client
        .update_single_led(1, 5, Color::rgb(0, 0, 255))
        .unwrap();
    client
        .update_zone_leds(1, 0, &vec![Color::rgb(0, 255, 0); 117])
        .unwrap();
    let static_mode = server.controller(1).unwrap().modes[1].clone();
    client.update_mode(1, 1, &static_mode).unwrap();
    // Wait for the mode echo, then check the server's copy.
    wait_for_event(&events, Duration::from_secs(1), &mut skipped, |e| {
        matches!(
            e,
            Event::ControllerUpdated {
                reason: UpdateReason::UpdateMode,
                ..
            }
        )
    })
    .expect("mode echo");
    let c = server.controller(1).unwrap();
    assert_eq!(c.active_mode, 1);
    assert_eq!(c.colors[5], Color::rgb(0, 255, 0));
    assert!(
        server.with_state(|s| s.saved_modes.is_empty()),
        "nothing saved to flash"
    );
}

#[test]
fn device_list_changes_are_events() {
    let server = FakeServer::start(vec![g815()]);
    let client = Client::connect(server.addr(), opts()).unwrap();
    let events = client.take_events().unwrap();
    // wait until the server has registered the client
    for _ in 0..100 {
        if server.client_count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    server.set_controllers(vec![(1, g815()), (7, g815())]);
    let mut skipped = VecDeque::new();
    wait_for_event(&events, Duration::from_secs(1), &mut skipped, |e| {
        *e == Event::DeviceListUpdated
    })
    .expect("list update");
    assert_eq!(client.controller_ids().unwrap(), vec![1, 7]);
}

#[test]
fn disconnect_is_reported_and_requests_fail() {
    let server = FakeServer::start(vec![g815()]);
    let client = Client::connect(server.addr(), opts()).unwrap();
    let events = client.take_events().unwrap();
    drop(server);
    let mut skipped = VecDeque::new();
    wait_for_event(&events, Duration::from_secs(2), &mut skipped, |e| {
        matches!(e, Event::Disconnected(_))
    })
    .expect("disconnect event");
    assert!(!client.is_connected());
    assert!(matches!(client.controller_ids(), Err(Error::Disconnected)));
}

#[test]
fn concurrent_requests_are_serialised() {
    let server = FakeServer::start(vec![g815(), g815(), g815()]);
    let client = std::sync::Arc::new(Client::connect(server.addr(), opts()).unwrap());
    let handles: Vec<_> = (1..=3)
        .map(|id| {
            let c = client.clone();
            std::thread::spawn(move || {
                for _ in 0..20 {
                    let ctl = c.controller(id).unwrap();
                    assert_eq!(ctl.leds.len(), 117);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

/// An answered request's ACK that arrives after the next request has started belongs
/// to the answered one: the next request still gets its own response.
#[test]
fn late_ack_is_not_the_next_requests_answer() {
    let config = FakeConfig {
        ack_delay: Some(Duration::from_millis(30)),
        ..FakeConfig::default()
    };
    let server = FakeServer::start_with(vec![g815()], config);
    let client = Client::connect(server.addr(), opts()).unwrap();
    for _ in 0..5 {
        let ctl = client.controller(1).unwrap();
        assert_eq!(ctl.leds.len(), 117);
    }
}

// ---- replays of real captures -------------------------------------------------------

fn load_capture(name: &str) -> Capture {
    Capture::load(&std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap()).unwrap()
}

#[test]
fn real_captures_decode_completely() {
    for name in [
        "g815-read-only.capture.json",
        "g815-probe-writes.capture.json",
    ] {
        let cap = load_capture(name);
        assert!(!cap.frames.is_empty());
        for f in &cap.frames {
            let frame = f.to_frame();
            match f.dir {
                Direction::ServerToClient => {
                    let p = ServerPacket::decode(&frame).unwrap_or_else(|e| panic!("{name}: {e}"));
                    assert!(
                        !matches!(p, ServerPacket::Unknown(_)),
                        "{name}: unknown {:?}",
                        frame.header
                    );
                    // Re-encoding gives the same bytes: our encoder matches the server's.
                    assert_eq!(p.to_frame(), frame, "{name}: re-encode differs");
                }
                Direction::ClientToServer => {
                    ClientPacket::decode(&frame).unwrap();
                }
            }
        }
    }
}

#[test]
fn fake_server_answers_like_the_real_one() {
    // Replay the client side of the read-only capture against the fake server and check
    // that it answers with the same sequence of packet IDs.
    let cap = load_capture("g815-read-only.capture.json");
    let real: Vec<PacketId> = cap
        .frames
        .iter()
        .filter(|f| f.dir == Direction::ServerToClient)
        .map(|f| PacketId::from_u32(f.id))
        .collect();

    let mut ctl = g815();
    ctl.colors = vec![Color::BLACK; 117];
    let server = FakeServer::start_with_state(
        orgb_fake::State {
            controllers: vec![(0, ctl)],
            ..Default::default()
        },
        FakeConfig::default(),
    );
    let mut stream = std::net::TcpStream::connect(server.addr()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut dec = FrameDecoder::new();
    let mut got = Vec::new();
    use std::io::{Read, Write};
    let mut buf = [0u8; 65536];
    for f in cap
        .frames
        .iter()
        .filter(|f| f.dir == Direction::ClientToServer)
    {
        stream.write_all(&f.to_frame().to_bytes()).unwrap();
        loop {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => dec.push(&buf[..n]),
                Err(_) => break,
            }
            while let Some(fr) = dec.next_frame().unwrap() {
                got.push(fr.header.id);
            }
        }
    }
    assert_eq!(got, real);
}
