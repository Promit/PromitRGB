# OpenRGB SDK protocol notes

Our own notes on the OpenRGB SDK protocol, version 6. The codec in `crates/orgb-proto` is written from OpenRGB's published documentation only:

- `Documentation/OpenRGBSDK.md` (packet layouts)
- `Documentation/RGBControllerAPI.md` (enum values, flags, colour format, update reasons)

Where the documentation is silent or ambiguous, we settle it by observing what a real server does (captures with `promitrgb-dump`), never by reading OpenRGB's source code. Each open question below records what we assumed and how it was settled.

## Supported servers

OpenRGB 1.0 and 1.1 both report protocol 6, and the SDK doc and its packet list are unchanged between the 1.1 release and current `master`. PromitRGB speaks protocol 6 only.

## Settled by the documentation

- **Byte order:** little-endian throughout (the doc's tables use C types; captures confirm).
- **Colours:** `RGBColor` is a `u32` in `0x00BBGGRR` form (RGBController API doc), so the bytes on the wire are R, G, B, 0.
- **Strings in blocks:** `u16` length that counts the trailing NUL, then the bytes and the NUL. The device `configuration` string uses a `u32` length.
- **Strings as whole payloads** (names, profile names, JSON): the bytes and a NUL; the packet size gives the length.
- **Matrix maps:** a `u16` byte length (0 when there's no map) covering height, width and the cells, so it's `8 + 4 * height * width`. Empty cells are `0xFFFFFFFF`. Cell values are LED indexes within the zone.
- **Removed in protocol 6:** `mode_value` and `led_value`. An LED is only its name.
- **Device IDs:** protocol 6 uses unique controller IDs from the controller count response, not list indexes.

## Settled by capture

Captured on 16 Dec 2026 from our OpenRGB build (`promit` branch, reports itself as "OpenRGB 1.1+ (git148)") with only the G815 enabled. The captures are in `fixtures/` (serial number redacted) and the replay tests in `crates/orgb-client/tests/client.rs` check the codec and the fake server against them.

| Question | Answer |
| --- | --- |
| Does `data_size` count its own 4 bytes? | **Yes**, in everything the server sends (controller data, profile list, signal updates). Our encoder does the same, and re-encoding every captured server packet reproduces the server's bytes exactly. |
| Does the server ACK client packets? | **Yes, every one**, including requests and `SET_CLIENT_NAME`. The ACK comes **after** the response when there is one. |
| Handshake order | Client sends the version request; the server answers with its version, then `SET_SERVER_NAME`, then the ACK. Client name gets an ACK. Client flags get `SET_SERVER_FLAGS`, then the ACK. |
| Request for an unknown controller ID | **Only an ACK (status OK)**, no response. The client treats "ACK before response" as "no such controller". |
| Write packets (`UPDATELEDS`, `UPDATESINGLELED`) | ACK, then `RGBCONTROLLER_SIGNALUPDATE` (reason `UpdateLeds`, all colours) sent to every client, **including the one that made the change**. |
| `UPDATELEDS` with the wrong number of colours | ACK with status OK; no error is reported. The client must get the count right itself. |
| `SIGNALUPDATE` layout | `data_size` (counts itself), reason, then for `UpdateLeds` a `u16` count and colours. Descriptions for other reasons are assumed to follow directly (not yet captured). |
| Controller unique IDs | Start at 0. |

## Still open

| Question | What the codec assumes |
| --- | --- |
| `SET_CLIENT_HOSTNAME` (54) and `SET_SERVER_HOSTNAME` (55) payloads (undocumented) | NUL-terminated string, like the name packets |
| `SIGNALUPDATE` for reasons other than `UpdateLeds` | Reason, then the Device Data block directly |
| `GET_LOG_BUFFER` response | Not modelled; arrives as `LOGGED_ENTRY` packets or `Unknown` |
| `i2c_smbus_info` entry layout | Kept as raw bytes (not needed) |

## The G815 as OpenRGB describes it

- One zone, "Keyboard", type Matrix, 117 LEDs, matrix map 7 rows by 27 columns, no segments, no per-zone modes.
- Modes: Direct (per-LED), Static (1 colour), Off, Cycle (speed 200 to 10, inverted), Breathing (speed, 1 colour). No mode reports brightness.
- LED names are "Key: X" plus "Logo", "Lighting" (the brightness key) and "Key: G1" to "Key: G5". The list includes ISO keys ("Key: #", "Key: \\ (ISO)") even on an ANSI board; the matrix map decides which are placed.

## Doc errata noticed

- `UPDATEZONEMODE` lists `data_size` as protocol 0 while the packet itself is protocol 6.
- The protocol table marks version 6 as "unreleased"; it shipped in OpenRGB 1.0.
