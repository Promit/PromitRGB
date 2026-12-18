//! Starting PromitRGB when the user signs in, in the tray. Off unless turned on in
//! Settings. Per user, no admin rights: the Run key on Windows (Task Manager's Startup
//! apps can turn it off too), a LaunchAgent on macOS, an XDG autostart file on Linux.

use auto_launch::{
    AutoLaunch, AutoLaunchBuilder, LinuxLaunchMode, MacOSLaunchMode, WindowsEnableMode,
};

/// Starts in the tray without opening the window.
pub const BACKGROUND_ARG: &str = "--background";

const NAME: &str = "PromitRGB";

/// The entry for this executable, under `name`.
fn entry(name: &str) -> Result<AutoLaunch, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    AutoLaunchBuilder::new()
        .set_app_name(name)
        .set_app_path(&exe.to_string_lossy())
        .set_args(&[BACKGROUND_ARG])
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
        .set_linux_launch_mode(LinuxLaunchMode::XdgAutostart)
        .build()
        .map_err(|e| e.to_string())
}

/// Whether PromitRGB starts at sign-in. `None` when that can't be read.
pub fn is_enabled() -> Option<bool> {
    is_enabled_as(NAME)
}

fn is_enabled_as(name: &str) -> Option<bool> {
    entry(name)
        .and_then(|e| e.is_enabled().map_err(|e| e.to_string()))
        .inspect_err(|e| log::warn!("can't read the sign-in entry: {e}"))
        .ok()
}

/// Adds or removes the sign-in entry.
pub fn set(on: bool) -> Result<(), String> {
    set_as(NAME, on)
}

fn set_as(name: &str, on: bool) -> Result<(), String> {
    let e = entry(name)?;
    if on {
        e.enable().map_err(|e| e.to_string())
    } else {
        e.disable().map_err(|e| e.to_string())?;
        forget_task_manager_switch(name);
        Ok(())
    }
}

/// Removes Task Manager's on/off value for an entry that's gone, so turning the setting
/// off leaves nothing behind.
#[cfg(windows)]
fn forget_task_manager_switch(name: &str) {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    if let Ok(key) = windows_registry::CURRENT_USER.options().write().open(KEY) {
        // Not there is fine.
        let _ = key.remove_value(name);
    }
}

#[cfg(not(windows))]
fn forget_task_manager_switch(_: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a real entry (under a test name, not PromitRGB's) and removes it again.
    #[test]
    #[ignore]
    fn an_entry_can_be_added_and_removed() {
        const TEST_NAME: &str = "PromitRGB sign-in test";
        set_as(TEST_NAME, true).unwrap();
        assert_eq!(is_enabled_as(TEST_NAME), Some(true));
        set_as(TEST_NAME, false).unwrap();
        assert_eq!(is_enabled_as(TEST_NAME), Some(false));
        #[cfg(windows)]
        {
            let approved = windows_registry::CURRENT_USER
                .open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
                .and_then(|k| k.get_value(TEST_NAME));
            assert!(approved.is_err(), "Task Manager's value is removed too");
        }
    }
}
