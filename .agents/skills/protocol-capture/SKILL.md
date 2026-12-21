---
name: protocol-capture
description: Use when settling an OpenRGB SDK protocol 6 ambiguity, recording a new device fixture, or adding codec and replay tests using `promitrgb-dump` and `orgb-fake`.
---

# Protocol Capture & Replay

## Clean-Room Rule

Settle OpenRGB SDK protocol 6 questions strictly from `openrgb/Documentation/OpenRGBSDK.md`, `openrgb/Documentation/RGBControllerAPI.md`, [`docs/protocol-notes.md`](../../../docs/protocol-notes.md), and real wire captures — **never** by reading OpenRGB's C++ source.

## Recording with `promitrgb-dump`

Run from `promitrgb/`:

- **Read-only snapshot** (writes `capture.json` and `controllers.json`):
  ```powershell
  cargo run -p promitrgb-dump -- --addr 127.0.0.1:6742 --out <dir>
  ```
- **Safe write-ACK probe** (re-sends current colours, never calls `SaveMode`; `--only` is required):
  ```powershell
  cargo run -p promitrgb-dump -- --addr 127.0.0.1:6742 --out <dir> --only <name-substr> --probe-writes
  ```
- **Proxy capture** (records traffic between another SDK client and the server into `proxy-capture.json`):
  ```powershell
  cargo run -p promitrgb-dump -- proxy --listen 127.0.0.1:6743 --addr 127.0.0.1:6742 --out <dir>
  ```

## Sanitising Fixtures

Before placing any recorded file in `fixtures/`:
- Redact hardware serial numbers (and any sensitive machine/USB path identifiers) in `controllers.json` and committed `capture.json` files.
- Keep raw unredacted captures outside the repository.

## Updating Notes & Tests

1. Record newly settled wire behaviour in [`docs/protocol-notes.md`](../../../docs/protocol-notes.md) and remove resolved entries from **Still open**.
2. Add codec assertions in `crates/orgb-proto/tests/doc_vectors.rs` or `roundtrip.rs`.
3. Add or update replay/integration tests in `crates/orgb-fake`, `crates/orgb-client/tests/client.rs`, or `crates/promitrgb-core/tests/live.rs`.
4. Verify:
   ```powershell
   cargo test -p orgb-proto -p orgb-client -p promitrgb-core
   ```
5. Check `git status` and diffs before committing to confirm no unredacted captures are staged.
