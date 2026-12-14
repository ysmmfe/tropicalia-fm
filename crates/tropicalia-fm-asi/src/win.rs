//! Thin, safe wrappers over the Windows loader and process APIs the plugin needs. Every `unsafe` call to them lives
//! here, each with the reason it is sound.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static MODULE: AtomicUsize = AtomicUsize::new(0);

/// DllMain records our own module handle.
pub fn set_module(handle: usize) {
    MODULE.store(handle, Ordering::SeqCst);
}

/// Full path of this plugin (None outside a loaded DLL, e.g. in unit tests).
#[cfg(windows)]
pub fn module_path() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let handle = MODULE.load(Ordering::SeqCst);
    if handle == 0 {
        return None;
    }
    let mut buf = vec![0u16; 32768];
    // SAFETY: `handle` is our own module (set from DllMain) and `buf` is writable for its full length.
    let n = unsafe { GetModuleFileNameW(handle as _, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (n > 0 && n < buf.len()).then(|| PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])))
}

#[cfg(not(windows))]
pub fn module_path() -> Option<PathBuf> {
    None
}

/// The folder the plugin was loaded from (its settings, log and state files live there); the current directory when
/// not loaded as a DLL.
pub fn module_dir() -> PathBuf {
    module_path().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from("."))
}

/// The host process is rundll32 (our helper process): the plugin must not start anything there.
pub fn host_is_rundll32() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .is_some_and(|n| n == "rundll32.exe")
}

/// Run `f` on a new thread that nobody joins (start-up work that must not run inside the loader lock).
pub fn spawn_detached(f: fn()) {
    let _ = std::thread::Builder::new().name("tropicalia-fm start".into()).spawn(f);
}

/// A module loaded in this process.
#[derive(Debug, Clone)]
pub struct Module {
    pub name: String,
    pub base: usize,
    pub size: usize,
}

/// Every module of this process.
#[cfg(windows)]
pub fn modules() -> Vec<Module> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE,
    };
    let mut out = Vec::new();
    // SAFETY: a snapshot of our own process; the entry struct is initialized with its size as the API requires and
    // the handle is closed on every path.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: MODULEENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<MODULEENTRY32W>() as u32;
        let mut ok = Module32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szModule.iter().position(|&c| c == 0).unwrap_or(e.szModule.len());
            out.push(Module {
                name: String::from_utf16_lossy(&e.szModule[..len]),
                base: e.modBaseAddr as usize,
                size: e.modBaseSize as usize,
            });
            ok = Module32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
pub fn modules() -> Vec<Module> {
    Vec::new()
}
