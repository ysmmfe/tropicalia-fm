<p align="center">
  <img src="assets/icon.png" alt="Tropicália FM icon: a striped sunset over the sea" width="128">
</p>

<h1 align="center">Tropicália FM</h1>

<p align="center"><b>Your Spotify as a real station on GTA VI's radio wheel, played through the game's own audio.</b></p>

<p align="center">
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="#install">Install</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#troubleshooting">Troubleshooting</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="PROJECT_STATUS.md">Project status</a>
</p>

> **Status: experimental test build (0.1.0-rc.2), not yet validated in game.** Everything below is implemented and
> unit-tested, but none of it has been confirmed in the game yet; [PROJECT_STATUS.md](PROJECT_STATUS.md) says what has
> been checked and how.
>
> Tropicália FM is an independent fan project. It is not affiliated with, endorsed by or sponsored by Rockstar
> Games, Take-Two Interactive or Spotify.

## Why

Listening to Spotify in another window while you play is not the same as hearing *your* music on the radio of the
car you're driving. Tropicália FM puts a station on the game's radio wheel and feeds it with what the Spotify desktop
app plays, through the game's own audio engine: the car's speakers, distance, interiors and the game's radio volume
all apply, exactly like the built-in stations.

## Features (0.1.0)

- **A station on the radio wheel**, with a name of your choice (`label`), next to the game's stations. The built-in
  stations are not touched. It has **its own icon** on the wheel, and with `album_art = true` the icon becomes **the
  album cover** of the song playing.
- **Through the game's audio engine**: vehicles, your home radio, the gym, shops and other radios in the world
  (`world_radios = true`), with the game's spatial effects.
- **Song and every artist** on the wheel ("Ana, Bia & Carla"), updated live when the track changes. Windows only
  passes on the first artist; the others are read from the now-playing bar of Spotify's own window. The song text only
  replaces the station's own text; other stations always keep theirs.
- **People dance to the beat**: on-foot characters who dance to the radio follow the tempo of the song playing,
  measured from Spotify's audio.
- **Exclusive game playback** (experimental): while the game runs, Spotify is heard **only** through the game. Select
  the station and it plays; switch away, pause the game or close it and Spotify pauses; its own volume comes back
  only after Spotify has been *seen* paused. Driven by an explicit, tested state machine.
- **As loud as the game's stations**: Spotify's level is measured (ITU-R BS.1770) and steered to the game's
  loudness, with bounded gain, slow ramps and a peak limiter. Local files and streamed songs alike, since it measures
  what actually plays.
- **Controller shortcuts**: hold d-pad left (radio wheel) and press B / X for next / previous, Y to pause or resume.
  Xbox-compatible pads and the DualSense. Keyboard media keys work too (that is Windows and Spotify, not the plugin).
- **Safe by design**: no network access, no telemetry, no accounts, no Spotify credentials, no admin rights.

## Demonstrations

No screenshots or recordings are published yet: only real captures from the game will be. Wanted (see
[docs/media-checklist.md](docs/media-checklist.md)): the station on the wheel, the song text, the album cover, a home
radio playing it, and a short clip of exclusive playback (select, switch, pause, resume).

## Requirements

