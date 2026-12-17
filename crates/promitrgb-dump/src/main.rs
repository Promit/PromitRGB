//! `promitrgb-dump`: talks to an OpenRGB SDK server at the byte level and records what
//! happens, to settle protocol questions and produce test fixtures.
//!
//! ```text
//! promitrgb-dump [--addr 127.0.0.1:6742] [--out DIR] [--only NAME] [--probe-writes]
//! promitrgb-dump proxy [--listen 127.0.0.1:6743] [--addr 127.0.0.1:6742] [--out DIR]
//! ```
//!
//! The default mode connects, performs the handshake step by step, reads every
//! controller, and writes `capture.json` (all frames) and `controllers.json` (decoded
//! descriptions) to `--out`. `--probe-writes` also re-sends the controller's current
//! colours (no visible change) to see how the server acknowledges writes; it only
//! writes to controllers whose name contains `--only` (required with `--probe-writes`).
//!
//! `proxy` sits between another client and the server and records their conversation.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orgb_fake::capture::{Capture, CapturedFrame, Direction};
use orgb_proto::wire::{DataSize, Reader, read_data_size};
use orgb_proto::{
    ClientFlags, ClientPacket, Controller, Frame, FrameDecoder, PROTOCOL_VERSION, PacketId,
    ServerPacket,
};

