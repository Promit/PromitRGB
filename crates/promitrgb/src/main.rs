//! PromitRGB: a desktop app for RGB lighting, built on OpenRGB's SDK.
//!
//! Usage: `promitrgb [--mock [controllers.json]] [--new-instance] [--background]`
//!
//! Normally PromitRGB connects to the OpenRGB server at the address in settings, starting
//! OpenRGB if none is running. `--mock` serves devices from a `promitrgb-dump`
//! controllers file instead (with no file, built-in demo devices), for trying the UI
//! without hardware.
//!
//! Only one live PromitRGB runs per user: launching it again shows the running one.
//! `--new-instance` starts another anyway. `--background` starts in the tray without
//! opening the window (how the start-at-sign-in entry runs it).

// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod assets;
mod autostart;
mod device_settings;
mod drag_select;
mod drivers;
mod editing;
mod games;
mod instance;
mod layout_files;
mod modes;
mod pausing;
mod presets;
mod profile_bundles;
mod profiles;
mod server_settings;
mod shell;
mod theme;
mod tools;
mod tray;
mod ui;
mod zone_size;

use gpui_kit::*;
use promitrgb_core::backend::{BackendHandle, MockBackend};
use promitrgb_core::live::LiveBackend;
use promitrgb_core::settings::{Settings, config_dir};

/// The demo's devices: the G815, then made-up devices with the other zone shapes
/// (`fixtures/make_zone_shapes.py`).
const DEMO_DEVICES: [&str; 2] = [
    include_str!("../../../fixtures/g815.controllers.json"),
    include_str!("../../../fixtures/zone-shapes.controllers.json"),
];

fn mock_backend(path: Option<&str>) -> BackendHandle {
    let devices = match path {
        Some(p) => {
            let json = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("can't read {p}: {e}"));
            MockBackend::parse_devices(&json).expect("bad controllers file")
        }
        None => DEMO_DEVICES
            .iter()
            .flat_map(|json| MockBackend::parse_devices(json).expect("bad demo devices"))
            .enumerate()
            .map(|(i, (_, c))| (i as u32, c))
            .collect(),
    };
    MockBackend::spawn(devices)
}

fn main() {
    env_logger_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settings = Settings::load(&config_dir());
    let live = !args.iter().any(|a| a == "--mock");
    // One live PromitRGB at a time: a second launch shows the first one's window. Demo
    // runs, and runs asked for with --new-instance, stand alone.
    let single = live && !args.iter().any(|a| a == "--new-instance");
    let background = args.iter().any(|a| a == autostart::BACKGROUND_ARG);
    // A background start finding PromitRGB already running leaves it be.
    if single && instance::tell_running(!background) {
        return;
    }
    let backend = match args.iter().position(|a| a == "--mock") {
        Some(i) => mock_backend(
            args.get(i + 1)
                .map(String::as_str)
                .filter(|a| !a.starts_with("--")),
        ),
        None => LiveBackend::spawn(settings.clone()),
    };

    let app = application().with_assets(assets::Assets);
    // macOS: clicking the Dock icon with no window open.
    app.on_reopen(shell::show);
    app.run(move |cx| {
        init(cx);
        theme::init(cx, &settings);
        cx.bind_keys(app::key_bindings());
        shell::start(settings, backend, live, single, background, cx);
    });
}

/// Minimal logging to stderr, controlled by `PROMITRGB_LOG` (error, warn, info, debug).
fn env_logger_init() {
    struct Stderr(log::LevelFilter);
    impl log::Log for Stderr {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= self.0
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                eprintln!("[{} {}] {}", r.level(), r.target(), r.args());
            }
        }
        fn flush(&self) {}
    }
    let level = match std::env::var("PROMITRGB_LOG").as_deref() {
        Ok("debug") => log::LevelFilter::Debug,
        Ok("info") => log::LevelFilter::Info,
        Ok("error") => log::LevelFilter::Error,
        _ => log::LevelFilter::Warn,
    };
    let logger: &'static Stderr = Box::leak(Box::new(Stderr(level)));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
}
