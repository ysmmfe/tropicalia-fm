# Security policy

Tropicália FM is a native plugin that runs inside the game process, so security is a priority.

## What the plugin does and does not do

- Runs with the game's own rights. It never asks for administrator rights.
- Makes **no network connections**: no telemetry, analytics, crash upload or update checks.
- No account, login or Spotify credentials. It only uses what the Spotify desktop app shares with Windows' media
  controls, and captures Spotify's audio locally.
- Writes only next to the plugin: its log and the small state files it needs (for example the saved Spotify volume
  used to restore it after a crash).
- To restore Spotify's volume after a crash it may start one helper process: `rundll32.exe` running the plugin's own
  guard entry point, which waits for the game to exit, restores the volume and ends. It runs nothing else.
- Does not touch anti-cheat, DRM, authentication or online services, and must not be used to.

## Supported versions

Only the latest release receives fixes.

## Reporting a vulnerability

Please do not open a public issue for a vulnerability. Use GitHub's private vulnerability reporting
("Security" tab -> "Report a vulnerability") on this repository with the version, what you found and how to
reproduce it. You will get an answer within 7 days.

## Verifying a download

Compare the SHA-256 of the files you downloaded with `SHA256SUMS.txt` from the same release and with
`BUILD-REPORT.md`, which names the exact commit and CI run that produced them.
