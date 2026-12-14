//! Our station on the radio wheel.
//!
//! The game has no way to add a station, so one is built the way the game's own look: a copy of a music station
//! that is always on the wheel (the template), reset to "never played" and given its own name hash, in a page of our
//! own. It is inserted at the end of the wheel. Its row in the wheel's UI table is a row the game keeps for a station
//! that is never on the wheel in this build; that row's name text is pointed at our label.
//!
//! Page layout: the station at 0, its asset record at `ASSET_AT`, the label at `LABEL_AT`; phase 2's song text
//! buffers at `TITLE_AT` / `ARTIST_AT`.

use crate::game::addr::*;

pub const ASSET_AT: usize = 0x700;
pub const TITLE_AT: usize = 0xb00;
pub const ARTIST_AT: usize = 0xc00;
pub const LABEL_AT: usize = 0xe00;
/// Every text buffer in the page holds this many bytes, the terminating NUL included.
pub const TEXT_MAX: usize = 0x100;

/// Our station's name hash.
pub fn our_hash() -> u32 {
    tropicalia_fm_core::hash::joaat("tropicalia_fm_station")
}

/// The template station's bytes, turned into ours at address `page`.
pub fn make_station(template: &[u8; ST_SIZE], page: usize) -> [u8; ST_SIZE] {
    let mut s = *template;
    for (field, target) in ST_SELF_POINTERS {
        s[field..field + 8].copy_from_slice(&(page + target).to_le_bytes());
    }
    for (from, to) in ST_ZERO {
        s[from..to].fill(0);
    }
    for (at, v) in ST_RESET_U64 {
        s[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    for (at, v) in ST_RESET_U32 {
        s[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    // no sound id yet: the game gives the station its own the first time it plays it (keeping the template's would
    // make the audio hook take over the template station's streams too)
    s[ST_SOUND_ID..ST_SOUND_ID + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    s[ST_ASSET..ST_ASSET + 8].copy_from_slice(&(page + ASSET_AT).to_le_bytes());
    s
}

/// Length of an asset record: up to the first `10 ?? a0 aa aa` after offset 12 (the next record's start).
pub fn asset_len(a: &[u8; AS_MAX]) -> usize {
    (12..AS_MAX - 5)
        .find(|&k| a[k] == 0x10 && a[k + 2] == 0xa0 && a[k + 3] == 0xaa && a[k + 4] == 0xaa)
        .unwrap_or(AS_MAX)
}

/// The template's asset record, turned into ours: our hash, no tracks, no references.
pub fn make_asset(template: &[u8; AS_MAX], hash: u32) -> [u8; AS_MAX] {
    let mut a = *template;
    let len = asset_len(&a);
    a[len..].fill(0);
    a[AS_HASH..AS_HASH + 4].copy_from_slice(&hash.to_le_bytes());
    if len > AS_TRACKS + 8 {
        a[AS_TRACK_COUNT..AS_TRACK_COUNT + 4].fill(0);
        a[AS_TRACKS..len].fill(0);
    }
    a[AS_ZERO_U32..AS_ZERO_U32 + 4].fill(0);
    a[AS_REFS].fill(0);
    for at in AS_NONE_U32 {
        a[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    }
    a
}

/// `text` as a NUL-terminated buffer of `TEXT_MAX` bytes, cut at a character boundary.
pub fn text_buffer(text: &str) -> [u8; TEXT_MAX] {
    let mut out = [0u8; TEXT_MAX];
    let mut n = text.len().min(TEXT_MAX - 1);
    while !text.is_char_boundary(n) {
        n -= 1;
    }
    out[..n].copy_from_slice(&text.as_bytes()[..n]);
    out
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::game::mem::{self, follow, read, read_ptr};
    use crate::game::radio::Radio;
    use crate::logging::{info, warn};

    /// The template's self pointers are where this build has them.
    fn template_layout_ok(t: usize) -> bool {
        ST_SELF_POINTERS.iter().all(|&(f, d)| read_ptr(t + f) == Some(t + d)) && follow(t + ST_ASSET).is_some()
    }

    /// What is missing before the station can be added (None: ready).
    pub fn not_ready(radio: &Radio) -> Option<&'static str> {
        if !radio.list_sane() {
            return Some("the station list");
        }
        if radio.find_station(our_hash()).is_none() {
            match radio.find_station(TEMPLATE_HASH) {
                Some((_, t)) if template_layout_ok(t) => {}
                _ => return Some("the template station"),
            }
        }
        if radio.ui_row(our_hash()).is_none() && radio.ui_row(UI_DONOR_HASH).is_none() {
            return Some("the wheel's UI table");
        }
        None
    }

    /// Our station: its page (the station object itself).
    #[derive(Debug, Clone, Copy)]
    pub struct Station {
        pub page: usize,
    }

    /// Build our station and put it at the end of the wheel. Requires `not_ready` to be None.
    pub fn add(radio: &Radio) -> Result<Station, String> {
        if let Some((i, s)) = radio.find_station(our_hash()) {
            info(&format!("station: already in the list at {i}"));
            return Ok(Station { page: s });
        }
        let (ti, t) = radio.find_station(TEMPLATE_HASH).ok_or("template station not in the list")?;
        if !template_layout_ok(t) {
            return Err("template station layout differs from build 1.0.2.1".into());
        }
        let tpl = read::<ST_SIZE>(t).ok_or("template station unreadable")?;
        let asset_at = follow(t + ST_ASSET).ok_or("template asset missing")?;
        // the asset record may end near the end of its region: read what is there
        let mut asset = [0u8; AS_MAX];
        if mem::copy_out(asset_at, &mut asset) < 0x80 {
            return Err("template asset unreadable".into());
        }
        let (count, wheel) = (radio.station_count() as usize, radio.wheel_count() as usize);
        let page = crate::patch::alloc_page().ok_or("could not allocate the station's page")?;
        let station = make_station(&tpl, page);
        let ours = make_asset(&asset, our_hash());
        // SAFETY: `page` is our own fresh read-write page of 0x1000 bytes; the station (0x670) and its asset record
        // (0x700..0xb00) fit without overlapping.
        unsafe {
            std::ptr::copy_nonoverlapping(station.as_ptr(), page as *mut u8, ST_SIZE);
            std::ptr::copy_nonoverlapping(ours.as_ptr(), (page + ASSET_AT) as *mut u8, AS_MAX);
        }
        // insert at the end of the wheel: the first off-wheel station moves to the end of the list
        let list = radio.obj + R_LIST;
        let moved = read_ptr(list + 8 * wheel).ok_or("station list unreadable")?;
        // SAFETY: the station list is an inline array of 8-byte pointers in the radio object with room for 255
        // entries (the count was checked to be below that); the counts are u32 fields of the same object.
        unsafe {
            mem::poke(list + 8 * count, moved);
            mem::poke(radio.obj + R_COUNT, (count + 1) as u32);
            mem::poke(list + 8 * wheel, page);
            mem::poke(radio.obj + R_WHEEL, (wheel + 1) as u32);
        }
        radio.mark_changed(1);
        info(&format!(
            "station: built from wheel[{ti}] at {page:#x}, inserted at wheel slot {wheel} (stations {count} -> {})",
            count + 1
        ));
        Ok(Station { page })
    }

    /// Give our station the donor UI row: our hash, the donor's name text, the template's icon.
    pub fn claim_ui_row(radio: &Radio) -> Result<usize, String> {
        let row = radio.ui_row(our_hash()).or_else(|| radio.ui_row(UI_DONOR_HASH)).ok_or("no UI row to use")?;
        let icon = radio.ui_row(TEMPLATE_HASH).and_then(|r| read_ptr(r + UI_ICON)).unwrap_or(0);
        // SAFETY: a 0x18-byte entry of the game's UI table (heap data), found by reading it.
        unsafe {
            mem::poke(row + UI_HASH, our_hash());
            mem::poke(row + UI_TEXT_KEY, NAME_TEXT_KEY);
            if icon != 0 {
                mem::poke(row + UI_ICON, icon);
            }
        }
        radio.mark_changed(0x0001_0001);
        info(&format!("station: UI row {row:#x} is ours (icon {icon:#x})"));
        Ok(row)
    }

    /// `obj` if it is a text object `{vtable, char*}` whose string is the donor's name or already one of ours.
    fn name_object(obj: usize, ours: usize) -> Option<usize> {
        if obj <= 0xffff {
            return None;
        }
        let mut p = [0u8; 8];
        if mem::copy_out(obj + 8, &mut p) != 8 {
            return None;
        }
        let sp = u64::from_le_bytes(p) as usize;
        if sp == ours {
            return Some(obj);
        }
        let mut s = [0u8; 10];
        (sp > 0xffff && mem::copy_out(sp, &mut s) == 10 && s == NAME_TEXT_ORIGINAL).then_some(obj)
    }

    fn entry_object(entry: &[u8], ours: usize) -> Option<usize> {
        let key = u32::from_le_bytes(entry[0..4].try_into().ok()?);
        let zero = u32::from_le_bytes(entry[4..8].try_into().ok()?);
        if key != NAME_TEXT_KEY || zero != 0 {
            return None;
        }
        name_object(u64::from_le_bytes(entry[8..16].try_into().ok()?) as usize, ours)
    }

    /// The donor name's text object: at the known address, else by a scan of private memory.
    pub fn find_name_object(page: usize) -> Option<usize> {
        let ours = page + LABEL_AT;
        let mut e = [0u8; 16];
        if mem::copy_out(NAME_TEXT_ENTRY_HINT, &mut e) == 16 {
            if let Some(o) = entry_object(&e, ours) {
                return Some(o);
            }
        }
        const CHUNK: usize = 1 << 20;
        let mut buf = vec![0u8; CHUNK + 16];
        for (base, size) in mem::private_regions(512 << 20) {
            let mut off = 0;
            while off < size {
                // 16 bytes of overlap, so an entry across a chunk edge is whole in one of them
                let want = (size - off).min(CHUNK + 16);
                let got = mem::copy_out(base + off, &mut buf[..want]);
                let key = NAME_TEXT_KEY.to_le_bytes();
                let mut i = 0;
                while i + 16 <= got {
                    if buf[i..i + 4] == key {
                        if let Some(o) = entry_object(&buf[i..i + 16], ours) {
                            return Some(o);
                        }
                    }
                    i += 8;
                }
                off += CHUNK;
            }
        }
        None
    }

    /// Write `label` into our page and point the donor name's text object at it.
    pub fn set_label(radio: &Radio, page: usize, obj: usize, label: &str) {
        let buf = text_buffer(label);
        let at = page + LABEL_AT;
        // SAFETY: LABEL_AT..+TEXT_MAX lies inside our own page; obj + 8 is the string pointer of a text object found
        // by matching its key and its current string.
        unsafe {
            std::ptr::copy_nonoverlapping(buf.as_ptr(), at as *mut u8, TEXT_MAX);
            mem::poke(obj + 8, at);
        }
        radio.mark_changed(0x0001_0001);
        info(&format!("station: label {label:?} (text object {obj:#x})"));
    }

    /// Log once if the label cannot be set (the wheel then shows the donor's name).
    pub fn label_missing() {
        warn("station: the name text was not found; the wheel shows the station under its placeholder name");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn station_copy_points_at_itself_and_is_reset() {
        let mut t = [0xabu8; ST_SIZE];
        t[ST_SOUND_ID..ST_SOUND_ID + 2].copy_from_slice(&0x23u16.to_le_bytes());
        let page = 0x7ff0_1234_0000usize;
        let s = make_station(&t, page);
        let q = |at: usize| u64::from_le_bytes(s[at..at + 8].try_into().unwrap());
        assert_eq!(q(0), page as u64);
        assert_eq!(q(0x18), (page + 0x20) as u64);
        assert_eq!(q(0x268), (page + 0x270) as u64);
        assert_eq!(q(ST_ASSET), (page + ASSET_AT) as u64);
        assert_eq!(u16::from_le_bytes([s[8], s[9]]), 0xffff, "no sound id until the game gives one");
        assert!(s[0x20..0x120].iter().all(|&b| b == 0));
        assert_eq!(q(0x3a0), 0xbff0_0000_0000_0000);
        assert_eq!(u32::from_le_bytes(s[0x61c..0x620].try_into().unwrap()), u32::MAX);
        assert_eq!(s[0x660], 0xab, "everything else is the template's");
    }

    #[test]
    fn asset_copy_has_our_hash_and_nothing_to_play() {
        let mut a = [0x11u8; AS_MAX];
        a[0x90..0x95].copy_from_slice(&[0x10, 0x00, 0xa0, 0xaa, 0xaa]);
        assert_eq!(asset_len(&a), 0x90);
        let o = make_asset(&a, 0xdead_beef);
        assert_eq!(u32::from_le_bytes(o[8..12].try_into().unwrap()), 0xdead_beef);
        assert!(o[0x18..0x2c].iter().all(|&b| b == 0));
        assert_eq!(u32::from_le_bytes(o[0x2c..0x30].try_into().unwrap()), u32::MAX);
        assert_eq!(u32::from_le_bytes(o[0x14..0x18].try_into().unwrap()), u32::MAX);
        assert!(o[0x30..].iter().all(|&b| b == 0));
        assert_eq!(o[0..8], a[0..8]);
    }

    #[test]
    fn text_buffers_are_terminated_and_cut_on_characters() {
        let b = text_buffer("Rádio");
        assert_eq!(&b[..6], "Rádio".as_bytes());
        assert_eq!(b[6], 0);
        let long = "é".repeat(200);
        let b = text_buffer(&long);
        assert_eq!(b[TEXT_MAX - 1], 0);
        let n = b.iter().position(|&x| x == 0).unwrap();
        assert!(std::str::from_utf8(&b[..n]).is_ok());
        assert_ne!(our_hash(), TEMPLATE_HASH);
        assert_ne!(our_hash(), UI_DONOR_HASH);
    }
}
