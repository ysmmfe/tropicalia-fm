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

/// A process on the system.
#[derive(Debug, Clone)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
}

/// Every process on the system (names only; nothing is opened).
#[cfg(windows)]
pub fn processes() -> Vec<Process> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: a process snapshot; the entry struct is initialized with its size and the handle is always closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.push(Process {
                pid: e.th32ProcessID,
                parent: e.th32ParentProcessID,
                name: String::from_utf16_lossy(&e.szExeFile[..len]),
            });
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// COM for this process: the multithreaded apartment is kept alive for the life of the process
/// (`CoIncrementMTAUsage`, never released), and the calling thread joins it. Never torn down: the WinRT factories
/// the `windows` crate caches would be left pointing at released objects (an access violation on their next use).
#[cfg(windows)]
pub fn com_init() {
    use windows::Win32::System::Com::{CoIncrementMTAUsage, CoInitializeEx, COINIT_MULTITHREADED};
    static MTA: std::sync::Once = std::sync::Once::new();
    MTA.call_once(|| {
        // SAFETY: documented call; the cookie is deliberately never passed to CoDecrementMTAUsage.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
    // SAFETY: joins the MTA on this thread; never uninitialized (the thread lives as long as the process).
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// A named mutex shared by the game and its helper processes, held while the volume file is read or written.
#[cfg(windows)]
pub struct NamedLock(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl NamedLock {
    /// Take the lock `name`, waiting `wait_ms` at most (None: busy or failed; the caller tries again later).
    pub fn take(name: &str, wait_ms: u32) -> Option<NamedLock> {
        use windows_sys::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a named mutex; the handle is closed by Drop or right here on failure.
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, wide.as_ptr());
            if h.is_null() {
                return None;
            }
            let r = WaitForSingleObject(h, wait_ms);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                Some(NamedLock(h))
            } else {
                CloseHandle(h);
                None
            }
        }
    }

    /// Whether a mutex of this name exists now (someone holds it open).
    pub fn exists(name: &str) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: opening (and closing at once) a named mutex.
        unsafe {
            let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide.as_ptr());
            if h.is_null() {
                false
            } else {
                CloseHandle(h);
                true
            }
        }
    }
}

#[cfg(windows)]
impl Drop for NamedLock {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::ReleaseMutex;
        // SAFETY: we own the mutex (taken in `take`) and its handle.
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

/// Wait until process `pid` has exited (true), or false if it cannot be watched.
#[cfg(windows)]
pub fn wait_for_exit(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
    // SAFETY: a synchronize-only handle to another process, closed after the wait.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return true; // already gone (or never was): nothing to wait for
        }
        let r = WaitForSingleObject(h, INFINITE);
        CloseHandle(h);
        r == WAIT_OBJECT_0
    }
}

/// Start `rundll32 "<this plugin>",<entry> <args>` detached, outside the game's job object when allowed (a job that
/// kills its processes with the game would end the helper too). True if it started.
#[cfg(windows)]
pub fn spawn_helper(entry: &str, args: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    let Some(dll) = module_path() else { return false };
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = format!(r"{system}\System32\rundll32.exe");
    let cmd = format!("\"{exe}\" \"{}\",{entry} {args}", dll.display());
    for flags in [CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW] {
        let mut wide: Vec<u16> = cmd.encode_utf16().chain(Some(0)).collect();
        let app: Vec<u16> = exe.encode_utf16().chain(Some(0)).collect();
        // SAFETY: documented call with initialized structs; the handles it returns are closed at once.
        unsafe {
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessW(
                app.as_ptr(),
                wide.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                flags,
                std::ptr::null(),
                std::ptr::null(),
                &si,
                &mut pi,
            );
            if ok != 0 {
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                return true;
            }
        }
    }
    false
}

/// Hand a `spotify:` URI to Windows, which gives it to the Spotify desktop app (started if it is not running). The
/// window is asked to stay minimized and not take focus from the game. The URI is built by core `spotify_uri`
/// (22 base-62 characters), never from raw text. True if Windows accepted it.
#[cfg(windows)]
pub fn open_spotify_uri(uri: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    const SW_SHOWMINNOACTIVE: i32 = 7;
    if !uri.starts_with("spotify:") || !uri.bytes().all(|b| b.is_ascii_alphanumeric() || b == b':') {
        return false;
    }
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = uri.encode_utf16().chain(Some(0)).collect();
    // SAFETY: both strings are NUL-terminated and outlive the call; the other pointers are null as documented.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWMINNOACTIVE,
        )
    };
    r as usize > 32
}
