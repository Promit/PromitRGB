//! App settings and where PromitRGB keeps its files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::device::DeviceKey;
use crate::layout::PhysicalLayout;
use orgb_proto::DeviceType;

/// A device the user paused: OpenRGB is asked to leave it alone, so other software can
/// control it. Kept with enough to list it while the server doesn't report it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausedDevice {
    pub key: DeviceKey,
    #[serde(default)]
    pub device_type: DeviceType,
}

/// Light, dark, or follow the operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Settings saved between runs (`settings.json` in the config folder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// A theme by name from the themes folder, used instead of the built-in light or dark
    /// theme for that mode. `None` uses PromitRGB's own themes.
    pub light_theme: Option<String>,
    pub dark_theme: Option<String>,
    /// SDK server address.
    pub server_address: String,
    /// The OpenRGB executable to launch when no server is running. `None` means search the
    /// usual install locations.
    pub openrgb_path: Option<PathBuf>,
    /// Extra arguments for a launched OpenRGB (e.g. `--config <dir>`).
    pub openrgb_args: Vec<String>,
    /// Start OpenRGB if no server is found.
    pub launch_server: bool,
    /// ANSI or ISO per keyboard, by device file stem (`DeviceKey::file_stem`).
    pub physical_layouts: BTreeMap<String, PhysicalLayout>,
    /// The sidebar's width in logical pixels, as the user dragged it. `None`: the default.
    pub sidebar_width: Option<u32>,
    /// Devices the user paused, in the order they were paused.
    pub paused_devices: Vec<PausedDevice>,
    /// Closing the window leaves PromitRGB running in the system tray (when there is
    /// one), rather than quitting.
    pub close_to_tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            light_theme: None,
            dark_theme: None,
            server_address: format!("127.0.0.1:{}", orgb_proto::DEFAULT_PORT),
            openrgb_path: None,
            openrgb_args: Vec::new(),
            launch_server: true,
            physical_layouts: BTreeMap::new(),
            sidebar_width: None,
            paused_devices: Vec::new(),
            close_to_tray: true,
        }
    }
}

impl Settings {
    /// Loads settings, falling back to defaults when the file is missing or unreadable.
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(
            &dir.join("settings.json"),
            &serde_json::to_string_pretty(self).unwrap(),
        )
    }
}

/// PromitRGB's config folder:
/// `%APPDATA%\PromitRGB` on Windows, `~/Library/Application Support/PromitRGB` on macOS,
/// `$XDG_CONFIG_HOME/promitrgb` (or `~/.config/promitrgb`) elsewhere.
/// `PROMITRGB_CONFIG_DIR` overrides it (tests, portable installs).
pub fn config_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("PROMITRGB_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    let home = || {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(home)
            .join("PromitRGB")
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support/PromitRGB")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".config"))
            .join("promitrgb")
    }
}

/// Writes a file via a temporary file in the same folder and rename, so a crash never
/// leaves it half written and two processes never share a `.tmp` file.
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()));
    std::fs::write(&tmp, contents)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        // On Windows, a search indexer or virus scanner briefly holding the target file
        // can refuse the rename once; retry after a short pause before giving up.
        Err(first) => {
            std::thread::sleep(std::time::Duration::from_millis(15));
            let res = std::fs::rename(&tmp, path);
            if res.is_err() {
                let _ = std::fs::remove_file(&tmp);
                Err(first)
            } else {
                Ok(())
            }
        }
    }
}
