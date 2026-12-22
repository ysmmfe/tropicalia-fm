//! Everything beyond the station and its audio, on a thread of its own (reading Spotify's page and decoding covers
//! takes tens of milliseconds, which the main loop must not wait for): the station's icon and the album cover on the
//! wheel, the song's title and all its artists, and the controller shortcuts.
//!
//! Each part is optional; a part that cannot be set up is logged and left out, and the station plays without it.
//! The main loop tells this thread what it needs through `Shared` (plain atomics).

use crate::artists::{self, Artists};
use crate::controls::{self, Action};
use crate::game::radio::Radio;
use crate::icon::Icon;
use crate::logging::{info, warn};
use crate::media::{Media, Track};
use crate::picture;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tropicalia_fm_core::config::Config;

const TICK: Duration = Duration::from_millis(100);
const TRACK_EVERY: Duration = Duration::from_secs(1);
/// Right after a skip from the controller the song is looked at this often, for `FAST_FOR`, so the wheel follows
/// within a fraction of a second instead of up to a second later.
const TRACK_FAST_EVERY: Duration = Duration::from_millis(150);
const FAST_FOR: Duration = Duration::from_secs(4);
/// After a song change, the cover is asked for at these times (ms): Spotify updates the picture some time after the
/// title, so a picture equal to the last song's is taken as final only at the end.
const COVER_TRIES_MS: [u64; 9] = [0, 400, 800, 1200, 1600, 2000, 3000, 4500, 6000];
/// How long to look for the song's other artists on Spotify's page.
const ARTISTS_FOR: Duration = Duration::from_secs(10);

/// What the main loop tells the extras thread.
#[derive(Default)]
pub struct Shared {
    /// The station has Spotify (controller in Starting, Playing, Leaving or Suspended).
    pub ours: AtomicBool,
    /// Spotify's audio goes into the station now.
    pub feeding: AtomicBool,
    /// Spotify is running.
    pub spotify: AtomicBool,
    /// The song text hooks are in.
    pub text: AtomicBool,
}

pub static SHARED: Shared = Shared {
    ours: AtomicBool::new(false),
    feeding: AtomicBool::new(false),
    spotify: AtomicBool::new(false),
    text: AtomicBool::new(false),
};

/// The station's name text was found: the song text hooks can go in (its text object is the model for ours).
pub fn text_ready(image: usize, page: usize, model: usize) {
    match crate::songtext::install(image, page, model) {
        Ok(()) => SHARED.text.store(true, Ordering::SeqCst),
        Err(e) => warn(&format!("song text: {e}; the station plays without the song's name")),
    }
}

/// The song being shown and where its cover and artists stand.
struct Song {
    track: Track,
    since: Instant,
    cover_try: usize,
    cover_done: bool,
    artists_done: bool,
}

struct Extras {
    album_art: bool,
    all_artists: bool,
    controller: bool,
    media: Media,
    icon: Option<Icon>,
    artists: Artists,
    song: Option<Song>,
    last_track: Instant,
    /// Until when the song is looked at often (after a skip).
    fast_until: Option<Instant>,
    /// The fingerprint of the last song's cover bytes (None: it had none).
    last_cover: Option<u64>,
}

/// Start the extras thread. `radio` is used for the icon once our wheel row is claimed.
pub fn spawn(cfg: &Config, radio: Radio, icon_row: bool) {
    if cfg.controls.controller {
        controls::spawn();
    }
    let album_art = cfg.interface.album_art;
    let all_artists = cfg.interface.all_artists;
    let controller = cfg.controls.controller;
    let started = std::thread::Builder::new().name("tropicalia-fm extras".into()).spawn(move || {
        crate::win::com_init();
        let icon = if icon_row {
            match Icon::install(&radio, crate::station::our_hash()) {
                Ok(i) => Some(i),
                Err(e) => {
                    warn(&format!("icon: {e}; the station keeps a game icon"));
                    None
                }
            }
        } else {
            None
        };
        let mut x = Extras {
            album_art,
            all_artists,
            controller,
            media: Media::new(),
            icon,
            artists: Artists::new(),
            song: None,
            last_track: Instant::now() - TRACK_EVERY,
            fast_until: None,
            last_cover: None,
        };
        loop {
            std::thread::sleep(TICK);
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| x.tick())).is_err() {
                warn("extras: a step failed; going on");
            }
        }
    });
    if let Err(e) = started {
        warn(&format!("extras: no thread ({e}); no icon, covers, song text or shortcuts"));
    }
}

