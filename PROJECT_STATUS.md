# Project status

Last updated: 2026-12-15.

## Summary

Tropicália FM 0.1.0 is the first stable release of a plugin written from scratch. Every feature is implemented,
covered by unit tests and the Windows CI build, and was validated in game on the reference setup (Windows 11, GTA VI
1.0.2.1, VODKA 0.7.5, Spotify Desktop, controller) over three sessions with 0.1.0-rc.2 and rc.3, reported in issue #1.

## State by area

| Area | Implemented | Automated evidence | In game (reference setup) |
| --- | --- | --- | --- |
| Settings file (`tropicalia-fm.toml`) | yes | core tests (parsing, ranges, typos, shipped example) | shipped file works; error handling (C-03) not run |
| Game build identification (1.0.2.1) | yes | plugin tests, Windows memory test | validated (inside VODKA 0.7.5) |
| Station on the wheel, label | yes | layout tests of the station copy | validated |
| Spotify audio through the game, world radios | yes | core route tests (ring, blocks, carrier change) | validated (vehicle and world radios; 0 underruns) |
| Loudness normalizer and limiter | yes | core tests against BS.1770 reference values | validated (similar to native stations) |
| Exclusive playback | yes | state-machine simulations and fuzz test | validated (tune in, switch station, pause menu, exit) |
| Classic playback (`exclusive = false`) | yes | state-machine simulations | not run |
| Volume file and exit guard | yes | file format tests | validated (volume back to 100 % after exit) |
| Song title and every artist on our station only | yes | key scheme, decision and link-matching tests | validated |
| Controller shortcuts (Xbox, DualSense) | yes | combo and report-parsing tests | validated (next, previous, play/pause) |
| Station icon, album cover as the icon | yes | crop and fingerprint tests; Windows decode test | validated |
| Dancing to the beat | yes | beat tracker tests (tempo and phase), beat offset test | validated |

Also checked in game: switching the output device while playing (R-05). Not run in game: settings errors (C-03),
classic mode, long sessions (C-02), a crash during play.

"Validated" in this project means tested by a person in the game on the reference setup (Windows 11, game build
1.0.2.1, VODKA loader, Spotify Desktop). Unit tests and simulations are reported as such.

## Unreleased (0.2.0 work)

| Area | Implemented | Automated evidence | In game |
| --- | --- | --- | --- |
| Keyboard shortcuts (opt-in) | yes | key-name and edge tests; Windows build | not run |
| Shuffle, repeat, seek | yes | Windows build only (media session calls) | not run |
| Station's own volume | yes | DSP test (ease, clamp, limiter after it) | not run |
| Session recap page | yes | core tests (ranking, dates, escaping, cap) | not run |

Diagnostic probe (`[diagnostics] probe`): implemented, read-only, not run in game yet; its output decides how the
items below are built.

Not started, because each needs research inside the game first: now-playing display with progress, in-game settings
menu, lights on the beat, characters reacting in vehicles, locations in the recap.

## Test results (CI, Windows x64 MSVC)

- Core: 53 tests pass (Linux and Windows).
- Plugin: 23 tests pass on Windows (18 of them also on Linux).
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

1. Publish 0.1.0 (tag `v0.1.0`).
2. Run the rows not yet run in game (above) and fix what they find in 0.1.x.
3. Then the roadmap's next items. Issues are for problem reports from users.
