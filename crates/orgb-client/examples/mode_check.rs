//! Watch-the-keyboard check for hardware modes: switches a device through the named modes,
//! with a pause, and says what you should see. Puts the original mode and colours back at
//! the end. Never saves to the device.
//!
//! cargo run -p orgb-client --example mode_check -- G815 [seconds per mode] [addr] -- Static Cycle ...
//!
//! With no mode names, tries every mode except Direct.

use std::time::Duration;

use orgb_client::{Client, ConnectOptions};
use orgb_proto::Color;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (opts, modes) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], args[i + 1..].to_vec()),
        None => (&args[..], Vec::new()),
    };
    let only = opts
        .first()
        .expect("usage: mode_check NAME [seconds] [addr] [-- MODE...]");
    let pause = Duration::from_secs_f32(opts.get(1).map_or(5.0, |s| s.parse().expect("seconds")));
    let addr = opts
        .get(2)
        .cloned()
        .unwrap_or_else(|| "127.0.0.1:6742".into());
    let client = Client::connect(addr.as_str(), ConnectOptions::default()).expect("connect");
    let (id, original) = client
        .controllers()
        .expect("list")
        .into_iter()
        .find(|(_, c)| c.name.contains(only.as_str()))
        .expect("no matching controller");
    let names: Vec<String> = if modes.is_empty() {
        original
            .modes
            .iter()
            .map(|m| m.name.clone())
            .filter(|n| n != "Direct")
            .collect()
    } else {
        modes
    };
    for name in &names {
        let Some(idx) = original.modes.iter().position(|m| &m.name == name) else {
            println!("{name}: no such mode, skipped");
            continue;
        };
        let mut mode = original.modes[idx].clone();
        if !mode.colors.is_empty() {
            mode.colors[0] = Color::rgb(255, 0, 0);
        }
        client
            .update_mode(id, idx as u32, &mode)
            .expect("update mode");
        let colour = if mode.colors.is_empty() {
            ""
        } else {
            " in RED"
        };
        println!("{name}: the keyboard should now show {name}{colour}");
        std::thread::sleep(pause);
    }
    println!("done: putting the original mode and colours back");
    let mode_idx = original.active_mode.max(0) as u32;
    client
        .update_mode(id, mode_idx, &original.modes[mode_idx as usize])
        .expect("restore mode");
    client
        .update_leds(id, &original.colors)
        .expect("restore colours");
    std::thread::sleep(Duration::from_millis(300));
}
