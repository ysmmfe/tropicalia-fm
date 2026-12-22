//! Spotify's audio into the game's own mix.
//!
//! The game decodes each radio stream in a stream player, once per mixer tick (256 frames), through slot 0 of the
//! stream player's vtable. That slot is pointed at [`generate`]: it runs the game's function, and when the stream
//! belongs to our station (its sound id is our station's) it overwrites what was decoded with the tick's block of
//! Spotify audio (`tropicalia_fm_core::route::Mixer`). The game then plays it like any station: car speakers,
//! distance, ducking under speech, the game's radio volume.
//!
//! Our station plays a real music stream (the carrier) so that the game runs stream players for it; whatever the
//! carrier decodes is always replaced, by Spotify or by silence.

use crate::game::addr::*;
use crate::game::mem::peek;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;
use tropicalia_fm_core::route::{Mixer, Ring, FRAMES};

static IMAGE: AtomicUsize = AtomicUsize::new(0);
static STATION: AtomicUsize = AtomicUsize::new(0);
/// Milliseconds since `EPOCH` (+1) when one of our streams last ran; 0 = never.
static LAST_STREAM_MS: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);
static OURS: AtomicU64 = AtomicU64::new(0);
static EPOCH: OnceLock<Instant> = OnceLock::new();
static RING: OnceLock<Ring> = OnceLock::new();
static MIXER: Mutex<Option<Mixer>> = Mutex::new(None);

pub fn ring() -> &'static Ring {
    RING.get_or_init(Ring::new)
}

/// Milliseconds on the plugin's monotonic clock.
pub fn now_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The mixer, for the director thread (feeding, processor, stats). Never held for long.
pub fn mixer() -> MutexGuard<'static, Option<Mixer>> {
    MIXER.lock().unwrap_or_else(|e| e.into_inner())
}

/// When one of our station's streams last ran (plugin clock), if ever.
pub fn last_stream_ms() -> Option<u64> {
    match LAST_STREAM_MS.load(Ordering::Relaxed) {
        0 => None,
        t => Some(t - 1),
    }
}

pub fn counters() -> (u64, u64) {
    (CALLS.load(Ordering::Relaxed), OURS.load(Ordering::Relaxed))
}

pub fn installed() -> bool {
    STATION.load(Ordering::SeqCst) != 0
}

/// Slot 0 of the stream player vtable. All four argument registers are passed on unchanged, whatever the game's
/// function uses besides the stream player (`this`).
unsafe extern "system" fn generate(player: usize, a2: usize, a3: usize, a4: usize) -> usize {
    let image = IMAGE.load(Ordering::Relaxed);
    // SAFETY: the game's own function at the address the slot held before we replaced it (checked at install).
    let original: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(image + FN_GENERATE) };
    let produced = unsafe { original(player, a2, a3, a4) };
    CALLS.fetch_add(1, Ordering::Relaxed);
    if produced & 0xff != 0 {
        // a panic must not unwind into the game's mixer
        let _ = std::panic::catch_unwind(|| unsafe { replace(image, player) });
    }
    produced
}

/// Overwrite one stream player's output if it plays our station.
///
/// # Safety
/// Called from the hook with a stream player the game just ran (its fields are readable) on build 1.0.2.1.
unsafe fn replace(image: usize, player: usize) {
    let station = STATION.load(Ordering::Relaxed);
    if station == 0 {
        return;
    }
    // SAFETY (all reads below): our station page is ours; the stream player and the mixer/audio objects are the
    // game's live objects at the offsets of this build, read while the game's mixer runs them.
    let ours: u16 = unsafe { peek(station + ST_SOUND_ID) };
    if ours == u16::MAX || unsafe { peek::<u16>(player + SP_SOUND_ID) } != ours {
        return;
    }
    let out: usize = unsafe { peek(image + MIX_OUT_PTR) };
    let audio: usize = unsafe { peek(image + AUDIO_PTR) };
    if out == 0 || audio == 0 {
        return;
    }
    let buffers: usize = unsafe { peek(out + MIX_BUFFERS) };
    if buffers == 0 {
        return;
    }
    let tick: u32 = unsafe { peek(audio + AUDIO_TICK) };
    let headroom: f32 = unsafe { peek(player + SP_HEADROOM) };
    let channels = (unsafe { peek::<u16>(player + SP_CHANNELS) } as usize).min(8);
    let _timed = crate::perf::AUDIO.time();
    OURS.fetch_add(1, Ordering::Relaxed);
    LAST_STREAM_MS.store(now_ms() + 1, Ordering::Relaxed);
    let mut guard = mixer();
    let Some(m) = guard.as_mut() else { return };
    let (block, gain) = m.render(ring(), tick, player, headroom);
    for ch in 0..channels {
        let slot: u16 = unsafe { peek(player + SP_SLOTS + 2 * ch) };
        if slot == u16::MAX {
            continue;
        }
        let src = block.channel(ch, channels);
        let dst = (buffers + slot as usize * MIX_SLOT_BYTES) as *mut f32;
        for (k, v) in src.iter().enumerate().take(FRAMES) {
            // SAFETY: each mixer slot is a 256-sample f32 buffer (MIX_SLOT_BYTES = 256 * 4) the game just wrote.
            unsafe { dst.add(k).write(v * gain) };
        }
    }
}

/// Put the hook in for our station. Refuses if the vtable slot does not hold the game's function.
pub fn install(image: usize, station: usize, mixer_init: Mixer) -> Result<(), String> {
    *mixer() = Some(mixer_init);
    IMAGE.store(image, Ordering::SeqCst);
    STATION.store(station, Ordering::SeqCst);
    let slot = image + VT_STREAM_PLAYER;
    let hook = generate as unsafe extern "system" fn(usize, usize, usize, usize) -> usize as usize;
    crate::patch::swap_pointer(slot, image + FN_GENERATE, hook).map_err(|cur| {
        STATION.store(0, Ordering::SeqCst);
        format!(
            "stream player vtable slot holds {:#x} (image+{:#x}), not the game's function: another build or another \
             mod's hook; audio not routed",
            cur,
            cur.wrapping_sub(image)
        )
    })
}
