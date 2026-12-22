//! The main window: sidebar, page and status bar (laid out like VS
//! Code). Holds the app state and turns backend events into re-renders. The pieces are
//! drawn by functions in `ui/`, which take the state they need, so any of them can be
//! redesigned on its own.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::*;
use promitrgb_core::backend::{BackendEvent, BackendHandle, Command, ConnectionStatus};
use promitrgb_core::device::DeviceKey;
use promitrgb_core::edit::DeviceEditor;
use promitrgb_core::layout::PhysicalLayout;
use promitrgb_core::palette::DeviceFile;
use promitrgb_core::settings::{Settings, ThemeChoice};
use promitrgb_core::store::DeviceStore;

use crate::ui;

/// The sections of the sidebar.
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

    pub fn icon(self) -> &'static str {
        match self {
            Section::Devices => "icons/keyboard.svg",
            Section::Profiles => "icons/bookmark.svg",
            Section::Games => "icons/gamepad-2.svg",
            Section::Settings => "icons/settings.svg",
        }
    }
}

actions!(
    promitrgb,
    [
        /// Undo the last colour change on the shown device.
        Undo,
        /// Redo a colour change.
        Redo,
        /// Select every LED of the shown device.
        SelectAll,
        /// Clear the selection.
        SelectNone
    ]
);

/// Key bindings for the actions: Cmd on macOS, Ctrl elsewhere.
pub fn key_bindings() -> Vec<KeyBinding> {
    #[cfg(target_os = "macos")]
    let (undo, redo, redo2, all) = ("cmd-z", "cmd-shift-z", "cmd-y", "cmd-a");
    #[cfg(not(target_os = "macos"))]
    let (undo, redo, redo2, all) = ("ctrl-z", "ctrl-shift-z", "ctrl-y", "ctrl-a");
    vec![
        KeyBinding::new(undo, Undo, Some(KEY_CONTEXT)),
        KeyBinding::new(redo, Redo, Some(KEY_CONTEXT)),
        KeyBinding::new(redo2, Redo, Some(KEY_CONTEXT)),
        KeyBinding::new(all, SelectAll, Some(KEY_CONTEXT)),
        KeyBinding::new("escape", SelectNone, Some(KEY_CONTEXT)),
    ]
}

pub const KEY_CONTEXT: &str = "PromitRGB";

/// How often the shown device's own settings (DPI, polling rate) are read again, while
/// the window is active. Its buttons can change them without telling anyone.
const DEVICE_SETTINGS_INTERVAL: Duration = Duration::from_secs(2);

