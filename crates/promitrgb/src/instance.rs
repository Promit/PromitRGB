//! One PromitRGB per user: launching it again shows the running one's window instead of
//! starting a second app that would compete for the OpenRGB server.
//!
//! The running app listens on a local socket (a named pipe on Windows), named for the
//! user and the settings folder, so a run with its own folder (`PROMITRGB_CONFIG_DIR`)
//! stands apart. A new launch connects, says "show", and exits.

use std::io::{Read, Write};

use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};

const SHOW: &[u8] = b"show\n";

fn socket_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let user: String = user.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let dir = promitrgb_core::settings::config_dir();
    format!(
        "promitrgb-{user}-{:016x}.sock",
        fnv1a(dir.to_string_lossy().as_bytes())
    )
}

/// A hash that stays the same across builds (std's may not).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Asks a running PromitRGB to show its window (or, without `show`, only checks that one
/// is running). True if one was there to ask.
pub fn tell_running(show: bool) -> bool {
    let Ok(name) = socket_name().to_ns_name::<GenericNamespaced>() else {
        return false;
    };
    match Stream::connect(name) {
        Ok(mut s) => !show || s.write_all(SHOW).is_ok(),
        Err(_) => false,
    }
}

/// Listens for later launches on a thread of its own, calling `show` for each. Blocks
/// while nobody connects.
pub fn listen(show: impl Fn() + Send + 'static) {
    let listener = socket_name()
        .to_ns_name::<GenericNamespaced>()
        .and_then(|name| ListenerOptions::new().name(name).create_sync());
    let listener = match listener {
        Ok(l) => l,
        Err(e) => {
            log::warn!("can't listen for other launches: {e}");
            return;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("single instance".into())
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut conn) = conn else { continue };
                let mut buf = [0u8; 16];
                let n = conn.read(&mut buf).unwrap_or(0);
                if buf[..n].starts_with(SHOW) {
                    show();
                }
            }
        });
    if let Err(e) = spawned {
        log::warn!("can't listen for other launches: {e}");
    }
}
