# Architecture

Tropicália FM is a Cargo workspace with two crates:

| Crate | Builds | Contains | `unsafe` |
| --- | --- | --- | --- |
| `crates/tropicalia-fm-core` | library | settings schema and validation (`config`), the exclusive-playback state machine (`playback`), audio processing (`dsp`) | forbidden (`#![forbid(unsafe_code)]`) |
| `crates/tropicalia-fm-asi` | `tropicalia_fm.dll`, shipped as `tropicalia-fm.asi` | everything that touches the game or Windows: hooks, memory, WASAPI, media sessions, files | yes, isolated here |

The core is tested on any OS (the Linux CI job); the plugin's tests run on Windows.

## Plugin modules

Written from scratch in phases (ROADMAP.md). ✓ exists, ○ planned.

| Concern | Module | State |
| --- | --- | --- |
| Loader entry, start-up thread | `lib.rs` | ✓ |
| Windows loader/process wrappers (the only `unsafe` for them) | `win.rs` | ✓ |
| Log file | `logging.rs` | ✓ |
| Settings | `settings.rs` -> core `config` | ✓ |
| Game image and build identification (read-only) | `game.rs`, `game/mem.rs` | ✓ |
| Patching primitives (page protection, detours, vtable slots) | `game/patch.rs` | ○ phase 1 |
| Station on the wheel (clone of an idle station, label, icon slot) | `station/` | ○ phase 1 |
| Audio capture (WASAPI process loopback of Spotify.exe) | `audio/capture.rs` | ○ phase 1 |
| Audio injection into the station's stream, ring buffer | `audio/inject.rs` | ○ phase 1 |
| Audio processing | core `dsp` | ✓ |
| Spotify through Windows media sessions (status, metadata, commands) | `media.rs` | ○ phase 1 |
| Spotify's session volume, volume file, exit guard | `volume.rs`, `guard.rs` | ○ phase 1 |
| Playback decisions | core `playback` | ✓ |
| Song and artist text, scoped to our station | `metadata.rs` | ○ phase 2 |
| Album cover as the station icon | `artwork.rs` | ○ phase 3 |
| Controller and keyboard shortcuts | `controls.rs` | ○ phase 3 |
| Local-file loudness | `localfiles.rs` | ○ phase 3 |

Game addresses and structure offsets are facts about build 1.0.2.1; they are collected in one place
(`game/addresses.rs`) with a note on how each was found, and each patch site is checked byte for byte before it is
touched, so another build is refused instead of corrupted.

## Audio path

```
Spotify.exe --(WASAPI process loopback, beat.rs)--> x 1/V_LOW compensation --> ring buffer (inject.rs)
  --> per mixer tick (256 frames, 48 kHz): local-file gain (loud.rs) --> [audio] chain (core dsp:
      normalizer -> gain_db -> limiter) --> + carrier headroom --> the game's wave player buffers
  --> the game's mixer: radio volume, vehicle/interior/distance effects --> speakers
```

While the station plays, Spotify's own Windows session volume is set very low (about -80 dB). The process-loopback
tap carries the signal after that volume, in floating point, so multiplying it back recovers it exactly, while the
desktop hears nothing (to be confirmed on the reference PC: test A-01). The original volume is written to a file
*before* lowering, and an exit-guard helper process restores it when the game exits, even after a crash.

### Why a measured normalizer (low volume)

Matching Spotify to the game's stations with a fixed gain is only correct when Spotify itself outputs the level the
game expects. Spotify's level depends on settings the plugin cannot see
reliably (its volume slider is steep; its normalization level; per-device processing), and players of similar mods
have reported -25 to -29 LUFS. A fixed boost would either be too little for those or clip for
everyone else. The core `dsp::Processor` measures what actually arrives (K-weighted, 8 s window, -50 LUFS gate) and
steers it to `target_lufs` within `max_boost_db`/`max_cut_db`, at most 1.5 dB/s up and 3 dB/s down, ignoring a 1 LU
deadband so the music's dynamics are not flattened. An instant-attack limiter at -1 dBFS makes clipping impossible.
The stats line in the log reports the measured input level, the normalizer gain and the limiter count; those numbers
from real sessions decide future tuning.

## Exclusive game playback

Restoring Spotify's volume on a timer after *asking* it to pause lets the music come back at full volume on the
desktop whenever the pause is late or refused. Tropicália FM never does that; playback is owned by
`tropicalia_fm_core::playback::Controller`:

```
            station on                       Spotify reports Playing
  Idle ─────────────────────> Starting ───────────────────────────> Playing
   ^  ^                         │ timeout x3                         │ station off
   │  │ paused seen             v                                    v
   │  └──────────────── Pausing <──── grace over / pause menu ──── Leaving ── station back ──> Playing
   │                       │ timeout x3
   │                       v
   └── back-off over ── Recovering           Playing ── player paused ──> Suspended ── resumed ──> Playing
  Disconnected (no Spotify session) ── session appears ──> Idle / Starting
  Released (manual_play = "release") ── station on ──> Starting / Playing
  any ── begin_shutdown ──> ShuttingDown ── paused seen (settled 500 ms after our last pause) ──> Finished{confirmed}
```

Rules the tests enforce: the desktop volume comes back only in `Released` or `Finished{confirmed: true}`; every command
is re-sent on timeout and abandoned into `Recovering` (volume still lowered) after three attempts; a status-read error
never triggers a command; a deterministic fuzz test checks that Spotify is never audible on the desktop.

The media thread feeds the controller one `Observation` per tick (about every 250 ms): station active (the game runs
our station's wave players or the player's radio is on it), audio route ready (hook in, capture running, volume file
writable), Spotify status. It carries out the `Output`: one GSMTC command (waited for at most 1 s; acknowledgements
are not trusted), keep-lowered and feed flags for `SpotifyVolume::tick_exclusive`.

When the game process simply exits, no plugin thread gets to run its shutdown; the exit guard does it instead. In
exclusive mode the volume file carries an `exclusive` marker, and the guard pauses Spotify through GSMTC and waits to
see it paused before it restores the volume.

### The pause menu

No direct pause-menu signal is known for this build yet. The plugin observes whether the game keeps running the
station's streams. That they stop in the pause menu is an assumption that has **not been verified yet** (manual test P-03 checks it); if it does not hold, the pause menu needs the direct signal
below. When the streams stop, the plugin treats it like leaving the station (with the grace). `Observation::game_paused` exists so a direct signal can be added without touching the state machine: when it
is `Some(true)` playback pauses immediately. Finding that signal needs reverse engineering in the running game and is
tracked as an issue. Stream inactivity is *not* assumed to mean "paused": it is treated as "not listening".

## Settings

`tropicalia_fm_core::config::load` parses TOML into typed sections, validates each value on its own (range, type,
enum), reports unknown keys (including settings outside their section) and never fails: a broken
file gives the defaults and one error line in the log. `examples/tropicalia-fm.toml` is parsed by a unit test, so the
shipped documentation cannot drift from the schema.

## Decisions

See [docs/adr](adr/) for the individual decisions and their trade-offs.
