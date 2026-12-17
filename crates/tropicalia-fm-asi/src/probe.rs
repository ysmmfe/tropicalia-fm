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
            let mut head = format!(
                "Tropicalia FM {} probe, game build 1.0.2.1\n{all} class names in the type information, {} listed\n\n",
                env!("CARGO_PKG_VERSION"),
                names.len()
            );
            for n in &names {
                head.push_str(n);
                head.push('\n');
            }
            head.push_str("\n--- the player's vehicle, each time it changes ---\n");
            append(&head);
            info(&format!("probe: {} class names written to {FILE}", names.len()));
            let mut last = 0usize;
            let mut seen = 0;
            while seen < MAX_VEHICLES {
                std::thread::sleep(Duration::from_secs(2));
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
