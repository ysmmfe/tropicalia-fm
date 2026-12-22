//! The player's in-car dance on our station, following the Spotify song's tempo.
//!
//! The game decides whether and how a ped dances from the radio stream the ped hears: its state, its "danceable"
//! flag, its sections and its beat grid (tempo, beat offset). Our station's carrier song is not what the player hears,
//! so wherever the dance code asks for a station's stream, our station gets a stand-in stream instead: one page of
//! ours with exactly the fields that code reads, a playback clock, and the tempo and beat measured from Spotify's
//! audio (`tropicalia_fm_core::tempo`). Only while Spotify plays for the station: no dancing to silence.
//!
//! The stand-in has machine-code vtable stubs in its own page (nothing points into the plugin), and the dance code's
//! call sites are redirected through near thunks to our functions.

use crate::game::addr::*;
use crate::game::mem;
use crate::game::radio::Radio;
use crate::logging::{info, warn};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

const O_META: usize = 0x380;
const O_SECTIONS: usize = 0x3a0;
const O_GRID: usize = 0x3c0;
const O_TIME: usize = 0x3e0;
const O_VTABLE: usize = 0x400;
const VTABLE_SLOTS: usize = 64;
const O_RET0: usize = 0x600;
const O_TIMEFN: usize = 0x610;
const O_THUNKS: usize = 0x640;
pub const DEFAULT_BPM: f32 = 120.0;

static IMAGE: AtomicUsize = AtomicUsize::new(0);
static STATION: AtomicUsize = AtomicUsize::new(0);
static PAGE: AtomicUsize = AtomicUsize::new(0);
static MUSIC: AtomicBool = AtomicBool::new(false);
/// The measured tempo (f32 bits, 0 = none) and a beat on the plugin clock (ms, f64 bits).
static BPM: AtomicU32 = AtomicU32::new(0);
static BEAT_AT_MS: AtomicU64 = AtomicU64::new(0);
/// What the player hears is later than the capture by this much (ms, f32 bits): the queue and the game's output.
static DELAY_MS: AtomicU32 = AtomicU32::new(0);
static T0_MS: AtomicU64 = AtomicU64::new(0);
static HANDED: AtomicU64 = AtomicU64::new(0);

/// Spotify plays through the station right now.
pub fn set_music(on: bool) {
    MUSIC.store(on, Ordering::Relaxed);
}

/// The latest tempo estimate: `bpm`, and a beat at `beat_at_ms` on the plugin clock (capture time).
pub fn set_beat(bpm: f32, beat_at_ms: f64) {
    BPM.store(bpm.to_bits(), Ordering::Relaxed);
    BEAT_AT_MS.store(beat_at_ms.to_bits(), Ordering::Relaxed);
}

pub fn set_delay_ms(ms: f32) {
    DELAY_MS.store(ms.to_bits(), Ordering::Relaxed);
}

/// The dance hooks are in (so the tempo of the audio is worth measuring).
pub fn installed() -> bool {
    PAGE.load(Ordering::Relaxed) != 0
}

pub fn handed_out() -> u64 {
    HANDED.load(Ordering::Relaxed)
}

/// The beat offset within one beat on the stand-in's clock, for a beat at `beat_s` on that clock.
pub fn beat_offset(beat_s: f64, bpm: f32) -> f32 {
    let per = 60.0 / bpm as f64;
    beat_s.rem_euclid(per) as f32
}

/// `station`'s real stream `real`, or the stand-in when it is our station and Spotify plays.
fn stand_in(station: usize, real: usize) -> usize {
    let _timed = crate::perf::DANCE.time();
    let page = PAGE.load(Ordering::Relaxed);
    if page == 0 || station == 0 || station != STATION.load(Ordering::Relaxed) {
        return real;
    }
    if !MUSIC.load(Ordering::Relaxed) || !Radio::find(IMAGE.load(Ordering::Relaxed)).is_some_and(|r| r.radio_on()) {
        return 0;
    }
    // the stand-in's clock: seconds since install, +1 so it is never 0, wrapped at an hour
    let now = crate::route::now_ms() as f64;
    let t0 = T0_MS.load(Ordering::Relaxed) as f64;
    let t = ((now - t0) / 1000.0) % 3600.0 + 1.0;
    let bpm = f32::from_bits(BPM.load(Ordering::Relaxed));
    // SAFETY: our own page; plain stores the dance code reads.
    unsafe {
        mem::poke(page + O_TIME, t);
        if bpm > 0.0 {
            let bpm = bpm.clamp(30.0, 220.0);
            let heard_ms = f64::from_bits(BEAT_AT_MS.load(Ordering::Relaxed))
                + f32::from_bits(DELAY_MS.load(Ordering::Relaxed)) as f64;
            // that beat on the stand-in's clock
            let beat_s = t - (now - heard_ms) / 1000.0;
            mem::poke(page + DS_BPM, bpm);
            mem::poke(page + DS_BEAT_OFFSET, beat_offset(beat_s, bpm));
        }
    }
    HANDED.fetch_add(1, Ordering::Relaxed);
    page
}

unsafe extern "system" fn ped_stream(global: usize, query: usize, a3: usize, a4: usize) -> usize {
    let image = IMAGE.load(Ordering::Relaxed);
    // SAFETY: the game's own functions (build 1.0.2.1), called as the replaced function does.
    let station_for: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(image + FN_STATION_FOR) };
    let st = unsafe { station_for(global, query, a3, a4) };
    if st == 0 {
        return 0;
    }
    let station_stream: unsafe extern "system" fn(usize) -> usize =
        unsafe { std::mem::transmute(image + FN_STATION_STREAM) };
    let real = unsafe { station_stream(st) };
    std::panic::catch_unwind(|| stand_in(st, real)).unwrap_or(real)
}

