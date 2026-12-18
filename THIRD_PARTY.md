# Third-party software

PromitRGB is MIT-licensed. This file lists third-party dependencies whose licences carry obligations beyond keeping their notices, so releases can meet them.

`cargo deny check licenses` enforces the allow-list in `deny.toml`: permissive licences, MPL-2.0 and LGPL are allowed; GPL and AGPL are not.

## LGPL dependencies

None yet. Each LGPL dependency added must be listed here with its version, licence and source URL. Because Rust links crates statically, a release must ship the LGPL licence text and point to the library's source; PromitRGB's own source being public lets users rebuild against a modified copy.

## Bundled assets

- **Lucide icons** (ISC licence), via `gpui-kit-assets` and copied into `crates/promitrgb/assets/icons/`. The licence text is `crates/promitrgb/assets/icons/LICENSE-LUCIDE`.

## UI toolkit

- **GPUI** and **GPUI Kit** (`gpui-kit`, `gpui-component`, `gpui-base`), Apache-2.0. Apache-2.0 asks releases to keep its notices; ship the licence texts with binaries.

## OpenRGB

PromitRGB doesn't include or link any OpenRGB code (GPL-2.0-or-later). It talks to OpenRGB over the network, using a protocol client written from OpenRGB's published SDK documentation.

Our OpenRGB fork is a git submodule (`openrgb/`), and the Windows release ships a build of it as a separate program in its own `openrgb` folder (mere aggregation under the GPL). To meet the GPL for that binary, the release includes OpenRGB's `LICENSE` and `SOURCE.txt`, which links the exact commit it was built from on the public fork. `scripts/build.ps1 -Package` writes both.

## Licence texts in releases

Releases carry one `THIRD_PARTY_LICENSES.html`: every Rust dependency built into PromitRGB, grouped by licence text, each text once with the crates it covers. `scripts/build.ps1 -Package` generates it with [cargo-about](https://github.com/EmbarkStudios/cargo-about) from `about.toml` (whose accepted licences match `deny.toml`) and the template `about.hbs`. The Lucide icon licence ships beside it as `LICENSE-LUCIDE`.
