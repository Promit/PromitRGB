# PromitRGB

A desktop app for controlling RGB lighting, built in Rust with [GPUI](https://www.gpui.rs/). PromitRGB is a client of [OpenRGB](https://openrgb.org): it talks to an OpenRGB server over the OpenRGB SDK network protocol and gives it a new interface.

PromitRGB is primarily written by AI (Anthropic's Claude), directed and reviewed by Promit Roy.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshot-dark.png">
  <img alt="PromitRGB editing the lighting of a Logitech G815 keyboard" src="docs/images/screenshot-light.png">
</picture>

## Status

Early development. See [PROGRESS.md](PROGRESS.md) for what works today.

## Requirements

PromitRGB needs an OpenRGB server (OpenRGB 1.1 or later, SDK protocol 6). It connects to one that's already running, or starts OpenRGB in server mode and stops it again on exit. It looks for OpenRGB in an `openrgb` folder next to its own executable first, then in the usual install locations.

The Windows release zip includes our build of OpenRGB in that `openrgb` folder: OpenRGB with fixes for the Logitech G815, from the [`openrgb`](openrgb) submodule. On other platforms, install OpenRGB yourself.

## Building

```powershell
git clone --recurse-submodules <this repository>
scripts\build.ps1
```

`scripts/build.ps1` builds everything: on Windows our OpenRGB fork (needs Visual Studio 2022 with the C++ tools and Qt 6.8.3 for MSVC; [jom](https://wiki.qt.io/Jom) makes it much faster) and then PromitRGB, with OpenRGB copied to `target\release\openrgb\` so PromitRGB finds it. Options:

| Option | Does |
|---|---|
| `-CargoProfile debug` | Debug build of PromitRGB (OpenRGB is always release) |
| `-SkipOpenRGB` | Don't build OpenRGB (an existing build is still copied) |
| `-Check` | rustfmt, clippy, tests and `cargo deny`, as CI runs them |
| `-Package` | `dist\PromitRGB-<version>-windows-x64.zip`, with `THIRD_PARTY_LICENSES.html` (needs [`cargo-about`](https://github.com/EmbarkStudios/cargo-about): `cargo install cargo-about --locked --features cli`) |
| `-QtDir <path>` | Qt location, if not `C:\Qt\6.8.3\msvc2022_64` |

On Linux and macOS it builds PromitRGB only. Rust 1.100 or later.

## The OpenRGB submodule

`openrgb/` is [our fork of OpenRGB](https://github.com/Promit/OpenRGB) on its `promit` branch: upstream OpenRGB plus driver fixes, each made on a `fix/<topic>` branch and merged into `promit`. To take a new fix into PromitRGB, merge it into `promit`, push it, and commit the submodule's new commit here.

## CI and releases

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) checks every push and pull request: PromitRGB on Windows and Linux, the licence allow-list, and a full Windows bundle with OpenRGB (kept as a workflow artifact). Pushing a tag `v<version>` matching `Cargo.toml` runs [`release.yml`](.github/workflows/release.yml), which builds the bundle and creates a draft GitHub release with it.

## Licence

PromitRGB is MIT, see [LICENSE](LICENSE). It contains no OpenRGB code: its protocol client is written from OpenRGB's published SDK documentation. Third-party dependencies are listed in [THIRD_PARTY.md](THIRD_PARTY.md).

OpenRGB, in the `openrgb` submodule and in the Windows release's `openrgb` folder, is GPL-2.0-or-later. It is a separate program that PromitRGB talks to over the network; the release ships its licence and a link to the exact source it was built from.
