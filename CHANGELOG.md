# Changelog

All notable changes. Versions follow SemVer; `-rc.N` versions are experimental pre-releases.

## [Unreleased]

### Added
- `tropicalia-fm-core`: validated, sectioned settings (`tropicalia-fm.toml`) with per-value fallbacks and typo
  reports; the exclusive-playback state machine with simulated Spotify/game tests (including a fuzz test that checks
  Spotify is never audible on the desktop); BS.1770 loudness meter, bounded normalizer and -1 dBFS limiter.
- Plugin skeleton written from scratch: loader entry, log, settings, read-only game image detection (build 1.0.2.1).
- CI on Linux and Windows (fmt, clippy `-D warnings`, tests, release build, SHA-256, build report) and tagged
  releases.
- Own icon, drawn from geometry by `tools/make_brand_icon.py`.
- Documentation in English and Brazilian Portuguese, architecture notes, ADRs, manual in-game test matrix.