unsafe extern "system" fn station_stream(st: usize) -> usize {
    let image = IMAGE.load(Ordering::Relaxed);
    // SAFETY: the game's own function.
    let f: unsafe extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(image + FN_STATION_STREAM) };
    let real = unsafe { f(st) };
    std::panic::catch_unwind(|| stand_in(st, real)).unwrap_or(real)
}

fn call_rel32(site: usize, target: usize) -> Option<[u8; 5]> {
    let rel = i32::try_from(target as i64 - (site as i64 + 5)).ok()?;
    let mut b = [0xe8u8; 5];
    b[1..].copy_from_slice(&rel.to_le_bytes());
    Some(b)
}

fn write(page: usize, at: usize, bytes: &[u8]) {
    // SAFETY: inside our own near page (read-write-execute).
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (page + at) as *mut u8, bytes.len()) };
}

/// Build the stand-in and redirect the dance code's call sites.
pub fn install(image: usize, station: usize) -> Result<(), String> {
    let page = crate::detour::near_page(image).ok_or("no free memory near the game image")?;
    IMAGE.store(image, Ordering::SeqCst);
    STATION.store(station, Ordering::SeqCst);
    T0_MS.store(crate::route::now_ms(), Ordering::SeqCst);
    // SAFETY: our own fresh page; the stand-in stream object at +0 and its tables after it.
    unsafe {
        mem::poke(page, (page + O_VTABLE) as u64);
        mem::poke(page + DS_STATE, 5u32);
        mem::poke(page + DS_OWNER, station as u64);
        mem::poke(page + DS_SECTION_COUNT - 4, 1u32);
        mem::poke(page + DS_SECTION_COUNT, 1u32);
        mem::poke(page + DS_SECTIONS, (page + O_SECTIONS) as u64);
        mem::poke(page + DS_MARKERS, (page + O_GRID) as u64);
        mem::poke(page + DS_GRID_COUNTS, 1u32);
        mem::poke(page + DS_GRID_COUNTS + 4, 1u32);
        mem::poke(page + DS_GRID, (page + O_GRID) as u64);
        mem::poke(page + DS_META, (page + O_META) as u64);
        mem::poke(page + DS_BPM, DEFAULT_BPM);
        mem::poke(page + DS_BEAT_OFFSET, 0f32);
        mem::poke(page + DS_BEATS_PER_BAR, 4u32);
        mem::poke(page + O_META + 0x18, 0x0du32); // flags as on a real track; bit 0 = danceable
                                                  // one section covering everything, type 3 (dance hard)
        mem::poke(page + O_SECTIONS, 0u32);
        mem::poke(page + O_SECTIONS + 4, 0x7fff_ffffu32);
        mem::poke(page + O_SECTIONS + 8, 3u32);
        mem::poke(page + O_GRID, 0u32);
        mem::poke(page + O_GRID + 4, 4u32);
        mem::poke(page + O_TIME, 1.0f64);
    }
    // vtable stubs: `xor eax, eax; ret`, and the playback time: `movsd xmm0, [rip + time]; ret`
    write(page, O_RET0, &[0x31, 0xc0, 0xc3]);
    let disp = ((page + O_TIME) as i64 - (page + O_TIMEFN + 8) as i64) as i32;
    let mut tf = vec![0xf2, 0x0f, 0x10, 0x05];
    tf.extend_from_slice(&disp.to_le_bytes());
    tf.push(0xc3);
    write(page, O_TIMEFN, &tf);
    for i in 0..VTABLE_SLOTS {
        let f = page + if i == DS_TIME_SLOT { O_TIMEFN } else { O_RET0 };
        // SAFETY: our own page.
        unsafe { mem::poke(page + O_VTABLE + 8 * i, f as u64) };
    }
    let thunk_ped = page + O_THUNKS;
    let thunk_station = page + O_THUNKS + 16;
    write(page, O_THUNKS, &crate::detour::abs_jump(ped_stream as *const () as usize));
    write(page, O_THUNKS + 16, &crate::detour::abs_jump(station_stream as *const () as usize));
    PAGE.store(page, Ordering::SeqCst);
    let mut done = 0;
    let all = DANCE_SITES.len() + DANCE_DIRECT_SITES.len();
    for (sites, original, thunk) in [
        (&DANCE_SITES[..], image + FN_PED_STREAM, thunk_ped),
        (&DANCE_DIRECT_SITES[..], image + FN_STATION_STREAM, thunk_station),
    ] {
        for &rva in sites {
            let site = image + rva;
            let (Some(old), Some(new)) = (call_rel32(site, original), call_rel32(site, thunk)) else { continue };
            match crate::patch::replace_code(site, &old, &new) {
                Ok(()) => done += 1,
                Err(cur) => warn(&format!("dance: site image+{rva:#x} has unexpected bytes {cur:02x?}; skipped")),
            }
        }
    }
    info(&format!("dance: stand-in stream ready, {done}/{all} call sites redirected"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beat_offsets_wrap_within_one_beat() {
        assert!((beat_offset(10.25, 120.0) - 0.25).abs() < 1e-6);
        assert!((beat_offset(-0.1, 120.0) - 0.4).abs() < 1e-6);
        assert_eq!(call_rel32(0x1000, 0x1010), Some([0xe8, 0x0b, 0, 0, 0]));
    }
}
