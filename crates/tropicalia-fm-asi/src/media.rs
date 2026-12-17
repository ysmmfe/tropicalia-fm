//! Spotify Desktop through Windows' media session API (the one behind the volume flyout and media keys): its
//! playback status, the current track, and play / pause / next / previous. No Spotify account access, no network.

use std::time::{Duration, Instant};
use tropicalia_fm_core::playback::{Command, Spotify};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows_future::AsyncStatus;

/// Wait for an async operation's result, `max` at most: an app that never answers must not hold up the plugin.
/// (A macro, because WinRT async operations share the methods but not a type.)
macro_rules! wait {
    ($op:expr, $max:expr) => {{
        let op = $op;
        let t0 = Instant::now();
        loop {
            match op.Status() {
                Ok(AsyncStatus::Completed) => break op.GetResults().ok(),
                Ok(AsyncStatus::Started) if t0.elapsed() < $max => std::thread::sleep(Duration::from_millis(5)),
                _ => break None,
            }
        }
    }};
}
pub(crate) use wait;

/// Now, in the media session's clock: 100 ns ticks since 1601 (a Windows FILETIME).
fn filetime_now() -> i64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    let mut ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: fills the struct we pass.
    unsafe { GetSystemTimePreciseAsFileTime(&mut ft) };
    ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64
}

/// The current track, as Spotify publishes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
}

pub struct Media {
    manager: Option<Manager>,
    retry_at: Option<Instant>,
}

impl Default for Media {
    fn default() -> Self {
        Media::new()
    }
}

impl Media {
    pub fn new() -> Media {
        Media { manager: None, retry_at: None }
    }

    fn manager(&mut self) -> Option<&Manager> {
        if self.manager.is_none() && self.retry_at.is_none_or(|t| Instant::now() >= t) {
            self.manager = Manager::RequestAsync().ok().and_then(|op| wait!(op, Duration::from_secs(2)));
            if self.manager.is_none() {
                self.retry_at = Some(Instant::now() + Duration::from_secs(5));
            }
        }
        self.manager.as_ref()
    }

    /// Spotify's media session, if it has one.
    pub fn session(&mut self) -> Option<Session> {
        let sessions = self.manager()?.GetSessions().ok()?;
        (0..sessions.Size().ok()?)
            .filter_map(|i| sessions.GetAt(i).ok())
            .find(|s| s.SourceAppUserModelId().is_ok_and(|id| id.to_string().to_ascii_lowercase().contains("spotify")))
    }

    pub fn status(&mut self) -> Spotify {
        let Some(s) = self.session() else { return Spotify::NotRunning };
        match s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) {
            Ok(st) if st == Status::Playing => Spotify::Playing,
            Ok(_) => Spotify::Paused,
            Err(_) => Spotify::Unknown,
        }
    }

    /// Send a command. Not waited for: the playback controller confirms by Spotify's status, never by the answer.
    pub fn send(&mut self, c: Command) -> bool {
        let Some(s) = self.session() else { return false };
        match c {
            Command::Play => s.TryPlayAsync().is_ok(),
            Command::Pause => s.TryPauseAsync().is_ok(),
        }
    }

    pub fn next(&mut self) -> bool {
        self.session().is_some_and(|s| s.TrySkipNextAsync().is_ok())
    }

    pub fn previous(&mut self) -> bool {
        self.session().is_some_and(|s| s.TrySkipPreviousAsync().is_ok())
    }

    pub fn toggle(&mut self) -> bool {
        self.session().is_some_and(|s| s.TryTogglePlayPauseAsync().is_ok())
    }

    /// Turn shuffle on or off. Spotify publishes it through the media session; false when it does not take it.
    pub fn shuffle(&mut self) -> Option<bool> {
        let s = self.session()?;
        let now = s.GetPlaybackInfo().ok()?.IsShuffleActive().ok()?.Value().ok()?;
        s.TryChangeShuffleActiveAsync(!now).ok()?;
        Some(!now)
    }

    /// Cycle repeat: off, the playlist, the song, off. Returns the mode asked for.
    pub fn repeat(&mut self) -> Option<&'static str> {
        use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
        let s = self.session()?;
        let now = s.GetPlaybackInfo().ok()?.AutoRepeatMode().ok()?.Value().ok()?;
        let (next, name) = if now == Mode::None {
            (Mode::List, "playlist")
        } else if now == Mode::List {
            (Mode::Track, "song")
        } else {
            (Mode::None, "off")
        };
        s.TryChangeAutoRepeatModeAsync(next).ok()?;
        Some(name)
    }

    /// Where the song is and how long it is, in seconds. The session's position is as of its last update, so the
    /// time since then is added while the song plays.
    pub fn progress(&mut self) -> Option<(f64, f64)> {
        let s = self.session()?;
        let t = s.GetTimelineProperties().ok()?;
        let end = t.EndTime().ok()?.Duration as f64 / 1e7;
        let start = t.StartTime().ok()?.Duration as f64 / 1e7;
        let mut pos = t.Position().ok()?.Duration as f64 / 1e7;
        if s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == Status::Playing) {
            let updated = t.LastUpdatedTime().ok()?.UniversalTime;
            let now = filetime_now();
            if updated > 0 && now > updated {
                pos += ((now - updated) as f64 / 1e7).min(30.0);
            }
        }
        let len = end - start;
        (len > 0.0).then_some(((pos - start).clamp(0.0, len), len))
    }

    /// Jump `delta_s` seconds (negative: back) within the song. False when there is no song length to seek in or
    /// Spotify does not take it.
    pub fn seek(&mut self, delta_s: f64) -> bool {
        let Some((pos, len)) = self.progress() else { return false };
        let Some(s) = self.session() else { return false };
        let to = (pos + delta_s).clamp(0.0, (len - 1.0).max(0.0));
        let start = s.GetTimelineProperties().ok().and_then(|t| t.StartTime().ok()).map_or(0, |t| t.Duration);
        s.TryChangePlaybackPositionAsync(start + (to * 1e7) as i64).is_ok()
    }

    pub fn track(&mut self) -> Option<Track> {
        let s = self.session()?;
        let p = wait!(s.TryGetMediaPropertiesAsync().ok()?, Duration::from_millis(800))?;
        Some(Track {
            title: p.Title().map(|t| t.to_string()).unwrap_or_default(),
            artist: p.Artist().map(|t| t.to_string()).unwrap_or_default(),
            album: p.AlbumTitle().map(|t| t.to_string()).unwrap_or_default(),
        })
    }

    /// The album cover Spotify gave Windows for the current track, as encoded bytes (JPEG or PNG).
    pub fn cover(&mut self) -> Option<Vec<u8>> {
        use windows::Storage::Streams::{DataReader, InputStreamOptions};
        let s = self.session()?;
        let p = wait!(s.TryGetMediaPropertiesAsync().ok()?, Duration::from_millis(800))?;
        let thumb = p.Thumbnail().ok()?;
        let stream = wait!(thumb.OpenReadAsync().ok()?, Duration::from_millis(800))?;
        let size = stream.Size().ok()?;
        if size == 0 || size > 16 << 20 {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        reader.SetInputStreamOptions(InputStreamOptions::ReadAhead).ok()?;
        let n = wait!(reader.LoadAsync(size as u32).ok()?, Duration::from_millis(800))?;
        let mut bytes = vec![0u8; n as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        let _ = reader.DetachStream();
        Some(bytes)
    }
}
