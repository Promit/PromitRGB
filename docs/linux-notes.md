# Linux Readiness Notes

Audit of Linux-specific gaps, desktop integration rough edges, and packaging work identified by reading the codebase and pinned crate internals before running on a real Linux desktop. Kept as a reference so fixes can be validated on actual Wayland/X11 sessions rather than applied blindly.

---

## 1. Functional Gaps

### System tray availability on tray-less desktops (e.g. stock GNOME)
- **Where:** `crates/promitrgb/src/tray.rs`, `crates/promitrgb/src/shell.rs`, `crates/promitrgb/src/ui/page.rs`
- **Issue:** `tray-icon` 0.28's `ksni` backend spawns with `.assume_sni_available(true)`, so `TrayIconBuilder::build()` succeeds even when no `org.kde.StatusNotifierWatcher` service exists on the session D-Bus (vanilla GNOME without AppIndicator, bare tiling WMs). Because `close_to_tray` defaults to `true` and `has_tray()` returns `true`, closing the window hides PromitRGB into a tray with no visible icon to reopen it (only re-launching the binary brings it back).
- **Companion polish:** `Tray::new` does not call `.with_id("promitrgb")` or `.with_title("PromitRGB")`, so StatusNotifier hosts (KDE, Waybar, GNOME AppIndicator) see an empty title and a numeric counter ID (`"1"`).
- **Fix direction:** Probe for `org.kde.StatusNotifierWatcher` on session D-Bus before treating the tray as present (or fall back to quitting on close when no watcher is active), and set `.with_id("promitrgb").with_title("PromitRGB")`.

### Launched OpenRGB cleanup on crash (`ChildGuard`)
- **Where:** `crates/promitrgb-sys/src/lib.rs`, `crates/promitrgb-core/src/server.rs`
- **Issue:** `ChildGuard::new` is a no-op outside Windows (`#[cfg(not(windows))]`). Normal exit still kills a launched server in `LaunchedServer::drop`, but a crash or `SIGKILL` leaves `openrgb` orphaned holding port `6742` and HID handles.
- **Fix direction:** Use `prctl(PR_SET_PDEATHSIG, SIGTERM)` via `CommandExt::pre_exec` on Linux (guarding against the parent-already-exited race by comparing `getppid()`).

### Wake-from-sleep lighting re-apply (`ResumeWatch`)
- **Where:** `crates/promitrgb-sys/src/lib.rs`, `crates/promitrgb/src/shell.rs`
- **Issue:** `ResumeWatch::new` returns `None` outside Windows, so devices that revert to hardware lighting on suspend are not automatically re-applied on wake.
- **Fix direction:** Subscribe to `org.freedesktop.login1.Manager`'s `PrepareForSleep(false)` signal on the system D-Bus (`zbus` is already in `Cargo.lock` on Linux via `ksni`/`ashpd`).

### Game detection (`ProgramWatch`)
- **Where:** `crates/promitrgb-sys/src/programs.rs`, `crates/promitrgb-core/src/games.rs`, `crates/promitrgb/src/ui/games_page.rs`
- **Issue:** `ProgramWatch::new` returns `None` and `SUPPORTED` is `false` outside Windows, so the Games page says so and Add game is disabled. The rules for switching and putting lighting back are shared and need no changes.
- **Fix direction** (from kernel and Steam sources; nothing tried on a real system):
  - **Start:** the kernel's process connector (`NETLINK_CONNECTOR`, `CN_IDX_PROC`), filtered to `PROC_EVENT_EXEC`. Unprivileged since Linux 6.6. It needs `CONFIG_PROC_EVENTS` and the initial user and PID namespaces, so it won't work inside a Flatpak. It's independent of X11 and Wayland.
  - **End:** `pidfd_open` and `poll` on the descriptor (Linux 5.3 or later).
  - **Already running:** one pass over `/proc` for `ProgramEvent::Scanned`.
  - **Fallback** (older kernels, or the connector refused): scan `/proc` every few seconds, only while a listed game is turned on.
  - **Identity:** under Proton, `/proc/<pid>/exe` is Wine's loader, not the game. Steam runs each game under `reaper SteamLaunch AppId=<id> -- ...`: match the app id on that command line and wait on that process, which should cover the whole session. This needs a Steam app id kind in `GameMatch` and `Games::watched_names` generalised beyond file names. Games from outside Steam match by program name.
  - **Adding a game:** `open_programs` lists windows, which Wayland doesn't allow in general. Offer running Steam games and Browse instead; `browse_for_game` also insists on `.exe`.
  - **Not GameMode:** its D-Bus signals (`GameRegistered`, `GameUnregistered`) cover only games started through it.
- **To check on a real desktop:** a native game, a Proton game and a non-Steam game each switch and switch back; a game started before PromitRGB is noticed; CPU use stays at zero during a large build, which starts many processes.

---

## 2. Windowing & Desktop Integration

