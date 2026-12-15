# Project status

Last updated: 2026-12-15.

## Summary

Tropicália FM 0.1.0-rc.2 is an experimental test build of a plugin written from scratch. Every feature of 0.1.0 is
implemented and covered by unit tests and the Windows CI build, and a first in-game session on the reference setup (VODKA 0.7.5) went
well (see issue #1); the remaining critical rows of `docs/testing/manual-test-matrix.md` are next.

## State by area

| Area | Implemented | Automated evidence | In game |
| --- | --- | --- | --- |
| Settings file (`tropicalia-fm.toml`) | yes | core tests (parsing, ranges, typos, shipped example) | not validated |
| Game build identification (1.0.2.1) | yes | plugin tests, Windows memory test | found inside VODKA 0.7.5 (1 session) |
| Station on the wheel, label | yes | layout tests of the station copy | seen in game (1 session) |
| Spotify audio through the game | yes | core route tests (ring, blocks, carrier change) | heard in a vehicle, 0 underruns (1 session) |
| Loudness normalizer and limiter | yes | core tests against BS.1770 reference values | similar to native stations (1 session) |
| Exclusive and classic playback | yes | state-machine simulations and fuzz test | exclusive: plays on tune-in, pauses on leaving and on exit (1 session) |
| Volume file and exit guard | yes | file format tests | volume back to 100 % after closing the game (1 session) |
| Song title and artist on our station only | yes | key scheme and decision tests | not validated |
| Every artist of the song (Spotify's now-playing bar) | yes | link-matching tests | not validated |
| Controller shortcuts (Xbox, DualSense) | yes | combo and report-parsing tests | play/pause works (1 session); next/previous not yet |
| Station icon on the wheel, album cover as the icon | yes | crop and fingerprint tests; Windows decode test | both seen in game (1 session) |
| Dancing to the beat | yes | beat tracker tests (tempo and phase), beat offset test | not validated |

"Validated" in this project means tested by a person in the game on the reference setup (Windows 11, game build
1.0.2.1, VODKA loader, Spotify Desktop). Unit tests and simulations are reported as such.

## Test results (CI, Windows x64 MSVC)

- Core: 53 tests pass (Linux and Windows).
- Plugin: 18 tests pass on Linux; the Windows run adds the decode and memory tests (CI).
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
- The icon and covers call the game's texture creation from our own thread; a crash at the wheel would point there
  (turn `album_art` off to tell the icon apart from the covers).
- Reading every artist turns on accessibility in Spotify's window (a little CPU there); if Spotify changes its
  layout, the wheel falls back to the first artist.
- Addresses are specific to build 1.0.2.1; another build is refused, not supported.
- Workflow files can only be changed by the repository owner (the automation token has no `workflow` scope).

## Next tasks

1. In-game run of the critical rows of the manual test matrix on 0.1.0-rc.2.
2. Fix what it finds; tune the normalizer from real logs.
3. Stable 0.1.0 once every critical row passes.
4. Then: keyboard shortcuts (ROADMAP.md).
