# Manual validation matrix (in game)

These checks need the real game, Spotify and audio hardware, so they cannot run in CI. A release is **stable** only
when every *critical* row has passed on that release. Record results in a "Validation report" issue (template in
`.github/ISSUE_TEMPLATE`) with `tropicalia-fm.log` attached.

Environment of the reference run: Windows 11, GTA VI 1.0.2.1, VODKA, Spotify Desktop from spotify.com, a controller,
no other mods. Unless a row says otherwise use the shipped `tropicalia-fm.toml` (`exclusive = true`,
`world_radios = true`).

Before each session: Spotify open, a playlist chosen, its first track selected and paused, Spotify minimized. Note the
Spotify volume in the Windows volume mixer (it must be the same after the session).

Result codes: **P** pass, **F** fail (describe), **N/A**, **–** not run.

## Station, audio and metadata

| ID | Critical | Scenario | Steps | Expected |
| --- | --- | --- | --- | --- |
| S-01 | yes | Station on the wheel | Load the world, open the radio wheel | Station present with its label ("Tropicalia FM") and its own icon (sunset over the sea); native stations unchanged |
| S-02 | yes | Vehicle radio | Get in a car, select the station | Music from Spotify through the car's speakers; desktop silent |
| S-03 | yes | Home radio | Turn on the home radio, tune to the station | Music plays from the radio, with distance/room effect |
| S-04 | yes | Gym radio | Same at the gym | As S-03 |
| S-05 | no | Shop / other world radio | Same at a shop | As S-03 |
| S-06 | yes | Spatial effects | Walk away from a world radio; enter/leave a car with the door open | Volume and filtering follow the game like a native station |
| M-01 | yes | Title and artist | Look at the wheel while a song plays | Correct title and artist |
| M-02 | yes | Track change | Skip to the next song in Spotify | Wheel updates within ~1 s |
| M-04 | yes | Every artist | Play a song with two or more artists | All of them on the wheel ("A, B & C") within ~2 s |
| M-05 | yes | Album cover | `album_art = true`; play songs from two albums | The wheel icon becomes each album's cover within ~6 s |
| M-06 | no | No cover | A local file without a picture | The station icon comes back |
| M-07 | no | Load a save | Load a save with a cover showing, open the wheel | Icon or cover shown again; no crash |
| D-01 | yes | Dancing to the beat | On foot next to a radio on our station, a dancer nearby (club, party) | Dancers move with the music's beat; log `dance streams` > 0 |
| M-03 | yes | Other stations untouched | Tune to two native stations, on foot and in a car | Their own song names, never Spotify's |
| A-01 | yes | Loudness vs native stations | Alternate between a native station and ours for a few songs | Similar perceived loudness; log `stats:` line shows input LUFS and normalizer gain |
| A-02 | yes | Quiet Spotify | Spotify slider at 60 % | Normalizer raises it (log); still close to native loudness |
| A-03 | yes | No clipping | A very loud song, `gain_db = 6` | No crackle; log shows limiter count > 0 |
| A-04 | no | Normalizer off | `normalize = false` | Spotify's level passes unchanged (log shows normalizer 0 dB) |
| A-05 | no | Local file | Play a Spotify local file | Same loudness as streamed songs |

## Exclusive playback and transitions

| ID | Critical | Scenario | Steps | Expected |
| --- | --- | --- | --- | --- |
| P-01 | yes | Start from paused Spotify | Select the station | Music starts within ~1 s; Spotify desktop never audible |
| P-02 | yes | Switch station | Tune to a native station | Our music pauses after ~2 s; no desktop audio |
| P-03 | yes | Pause menu | Open the pause menu while the station plays | Music pauses (log shows `Leaving` then `Pausing`); **record whether the log says the game stopped playing the station** |
| P-04 | yes | Resume | Close the pause menu | Music continues |
| P-05 | yes | Enter/leave vehicle | Leave the car with the station on, walk away, get back in | Follows the radio state; no desktop audio |
| P-06 | yes | Scrolling the wheel | Scroll past the station and back quickly | No pause, no skip |
| P-07 | yes | Manual play while station off | On a native station, press play in Spotify | Paused again within ~1 s (`manual_play = "pause"`) |
| P-08 | no | Release policy | `manual_play = "release"`, repeat P-07 | Spotify plays on the desktop at normal volume; selecting the station takes it back |
| P-09 | yes | Controller skip | Hold d-pad left + B / X | Next / previous song |
| P-10 | no | Controller pause | Hold d-pad left + Y (Triangle) | Pause / resume; check Y does nothing unwanted in the game |
| P-11 | yes | Spotify minimized | Whole session with Spotify minimized | Works the same |
| P-12 | no | Non-exclusive mode | `exclusive = false` | Spotify plays through the game while the station is on and is handed back to the desktop after the grace |

## Recovery and shutdown

| ID | Critical | Scenario | Steps | Expected |
| --- | --- | --- | --- | --- |
| R-01 | yes | Normal exit | Quit the game while the station plays | Spotify ends **paused**; its mixer volume back to what it was; no burst of sound |
| R-02 | yes | Crash / kill | Kill the game process in Task Manager while the station plays | Within seconds the guard pauses Spotify and restores its volume (log `guard:` lines) |
| R-03 | yes | Spotify closed mid-game | Close Spotify while the station plays, reopen it | Station silent while closed; reopened Spotify not audible on desktop; station plays again |
| R-04 | no | Spotify started after the game | Start the game first, then Spotify | Station works once Spotify runs |
| R-05 | no | Audio device change | Switch the default output device while playing | Audio continues on the new device (or recovers within seconds); note what happens |
| R-06 | yes | Volume restored | After R-01 and R-02, compare Spotify's mixer volume with the start | Identical |

## Performance and compatibility

| ID | Critical | Scenario | Steps | Expected |
| --- | --- | --- | --- | --- |
| C-01 | no | CPU / memory | 10 min with the station on; Task Manager | No noticeable FPS change; memory stable |
| C-02 | no | Long session | 1 h+ session | No crash; log has no repeated errors |
| C-03 | yes | Settings errors | Put `gain_db = 99` and a typo key in the file | Game starts; log names both problems |
| C-04 | no | Fresh install | Follow the README install on a clean mods folder | Works without other files |

## Loader compatibility

Run these (after S-01) on any `.asi` loader other than the reference one, with the shipped `tropicalia-fm.toml`.
A loader is only called compatible after every critical row here and the critical rows of the sections above pass on
it, and the report names the loader, its version and where the plugin was placed. Attach `tropicalia-fm.log`.

| ID | Critical | Scenario | Steps | Expected |
| --- | --- | --- | --- | --- |
| L-01 | yes | Plugin is loaded | Put `tropicalia-fm.asi` and `tropicalia-fm.toml` where the loader reads plugins, start the game, reach the world | `tropicalia-fm.log` appears **next to the `.asi`** and starts with `loaded from`, then an `environment:` block (twice: at load and after the game image was found) naming the host process, the `.asi` and the loader's own files |
| L-02 | yes | Game image and build | Read the log after the world has loaded | A `game:` line with `build 1.0.2.1` (it may say `by code`). A `no supported build` or `no module large enough` line is a fail: attach the log |
| L-03 | yes | Station | S-01 and S-02 (station on the wheel, Spotify plays) | Both pass |
| L-04 | yes | Exit guard | R-01 and R-02 | Both pass; `guard:` lines in the log after the kill |

## Result sheet

| ID | Result | Notes |
| --- | --- | --- |
| S-01 | – | |
| … | | |
