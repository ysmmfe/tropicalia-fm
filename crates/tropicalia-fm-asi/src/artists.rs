//! Every artist of the playing song. Windows' media session only carries one; Spotify's own window lists them all,
//! and exposes them through UI Automation: in its now-playing bar, a link named after the song (its target an album
//! or track page) is followed by one link per artist (its target an artist page). Matching on the link targets,
//! never on labels, works in any UI language and keeps names with commas whole.

/// One hyperlink of Spotify's page: its label and its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    pub target: String,
}

/// An artist's own page (`.../artist/<id>`), not a page below it (a "discography" link).
pub fn is_artist_page(target: &str) -> bool {
    target.split_once("/artist/").is_some_and(|(_, rest)| {
        let id = rest.split(['?', '#']).next().unwrap_or("");
        !id.is_empty() && !id.contains('/')
    })
}

/// The song's artists from the page's links, in page order: the first link named `title` that points at an album or
/// track page and is followed by artist links. The run stops at the first artist page seen twice (a now-playing
/// panel repeating the same artists right after the bar). `first` (the media session's artist), when known, must be
/// among them or start with the first one, so a playlist row with the same title but other artists does not count.
/// `skip`: a title link target that belongs to the previous song (another version with the same title).
pub fn pick(links: &[Link], title: &str, first: &str, skip: Option<&str>) -> Option<(usize, Vec<String>)> {
    let (title, first) = (title.trim(), first.trim());
    for (i, l) in links.iter().enumerate() {
        let song_link = l.target.contains("/album/") || l.target.contains("/track/");
        if !song_link || l.name.trim() != title || skip == Some(l.target.as_str()) {
            continue;
        }
        let mut seen: Vec<&str> = Vec::new();
        let mut names = Vec::new();
        for a in &links[i + 1..] {
            if !is_artist_page(&a.target) || seen.contains(&a.target.as_str()) {
                break;
            }
            seen.push(&a.target);
            let n = a.name.trim();
            if !n.is_empty() {
                names.push(n.to_string());
            }
        }
        let Some(lead) = names.first() else { continue };
        if first.is_empty() || names.iter().any(|n| n == first) || first.starts_with(lead.as_str()) {
            return Some((i, names));
        }
    }
    None
}

