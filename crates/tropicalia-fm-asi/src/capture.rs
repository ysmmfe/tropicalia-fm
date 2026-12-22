//! Spotify's audio, captured with WASAPI process loopback (Windows 10 2004 or later): only Spotify's own output, as
//! 48 kHz stereo float, whatever device it plays on. The capture taps Spotify after its per-app volume, so while the
//! game lowers that volume the samples are scaled back up by the same factor (`set_gain`), in float, without loss.

use crate::logging::{info, warn};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::core::{implement, Interface, Ref};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::IAgileObject;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::BLOB;
use windows::Win32::System::Threading::{
    CreateEventW, OpenProcess, SetEvent, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};
use windows::Win32::System::Variant::VT_BLOB;

/// A captured block louder than this after compensation means the volume is not where we think (a ramp, or someone
/// raised Spotify in the mixer): it is dropped and the capture holds for `GATE_HOLD_MS`.
const PEAK_LIMIT: f32 = 2.0;
const GATE_HOLD_MS: u64 = 300;

/// How often the beat is estimated, and how sure the estimate must be to be used.
const BEAT_EVERY: Duration = Duration::from_secs(1);
const MIN_BEAT_CONFIDENCE: f32 = 0.1;

static GAIN: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0
static HOLD_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
static PACKETS: AtomicU64 = AtomicU64::new(0);
static GATED: AtomicU64 = AtomicU64::new(0);

/// Multiply captured samples by `gain`; drop what is captured for the next `hold_ms` (a volume ramp in progress).
pub fn set_gain(gain: f32, hold_ms: u64) {
    GAIN.store(gain.to_bits(), Ordering::SeqCst);
    HOLD_UNTIL_MS.store(crate::route::now_ms() + hold_ms, Ordering::SeqCst);
}

/// A capture of Spotify is running.
pub fn running() -> bool {
    RUNNING.load(Ordering::Relaxed)
}

pub fn counters() -> (u64, u64) {
    (PACKETS.load(Ordering::Relaxed), GATED.load(Ordering::Relaxed))
}

/// Spotify's main process (the Spotify.exe whose parent is not a Spotify.exe), if it runs.
pub fn spotify_pid() -> Option<u32> {
    let _timed = crate::perf::PROCESSES.time();
    let procs = crate::win::processes();
    let ids: Vec<u32> = procs.iter().filter(|p| p.name.eq_ignore_ascii_case("Spotify.exe")).map(|p| p.pid).collect();
    procs
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case("Spotify.exe"))
        .find(|p| !ids.contains(&p.parent))
        .map(|p| p.pid)
}

/// The capture thread: follows Spotify starting and closing, for the life of the game.
pub fn spawn() {
    let _ = std::thread::Builder::new().name("tropicalia-fm capture".into()).spawn(|| {
        crate::win::com_init();
        let mut last_error = String::new();
        loop {
            if let Some(pid) = spotify_pid() {
                match run(pid) {
                    Ok(()) => last_error.clear(),
                    Err(e) => {
                        if e != last_error {
                            warn(&format!("capture: {e}"));
                            last_error = e;
                        }
                    }
                }
                RUNNING.store(false, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct Activated(HANDLE);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _op: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        // SAFETY: the event handle lives until `activate` returns, which waits for this call.
        unsafe { SetEvent(self.0) }
    }
}

// IAgileObject has no methods: it only tells COM the handler may be called from any thread.
impl windows::Win32::System::Com::IAgileObject_Impl for Activated_Impl {}

/// Spotify's process, to see it end without listing every process on the PC once a second.
fn open_process(pid: u32) -> Option<Event> {
    // SAFETY: a documented call; the handle is closed by `Event`'s drop.
    unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok().map(Event)
}

/// An event handle closed on drop (also used for a process handle).
struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: a handle we created and nobody else closes.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn new_event() -> Result<Event, String> {
    // SAFETY: an unnamed auto-reset event.
    unsafe { CreateEventW(None, false, false, None) }.map(Event).map_err(|e| format!("CreateEvent: {e}"))
}

fn activate(pid: u32) -> Result<IAudioClient, String> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let mut pv = std::mem::ManuallyDrop::new(PROPVARIANT::default());
    // SAFETY: a VT_BLOB PROPVARIANT pointing at `params`, which outlives the activation (we wait for it below).
    // PROPVARIANT has no destructor here and the blob is never freed through it (ManuallyDrop besides).
    unsafe {
        let inner = &mut *pv.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: &params as *const _ as *mut u8,
        };
    }
    let done = new_event()?;
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(done.0).into();
    // SAFETY: documented call; the parameters live until the completion event fires or we give up below.
    let op = unsafe {
        ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*pv), &handler)
    }
    .map_err(|e| format!("process loopback unavailable (Windows 10 2004 or later needed): {e}"))?;
    // SAFETY: waiting on our own event.
    if unsafe { WaitForSingleObject(done.0, 5000) } != WAIT_OBJECT_0 {
        return Err("process loopback activation timed out".into());
    }
    let mut hr = windows::core::HRESULT(0);
    let mut iface: Option<windows::core::IUnknown> = None;
    // SAFETY: the operation completed (its event fired); GetActivateResult fills both out-parameters.
    unsafe { op.GetActivateResult(&mut hr, &mut iface) }.map_err(|e| format!("activation result: {e}"))?;
    hr.ok().map_err(|e| format!("activation failed: {e}"))?;
    iface.ok_or("activation gave no interface")?.cast::<IAudioClient>().map_err(|e| e.to_string())
}

