# PromitRGB — Repository Agent Guide

Guidelines and architectural invariants for AI agents working in the `promitrgb` repository.

## Non-Negotiable Guardrails

1. **Clean-room MIT boundary (`openrgb/` is off-limits when editing Rust code):**
   - PromitRGB is MIT-licensed; the `openrgb/` submodule is GPL-2.0-or-later and runs strictly as a separate process over TCP.
   - **Never** read, grep, or copy C++ source files inside `openrgb/` to answer protocol or behaviour questions for PromitRGB's Rust crates.
   - Protocol questions are settled from OpenRGB's published docs (`openrgb/Documentation/OpenRGBSDK.md`, `openrgb/Documentation/RGBControllerAPI.md`), [`docs/protocol-notes.md`](docs/protocol-notes.md), and packet captures recorded with `promitrgb-dump`.
2. **Dependency licences:**
   - Permissive licences, MPL-2.0, and LGPL are allowed; **GPL and AGPL crates are forbidden**.
   - Keep [`deny.toml`](deny.toml) and [`about.toml`](about.toml) allow-lists identical. Any LGPL dependency must also be documented in [`THIRD_PARTY.md`](THIRD_PARTY.md).
3. **No `unsafe` code:**
   - Workspace lint `unsafe_code = "forbid"` applies everywhere except the isolated OS-shim module in `crates/promitrgb-sys`.
4. **Hardware flash safety:**
   - Never send `SaveMode` (`Command::SaveMode` / `ClientPacket::SaveMode`) automatically, on connect, or from tests/scripts. Writing to onboard flash wears hardware memory and must only happen after explicit user confirmation (`confirm_save_to_device`).

## Workspace Map

| Path | Responsibility |
| --- | --- |
| `crates/orgb-proto` | Sans-IO protocol 6 wire codec (`FrameDecoder`, `ClientPacket`, `ServerPacket`, `Controller` model). No sockets or threads. |
| `crates/orgb-client` | Blocking `std::net` TCP client + reader thread, handshake, serialized request/response matching, and server notifications. |
| `crates/orgb-fake` | Real localhost TCP fake server for tests; replays captures and simulates stock vs. fork OpenRGB behaviour. |
| `crates/promitrgb-core` | UI-free domain logic: `DeviceStore`, `LiveBackend` & `MockBackend`, `Lighting` layer stack, undo `History`, layouts, presets, profiles, bundles, drivers, device settings, and JSON Schemas. |
| `crates/promitrgb-sys` | Minimal OS FFI (`ChildGuard` job object, `ResumeWatch` sleep/Modern Standby wake notifications and `ProgramWatch` game detection, all Windows-only so far). |
| `crates/promitrgb` | GPUI desktop app (`gpui-kit` 1.0), single-instance IPC, system tray, autostart, and functional UI views in `src/ui/`. |
| `crates/promitrgb-dump` | CLI packet recorder and TCP proxy for generating fixtures in `fixtures/`. |
| `openrgb/` | Git submodule of our OpenRGB fork (`promit` branch), built on Windows as headless `openrgb-server.exe`. |

See [`docs/architecture.md`](docs/architecture.md) for data flows, threading, and state invariants, and [`docs/file-formats.md`](docs/file-formats.md) for persisted JSON formats.

## Build, Check & Regeneration Commands

Run from `promitrgb/`:

```powershell
# Full CI check suite (fmt, clippy -D warnings, tests, cargo-deny), skipping C++ OpenRGB build:
.\scripts\build.ps1 -SkipOpenRGB -Check -CargoProfile debug

# Release build (copies openrgb-server.exe into target\release\openrgb\):
.\scripts\build.ps1 -SkipOpenRGB
```

Individual Cargo checks:
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-features --all-targets -- -D warnings`
- `cargo test --workspace --all-features`
- `cargo deny check licenses bans sources`

**Generated files enforced by tests:**
- **JSON Schemas (`docs/schemas/*.schema.json`):** Generated from Rust types via `schemars`. After changing `PresetFile`, `ProfileBundle`, `LayoutFile`, or types they contain, regenerate with:
  `PROMITRGB_UPDATE_SCHEMAS=1 cargo test -p promitrgb-core schemas`
  Also update JSON examples in [`docs/file-formats.md`](docs/file-formats.md) (`example_files_match_their_schemas` parses every ```` ```json ```` block in that file).
- **Windows executable icon (`crates/promitrgb/assets/promitrgb.ico`):** Checked against `assets/promitrgb.svg` by `the_ico_file_matches_the_mark`. Regenerate after editing `promitrgb.svg`:
  `cargo test -p promitrgb write_ico_file -- --ignored`

## Architectural & GPUI Pitfalls to Avoid

- **Centralised styling:** Never scatter magic pixel sizes or hardcoded hex colours in `src/ui/*.rs`. Component colours come from `cx.theme()` ([`crates/promitrgb/themes/promitrgb.json`](crates/promitrgb/themes/promitrgb.json)); keyboard/LED-specific colours live in `DeviceColors::from_theme` and layout constants live in [`crates/promitrgb/src/ui/style.rs`](crates/promitrgb/src/ui/style.rs). LED colours are data and are drawn untinted (`style::led`).
- **Tray / Window lifecycle (`WindowParts`):** When `close_to_tray` is on, closing the window drops the GPUI `Window` (and switches to headless mode to stop vsync wakeups) while `PromitApp` stays alive in `Shell`. Every window-bound `Entity` (`InputState`, `SliderState`, `ColorField`) and window subscription **must** live in `WindowParts` and be recreated in `PromitApp::attach_window`.
- **No `InputState::set_value` on passive readouts:** In `gpui-kit`, programmatically calling `InputState::set_value` scrolls the parent scroll container to bring that input into view. Readouts that update when clicking keys or dragging sliders (like hex/HSV colour values or integer device settings) must render as plain `div`s and swap to `Input` only when clicked.
- **No side effects or disk I/O in `render`:** Keep `src/ui/*.rs` render functions pure (`&PromitApp` where possible). Load `DeviceFile`s when devices appear or are selected, not lazily inside view rendering.
- **`#[test]` shadowing in `crates/promitrgb`:** `use gpui_kit::*;` imports GPUI's `test` macro. Inside `#[cfg(test)] mod tests` in `crates/promitrgb`, import specific items (`use super::{...};`) instead of `use super::*;`.
- **Device & preset identity stability:**
  - OpenRGB's `dev_id: u32` only lasts for a single TCP connection (`reapplied` and `direct_requested` must be cleared on disconnect).
  - Persistent identity uses `DeviceKey` (`vendor` + `name` + `serial`, falling back to `location` only when `serial` is empty).
  - **Never write raw serial numbers or USB locations into files** (`devices/*.json`, `profiles/*.json`, or exported bundles) — use `DeviceRef` (`vendor`, `name`, and `DeviceKey::id()`). Do not alter `DeviceKey::id()`'s canonical hash format, or existing user files will break.
  - Profiles reference presets by `preset_id` (GUID from `promitrgb_core::ids::new_id`), keeping the preset's name only for human readability.
