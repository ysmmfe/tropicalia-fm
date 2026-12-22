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

> **0.1.0, tested in game** on Windows 11, GTA VI 1.0.2.1, VODKA 0.7.5 and Spotify Desktop.
> An independent fan project, not affiliated with Rockstar Games, Take-Two Interactive or Spotify.

## In the game

<p align="center">
  <img src="docs/media/wheel-12.jpg" alt="The radio wheel with Tropicalia FM selected: the album cover as its icon, the song and the artist below" width="420">
  <img src="docs/media/wheel-18.jpg" alt="Tropicalia FM on the wheel after a skip: the next album's cover, song and artist" width="420">
</p>
<p align="center"><i>Tropicália FM on the radio wheel: the album cover as its icon, the song and the artist, updated when the song changes.</i></p>

<p align="center">
  <img src="docs/media/home-radio.jpg" alt="A radio in an apartment in the game, ready to tune to the station" width="640">
</p>
<p align="center"><i>Radios in the world (home, gym, shops) play it too.</i></p>

Captures from the game on the setup above, from a recording by the project's tester.

## Install

1. **Download** `tropicalia-fm-<version>.zip` from the [latest release](../../releases/latest).
2. **Extract it** and copy its **`mods`** folder into your loader's folder. With VODKA, paste
   `%LOCALAPPDATA%\VODKA` in File Explorer's address bar and drop the `mods` folder there (say yes to merging).
3. **Play**: open Spotify, start the game and pick **Tropicalia FM** on the radio wheel.

That's it. If you used another plugin that adds a Spotify station, delete it first, or you will get two stations.

**Uninstall**: with the game closed, delete the `tropicalia-fm` files from the `mods` folder. If a
`tropicalia-fm-volume.txt` is there, start and close the game once first: it holds Spotify's volume to put back.

<details>
<summary>Check the download is genuine (optional)</summary>

Each release lists `SHA256SUMS.txt` next to the zip. In PowerShell, in your Downloads folder:

```powershell
Get-FileHash .\tropicalia-fm-0.1.0.zip -Algorithm SHA256
```

The code it prints must be the one on the zip's line in `SHA256SUMS.txt`. If it is not, delete the file. The
release's `BUILD-REPORT.md` names the commit it was built from and the tests that passed.
</details>

## What it does

- **Its own station on the radio wheel**, next to the game's stations (which are left untouched), with its own icon,
  or the **album cover** of the song playing (`album_art`).
- **Through the game's audio**: car speakers, your home radio, the gym, shops (`world_radios`), with distance and
  rooms like any station.
- **Song and every artist** on the wheel ("Ana, Bia & Carla").
- **As loud as the game's stations**: Spotify's loudness is measured and matched, with a limiter, for streamed songs
  and local files alike.
- **Spotify follows the radio**: tune in and it plays; switch station, open the pause menu or close the game and it
  pauses. While the game runs it is heard only through the game, and its volume comes back when you quit, even after
  a crash.
- **People dance to the beat** of the song playing.
- **Controller shortcuts**: hold d-pad left and press B (next), X (previous) or Y (pause / resume).
- **Safe by design**: no internet access, no telemetry, no login, no Spotify credentials, no admin rights.

## Requirements

- **Windows 11** (Windows 10 is untested).
- **GTA VI build 1.0.2.1** with a loader for `.asi` plugins: VODKA (tested with 0.7.5); larp and other `.asi`
  loaders are untested. The plugin uses nothing specific to one loader (it is a plain DLL that finds the game image
  by itself), but that is not a test: to try another loader, follow
  [the loader checks](docs/testing/manual-test-matrix.md#loader-compatibility) and report the result. Any other game
  build is detected and left alone.
- The **Spotify desktop app** (Free or Premium), not the web player.
- A controller is optional (Xbox-compatible or DualSense).

## Configuration

Everything lives in `tropicalia-fm.toml` next to the `.asi`; the shipped file is ready to use. The [shipped file](examples/tropicalia-fm.toml)
documents every setting. A missing file, a typo or an out-of-range value never stops the game: that value uses its
default, and the reason is written to `tropicalia-fm.log`.

| Section | Setting | Default | What it does |
| --- | --- | --- | --- |
| `[station]` | `world_radios` | `false` (`true` in the shipped file) | Radios in the world (home, gym, shops) play your music too |
| | `label` | `"Tropicalia FM"` | The station's name on the wheel (accented letters may not show in the game's font) |
| `[playback]` | `exclusive` | `false` (`true` in the shipped file) | Spotify follows the radio and is heard only through the game |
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


### How playback follows the radio (`exclusive = true`)

1. Select the station: Spotify plays, through the game only.
2. Switch station, or open the pause menu: it pauses after `leave_grace_ms` (so scrolling past the station does not).
   Come back and it plays again.
3. Press play in Spotify while the station is off: it is paused again (`manual_play = "pause"`), or handed back to the
   desktop at its normal volume (`"release"`).
4. Close the game: Spotify is paused and its volume put back. If the game crashes, a small helper left behind by the
   plugin does the same as soon as the game is gone.

With `exclusive = false` Spotify stays a desktop app whenever the station is not playing it.

## Controls

| Action | Controller | Keyboard |
| --- | --- | --- |
| Next track | Hold d-pad left + **B** (Circle) | Media key *Next track* |
| Previous track | Hold d-pad left + **X** (Square) | Media key *Previous track* |
| Pause / resume | Hold d-pad left + **Y** (Triangle) | Media key *Play/Pause* |

Shortcuts only act while the game plays the station, and only while the game window is in front. Like Spotify's own
button, *previous* first goes back to the start of the song when it has played for more than a few seconds.

## Troubleshooting

- **The station is not on the wheel**: check `tropicalia-fm.log` next to the `.asi`. It names the game build it found;
  on any build other than 1.0.2.1 the plugin changes nothing.
- **Another loader**: the log starts with an `environment:` block (host process, plugin path, the loader's files) and a
  `game:` line. If there is no log at all, the loader did not load the `.asi` (check its own folder and log); if the
  log says `no supported build` or `no module large enough`, attach it to an issue.
- **Silence on the station**: is Spotify the desktop app, and running? The log's `playback:` lines show what the
  plugin sees (`Spotify NotRunning` otherwise), and a `capture:` line says whether Spotify's audio could be captured.
- **Too quiet / too loud**: keep Spotify's own volume at 100 %. The log's `stats:` line (once a minute) shows the
  measured level and the gain; `gain_db` adds a fixed amount.
- **Spotify plays on the desktop after closing the game**: with `exclusive = true` this should not happen; please
  open an issue with the log. With `exclusive = false` it is expected.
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
- Accented letters in the station's name may not show in the game's font.
- Tested on one setup (above); [PROJECT_STATUS.md](PROJECT_STATUS.md) lists what was and was not tested.

## License and credits

MIT, see [LICENSE](LICENSE). Dependencies and their licenses: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
Spotify is a trademark of Spotify AB. Grand Theft Auto is a trademark of Take-Two Interactive. No game files, music or
third-party artwork are distributed; the screenshots are captures of the game and show album covers as Spotify
provides them.
