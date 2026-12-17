# Roadmap

Stability of the MVP comes first: nothing below the line starts before 0.1.0 is validated in game.

## 0.1.0 (MVP) - released

- [x] Independent repository, reproducible build, CI with fmt/clippy/tests, packaged `.asi` with SHA-256
- [x] Station on the wheel with a configurable name
- [x] Spotify audio through the game's audio engine, measured loudness normalization and limiter
- [x] Exclusive and classic playback on one tested state machine; volume restored only after a confirmed pause
- [x] Exit guard: Spotify's volume comes back after an exit or a crash
- [x] Song title and every artist, only on our station
- [x] Own station icon; album cover as the icon (`album_art`)
- [x] People on foot dance to the station's beat
- [x] Controller shortcuts (Xbox-compatible pads, DualSense)
- [x] Experimental releases 0.1.0-rc.2 and rc.3
- [x] In-game validation on the reference setup (issue #1)
- [x] Normalizer checked against real session logs (close to native stations)
- [x] Pause menu: stream inactivity proved enough, no direct signal needed
- [x] Stable release 0.1.0

## 0.2.0 (in progress, implemented and unit-tested, not yet validated in game)

- [x] Keyboard shortcuts for next, previous, pause / resume, shuffle, repeat, seek and volume (configurable keys)
- [x] The station's own volume
- [x] Shuffle and repeat through the Windows media session; seek within the song
- [x] Session recap page
- [ ] Needs the game's UI or world research first: a now-playing display with a progress bar, a settings menu in the
  pause menu, lights pulsing on the beat, characters reacting to the music in vehicles, a recap that knows where you
  were for each song, vehicles and shops of NPCs tuning in

## After 0.1.0 (to investigate, in this order)

1. **Progress indicator / custom now-playing UI**: needs research into the game's UI; the media session already gives
   position and duration.
2. **Shuffle and repeat**: available through Windows' media session (`TryChangeShuffleActiveAsync`,
   `TryChangeAutoRepeatModeAsync`) without any Spotify API.
3. **Independent volume control** for the station.
4. **Playlists in game / stations tied to playlists / choosing songs**: requires the Spotify Web API (OAuth, a
   registered app, rate limits, and Spotify's Developer Terms, which restrict some uses). To be evaluated before any
   code: what is allowed, what data would be stored (tokens), and how to keep it optional.
5. **Several custom stations**: each needs its own cloned station and carrier; research in game.
6. **GUI for settings**: a small external configurator writing `tropicalia-fm.toml`.
7. **Media provider abstraction**: any app that publishes a Windows media session (the capture and control layer is
   already generic apart from the process name); licensing of each provider to be checked.
8. **Other mod loaders and game builds**: build identification is already by code; each build needs its own addresses.

Each item's technical, contractual and licensing constraints are worked out before implementation.