impl Extras {
    fn tick(&mut self) {
        let _timed = crate::perf::EXTRAS.time();
        let text = SHARED.text.load(Ordering::Relaxed);
        let spotify = SHARED.spotify.load(Ordering::Relaxed);
        if text {
            crate::songtext::set_music(SHARED.feeding.load(Ordering::Relaxed));
        }
        let every = match self.fast_until {
            Some(t) if Instant::now() < t => TRACK_FAST_EVERY,
            _ => TRACK_EVERY,
        };
        if spotify && (text || self.album_art) && self.last_track.elapsed() >= every {
            self.last_track = Instant::now();
            self.poll_track(text);
        }
        if let Some(song) = self.song.as_mut() {
            if self.album_art && !song.cover_done {
                Self::cover_step(&mut self.media, self.icon.as_mut(), song, &mut self.last_cover);
            }
            if text && self.all_artists && !song.artists_done {
                Self::artists_step(&mut self.artists, song);
            }
        }
        if let Some(icon) = self.icon.as_mut() {
            icon.keep();
        }
        if self.controller {
            self.controls();
        }
    }

    fn poll_track(&mut self, text: bool) {
        let Some(t) = self.media.track().filter(|t| !t.title.is_empty()) else { return };
        if self.song.as_ref().is_some_and(|s| s.track == t) {
            return;
        }
        if text {
            crate::songtext::set_song(&t.title, &t.artist);
        }
        info(&format!("song: {} / {} ({})", t.title, t.artist, t.album));
        self.fast_until = None; // the skip has shown up
        self.song =
            Some(Song { track: t, since: Instant::now(), cover_try: 0, cover_done: false, artists_done: false });
    }

    fn cover_step(media: &mut Media, icon: Option<&mut Icon>, song: &mut Song, last_cover: &mut Option<u64>) {
        let Some(icon) = icon else {
            song.cover_done = true;
            return;
        };
        let at = COVER_TRIES_MS[song.cover_try];
        if (song.since.elapsed().as_millis() as u64) < at {
            return;
        }
        let _timed = crate::perf::COVER.time();
        let last_try = song.cover_try + 1 == COVER_TRIES_MS.len();
        song.cover_try += 1;
        match media.cover() {
            Some(bytes) => {
                let hash = picture::fingerprint(&bytes);
                // the last song's picture: Spotify may not have updated it yet; take it only at the end
                if Some(hash) == *last_cover && !last_try {
                    return;
                }
                song.cover_done = true;
                *last_cover = Some(hash);
                if icon.target() == Some(hash) {
                    return;
                }
                match picture::decode(&bytes, true) {
                    Some(px) => icon.show(Some((hash, px))),
                    None => {
                        info("cover: the picture did not decode; the station icon is shown");
                        icon.show(None);
                    }
                }
            }
            None if last_try => {
                song.cover_done = true;
                *last_cover = None;
                icon.show(None);
            }
            None => {}
        }
    }

    fn artists_step(found: &mut Artists, song: &mut Song) {
        if song.since.elapsed() > ARTISTS_FOR {
            song.artists_done = true;
            return;
        }
        let t = &song.track;
        if let Some(names) = found.read(&t.title, &t.artist, &t.album) {
            song.artists_done = true;
            let all = artists::join(&names);
            if all != t.artist {
                crate::songtext::set_song(&t.title, &all);
                info(&format!("song: artists {all}"));
            }
        }
    }

    fn controls(&mut self) {
        let ours = SHARED.ours.load(Ordering::Relaxed);
        for a in controls::take() {
            if !ours {
                continue; // only while the station has Spotify
            }
            let ok = match a {
                Action::Next => self.media.next(),
                Action::Previous => self.media.previous(),
                Action::PlayPause => self.media.toggle(),
            };
            if ok && a != Action::PlayPause {
                self.fast_until = Some(Instant::now() + FAST_FOR);
            }
            info(&format!("controls: {a:?}{}", if ok { "" } else { " (Spotify did not take it)" }));
        }
    }
}
