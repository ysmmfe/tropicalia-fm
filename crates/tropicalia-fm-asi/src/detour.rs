//! Function detours on game code.
//!
//! The first bytes of a function (its prologue, a few register pushes or a stack adjustment that do not depend on
//! where they run) are replaced by a 5-byte `jmp` to a thunk in a page near the game image (rel32 reach), which jumps
//! on to our function anywhere in the address space. The game's function stays callable through a trampoline: the
//! displaced prologue, then a jump back to the rest of it. No stub frames: stack walks see real frames only.
//!
//! If another mod already put a jump at the start of the function (`jmp rel32` or `jmp [rip+x]`), ours goes in front
//! of it and the trampoline continues into that mod's hook, so both keep working.

use crate::game::mem;
use std::sync::Mutex;

/// Near pages: (next free byte, end).
static NEAR: Mutex<Option<(usize, usize)>> = Mutex::new(None);

/// One executable page within reach of the image (searched upward from its start for a free region).
pub(crate) fn near_page(image: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{
        VirtualAlloc, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_FREE, MEM_RESERVE, PAGE_EXECUTE_READWRITE,
    };
    let mut at = image;
    while at < image + 0x7000_0000 {
        // SAFETY: VirtualQuery only fills the struct.
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as _, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            return None;
        }
        let base = mbi.BaseAddress as usize;
        if mbi.State == MEM_FREE && mbi.RegionSize >= 0x20000 {
            let want = (base + 0xffff) & !0xffff;
            // SAFETY: a fresh allocation at a free address; nothing refers to it yet.
            let p = unsafe { VirtualAlloc(want as _, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) };
            if !p.is_null() {
                return Some(p as usize);
            }
        }
        at = base + mbi.RegionSize;
    }
    None
}

/// Reserve `len` bytes of near executable memory.
fn near_alloc(image: usize, len: usize) -> Option<usize> {
    let mut g = NEAR.lock().unwrap_or_else(|e| e.into_inner());
    match *g {
        Some((next, end)) if next + len <= end => {
            *g = Some((next + len, end));
            Some(next)
        }
        _ => {
            let p = near_page(image)?;
            *g = Some((p + len, p + 0x1000));
            Some(p)
        }
    }
}

/// `jmp qword [rip+0]` followed by the 8-byte target.
pub fn abs_jump(target: usize) -> [u8; 14] {
    let mut b = [0u8; 14];
    b[..6].copy_from_slice(&[0xff, 0x25, 0, 0, 0, 0]);
    b[6..].copy_from_slice(&(target as u64).to_le_bytes());
    b
}

/// `jmp rel32` at `from` to `to`, padded with NOPs to `len` bytes. None if out of reach.
pub fn rel_jump(from: usize, to: usize, len: usize) -> Option<Vec<u8>> {
    let rel = i32::try_from(to as i64 - (from as i64 + 5)).ok()?;
    let mut b = vec![0xe9];
    b.extend_from_slice(&rel.to_le_bytes());
    b.resize(len.max(5), 0x90);
    Some(b)
}

/// What is at a function's start: its original prologue, or another mod's jump (to where).
#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    Prologue,
    /// A jump of `len` bytes to `target`.
    Jump {
        len: usize,
        target: usize,
    },
    Unknown,
}

/// Classify the bytes `b` found at address `at`, given the prologue the build has there.
pub fn classify(at: usize, b: &[u8; 16], prologue: &[u8], target_of_slot: impl Fn(usize) -> Option<usize>) -> Entry {
    if &b[..prologue.len()] == prologue {
        return Entry::Prologue;
    }
    match b {
        [0xe9, r @ ..] => {
            let rel = i32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            Entry::Jump { len: 5, target: (at as i64 + 5 + rel as i64) as usize }
        }
        [0xff, 0x25, r @ ..] => {
            let rel = i32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            match target_of_slot((at as i64 + 6 + rel as i64) as usize) {
                Some(t) => Entry::Jump { len: 6, target: t },
                None => Entry::Unknown,
            }
        }
        _ => Entry::Unknown,
    }
}

fn write_near(at: usize, bytes: &[u8]) {
    // SAFETY: `at` is inside one of our own near pages (read-write-execute), reserved for these bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
}

/// Detour the function at `site` (whose prologue on this build is `prologue`, at least 5 bytes of self-contained
/// instructions) to `hook`. Returns the address to call for the game's own behaviour.
pub fn install(image: usize, site: usize, prologue: &[u8], hook: usize) -> Result<usize, String> {
    assert!(prologue.len() >= 5 && prologue.len() <= 16);
    let cur = mem::read::<16>(site).ok_or("function unreadable")?;
    let entry = classify(site, &cur, prologue, mem::read_ptr);
    let (replaced, trampoline_body): (usize, Vec<u8>) = match entry {
        Entry::Prologue => {
            let mut t = prologue.to_vec();
            t.extend_from_slice(&abs_jump(site + prologue.len()));
            (prologue.len(), t)
        }
        Entry::Jump { len, target } => (len, abs_jump(target).to_vec()),
        Entry::Unknown => return Err(format!("unexpected code at the function's start: {:02x?}", &cur[..8])),
    };
    let trampoline = near_alloc(image, 64).ok_or("no free memory near the game image")?;
    write_near(trampoline, &trampoline_body);
    let thunk = trampoline + 32;
    write_near(thunk, &abs_jump(hook));
    let patch = rel_jump(site, thunk, replaced).ok_or("thunk out of reach")?;
    crate::patch::replace_code(site, &cur[..replaced], &patch).map_err(|b| format!("could not patch: {b:02x?}"))?;
    if let Entry::Jump { target, .. } = entry {
        crate::logging::info(&format!("detour: another hook was at {site:#x} (to {target:#x}); ours runs first"));
    }
    Ok(trampoline)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumps_are_encoded() {
        assert_eq!(rel_jump(0x1000, 0x2000, 6).unwrap(), [0xe9, 0xfb, 0x0f, 0, 0, 0x90]);
        assert_eq!(rel_jump(0x1000, 0x1000 + (1 << 40), 5), None);
        let a = abs_jump(0x1122_3344_5566_7788);
        assert_eq!(a[..6], [0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(a[6..], 0x1122_3344_5566_7788u64.to_le_bytes());
    }

    #[test]
    fn entries_are_classified() {
        let pro = [0x56, 0x48, 0x83, 0xec, 0x50];
        let mut b = [0u8; 16];
        b[..5].copy_from_slice(&pro);
        assert_eq!(classify(0x1000, &b, &pro, |_| None), Entry::Prologue);
        b[..5].copy_from_slice(&[0xe9, 0x0b, 0, 0, 0]);
        assert_eq!(classify(0x1000, &b, &pro, |_| None), Entry::Jump { len: 5, target: 0x1010 });
        b[..6].copy_from_slice(&[0xff, 0x25, 0x02, 0, 0, 0]);
        assert_eq!(
            classify(0x1000, &b, &pro, |s| (s == 0x1008).then_some(0x7777)),
            Entry::Jump { len: 6, target: 0x7777 }
        );
        b[..2].copy_from_slice(&[0xcc, 0xcc]);
        assert_eq!(classify(0x1000, &b, &pro, |_| None), Entry::Unknown);
    }
}
