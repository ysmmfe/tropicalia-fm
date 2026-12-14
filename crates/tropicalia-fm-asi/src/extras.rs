//! Song text and controller shortcuts: everything beyond the station and its audio. Each part is optional; a part
//! that cannot be set up is logged and left out, and the station plays without it.

use crate::controls::{self, Action};
use crate::logging::{info, warn};
use crate::media::{Media, Track};
use std::time::{Duration, Instant};
use tropicalia_fm_core::config::Config;
use tropicalia_fm_core::playback::{Controller, Spotify, State};

const TRACK_EVERY: Duration = Duration::from_secs(1);

pub struct Extras {
    text: bool,
    controller: bool,
    track: Option<Track>,
    last_track: Instant,
}

impl Extras {
    pub fn new(cfg: &Config) -> Extras {
        if cfg.controls.controller {
            controls::spawn();
        }
        Extras { text: false, controller: cfg.controls.controller, track: None, last_track: Instant::now() }
    }

    /// The station's name text was found: the song text hooks can go in (its text object is the model for ours).
    pub fn text_ready(&mut self, image: usize, page: usize, model: usize) {
        match crate::songtext::install(image, page, model) {
            Ok(()) => self.text = true,
            Err(e) => warn(&format!("song text: {e}; the station plays without the song's name")),
        }
    }

    pub fn tick(&mut self, media: &mut Media, controller: &Controller, feeding: bool, spotify: Spotify) {
        let ours = matches!(
            controller.state(),
            State::Starting { .. } | State::Playing | State::Leaving { .. } | State::Suspended
        );
        if self.text {
            crate::songtext::set_music(feeding);
            if spotify != Spotify::NotRunning && self.last_track.elapsed() >= TRACK_EVERY {
                self.last_track = Instant::now();
                if let Some(t) = media.track().filter(|t| !t.title.is_empty()) {
                    if self.track.as_ref() != Some(&t) {
                        crate::songtext::set_song(&t.title, &t.artist);
                        info(&format!("song text: {} / {}", t.title, t.artist));
                        self.track = Some(t);
                    }
                }
            }
        }
        if self.controller {
            for a in controls::take() {
                if !ours {
                    continue; // only while the station has Spotify
                }
                let ok = match a {
                    Action::Next => media.next(),
                    Action::Previous => media.previous(),
                    Action::PlayPause => media.toggle(),
                };
                info(&format!("controls: {a:?}{}", if ok { "" } else { " (Spotify did not take it)" }));
            }
        }
    }
}
