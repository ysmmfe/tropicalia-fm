//! Finding the game image in the process and identifying its build. Read-only.
//!
//! PC runtimes map the console game's executable image as a large module (for example `<runtime>-image-<hash>.dll`)
//! or as the process's own executable. The supported build (1.0.2.1) is recognised by its PE header timestamp and,
//! once the hooks exist, by the exact bytes at the addresses they patch (`fingerprints`), so a runtime that rewrites
//! the header still works and any other build is left alone.

pub mod addr;
pub mod mem;
pub mod radio;

use std::fmt;

/// PE `TimeDateStamp` of the supported build, 1.0.2.1.
pub const BUILD_TIMESTAMP: u32 = 0x6af7_83d4;
/// The game image is far larger than any runtime or system DLL.
const MIN_IMAGE_SIZE: usize = 16 << 20;

#[derive(Debug, Clone)]
pub struct Image {
    pub name: String,
    pub base: usize,
    pub size: usize,
    pub timestamp: Option<u32>,
    /// Identified by the bytes at the hooked addresses because the PE timestamp did not match (a runtime that
    /// rewrites the header).
    pub by_code: bool,
}

impl fmt::Display for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {:#x} ({} MB)", self.name, self.base, self.size >> 20)?;
        match self.timestamp {
            _ if self.by_code => write!(f, ", build 1.0.2.1 (by code, PE timestamp {:?})", self.timestamp),
            Some(BUILD_TIMESTAMP) => write!(f, ", build 1.0.2.1"),
            Some(t) => write!(f, ", PE timestamp {t:#x}"),
            None => write!(f, ", no PE header"),
        }
    }
}

/// The candidate modules for the game image, largest first.
pub fn candidates(modules: &[crate::win::Module]) -> Vec<&crate::win::Module> {
    let mut c: Vec<_> = modules.iter().filter(|m| m.size >= MIN_IMAGE_SIZE).collect();
    c.sort_by_key(|m| std::cmp::Reverse(m.size));
    c
}

/// The build's code where the plugin hooks it: the stream player's vtable slot holds the game's frame generator
/// (or already our hook, which only this plugin installs). Identifies the build when a runtime rewrote the header.
fn code_matches(base: usize, size: usize) -> bool {
    if addr::VT_STREAM_PLAYER + 8 > size {
        return false;
    }
    mem::read_ptr(base + addr::VT_STREAM_PLAYER) == Some(base + addr::FN_GENERATE)
}

/// The supported game image, or why there is none.
pub fn locate() -> Result<Image, String> {
    let modules = crate::win::modules();
    let found = candidates(&modules);
    if found.is_empty() {
        let mut biggest: Vec<_> = modules.iter().collect();
        biggest.sort_by_key(|m| std::cmp::Reverse(m.size));
        let top: Vec<String> = biggest.iter().take(3).map(|m| format!("{} ({} KB)", m.name, m.size >> 10)).collect();
        return Err(format!(
            "no module large enough to be the game image ({} modules; largest: {})",
            modules.len(),
            top.join(", ")
        ));
    }
    let mut seen = Vec::new();
    for m in found {
        let mut img = Image {
            name: m.name.clone(),
            base: m.base,
            size: m.size,
            timestamp: mem::pe_timestamp(m.base),
            by_code: false,
        };
        if img.timestamp == Some(BUILD_TIMESTAMP) {
            return Ok(img);
        }
        if code_matches(m.base, m.size) {
            img.by_code = true;
            return Ok(img);
        }
        seen.push(img.to_string());
    }
    Err(format!("no supported build (1.0.2.1) among: {}", seen.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::Module;

    #[test]
    fn only_large_modules_are_candidates_largest_first() {
        let m = |name: &str, size: usize| Module { name: name.into(), path: String::new(), base: 0x1000, size };
        let list = [m("kernel32.dll", 1 << 20), m("runtime-image-a.dll", 200 << 20), m("big.dll", 20 << 20)];
        let c: Vec<_> = candidates(&list).into_iter().map(|m| m.name.as_str()).collect();
        assert_eq!(c, ["runtime-image-a.dll", "big.dll"]);
    }

    #[test]
    fn image_identified_by_code_says_so() {
        let img = Image { name: "g".into(), base: 0x10000, size: 300 << 20, timestamp: Some(1), by_code: true };
        assert!(img.to_string().contains("by code"));
    }

    #[test]
    fn image_description_names_the_build() {
        let img = Image {
            name: "g".into(),
            base: 0x10000,
            size: 300 << 20,
            timestamp: Some(BUILD_TIMESTAMP),
            by_code: false,
        };
        assert_eq!(img.to_string(), "g at 0x10000 (300 MB), build 1.0.2.1");
    }
}
