//! Writing to protected game memory (code and read-only data). Every write checks the current value first and
//! refuses when it is not the expected one: another build or another mod's patch is left untouched.

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Write `new` at `addr` (read-only data, e.g. a vtable) if it currently holds `expect`. Err(current value).
pub fn swap_pointer(addr: usize, expect: usize, new: usize) -> Result<(), usize> {
    let cur = crate::game::mem::read_ptr(addr).ok_or(0usize)?;
    if cur == new {
        return Ok(());
    }
    if cur != expect {
        return Err(cur);
    }
    let mut old = 0u32;
    // SAFETY: `addr` was just read as committed memory; we make the 8 bytes writable, store one aligned pointer
    // atomically (a plain 8-byte store on x86-64, so concurrent readers see the old or the new pointer), and restore
    // the protection.
    unsafe {
        if VirtualProtect(addr as _, 8, PAGE_READWRITE, &mut old) == 0 {
            return Err(cur);
        }
        std::ptr::write_volatile(addr as *mut usize, new);
        let mut tmp = 0u32;
        VirtualProtect(addr as _, 8, old, &mut tmp);
    }
    Ok(())
}

/// Replace code bytes at `addr` if they equal `expect`. Err(current bytes).
pub fn replace_code(addr: usize, expect: &[u8], new: &[u8]) -> Result<(), Vec<u8>> {
    assert_eq!(expect.len(), new.len());
    let mut cur = vec![0u8; expect.len()];
    if crate::game::mem::copy_out(addr, &mut cur) != cur.len() {
        return Err(cur);
    }
    if cur == new {
        return Ok(());
    }
    if cur != expect {
        return Err(cur);
    }
    let mut old = 0u32;
    // SAFETY: the range was just read; it is made writable for the copy and its protection restored, and the
    // instruction cache is flushed for it.
    unsafe {
        if VirtualProtect(addr as _, new.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(cur);
        }
        std::ptr::copy_nonoverlapping(new.as_ptr(), addr as *mut u8, new.len());
        let mut tmp = 0u32;
        VirtualProtect(addr as _, new.len(), old, &mut tmp);
        FlushInstructionCache(GetCurrentProcess(), addr as _, new.len());
    }
    Ok(())
}

/// One read-write page of our own (stations and text buffers the game reads).
pub fn alloc_page() -> Option<usize> {
    use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE};
    // SAFETY: a fresh allocation; nothing else refers to it yet.
    let p = unsafe { VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
    (!p.is_null()).then_some(p as usize)
}
