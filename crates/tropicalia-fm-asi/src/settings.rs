//! The validated settings, read once per process from `tropicalia-fm.toml` next to the plugin.

use std::sync::OnceLock;
use tropicalia_fm_core::config::{self, Config};

static SETTINGS: OnceLock<Config> = OnceLock::new();

pub fn get() -> &'static Config {
    SETTINGS.get_or_init(|| {
        let path = crate::win::module_dir().join(config::FILE_NAME);
        let text = std::fs::read_to_string(&path).ok();
        if text.is_none() {
            crate::logging::info(&format!("settings: no {} found; using the defaults", config::FILE_NAME));
        }
        let loaded = config::load(text.as_deref());
        for d in &loaded.diagnostics {
            crate::logging::warn(&d.to_string());
        }
        loaded.config
    })
}
