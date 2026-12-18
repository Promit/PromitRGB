//! PromitRGB: a desktop app for RGB lighting, built on OpenRGB's SDK.
//!
//! Usage: `promitrgb [--mock [controllers.json]]`
//!
//! Normally PromitRGB connects to the OpenRGB server at the address in settings, starting
//! OpenRGB if none is running. `--mock` serves devices from a `promitrgb-dump`
//! controllers file instead (with no file, a built-in Logitech G815), for trying the UI
//! without hardware.

// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod assets;
mod drag_select;
mod editing;
mod layout_files;
mod modes;
mod presets;
mod server_settings;
mod theme;
mod tools;
mod ui;

use gpui_kit::*;
use promitrgb_core::backend::{BackendHandle, MockBackend};
use promitrgb_core::live::LiveBackend;
use promitrgb_core::settings::{Settings, config_dir};

const DEMO_DEVICES: &str = include_str!("../../../fixtures/g815.controllers.json");

fn mock_backend(path: Option<&str>) -> BackendHandle {
    let json = match path {
        Some(p) => std::fs::read_to_string(p).unwrap_or_else(|e| panic!("can't read {p}: {e}")),
        None => DEMO_DEVICES.to_string(),
    };
    let devices = MockBackend::parse_devices(&json).expect("bad controllers file");
    MockBackend::spawn(devices)
}

fn main() {
    env_logger_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settings = Settings::load(&config_dir());
    let live = !args.iter().any(|a| a == "--mock");
    let backend = match args.iter().position(|a| a == "--mock") {
        Some(i) => mock_backend(
            args.get(i + 1)
                .map(String::as_str)
                .filter(|a| !a.starts_with("--")),
        ),
        None => LiveBackend::spawn(settings.clone()),
    };

    application().with_assets(assets::Assets).run(move |cx| {
        init(cx);
        theme::init(cx, &settings);
        cx.bind_keys(app::key_bindings());
        // Closing the window quits (and quitting stops a server we started).
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(
            None,
            size(
                ui::style::size::WINDOW_WIDTH,
                ui::style::size::WINDOW_HEIGHT,
            ),
            cx,
        );
        // We draw our own title bar so it follows the theme (VS Code does the same).
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(
                ui::style::size::WINDOW_MIN_WIDTH,
                ui::style::size::WINDOW_MIN_HEIGHT,
            )),
            // Named from the start, before the first render sets the full title.
            titlebar: Some(TitlebarOptions {
                title: Some("PromitRGB".into()),
                ..component::TitleBar::title_bar_options()
            }),
            ..component::TitleBar::window_options()
        };
        open_window(options, cx, move |window, cx| {
            cx.new(|cx| app::PromitApp::new(settings, backend, live, window, cx))
        })
        .detach_and_log_err(cx);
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
