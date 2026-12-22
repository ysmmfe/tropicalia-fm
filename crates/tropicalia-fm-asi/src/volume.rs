//! Spotify's own (desktop) output while it plays through the game.
//!
//! Muting Spotify or setting its volume to 0 would also silence the capture (it taps Spotify after its volume), so
//! its per-app session volume is set to `LOW` (-80 dB): inaudible on the desktop, while the float capture still
//! carries the full signal, multiplied back by `1 / LOW`.
//!
//! The volume to put back is written to `VOLUME_FILE` next to the plugin *before* anything is lowered. A normal game
//! exit ends the process without running our code, and Windows remembers per-app volumes, so a helper process (the
//! exit guard: `rundll32 <plugin>,tropicalia_guard <game pid>`) waits for the game to end and puts the volume back;
//! with exclusive playback it first pauses Spotify and waits to *see* it paused. The next game start adopts a file
//! no guard is looking after.

/// Spotify's session volume while it plays through the game.
pub const LOW: f32 = 0.0001;
pub const VOLUME_FILE: &str = "tropicalia-fm-volume.txt";
pub const FILE_LOCK: &str = "Local\\tropicalia-fm-volume";

/// What the volume file holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Saved {
    /// Spotify's volume before we lowered it.
    pub volume: f32,
    /// Spotify was muted in the volume mixer (we unmute it while it plays through the game).
    pub muted: bool,
    /// The game process that lowered it.
    pub game_pid: u32,
    /// Exclusive playback: Spotify must be seen paused before the volume comes back.
    pub exclusive: bool,
}

impl Saved {
    pub fn to_text(&self) -> String {
        format!(
            "# Tropicália FM: Spotify's volume to put back. Deleted once it is back.\nvolume={:.6}\nmuted={}\ngame_pid={}\nexclusive={}\n",
            self.volume, self.muted, self.game_pid, self.exclusive
        )
    }

    pub fn parse(text: &str) -> Option<Saved> {
        let mut s = Saved { volume: f32::NAN, muted: false, game_pid: 0, exclusive: false };
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let (k, v) = line.split_once('=')?;
            match k.trim() {
                "volume" => s.volume = v.trim().parse().ok()?,
                "muted" => s.muted = v.trim().parse().ok()?,
                "game_pid" => s.game_pid = v.trim().parse().ok()?,
                "exclusive" => s.exclusive = v.trim().parse().ok()?,
                _ => {}
            }
        }
        // a volume at our own low level is not one to put back (a file written after a lowering we did not see)
        (s.volume.is_finite() && (0.0..=1.0).contains(&s.volume) && s.volume > LOW * 2.0).then_some(s)
    }
}

