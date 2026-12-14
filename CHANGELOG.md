# Changelog

All notable changes. Versions follow SemVer; `-rc.N` versions are experimental pre-releases.

## [Unreleased]

## [0.1.0-rc.1] - 2026-12-14

Experimental test build. Implemented and unit-tested; **not yet validated in game**.

### Added
- A station on the radio wheel with a configurable name (`[station] label`), built from a copy of an idle station
  and inserted at the end of the wheel; native stations untouched.
- Spotify's audio through the game's own audio engine: WASAPI process loopback of Spotify.exe, a lock-free ring,
  one block per mixer tick written into the station's stream players with the carrier song's headroom compensated;
  the outgoing song of a carrier change gets silence so the audio is never doubled.
- Measured loudness normalization (BS.1770), fixed gain and a -1 dBFS limiter on everything the station plays.
- Exclusive game playback (`exclusive = true`) and a classic mode (`exclusive = false`), both driven by the same
  tested state machine; Spotify's desktop volume is lowered before any play and restored only after a confirmed pause.
- Volume file and exit guard: Spotify's volume comes back after the game exits or crashes (pausing Spotify first in
  exclusive mode); a file left by a crashed session is adopted at the next start.
- Song title and artist on the wheel, only for our station (other stations keep their own text).
- Controller shortcuts (hold d-pad left + B / X / Y) for Xbox-compatible pads and the DualSense.
- `tropicalia-fm-core`: validated settings, the playback state machine (with a fuzz test), the audio route (ring,
  mixer blocks, station activity), BS.1770 meter, normalizer and limiter.
- CI on Linux and Windows (fmt, clippy `-D warnings`, tests, release build, SHA-256, build report) and tagged
  releases. Own icon for the project, drawn by `tools/make_brand_icon.py`. Documentation in English and Brazilian
  Portuguese, ADRs, manual in-game test matrix.

### Not included
- A custom station icon on the wheel and the album cover as the icon (planned; see ROADMAP.md).
