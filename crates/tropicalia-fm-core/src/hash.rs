//! The game's 32-bit name hash (Bob Jenkins' one-at-a-time, over the lower-cased bytes). Stations and text entries are
//! keyed by it.

pub fn joaat(text: &str) -> u32 {
    let mut h: u32 = 0;
    for b in text.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

#[cfg(test)]
mod tests {
    use super::joaat;

    #[test]
    fn matches_published_values() {
        // values from the hash's public definition and widely published game hashes
        assert_eq!(joaat(""), 0);
        assert_eq!(joaat("a"), 0xca2e_9442);
        assert_eq!(
            joaat("The quick brown fox jumps over the lazy dog"),
            joaat("THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG")
        );
        assert_eq!(joaat("adder"), 0xb779_a091);
    }
}
