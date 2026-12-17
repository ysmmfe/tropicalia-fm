//! Diagnostic probe (`[diagnostics] probe = true`): a read-only look at the game that writes
//! `tropicalia-fm-probe.txt`. It lists the class names the game carries (from its run-time type information) that
//! concern vehicles, lights, characters, animation and the user interface, and describes the vehicle the player is in.
//! Nothing is changed in the game and nothing personal is recorded.

/// A mangled type name (`.?AVName@Scope@@`) as `Scope::Name`; `None` for anything that is not a plain class or struct
/// name (templates and the like stay out of the list).
pub fn demangle(raw: &str) -> Option<String> {
    let body = raw.strip_prefix(".?AV").or_else(|| raw.strip_prefix(".?AU"))?;
    let body = body.strip_suffix("@@")?;
    if body.is_empty() || body.contains('?') || !body.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let mut parts: Vec<&str> = body.split('@').collect();
    if parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    parts.reverse();
    Some(parts.join("::"))
}

/// Words in a class name that make it worth listing.
const KEYWORDS: &[&str] = &[
    "vehicle",
    "car",
    "headlight",
    "light",
    "neon",
    "emissive",
    "indicator",
    "dashboard",
    "radio",
    "ped",
    "player",
    "passenger",
    "seat",
    "steer",
    "anim",
    "clip",
    "gesture",
    "dance",
    "hud",
    "ui",
    "scaleform",
    "flash",
    "menu",
    "pause",
    "widget",
    "overlay",
    "notification",
    "subtitle",
    "text",
    "font",
    "beat",
    "audio",
    "music",
    "weather",
    "time",
    "district",
    "location",
    "region",
    "zone",
    "map",
    "waypoint",
    "blip",
];

/// Whether a class name matches one of the keywords as a word part (camel-case words, underscores), so `Ped` matches
/// `CPed` and `PedManager` but not `Speed`.
pub fn interesting(name: &str) -> bool {
    let mut words = Vec::new();
    for part in name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cur = String::new();
        let chars: Vec<char> = part.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            let boundary = c.is_ascii_uppercase()
                && i > 0
                && (chars[i - 1].is_ascii_lowercase() || chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase()));
            if boundary && !cur.is_empty() {
                words.push(std::mem::take(&mut cur).to_ascii_lowercase());
            }
            cur.push(c);
        }
        if !cur.is_empty() {
            words.push(cur.to_ascii_lowercase());
        }
    }
    words.iter().any(|w| KEYWORDS.contains(&w.as_str()))
}

/// Words that make a text found in the game's image worth listing (asset, UI and light names).
const STRING_KEYWORDS: &[&str] = &[
    "headlight",
    "taillight",
    "brakelight",
    "brake_light",
    "head_light",
    "tail_light",
    "neon",
    "emissive",
    "indicator",
    "dashboard",
    "siren",
    "hud",
    "scaleform",
    ".gfx",
    "pause_menu",
    "pausemenu",
    "minimap",
    "nowplaying",
    "now_playing",
    "radio_wheel",
    "radiowheel",
    "vehicle_light",
    "vehiclelight",
    "lightstate",
    "light_state",
    "bobbing",
    "headbob",
    "head_bob",
    "steeringwheel",
    "steering_wheel",
    "drum",
    "dance",
    "singalong",
    "sing_along",
    "lipsync",
];

/// Whether a text found in the image is worth listing: 6 to 96 printable characters containing a keyword.
pub fn interesting_string(s: &str) -> bool {
    (6..=96).contains(&s.len()) && {
        let l = s.to_ascii_lowercase();
        STRING_KEYWORDS.iter().any(|k| l.contains(k))
    }
}

