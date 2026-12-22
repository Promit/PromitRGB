# PromitRGB Architecture

Current architecture of the PromitRGB workspace. For external JSON file schemas see [`file-formats.md`](file-formats.md); for SDK wire observations see [`protocol-notes.md`](protocol-notes.md).

## Process & Crate Boundaries

```text
┌──────────────────────────────────────────────────────────────────────┐
│ openrgb-server (separate process, GPL-2.0-or-later)                  │
└───────────────────────────────▲──────────────────────────────────────┘
                                │ TCP (OpenRGB SDK Protocol 6, port 6742)
┌───────────────────────────────▼──────────────────────────────────────┐
│ promitrgb process (MIT)                                              │
│                                                                      │
│  ┌─────────────┐   frames   ┌─────────────┐                          │
│  │ orgb-proto  │◄──────────►│ orgb-client │ (reader thread + Mutex)  │
│  └─────────────┘            └──────▲──────┘                          │
│                                    │ blocking calls & Event channel  │
│  ┌─────────────────────────────────▼──────────────────────────────┐  │
│  │ promitrgb-core                                                 │  │
│  │  • LiveBackend / MockBackend worker thread + Command coalescer │  │
│  │  • DeviceStore, DeviceKey / DeviceRef                          │  │
│  │  • Lighting layer stack, Selection, undo History               │  │
│  │  • LayoutSources (LayoutFiles → StandardKeyboard → Grid/Strip) │  │
│  │  • Presets, Profiles, ProfileBundles, Drivers, DeviceSettings  │  │
│  └─────────────────────────────────▲──────────────────────────────┘  │
│                                    │ BackendHandle (mpsc + waker)    │
│  ┌─────────────────────────────────▼──────────────────────────────┐  │
│  │ promitrgb (GPUI + gpui-kit)         ┌───────────────────────┐  │  │
│  │  • Shell (tray, headless/windowed)  │ promitrgb-sys (Win32) │  │  │
│  │  • PromitApp + WindowParts          │ ChildGuard, Resume    │  │  │
│  │  • ui/* functional region views     └───────────────────────┘  │  │
│  └────────────────────────────────────────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────────┘
```

## Threading & Communication

