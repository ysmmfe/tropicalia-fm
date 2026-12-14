# Roadmap

Stability of the MVP comes first: nothing below the line starts before 0.1.0 is validated in game.

## 0.1.0 (MVP) - in progress

The plugin is written from scratch in three phases; each phase ends with a test build for in-game validation.

- [x] Independent repository, reproducible build, CI with fmt/clippy/tests, packaged `.asi` with SHA-256
- [x] Exclusive game playback state machine, simulated and unit-tested (core)
- [x] Measured loudness normalization and limiter (core)
- [x] Validated settings file (core)
- [x] Plugin skeleton: loader entry, log, settings, read-only game build identification
- [ ] **Phase 1**: station on the wheel with its name, Spotify audio through the game, exclusive playback,
      Spotify volume restored after exit or crash
- [ ] **Phase 2**: song and artist text of the current Spotify track, only on our station
- [ ] **Phase 3**: album cover as the station icon, controller shortcuts, local-file loudness
- [ ] In-game validation of the critical rows in `docs/testing/manual-test-matrix.md`
- [ ] Tune the normalizer from real session logs
- [ ] Direct pause-menu detection (if stream inactivity proves unreliable)
- [ ] Configurable station label on the wheel (today "Spotify")

## After 0.1.0 (to investigate, in this order)

1. **Configurable keyboard shortcuts** (next / previous / pause) that do not collide with the game's bindings.
2. **Progress indicator / custom now-playing UI**: needs research into the game's UI; the media session already gives
   position and duration.
3. **Shuffle and repeat**: available through Windows' media session (`TryChangeShuffleActiveAsync`,
   `TryChangeAutoRepeatModeAsync`) without any Spotify API.
4. **Independent volume control** for the station.
5. **Playlists in game / stations tied to playlists / choosing songs**: requires the Spotify Web API (OAuth, a
   registered app, rate limits, and Spotify's Developer Terms, which restrict some uses). To be evaluated before any
   code: what is allowed, what data would be stored (tokens), and how to keep it optional.
6. **Several custom stations**: each needs its own cloned station and carrier; research in game.
7. **GUI for settings**: a small external configurator writing `tropicalia-fm.toml`.
8. **Media provider abstraction**: any app that publishes a Windows media session (the capture and control layer is
   already generic apart from the process name); licensing of each provider to be checked.
9. **Other mod loaders and game builds**: build identification is already by code; each build needs its own addresses.

Each item gets an issue with its technical, contractual and licensing constraints before implementation.
