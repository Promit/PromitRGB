//! Watch-the-keyboard check for update lag: changes one key at a time, with a pause, and
//! says what you should see. If the keyboard is always one step behind what's printed,
//! the lag is between OpenRGB and the device, not in the client.
//!
//! cargo run -p orgb-client --example step_keys -- G815 [seconds per step] [addr]
//!
//! Restores the original colours and mode at the end. Never saves to the device.

use std::time::Duration;

use orgb_client::{Client, ConnectOptions};
use orgb_proto::Color;

fn main() {
    let mut args = std::env::args().skip(1);
    let only = args.next().expect("usage: step_keys NAME [seconds] [addr]");
    let pause = Duration::from_secs_f32(args.next().map_or(4.0, |s| s.parse().expect("seconds")));
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:6742".into());
    let client = Client::connect(addr.as_str(), ConnectOptions::default()).expect("connect");
    let (id, original) = client
        .controllers()
        .expect("list")
        .into_iter()
        .find(|(_, c)| c.name.contains(&only))
        .expect("no matching controller");
    let led = |name: &str| {
        original
            .leds
            .iter()
            .position(|l| l.name == name)
            .unwrap_or_else(|| panic!("no LED named {name}"))
    };
    client.set_custom_mode(id).expect("custom mode");
    std::thread::sleep(pause);

    let mut colors = vec![Color::BLACK; original.leds.len()];
    let steps: [(&str, Option<(&str, Color)>); 5] = [
        ("the whole keyboard should go DARK", None),
        (
            "Esc should turn RED",
            Some(("Key: Escape", Color::rgb(255, 0, 0))),
        ),
        (
            "F1 should turn GREEN",
            Some(("Key: F1", Color::rgb(0, 255, 0))),
        ),
        (
            "F2 should turn BLUE",
            Some(("Key: F2", Color::rgb(0, 0, 255))),
        ),
        (
            "F3 should turn WHITE",
            Some(("Key: F3", Color::rgb(255, 255, 255))),
        ),
    ];
    for (i, (what, change)) in steps.iter().enumerate() {
        if let Some((name, c)) = change {
            colors[led(name)] = *c;
        }
        client.update_leds(id, &colors).expect("update");
        println!("step {}: {what}", i + 1);
        std::thread::sleep(pause);
    }
    println!("done: putting the original colours back");
    client
        .update_leds(id, &original.colors)
        .expect("restore colours");
    let mode_idx = original.active_mode.max(0) as u32;
    client
        .update_mode(id, mode_idx, &original.modes[mode_idx as usize])
        .expect("restore mode");
    std::thread::sleep(Duration::from_millis(300));
}
