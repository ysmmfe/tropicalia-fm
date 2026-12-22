//! What the log says about the environment the plugin was loaded into, so a report from a setup nobody tested
//! (another `.asi` loader or runtime) shows how we were loaded without asking the reporter anything.
//! Read-only, and pure apart from `log_environment`, so the formatting is unit-tested.

use crate::win::Module;

/// Most modules listed, so a very crowded process does not flood the log.
const MAX_LISTED: usize = 40;

/// Modules that are not part of Windows: the loader, other plugins, the runtime and the game image. A module counts
/// as Windows' own when its path is inside `windows_dir` (case-insensitive).
pub fn third_party<'a>(modules: &'a [Module], windows_dir: &str) -> Vec<&'a Module> {
    let win = windows_dir.trim_end_matches(['\\', '/']).to_ascii_lowercase();
    modules
        .iter()
        .filter(|m| {
            let path = m.path.to_ascii_lowercase();
            win.is_empty() || m.path.is_empty() || !(path == win || path.starts_with(&format!("{win}\\")))
        })
        .collect()
}

/// One line per fact: the host executable, where the plugin sits, and the non-Windows modules in the process.
pub fn environment_lines(host: &str, plugin: &str, modules: &[Module], windows_dir: &str) -> Vec<String> {
    let mut lines = vec![format!("environment: host process {host}"), format!("environment: plugin file {plugin}")];
    let others = third_party(modules, windows_dir);
    lines.push(format!("environment: {} modules, {} outside Windows:", modules.len(), others.len()));
    for m in others.iter().take(MAX_LISTED) {
        let shown = if m.path.is_empty() { &m.name } else { &m.path };
        lines.push(format!("environment:   {shown} at {:#x} ({} KB)", m.base, m.size >> 10));
    }
    if others.len() > MAX_LISTED {
        lines.push(format!("environment:   ... and {} more", others.len() - MAX_LISTED));
    }
    lines
}

/// Writes the environment to the log. Called at start-up and again once the game image is found: a loader may run
/// the plugin before the runtime and the game are mapped, and the first block would miss them.
pub fn log_environment(when: &str) {
    crate::logging::info(&format!("environment: {when}"));
    let host = crate::win::host_exe().map(|p| p.display().to_string()).unwrap_or_else(|| "unknown".into());
    let plugin = crate::win::module_path().map(|p| p.display().to_string()).unwrap_or_else(|| "unknown".into());
    let windows_dir = std::env::var("SystemRoot").unwrap_or_default();
    for line in environment_lines(&host, &plugin, &crate::win::modules(), &windows_dir) {
        crate::logging::info(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(name: &str, path: &str, size: usize) -> Module {
        Module { name: name.into(), path: path.into(), base: 0x1000, size }
    }

    #[test]
    fn windows_modules_are_left_out_case_insensitively() {
        let list = [
            module("ntdll.dll", r"C:\WINDOWS\SYSTEM32\ntdll.dll", 2 << 20),
            module("loader.dll", r"C:\Users\x\AppData\Local\Loader\loader.dll", 1 << 20),
            module("tropicalia-fm.asi", r"C:\Users\x\AppData\Local\Loader\mods\tropicalia-fm.asi", 4 << 20),
        ];
        let names: Vec<_> = third_party(&list, r"C:\Windows").into_iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["loader.dll", "tropicalia-fm.asi"]);
    }

    #[test]
    fn a_folder_that_only_starts_with_the_windows_path_is_not_windows() {
        let list = [module("a.dll", r"C:\Windows.old\a.dll", 1 << 10)];
        assert_eq!(third_party(&list, r"C:\Windows").len(), 1);
    }

    #[test]
    fn unknown_paths_are_kept_and_an_unknown_windows_dir_keeps_everything() {
        let list = [module("x.dll", "", 1 << 10), module("y.dll", r"C:\Windows\y.dll", 1 << 10)];
        assert_eq!(third_party(&list, r"C:\Windows").len(), 1);
        assert_eq!(third_party(&list, "").len(), 2);
    }

    #[test]
    fn report_names_host_plugin_and_lists_modules_with_a_cap() {
        let many: Vec<Module> =
            (0..50).map(|i| module(&format!("m{i}.dll"), &format!(r"D:\g\m{i}.dll"), 1 << 20)).collect();
        let lines = environment_lines(r"D:\g\game.exe", r"D:\g\mods\tropicalia-fm.asi", &many, r"C:\Windows");
        assert!(lines[0].contains(r"D:\g\game.exe"));
        assert!(lines[1].contains("tropicalia-fm.asi"));
        assert!(lines[2].contains("50 modules, 50 outside Windows"));
        assert_eq!(lines.len(), 3 + MAX_LISTED + 1);
        assert!(lines.last().unwrap().contains("and 10 more"));
    }
}
