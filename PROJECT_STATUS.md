# Project status

Last updated: 2026-12-14.

## Summary

Tropicália FM 0.1.0-rc.1 is an experimental test build of a plugin written from scratch. Every feature of 0.1.0 is
implemented and covered by unit tests and the Windows CI build, but **nothing has been validated in game yet**: the
in-game run of `docs/testing/manual-test-matrix.md` on the reference setup is the next step.

## State by area

| Area | Implemented | Automated evidence | In game |
| --- | --- | --- | --- |
| Settings file (`tropicalia-fm.toml`) | yes | core tests (parsing, ranges, typos, shipped example) | not validated |
| Game build identification (1.0.2.1) | yes | plugin tests, Windows memory test | not validated |
| Station on the wheel, label | yes | layout tests of the station copy | not validated |
| Spotify audio through the game | yes | core route tests (ring, blocks, carrier change) | not validated |
| Loudness normalizer and limiter | yes | core tests against BS.1770 reference values | not validated |
| Exclusive and classic playback | yes | state-machine simulations and fuzz test | not validated |
| Volume file and exit guard | yes | file format tests | not validated |
| Song title and artist on our station only | yes | key scheme and decision tests | not validated |
| Controller shortcuts (Xbox, DualSense) | yes | combo and report-parsing tests | not validated |
| Custom station icon, album cover | no | | |

"Validated" in this project means tested by a person in the game on the reference setup (Windows 11, game build
1.0.2.1, VODKA loader, Spotify Desktop). Unit tests and simulations are reported as such.

## Test results (CI, Windows x64 MSVC)

- Core: 50 tests pass (Linux and Windows).
- Plugin: 15 tests pass on Windows.
- fmt and clippy with `-D warnings` clean on the whole workspace.

## Decisions

- ADR 0001: independent implementation, game facts only.
- ADR 0002: the core crate forbids `unsafe`; all platform code lives in the plugin.
- ADR 0003: exclusive playback as an explicit state machine; volume is never restored on a timer.
- ADR 0004: measured loudness normalization instead of a fixed multiplier.

## Known risks (to be answered by the in-game run)

- Whether the game's stations stop producing audio in the pause menu (test P-03); if not, a direct signal is needed.
- Spotify started for the first time in a session has no audio session until it plays; the first fraction of a
  second could be heard on the desktop before it is lowered.
- If Spotify is closed while it is lowered and the exit guard gives up (15 minutes), Spotify stays quiet until the
  next game start puts it back.
- Addresses are specific to build 1.0.2.1; another build is refused, not supported.
- Workflow files can only be changed by the repository owner (the automation token has no `workflow` scope).

## Next tasks

1. In-game run of the critical rows of the manual test matrix on 0.1.0-rc.1.
2. Fix what it finds; tune the normalizer from real logs.
3. Stable 0.1.0 once every critical row passes.
4. Then: custom station icon and album cover, keyboard shortcuts (ROADMAP.md).