### Missing Wayland `app_id`, X11 window `icon`, and CSD `window_decorations`
- **Where:** `crates/promitrgb/src/shell.rs` (`window_options`), `crates/promitrgb/build.rs`, `crates/promitrgb/src/ui/title_bar.rs`
- **Issues:**
  - `app_id` is `None`: Wayland compositors rely on `app_id` to match `.desktop` files, dock icons, and window grouping; without it the app gets a generic icon and cannot be pinned.
  - `icon` is `None`: `build.rs` only embeds `promitrgb.ico` on Windows, so X11 taskbars and Alt+Tab show no window icon unless `WindowOptions.icon` is set (RGBA pixels are already rendered by `tray::icon_rgba`).
  - `window_decorations` is `None`: `TitleBar::window_options()` does not request client-side decorations, so SSD-preferring compositors (KDE Plasma, X11 WMs) draw a native title bar stacked above PromitRGB's custom `TitleBar`. Passing `Some(WindowDecorations::Client)` requests CSD where supported while falling back gracefully if refused.

### Custom close button bypasses saving window bounds
- **Where:** `crates/promitrgb/src/ui/title_bar.rs`, `crates/promitrgb/src/shell.rs` (`on_window_should_close`)
- **Issue:** On Linux, `gpui-component`'s `TitleBar` close button calls `window.remove_window()` directly unless `.on_close_window(...)` is set, bypassing `window.on_window_should_close` where `Shell::bounds` is recorded.

### Wayland focus on single-instance relaunch (`XDG_ACTIVATION_TOKEN`)
- **Where:** `crates/promitrgb/src/instance.rs`, `crates/promitrgb/src/shell.rs`
- **Issue:** Launching a second instance sends `"show\n"` over the local socket. On Wayland, a background process cannot raise/focus its window without a fresh `XDG_ACTIVATION_TOKEN` forwarded from the newly launched process (GPUI's `GraphicalEnvironment` exposes an `activation_token` field for this).

### Minor Windows-specific copy & path details
- `crates/promitrgb/src/app.rs` (`path_input` placeholder): Hardcodes `"Path to openrgb-server.exe or OpenRGB.exe"` on all platforms; should show `openrgb-server` / `openrgb` on non-Windows.
- `crates/promitrgb-core/src/server.rs` (`candidate_paths`): Checks `/usr/bin/openrgb` and `/usr/local/bin/openrgb` before `PATH`, but not `/usr/bin/openrgb-server` or `/usr/local/bin/openrgb-server` (still picked up if on `PATH`).
- `crates/promitrgb/src/autostart.rs`: `auto-launch` 0.6 writes `$HOME/.config/autostart/PromitRGB.desktop` (ignores `$XDG_CONFIG_HOME` and embeds `std::env::current_exe()`, which needs care if ever shipped as an AppImage/Flatpak).

---

## 3. OpenRGB, Permissions & Packaging

- **OpenRGB version & fork features:** PromitRGB requires SDK protocol 6 (OpenRGB 1.0/1.1+), while many Linux distros still package OpenRGB 0.9 (protocol 4/5). Stock OpenRGB also lacks our fork's driver fixes (G815) and `excluded_devices` device pausing (pausing degrades gracefully in PromitRGB when unsupported).
- **Device permissions:** Accessing USB HID and SMBus/I2C hardware on Linux requires OpenRGB's udev rules (`60-openrgb.rules`) and `i2c-dev` permissions. If we ever bundle or document building `openrgb-server` on Linux, include udev setup instructions.
- **Desktop assets & releases:** No `.desktop` launcher file, no hicolor icon installation path (`crates/promitrgb/assets/promitrgb.svg` is already in-tree), no Linux job in `.github/workflows/release.yml`, and no user-facing runtime library list in `README.md` (Vulkan, Wayland/X11, `libxkbcommon`, `fontconfig`, `xdg-desktop-portal`).

---

## 4. Already Solid on Linux

- **Config paths & writes:** `$XDG_CONFIG_HOME/promitrgb` fallback to `~/.config/promitrgb` (`crates/promitrgb-core/src/settings.rs`) and PID/counter atomic temp-file renames.
- **Single-instance sockets:** `interprocess::local_socket::GenericNamespaced` uses Linux's abstract Unix socket namespace, so crashes never leave stale `.sock` files on disk.
- **Tray menu mnemonics:** `tray-icon`'s `ksni` backend translates `&&` → `&` and escapes `_` → `__`, so `tray.rs`'s escaping works on both Windows and Linux.
- **Licence checks:** `cargo-deny` evaluates all platform target graphs even on Linux CI.

---

## 5. First-Boot Smoke-Test Checklist

When running PromitRGB on a real Linux desktop for the first time, verify:

- [ ] **Window decorations:** Check CSD vs. SSD on both Wayland (GNOME, KDE) and X11; confirm no double title bar and that drag/double-click/close work.
- [ ] **Tray hide & reopen (`go_headless`):** Close window to tray (`WindowingRequest::Headless`), reopen from tray (`WindowingRequest::Windowed`), and verify controls, theme, and window bounds survive.
- [ ] **Tray-less desktop behavior:** Test closing the window on a session without `StatusNotifierWatcher` (stock GNOME) to confirm whether the app gets stranded.
- [ ] **`--background` startup:** Launch `promitrgb --background` and check whether creating + immediately closing the hidden init window flashes visibly on Wayland.
- [ ] **Single-instance raise:** With PromitRGB hidden or behind another window, run `promitrgb` again and verify whether it raises/focuses on Wayland and X11.
- [ ] **Native file dialogs:** Test preset/profile/layout import and export (`xdg-desktop-portal` via `ashpd`) and confirm default folder and suggested filename.
- [ ] **OpenRGB connection:** Verify connecting to an existing OpenRGB 1.0+ server, auto-launching `openrgb`/`openrgb-server`, and stopping a launched server on exit.