pub fn guard_lock_name(game_pid: u32) -> String {
    format!("Local\\tropicalia-fm-guard-{game_pid}")
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::logging::{info, warn};
    use crate::win::NamedLock;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    pub fn file_path() -> PathBuf {
        crate::win::module_dir().join(VOLUME_FILE)
    }

    pub fn read_file() -> Option<Saved> {
        Saved::parse(&std::fs::read_to_string(file_path()).ok()?)
    }

    fn spotify_pids() -> Vec<u32> {
        crate::win::processes()
            .into_iter()
            .filter(|p| p.name.eq_ignore_ascii_case(&crate::settings::get().media.process))
            .map(|p| p.pid)
            .collect()
    }

    /// Every audio session of a Spotify process, on every active output device.
    pub fn sessions() -> Vec<ISimpleAudioVolume> {
        let pids = spotify_pids();
        let mut out = Vec::new();
        if pids.is_empty() {
            return out;
        }
        // SAFETY: documented COM calls on objects we own; COM is initialized on this thread (win::com_init).
        unsafe {
            let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
                return out;
            };
            let Ok(devices) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return out };
            for i in 0..devices.GetCount().unwrap_or(0) {
                let Ok(dev) = devices.Item(i) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = mgr.GetSessionEnumerator() else { continue };
                for j in 0..list.GetCount().unwrap_or(0) {
                    let Ok(c) = list.GetSession(j) else { continue };
                    let Ok(c2) = c.cast::<IAudioSessionControl2>() else { continue };
                    if pids.contains(&c2.GetProcessId().unwrap_or(0)) {
                        if let Ok(v) = c.cast::<ISimpleAudioVolume>() {
                            out.push(v);
                        }
                    }
                }
            }
        }
        out
    }

    fn get(v: &ISimpleAudioVolume) -> Option<(f32, bool)> {
        // SAFETY: documented getters.
        unsafe { Some((v.GetMasterVolume().ok()?, v.GetMute().ok()?.as_bool())) }
    }

    fn set(v: &ISimpleAudioVolume, volume: f32, mute: Option<bool>) -> bool {
        // SAFETY: documented setters; no event context.
        unsafe {
            let a = v.SetMasterVolume(volume, std::ptr::null()).is_ok();
            let b = mute.is_none_or(|m| v.SetMute(m, std::ptr::null()).is_ok());
            a && b
        }
    }

    fn is_low(x: f32) -> bool {
        (x - LOW).abs() < LOW * 0.5
    }

    /// Put Spotify's sessions that are at our low level back to `s`. False if anything failed (try again later).
    pub fn put_back(s: &Saved) -> bool {
        let list = sessions();
        if list.is_empty() {
            return false; // Spotify closed: Windows keeps its low volume until it is put back
        }
        let mut ok = true;
        for v in &list {
            match get(v) {
                Some((x, _)) if is_low(x) => ok &= set(v, s.volume, Some(s.muted)),
                Some(_) => {}
                None => ok = false,
            }
        }
        ok
    }

    /// Delete the volume file if it is still `game_pid`'s.
    fn delete_file_if(game_pid: u32) {
        if read_file().is_some_and(|s| s.game_pid == game_pid) {
            let _ = std::fs::remove_file(file_path());
        }
    }

    /// Spotify's volume, owned by the director thread.
    pub struct Volume {
        saved: Option<Saved>,
        exclusive: bool,
        lowered: bool,
        last_apply: Option<Instant>,
        guard_started: bool,
    }

    impl Volume {
        pub fn new(exclusive: bool) -> Volume {
            Volume { saved: None, exclusive, lowered: false, last_apply: None, guard_started: false }
        }

        /// At start: a volume file left by a game no guard looks after anymore (a crash with the guard killed too,
        /// or a PC restart) is adopted: its volume is the one this game puts back.
        pub fn adopt_leftover(&mut self) {
            let Some(_lock) = NamedLock::take(FILE_LOCK, 3000) else { return };
            let Some(s) = read_file() else { return };
            if s.game_pid != std::process::id() && NamedLock::exists(&guard_lock_name(s.game_pid)) {
                info("volume: another game's exit guard is still putting Spotify's volume back; leaving it to it");
                return;
            }
            info(&format!("volume: adopting a saved volume of {:.0}% from an earlier session", s.volume * 100.0));
            self.saved = Some(Saved { game_pid: std::process::id(), exclusive: self.exclusive, ..s });
            let _ = std::fs::write(file_path(), self.saved.unwrap().to_text());
            self.start_guard();
        }

        /// Spotify is at the low level and its capture compensated.
        pub fn lowered(&self) -> bool {
            self.lowered
        }

        fn start_guard(&mut self) {
            if !self.guard_started {
                self.guard_started = crate::win::spawn_helper("tropicalia_guard", &std::process::id().to_string());
                if self.guard_started {
                    info("volume: exit guard started");
                } else {
                    warn("volume: the exit guard could not start; a crash would leave Spotify quiet until next start");
                }
            }
        }

        /// Keep Spotify lowered (re-applied every 2 s: Spotify makes a new session when it starts playing, and the
        /// player may move its slider). `playing`: Spotify was playing (Windows ramps the change; the capture is held
        /// meanwhile so the ramp is never fed into the game at full gain).
        pub fn keep_low(&mut self, playing: bool) {
            // re-checked every 2 s once lowered; every 0.5 s while it is not (no session yet), at once if Spotify
            // plays and is not lowered yet
            let every = match (self.lowered, playing) {
                (true, _) => Duration::from_secs(2),
                (false, true) => Duration::ZERO,
                (false, false) => Duration::from_millis(500),
            };
            if self.last_apply.is_some_and(|t| t.elapsed() < every) {
                return;
            }
            self.last_apply = Some(Instant::now());
            let list = sessions();
            if list.is_empty() {
                // no session yet (Spotify not playing since it started): it is lowered when one appears
                return;
            }
            if self.saved.is_none() {
                let Some(_lock) = NamedLock::take(FILE_LOCK, 3000) else { return };
                let (volume, muted) = list
                    .iter()
                    .filter_map(get)
                    .find(|(x, _)| !is_low(*x))
                    .or_else(|| read_file().map(|s| (s.volume, s.muted)))
                    .unwrap_or((1.0, false));
                let s = Saved { volume, muted, game_pid: std::process::id(), exclusive: self.exclusive };
                // the file first: no lowering without a way back
                if std::fs::write(file_path(), s.to_text()).is_err() || read_file().is_none() {
                    warn("volume: could not write the volume file next to the plugin; Spotify is not lowered");
                    return;
                }
                self.saved = Some(s);
                info(&format!("volume: Spotify's volume ({:.0}%) saved", volume * 100.0));
            }
            self.start_guard();
            let mut all = true;
            for v in &list {
                let ok = match get(v) {
                    Some((x, m)) if is_low(x) && !m => true,
                    Some(_) => set(v, LOW, Some(false)) && get(v).is_some_and(|(x, m)| is_low(x) && !m),
                    None => false,
                };
                all &= ok;
            }
            if all && !self.lowered {
                crate::capture::set_gain(1.0 / LOW, if playing { 700 } else { 150 });
                info("volume: Spotify lowered on the desktop; its audio goes through the game");
            }
            self.lowered = all;
        }

        /// Give Spotify its volume back (only ever called once it is paused, or released to the desktop).
        pub fn restore(&mut self) -> bool {
            let Some(s) = self.saved else {
                self.lowered = false;
                return true;
            };
            crate::capture::set_gain(1.0, 0);
            self.lowered = false;
            self.last_apply = None;
            let Some(_lock) = NamedLock::take(FILE_LOCK, 3000) else { return false };
            if !put_back(&s) {
                return false;
            }
            delete_file_if(s.game_pid);
            self.saved = None;
            info(&format!("volume: Spotify's volume back to {:.0}%", s.volume * 100.0));
            true
        }

        /// Whether a volume is saved (Spotify may be lowered).
        pub fn holding(&self) -> bool {
            self.saved.is_some()
        }
    }

    /// The exit guard, in its own process: wait for the game, then put Spotify's volume back.
    pub fn guard_main(game_pid: u32) {
        crate::win::com_init();
        let Some(_one) = NamedLock::take(&guard_lock_name(game_pid), 0) else { return };
        crate::win::wait_for_exit(game_pid);
        let mut media = crate::media::Media::new();
        let t0 = Instant::now();
        let mut paused_at: Option<Instant> = None;
        while t0.elapsed() < Duration::from_secs(15 * 60) {
            std::thread::sleep(Duration::from_millis(500));
            let Some(lock) = NamedLock::take(FILE_LOCK, 3000) else { continue };
            let Some(s) = read_file() else { return };
            if s.game_pid != game_pid {
                return; // a newer game took it over
            }
            if s.exclusive {
                use tropicalia_fm_core::playback::{Command, Spotify};
                match media.status() {
                    Spotify::Playing => {
                        // playing (inaudibly) for a game that is gone: pause it, and wait to see it paused
                        media.send(Command::Pause);
                        paused_at = None;
                        continue;
                    }
                    Spotify::Paused => {
                        let at = *paused_at.get_or_insert_with(Instant::now);
                        if at.elapsed() < Duration::from_millis(500) {
                            continue;
                        }
                    }
                    // Spotify closed: it gets a new session (still low) when it plays again; keep waiting
                    _ => continue,
                }
            }
            if put_back(&s) {
                delete_file_if(game_pid);
                drop(lock);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_file_round_trips() {
        let s = Saved { volume: 0.42, muted: true, game_pid: 1234, exclusive: true };
        assert_eq!(Saved::parse(&s.to_text()), Some(s));
    }

    #[test]
    fn a_broken_or_low_volume_file_is_not_trusted() {
        assert_eq!(Saved::parse(""), None);
        assert_eq!(Saved::parse("volume=abc\n"), None);
        assert_eq!(Saved::parse("volume=1.5\n"), None);
        assert_eq!(Saved::parse("volume=0.0001\ngame_pid=1\n"), None);
        assert_eq!(Saved::parse("garbage\n"), None);
        assert!(Saved::parse("volume=0.5\n").is_some());
    }
}
