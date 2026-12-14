# ADR 0002: Decisions in a safe, portable core crate

- Status: accepted (2026-12-14)

## Context

The plugin can only be tested on Windows, and most of its behaviour only inside the game. Policy (when to play, pause,
restore volume; how to read settings; how loud to play) was mixed with hooks and Windows calls.

## Decision

Put policy in `tropicalia-fm-core` with `#![forbid(unsafe_code)]` and no platform dependencies. The plugin observes,
asks the core, and executes. The core is tested on Linux and Windows CI with simulated Spotify sessions and game
states.

## Consequences

- The exclusive mode, settings and DSP get fast, deterministic tests (including a fuzz test) without the game.
- The plugin keeps a thin translation layer (observations in, commands out) that still needs in-game validation.