pub struct PromitApp {
    pub settings: Settings,
    pub store: DeviceStore,
    /// Taken (and so shut down) when the app quits, which stops a server we started.
    pub(crate) backend: Option<BackendHandle>,
    pub section: Section,
    /// The device shown on the Devices page, by identity so it survives reconnects.
    pub selected: Option<DeviceKey>,
    /// Editing state per device, created on first edit.
    pub editors: HashMap<DeviceKey, DeviceEditor>,
    /// Per-device files (palette), loaded when a device is first shown.
    pub files: HashMap<DeviceKey, DeviceFile>,
    /// The shared colour picker; changes paint the current target.
    pub picker: Entity<crate::ui::color_field::ColorField>,
    /// Set when the selection was made from a colour in use: painting then replaces that
    /// colour everywhere instead of giving the keys individual colours.
    pub color_selection: Option<promitrgb_core::Color>,
    /// When the picker last painted, to merge a drag into one undo step.
    pub last_paint: Option<Instant>,
    /// Devices already switched to their per-LED mode this session.
    pub direct_requested: HashSet<u32>,
    pub focus: FocusHandle,
    /// Speed of the active mode, 0 (slowest) to 1 (fastest).
    pub speed: Entity<SliderState>,
    /// Which of the active mode's colours the picker edits.
    pub mode_color_index: usize,
    /// What was last saved to a device's memory. The Save to device button reads
    /// "Saved" while the device still shows it.
    pub saved_to_device: Option<SavedToDevice>,
    /// The profiles in the settings folder.
    pub profiles: promitrgb_core::profiles::Profiles,
    /// The profile shown on the Profiles page.
    pub selected_profile: Option<String>,
    /// Why the last profile change failed, shown on the Profiles page.
    pub profile_error: Option<String>,
    /// The games that switch to a profile while they run.
    pub games: crate::games::GameState,
    /// (device, mode, speed) the speed slider last showed, so it follows outside changes.
    pub speed_synced: Option<(DeviceKey, usize, u32)>,
    _poll: Task<()>,
    _appearance: Option<Subscription>,
    /// Starts and stops `settings_refresh` as the window gains and loses focus.
    _activation: Option<Subscription>,
    /// Re-reads the shown device's settings every [`DEVICE_SETTINGS_INTERVAL`]; only
    /// while the window has focus.
    settings_refresh: Option<Task<()>>,
    /// Devices whose file has changes not yet written.
    pub unsaved_files: HashSet<DeviceKey>,
    /// Asks for a save of `unsaved_files` after [`crate::presets::SAVE_INTERVAL`].
    pub save_soon: async_channel::Sender<()>,
    /// Device ids (this connection) whose saved lighting has been re-applied.
    pub reapplied: HashSet<u32>,
    /// Until when, after the computer woke, every device list re-applies saved lighting
    /// to all devices: devices that re-connect late come back through such a list.
    pub after_wake: Option<Instant>,
    /// The preset being renamed, and the field for its new name.
    pub renaming: Option<crate::presets::Renaming>,
    pub rename_input: Entity<InputState>,
    _rename: Subscription,
    /// A device setting whose number is being typed, and the field for it.
    pub setting_edit: Option<crate::device_settings::SettingEdit>,
    pub setting_input: Entity<InputState>,
    _setting_input: Subscription,
    /// The LED count field for a resizable zone, the zone it shows, and why the last
    /// number typed was refused.
    pub zone_size_input: Entity<InputState>,
    _zone_size_input: Subscription,
    /// Making a profile from current lighting: the devices picked, while the dialog is
    /// open.
    pub new_profile: Option<crate::profiles::NewProfile>,
    /// The dialog's name field.
    pub new_profile_input: Entity<InputState>,
    _new_profile_input: Subscription,
    pub zone_size_target: Option<crate::zone_size::ZoneSizeTarget>,
    pub zone_size_error: Option<String>,
    /// The keyboard's geometry last frame, and a drag selection in progress.
    pub board: crate::drag_select::BoardGeometry,
    pub drag: Option<crate::drag_select::Drag>,
    pub suppress_board_click: bool,
    /// The keyboard tool (select or paint) and the paint stroke in progress.
    pub tool: crate::tools::Tool,
    /// The device the colour picker was last synced for, to sync it when that changes.
    pub picker_synced: Option<DeviceKey>,
    pub stroke: Option<crate::tools::Stroke>,
    /// The key under the pointer, for the paint tool's preview.
    pub paint_hover: Option<usize>,
    /// Where the pointer is over the keyboard (window coordinates), for the brush dot.
    pub paint_pointer: Option<Point<Pixels>>,
    /// The title last given to the system window.
    window_title: String,
    /// Pauses and resumes waiting for the backend.
    pub pause_pending: std::collections::BTreeMap<DeviceKey, crate::pausing::Pending>,
    /// OpenRGB's drivers, as shown on the Settings page, and the field that filters them.
    pub drivers: crate::drivers::DriverState,
    pub driver_search: Entity<InputState>,
    _driver_search: Subscription,
    /// Devices drawn as several zones: the zone tab on show (the first if absent).
    pub zone_tabs: std::collections::BTreeMap<DeviceKey, usize>,
    /// Set when this connection's server can't pause devices (the reason), until the
    /// connection ends.
    pub pause_unavailable: Option<String>,
    /// A message to show at the next render.
    pub alert: Option<crate::pausing::Alert>,
    /// The sidebar's edge is being dragged.
    pub sidebar_resizing: bool,
    /// Layout files from `<config>/layouts`, tried before the generated layouts.
    pub layout_files: promitrgb_core::layout_file::LayoutFiles,
    /// Connected to a real server (not `--mock`): settings changes can reconnect.
    pub live: bool,
    /// Whether the sign-in entry is there, as last read (the system's, so it's read when
    /// Settings opens rather than saved). `None`: it couldn't be read.
    pub start_at_sign_in: Option<bool>,
    /// Why turning start-at-sign-in on or off failed.
    pub sign_in_error: Option<String>,
    /// Server settings fields.
    pub address_input: Entity<InputState>,
    pub path_input: Entity<InputState>,
    /// `launch_server` as the running connection uses it.
    pub running_launch_server: bool,
    _quit: Subscription,
    _picker: Subscription,
    _speed: Subscription,
}

