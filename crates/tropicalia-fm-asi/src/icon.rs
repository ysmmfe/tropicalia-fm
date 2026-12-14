//! The station's icon on the wheel, and the album cover in its place (`album_art = true`).
//!
//! A wheel row's icon is a 64-bit asset key; the game resolves it to a texture slot (16-byte entries, +0 = texture)
//! and draws that texture's view (+0x28 -> descriptor record at +0x18). Our row gets the icon key of a station that
//! is never on the wheel (the donor); once the game has streamed that icon into its slot, the slot gets a texture of
//! ours, made with the game's own texture creation over 256 x 256 RGBA8 pixels in a buffer of ours (linear rows).
//!
//! Covers: each cover gets its own buffer and texture; the stable texture in the slot is pointed at the cover's
//! descriptor record (one aligned pointer write), so a draw already submitted keeps its old record. Covers are kept
//! for when they come back (the next song of an album); past `MAX_COVERS` the one shown longest ago is reused.
//!
//! The game can let go of the slot (loading a save does): then nothing made before is used again, and a new texture
//! goes in once the icon is streamed back in.

use crate::game::addr::*;
use crate::game::mem::{self, follow, read_ptr};
use crate::game::radio::Radio;
use crate::logging::{info, warn};
use std::time::{Duration, Instant};

const MAX_COVERS: usize = 32;
const COVER_EVERY: Duration = Duration::from_millis(250);
/// Every buffer handed to the game's functions is this big and zeroed: a function that writes further than we know
/// stays inside it.
const SPARE: usize = 256;

struct Cover {
    hash: u64,
    buf: usize,
    tex: usize,
    used: u64,
}

pub struct Icon {
    image: usize,
    pixels: usize,
    published: usize,
    game_texture: usize,
    texture: usize,
    record: usize,
    left: usize,
    covers: Vec<Cover>,
    uses: u64,
    want: Option<Option<(u64, Vec<u8>)>>,
    shown: Option<u64>,
    last_cover: Option<Instant>,
    off: bool,
}

/// Make the game's per-thread block for this thread if it has none (once per thread).
fn tls_ready(image: usize) {
    thread_local! { static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let array: usize;
    // SAFETY: reads this thread's TLS array pointer from the TEB (gs:[0x58] on x64 Windows).
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
    let index = mem::read_u32(image + TLS_INDEX).unwrap_or(0) as usize;
    let block = read_ptr(array + 8 * index).unwrap_or(0);
    if block == 0 || mem::read::<1>(block + 8).is_none_or(|b| b[0] == 0) {
        // SAFETY: the game's TLS init for the calling thread, no arguments (build 1.0.2.1).
        let init: unsafe extern "system" fn() -> usize = unsafe { std::mem::transmute(image + FN_TLS_INIT) };
        unsafe { init() };
    }
}

fn alloc(len: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE};
    // SAFETY: a fresh allocation of ours.
    let p = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
    (!p.is_null()).then_some(p as usize)
}

impl Icon {
    /// Prepare our pixels and give our wheel row the donor's icon key. The texture follows in `keep`.
    pub fn install(radio: &Radio, our_hash: u32) -> Result<Icon, String> {
        let image = radio.image;
        let px = crate::picture::station_icon().ok_or("the built-in icon did not decode")?;
        tls_ready(image);
        let mut d3d = [0u32; SPARE / 4];
        let mut desc = [0u8; SPARE];
        desc[..ICON_DESC.len()].copy_from_slice(&ICON_DESC);
        // SAFETY: the game's description function with buffers larger than it writes (64 bytes).
        let to_d3d: unsafe extern "system" fn(u64, u64, u64, u64) -> u64 =
            unsafe { std::mem::transmute(image + FN_D3D_DESC) };
        unsafe { to_d3d(d3d.as_mut_ptr() as u64, desc.as_mut_ptr() as u64, ICON_BIND, 1) };
        if d3d[11] != 0x100 {
            return Err(format!("unexpected texture layout {:#x}; no custom icon", d3d[11]));
        }
        let row = radio.ui_row(our_hash).ok_or("our wheel row is missing")?;
        let pixels = alloc(ICON_BYTES).ok_or("no memory for the icon")?;
        // SAFETY: our own buffer of ICON_BYTES; the row is the game's UI entry we own (+8 = icon key).
        unsafe {
            std::ptr::copy_nonoverlapping(px.as_ptr(), pixels as *mut u8, ICON_BYTES);
            mem::poke(row + UI_ICON, DONOR_ICON_KEY);
        }
        radio.mark_changed(0x0001_0001);
        info("icon: our row shows the donor icon key; our texture goes in once the wheel loads it");
        Ok(Icon {
            image,
            pixels,
            published: 0,
            game_texture: 0,
            texture: 0,
            record: 0,
            left: 0,
            covers: Vec::new(),
            uses: 0,
            want: None,
            shown: None,
            last_cover: None,
            off: false,
        })
    }