- **Windows 11** (capturing one app's audio needs a recent Windows; Windows 10 is untested).
- **GTA VI, build 1.0.2.1** running on a PC runtime that loads `.asi` plugins (VODKA; larp; or an .asi loader such as
  VISE). Any other game build is detected and left alone.
- The **Spotify desktop app** from spotify.com (Free or Premium). Not the web player.
- A controller is optional.

### Compatibility

| Runtime / loader | Status |
| --- | --- |
| VODKA | Reference environment; validation pending |
| larp | Not tested by this project |
| VISE / ViceASI loaders | Not tested by this project |

## Install

1. Download `tropicalia-fm-<version>.zip` from [Releases](../../releases).
2. **Verify it** against the `SHA256SUMS.txt` published on the same release page (not the one inside the zip):
   in PowerShell, `Get-FileHash .\tropicalia-fm-<version>.zip -Algorithm SHA256` (or
   `certutil -hashfile tropicalia-fm-<version>.zip SHA256`) must print the code on the zip's line. If it differs,
   delete the file. The release's `BUILD-REPORT.md` names the commit it was built from and the tests that passed.
3. Extract it and, with the game closed, copy the contents of its **`mods`** folder (`tropicalia-fm.asi` and
   `tropicalia-fm.toml`) into the game's `mods` folder (where your loader reads `.asi` files). `LEIA-ME.txt` in the
   zip repeats these steps.
   - If you use another plugin that adds a Spotify station, **remove it** first: two of them would fight over the
     same wheel slot.
4. Open Spotify, pick a playlist, then pause it (with exclusive playback it is paused for you anyway).
5. Start the game and choose the station on the radio wheel.

You do not need Rust, Visual Studio or any build tools.

**Uninstall:** with the game closed, delete `tropicalia-fm.asi`, `tropicalia-fm.toml` and `tropicalia-fm.log`. If a
`tropicalia-fm-volume.txt` is there, start and close the game once first (it holds Spotify's volume to put back), or
set Spotify's volume in Windows' volume mixer yourself and delete it.

## Configuration

Everything lives in `tropicalia-fm.toml` next to the `.asi`. The [shipped file](examples/tropicalia-fm.toml)
documents every setting. A missing file, a typo or an out-of-range value never stops the game: that value uses its
default, and the reason is written to `tropicalia-fm.log`.

| Section | Setting | Default | What it does |
| --- | --- | --- | --- |
| `[station]` | `world_radios` | `false` (`true` in the shipped file) | Radios in the world (home, gym, shops) play your music too |
| | `label` | `"Tropicalia FM"` | The station's name on the wheel (accented letters may not show in the game's font) |
| `[playback]` | `exclusive` | `false` (`true` in the shipped file) | Exclusive game playback (experimental) |
| | `pause_on_start` | `true` | Without exclusive playback: pause a Spotify that is playing when the game starts |
| | `manual_play` | `"pause"` | Exclusive mode: Spotify started by hand while the station is off is paused again, or `"release"`d to the desktop |
| | `leave_grace_ms` | `2000` | How long the station may be silent (scrolling the wheel) before Spotify pauses |
| | `command_timeout_ms` | `2500` | When a play/pause that did not show up in Spotify is sent again |
| `[audio]` | `normalize` | `true` | Measured loudness normalization to `target_lufs` |
| | `target_lufs` | `-14.0` | The game's own songs play at about -14 LUFS |
| | `max_boost_db` / `max_cut_db` | `12` / `6` | Limits of the normalizer |
| | `gain_db` | `0.0` | Extra fixed gain (-12 to +12 dB) |
| | `prevent_clipping` | `true` | Peak limiter at -1 dBFS |
| `[interface]` | `album_art` | `false` (`true` in the shipped file) | The album cover as the station's icon on the wheel |
| `[controls]` | `controller` | `true` | Controller shortcuts |


### Exclusive game playback

With `exclusive = true`:

1. Open Spotify, choose a playlist and its first track, pause it, minimize Spotify.
2. Start the game and select the station: the music starts, through the game only.
3. Switch station: it pauses (after `leave_grace_ms`, so scrolling past the station doesn't). Pause the game: it
   pauses. Come back: it plays.
4. Press play in Spotify while the station is off: it is paused again (`manual_play = "pause"`), or handed back to the
   desktop at its normal volume (`"release"`).
5. Close the game: Spotify is paused and its volume restored only once it is seen paused. If the game crashes, a
   small helper process left behind by the plugin does the same as soon as the game is gone.

The game's pause menu is not detected directly yet; the plugin relies on the game stopping the station's streams in
the pause menu, which is still to be confirmed in game. See [docs/architecture.md](docs/architecture.md).

## Controls

| Action | Controller | Keyboard |
| --- | --- | --- |
| Next track | Hold d-pad left + **B** (Circle) | Media key *Next track* |
| Previous track | Hold d-pad left + **X** (Square) | Media key *Previous track* |
| Pause / resume | Hold d-pad left + **Y** (Triangle) | Media key *Play/Pause* |

Shortcuts only act while the game plays the station, and only while the game window is in front. Custom keyboard
shortcuts are on the [roadmap](ROADMAP.md).

## Troubleshooting

- **The station is not on the wheel**: check `tropicalia-fm.log` next to the `.asi`. It names the game build it found;
  on any build other than 1.0.2.1 the plugin changes nothing.
- **Silence on the station**: is Spotify the desktop app, and running? The log's `playback:` lines show what the
  plugin sees (`Spotify NotRunning` otherwise), and a `capture:` line says whether Spotify's audio could be captured.
- **Too quiet / too loud**: keep Spotify's volume slider at 100 % and its *Normalize volume* on (level *Normal*). The
  normalizer corrects up to `max_boost_db`; the log's `stats:` line (once a minute) shows the measured level and the gain.
- **Spotify plays on the desktop after closing the game**: with `exclusive = true` this should not happen; please
  open an issue with the log. Without it (`exclusive = false`), Spotify belongs to the desktop whenever the station is not playing it: that is
  expected.
- **Antivirus or microphone prompt**: capturing Spotify's audio uses Windows' per-app loopback, which some antivirus
  products report as microphone access. No audio leaves your PC.
- **Something else**: [open a bug report](../../issues/new?template=bug_report.yml) with `tropicalia-fm.log`
  (it contains song titles; remove anything you don't want to share).

## FAQ

**Does it need a Spotify account login or API key?** No. It reads what the desktop app shares with Windows' media
controls and captures its audio locally.

**Does it work with Spotify Free?** Yes, the app plays as usual, ads included.

**Is it safe to use online?** The plugin is meant for local, single-player modding setups. It does not touch
anti-cheat, DRM or authentication, and you should not use mods where the game's terms forbid them.

**Does it send data anywhere?** No. The plugin makes no network connections. New versions are published on this
repository's Releases page with SHA-256 checksums.

## Building from source

Requirements: Rust (the exact version is pinned in `rust-toolchain.toml`) with the MSVC target, on Windows.

```powershell
cargo test -p tropicalia-fm-core          # platform-independent logic (also runs on Linux/macOS)
cargo test -p tropicalia-fm --lib         # the plugin's own tests (Windows)
cargo build --release -p tropicalia-fm    # target\release\tropicalia_fm.dll -> rename to tropicalia-fm.asi
```

CI does the same on every push (fmt, clippy, tests, release build, SHA-256, build report); see
[.github/workflows/ci.yml](.github/workflows/ci.yml) and [CONTRIBUTING.md](CONTRIBUTING.md).

## Known limitations

- Only GTA VI build 1.0.2.1 is supported; every address is specific to it.
- The station's wheel label is fixed for 0.1.0; a configurable label is on the roadmap.
- The pause menu is inferred from the game stopping the station's streams, not detected directly.
- Custom keyboard shortcuts are not implemented yet; media keys work.
- Nothing has been validated in game yet: see [PROJECT_STATUS.md](PROJECT_STATUS.md).

## License and credits

MIT, see [LICENSE](LICENSE). Dependencies and their licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
Spotify is a trademark of Spotify AB. Grand Theft Auto is a trademark of Take-Two Interactive. No game files, music or
third-party artwork are distributed.
