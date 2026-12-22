//! Tropicália FM plugin (`tropicalia-fm.asi`): loaded into the game process by an ASI loader.
//!
//! Layout (see docs/architecture.md):
//! - `logging`, `settings`: the log file and the validated settings, both next to the plugin.
//! - `win`: the only place that talks to the Windows loader and process APIs (paths, threads).
//! - `game`: finding the game image and identifying its build. Every read of game memory goes through `game::mem`.
//!
//! Decisions (playback, settings, audio processing) live in `tropicalia_fm_core`; this crate observes and executes.

pub mod game;
pub mod logging;
pub mod perf;
pub mod settings;
pub mod station;
pub mod volume;
pub mod win;

pub mod artists;
#[cfg(windows)]
mod capture;
pub mod controls;
#[cfg(windows)]
mod dance;
#[cfg(windows)]
mod detour;
#[cfg(windows)]
mod director;
#[cfg(windows)]
mod extras;
#[cfg(windows)]
mod icon;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod patch;
pub mod picture;
#[cfg(windows)]
mod route;
pub mod songtext;

use std::sync::atomic::{AtomicBool, Ordering};

/// Set once the start-up thread is running, so a second attach (some loaders call twice) does nothing.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Start-up, on our own thread (nothing heavy may run inside the loader lock).
fn start() {
    logging::info(&format!("Tropicália FM {} loaded from {}", env!("CARGO_PKG_VERSION"), win::module_dir().display()));
    let cfg = settings::get();
    logging::info(&format!(
        "settings: exclusive={} world_radios={} normalize={} target={} LUFS; dance={} album_art={} all_artists={}",
        cfg.playback.exclusive,
        cfg.station.world_radios,
        cfg.audio.normalize,
        cfg.audio.target_lufs,
        cfg.station.dance,
        cfg.interface.album_art,
        cfg.interface.all_artists
    ));
    // the runtime maps the game image some time after the loader runs us: wait for it
    let t0 = std::time::Instant::now();
    let mut last = String::new();
    logging::info("game: looking for the game image");
    let image = loop {
        match game::locate() {
            Ok(image) => break image,
            Err(why) => {
                // the runtime maps the image a moment after loading us: a miss is only news after a while
                if t0.elapsed().as_secs() >= 30 && why != last {
                    logging::info(&format!("game: still looking: {why}"));
                    last = why;
                }
                if t0.elapsed().as_secs() > 600 {
                    logging::warn("game: no supported game image after 10 minutes; nothing is patched");
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    };
    logging::info(&format!("game: {image}"));
    #[cfg(windows)]
    director::run(image.base);
}

/// Exit guard entry, run by `rundll32 <plugin>,tropicalia_guard <game pid>` in a helper process (see `volume`).
#[cfg(windows)]
#[no_mangle]
pub extern "system" fn tropicalia_guard(_hwnd: usize, _instance: usize, cmd_line: *const u8, _show: i32) {
    if cmd_line.is_null() {
        return;
    }
    // SAFETY: rundll32 passes a NUL-terminated ANSI command line.
    let args = unsafe { std::ffi::CStr::from_ptr(cmd_line as *const std::ffi::c_char) };
    if let Some(pid) = args.to_str().ok().and_then(|a| a.trim().parse::<u32>().ok()) {
        volume::guard_main(pid);
    }
}

/// Called by the loader (DllMain): only schedules `start`.
pub fn on_attach() {
    if win::host_is_rundll32() || STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    win::spawn_detached(start);
}

#[cfg(windows)]
#[no_mangle]
#[allow(non_snake_case)]
extern "system" fn DllMain(module: *mut core::ffi::c_void, reason: u32, _: *mut core::ffi::c_void) -> i32 {
    use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
    if reason == DLL_PROCESS_ATTACH {
        win::set_module(module as usize);
        on_attach();
    }
    1
}