fn run(pid: u32) -> Result<(), String> {
    let client = activate(pid)?;
    let format = WAVEFORMATEX {
        wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
        nChannels: 2,
        nSamplesPerSec: 48_000,
        nAvgBytesPerSec: 48_000 * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let event = new_event()?;
    // SAFETY: documented WASAPI calls on the client we own, with a format struct that outlives the call.
    let capture: IAudioCaptureClient = unsafe {
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_000_000, // 200 ms buffer
                0,
                &format,
                None,
            )
            .map_err(|e| format!("Initialize: {e}"))?;
        client.SetEventHandle(event.0).map_err(|e| format!("SetEventHandle: {e}"))?;
        let c = client.GetService::<IAudioCaptureClient>().map_err(|e| format!("GetService: {e}"))?;
        client.Start().map_err(|e| format!("Start: {e}"))?;
        c
    };
    RUNNING.store(true, Ordering::SeqCst);
    info(&format!("capture: Spotify (process {pid}) captured as 48 kHz stereo float"));
    let ring = crate::route::ring();
    let mut checked = Instant::now();
    // an exited process signals its handle; without one (not opened), the process list is searched instead
    let process = open_process(pid);
    let mut frames_buf: Vec<(f32, f32)> = Vec::with_capacity(4096);
    // the beat of what is captured, for the dancers (`dance`)
    let mut tempo = tropicalia_fm_core::tempo::Tracker::new(48_000.0);
    let mut last_beat = Instant::now();
    loop {
        // SAFETY: waiting on our own event.
        unsafe { WaitForSingleObject(event.0, 200) };
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            let gone = match &process {
                // SAFETY: waiting (not at all) on a process handle we own.
                Some(p) => (unsafe { WaitForSingleObject(p.0, 0) }) == WAIT_OBJECT_0,
                None => spotify_pid() != Some(pid),
            };
            if gone {
                // SAFETY: stopping our own client.
                let _ = unsafe { client.Stop() };
                info("capture: Spotify closed or restarted");
                return Ok(());
            }
        }
        loop {
            // SAFETY: documented capture loop: GetBuffer gives `n` frames at `data` valid until ReleaseBuffer.
            let n = unsafe { capture.GetNextPacketSize() }.map_err(|e| format!("GetNextPacketSize: {e}"))?;
            if n == 0 {
                break;
            }
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
                .map_err(|e| format!("GetBuffer: {e}"))?;
            frames_buf.clear();
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
            let gain = f32::from_bits(GAIN.load(Ordering::Relaxed));
            if silent {
                frames_buf.resize(frames as usize, (0.0, 0.0));
            } else {
                // SAFETY: `frames` stereo f32 frames at `data`, as initialized above.
                let s = unsafe { std::slice::from_raw_parts(data as *const f32, frames as usize * 2) };
                frames_buf.extend(s.as_chunks::<2>().0.iter().map(|[l, r]| (l * gain, r * gain)));
            }
            unsafe { capture.ReleaseBuffer(frames) }.map_err(|e| format!("ReleaseBuffer: {e}"))?;
            PACKETS.fetch_add(1, Ordering::Relaxed);
            let now = crate::route::now_ms();
            if now < HOLD_UNTIL_MS.load(Ordering::Relaxed) {
                continue;
            }
            let peak = frames_buf.iter().fold(0f32, |m, &(l, r)| m.max(l.abs()).max(r.abs()));
            if peak > PEAK_LIMIT {
                GATED.fetch_add(1, Ordering::Relaxed);
                HOLD_UNTIL_MS.store(now + GATE_HOLD_MS, Ordering::Relaxed);
                continue;
            }
            ring.push(frames_buf.iter().copied());
            if crate::dance::installed() {
                for &(l, r) in &frames_buf {
                    tempo.push(l, r);
                }
            }
        }
        if last_beat.elapsed() >= BEAT_EVERY && crate::dance::installed() {
            last_beat = Instant::now();
            let _timed = crate::perf::TEMPO.time();
            if let Some(b) = tempo.estimate().filter(|b| b.confidence > MIN_BEAT_CONFIDENCE) {
                // `ago_s` counts back from the end of what was captured, which is now
                crate::dance::set_beat(b.bpm, crate::route::now_ms() as f64 - b.ago_s as f64 * 1000.0);
            }
        }
    }
}
