# PromitRGB progress

Working log for the unsupervised build. The plan is `../docs/promitrgb-plan.md` and the run rules are `../docs/run-rules.md` (both in the PromitRGB folder, outside this repo).

**Status:** in progress. Current milestone: M1.

## How to check the tree

```
cargo fmt --all --check
cargo clippy --workspace --all-features --all-targets
cargo test --workspace --all-features
cargo deny check licenses bans sources
```

## Milestones

| Milestone | Branch | State | Notes |
| --- | --- | --- | --- |
| M0 Protocol codec | `m0-codec` | Done, tag `m0` | `orgb-proto`: every documented protocol 6 packet, both directions; 22 tests |
| M1 Client and dump | `m1-client` | Next | |
| M2 App skeleton and themes | | | |
| M3 Live connection | | | |
| M4 Keyboard view | | | |
| M5 Editing and palette | | | |
| M6 Layers and modes | | | |
| M7 Presets | | | |

## Decisions made during the run

Choices the plan didn't settle, made so work could continue. All are easy to revisit.

- **Codec scope:** `orgb-proto` decodes protocol 6 only, as planned. Unknown packet IDs and enum values are kept rather than rejected, so a newer server doesn't break the client.
- **Hostname packets (54, 55):** undocumented; assumed to be NUL-terminated strings. See `docs/protocol-notes.md`.
- **`data_size`:** the encoder counts the field's own 4 bytes; the decoder accepts either convention until a capture settles it.
- **Serde:** `orgb-proto` has an optional `serde` feature so the device model can be loaded from JSON fixtures (for `MockBackend` and tests).

## Deferred

Nothing yet.

## OpenRGB issues noticed

Nothing yet.

## Questions for Promit

None yet.
