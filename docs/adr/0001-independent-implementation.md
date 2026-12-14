# ADR 0001: Independent implementation

- Status: accepted (2026-12-14)

## Context

Tropicália FM must be an original project: its own name, identity, code and history, with no suggestion of
affiliation with Rockstar Games, Take-Two or Spotify, and no code from other mods.

## Decision

- Every source file in this repository is written for Tropicália FM. No code, assets or text are taken from other
  game mods.
- Facts about the game (the build's identity, addresses and structure offsets, how its audio and text are organised)
  are not copyrightable expression; they are re-derived and documented in one place in the plugin, with how each is
  checked at run time.
- Third-party libraries are used only as declared dependencies under their own licences (`THIRD_PARTY_NOTICES.md`).
- No proprietary game or Spotify files are distributed; the plugin reads the running game and the Windows media
  session only.

## Consequences

- Features arrive in phases, each one validated in game before the next (ROADMAP.md).
- A future contribution that reuses outside code must keep its licence and credits and be listed in
  `THIRD_PARTY_NOTICES.md`.