#[cfg(windows)]
pub use live::spawn;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::game::mem::{copy_out, read, read_ptr, read_u32};
    use crate::game::radio::Radio;
    use crate::logging::{info, warn};
    use std::fmt::Write as _;
    use std::time::Duration;

    const FILE: &str = "tropicalia-fm-probe.txt";
    const MAX_NAMES: usize = 6000;
    const MAX_VEHICLES: usize = 40;
    const MAX_SNAPSHOTS: u32 = 40;
    const CHUNK: usize = 1 << 20;

    fn path() -> std::path::PathBuf {
        crate::win::module_dir().join(FILE)
    }

    fn append(text: &str) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) {
            let _ = f.write_all(text.as_bytes());
        }
    }

    /// Texts in the image that match the string keywords, sorted and without duplicates.
    fn scan_strings(image: usize, size: usize) -> Vec<String> {
        let mut found = std::collections::BTreeSet::new();
        let mut buf = vec![0u8; CHUNK + 128];
        let mut at = 0usize;
        while at < size && found.len() < MAX_NAMES {
            let want = (CHUNK + 128).min(size - at);
            let got = copy_out(image + at, &mut buf[..want]);
            let data = &buf[..got];
            let mut i = 0;
            while i < data.len().min(CHUNK) {
                if (0x20..0x7f).contains(&data[i]) {
                    let mut e = i;
                    while e < data.len() && (0x20..0x7f).contains(&data[e]) && e - i < 96 {
                        e += 1;
                    }
                    if let Some(t) = std::str::from_utf8(&data[i..e]).ok().filter(|t| interesting_string(t)) {
                        found.insert(t.to_string());
                    }
                    i = e.max(i + 1);
                } else {
                    i += 1;
                }
            }
            at += CHUNK;
        }
        found.into_iter().collect()
    }

    /// Every class name in the image's type information that matches the keywords, sorted.
    fn scan_names(image: usize, size: usize) -> (usize, Vec<String>) {
        let mut all = 0usize;
        let mut found = std::collections::BTreeSet::new();
        let mut buf = vec![0u8; CHUNK + 256];
        let mut at = 0usize;
        while at < size {
            let want = (CHUNK + 256).min(size - at);
            let got = copy_out(image + at, &mut buf[..want]);
            let data = &buf[..got];
            let mut i = 0;
            while i + 4 < data.len() {
                if &data[i..i + 3] == b".?A" && (data[i + 3] == b'V' || data[i + 3] == b'U') {
                    let end = data[i..].iter().take(200).position(|&b| b == 0).map(|n| i + n);
                    if let Some(e) = end {
                        if let Some(n) = std::str::from_utf8(&data[i..e]).ok().and_then(demangle) {
                            all += 1;
                            if interesting(&n) {
                                found.insert(n);
                            }
                        }
                        i = e;
                        continue;
                    }
                }
                i += 1;
            }
            at += CHUNK;
        }
        (all, found.into_iter().take(MAX_NAMES).collect())
    }

    fn cstr(addr: usize) -> Option<String> {
        let mut b = [0u8; 160];
        let n = copy_out(addr, &mut b);
        let end = b[..n].iter().position(|&c| c == 0)?;
        std::str::from_utf8(&b[..end]).ok().map(str::to_string)
    }

    /// The class of the object whose vtable is `vtable`, and its base classes, from the complete object locator
    /// that precedes the vtable.
    fn class_of(image: usize, vtable: usize) -> Option<(String, Vec<String>)> {
        let col = read_ptr(vtable.checked_sub(8)?)?;
        if read_u32(col)? != 1 {
            return None;
        }
        let name = |rva: u32| cstr(image + rva as usize + 0x10).and_then(|r| demangle(&r));
        let own = name(read_u32(col + 12)?)?;
        let chd = image + read_u32(col + 16)? as usize;
        let n = read_u32(chd + 8)?.min(32) as usize;
        let array = image + read_u32(chd + 12)? as usize;
        let bases = (1..n)
            .filter_map(|i| read_u32(array + i * 4).and_then(|bcd| read_u32(image + bcd as usize)).and_then(name))
            .collect();
        Some((own, bases))
    }

    /// Numpad * (any window: it is a development aid).
    fn snapshot_key_down() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        // SAFETY: a read-only query of a key's state.
        unsafe { GetAsyncKeyState(0x6A) < 0 }
    }

    /// The vehicle object and the heap objects its first fields point to, to compare snapshots taken in different
    /// vehicle states (lights on or off, indicators, handbrake, moving) and find the fields that change.
    fn snapshot(image: usize, radio: Radio, n: u32) -> String {
        let mut s = format!("\n=== snapshot {n} ===\n");
        let Some(v) = radio.player_vehicle() else {
            s.push_str("(on foot)\n");
            return s;
        };
        let class = read_ptr(v).and_then(|vt| class_of(image, vt));
        let _ = writeln!(s, "vehicle {v:#x} class {:?}", class.map(|c| c.0));
        s.push_str(&hex(v, 0x800));
        for i in 0..0x80usize {
            let Some(p) = read_ptr(v + i * 8) else { continue };
            // a heap object: not inside the image, not a small number
            if p > 0xffff_ffff && !(image..image + (1 << 30)).contains(&p) && read::<8>(p).is_some() {
                let _ = writeln!(s, "  field +{:#x} -> {p:#x}", i * 8);
                s.push_str(&hex(p, 0x100));
            }
        }
        s
    }

    fn hex(addr: usize, len: usize) -> String {
        let mut s = String::new();
        let mut buf = vec![0u8; len];
        let n = copy_out(addr, &mut buf);
        for (row, chunk) in buf[..n].chunks(16).enumerate() {
            let _ = write!(s, "    +{:04x} ", row * 16);
            for b in chunk {
                let _ = write!(s, "{b:02x} ");
            }
            s.push('\n');
        }
        s
    }

    /// Start the probe on its own thread, once the game's radio exists.
    pub fn spawn(image: usize, size: usize, radio: Radio) {
        let _ = std::thread::Builder::new().name("tropicalia-fm probe".into()).spawn(move || {
            let _ = std::fs::remove_file(path());
            let (all, names) = scan_names(image, size);
            let strings = scan_strings(image, size);
            let mut head = format!(
                "Tropicalia FM {} probe 2, game build 1.0.2.1\n{all} class names in the type information, {} listed\n{} texts matched\n\n",
                env!("CARGO_PKG_VERSION"),
                names.len(),
                strings.len()
            );
            for n in &names {
                head.push_str(n);
                head.push('\n');
            }
            head.push_str("\n--- texts in the game ---\n");
            for t in &strings {
                head.push_str(t);
                head.push('\n');
            }
            head.push_str("\n--- the player's vehicle, each time it changes; snapshots on Numpad * ---\n");
            append(&head);
            info(&format!("probe: {} texts and {} class names written to {FILE}", strings.len(), names.len()));
            let mut snaps = 0u32;
            let mut key_was_down = false;
            let mut last = 0usize;
            let mut seen = 0;
            while seen < MAX_VEHICLES && snaps < MAX_SNAPSHOTS {
                std::thread::sleep(Duration::from_millis(100));
                let down = snapshot_key_down();
                if down && !key_was_down {
                    snaps += 1;
                    append(&snapshot(image, radio, snaps));
                    info(&format!("probe: snapshot {snaps} written"));
                }
                key_was_down = down;
                let v = radio.player_vehicle().unwrap_or(0);
                if v == last {
                    continue;
                }
                last = v;
                if v == 0 {
                    append("(on foot)\n");
                    continue;
                }
                seen += 1;
                let vt = read_ptr(v).unwrap_or(0);
                let class = class_of(image, vt);
                let mut t = format!("vehicle object {v:#x}, vtable {:#x}\n", vt.wrapping_sub(image));
                match class {
                    Some((own, bases)) => {
                        let _ = writeln!(t, "  class {own}; bases: {}", bases.join(", "));
                    }
                    None => t.push_str("  class: not readable\n"),
                }
                t.push_str(&hex(v, 0x200));
                if read::<8>(v).is_none() {
                    warn("probe: the vehicle object could not be read");
                }
                append(&t);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_demangled_and_templates_left_out() {
        assert_eq!(demangle(".?AVCVehicle@@").as_deref(), Some("CVehicle"));
        assert_eq!(demangle(".?AVLight@render@game@@").as_deref(), Some("game::render::Light"));
        assert_eq!(demangle(".?AUHeader@@").as_deref(), Some("Header"));
        assert_eq!(demangle(".?AV?$vector@H@std@@"), None);
        assert_eq!(demangle(".?AV@@"), None);
        assert_eq!(demangle("CVehicle"), None);
        assert_eq!(demangle(".?AVno end"), None);
    }

    #[test]
    fn texts_are_listed_by_keyword() {
        assert!(interesting_string("vehicle/headlight_left.mesh"));
        assert!(interesting_string("PAUSE_MENU_PAGE"));
        assert!(!interesting_string("hud"), "too short");
        assert!(!interesting_string("some unrelated text here"));
        assert!(!interesting_string(&format!("hud{}", "x".repeat(100))), "too long");
    }

    #[test]
    fn keywords_match_whole_words_of_a_name() {
        assert!(interesting("CPed"));
        assert!(interesting("game::VehicleLightManager"));
        assert!(interesting("hud_element"));
        assert!(interesting("UIManager"));
        assert!(!interesting("Speed"));
        assert!(!interesting("Allocator"));
        assert!(!interesting("Hash"));
    }
}
