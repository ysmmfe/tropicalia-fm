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
    seek_s: f64,
    volume_step: f32,
    /// The player's own volume for the station, in dB.
    volume_db: f32,
    recap: Option<RecapWriter>,
    /// Where the song was at the last look, to see it start over.
    last_pos: f64,
}

/// Start the extras thread. `radio` is used for the icon once our wheel row is claimed.
pub fn spawn(cfg: &Config, radio: Radio, icon_row: bool) {
    if cfg.controls.controller {
        controls::spawn();
    }
    if cfg.controls.keyboard {
        controls::spawn_keyboard(controls::bindings(&cfg.controls.keys));
    }
    let seek_s = cfg.controls.seek_seconds as f64;
    let (volume_step, recap_on) = (cfg.audio.volume_step_db, cfg.recap.enabled);
    let album_art = cfg.interface.album_art;
    let controller = cfg.controls.controller || cfg.controls.keyboard;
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
            controller,
            media: Media::new(),
            icon,
            artists: Artists::new(),
            song: None,
            last_track: Instant::now() - TRACK_EVERY,
            fast_until: None,
            last_cover: None,
            seek_s,
            volume_step,
            volume_db: 0.0,
            recap: recap_on.then(RecapWriter::new),
            last_pos: 0.0,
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
        let text = SHARED.text.load(Ordering::Relaxed);
        let spotify = SHARED.spotify.load(Ordering::Relaxed);
        if text {
            crate::songtext::set_music(SHARED.feeding.load(Ordering::Relaxed));
        }
        let every = match self.fast_until {
            Some(t) if Instant::now() < t => TRACK_FAST_EVERY,
            _ => TRACK_EVERY,
        };
        if spotify && (text || self.album_art || self.recap.is_some()) && self.last_track.elapsed() >= every {
            self.last_track = Instant::now();
            self.poll_track(text);
        }
        if let Some(song) = self.song.as_mut() {
            if self.album_art && !song.cover_done {
                Self::cover_step(&mut self.media, self.icon.as_mut(), song, &mut self.last_cover);
            }
            if text && !song.artists_done {
                Self::artists_step(&mut self.artists, song);
            }
        }
        if let Some(icon) = self.icon.as_mut() {
            icon.keep();
        }
        if self.controller {
            self.controls();
        }
        if let Some(r) = self.recap.as_mut() {
            // only songs the station has Spotify for count: desktop listening is not part of the session
            if SHARED.ours.load(Ordering::Relaxed) {
                if let Some(song) = self.song.as_ref() {
                    r.song(song.since, &song.track);
                }
            }
            r.tick(SHARED.feeding.load(Ordering::Relaxed));
        }
    }

    fn poll_track(&mut self, text: bool) {
        let Some(t) = self.media.track().filter(|t| !t.title.is_empty()) else { return };
        if self.song.as_ref().is_some_and(|s| s.track == t) {
            self.check_restart();
            return;
        }
        self.last_pos = 0.0;
        if text {
            crate::songtext::set_song(&t.title, &t.artist);
        }
        info(&format!("song: {} / {} ({})", t.title, t.artist, t.album));
        self.fast_until = None; // the skip has shown up
        self.song =
            Some(Song { track: t, since: Instant::now(), cover_try: 0, cover_done: false, artists_done: false });
    }

    /// The same song starting over (repeat, or played again by hand): the position jumps back to the start.
    fn check_restart(&mut self) {
        if self.recap.is_none() {
            return;
        }
        let Some((pos, _)) = self.media.progress() else { return };
        if pos < 3.0 && self.last_pos > 10.0 {
            if let Some(s) = self.song.as_mut() {
                s.since = Instant::now();
                s.cover_try = 0;
                s.cover_done = false;
                s.artists_done = false;
            }
        }
        self.last_pos = pos;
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

    /// The station's own volume, in steps; it does not touch Spotify's or the game's volume.
    fn change_volume(&mut self, up: bool) -> bool {
        use tropicalia_fm_core::dsp::{USER_MAX_DB, USER_MIN_DB};
        let step = if up { self.volume_step } else { -self.volume_step };
        self.volume_db = (self.volume_db + step).clamp(USER_MIN_DB, USER_MAX_DB);
        let db = self.volume_db;
        let set = crate::route::mixer().as_mut().and_then(|m| m.processor_mut().map(|p| p.set_user_db(db))).is_some();
        info(&format!("controls: station volume {db:+.1} dB"));
        set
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
                Action::Shuffle => self
                    .media
                    .shuffle()
                    .inspect(|on| info(&format!("controls: shuffle {}", if *on { "on" } else { "off" })))
                    .is_some(),
                Action::Repeat => self.media.repeat().inspect(|m| info(&format!("controls: repeat {m}"))).is_some(),
                Action::SeekForward => self.media.seek(self.seek_s),
                Action::SeekBack => self.media.seek(-self.seek_s),
                Action::VolumeUp | Action::VolumeDown => self.change_volume(a == Action::VolumeUp),
            };
            if ok && matches!(a, Action::Next | Action::Previous) {
                self.fast_until = Some(Instant::now() + FAST_FOR);
            }
            info(&format!("controls: {a:?}{}", if ok { "" } else { " (Spotify did not take it)" }));
        }
    }
}

