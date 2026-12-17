//! Platform-independent core of Tropicália FM.
//!
//! Everything here is plain, safe Rust with no Windows or game dependencies, so it is unit-tested on any OS
//! (including the Linux CI job). The ASI plugin (`crates/tropicalia-fm-asi`) owns every `unsafe` block, hook and
//! Windows API call and asks this crate for decisions.
#![forbid(unsafe_code)]

pub mod config;
pub mod dsp;
pub mod hash;
pub mod keys;
pub mod playback;
pub mod recap;
pub mod route;
pub mod tempo;
