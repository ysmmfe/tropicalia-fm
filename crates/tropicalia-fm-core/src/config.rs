//! The settings file (`tropicalia-fm.toml` next to the plugin).
//!
//! Design rules:
//! - The game must never fail to start because of a settings file. A missing file, a syntax error or a bad value
//!   falls back to safe defaults, and every problem becomes a [`Diagnostic`] that the plugin writes to its log.
//! - Each value is validated on its own: one bad value only resets that value.
//! - Unknown keys are reported (they are usually typos), never fatal.
//!
//! Only settings that the plugin actually implements are in the schema. See `examples/tropicalia-fm.toml` for the
//! documented file shipped with releases.

use crate::keys;
use std::fmt;

/// File name looked for next to the plugin.
pub const FILE_NAME: &str = "tropicalia-fm.toml";

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub station: Station,
    pub playback: Playback,
    pub audio: Audio,
    pub interface: Interface,
    pub controls: Controls,
    pub recap: Recap,
    pub diagnostics: Diagnostics,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    /// Radios in the world (home, gym, shops, other cars) tuned to the station play the music too, not only the
    /// player's own radio.
    pub world_radios: bool,
    /// The station's name on the radio wheel.
    pub label: String,
}

/// The wheel label's default. Plain ASCII: the game's font may not have every accented letter.
pub const DEFAULT_LABEL: &str = "Tropicalia FM";
/// Longest label accepted, in bytes.
pub const MAX_LABEL_BYTES: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct Playback {
    /// Exclusive game playback: while the game runs, Spotify is only heard through the game and the game decides when
    /// it plays (see `playback` module).
    pub exclusive: bool,
    /// Spotify already playing on the PC when the game world loads is paused once. Always on in exclusive mode.
    pub pause_on_start: bool,
    /// Exclusive mode: what to do when Spotify is started by hand while the station is not playing.
    pub manual_play: ManualPlayPolicy,
    /// How long the station may be silent in the game (wheel scrolled past it, a short gap) before Spotify is paused.
    pub leave_grace_ms: u64,
    /// How long a play or pause command may take to show in Spotify's playback status before it is sent again.
    pub command_timeout_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualPlayPolicy {
    /// Pause it again: the game owns playback while it runs (default).
    Pause,
    /// Give Spotify back to the desktop (its volume is put back) until the station is selected again.
    Release,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    /// Fixed gain on top of everything else, in dB.
    pub gain_db: f32,
    /// Adaptive loudness normalization of everything that comes from Spotify.
    pub normalize: bool,
    /// Loudness target of the normalization (LUFS). The game's own songs play at about -14 LUFS.
    pub target_lufs: f32,
    /// The most the normalization may raise a quiet signal, in dB.
    pub max_boost_db: f32,
    /// The most the normalization may lower a loud signal, in dB.
    pub max_cut_db: f32,
    /// Soft peak limiter at the end of the chain.
    pub prevent_clipping: bool,
    /// How far one volume key press moves the station's own volume, in dB.
    pub volume_step_db: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interface {
    /// The song's album cover as the station's wheel icon.
    pub album_art: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Controls {
    /// Controller shortcuts for next / previous track.
    pub controller: bool,
    /// Keyboard shortcuts (the keys below), only while the game window is in front.
    pub keyboard: bool,
    /// The keys, as virtual-key codes; `None` turns a key off.
    pub keys: Keys,
    /// How far the seek keys jump, in seconds.
    pub seek_seconds: u32,
}

/// One key per action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub next: Option<keys::Vk>,
    pub previous: Option<keys::Vk>,
    pub play_pause: Option<keys::Vk>,
    pub shuffle: Option<keys::Vk>,
    pub repeat: Option<keys::Vk>,
    pub seek_forward: Option<keys::Vk>,
    pub seek_back: Option<keys::Vk>,
    pub volume_up: Option<keys::Vk>,
    pub volume_down: Option<keys::Vk>,
}

impl Default for Keys {
    /// The numeric keypad as a pad: 4 / 5 / 6 previous, play-pause, next; 7 / 9 seek; 1 / 3 volume; 8 / 2 shuffle,
    /// repeat. The game does not use the keypad on foot or in a car.
    fn default() -> Keys {
        Keys {
            previous: Some(0x64),
            play_pause: Some(0x65),
            next: Some(0x66),
            seek_back: Some(0x67),
            seek_forward: Some(0x69),
            volume_down: Some(0x61),
            volume_up: Some(0x63),
            shuffle: Some(0x68),
            repeat: Some(0x62),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostics {
    /// Write `tropicalia-fm-probe.txt` next to the plugin: class names found in the game and what the player's
    /// vehicle is. Read-only; for development, off by default.
    pub probe: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recap {
    /// Write the session recap (a page with the songs of the session) next to the plugin.
    pub enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            station: Station { world_radios: false, label: DEFAULT_LABEL.to_string() },
            playback: Playback {
                exclusive: false,
                pause_on_start: true,
                manual_play: ManualPlayPolicy::Pause,
                leave_grace_ms: 2000,
                command_timeout_ms: 2500,
            },
            audio: Audio {
                gain_db: 0.0,
                normalize: true,
                target_lufs: -14.0,
                max_boost_db: 12.0,
                max_cut_db: 6.0,
                prevent_clipping: true,
                volume_step_db: 2.0,
            },
            interface: Interface { album_art: false },
            controls: Controls { controller: true, keyboard: false, keys: Keys::default(), seek_seconds: 10 },
            recap: Recap { enabled: true },
            diagnostics: Diagnostics { probe: false },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The file could not be used at all; defaults are in effect.
    Error,
    /// One value was ignored; its default is in effect.
    Warning,
    /// Accepted, but worth knowing (an old key name).
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        write!(f, "{FILE_NAME}: {s}: {}", self.message)
    }
}

/// Parsed settings and everything worth logging about them.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub diagnostics: Vec<Diagnostic>,
}

const SECTIONS: &[(&str, &[&str])] = &[
    ("station", &["world_radios", "label"]),
    ("playback", &["exclusive", "pause_on_start", "manual_play", "leave_grace_ms", "command_timeout_ms"]),
    (
        "audio",
        &["gain_db", "normalize", "target_lufs", "max_boost_db", "max_cut_db", "prevent_clipping", "volume_step_db"],
    ),
    ("interface", &["album_art"]),
    (
        "controls",
        &[
            "controller",
            "keyboard",
            "seek_seconds",
            "key_next",
            "key_previous",
            "key_play_pause",
            "key_shuffle",
            "key_repeat",
            "key_seek_forward",
            "key_seek_back",
            "key_volume_up",
            "key_volume_down",
        ],
    ),
    ("recap", &["enabled"]),
    ("diagnostics", &["probe"]),
];

/// Settings from the file's text. `None` (no file) gives the defaults with no diagnostics.
pub fn load(text: Option<&str>) -> Loaded {
    let mut diagnostics = Vec::new();
    let Some(text) = text else { return Loaded { config: Config::default(), diagnostics } };
    let table = match text.parse::<toml::Table>() {
        Ok(t) => t,
        Err(e) => {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                message: format!("not valid TOML, all settings are at their defaults: {}", e.message().trim()),
            });
            return Loaded { config: Config::default(), diagnostics };
        }
    };
    let mut r = Reader { diagnostics };
    let mut c = Config::default();

    let mut sectioned: Vec<(String, String, toml::Value)> = Vec::new();
    for (key, value) in &table {
        if let toml::Value::Table(t) = value {
            match SECTIONS.iter().find(|(s, _)| s == key) {
                None => r.warn(format!("unknown section [{key}] ignored")),
                Some((_, known)) => {
                    for (name, v) in t {
                        if known.contains(&name.as_str()) {
                            sectioned.push((key.clone(), name.clone(), v.clone()));
                        } else {
                            r.warn(format!("unknown setting `{name}` in [{key}] ignored"));
                        }
                    }
                }
            }
        } else {
            r.warn(format!("unknown setting `{key}` ignored"));
        }
    }
    let values = sectioned;

    for (section, name, v) in values {
        let at = format!("{section}.{name}");
        match (section.as_str(), name.as_str()) {
            ("station", "world_radios") => r.bool(&at, &v, &mut c.station.world_radios),
            ("station", "label") => match v.as_str().map(str::trim) {
                Some(t) if !t.is_empty() && t.len() <= MAX_LABEL_BYTES && !t.chars().any(char::is_control) => {
                    if !t.is_ascii() {
                        r.note(format!("station.label {t:?} has non-ASCII letters; the game's font may not show them"));
                    }
                    c.station.label = t.to_string();
                }
                _ => r.bad(&at, &v, &format!("a name of 1 to {MAX_LABEL_BYTES} bytes")),
            },
            ("playback", "exclusive") => r.bool(&at, &v, &mut c.playback.exclusive),
            ("playback", "pause_on_start") => r.bool(&at, &v, &mut c.playback.pause_on_start),
            ("playback", "manual_play") => match v.as_str() {
                Some("pause") => c.playback.manual_play = ManualPlayPolicy::Pause,
                Some("release") => c.playback.manual_play = ManualPlayPolicy::Release,
                _ => r.bad(&at, &v, "\"pause\" or \"release\""),
            },
            ("playback", "leave_grace_ms") => r.int(&at, &v, 0, 30_000, &mut c.playback.leave_grace_ms),
            ("playback", "command_timeout_ms") => r.int(&at, &v, 500, 15_000, &mut c.playback.command_timeout_ms),
            ("audio", "gain_db") => r.num(&at, &v, -12.0, 12.0, &mut c.audio.gain_db),
            ("audio", "normalize") => r.bool(&at, &v, &mut c.audio.normalize),
            ("audio", "target_lufs") => r.num(&at, &v, -30.0, -5.0, &mut c.audio.target_lufs),
            ("audio", "max_boost_db") => r.num(&at, &v, 0.0, 24.0, &mut c.audio.max_boost_db),
            ("audio", "max_cut_db") => r.num(&at, &v, 0.0, 24.0, &mut c.audio.max_cut_db),
            ("audio", "prevent_clipping") => r.bool(&at, &v, &mut c.audio.prevent_clipping),
            ("interface", "album_art") => r.bool(&at, &v, &mut c.interface.album_art),
            ("audio", "volume_step_db") => r.num(&at, &v, 0.5, 6.0, &mut c.audio.volume_step_db),
            ("controls", "controller") => r.bool(&at, &v, &mut c.controls.controller),
            ("controls", "keyboard") => r.bool(&at, &v, &mut c.controls.keyboard),
            ("controls", "seek_seconds") => {
                let mut n = c.controls.seek_seconds as u64;
                r.int(&at, &v, 1, 120, &mut n);
                c.controls.seek_seconds = n as u32;
            }
            ("controls", key) if key.starts_with("key_") => {
                let slot = match key {
                    "key_next" => &mut c.controls.keys.next,
                    "key_previous" => &mut c.controls.keys.previous,
                    "key_play_pause" => &mut c.controls.keys.play_pause,
                    "key_shuffle" => &mut c.controls.keys.shuffle,
                    "key_repeat" => &mut c.controls.keys.repeat,
                    "key_seek_forward" => &mut c.controls.keys.seek_forward,
                    "key_seek_back" => &mut c.controls.keys.seek_back,
                    "key_volume_up" => &mut c.controls.keys.volume_up,
                    _ => &mut c.controls.keys.volume_down,
                };
                match v.as_str().map(keys::parse) {
                    Some(Ok(k)) => *slot = k,
                    _ => r.bad(&at, &v, "a key name such as \"F8\", \"Numpad4\", \"M\", or \"none\""),
                }
            }
            ("recap", "enabled") => r.bool(&at, &v, &mut c.recap.enabled),
            ("diagnostics", "probe") => r.bool(&at, &v, &mut c.diagnostics.probe),
            _ => unreachable!("every schema key is handled"),
        }
    }
    if c.controls.keyboard {
        let k = c.controls.keys;
        let all = [
            k.next,
            k.previous,
            k.play_pause,
            k.shuffle,
            k.repeat,
            k.seek_forward,
            k.seek_back,
            k.volume_up,
            k.volume_down,
        ];
        let mut seen = Vec::new();
        for key in all.into_iter().flatten() {
            if seen.contains(&key) {
                r.warn("two keyboard shortcuts use the same key; the first listed wins".into());
                break;
            }
            seen.push(key);
        }
    }
    if c.playback.exclusive && !c.playback.pause_on_start {
        r.note("playback.pause_on_start = false has no effect while playback.exclusive = true".into());
    }
    Loaded { config: c, diagnostics: r.diagnostics }
}

struct Reader {
    diagnostics: Vec<Diagnostic>,
}

impl Reader {
    fn note(&mut self, message: String) {
        self.diagnostics.push(Diagnostic { severity: Severity::Note, message });
    }
    fn warn(&mut self, message: String) {
        self.diagnostics.push(Diagnostic { severity: Severity::Warning, message });
    }
    fn bad(&mut self, at: &str, v: &toml::Value, want: &str) {
        self.warn(format!("`{at} = {v}` ignored: expected {want}; using the default"));
    }
    fn bool(&mut self, at: &str, v: &toml::Value, out: &mut bool) {
        match v.as_bool() {
            Some(b) => *out = b,
            None => self.bad(at, v, "true or false"),
        }
    }
    fn num(&mut self, at: &str, v: &toml::Value, lo: f32, hi: f32, out: &mut f32) {
        let x = v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        match x {
            Some(x) if x.is_finite() && (lo as f64..=hi as f64).contains(&x) => *out = x as f32,
            _ => self.bad(at, v, &format!("a number from {lo} to {hi}")),
        }
    }
    fn int(&mut self, at: &str, v: &toml::Value, lo: u64, hi: u64, out: &mut u64) {
        match v.as_integer() {
            Some(i) if i >= 0 && (lo..=hi).contains(&(i as u64)) => *out = i as u64,
            _ => self.bad(at, v, &format!("a whole number from {lo} to {hi}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(text: &str) -> Config {
        let l = load(Some(text));
        assert!(
            l.diagnostics.iter().all(|d| d.severity == Severity::Note),
            "unexpected diagnostics: {:?}",
            l.diagnostics
        );
        l.config
    }

    #[test]
    fn missing_file_gives_safe_defaults() {
        let l = load(None);
        assert!(l.diagnostics.is_empty());
        let c = l.config;
        assert!(!c.playback.exclusive, "experimental modes are opt-in");
        assert!(c.audio.prevent_clipping);
        assert_eq!(c.audio.gain_db, 0.0);
    }

    #[test]
    fn empty_file_is_the_defaults() {
        assert_eq!(ok(""), Config::default());
    }

    #[test]
    fn the_shipped_example_parses_without_warnings() {
        let text = include_str!("../../../examples/tropicalia-fm.toml");
        let c = ok(text);
        assert!(c.station.world_radios);
    }

    #[test]
    fn sectioned_values() {
        let c = ok(r#"
            [station]
            world_radios = true
            [playback]
            exclusive = true
            manual_play = "release"
            leave_grace_ms = 1500
            [audio]
            gain_db = -3
            target_lufs = -16.5
            prevent_clipping = false
        "#);
        assert!(c.station.world_radios);
        assert_eq!(c.station.label, DEFAULT_LABEL);
        assert!(c.playback.exclusive);
        assert_eq!(c.playback.manual_play, ManualPlayPolicy::Release);
        assert_eq!(c.playback.leave_grace_ms, 1500);
        assert_eq!(c.audio.gain_db, -3.0);
        assert_eq!(c.audio.target_lufs, -16.5);
        assert!(!c.audio.prevent_clipping);
    }

    #[test]
    fn bad_values_fall_back_one_by_one() {
        let l = load(Some(
            "[audio]\ngain_db = 40\ntarget_lufs = \"loud\"\nnormalize = false\n[playback]\nexclusive = \"yes\"\n",
        ));
        let c = &l.config;
        assert_eq!(c.audio.gain_db, 0.0, "out of range");
        assert_eq!(c.audio.target_lufs, -14.0, "wrong type");
        assert!(!c.audio.normalize, "the valid value next to them is kept");
        assert!(!c.playback.exclusive);
        let warnings: Vec<_> = l.diagnostics.iter().filter(|d| d.severity == Severity::Warning).collect();
        assert_eq!(warnings.len(), 3, "{:?}", l.diagnostics);
        assert!(warnings.iter().any(|d| d.message.contains("audio.gain_db") && d.message.contains("-12 to 12")));
    }

    #[test]
    fn syntax_errors_keep_the_game_safe() {
        let l = load(Some("[audio\ngain_db = 3"));
        assert_eq!(l.config, Config::default());
        assert_eq!(l.diagnostics.len(), 1);
        assert_eq!(l.diagnostics[0].severity, Severity::Error);
        assert!(l.diagnostics[0].to_string().starts_with("tropicalia-fm.toml: error:"));
    }

    #[test]
    fn typos_are_reported() {
        let l = load(Some("world_radios = true\n[playbak]\nexclusive = true\n[audio]\ngain = 3\n"));
        assert_eq!(l.config, Config::default());
        let msgs: Vec<_> = l.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(msgs.len(), 3, "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("[playbak]")));
        assert!(msgs.iter().any(|m| m.contains("`gain`")));
        assert!(msgs.iter().any(|m| m.contains("`world_radios`")), "settings belong in their section");
    }

    #[test]
    fn keyboard_keys_are_parsed_and_checked() {
        let c = ok("[controls]\nkeyboard = true\nkey_next = \"F8\"\nkey_shuffle = \"none\"\nseek_seconds = 30\n");
        assert!(c.controls.keyboard);
        assert_eq!(c.controls.keys.next, Some(0x77));
        assert_eq!(c.controls.keys.shuffle, None);
        assert_eq!(c.controls.keys.previous, Some(0x64), "untouched keys keep their default");
        assert_eq!(c.controls.seek_seconds, 30);
        let l = load(Some("[controls]\nkey_next = \"Enter\"\nseek_seconds = 0\n"));
        assert_eq!(l.config.controls.keys.next, Keys::default().next);
        assert_eq!(l.config.controls.seek_seconds, 10);
        assert_eq!(l.diagnostics.len(), 2);
        let l = load(Some("[controls]\nkeyboard = true\nkey_next = \"F8\"\nkey_previous = \"F8\"\n"));
        assert!(l.diagnostics.iter().any(|d| d.message.contains("same key")));
    }

    #[test]
    fn volume_step_and_recap() {
        let c = ok("[audio]\nvolume_step_db = 1.5\n[recap]\nenabled = false\n");
        assert_eq!(c.audio.volume_step_db, 1.5);
        assert!(!c.recap.enabled);
        assert!(Config::default().recap.enabled);
        assert!(!Config::default().diagnostics.probe);
        assert!(!Config::default().controls.keyboard, "keyboard shortcuts are opt-in");
    }

    #[test]
    fn station_label_is_trimmed_and_checked() {
        let l = load(Some("[station]\nlabel = \"  Rádio da Yas \"\n"));
        assert_eq!(l.config.station.label, "Rádio da Yas");
        assert!(l.diagnostics.iter().any(|d| d.severity == Severity::Note));
        for bad in ["\"\"", "\"   \"", "3", "\"a\\nb\"", &format!("\"{}\"", "x".repeat(41))] {
            let l = load(Some(&format!("[station]\nlabel = {bad}\n")));
            assert_eq!(l.config.station.label, DEFAULT_LABEL, "{bad}");
            assert!(l.diagnostics.iter().any(|d| d.severity == Severity::Warning), "{bad}");
        }
    }
}