/// What [`PromitApp`] holds per window: made again when a window opens.
struct WindowParts {
    activation: Subscription,
    appearance: Subscription,
    picker: Entity<crate::ui::color_field::ColorField>,
    picker_sub: Subscription,
    speed: Entity<SliderState>,
    speed_sub: Subscription,
    rename_input: Entity<InputState>,
    rename_sub: Subscription,
    driver_search: Entity<InputState>,
    driver_search_sub: Subscription,
    setting_input: Entity<InputState>,
    setting_input_sub: Subscription,
    zone_size_input: Entity<InputState>,
    zone_size_sub: Subscription,
    new_profile_input: Entity<InputState>,
    new_profile_sub: Subscription,
    address_input: Entity<InputState>,
    path_input: Entity<InputState>,
}

impl WindowParts {
    fn new(settings: &Settings, window: &mut Window, cx: &mut Context<PromitApp>) -> Self {
        let activation = cx.observe_window_activation(window, |app, window, cx| {
            app.sync_settings_refresh(window, cx);
        });
        let appearance = cx.observe_window_appearance(window, |app, window, cx| {
            if app.settings.theme == ThemeChoice::System {
                crate::theme::apply(&app.settings, Some(window), cx);
            }
        });
        let picker = cx.new(|cx| crate::ui::color_field::ColorField::new(window, cx));
        let picker_sub = cx.subscribe_in(
            &picker,
            window,
            |app, _, ev: &crate::ui::color_field::ColorFieldEvent, window, cx| {
                let crate::ui::color_field::ColorFieldEvent::Change(c) = ev;
                app.paint_from_picker(*c, window, cx);
            },
        );
        let speed = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(1.)
                .step(0.01)
                .default_value(0.5)
        });
        let speed_sub = cx.subscribe(&speed, |app, _, ev: &SliderEvent, cx| {
            if let SliderEvent::Release(v) = ev {
                app.set_mode_speed(v.start(), cx);
            }
        });
        let rename_input = cx.new(|cx| InputState::new(window, cx));
        let rename_sub = cx.subscribe(&rename_input, |app, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { .. } | InputEvent::Blur => app.commit_rename(cx),
            _ => {}
        });
        let driver_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search drivers"));
        let driver_search_sub = cx.subscribe(&driver_search, |app, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                app.driver_search_changed(cx);
            }
        });
        let setting_input = cx.new(|cx| InputState::new(window, cx));
        let setting_input_sub = cx.subscribe(&setting_input, |app, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                app.commit_device_setting(cx);
            }
        });
        let new_profile_input = cx.new(|cx| InputState::new(window, cx));
        let new_profile_sub =
            cx.subscribe(&new_profile_input, |app, _, ev: &InputEvent, cx| match ev {
                InputEvent::PressEnter { .. } => app.create_new_profile(cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            });
        let zone_size_input = cx.new(|cx| InputState::new(window, cx));
        let zone_size_sub = cx.subscribe(&zone_size_input, |app, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                app.commit_zone_size(cx);
            }
        });
        let address_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(Settings::default().server_address)
                .default_value(settings.server_address.clone())
        });
        let found = promitrgb_core::server::find_openrgb(&Settings {
            openrgb_path: None,
            ..settings.clone()
        });
        let path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(match &found {
                    Some(p) => format!("Found: {}", p.display()),
                    None => "Path to openrgb-server.exe or OpenRGB.exe".to_string(),
                })
                .default_value(
                    settings
                        .openrgb_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                )
        });
        Self {
            activation,
            appearance,
            picker,
            picker_sub,
            speed,
            speed_sub,
            rename_input,
            rename_sub,
            driver_search,
            driver_search_sub,
            setting_input,
            setting_input_sub,
            zone_size_input,
            zone_size_sub,
            new_profile_input,
            new_profile_sub,
            address_input,
            path_input,
        }
    }
}