/// "A", "A & B", "A, B & C".
pub fn join(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} & {last}", rest.join(", ")),
    }
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::core::{Interface, BSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::*;

    struct Uia {
        uia: IUIAutomation,
        links: IUIAutomationCondition,
        cache: IUIAutomationCacheRequest,
    }

    /// Reads Spotify's page. The first query turns on Chromium's accessibility in Spotify (a little CPU there).
    pub struct Artists {
        uia: Option<Uia>,
        failed_at: Option<Instant>,
        last_search: Option<Instant>,
        /// The last song read: (title, album, its title link's target).
        last: Option<(String, String, String)>,
    }

    impl Default for Artists {
        fn default() -> Self {
            Artists::new()
        }
    }

    impl Artists {
        pub fn new() -> Artists {
            Artists { uia: None, failed_at: None, last_search: None, last: None }
        }

        fn ready(&mut self) -> bool {
            if self.uia.is_some() {
                return true;
            }
            if self.failed_at.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
                return false;
            }
            // SAFETY: documented UI Automation setup on a COM (MTA) thread.
            let made = unsafe {
                (|| -> windows::core::Result<Uia> {
                    let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                    if let Ok(u2) = uia.cast::<IUIAutomation2>() {
                        // a busy Spotify must not hold us up for long
                        let _ = u2.SetConnectionTimeout(1500);
                        let _ = u2.SetTransactionTimeout(1500);
                    }
                    let links = uia.CreatePropertyCondition(
                        UIA_ControlTypePropertyId,
                        &VARIANT::from(UIA_HyperlinkControlTypeId.0),
                    )?;
                    let cache = uia.CreateCacheRequest()?;
                    cache.AddProperty(UIA_NamePropertyId)?;
                    cache.AddProperty(UIA_ValueValuePropertyId)?;
                    Ok(Uia { uia, links, cache })
                })()
            };
            match made {
                Ok(u) => self.uia = Some(u),
                Err(e) => {
                    crate::logging::warn(&format!("artists: UI Automation unavailable: {e}"));
                    self.failed_at = Some(Instant::now());
                }
            }
            self.uia.is_some()
        }

        /// The song's artists, or None (not found yet; asked again at most once a second).
        pub fn read(&mut self, title: &str, first: &str, album: &str) -> Option<Vec<String>> {
            if self.last_search.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) || !self.ready() {
                return None;
            }
            self.last_search = Some(Instant::now());
            let _timed = crate::perf::ARTISTS.time();
            // another version of the same title right after: the page may still show the last one's link
            let skip = self
                .last
                .as_ref()
                .filter(|(t, a, _)| t == title.trim() && !a.is_empty() && !album.trim().is_empty() && a != album.trim())
                .map(|(_, _, l)| l.clone());
            let u = self.uia.as_ref()?;
            for hwnd in spotify_windows() {
                // SAFETY: UI Automation queries on Spotify's window; results are owned COM objects.
                let Ok(root) = (unsafe { u.uia.ElementFromHandle(HWND(hwnd as _)) }) else { continue };
                let Ok(found) = (unsafe { root.FindAllBuildCache(TreeScope_Descendants, &u.links, &u.cache) }) else {
                    continue;
                };
                let links = collect(&found);
                if let Some((i, names)) = pick(&links, title, first, skip.as_deref()) {
                    self.last = Some((title.trim().into(), album.trim().into(), links[i].target.clone()));
                    return Some(names);
                }
            }
            None
        }
    }

    fn collect(arr: &IUIAutomationElementArray) -> Vec<Link> {
        // SAFETY: reading cached properties of elements in an array we own.
        let n = unsafe { arr.Length() }.unwrap_or(0).max(0);
        (0..n)
            .filter_map(|i| unsafe { arr.GetElement(i) }.ok())
            .map(|e| Link {
                name: unsafe { e.CachedName() }.map(|b| b.to_string()).unwrap_or_default(),
                target: unsafe { e.GetCachedPropertyValue(UIA_ValueValuePropertyId) }
                    .ok()
                    .and_then(|v| BSTR::try_from(&v).ok())
                    .map(|b| b.to_string())
                    .unwrap_or_default(),
            })
            .collect()
    }

    /// Spotify's top-level windows with a title, visible ones first.
    fn spotify_windows() -> Vec<isize> {
        use windows_sys::Win32::Foundation::{BOOL, HWND as RawHwnd, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        struct Found {
            pids: Vec<u32>,
            out: Vec<(bool, isize)>,
        }
        unsafe extern "system" fn each(h: RawHwnd, lp: LPARAM) -> BOOL {
            // SAFETY: `lp` is the `Found` passed to EnumWindows below, alive for the call.
            let f = unsafe { &mut *(lp as *mut Found) };
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(h, &mut pid);
                if f.pids.contains(&pid) && GetWindow(h, GW_OWNER).is_null() && GetWindowTextLengthW(h) > 0 {
                    f.out.push((IsWindowVisible(h) != 0, h as isize));
                }
            }
            1
        }
        let pids = crate::win::processes()
            .into_iter()
            .filter(|p| p.name.eq_ignore_ascii_case("Spotify.exe"))
            .map(|p| p.pid)
            .collect::<Vec<_>>();
        if pids.is_empty() {
            return Vec::new();
        }
        let mut f = Found { pids, out: Vec::new() };
        // SAFETY: the callback only touches `f` through the pointer given here.
        unsafe { EnumWindows(Some(each), &mut f as *mut Found as LPARAM) };
        f.out.sort_by_key(|&(visible, _)| !visible);
        f.out.into_iter().map(|(_, h)| h).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(name: &str, target: &str) -> Link {
        Link { name: name.into(), target: target.into() }
    }

    const S: &str = "https://open.spotify.com/";

    #[test]
    fn the_bar_gives_every_artist_in_order() {
        let links = vec![
            link("Home", &format!("{S}home")),
            link("Song", &format!("{S}album/1")),
            link("Ana", &format!("{S}artist/a")),
            link("Tyler, The Creator", &format!("{S}artist/b")),
            link("Next", &format!("{S}playlist/x")),
        ];
        let (i, names) = pick(&links, " Song ", "Ana", None).unwrap();
        assert_eq!(i, 1);
        assert_eq!(names, ["Ana", "Tyler, The Creator"]);
        assert_eq!(join(&names), "Ana & Tyler, The Creator");
    }

    #[test]
    fn a_repeated_artist_ends_the_run_and_discography_is_not_an_artist() {
        let links = vec![
            link("Song", &format!("{S}track/1")),
            link("Ana", &format!("{S}artist/a")),
            link("Bia", &format!("{S}artist/b")),
            link("Ana", &format!("{S}artist/a")),
        ];
        assert_eq!(pick(&links, "Song", "", None).unwrap().1, ["Ana", "Bia"]);
        assert!(!is_artist_page(&format!("{S}artist/a/discography")));
        assert!(is_artist_page("https://open.spotify.com/artist/abc?si=1"));
        assert!(!is_artist_page("https://open.spotify.com/artist/"));
    }

    #[test]
    fn another_row_with_the_same_title_needs_the_known_artist() {
        let links = vec![
            link("Song", &format!("{S}album/9")),
            link("Other", &format!("{S}artist/o")),
            link("Song", &format!("{S}album/1")),
            link("Ana", &format!("{S}artist/a")),
            link("Bia", &format!("{S}artist/b")),
        ];
        assert_eq!(pick(&links, "Song", "Bia", None).unwrap().1, ["Ana", "Bia"]);
        assert_eq!(pick(&links, "Song", "Ana, Bia", None).unwrap().1, ["Ana", "Bia"], "a joined name counts");
        let skip = format!("{S}album/9");
        assert_eq!(pick(&links, "Song", "", Some(&skip)).unwrap().0, 2, "the previous song's link is skipped");
        assert_eq!(pick(&links, "Nope", "", None), None);
    }

    #[test]
    fn joins_names() {
        assert_eq!(join(&[]), "");
        assert_eq!(join(&["A".into(), "B".into(), "C".into()]), "A, B & C");
    }
}
