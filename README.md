# PromitRGB

A desktop app for controlling RGB lighting, built in Rust with [GPUI](https://www.gpui.rs/). PromitRGB is a client of [OpenRGB](https://openrgb.org): it talks to an OpenRGB server over the OpenRGB SDK network protocol and gives it a new interface.

PromitRGB is primarily written by AI (Anthropic's Claude), directed and reviewed by Promit Roy.

## Status

Early development. See [PROGRESS.md](PROGRESS.md) for what works today.

## Requirements

- OpenRGB 1.1 or later (SDK protocol 6), installed separately. PromitRGB connects to a running OpenRGB server, or starts your installed OpenRGB in server mode and stops it again on exit. PromitRGB never bundles OpenRGB.

## Licence

MIT, see [LICENSE](LICENSE). PromitRGB contains no OpenRGB code: its protocol client is written from OpenRGB's published SDK documentation. Third-party dependencies are listed in [THIRD_PARTY.md](THIRD_PARTY.md).
