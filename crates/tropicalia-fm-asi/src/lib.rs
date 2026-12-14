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
pub mod settings;
pub mod win;

use std::sync::atomic::{AtomicBool, Ordering};

/// Set once the start-up thread is running, so a second attach (some loaders call twice) does nothing.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Start-up, on our own thread (nothing heavy may run inside the loader lock).
fn start() {
    logging::info(&format!("Tropicália FM {} loaded from {}", env!("CARGO_PKG_VERSION"), win::module_dir().display()));
    let cfg = settings::get();
    logging::info(&format!(
        "settings: exclusive={} world_radios={} normalize={} target={} LUFS",
        cfg.playback.exclusive, cfg.station.world_radios, cfg.audio.normalize, cfg.audio.target_lufs
    ));
    match game::locate() {
        Ok(image) => logging::info(&format!("game: {image}")),
        Err(why) => logging::info(&format!("game: not patching anything: {why}")),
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
