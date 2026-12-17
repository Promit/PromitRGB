//! Layout files: loading them, and exporting a generated layout to start one.

use gpui_kit::*;
use promitrgb_core::device::DeviceKey;
use promitrgb_core::layout::{PhysicalLayout, layout_for};
use promitrgb_core::layout_file::{LayoutFile, LayoutFiles};
use promitrgb_core::settings::config_dir;

use crate::app::PromitApp;

impl PromitApp {
    pub fn reload_layout_files(&mut self, cx: &mut Context<Self>) {
        self.layout_files = LayoutFiles::load(&LayoutFiles::dir(&config_dir()));
        log::info!(
            "loaded {} layout files ({} unreadable)",
            self.layout_files.files.len(),
            self.layout_files.errors.len()
        );
        cx.notify();
    }

    /// Writes the generated layout of a device to `<config>/layouts/` and starts using it.
    pub fn export_layout(
        &mut self,
        key: &DeviceKey,
        physical: PhysicalLayout,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.store.by_key(key) else {
            return;
        };
        let layout = layout_for(d, physical);
        let file = LayoutFile::from_layout(d, &layout, physical);
        let stem = format!(
            "{}-{}",
            key.file_stem(),
            match physical {
                PhysicalLayout::Ansi => "ansi",
                PhysicalLayout::Iso => "iso",
            }
        );
        match LayoutFiles::save(&LayoutFiles::dir(&config_dir()), &stem, &file) {
            Ok(path) => log::info!("wrote layout file {}", path.display()),
            Err(e) => {
                self.store
                    .errors
                    .push(format!("Couldn't write the layout file: {e}"));
                cx.notify();
                return;
            }
        }
        self.reload_layout_files(cx);
    }
}
