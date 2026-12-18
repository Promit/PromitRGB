//! Editing the OpenRGB server settings and reconnecting with them.

use gpui_kit::*;
use promitrgb_core::live::LiveBackend;
use promitrgb_core::store::DeviceStore;

use crate::app::PromitApp;

impl PromitApp {
    /// Fills the settings fields from the saved settings.
    pub fn load_server_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let addr = self.settings.server_address.clone();
        let path = self
            .settings
            .openrgb_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.address_input
            .update(cx, |s, cx| s.set_value(addr, window, cx));
        self.path_input
            .update(cx, |s, cx| s.set_value(path, window, cx));
    }

    pub fn set_launch_server(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.launch_server = on;
        cx.notify();
    }

    /// Whether closing the window leaves PromitRGB in the tray. Saved at once.
    pub fn set_close_to_tray(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.close_to_tray = on;
        self.save_settings();
        cx.notify();
    }

    /// Adds or removes the entry that starts PromitRGB (in the tray) at sign-in.
    pub fn set_start_at_sign_in(&mut self, on: bool, cx: &mut Context<Self>) {
        self.sign_in_error = crate::autostart::set(on).err();
        self.start_at_sign_in = crate::autostart::is_enabled();
        cx.notify();
    }

    /// True when the fields differ from the settings in use.
    pub fn server_fields_changed(&self, cx: &App) -> bool {
        let (addr, path) = self.server_fields(cx);
        addr != self.settings.server_address
            || path != self.settings.openrgb_path
            || self.settings.launch_server != self.running_launch_server
    }

    fn server_fields(&self, cx: &App) -> (String, Option<std::path::PathBuf>) {
        let addr = self.address_input.read(cx).value().trim().to_string();
        let path = self
            .path_input
            .read(cx)
            .value()
            .trim()
            .trim_matches('"')
            .to_string();
        let addr = if addr.is_empty() {
            promitrgb_core::settings::Settings::default().server_address
        } else {
            addr
        };
        (addr, (!path.is_empty()).then(|| path.into()))
    }

    /// Saves the server fields and reconnects with them. A server PromitRGB started is
    /// stopped first; one started by someone else is left alone.
    pub fn apply_server_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (addr, path) = self.server_fields(cx);
        self.settings.server_address = addr;
        self.settings.openrgb_path = path;
        self.save_settings();
        self.load_server_fields(window, cx);
        self.reconnect(cx);
    }

    /// Starts a new connection with the current settings (live mode only).
    pub fn reconnect(&mut self, cx: &mut Context<Self>) {
        if !self.live {
            return;
        }
        self.flush_device_files();
        // Dropping the handle joins the worker, which stops a server we started.
        self.backend.take();
        self.store = DeviceStore::default();
        self.reapplied.clear();
        self.direct_requested.clear();
        self.running_launch_server = self.settings.launch_server;
        self.backend = Some(LiveBackend::spawn(self.settings.clone()));
        cx.notify();
    }
}
