//! The current Spotify track's title and artist on the radio wheel, for our station only.
//!
//! The wheel asks two game functions for the playing song's text keys (`(entity handle) -> u32 key`: the station's
//! current track's id `n` gives `joaat("<n>s")` for the title and `joaat("<n>a")` for the artist, 0 = no song), then
//! looks each key up in the text system (`(ctx, key, flag, out) -> text object`). Three detours:
//! - the two key functions answer our own keys when the station asked about is ours;
//! - the text lookup answers our text objects (`{vtable of a real text object, char* to our buffer}`) for our keys.
//!
//! The wheel only fetches a text again when its key changes, so every new song gets new keys: a base key plus a
//! generation (mod 64); the lookup accepts all 64 of each range, so keys the UI still holds resolve too.

pub const FN_TITLE_KEY: usize = 0x4c0_bbd0;
pub const FN_ARTIST_KEY: usize = 0x4c0_bd00;
pub const FN_TEXT_LOOKUP: usize = 0x375_80d0;
/// `push rsi; sub rsp, 0x50`
pub const KEY_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x50];
/// `push r15; push r14; push r13`
pub const LOOKUP_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// A station's current song id: station +0x20 -> +0xc0 -> u32 at +0x4.
pub const SONG_ID_PATH: [usize; 3] = [0x20, 0xc0, 0x4];
const KEYS: u32 = 64;

/// The game's key for song `id`'s title (`suffix` `s`) or artist (`a`).
pub fn song_key(id: u32, suffix: char) -> u32 {
    tropicalia_fm_core::hash::joaat(&format!("{id}{suffix}"))
}

pub fn title_base() -> u32 {
    tropicalia_fm_core::hash::joaat("tropicalia_fm_title")
}

pub fn artist_base() -> u32 {
    tropicalia_fm_core::hash::joaat("tropicalia_fm_artist")
}

/// Whether `key` is one of the keys starting at `base`.
pub fn in_range(key: u32, base: u32) -> bool {
    key.wrapping_sub(base) < KEYS
}

/// What a key function answers for the station it was asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Our song's text.
    Ours,
    /// The game's own answer.
    Game,
    /// No song (our station plays silence: its carrier's song name must not show).
    Nothing,
}

