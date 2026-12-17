//! Keyboard key names used in the settings file, and the edge detection of key presses.
//!
//! Names are matched without regard to case. Supported: `A`-`Z`, `0`-`9`, `F1`-`F12`, `Numpad0`-`Numpad9`,
//! `NumpadAdd`, `NumpadSubtract`, `Left`, `Right`, `Up`, `Down`, `PageUp`, `PageDown`, `Home`, `End`, `Insert`,
//! `Delete`, `[`, `]`, `;`, `,`, `.`, `-`, `=`. `none` (or an empty string) turns the key off.
//!
//! The values are Windows virtual-key codes, which the plugin passes to `GetAsyncKeyState`.

/// A key name that is not in the list above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownKey;

/// A virtual-key code.
pub type Vk = u8;

/// The key a name stands for. `Ok(None)` is "no key" (turned off); `Err` is an unknown name.
pub fn parse(name: &str) -> Result<Option<Vk>, UnknownKey> {
    let n = name.trim().to_ascii_lowercase();
    let vk = match n.as_str() {
        "" | "none" | "off" => return Ok(None),
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "numpadadd" => 0x6B,
        "numpadsubtract" => 0x6D,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "[" => 0xDB,
        "]" => 0xDD,
        _ => {
            let b = n.as_bytes();
            match b {
                [c @ b'a'..=b'z'] => c.to_ascii_uppercase(),
                [c @ b'0'..=b'9'] => *c,
                _ => {
                    if let Some(d) = n.strip_prefix("numpad").and_then(|d| d.parse::<u8>().ok()).filter(|d| *d <= 9) {
                        0x60 + d
                    } else if let Some(f) =
                        n.strip_prefix('f').and_then(|d| d.parse::<u8>().ok()).filter(|f| (1..=12).contains(f))
                    {
                        0x70 + f - 1
                    } else {
                        return Err(UnknownKey);
                    }
                }
            }
        }
    };
    Ok(Some(vk))
}

/// Turns the pressed state of a set of keys into one event per press (a held key fires once).
#[derive(Debug, Clone)]
pub struct Edges {
    last: Vec<bool>,
}

impl Edges {
    pub fn new(n: usize) -> Edges {
        Edges { last: vec![false; n] }
    }

    /// Indexes of the keys that went down since the last call.
    pub fn feed(&mut self, down: &[bool]) -> Vec<usize> {
        let mut out = Vec::new();
        for (i, &d) in down.iter().enumerate().take(self.last.len()) {
            if d && !self.last[i] {
                out.push(i);
            }
            self.last[i] = d;
        }
        out
    }

    /// Forget what was held (the game lost focus): the next press counts again.
    pub fn reset(&mut self) {
        self.last.iter_mut().for_each(|d| *d = false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_virtual_keys() {
        assert_eq!(parse("F8"), Ok(Some(0x77)));
        assert_eq!(parse(" f12 "), Ok(Some(0x7B)));
        assert_eq!(parse("Numpad4"), Ok(Some(0x64)));
        assert_eq!(parse("numpad0"), Ok(Some(0x60)));
        assert_eq!(parse("m"), Ok(Some(b'M')));
        assert_eq!(parse("7"), Ok(Some(b'7')));
        assert_eq!(parse("PageUp"), Ok(Some(0x21)));
        assert_eq!(parse("]"), Ok(Some(0xDD)));
        assert_eq!(parse("none"), Ok(None));
        assert_eq!(parse(""), Ok(None));
    }

    #[test]
    fn unknown_names_are_errors() {
        for bad in ["F13", "F0", "Numpad10", "ctrl", "ab", "Enter"] {
            assert_eq!(parse(bad), Err(UnknownKey), "{bad}");
        }
    }

    #[test]
    fn a_held_key_fires_once() {
        let mut e = Edges::new(3);
        assert!(e.feed(&[false, false, false]).is_empty());
        assert_eq!(e.feed(&[true, false, true]), vec![0, 2]);
        assert!(e.feed(&[true, false, true]).is_empty());
        assert_eq!(e.feed(&[true, true, false]), vec![1]);
        e.reset();
        assert_eq!(e.feed(&[true, false, false]), vec![0]);
    }
}
