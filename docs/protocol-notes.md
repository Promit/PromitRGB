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

## Open questions (assumed, to be confirmed by capture)

| Question | What the codec assumes | Status |
| --- | --- | --- |
| Does `data_size` count its own 4 bytes? | Encoder: yes. Decoder: accepts both, rejects anything else | Open |
| Does the server ACK every client packet in protocol 6? | Client must tolerate ACKs at any time | Open |
| `SET_CLIENT_HOSTNAME` (54) and `SET_SERVER_HOSTNAME` (55) payloads (undocumented) | NUL-terminated string, like the name packets | Open |
| Order of the connection handshake (who sends name and flags first, when the server sends its name and flags) | Client sends version request, name, flags, then controller count | Open |
| `RGBCONTROLLER_SIGNALUPDATE` with a full description: is there a nested `data_size`? | No: reason, then the Device Data block directly | Open |
| `GET_LOG_BUFFER` response | Not modelled; arrives as `LOGGED_ENTRY` packets or `Unknown` | Open |
| `i2c_smbus_info` entry layout | Kept as raw bytes | Not needed |

## Doc errata noticed

- `UPDATEZONEMODE` lists `data_size` as protocol 0 while the packet itself is protocol 6.
- The protocol table marks version 6 as "unreleased"; it shipped in OpenRGB 1.0.