struct Args {
    proxy: bool,
    addr: String,
    listen: String,
    out: PathBuf,
    only: Option<String>,
    probe_writes: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        proxy: false,
        addr: "127.0.0.1:6742".into(),
        listen: "127.0.0.1:6743".into(),
        out: PathBuf::from("dump-out"),
        only: None,
        probe_writes: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "proxy" => a.proxy = true,
            "--addr" => a.addr = val()?,
            "--listen" => a.listen = val()?,
            "--out" => a.out = PathBuf::from(val()?),
            "--only" => a.only = Some(val()?),
            "--probe-writes" => a.probe_writes = true,
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("main.rs")
                        .lines()
                        .take(16)
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if a.probe_writes && a.only.is_none() {
        return Err("--probe-writes needs --only NAME to pick the device to write to".into());
    }
    Ok(a)
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    std::fs::create_dir_all(&args.out).expect("create output directory");
    let result = if args.proxy {
        proxy(&args)
    } else {
        session(&args)
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// Describes a frame in one line for the log and the capture's `note`.
fn describe(dir: Direction, f: &Frame) -> String {
    let decoded = match dir {
        Direction::ClientToServer => ClientPacket::decode(f).map(|p| summarize_client(&p)),
        Direction::ServerToClient => ServerPacket::decode(f).map(|p| summarize_server(&p)),
    };
    let size_note =
        if dir == Direction::ServerToClient || f.header.id != PacketId::RequestControllerData {
            data_size_note(f)
        } else {
            String::new()
        };
    match decoded {
        Ok(s) => format!("{s}{size_note}"),
        Err(e) => format!("UNDECODABLE {:?}: {e}", f.header.id),
    }
}

fn summarize_client(p: &ClientPacket) -> String {
    match p {
        ClientPacket::UpdateLeds { dev_id, colors } => {
            format!("UpdateLeds dev {dev_id}, {} colours", colors.len())
        }
        other => {
            let s = format!("{other:?}");
            if s.len() > 160 {
                format!("{}...", &s[..160])
            } else {
                s
            }
        }
    }
}

fn summarize_server(p: &ServerPacket) -> String {
    match p {
        ServerPacket::ControllerData { dev_id, controller } => format!(
            "ControllerData dev {dev_id}: {:?} \"{}\" ({} modes, {} zones, {} LEDs)",
            controller.device_type,
            controller.name,
            controller.modes.len(),
            controller.zones.len(),
            controller.leds.len()
        ),
        ServerPacket::SignalUpdate { dev_id, reason, .. } => {
            format!("SignalUpdate dev {dev_id}, reason {reason:?}")
        }
        other => {
            let s = format!("{other:?}");
            if s.len() > 160 {
                format!("{}...", &s[..160])
            } else {
                s
            }
        }
    }
}

/// For packets that start with `data_size`, which convention the sender used.
fn data_size_note(f: &Frame) -> String {
    use PacketId as I;
    let sized = matches!(
        f.header.id,
        I::RequestControllerData
            | I::RgbControllerUpdateLeds
            | I::RgbControllerUpdateZoneLeds
            | I::RgbControllerUpdateMode
            | I::RgbControllerSaveMode
            | I::RgbControllerUpdateZoneMode
            | I::RgbControllerSignalUpdate
            | I::ProfileManagerGetProfileList
            | I::ProfileManagerProfileListUpdated
            | I::PluginManagerGetPluginList
            | I::DetectionProgressChanged
            | I::LogManagerLoggedEntry
    ) && f.payload.len() >= 4;
    if !sized {
        return String::new();
    }
    match read_data_size(&mut Reader::new(&f.payload)) {
        Ok(DataSize::IncludesField) => "  [data_size includes itself]".into(),
        Ok(DataSize::ExcludesField) => "  [data_size excludes itself]".into(),
        Err(e) => format!("  [data_size mismatch: {e}]"),
    }
}

struct Recorder {
    start: Instant,
    capture: Capture,
}

impl Recorder {
    fn new(description: String) -> Self {
        Self {
            start: Instant::now(),
            capture: Capture {
                format: Capture::FORMAT,
                description,
                frames: vec![],
            },
        }
    }

    fn record(&mut self, dir: Direction, f: &Frame) {
        let t = self.start.elapsed().as_millis() as u64;
        let note = describe(dir, f);
        let arrow = match dir {
            Direction::ClientToServer => "C->S",
            Direction::ServerToClient => "S->C",
        };
        println!(
            "{t:>6} ms {arrow} dev {:>3} id {:>4} len {:>5}  {note}",
            f.header.dev_id,
            f.header.id.as_u32(),
            f.payload.len()
        );
        self.capture
            .frames
            .push(CapturedFrame::new(t, dir, f, note));
    }
}

/// Reads frames until `quiet` passes with nothing new, or `until` matches one.
fn collect(
    stream: &mut TcpStream,
    dec: &mut FrameDecoder,
    rec: &mut Recorder,
    quiet: Duration,
    mut until: impl FnMut(&Frame) -> bool,
) -> std::io::Result<Vec<Frame>> {
    let mut got = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    stream.set_read_timeout(Some(quiet))?;
    loop {
        while let Some(f) = dec.next_frame().map_err(std::io::Error::other)? {
            rec.record(Direction::ServerToClient, &f);
            let done = until(&f);
            got.push(f);
            if done {
                return Ok(got);
            }
        }
        match stream.read(&mut buf) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => dec.push(&buf[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(got);
            }
            Err(e) => return Err(e),
        }
    }
}

fn send(stream: &mut TcpStream, rec: &mut Recorder, p: &ClientPacket) -> std::io::Result<()> {
    let f = p.to_frame();
    rec.record(Direction::ClientToServer, &f);
    stream.write_all(&f.to_bytes())
}

fn session(args: &Args) -> Result<(), String> {
    let mut stream =
        TcpStream::connect(&args.addr).map_err(|e| format!("connect {}: {e}", args.addr))?;
    stream.set_nodelay(true).ok();
    let mut dec = FrameDecoder::new();
    let mut rec = Recorder::new(format!("promitrgb-dump session against {}", args.addr));
    let quiet = Duration::from_millis(400);
    let io = |e: std::io::Error| e.to_string();

    // Handshake, one step at a time, collecting whatever the server sends after each.
    send(
        &mut stream,
        &mut rec,
        &ClientPacket::RequestProtocolVersion {
            client_version: PROTOCOL_VERSION,
        },
    )
    .map_err(io)?;
    collect(
        &mut stream,
        &mut dec,
        &mut rec,
        Duration::from_secs(2),
        |f| f.header.id == PacketId::RequestProtocolVersion,
    )
    .map_err(io)?;
    collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
    send(
        &mut stream,
        &mut rec,
        &ClientPacket::SetClientName("promitrgb-dump".into()),
    )
    .map_err(io)?;
    collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
    send(
        &mut stream,
        &mut rec,
        &ClientPacket::SetClientFlags(ClientFlags::SUPPORTS_RGBCONTROLLER),
    )
    .map_err(io)?;
    collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;

    // Device list.
    send(&mut stream, &mut rec, &ClientPacket::RequestControllerCount).map_err(io)?;
    let frames = collect(
        &mut stream,
        &mut dec,
        &mut rec,
        Duration::from_secs(2),
        |f| f.header.id == PacketId::RequestControllerCount,
    )
    .map_err(io)?;
    let ids = frames
        .iter()
        .find_map(|f| match ServerPacket::decode(f) {
            Ok(ServerPacket::ControllerCount(ids)) => Some(ids),
            _ => None,
        })
        .ok_or("no controller count response")?;

    let mut controllers: Vec<(u32, Controller)> = Vec::new();
    for id in &ids {
        send(
            &mut stream,
            &mut rec,
            &ClientPacket::RequestControllerData {
                dev_id: *id,
                protocol: PROTOCOL_VERSION,
            },
        )
        .map_err(io)?;
        let frames = collect(
            &mut stream,
            &mut dec,
            &mut rec,
            Duration::from_secs(3),
            |f| f.header.id == PacketId::RequestControllerData,
        )
        .map_err(io)?;
        for f in frames {
            if let Ok(ServerPacket::ControllerData { dev_id, controller }) =
                ServerPacket::decode(&f)
            {
                controllers.push((dev_id, *controller));
            }
        }
    }

    // Harmless reads.
    send(&mut stream, &mut rec, &ClientPacket::GetProfileList).map_err(io)?;
    collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
    send(&mut stream, &mut rec, &ClientPacket::GetActiveProfile).map_err(io)?;
    collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;

    if args.probe_writes {
        let only = args.only.as_deref().unwrap();
        for (id, c) in controllers.clone() {
            if !c.name.contains(only) {
                continue;
            }
            println!(
                "--- probing writes on dev {id} \"{}\" (re-sending current colours)",
                c.name
            );
            send(
                &mut stream,
                &mut rec,
                &ClientPacket::UpdateLeds {
                    dev_id: id,
                    colors: c.colors.clone(),
                },
            )
            .map_err(io)?;
            collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
            if let Some(&first) = c.colors.first() {
                send(
                    &mut stream,
                    &mut rec,
                    &ClientPacket::UpdateSingleLed {
                        dev_id: id,
                        led: 0,
                        color: first,
                    },
                )
                .map_err(io)?;
                collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
            }
            if let Some(&first) = c.colors.first() {
                // Deliberately wrong length, to see how the server reports bad data.
                send(
                    &mut stream,
                    &mut rec,
                    &ClientPacket::UpdateLeds {
                        dev_id: id,
                        colors: vec![first],
                    },
                )
                .map_err(io)?;
                collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
            }
            // Re-send the full current colours so the bad packet above can't leave anything changed.
            send(
                &mut stream,
                &mut rec,
                &ClientPacket::UpdateLeds {
                    dev_id: id,
                    colors: c.colors.clone(),
                },
            )
            .map_err(io)?;
            collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
            // An ID that doesn't exist.
            send(
                &mut stream,
                &mut rec,
                &ClientPacket::RequestControllerData {
                    dev_id: 0xDEAD,
                    protocol: PROTOCOL_VERSION,
                },
            )
            .map_err(io)?;
            collect(&mut stream, &mut dec, &mut rec, quiet, |_| false).map_err(io)?;
        }
    }

    let cap = args.out.join("capture.json");
    std::fs::write(&cap, rec.capture.to_json()).map_err(io)?;
    let ctl = args.out.join("controllers.json");
    std::fs::write(&ctl, serde_json::to_string_pretty(&controllers).unwrap()).map_err(io)?;
    println!("wrote {} and {}", cap.display(), ctl.display());
    Ok(())
}

fn proxy(args: &Args) -> Result<(), String> {
    let listener =
        TcpListener::bind(&args.listen).map_err(|e| format!("listen {}: {e}", args.listen))?;
    println!(
        "proxy: point the client at {}; forwarding to {}",
        args.listen, args.addr
    );
    let (client, _) = listener.accept().map_err(|e| e.to_string())?;
    let server =
        TcpStream::connect(&args.addr).map_err(|e| format!("connect {}: {e}", args.addr))?;
    let rec = Arc::new(Mutex::new(Recorder::new(format!(
        "proxy between a client and {}",
        args.addr
    ))));
    let pump =
        |mut from: TcpStream, mut to: TcpStream, dir: Direction, rec: Arc<Mutex<Recorder>>| {
            std::thread::spawn(move || {
                let mut dec = FrameDecoder::new();
                let mut buf = vec![0u8; 64 * 1024];
                while let Ok(n) = from.read(&mut buf) {
                    if n == 0 || to.write_all(&buf[..n]).is_err() {
                        break;
                    }
                    dec.push(&buf[..n]);
                    while let Ok(Some(f)) = dec.next_frame() {
                        rec.lock().unwrap().record(dir, &f);
                    }
                }
                let _ = to.shutdown(std::net::Shutdown::Both);
            })
        };
    let a = pump(
        client.try_clone().unwrap(),
        server.try_clone().unwrap(),
        Direction::ClientToServer,
        rec.clone(),
    );
    let b = pump(server, client, Direction::ServerToClient, rec.clone());
    let _ = a.join();
    let _ = b.join();
    let cap = args.out.join("proxy-capture.json");
    std::fs::write(&cap, rec.lock().unwrap().capture.to_json()).map_err(|e| e.to_string())?;
    println!("wrote {}", cap.display());
    Ok(())
}
