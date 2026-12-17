# Third-party software

PromitRGB is MIT-licensed. This file lists third-party dependencies whose licences carry obligations beyond keeping their notices, so releases can meet them.

`cargo deny check licenses` enforces the allow-list in `deny.toml`: permissive licences, MPL-2.0 and LGPL are allowed; GPL and AGPL are not.

## LGPL dependencies

None yet. Each LGPL dependency added must be listed here with its version, licence and source URL. Because Rust links crates statically, a release must ship the LGPL licence text and point to the library's source; PromitRGB's own source being public lets users rebuild against a modified copy.

## OpenRGB

PromitRGB doesn't include or link any OpenRGB code (GPL-2.0-or-later). It talks to a separately installed OpenRGB over the network, using a protocol client written from OpenRGB's published SDK documentation.
