# Third-party notices

Tropicália FM is an independent project, written from scratch. It is **not** affiliated with Rockstar Games,
Take-Two Interactive, Microsoft or Spotify. "Spotify" and "Grand Theft Auto" are trademarks of their owners and are
used here only to say what this software works with.

## Rust crates linked into the plugin

Fetched from crates.io at the exact versions in `Cargo.lock`. Generated from `cargo metadata` for the
`x86_64-pc-windows-msvc` target; every dependency is under a permissive license compatible with MIT distribution.

| Crate(s) | License |
| --- | --- |
| `windows`, `windows-sys`, `windows-core`, `windows-future` and the other `windows-*` / `windows_*` support crates (Microsoft) | MIT OR Apache-2.0 |
| `toml`, `toml_edit`, `toml_datetime`, `toml_write`, `serde`, `serde_core`, `serde_spanned`, `hashbrown`, `indexmap`, `equivalent` | MIT OR Apache-2.0 |
| `winnow` | MIT |
| `memchr` | Unlicense OR MIT |
| `serde_derive`, `windows-implement`, `windows-interface`, `proc-macro2`, `quote`, `syn` (build time only) | MIT OR Apache-2.0 |
| `unicode-ident` (build time only) | (MIT OR Apache-2.0) AND Unicode-3.0 |

This table is regenerated whenever dependencies change (`cargo metadata --filter-platform x86_64-pc-windows-msvc`).

## What is not distributed

No file of the game, no Spotify software or content, no music and no album art is in this repository or its
releases. Album covers are read at run time from what the Spotify desktop app already shows Windows on the player's
own PC.
