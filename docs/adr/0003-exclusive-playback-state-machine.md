# ADR 0003: Exclusive playback as an explicit state machine; never restore volume on a timer

- Status: accepted (2026-12-14)

## Context

After pausing the game or leaving the station, Spotify must not come back loud on the desktop. Restoring the volume
a fixed time after a pause *request* fails whenever the pause is late or refused, and loose booleans layered on top of
other conditions make the combinations impossible to reason about or test.

## Decision

A `Controller` with named states and one transition function. Volume is restored only after Spotify's status shows
it paused (settled) or after the player explicitly released it. Commands are idempotent and retried with a bounded
count and back-off. Shutdown in a crash is handled by the exit guard with the same rule.

## Consequences

- If Spotify never confirms the pause, it stays inaudible (lowered) instead of risking a loud burst; the log says so
  and the guard keeps trying after the game exits.
- `leave_grace_ms` trades a little unheard music (Spotify keeps playing lowered) for not pausing while the wheel is
  scrolled.
- With `exclusive = false` the plugin never sends commands; Spotify keeps playing on the desktop when the station is
  not selected, for players who prefer that.
