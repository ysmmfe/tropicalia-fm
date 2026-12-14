# Architecture

Tropicália FM is a Cargo workspace with two crates:

| Crate | Builds | Contains | `unsafe` |
| --- | --- | --- | --- |
| `crates/tropicalia-fm-core` | library | settings schema and validation (`config`), the exclusive-playback state machine (`playback`), audio processing (`dsp`) | forbidden (`#![forbid(unsafe_code)]`) |
| `crates/tropicalia-fm-asi` | `tropicalia_fm.dll`, shipped as `tropicalia-fm.asi` | everything that touches the game or Windows: hooks, memory, WASAPI, media sessions, files | yes, isolated here |

The core is tested on any OS (the Linux CI job); the plugin's tests run on Windows.

## Plugin modules

Written from scratch for this project.

| Concern | Module |
| --- | --- |
| Loader entry, start-up thread, exit-guard entry | `lib.rs` |
| Windows loader, process, COM and named-lock wrappers | `win.rs` |
| Log file, settings | `logging.rs`, `settings.rs` -> core `config` |
| Game image and build identification (PE timestamp, or the code at the hook site) | `game.rs` |
| Facts about build 1.0.2.1: addresses and structure offsets | `game/addr.rs` |
| Checked reads of game memory, scans | `game/mem.rs` |
| The radio object: station list, wheel, the player's station | `game/radio.rs` |
| Writing protected memory (vtable slots, code) with the old value checked first | `patch.rs` |
| Function detours (near thunks, trampolines; chains onto another mod's jump) | `detour.rs` |
| Our station: copy of an idle station, wheel slot, UI row, label | `station.rs` |
| Spotify's audio into the station's streams (stream player vtable hook) | `route.rs` -> core `route` |
| Spotify's audio capture (WASAPI process loopback) | `capture.rs` |
| Spotify through Windows' media session (status, track, commands) | `media.rs` |
| Spotify's session volume, volume file, exit guard | `volume.rs` |
| Main loop: game view, playback controller, volume, feeding | `director.rs` -> core `playback`, `route::Activity` |
| Song and artist text, only for our station | `songtext.rs` |
| Every artist from Spotify's now-playing bar (UI Automation) | `artists.rs` |
| The station icon and album covers on the wheel (the game's texture creation) | `icon.rs`, `picture.rs` |
| Dancing to the beat (a stand-in music stream for the dance code) | `dance.rs` -> core `tempo` |
| The extras thread: icon, covers, song text, artists, shortcuts | `extras.rs` |
| Controller shortcuts (XInput, DualSense over HID) | `controls.rs`, wired in `extras.rs` |

Every patch site is checked before it is touched (the vtable slot must hold the game's function, a function's first
bytes must be its known prologue or another mod's jump), so another build is refused instead of corrupted.

The icon: our wheel row gets the icon key of a station that is never on the wheel; once the game has loaded that
icon into its texture slot, the slot gets a texture of ours, made with the game's own texture creation over our
256 x 256 pixels. A cover is a second texture whose view record replaces ours in one aligned pointer write, so a draw
already submitted keeps the old record.

Dancing: the game's dance code asks a station for its music stream to read the song's tempo, beat grid and sections.
Our station has no such stream, so the dance code's call sites get a stand-in stream of ours: one danceable section,
four beats to the bar, the BPM and beat phase estimated by core `tempo` from the captured audio, shifted by the audio
queued ahead of the game. Other stations get their real stream.

## Audio path

```
Spotify.exe --(WASAPI process loopback, capture.rs)--> x 1/LOW compensation --> ring (core route::Ring)
  --> per mixer tick (256 frames, 48 kHz, core route::Mixer): [audio] chain (core dsp:
      normalizer -> gain_db -> limiter) --> + carrier headroom --> the game's stream player buffers (route.rs)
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

The main thread (`director.rs`) feeds the controller one `Observation` every 50 ms (Spotify's status is read every
250 ms): station active (core `route::Activity`: the player's radio is on our station and its streams run, or the game
keeps running them after that, or a world radio with `world_radios`), audio route ready (hook in, capture running),
Spotify's status. It carries out the `Output`: the volume is lowered before any play goes out and restored only when
the controller allows it; at most one media command (not waited for: acknowledgements are not trusted); audio is fed
into the game only while Spotify is confirmed lowered and compensated.

With `exclusive = false` the same controller runs in classic mode: Spotify belongs to the desktop (volume restored)
whenever the station does not play it, always after a confirmed pause; Spotify started by hand is left alone, and
`pause_on_start` pauses it once at the first look.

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