impl PromitApp {
    pub fn new(
        settings: Settings,
        backend: BackendHandle,
        live: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The backend wakes this when events arrive; a full channel means a wake is
        // already pending, so a burst of events is read in one go.
        let (wake, woken) = async_channel::bounded::<()>(1);
        backend.set_waker(move || {
            let _ = wake.try_send(());
        });
        let poll = cx.spawn(async move |this, cx| {
            while woken.recv().await.is_ok() {
                if this.update(cx, |app, cx| app.poll_backend(cx)).is_err() {
                    break;
                }
            }
        });
        let (save_soon, save_asked) = async_channel::bounded::<()>(1);
        cx.spawn(async move |this, cx| {
            while save_asked.recv().await.is_ok() {
                cx.background_executor()
                    .timer(crate::presets::SAVE_INTERVAL)
                    .await;
                if this.update(cx, |app, _| app.flush_device_files()).is_err() {
                    break;
                }
            }
        })
        .detach();
        let quit = cx.on_app_quit(|app, _| {
            app.flush_device_files();
            // Joins the backend thread, which stops an OpenRGB server PromitRGB started.
            app.backend.take();
            async {}
        });
        let WindowParts {
            activation,
            appearance,
            picker,
            picker_sub,
            speed,
            speed_sub,
            rename_input,
            rename_sub,
            driver_search,
            driver_search_sub,
            setting_input,
            setting_input_sub,
            zone_size_input,
            zone_size_sub,
            new_profile_input,
            new_profile_sub,
            address_input,
            path_input,
        } = WindowParts::new(&settings, window, cx);
        let running_launch_server = settings.launch_server;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            settings,
            store: DeviceStore::default(),
            backend: Some(backend),
            section: Section::Devices,
            selected: None,
            editors: HashMap::new(),
            files: HashMap::new(),
            picker,
            color_selection: None,
            last_paint: None,
            direct_requested: HashSet::new(),
            focus,
            _picker: picker_sub,
            speed,
            mode_color_index: 0,
            saved_to_device: None,
            profiles: Self::load_profiles(),
            selected_profile: None,
            profile_error: None,
            games: crate::games::GameState::new(cx),
            speed_synced: None,
            unsaved_files: HashSet::new(),
            save_soon,
            reapplied: HashSet::new(),
            after_wake: None,
            renaming: None,
            rename_input,
            _rename: rename_sub,
            setting_edit: None,
            setting_input,
            _setting_input: setting_input_sub,
            zone_size_input,
            _zone_size_input: zone_size_sub,
            new_profile: None,
            new_profile_input,
            _new_profile_input: new_profile_sub,
            zone_size_target: None,
            zone_size_error: None,
            board: Default::default(),
            layout_files: promitrgb_core::layout_file::LayoutFiles::load(
                &promitrgb_core::layout_file::LayoutFiles::dir(
                    &promitrgb_core::settings::config_dir(),
                ),
            ),
            drag: None,
            suppress_board_click: false,
            tool: crate::tools::Tool::default(),
            picker_synced: None,
            stroke: None,
            paint_hover: None,
            paint_pointer: None,
            window_title: String::new(),
            pause_pending: Default::default(),
            zone_tabs: Default::default(),
            drivers: Default::default(),
            driver_search,
            _driver_search: driver_search_sub,
            pause_unavailable: None,
            alert: None,
            sidebar_resizing: false,
            live,
            start_at_sign_in: None,
            sign_in_error: None,
            running_launch_server,
            address_input,
            path_input,
            _speed: speed_sub,
            _poll: poll,
            _appearance: Some(appearance),
            _activation: Some(activation),
            settings_refresh: None,
            _quit: quit,
        }
    }

    /// Gives the app a new window, after the last one was closed (the app kept running in
    /// the tray). Device state and selection carry over; what belongs to a window (inputs,
    /// picker, a drag in progress) starts fresh.
    pub fn attach_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let WindowParts {
            activation,
            appearance,
            picker,
            picker_sub,
            speed,
            speed_sub,
            rename_input,
            rename_sub,
            driver_search,
            driver_search_sub,
            setting_input,
            setting_input_sub,
            zone_size_input,
            zone_size_sub,
            new_profile_input,
            new_profile_sub,
            address_input,
            path_input,
        } = WindowParts::new(&self.settings, window, cx);
        self._activation = Some(activation);
        self._appearance = Some(appearance);
        self.picker = picker;
        self._picker = picker_sub;
        self.speed = speed;
        self._speed = speed_sub;
        self.rename_input = rename_input;
        self._rename = rename_sub;
        self.driver_search = driver_search;
        self._driver_search = driver_search_sub;
        self.setting_input = setting_input;
        self._setting_input = setting_input_sub;
        self.zone_size_input = zone_size_input;
        self._zone_size_input = zone_size_sub;
        self.new_profile_input = new_profile_input;
        self._new_profile_input = new_profile_sub;
        self.new_profile = None;
        self.address_input = address_input;
        self.path_input = path_input;
        self.picker_synced = None;
        self.speed_synced = None;
        self.window_title.clear();
        self.renaming = None;
        self.setting_edit = None;
        self.zone_size_target = None;
        self.drag = None;
        self.stroke = None;
        self.paint_hover = None;
        self.paint_pointer = None;
        self.sidebar_resizing = false;
        self.driver_search_changed(cx);
        if self.section == Section::Settings {
            self.start_at_sign_in = crate::autostart::is_enabled();
            if self.drivers.list.is_none() {
                self.request_drivers();
            }
        }
        self.sync_settings_refresh(window, cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Runs the device-settings refresh while the window has focus, and not otherwise.
    /// A focused window that closes reports no loss of focus (it's gone first), so the
    /// refresh also ends when its window does.
    fn sync_settings_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active() {
            self.settings_refresh = None;
            return;
        }
        self.settings_refresh = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(DEVICE_SETTINGS_INTERVAL)
                    .await;
                let go_on = this.update_in(cx, |app, window, _| {
                    let active = window.is_window_active();
                    if active {
                        app.refresh_device_settings();
                    }
                    active
                });
                if !matches!(go_on, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn poll_backend(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let Some(backend) = &self.backend else { return };
        for ev in backend.drain().into_iter() {
            if let BackendEvent::Status(ConnectionStatus::Disconnected { .. }) = &ev {
                // Device ids are per connection.
                self.reapplied.clear();
                self.direct_requested.clear();
            }
            if let BackendEvent::Status(
                ConnectionStatus::Connecting | ConnectionStatus::Disconnected { .. },
            ) = &ev
            {
                self.reset_pause_state();
                self.reset_drivers();
            }
            if let BackendEvent::Status(ConnectionStatus::Connected { .. }) = &ev
                && self.section == Section::Settings
            {
                self.request_drivers();
            }
            if self.on_drivers_event(&ev) {
                changed = true;
                continue;
            }
            if self.on_pause_event(&ev) {
                changed = true;
                continue;
            }
            if matches!(ev, BackendEvent::Devices(_))
                && self.after_wake.is_some_and(|until| Instant::now() < until)
            {
                self.reapplied.clear();
            }
            changed |= self.store.apply(ev);
        }
        if changed && matches!(self.store.status, ConnectionStatus::Connected { .. }) {
            self.reapply_on_connect();
            // Profiles show which are in effect, from every device's presets.
            self.load_profile_device_files();
            self.sync_game_lighting(cx);
        }
        if changed {
            // Keep a selection (a paused device stays selectable); otherwise select the
            // first device.
            let still_there = self.selected.as_ref().is_some_and(|k| {
                self.store.by_key(k).is_some()
                    || self.is_paused(k)
                    || self.pause_pending.contains_key(k)
            });
            if !still_there {
                self.selected = self
                    .store
                    .by_category()
                    .first()
                    .and_then(|(_, d)| d.first())
                    .map(|d| d.key.clone());
            }
            if let Some(key) = self.selected.clone() {
                self.device_file(&key);
            }
            cx.notify();
        }
    }

    /// Asks for the shown device's settings again, if it has any. Only while its page is
    /// on screen, so nothing is read from devices nobody is looking at.
    fn refresh_device_settings(&self) {
        if self.section != Section::Devices {
            return;
        }
        let Some(d) = self.selected.as_ref().and_then(|k| self.store.by_key(k)) else {
            return;
        };
        if !promitrgb_core::device_settings::parse(&d.controller.configuration).is_empty() {
            self.send(Command::RefreshDeviceSettings { id: d.id });
        }
    }

    pub fn send(&self, cmd: Command) {
        if let Some(b) = &self.backend {
            b.send(cmd);
        }
    }

    pub fn select_section(&mut self, s: Section, cx: &mut Context<Self>) {
        if s == Section::Settings && self.section != Section::Settings {
            self.request_drivers();
            self.start_at_sign_in = crate::autostart::is_enabled();
            self.sign_in_error = None;
        }
        if s == Section::Profiles {
            self.new_profile = None;
            self.selected_profile = None;
            self.profile_error = None;
            self.load_profile_device_files();
        }
        self.section = s;
        cx.notify();
    }

    /// Follows a drag of the sidebar's edge to `x` (window coordinates; the sidebar starts
    /// at the window's left edge).
    pub fn resize_sidebar(&mut self, x: Pixels, window: &Window, cx: &mut Context<Self>) {
        let width = ui::side_panel::clamp_width(x, window);
        self.settings.sidebar_width = Some(f32::from(width).round() as u32);
        cx.notify();
    }

    /// Ends a sidebar drag and saves the width.
    pub fn end_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        if self.sidebar_resizing {
            self.sidebar_resizing = false;
            self.save_settings();
            cx.notify();
        }
    }

    pub fn select_device(&mut self, key: DeviceKey, cx: &mut Context<Self>) {
        self.device_file(&key);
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

    pub(crate) fn save_settings(&self) {
        if let Err(e) = self.settings.save(&promitrgb_core::settings::config_dir()) {
            log::warn!("could not save settings: {e}");
        }
    }
}

impl Render for PromitApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
        self.show_alert(window, cx);
        // The system's window title (taskbar, Alt+Tab) matches the drawn title bar.
        let title = ui::title_bar::title(self);
        if self.window_title != title {
            window.set_window_title(&title);
            self.window_title = title;
        }
        let theme = cx.theme();
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|app, _: &Undo, window, cx| app.undo(window, cx)))
            .on_action(cx.listener(|app, _: &Redo, window, cx| app.redo(window, cx)))
            .on_action(cx.listener(|app, _: &SelectAll, window, cx| app.select_all(window, cx)))
            .on_action(cx.listener(|app, _: &SelectNone, window, cx| app.on_escape(window, cx)))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(ui::title_bar::render(self, window, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(ui::side_panel::render(self, window, cx))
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

/// A mode as saved to a device's own memory.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedToDevice {
    pub key: DeviceKey,
    pub mode_idx: usize,
    pub mode: orgb_proto::Mode,
    /// The colours shown, for a per-LED mode.
    pub colors: Option<Vec<promitrgb_core::Color>>,
}