    /// Show this cover (`hash`, 256 x 256 RGBA8), or the station icon again (None).
    pub fn show(&mut self, cover: Option<(u64, Vec<u8>)>) {
        if cover.as_ref().is_none_or(|(_, p)| p.len() == ICON_BYTES) {
            self.want = Some(cover);
        }
    }

    /// The cover on the wheel or about to be (None: the station icon).
    pub fn target(&self) -> Option<u64> {
        match &self.want {
            Some(w) => w.as_ref().map(|(h, _)| *h),
            None => self.shown,
        }
    }

    /// The donor icon's slot entry and the texture in it, once the game has loaded it.
    fn donor_entry(&self) -> Option<(usize, usize)> {
        // SAFETY: the game's asset lookup (build 1.0.2.1), read-only.
        let lookup: unsafe extern "system" fn(u64) -> usize =
            unsafe { std::mem::transmute(self.image + FN_ASSET_LOOKUP) };
        let reg = unsafe { lookup(DONOR_ICON_KEY) };
        let index = mem::read_ptr(reg).filter(|_| reg > 0xffff)? >> 48;
        let slots = follow(self.image + TEXTURE_SLOTS)?;
        let entry = slots + 16 * index;
        let tex = read_ptr(entry)?;
        (index != 0 && tex != 0).then_some((entry, tex))
    }

    fn create_over(&mut self, buf: usize) -> usize {
        let mut desc = [0u8; SPARE];
        desc[..ICON_DESC.len()].copy_from_slice(&ICON_DESC);
        let mut placement = [0u8; SPARE];
        placement[0x10..0x18].copy_from_slice(&(buf as u64).to_le_bytes());
        placement[0x18..0x20].copy_from_slice(&(ICON_BYTES as u64).to_le_bytes());
        let mut clear = [0u8; SPARE];
        // SAFETY: the game's texture creation (build 1.0.2.1) with buffers larger than it uses; the pixels are ours
        // and stay allocated for the life of the process.
        let create: unsafe extern "system" fn(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) -> u64 =
            unsafe { std::mem::transmute(self.image + FN_CREATE_TEXTURE) };
        (unsafe {
            create(
                DONOR_ICON_KEY,
                desc.as_mut_ptr() as u64,
                1,
                2,
                placement.as_mut_ptr() as u64,
                ICON_BIND,
                0,
                clear.as_mut_ptr() as u64,
                0,
                0,
            )
        }) as usize
    }

    fn record_of(texture: usize) -> usize {
        follow(texture + TEX_VIEW).and_then(|v| read_ptr(v + VIEW_RECORD)).unwrap_or(0)
    }

    /// Forget every texture we made (the game let go of the slot; it may free them or reuse their addresses).
    fn forget(&mut self) {
        let shown = self.shown.and_then(|h| self.covers.iter().find(|c| c.tex != 0 && c.hash == h));
        if self.want.is_none() {
            if let Some(c) = shown {
                let mut px = vec![0u8; ICON_BYTES];
                // SAFETY: the cover's buffer is ours and holds ICON_BYTES.
                unsafe { std::ptr::copy_nonoverlapping(c.buf as *const u8, px.as_mut_ptr(), ICON_BYTES) };
                self.want = Some(Some((c.hash, px)));
            }
        }
        for c in &mut self.covers {
            c.hash = 0;
            c.tex = 0;
        }
        self.published = 0;
        self.texture = 0;
        self.record = 0;
        self.left = 0;
        self.shown = None;
    }