PromitRGB uses **no async runtime** (like Tokio) for networking:
1. **`orgb-client` reader thread:** reads bytes from `TcpStream`, feeds `FrameDecoder`, routes responses to a waiting `Client::request` via `Condvar` (serialized by `request_lock`, handling OpenRGB's trailing ACKs and ACK-only unknown-device replies), and pushes asynchronous server notifications (`DeviceListUpdated`, `SignalUpdate`, `DetectionProgress`, etc.) to an `mpsc` channel.
2. **Backend worker thread (`LiveBackend` or `MockBackend`):**
   - Owns the `Client` (and `LaunchedServer`, wrapped in `promitrgb_sys::ChildGuard` so a crash still terminates a server PromitRGB launched).
   - A small forwarder thread relays `orgb_client::Event`s and sends `Command::Wake` into the worker's command channel so the worker sleeps with zero polling when idle.
   - Drains bursts of UI `Command`s via `next_batch` and `coalesce`: consecutive `SetColors` for the same device (or `SetDeviceSetting` for the same key) collapse to the latest value, **never reordering across a mode change**, and pacing `SetColors` writes to `MIN_WRITE_INTERVAL` (~60 Hz).
   - Emits `BackendEvent`s through an event-relay thread that invokes a `Waker` callback.
3. **GPUI main thread (`PromitApp`):**
   - `BackendHandle::set_waker` signals a bounded `async_channel::bounded::<()>(1)` watched by a GPUI foreground task (`_poll`), calling `poll_backend` to drain `BackendEvent`s into `DeviceStore` and trigger `cx.notify()`.

## State Model: Devices, Layers, Presets & Profiles

- **Session vs. persistent device identity:**
  - `Device.id` (`u32`) is OpenRGB's controller ID for the current TCP connection only. `PromitApp::reapplied` and `direct_requested` track `u32` IDs and clear on disconnect.
  - `DeviceKey` (`vendor`, `name`, `serial`, or `location` when `serial` is empty) identifies hardware across runs.
  - `DeviceRef` (`id: DeviceKey::id()`, `vendor`, `name`) is what disk files store so serial numbers and USB paths are never written to JSON.
- **Per-key colour stack (`promitrgb_core::edit::Lighting`):**
  - Priority from bottom to top: `base: Color` → `groups: Vec<Group>` (in user order, `visible == true`) → `individual: BTreeMap<usize, Color>`.
  - `Lighting::simplify()` strips individual overrides that match the underlying layer colour.
  - `Lighting::flatten(led_count)` produces the `Vec<Color>` sent via `Command::SetColors`.
  - `DeviceEditor` wraps `Lighting`, `Selection`, `active_group`, and a 200-step `History<Lighting>`. Picker drags within 600 ms (`DRAG_MERGE`) and single paint-tool strokes merge into one undo step via `change_continuous`.
- **Per-device file (`<config>/devices/<stem>.json` → `DeviceFile`):**
  - Stores `palette` (saved + recent swatches) and `DeviceLighting`:
    - `groups: Vec<GroupDef>`: **group key membership belongs to the device** and is shared across all its presets. Deleting or editing a group's keys updates every preset via `DeviceLighting::lighting_for`. Each `Preset` stores its own group colours, order, and visibility.
    - `presets: Vec<Preset>`: named snapshots with stable GUIDs (`Preset.id`), optional `ModeSnapshot` (resolved by mode name and clamped to current hardware ranges), `Lighting`, and `settings` (device-specific settings like DPI/polling rate).
    - `active: Option<String>`: name of the active preset.
    - `current: Option<Preset>`: debounced working state (saved every 500 ms via `save_soon` and flushed on quit/reconnect), re-applied automatically when the device connects (`reapply_on_connect`) or after system wake (`reapply_after_wake`).
- **Profiles (`<config>/profiles/*.json` → `Profiles`):**
  - A `Profile` holds no colours of its own; each `ProfileEntry` maps a `DeviceRef` to a `preset_id` (plus the last-seen preset name for readability).
  - Applying a profile applies each ready device's preset, leaving unlisted, disconnected, or paused devices untouched.
  - Profile creation runs as an in-page draft (`PromitApp::new_profile`): nothing is written to disk until **Create** is clicked, which saves any `"Current lighting (new preset)"` entries onto their devices first.
  - Sharing a profile uses `ProfileBundle` (`*.promitrgb-profile.json`), which embeds each device's full `Preset` (with group LEDs expanded) and handles duplicate IDs via Overwrite or Preserve.

## Games

While a listed game runs, its profile is on; afterwards the lighting goes back.

- **Detection (`promitrgb_sys::ProgramWatch`):** reports `Scanned` (once, first), `Started` and `Ended` for programs with the listed file names. On Windows it is a thread asleep in `MsgWaitForMultipleObjectsEx`:
  - Start: an out-of-context `EVENT_SYSTEM_FOREGROUND` hook, so a game counts as started when its window first comes to the front. Process-start events would need administrator rights. Nothing is loaded into the game.
  - End: a wait on the process handle. If the system refuses that access, the process is checked whenever another window comes to the front.
  - The thread exists only while a listed game is turned on. Other systems have no detector yet; see [`linux-notes.md`](linux-notes.md).
- **Rules (`promitrgb_core::games`, no OS code):** `Games` (`<config>/games.json`) is the list, `Running` the matching processes in start order, and the last one started with a usable profile counts. A game runs while any of its processes does.
- **Putting lighting back (`GameSession`, `<config>/game-session.json`):** for each device the profile changed, what it showed before and what the profile put on it.
  - A device that shows anything else when the game ends was changed by the user and is left alone, as is one the user applied a profile to.
  - Going straight from one game to another keeps the lighting from before the first.
  - The file outlives a crash; devices not connected yet are put back when they connect.
- **`PromitApp::sync_game_lighting`** brings devices in line with those rules. It runs when a game starts or ends (`AFTER_END`, 5 s, after the end), the list changes, or devices connect.

## Layout & Multi-Zone Pipeline

`promitrgb_core::layout::layout_with` resolves a `DeviceLayout` (rectangles in key units where `1.0` = standard 1u key pitch) from the first matching `LayoutSource`:
1. **`LayoutFiles`** (`<config>/layouts/*.json`): hand-authored key rectangles matched by `vendor`, `name`, `led_count`, and optional `physical` (`ansi`/`iso`), with optional background image and key opacity.
2. **`StandardKeyboard`**: matches controllers (or a primary zone) with ≥40 standard OpenRGB `"Key: ..."` names, placing ANSI/ISO geometry plus macro `G1..Gn` keys, media keys, and logos. Non-board zones (underglow, light bars) become separate `Block`s.
3. **`MatrixGrid`**: uses OpenRGB's 2D `MatrixMap` cells per zone.
4. **`LedStrip`**: wraps linear zones at 20 LEDs (`STRIP_WRAP`), or lays out single-LED zones side by side with zone labels.

When a layout produces multiple `Block`s, `ui::device_page` renders a `TabBar` (`zone_tabs`) and slices the active zone with `DeviceLayout::block_only(tab)`. Resizable zones (`ZoneFlags::MANUALLY_CONFIGURABLE_SIZE*`) expose an explicit LED count input (`zone_size.rs`).

## Pausing Devices & Driver Management

- **Drivers (`drivers.rs`):** reads/modifies OpenRGB's `Detectors.detectors` settings map (requires `SUPPORTS_SETTINGSMANAGER | LOCAL_CLIENT`), grouping ~2,000 detectors by brand (`promitrgb_core::drivers::by_brand`) in a virtualized `uniform_list`, and triggers `RequestRescanDevices` once on "Apply and rescan".
- **Pausing (`pausing.rs`):** writes `Detectors.excluded_devices` (supported by PromitRGB's OpenRGB fork) and rescans so OpenRGB closes its HID handles, letting other software control the device. If the server still lists the device after rescanning (stock OpenRGB), PromitRGB rolls back the list and marks per-device pause unsupported for that connection.

## Shell, Tray & Headless Mode

`shell.rs` manages the `Global` `Shell`:
- Single-instance enforcement (`instance.rs`) uses a per-user, per-config-dir local socket (`interprocess`); launching PromitRGB a second time sends `"show\n"` to bring the existing window forward.
- When `close_to_tray` is enabled and a system tray exists (`tray.rs`), closing the window stores `WindowBounds`, drops the window, and calls `cx.request_windowing(WindowingRequest::Headless)` so GPUI releases its graphics session and stops its vsync loop while idle in the tray. Reopening reconnects windowing and calls `PromitApp::attach_window` to rebuild `WindowParts`.
