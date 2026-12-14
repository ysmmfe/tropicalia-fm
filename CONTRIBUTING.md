# Contributing to Tropicália FM

Thanks for helping! Issues and pull requests are welcome in English or Portuguese.

## Ground rules

- No game files, music, album art or third-party logos in the repository, issues or pull requests.
- No credentials, personal logs or memory dumps. Strip song titles you don't want public from logs.
- Never claim a behaviour was validated in game unless you ran it in game. Say "simulated" or "unit-tested"
  otherwise, and fill in the manual matrix in `docs/testing/manual-test-matrix.md` for in-game checks.
- Code reused from elsewhere must be license-compatible and credited in `THIRD_PARTY_NOTICES.md`.

## Layout

- `crates/tropicalia-fm-core`: safe, portable logic (settings, playback state machine, DSP). Put decisions here,
  with tests.
- `crates/tropicalia-fm-asi`: the Windows plugin. All `unsafe`, hooks and Windows APIs stay here.
- `docs/architecture.md` and `docs/adr/`: why things are the way they are. Add an ADR for a significant decision.

## Development

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo test -p tropicalia-fm-core
cargo test -p tropicalia-fm --lib --target x86_64-pc-windows-msvc   # Windows only
```

The core crate builds and tests on Linux and macOS too. On Linux you can type-check the plugin with
`cargo check --target x86_64-pc-windows-msvc` (no linking).

Tests that need Spotify, the game or an audio device are `#[ignore]`d and listed in each CI build report. Do not skip,
ignore or delete a failing test to make CI green: fix the cause or explain it in the pull request.

## Commits and pull requests

- Small, focused commits with a descriptive message (what and why).
- Fill in the pull request template, including how you tested.
- CI must pass: fmt, clippy (`-D warnings`), all tests, release build.

## Releases

1. Update `version` in the root `Cargo.toml`, `CHANGELOG.md` and add `.github/release-notes/v<version>.md`.
2. Tag `v<version>` on `main` and push the tag. CI builds, tests, checks the tag against the version and publishes
   the release with the `.asi`, the zip, `SHA256SUMS.txt` and `BUILD-REPORT.md`.
3. Versions with a `-rc.N` suffix are published as pre-releases. A version becomes stable only after the critical rows
   of the manual matrix pass in game.