/// Collects the session's songs and keeps the recap page up to date on disk: written when a song changes and then at
/// most every `WRITE_EVERY` while something new was heard. There is no reliable moment at the end of a game session,
/// so the file is always current instead of written at the end.
struct RecapWriter {
    recap: tropicalia_fm_core::recap::Recap,
    last_tick: Instant,
    last_write: Instant,
    dirty: bool,
    path: std::path::PathBuf,
    current: Option<Instant>,
}

const WRITE_EVERY: Duration = Duration::from_secs(30);

impl RecapWriter {
    fn new() -> RecapWriter {
        let started = unix_now();
        let name = tropicalia_fm_core::recap::file_name(started, crate::win::utc_offset_minutes());
        RecapWriter {
            recap: tropicalia_fm_core::recap::Recap::new(started),
            last_tick: Instant::now(),
            last_write: Instant::now(),
            dirty: false,
            path: unused_path(&crate::win::module_dir().join("recaps"), &name),
            current: None,
        }
    }

    /// `since` identifies the play: the same one is recorded once, a restart of the song gets a new `since`.
    fn song(&mut self, since: Instant, t: &Track) {
        if self.current == Some(since) {
            return;
        }
        self.current = Some(since);
        self.recap.song(unix_now(), &t.title, &t.artist, &t.album);
        self.dirty = true;
        self.write();
    }

    fn tick(&mut self, heard: bool) {
        let dt = self.last_tick.elapsed().as_secs_f32();
        self.last_tick = Instant::now();
        self.recap.tick(dt, heard);
        self.dirty |= heard;
        if self.dirty && self.last_write.elapsed() >= WRITE_EVERY {
            self.write();
        }
    }

    fn write(&mut self) {
        self.last_write = Instant::now();
        self.dirty = false;
        if self.recap.is_empty() {
            return;
        }
        let html = self.recap.to_html(crate::win::utc_offset_minutes());
        let ok = self.path.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
            && std::fs::write(&self.path, html).is_ok();
        if !ok {
            warn(&format!("recap: could not write {}", self.path.display()));
            self.dirty = false;
            self.last_write = Instant::now() + Duration::from_secs(300);
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `dir/name`, or `dir/name-2`, `-3`... when a recap of that name exists: a recap is never overwritten.
fn unused_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.strip_suffix(".html").unwrap_or(name);
    (2..1000).map(|n| dir.join(format!("{stem}-{n}.html"))).find(|p| !p.exists()).unwrap_or(first)
}
