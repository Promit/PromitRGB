//! The main window: activity bar, side panel, page and status bar (laid out like VS
//! Code). Holds the app state and turns backend events into re-renders. The pieces are
//! drawn by functions in `ui/`, which take the state they need, so any of them can be
//! redesigned on its own.

use std::time::Duration;

use gpui_kit::*;
use promitrgb_core::backend::{BackendHandle, Command};
use promitrgb_core::device::DeviceKey;
use promitrgb_core::layout::PhysicalLayout;
use promitrgb_core::settings::{Settings, ThemeChoice};
use promitrgb_core::store::DeviceStore;

use crate::ui;

/// The sections in the activity bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Devices,
    Profiles,
    Games,
    Settings,
}

impl Section {
    pub const TOP: [Section; 3] = [Section::Devices, Section::Profiles, Section::Games];

    pub fn title(self) -> &'static str {
        match self {
            Section::Devices => "Devices",
            Section::Profiles => "Profiles",
            Section::Games => "Games",
            Section::Settings => "Settings",
        }
    }
}

/// How often backend events are picked up.
const POLL_INTERVAL: Duration = Duration::from_millis(16);

pub struct PromitApp {
    pub settings: Settings,
    pub store: DeviceStore,
    /// Taken (and so shut down) when the app quits, which stops a server we started.
    backend: Option<BackendHandle>,
    pub section: Section,
    /// The device shown on the Devices page, by identity so it survives reconnects.
    pub selected: Option<DeviceKey>,
    _poll: Task<()>,
    _appearance: Option<Subscription>,
    _quit: Subscription,
}

impl PromitApp {
    pub fn new(
        settings: Settings,
        backend: BackendHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                if this.update(cx, |app, cx| app.poll_backend(cx)).is_err() {
                    break;
                }
            }
        });
        let appearance = cx.observe_window_appearance(window, |app, window, cx| {
            if app.settings.theme == ThemeChoice::System {
                crate::theme::apply(&app.settings, Some(window), cx);
            }
        });
        let quit = cx.on_app_quit(|app, _| {
            // Joins the backend thread, which stops an OpenRGB server PromitRGB started.
            app.backend.take();
            async {}
        });
        Self {
            settings,
            store: DeviceStore::default(),
            backend: Some(backend),
            section: Section::Devices,
            selected: None,
            _poll: poll,
            _appearance: Some(appearance),
            _quit: quit,
        }
    }

    fn poll_backend(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let Some(backend) = &self.backend else { return };
        for ev in backend.drain() {
            changed |= self.store.apply(ev);
        }
        if changed {
            // Keep a selection; otherwise select the first device.
            let still_there = self
                .selected
                .as_ref()
                .is_some_and(|k| self.store.by_key(k).is_some());
            if !still_there {
                self.selected = self
                    .store
                    .by_category()
                    .first()
                    .and_then(|(_, d)| d.first())
                    .map(|d| d.key.clone());
            }
            cx.notify();
        }
    }

    #[allow(dead_code)] // used once pages send changes (M3+)
    pub fn send(&self, cmd: Command) {
        if let Some(b) = &self.backend {
            b.send(cmd);
        }
    }

    pub fn select_section(&mut self, s: Section, cx: &mut Context<Self>) {
        self.section = s;
        cx.notify();
    }

    pub fn select_device(&mut self, key: DeviceKey, cx: &mut Context<Self>) {
        self.selected = Some(key);
        self.section = Section::Devices;
        cx.notify();
    }

    /// ANSI or ISO for a keyboard (ANSI unless the user chose otherwise).
    pub fn physical_layout(&self, key: &DeviceKey) -> PhysicalLayout {
        self.settings
            .physical_layouts
            .get(&key.file_stem())
            .copied()
            .unwrap_or_default()
    }

    pub fn set_physical_layout(
        &mut self,
        key: &DeviceKey,
        layout: PhysicalLayout,
        cx: &mut Context<Self>,
    ) {
        self.settings
            .physical_layouts
            .insert(key.file_stem(), layout);
        self.save_settings();
        cx.notify();
    }

    pub fn set_theme(&mut self, choice: ThemeChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme = choice;
        crate::theme::apply(&self.settings, Some(window), cx);
        self.save_settings();
        cx.notify();
    }

    fn save_settings(&self) {
        if let Err(e) = self.settings.save(&promitrgb_core::settings::config_dir()) {
            log::warn!("could not save settings: {e}");
        }
    }
}

impl Render for PromitApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(ui::title_bar::render(self, window, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(ui::activity_bar::render(self, cx))
                    .child(ui::side_panel::render(self, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(ui::page::render(self, window, cx)),
                    ),
            )
            .child(ui::status_bar::render(self, cx))
    }
}
