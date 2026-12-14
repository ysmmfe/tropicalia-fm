# ADR 0004: Measured loudness normalization instead of a fixed boost

- Status: accepted (2026-12-14)

## Context

Problem 4: Spotify sounds quieter than the game's stations on some setups (players of similar mods reported -25 to -29 LUFS where
the game plays -14).

## Decision

Measure the incoming loudness (BS.1770 K-weighting, long window, gate) and steer it to `target_lufs` with bounded,
slow gain, plus a -1 dBFS limiter. Expose `gain_db`, `target_lufs`, `max_boost_db`, `max_cut_db`, `normalize` and
`prevent_clipping`.

## Consequences

- Quiet setups are corrected automatically up to +12 dB by default; loud masters cannot clip.
- Very quiet passages are not pumped up (gate and deadband); fast dynamics are kept.
- The values are first guesses backed by synthetic tests; real logs from play sessions should confirm or retune them.
