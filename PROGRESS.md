# PromitRGB progress

Working log for the unsupervised build. The plan is `../docs/promitrgb-plan.md` and the run rules are `../docs/run-rules.md` (both in the PromitRGB folder, outside this repo).

**Status:** complete as far as it can go without Promit. M0–M10 are done. The plan's remaining "Later" items (Profiles, Games, other device types) need his design decisions or hardware the run may not touch; see Deferred and Questions.

## How to check the tree

`scripts/build.ps1 -Check` builds everything (OpenRGB too, on Windows) and runs the checks below, as CI does; `-Package` makes the release zip. The commands on their own:

```
cargo fmt --all --check
cargo clippy --workspace --all-features --all-targets
cargo test --workspace --all-features
cargo deny check licenses bans sources
```

File formats are documented in `docs/file-formats.md`; the JSON Schemas in `docs/schemas/` are generated from the Rust types. After changing a file type, regenerate them with `PROMITRGB_UPDATE_SCHEMAS=1 cargo test -p promitrgb-core schemas` (a test fails until you do).

## Milestones

| Milestone | Branch | State | Notes |
| --- | --- | --- | --- |
| M0 Protocol codec | `m0-codec` | Done, tag `m0` | `orgb-proto`: every documented protocol 6 packet, both directions; 22 tests |
| M1 Client and dump | `m1-client` | Done, tag `m1` | `orgb-client` (blocking, threads), `orgb-fake` (fake server), `promitrgb-dump`; real G815 captures in `fixtures/`; live smoke test passed |
| M2 App skeleton and themes | `m2-app` | Done, tag `m2` | `promitrgb-core` (UI-free state, mock backend), `promitrgb` app: activity bar, device list, device and settings pages, status bar, themed title bar; PromitRGB Light/Dark + System |
| M3 Live connection | `m3-live` | Done, tag `m3` | `LiveBackend`: find server, else launch OpenRGB `--server` (no window), reconnect, follow notifications; stops only a server it started. Verified with the real G815 both ways |
| M4 Keyboard view | `m4-keyboard` | Done, tag `m4` | `layout.rs`: standard ANSI/ISO keyboard by key name, matrix grid and LED strip fallbacks; GPUI keyboard view scaled to fit; ANSI/ISO toggle per device |
| M5 Editing and palette | `m5-editing` | Done, tag `m5` | Base + individual colours, click/Ctrl-click selection, picker, colours in use (Ctrl-click selects, then painting replaces everywhere), saved colours per device, recents, undo/redo with shortcuts. Verified on the G815 |
| M6 Layers and modes | `m6-layers` | Done, tag `m6` | Groups in a priority stack (show/hide, reorder, add/remove keys, delete), mode switching with speed, direction and mode colours. Verified on the G815 |
| M7 Presets | `m7-presets` | Done, tag `m7` | Presets per device (switch, save, new, rename, delete), shared group membership, working state kept between runs and re-applied when the device connects. Verified on the G815 |
| M8 Polish | `m8-polish` | Done, tag `m8` | Server settings (address, OpenRGB path, auto-start, reconnect), a screen explaining why no devices show, group renaming, drag selection |
| M9 Crash safety | `m9-job-object` | Done, tag `m9` | A server PromitRGB starts now ends when PromitRGB does, even on a crash (Windows job object). Verified by killing PromitRGB with the G815-only server running |
| M10 Layout files | `m10-layout-files` | Done, tag `m10` | Hand-made keyboard drawings in `<config>/layouts/*.json` (from the plan's Later list): key rectangles by LED name, optional background image and key opacity; "Save as layout file" exports the generated layout to start from; Settings lists files and errors |

## Decisions made during the run

Choices the plan didn't settle, made so work could continue. All are easy to revisit.

- **Codec scope:** `orgb-proto` decodes protocol 6 only, as planned. Unknown packet IDs and enum values are kept rather than rejected, so a newer server doesn't break the client.
- **Hostname packets (54, 55):** undocumented; assumed to be NUL-terminated strings. See `docs/protocol-notes.md`.
- **`data_size`:** the encoder counts the field's own 4 bytes; the decoder accepts either convention until a capture settles it.
- **Serde:** `orgb-proto` has an optional `serde` feature so the device model can be loaded from JSON fixtures (for `MockBackend` and tests).
- **Client API:** blocking calls on a reader thread, as planned. Requests are serialised (the protocol has no request IDs). The server ACKs everything, so ACKs arrive as events; an ACK that arrives while a request is still waiting means "no response" (unknown device).
- **Client flags:** PromitRGB announces only RGBController support for now. Announcing profile-manager support would oblige it to ACK `PROFILE_ABOUT_TO_LOAD` before the server continues (implemented, but off until Profiles exist).
- **Test server:** `orgb-fake` is a real TCP server on 127.0.0.1 that mirrors the captured server's behaviour; tests replay the real captures against it.
- **OpenRGB for testing:** our build runs with its own config folder, `local/openrgb-config/` in the PromitRGB folder, generated by `scripts/make-g815-config.py`. It disables all 2,029 detectors in our OpenRGB tree except the G815's. Verified from OpenRGB's log: only the G815 was registered. OpenRGB still enumerates I2C *buses* at startup (AMD ADL, NVIDIA NvAPI; PawnIO isn't installed); no detector touches a device on them. The server listens on 127.0.0.1 only.

- **UI stack:** `gpui-kit` 1.0 (one dependency; it pins its GPUI snapshot and re-exports GPUI and gpui-component). Icons are Lucide (ISC); extra ones PromitRGB uses are copied into `crates/promitrgb/assets/icons`.
- **Layout:** one sidebar (like Claude Desktop): Devices, Profiles and Games as headed sections with their items under them, Settings across the bottom; then the page and the status bar. The activity bar was folded into it on 2026-12-17 at the user's request. The title bar is drawn by the app so it follows the theme.
- **Look:** warm neutral greys (the cue taken from Claude's apps) with an indigo accent. All colours are in `crates/promitrgb/themes/promitrgb.json`; sizes and the keyboard-view colours are in `crates/promitrgb/src/ui/style.rs`.
- **Logic out of views:** `promitrgb-core` holds devices, backend commands and events, and settings, and is tested without a window. Views are functions per window region (`ui/activity_bar.rs`, `side_panel.rs`, `page.rs`, `status_bar.rs`, `title_bar.rs`), so any of them can be redesigned alone.
- **Backends run on threads:** the UI sends `Command`s and drains `BackendEvent`s every 16 ms. Bursts of colour writes to one device are coalesced so only the latest is sent, but never across a mode change.
- **Device identity:** vendor + name + serial (location only when there's no serial), so per-device files survive reconnects and changed controller IDs.
- **Settings folder:** `%APPDATA%\PromitRGB` (macOS: Application Support; Linux: XDG config). `PROMITRGB_CONFIG_DIR` overrides it; my test runs use `local/promitrgb-config`.
- **Licences:** 0BSD added to the allow-list (used by `enum-iterator`, a gpui-kit dependency). All crates are `publish = false`.

- **Launching OpenRGB:** only when nothing answers at the configured address and `launch_server` is on (default). Looks for `openrgb_path` from settings, then the usual install folders, then PATH. Arguments: `--server --server-host <ip> --server-port <port>` plus `openrgb_args` from settings. On Windows it starts with no console window.
- **Stopping it:** the backend keeps the child process handle and kills exactly that process when the app quits (closing the window quits). A server that was already running is never stopped. Checked against our OpenRGB build in both cases.
- **After a mode change** the live backend re-reads that device, so the UI is right even if a server doesn't send a description update.

- **Keyboard drawing:** the G815's matrix map doesn't match physical key positions (columns drift between rows), so keyboards whose LEDs mostly carry OpenRGB's standard key names are drawn from a built-in full-size ANSI/ISO geometry instead. G-keys go in a column on the left, media keys above the number pad, the logo top left, other extras top right. Other devices use the matrix map as a grid, or a row of LEDs per zone. All of it is behind a `LayoutSource` trait, so user layout files can slot in ahead later.
- **ANSI vs ISO:** a per-device toggle on the device page (default ANSI); keys that only exist on the other shape are hidden but keep their colours.

- **Editing model:** each device has a base colour plus individual key colours (`promitrgb_core::edit`). Editing starts from the device's current colours (most common colour becomes the base). With nothing selected, painting sets the base colour.
- **Replace everywhere:** Ctrl-click a colour in use selects every key showing it; painting while that selection stands replaces the colour in the model (base stays base) rather than giving those keys individual colours.
- **Undo:** per device, 200 steps. Picker changes less than 0.6 s apart merge into one step, so a drag is one undo.
- **Per-device file:** `<config>/devices/<name>-<hash>.json` holds the saved and recent colours, group definitions, presets and the working state.
- **Writes:** every change sends the full colour list; the backend coalesces bursts. A device not in its per-LED mode is switched to it once, on the first edit.
- **UI test driving:** `scripts/drive-promitrgb.ps1` (outside the repo) posts clicks, drags, wheel scrolls, typing and Enter straight to PromitRGB's window and screenshots it; nothing else on the desktop receives input. It can't hold Ctrl or Shift (GPUI reads those from the real keyboard state), so those gestures are covered by unit tests only.
- **Layers:** the stack shows top to bottom: individual keys (always on top), groups in priority order, base colour. Making a group from a selection removes those keys' individual colours so the group shows. Clicking a group selects its keys and points the picker at the group's colour; clicking a key leaves group editing.
- **Modes:** switching mode sends the mode as OpenRGB describes it and is never saved to the device. Returning to a per-key mode re-sends the edited colours. In modes with their own colour (Static, Breathing) the picker and palette set that colour and the keyboard previews it on every key; other modes show what OpenRGB reports, and key editing is off.
- **Speed slider** is "slow → fast" whatever the device's numbers are (the G815 counts down from 200 to 10). It sends on release, not while dragging.
- **Presets:** the device page has a preset row: a dropdown to switch, Save into the active preset, New from the current lighting, Revert (shown when changed since saved; Ctrl+Z undoes it), Rename, Delete, Export… and Import…. A dot after the name marks a preset changed since saved.
- **Working state is always kept:** every change is written (at most twice a second, and on exit) to the device file as `current`, so nothing is lost without saving a preset. On connect, each device with a saved working state gets it re-applied; a fresh OpenRGB doesn't keep Direct colours, so this is what brings a keyboard's lighting back.
- **Group membership is per device:** each preset keeps its own group colours, order and on/off. A group made later shows up hidden in older presets; deleting a group removes it from all of them.
- **Modes in presets** are found by name and kept within the device's current ranges, so a preset survives OpenRGB reordering modes.
- **Server settings** live on the Settings page. "Apply and reconnect" saves them and starts a new connection; a server PromitRGB started is stopped first, others are left running. Extra OpenRGB arguments stay file-only (`openrgb_args` in settings.json), since splitting a single text field into arguments is error-prone with paths.
- **No devices:** the Devices page says why (connecting, starting OpenRGB, detecting, nothing found, or can't reach OpenRGB with the reason) and links to the server settings.
- **Drag selection** starts on the keyboard's chassis (between keys), so clicking keys is unchanged. Ctrl or Shift adds to the selection.
- **Renaming:** the Rename button for a preset (the old name starts selected), double-click for a group. Enter or clicking away saves; a blank or taken preset name is ignored. Group renames are undoable.
- **Unsafe code** stays forbidden across the workspace. The one place that needs it, the Windows job object, is in its own small crate (`promitrgb-sys`), which denies unsafe code except in that module. It uses `windows-sys`, which was already in the dependency tree.
- **Layout files** match a device by vendor, name and LED count (not serial), so one file serves every keyboard of that model; `physical` limits it to ANSI or ISO. LEDs the file doesn't place are hidden, unknown LED names are skipped with a log line, and an unreadable file is listed on the Settings page without stopping the others. Files load at start and on "Reload layout files"; there's no folder watching yet. The background image is stretched to the layout's width × height; any format GPUI's `img` reads (PNG, JPEG and others) works.

## Deferred

- **Crash safety off Windows:** `ChildGuard` does nothing on other platforms yet (Linux would use `PR_SET_PDEATHSIG`; macOS has no direct equivalent).
- **Brightness** isn't shown: the G815 reports no brightness range. The control exists in `ModeControls` and needs a slider when a device has one.
- **Per-zone modes** aren't in presets (no zone modes in the UI yet).
- **Drag to reorder** layers: up/down buttons for now.
- **Zones** (`SetZoneMode`, zone-level modes) aren't exposed; the G815 has one zone per area and doesn't need them.
- **Edits made by another client** while PromitRGB is editing a device are overwritten by PromitRGB's next change; the editor doesn't re-read the device once editing has started.
- **A layout editor** (dragging keys on screen) isn't planned; layout files are edited as text for now.
- **Escape doesn't cancel a rename** (it saves on blur); a cancel needs an input-level key binding.
- **Brush dot as the cursor:** hide the system pointer over the keyboard in Paint mode and draw a large brush-colour dot instead. GPUI can't keep the pointer hidden, so this needs per-platform code (Windows `ShowCursor` in `promitrgb-sys`, others later). Promit chose to revisit it later rather than add platform code this early. For now: the arrow, a small brush dot beside it, and the hovered key previewed in the brush colour.
- **Screenshot helper is Windows-only** (`scripts/screenshot-window.ps1`, outside the repo). Captures only PromitRGB's window.

## OpenRGB issues noticed

Nothing yet.

## Questions for Promit

None block the work. These are judgement calls made during the run that are cheap to change:

1. ~~Clicking a modified preset goes back to its saved version~~ Settled: presets are a dropdown, with a separate Revert button (choosing the active preset in the dropdown also reverts).
2. **Layout of the device page:** header, preset row, mode row, keyboard, then one panel with colour, palette and layers side by side. The layers column could instead be a right-hand sidebar, which would keep the keyboard and layers visible together on shorter windows.
3. **Working state is saved and re-applied automatically**, even without saving a preset. Some people may expect unsaved changes to be dropped on exit.
4. **The keyboard preview in Static/Breathing** shows the mode colour on every key, an approximation of what the device does. Animated modes (Cycle) show OpenRGB's last per-key report, which doesn't match the device.
