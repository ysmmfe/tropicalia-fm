# Roadmap

Stability of the MVP comes first: nothing below the line starts before 0.1.0 is validated in game.

## 0.1.0 (MVP) - experimental build out, in-game validation pending

- [x] Independent repository, reproducible build, CI with fmt/clippy/tests, packaged `.asi` with SHA-256
- [x] Station on the wheel with a configurable name
- [x] Spotify audio through the game's audio engine, measured loudness normalization and limiter
- [x] Exclusive and classic playback on one tested state machine; volume restored only after a confirmed pause
- [x] Exit guard: Spotify's volume comes back after an exit or a crash
- [x] Song title and artist, only on our station
- [x] Controller shortcuts (Xbox-compatible pads, DualSense)
- [x] Experimental release 0.1.0-rc.1
- [ ] In-game validation of the critical rows in `docs/testing/manual-test-matrix.md`
- [ ] Tune the normalizer from real session logs
- [ ] Direct pause-menu detection (if stream inactivity proves unreliable)

## After 0.1.0 (to investigate, in this order)

1. **Custom station icon and the album cover as the icon**: needs the game's texture system; to be done once the
   base is validated.
2. **Configurable keyboard shortcuts** (next / previous / pause) that do not collide with the game's bindings.
3. **Progress indicator / custom now-playing UI**: needs research into the game's UI; the media session already gives
   position and duration.
4. **Shuffle and repeat**: available through Windows' media session (`TryChangeShuffleActiveAsync`,
   `TryChangeAutoRepeatModeAsync`) without any Spotify API.
5. **Independent volume control** for the station.
6. **Playlists in game / stations tied to playlists / choosing songs**: requires the Spotify Web API (OAuth, a
   registered app, rate limits, and Spotify's Developer Terms, which restrict some uses). To be evaluated before any
   code: what is allowed, what data would be stored (tokens), and how to keep it optional.
7. **Several custom stations**: each needs its own cloned station and carrier; research in game.
8. **GUI for settings**: a small external configurator writing `tropicalia-fm.toml`.
9. **Media provider abstraction**: any app that publishes a Windows media session (the capture and control layer is
   already generic apart from the process name); licensing of each provider to be checked.
10. **Other mod loaders and game builds**: build identification is already by code; each build needs its own addresses.

Each item gets an issue with its technical, contractual and licensing constraints before implementation.
