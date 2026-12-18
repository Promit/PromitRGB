//! The main window's life. PromitRGB keeps running in the tray when its window is closed
//! (if there is a tray and the setting is on): the app state lives on, and opening the
//! window again shows it as it was.

use gpui_kit::*;
use promitrgb_core::backend::BackendHandle;
use promitrgb_core::settings::Settings;

use crate::app::PromitApp;
use crate::tray::{Tray, TrayAction};
use crate::ui;

/// The app, its window (while open) and the tray.
pub struct Shell {
    app: Option<Entity<PromitApp>>,
    /// What the first window starts the app with.
    start: Option<(Settings, BackendHandle, bool)>,
    window: Option<AnyWindowHandle>,
    /// Where the window was when it closed, so it opens there again.
    bounds: Option<WindowBounds>,
    tray: Option<Tray>,
    /// The unshown window a background start makes the app in is being closed: that
    /// close doesn't quit.
    closing_hidden: bool,
}

impl Global for Shell {}

/// Sets up the tray and opens the window.
pub fn start(
    settings: Settings,
    backend: BackendHandle,
    live: bool,
    single_instance: bool,
    background: bool,
    cx: &mut App,
) {
    let (tx, rx) = async_channel::unbounded();
    if single_instance {
        let show = tx.clone();
        crate::instance::listen(move || {
            let _ = show.try_send(TrayAction::Show);
        });
    }
    let tray = Tray::new(tx);
    cx.set_global(Shell {
        app: None,
        start: Some((settings, backend, live)),
        window: None,
        bounds: None,
        tray,
        closing_hidden: false,
    });
    cx.spawn(async move |cx| {
        while let Ok(action) = rx.recv().await {
            cx.update(|cx| match action {
                TrayAction::Show => show(cx),
                TrayAction::Quit => cx.quit(),
            });
        }
    })
    .detach();
    // The last window closing quits, unless the app stays in the tray. GPUI would quit
    // by itself on Windows and Linux; this handler decides instead.
    cx.set_quit_mode(QuitMode::Explicit);
    cx.on_window_closed(|cx, _| {
        if std::mem::take(&mut cx.global_mut::<Shell>().closing_hidden) {
            return;
        }
        if cx.windows().is_empty() {
            let stay = stays_in_tray(cx);
            log::info!("window closed; staying in the tray: {stay}");
            if !stay {
                cx.quit();
            }
        }
    })
    .detach();
    // A background start (at sign-in) goes straight to the tray, if there is one.
    if background && has_tray(cx) {
        open(false, cx);
    } else {
        show(cx);
    }
}

/// True when there's a tray icon to come back from.
pub fn has_tray(cx: &App) -> bool {
    cx.try_global::<Shell>().is_some_and(|s| s.tray.is_some())
}

fn stays_in_tray(cx: &App) -> bool {
    has_tray(cx)
        && cx
            .global::<Shell>()
            .app
            .as_ref()
            .is_some_and(|a| a.read(cx).settings.close_to_tray)
}

/// Brings the window forward, opening it if it's closed.
pub fn show(cx: &mut App) {
    let shell = cx.global::<Shell>();
    if let Some(handle) = shell.window
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    open(true, cx);
}

/// Opens a window for the app, making the app first if this is the first window. An
/// unshown window (`visible` false) only makes the app, and is closed at once.
fn open(visible: bool, cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    let app = shell.app.clone();
    let start = shell.start.take();
    let bounds = shell.bounds;
    if app.is_none() && start.is_none() {
        return;
    }
    let options = WindowOptions {
        show: visible,
        focus: visible,
        ..window_options(bounds, cx)
    };
    let opened = open_window(options, cx, move |window, cx| {
        // Remember where the window was, for next time.
        window.on_window_should_close(cx, |window, cx| {
            cx.global_mut::<Shell>().bounds = Some(window.window_bounds());
            true
        });
        match (app, start) {
            (Some(app), _) => {
                app.update(cx, |app, cx| app.attach_window(window, cx));
                app
            }
            (None, Some((settings, backend, live))) => {
                cx.new(|cx| PromitApp::new(settings, backend, live, window, cx))
            }
            (None, None) => unreachable!("checked above"),
        }
    });
    cx.spawn(async move |cx| {
        let Ok((handle, app)) = opened.await else {
            return;
        };
        cx.update(|cx| {
            let shell = cx.global_mut::<Shell>();
            shell.app = Some(app);
            if visible {
                shell.window = Some(handle);
            } else {
                shell.closing_hidden = true;
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        });
    })
    .detach();
    if visible {
        cx.activate(true);
    }
}

fn window_options(bounds: Option<WindowBounds>, cx: &App) -> WindowOptions {
    let bounds = bounds.unwrap_or_else(|| {
        WindowBounds::Windowed(Bounds::centered(
            None,
            size(
                ui::style::size::WINDOW_WIDTH,
                ui::style::size::WINDOW_HEIGHT,
            ),
            cx,
        ))
    });
    // We draw our own title bar so it follows the theme (VS Code does the same).
    WindowOptions {
        window_bounds: Some(bounds),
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
    }
}
