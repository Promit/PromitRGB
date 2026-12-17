//! Live check against a real server: lights one device with a few colours through the
//! client, reads them back, then restores the device's original colours and mode.
//!
//! cargo run -p orgb-client --example live_smoke -- G815 [addr]
//!
//! Only touches the first controller whose name contains the given text. Never saves to
//! the device's onboard memory.

use std::time::Duration;

use orgb_client::{Client, ConnectOptions};
use orgb_proto::Color;

fn main() {
    let mut args = std::env::args().skip(1);
    let only = args.next().expect("usage: live_smoke NAME [addr]");
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:6742".into());
    let client = Client::connect(addr.as_str(), ConnectOptions::default()).expect("connect");
    let (id, original) = client
        .controllers()
        .expect("list")
        .into_iter()
        .find(|(_, c)| c.name.contains(&only))
        .expect("no matching controller");
    println!(
        "using dev {id}: {} (mode {} of {})",
        original.name,
        original.active_mode,
        original.modes.len()
    );
    client.set_custom_mode(id).expect("custom mode");
    let n = original.leds.len();
    for (label, color) in [
        ("red", Color::rgb(255, 0, 0)),
        ("green", Color::rgb(0, 255, 0)),
        ("blue", Color::rgb(0, 0, 255)),
    ] {
        client.update_leds(id, &vec![color; n]).expect("update");
        std::thread::sleep(Duration::from_millis(700));
        let back = client.controller(id).expect("read back");
        let ok = back.colors.iter().all(|c| *c == color);
        println!("{label}: server reports all LEDs {label}: {ok}");
        assert!(ok);
    }
    // A gradient across the keys, to make the per-key path visible.
    let grad: Vec<Color> = (0..n)
        .map(|i| Color::rgb((i * 255 / n) as u8, 64, (255 - i * 255 / n) as u8))
        .collect();
    client.update_leds(id, &grad).expect("gradient");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(client.controller(id).unwrap().colors, grad);
    println!("gradient: ok");
    // Restore.
    client
        .update_leds(id, &original.colors)
        .expect("restore colours");
    let mode_idx = original.active_mode.max(0) as u32;
    client
        .update_mode(id, mode_idx, &original.modes[mode_idx as usize])
        .expect("restore mode");
    std::thread::sleep(Duration::from_millis(300));
    let after = client.controller(id).unwrap();
    println!(
        "restored: colours {}, mode {}",
        after.colors == original.colors,
        after.active_mode == original.active_mode
    );
}
