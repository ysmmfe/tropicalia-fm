//! Reading memory of the game image. All reads are checked against the page protection first, so a wrong address
//! gives `None` instead of a crash.

/// Copy `N` bytes from `addr` if the whole range is committed, readable memory.
#[cfg(windows)]
pub fn read<const N: usize>(addr: usize) -> Option<[u8; N]> {
    use windows_sys::Win32::System::Memory::{
        VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS,
    };
    if addr == 0 {
        return None;
    }
    let end = addr.checked_add(N)?;
    let mut at = addr;
    while at < end {
        // SAFETY: VirtualQuery only fills the struct we pass, whatever address it is asked about.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe { VirtualQuery(at as _, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        if got == 0 || mbi.State != MEM_COMMIT || mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD) != 0 || mbi.Protect == 0 {
            return None;
        }
        at = mbi.BaseAddress as usize + mbi.RegionSize;
    }
    let mut out = [0u8; N];
    // SAFETY: every page of [addr, addr + N) was just checked to be committed and readable.
    unsafe { std::ptr::copy_nonoverlapping(addr as *const u8, out.as_mut_ptr(), N) };
    Some(out)
}

#[cfg(not(windows))]
pub fn read<const N: usize>(_addr: usize) -> Option<[u8; N]> {
    None
}

pub fn read_u16(addr: usize) -> Option<u16> {
    read::<2>(addr).map(u16::from_le_bytes)
}

pub fn read_u32(addr: usize) -> Option<u32> {
    read::<4>(addr).map(u32::from_le_bytes)
}

pub fn read_ptr(addr: usize) -> Option<usize> {
    read::<8>(addr).map(u64::from_le_bytes).map(|v| v as usize)
}

/// A checked pointer read that also refuses null and the low 64 KB (never a valid object).
pub fn follow(addr: usize) -> Option<usize> {
    read_ptr(addr).filter(|&p| p > 0xffff)
}

/// Unchecked read, for the audio hook's hot path.
///
/// # Safety
/// `addr` must be readable for `size_of::<T>()` bytes (an address the game itself just handed us).
#[inline]
pub unsafe fn peek<T: Copy>(addr: usize) -> T {
    // SAFETY: the caller guarantees `addr` is readable; unaligned reads are fine on x86-64.
    unsafe { std::ptr::read_unaligned(addr as *const T) }
}

/// Unchecked write into game data (heap objects that are writable by nature).
///
/// # Safety
/// `addr` must be writable for `size_of::<T>()` bytes and the game must tolerate the value.
#[inline]
pub unsafe fn poke<T: Copy>(addr: usize, value: T) {
    // SAFETY: as documented, the caller guarantees `addr` is writable.
    unsafe { std::ptr::write_unaligned(addr as *mut T, value) }
}

/// Copy `buf.len()` bytes from `addr` without faulting: memory freed or unmapped meanwhile gives a short count (the
/// game is still loading and freeing memory while the plugin scans it). Returns the bytes copied.
#[cfg(windows)]
pub fn copy_out(addr: usize, buf: &mut [u8]) -> usize {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut got = 0usize;
    // SAFETY: ReadProcessMemory on our own process validates the source range itself and writes at most
    // `buf.len()` bytes into `buf`.
    unsafe { ReadProcessMemory(GetCurrentProcess(), addr as _, buf.as_mut_ptr() as _, buf.len(), &mut got) };
    got
}

/// Committed, readable, private regions of the process (base, size), for scans.
#[cfg(windows)]
pub fn private_regions(max_region: usize) -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{
        VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_PRIVATE, PAGE_GUARD, PAGE_NOACCESS,
    };
    let mut out = Vec::new();
    let mut at = 0x10000usize;
    while at < 0x7fff_ffff_0000 {
        // SAFETY: VirtualQuery only fills the struct.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as _, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (mbi.BaseAddress as usize, mbi.RegionSize);
        if mbi.State == MEM_COMMIT
            && mbi.Type == MEM_PRIVATE
            && mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
            && mbi.Protect != 0
            && size <= max_region
        {
            out.push((base, size));
        }
        at = base + size.max(0x1000);
    }
    out
}

/// The PE header's TimeDateStamp of the image at `base`.
pub fn pe_timestamp(base: usize) -> Option<u32> {
    let dos = read::<64>(base)?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let e_lfanew = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as usize;
    if e_lfanew > 4096 {
        return None;
    }
    let nt = read::<8>(base + e_lfanew)?;
    if &nt[..4] != b"PE\0\0" {
        return None;
    }
    read_u32(base + e_lfanew + 8)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn reads_our_own_process_header_and_refuses_null() {
        assert_eq!(super::read::<4>(0), None);
        // the test executable's own image: a valid PE header with some timestamp
        let base = crate::win::modules().first().map(|m| m.base).unwrap();
        assert!(super::pe_timestamp(base).is_some());
        // an address in no mapped region
        assert_eq!(super::read::<4>(0x10), None);
    }
}
