# Project status

Last updated: 2026-12-14.

## Summary

Tropicália FM is being written from scratch. The core library (settings, playback state machine, audio processing)
is finished and tested. The game plugin has its skeleton (loader entry, log, settings, read-only identification of
game build 1.0.2.1) and is being built in three phases. **No release exists yet, and nothing has been validated in
game.**

## State by area

| Area | State | Evidence |
| --- | --- | --- |
| Settings file (`tropicalia-fm.toml`) | Implemented, unit-tested | core tests |
| Exclusive playback state machine | Implemented, simulated and fuzzed | core tests |
| Loudness normalizer and limiter | Implemented, unit-tested against BS.1770 reference values | core tests |
| Plugin skeleton and build identification | Implemented, not yet run in game | Windows CI build |
| Phase 1: station, audio, exclusive playback, volume guard | Not started | |
| Phase 2: song and artist text | Not started | |
| Phase 3: album cover, controller, local files | Not started | |
| In-game validation | Not done | `docs/testing/manual-test-matrix.md` |

"Validated" in this project means tested by a person in the game on the reference setup (Windows 11, game build
1.0.2.1, VODKA loader, Spotify Desktop). Unit tests and simulations are reported as such.

## Decisions

- ADR 0001: independent implementation, game facts only.
- ADR 0002: the core crate forbids `unsafe`; all platform code lives in the plugin.
- ADR 0003: exclusive playback as an explicit state machine; volume is never restored on a timer.
- ADR 0004: measured loudness normalization instead of a fixed multiplier.

## Blockers and risks

- Workflow files can only be changed by the repository owner (the automation token has no `workflow` scope).
- Whether the game's stations stop producing audio in the pause menu is unverified (test P-05).
- Addresses are specific to build 1.0.2.1; another build is refused, not supported.

## Next tasks

1. Phase 1 of the plugin, then a test build for the owner to try in game.
2. Phase 2 and phase 3, each with its own test build.
3. Experimental release `v0.1.0-rc.1` once phase 3 is in; stable `v0.1.0` only after in-game validation.