/// Decide, on foot or for a world radio. `current`: the station the player's own radio plays (0: none); `key`: the
/// game's answer; `carrier_key`: the game's key for our station's carrier song; `music`: our station plays Spotify.
pub fn on_foot(current: usize, ours: usize, key: u32, carrier_key: Option<u32>, music: bool) -> Answer {
    if current == ours {
        Answer::Ours
    } else if key == 0 || carrier_key != Some(key) {
        Answer::Game
    } else if music {
        Answer::Ours
    } else {
        Answer::Nothing
    }
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::game::addr::*;
    use crate::game::mem;
    use crate::game::radio::Radio;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

    /// Our text objects inside the station page.
    const TITLE_OBJ_AT: usize = 0xf00;
    const ARTIST_OBJ_AT: usize = 0xf10;
    use crate::logging::info;

    static IMAGE: AtomicUsize = AtomicUsize::new(0);
    static PAGE: AtomicUsize = AtomicUsize::new(0);
    static GENERATION: AtomicU32 = AtomicU32::new(0);
    static MUSIC: AtomicBool = AtomicBool::new(false);
    static ORIGINAL_TITLE: AtomicUsize = AtomicUsize::new(0);
    static ORIGINAL_ARTIST: AtomicUsize = AtomicUsize::new(0);
    static ORIGINAL_LOOKUP: AtomicUsize = AtomicUsize::new(0);

    /// Our station plays Spotify right now (decides what a world radio on it shows).
    pub fn set_music(on: bool) {
        MUSIC.store(on, Ordering::Relaxed);
    }

    fn carrier_key(page: usize, suffix: char) -> Option<u32> {
        let mut at = page;
        for (i, off) in SONG_ID_PATH.iter().enumerate() {
            let mut b = [0u8; 8];
            let n = if i + 1 == SONG_ID_PATH.len() { 4 } else { 8 };
            if mem::copy_out(at + off, &mut b[..n]) != n {
                return None;
            }
            at = u64::from_le_bytes(b) as usize;
            if i + 1 < SONG_ID_PATH.len() && at <= 0xffff {
                return None;
            }
        }
        (at != 0).then(|| song_key(at as u32, suffix))
    }

    fn answer(key: u32, suffix: char) -> Answer {
        let (image, page) = (IMAGE.load(Ordering::Relaxed), PAGE.load(Ordering::Relaxed));
        let Some(radio) = Radio::find(image) else { return Answer::Game };
        match radio.player_vehicle_emitter() {
            Some(em) => {
                // as the key functions themselves read it: the tuned station, playing or not
                if mem::follow(em + EM_STATION) == Some(page) {
                    Answer::Ours
                } else {
                    Answer::Game
                }
            }
            None => {
                let current = mem::read_ptr(radio.obj + R_CURRENT).unwrap_or(0);
                let carrier = if current != page && key != 0 { carrier_key(page, suffix) } else { None };
                on_foot(current, page, key, carrier, MUSIC.load(Ordering::Relaxed))
            }
        }
    }

    fn reply(key: u32, base: u32, suffix: char) -> u32 {
        let _timed = crate::perf::TEXT.time();
        match std::panic::catch_unwind(|| answer(key, suffix)).unwrap_or(Answer::Game) {
            Answer::Ours => base.wrapping_add(GENERATION.load(Ordering::Relaxed) % KEYS),
            Answer::Nothing => 0,
            Answer::Game => key,
        }
    }

    unsafe extern "system" fn title_key(handle: usize, a2: usize, a3: usize, a4: usize) -> u32 {
        // SAFETY: the trampoline to the game's own function; every argument register is passed on unchanged.
        let f: unsafe extern "system" fn(usize, usize, usize, usize) -> u32 =
            unsafe { std::mem::transmute(ORIGINAL_TITLE.load(Ordering::Relaxed)) };
        reply(unsafe { f(handle, a2, a3, a4) }, title_base(), 's')
    }

    unsafe extern "system" fn artist_key(handle: usize, a2: usize, a3: usize, a4: usize) -> u32 {
        // SAFETY: the trampoline to the game's own function; every argument register is passed on unchanged.
        let f: unsafe extern "system" fn(usize, usize, usize, usize) -> u32 =
            unsafe { std::mem::transmute(ORIGINAL_ARTIST.load(Ordering::Relaxed)) };
        reply(unsafe { f(handle, a2, a3, a4) }, artist_base(), 'a')
    }

    unsafe extern "system" fn lookup(ctx: usize, key: u32, flag: usize, out: usize) -> usize {
        let page = PAGE.load(Ordering::Relaxed);
        if in_range(key, title_base()) {
            return page + TITLE_OBJ_AT;
        }
        if in_range(key, artist_base()) {
            return page + ARTIST_OBJ_AT;
        }
        // SAFETY: the trampoline to the game's own lookup, same signature.
        let f: unsafe extern "system" fn(usize, u32, usize, usize) -> usize =
            unsafe { std::mem::transmute(ORIGINAL_LOOKUP.load(Ordering::Relaxed)) };
        unsafe { f(ctx, key, flag, out) }
    }

    /// New song: both texts, then new keys so the wheel reads them again.
    pub fn set_song(title: &str, artist: &str) {
        let page = PAGE.load(Ordering::SeqCst);
        if page == 0 {
            return;
        }
        for (at, text) in [(crate::station::TITLE_AT, title), (crate::station::ARTIST_AT, artist)] {
            let buf = crate::station::text_buffer(text);
            // SAFETY: the text buffers lie inside our own station page.
            unsafe { std::ptr::copy_nonoverlapping(buf.as_ptr(), (page + at) as *mut u8, buf.len()) };
        }
        GENERATION.fetch_add(1, Ordering::SeqCst);
    }

    /// Put the hooks in. `model` is a real text object of the game (its vtable is reused for ours).
    pub fn install(image: usize, page: usize, model: usize) -> Result<(), String> {
        let vtable = mem::read_ptr(model).filter(|&v| v > 0xffff).ok_or("no text object to model ours on")?;
        // SAFETY: our own page; two 16-byte objects at 0xf00 and 0xf10 pointing at our buffers.
        unsafe {
            mem::poke(page + TITLE_OBJ_AT, vtable);
            mem::poke(page + TITLE_OBJ_AT + 8, page + crate::station::TITLE_AT);
            mem::poke(page + ARTIST_OBJ_AT, vtable);
            mem::poke(page + ARTIST_OBJ_AT + 8, page + crate::station::ARTIST_AT);
        }
        IMAGE.store(image, Ordering::SeqCst);
        PAGE.store(page, Ordering::SeqCst);
        set_song("", "");
        // the lookup first: our keys must resolve before the key functions hand them out
        let o = crate::detour::install(image, image + FN_TEXT_LOOKUP, &LOOKUP_PROLOGUE, lookup as *const () as usize)
            .map_err(|e| format!("text lookup: {e}"))?;
        ORIGINAL_LOOKUP.store(o, Ordering::SeqCst);
        let o = crate::detour::install(image, image + FN_TITLE_KEY, &KEY_PROLOGUE, title_key as *const () as usize)
            .map_err(|e| format!("title key: {e}"))?;
        ORIGINAL_TITLE.store(o, Ordering::SeqCst);
        let o = crate::detour::install(image, image + FN_ARTIST_KEY, &KEY_PROLOGUE, artist_key as *const () as usize)
            .map_err(|e| format!("artist key: {e}"))?;
        ORIGINAL_ARTIST.store(o, Ordering::SeqCst);
        info("song text: hooks in");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_keys_follow_the_games_scheme() {
        assert_eq!(song_key(1570, 's'), tropicalia_fm_core::hash::joaat("1570s"));
        assert_ne!(song_key(1570, 's'), song_key(1570, 'a'));
        assert!(in_range(title_base().wrapping_add(63), title_base()));
        assert!(!in_range(title_base().wrapping_add(64), title_base()));
        assert!(!in_range(artist_base(), title_base()));
    }

    #[test]
    fn on_foot_only_our_station_shows_our_text() {
        let (ours, other) = (0x1000, 0x2000);
        let (k, j) = (song_key(1570, 's'), song_key(1536, 's'));
        assert_eq!(on_foot(ours, ours, 0, None, false), Answer::Ours, "headphones on our station");
        assert_eq!(on_foot(0, ours, k, Some(k), true), Answer::Ours, "a world radio on ours, Spotify playing");
        assert_eq!(on_foot(0, ours, k, Some(k), false), Answer::Nothing, "a world radio on ours, silent");
        assert_eq!(on_foot(0, ours, j, Some(k), true), Answer::Game, "another station");
        assert_eq!(on_foot(0, ours, 0, Some(0), true), Answer::Game, "a station with no song");
        assert_eq!(on_foot(other, ours, j, Some(k), true), Answer::Game, "headphones on another station");
    }
}
