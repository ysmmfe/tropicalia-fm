//! Where the plugin spends time, per piece, written to the log once a minute (`perf: ...`).
//!
//! Probes on the game's own threads (`audio`, `dance`, `text`) show what the game waits for; the others run on the
//! plugin's threads and show what competes with the game for the processor. Each line covers the last minute only.

use tropicalia_fm_core::perf::Probe;

/// The stream hook's own work for our station, once per audio tick (not the game's decode before it).
pub static AUDIO: Probe = Probe::new();
/// The stand-in stream lookups the game's dance code makes (many peds can ask in one frame).
pub static DANCE: Probe = Probe::new();
/// The song-text hooks the radio wheel and HUD call.
pub static TEXT: Probe = Probe::new();
/// One pass of the main loop, without its sleep.
pub static DIRECTOR: Probe = Probe::new();
/// Reading Spotify's playback status from the media session (every 250 ms).
pub static MEDIA_STATUS: Probe = Probe::new();
/// One pass of the extras thread, without its sleep (track, cover, artists, controller, icon).
pub static EXTRAS: Probe = Probe::new();
/// Reading the song's artists from Spotify's window (UI Automation).
pub static ARTISTS: Probe = Probe::new();
/// Getting and decoding the album cover.
pub static COVER: Probe = Probe::new();
/// Tempo estimate of the captured audio (once a second while the dance is on).
pub static TEMPO: Probe = Probe::new();
/// Looking for Spotify's process.
pub static PROCESSES: Probe = Probe::new();

/// One log line with every probe, which also starts them over.
pub fn report() -> String {
    let all: [(&str, &Probe); 10] = [
        ("audio hook", &AUDIO),
        ("dance hook", &DANCE),
        ("song text hooks", &TEXT),
        ("main loop", &DIRECTOR),
        ("media status", &MEDIA_STATUS),
        ("extras loop", &EXTRAS),
        ("artists", &ARTISTS),
        ("cover", &COVER),
        ("tempo", &TEMPO),
        ("process search", &PROCESSES),
    ];
    let parts: Vec<String> = all.iter().map(|(name, p)| format!("{name}: {}", p.take())).collect();
    format!("perf (last minute): {}", parts.join("; "))
}