    /// Put the wanted cover into a texture of its own; returns its descriptor record (0: the station icon).
    fn take_cover(&mut self) -> Option<usize> {
        if self.last_cover.is_some_and(|t| t.elapsed() < COVER_EVERY) {
            return None;
        }
        let want = self.want.take()?;
        self.last_cover = Some(Instant::now());
        let Some((hash, px)) = want else {
            self.shown = None;
            return Some(self.record);
        };
        self.uses += 1;
        let now = self.uses;
        if let Some(c) = self.covers.iter_mut().find(|c| c.tex != 0 && c.hash == hash) {
            c.used = now;
            self.shown = Some(hash);
            return Some(Self::record_of(c.tex));
        }
        let on_wheel = self.shown.and_then(|h| self.covers.iter().find(|c| c.hash == h)).map(|c| c.tex);
        let i = if let Some(i) = self.covers.iter().position(|c| c.tex == 0) {
            i
        } else if self.covers.len() < MAX_COVERS {
            self.covers.push(Cover { hash: 0, buf: alloc(ICON_BYTES)?, tex: 0, used: 0 });
            self.covers.len() - 1
        } else {
            let (i, _) =
                self.covers.iter().enumerate().filter(|(_, c)| Some(c.tex) != on_wheel).min_by_key(|(_, c)| c.used)?;
            i
        };
        let buf = self.covers[i].buf;
        self.covers[i].hash = 0;
        self.covers[i].tex = 0;
        // SAFETY: our own buffer of ICON_BYTES, not the one on the wheel.
        unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), buf as *mut u8, ICON_BYTES) };
        let t = self.create_over(buf);
        let rec = if t != 0 { Self::record_of(t) } else { 0 };
        if rec == 0 {
            info("icon: cover texture not ready; the wheel keeps what it shows");
            return None;
        }
        self.covers[i] = Cover { hash, buf, tex: t, used: now };
        self.shown = Some(hash);
        Some(rec)
    }

    /// Keep our texture in the donor's slot and the wanted picture on it. Called a few times a second from the main
    /// thread.
    pub fn keep(&mut self) {
        if self.off {
            return;
        }
        tls_ready(self.image);
        let entry = self.donor_entry();
        if self.published != 0 {
            let why = match entry {
                None => Some("the icon's slot was released".to_string()),
                Some((e, _)) if e != self.published => Some("the icon moved to another slot".to_string()),
                Some((_, t)) if t != self.texture => Some(format!("the game put texture {t:#x} in the slot")),
                _ => None,
            };
            if let Some(why) = why {
                self.forget();
                info(&format!("icon: {why}; a new texture goes in once the icon is loaded again"));
                return;
            }
        }
        let Some((e, current)) = entry else { return };
        if self.texture == 0 {
            let t = self.create_over(self.pixels);
            let rec = if t != 0 { Self::record_of(t) } else { 0 };
            if rec == 0 {
                warn("icon: texture creation failed; the station keeps a game icon");
                self.off = true;
                return;
            }
            self.texture = t;
            self.record = rec;
            self.left = rec;
            self.last_cover = Some(Instant::now()); // the base goes up alone first
            info(&format!("icon: texture {t:#x} made over our pixels"));
        }
        if let Some(rec) = self.take_cover() {
            // write the view only while it still holds what we left there; anything else: the game is taking the
            // texture down, never write it again
            if self.left != 0 {
                if let Some(view) = follow(self.texture + TEX_VIEW) {
                    if read_ptr(view + VIEW_RECORD) == Some(self.left) {
                        if rec != 0 && rec != self.left {
                            // SAFETY: one aligned pointer write in the view of our own texture.
                            unsafe { mem::poke(view + VIEW_RECORD, rec) };
                            self.left = rec;
                        }
                    } else {
                        self.left = 0;
                        info("icon: our texture's view changed under us; not writing to it again");
                    }
                }
            }
        }
        if self.published == 0 {
            self.game_texture = current;
            // SAFETY: the slot entry's texture pointer (one aligned write), found through the game's lookup.
            unsafe { mem::poke(e, self.texture) };
            self.published = e;
            info(&format!("icon: slot {e:#x}: texture {current:#x} -> ours"));
        }
    }
}
