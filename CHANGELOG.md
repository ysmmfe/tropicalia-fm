# Changelog

All notable changes. Versions follow SemVer; `-rc.N` versions are experimental pre-releases.

## [Unreleased]

### Added
- Keyboard shortcuts (opt-in, `[controls] keyboard = true`): next, previous, pause / resume, shuffle, repeat, seek back
  and forward, station volume down and up; every key is configurable (`key_*`), the numeric keypad by default.
- Controller shortcuts for station volume (hold d-pad left + RB / LB), shuffle (L3) and repeat (R3), on Xbox-compatible
  pads and the DualSense. Not yet tested in game.
- The station's own volume (`volume_step_db`), after the normalizer and before the limiter.
- Session recap page (`recaps/recap-<date>-<time>.html`): time heard, most heard artists and songs, the session's
  soundtrack. Local only; `[recap] enabled = false` turns it off.
- Diagnostic probe (`[diagnostics] probe = true`, off by default): a read-only look at the game that writes
  `tropicalia-fm-probe.txt` (class names about vehicles, lights, characters, animation and the interface, and a
  description of the vehicle the player is in). It is the groundwork for beat-synced lights, characters reacting in
  vehicles, an on-screen player and an in-game settings menu. No personal data.
- Implemented and unit-tested; not yet validated in game.

## [0.1.0] - 2026-12-15

First stable release: 0.1.0-rc.3 validated in game on the reference setup (Windows 11, GTA VI 1.0.2.1, VODKA 0.7.5,
Spotify Desktop, controller); see issue #1 and PROJECT_STATUS.md. No code changes since rc.3. Everything added in
rc.1 to rc.3 is in this release.

## [0.1.0-rc.3] - 2026-12-15

Fixes from the first in-game sessions on rc.2.

### Fixed
- After a skip on the controller (B / X), the wheel showed the new song up to a second late: the song is now looked
  at every 150 ms for a few seconds after a skip.
- The log no longer says "no supported build" while the game runtime is still mapping the game at start-up.


## [0.1.0-rc.2] - 2026-12-14

Experimental test build. Implemented and unit-tested; **not yet validated in game**. Supersedes rc.1, which was never
published.

### Changed
- Release package: `tropicalia-fm-<version>.zip` holds only a `mods` folder (`tropicalia-fm.asi`,
  `tropicalia-fm.toml`) ready to copy; `SHA256SUMS.txt` is published next to it on the release page.

### Added
- The station's own icon on the radio wheel (`assets/icon.png`), drawn into the wheel through the game's texture
  creation.
- The album cover as the station's icon (`[interface] album_art = true`), from Windows' media session, cropped to a
  square; covers are kept for when they come back and the station icon returns when a song has none.
- Every artist of the song on the wheel, read from the now-playing bar of Spotify's window with UI Automation
  (matched by link targets, not labels, so it works in any UI language).
- Dancing to the beat: on-foot characters who dance to our station follow the tempo measured from Spotify's audio
  (core `tempo` beat tracker, 60 to 200 BPM), lined up with the audio queued ahead of the game.
- Everything beyond the station and its audio (icon, covers, artists, song text, shortcuts) runs on its own thread,
  so slow reads never delay the audio or the playback controller.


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

