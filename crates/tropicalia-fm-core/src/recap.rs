//! The session recap: what the station played during one play session, as a small self-contained web page the
//! player can open, keep or share.
//!
//! The collector only sees what the plugin already knows (the song Spotify reports and whether it was heard through
//! the game), so the recap has the songs, the artists, how long each was heard and when. It holds nothing else, and
//! nothing leaves the PC: the plugin writes the page to a folder next to itself.

use std::collections::HashMap;
use std::fmt::Write;

/// A song heard for less than this counts as skipped, not as listened.
pub const MIN_LISTEN_S: f32 = 15.0;
/// The plugin never grows the list past this (a very long session); older songs are folded into the totals.
const MAX_PLAYS: usize = 2000;

#[derive(Debug, Clone, PartialEq)]
pub struct Play {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds since the Unix epoch when the song became the current one.
    pub started: u64,
    /// Seconds of it that were heard through the game.
    pub heard_s: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recap {
    started: u64,
    plays: Vec<Play>,
    dropped: u32,
}

/// A count of seconds per name, most first (ties by name).
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub name: String,
    pub plays: u32,
    pub heard_s: f32,
}

impl Recap {
    pub fn new(started: u64) -> Recap {
        Recap { started, plays: Vec::new(), dropped: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.plays.is_empty()
    }

    pub fn plays(&self) -> &[Play] {
        &self.plays
    }

    /// The current song changed (or the first one appeared). The same song again is ignored.
    pub fn song(&mut self, now: u64, title: &str, artist: &str, album: &str) {
        if self.plays.last().is_some_and(|p| p.title == title && p.artist == artist && p.album == album) {
            return;
        }
        if self.plays.len() >= MAX_PLAYS {
            self.plays.remove(0);
            self.dropped += 1;
        }
        self.plays.push(Play {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            started: now,
            heard_s: 0.0,
        });
    }

    /// `dt_s` seconds went by; `heard` is whether the current song was heard through the game in that time.
    pub fn tick(&mut self, dt_s: f32, heard: bool) {
        if heard && dt_s.is_finite() && dt_s > 0.0 {
            if let Some(p) = self.plays.last_mut() {
                p.heard_s += dt_s;
            }
        }
    }

    /// Songs heard long enough to count, in order.
    pub fn listened(&self) -> impl Iterator<Item = &Play> {
        self.plays.iter().filter(|p| p.heard_s >= MIN_LISTEN_S)
    }

    pub fn total_heard_s(&self) -> f32 {
        self.plays.iter().map(|p| p.heard_s).sum()
    }

    /// Songs started but not heard long enough to count.
    pub fn skipped(&self) -> usize {
        self.plays.iter().filter(|p| p.heard_s < MIN_LISTEN_S).count()
    }

    fn rank(&self, key: impl Fn(&Play) -> String) -> Vec<Ranked> {
        let mut m: HashMap<String, (u32, f32)> = HashMap::new();
        for p in self.listened() {
            let e = m.entry(key(p)).or_default();
            e.0 += 1;
            e.1 += p.heard_s;
        }
        let mut v: Vec<Ranked> =
            m.into_iter().map(|(name, (plays, heard_s))| Ranked { name, plays, heard_s }).collect();
        v.sort_by(|a, b| b.heard_s.total_cmp(&a.heard_s).then_with(|| a.name.cmp(&b.name)));
        v
    }

    /// Artists by time heard. Several artists on a song (`A, B`) count for the first one listed.
    pub fn top_artists(&self) -> Vec<Ranked> {
        self.rank(|p| p.artist.split([',', '&']).next().unwrap_or("").trim().to_string())
    }

    /// Songs by time heard (a song played twice counts both times).
    pub fn top_tracks(&self) -> Vec<Ranked> {
        self.rank(|p| format!("{} - {}", p.title, p.artist))
    }

    /// The page. `utc_offset_min` is the PC's offset from UTC, for the clock times.
    pub fn to_html(&self, utc_offset_min: i32) -> String {
        let mut h = String::with_capacity(4096);
        let when = |t: u64| clock(t, utc_offset_min);
        let end = self.plays.last().map_or(self.started, |p| p.started + p.heard_s as u64);
        h.push_str(HEAD);
        let _ = write!(
            h,
            "<h1>Tropic\u{e1}lia FM \u{b7} session recap</h1><p class=sub>{} \u{b7} {} to {}</p>",
            esc(&date(self.started, utc_offset_min)),
            esc(&when(self.started)),
            esc(&when(end))
        );
        let listened: Vec<&Play> = self.listened().collect();
        let _ = write!(
            h,
            "<div class=stats><div><b>{}</b><span>heard</span></div><div><b>{}</b><span>songs</span></div><div><b>{}</b><span>skipped</span></div></div>",
            esc(&duration(self.total_heard_s())),
            listened.len() + self.dropped as usize,
            self.skipped()
        );
        if listened.is_empty() {
            h.push_str("<p class=sub>Nothing was heard through the game long enough to count yet.</p>");
        } else {
            section(&mut h, "Most heard artists", &self.top_artists(), false);
            section(&mut h, "Most heard songs", &self.top_tracks(), true);
            h.push_str("<h2>The day's soundtrack</h2><ol class=track>");
            for p in &listened {
                let _ = write!(
                    h,
                    "<li><time>{}</time><div><b>{}</b><span>{}{}</span></div></li>",
                    esc(&when(p.started)),
                    esc(&p.title),
                    esc(&p.artist),
                    if p.album.is_empty() { String::new() } else { format!(" \u{b7} {}", esc(&p.album)) }
                );
            }
            h.push_str("</ol>");
        }
        h.push_str(
            "<footer>Made by the Tropic\u{e1}lia FM plugin on this PC. Nothing was uploaded.</footer></body></html>",
        );
        h
    }
}

fn section(h: &mut String, title: &str, items: &[Ranked], with_plays: bool) {
    let _ = write!(h, "<h2>{}</h2><ol>", esc(title));
    for r in items.iter().take(5) {
        let _ = write!(
            h,
            "<li><b>{}</b><span>{}{}</span></li>",
            esc(&r.name),
            esc(&duration(r.heard_s)),
            if with_plays && r.plays > 1 { format!(" \u{b7} {} times", r.plays) } else { String::new() }
        );
    }
    h.push_str("</ol>");
}

const HEAD: &str = "<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>Tropic\u{e1}lia FM session recap</title><style>\
body{margin:0 auto;max-width:640px;padding:32px 20px;background:#16110f;color:#f6ece0;font:16px/1.45 system-ui,sans-serif}\
h1{margin:0 0 4px;font-size:26px;color:#ffb347}h2{margin:28px 0 8px;font-size:15px;letter-spacing:.08em;text-transform:uppercase;color:#ff6b8b}\
.sub{margin:0;color:#b9a898}ol{margin:0;padding:0;list-style:none}li{display:flex;justify-content:space-between;gap:12px;padding:8px 0;border-bottom:1px solid #2c231f}\
li span{color:#b9a898;text-align:right}.track li{justify-content:flex-start}.track time{min-width:52px;color:#ffb347;font-variant-numeric:tabular-nums}\
.track li div{display:flex;flex-direction:column}.stats{display:flex;gap:12px;margin:20px 0}.stats div{flex:1;padding:12px;border-radius:10px;background:#241a16;text-align:center}\
.stats b{display:block;font-size:22px;color:#ffb347}.stats span{color:#b9a898;font-size:13px}footer{margin-top:32px;color:#7d6e62;font-size:12px}</style></head><body>";

/// HTML text escaping (song names are untrusted text).
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// `1 h 05 min`, `12 min`, `45 s`.
pub fn duration(s: f32) -> String {
    let s = if s.is_finite() { s.max(0.0) as u64 } else { 0 };
    match (s / 3600, (s / 60) % 60) {
        (0, 0) => format!("{s} s"),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m:02} min"),
    }
}

/// Civil date (year, month, day) of a day count since 1970-01-01 (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn local(t: u64, utc_offset_min: i32) -> i64 {
    t as i64 + i64::from(utc_offset_min) * 60
}

/// `2026-12-17`.
pub fn date(t: u64, utc_offset_min: i32) -> String {
    let (y, m, d) = civil(local(t, utc_offset_min).div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// `16:05`.
pub fn clock(t: u64, utc_offset_min: i32) -> String {
    let s = local(t, utc_offset_min).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, (s / 60) % 60)
}

/// File name of a recap: `recap-2026-12-17-1605.html` (local time of the session's start).
pub fn file_name(started: u64, utc_offset_min: i32) -> String {
    format!("recap-{}-{}.html", date(started, utc_offset_min), clock(started, utc_offset_min).replace(':', ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-17 16:05:00 UTC
    const T0: u64 = 1_797_523_500;

    fn session() -> Recap {
        let mut r = Recap::new(T0);
        for (i, (title, artist, secs)) in [
            ("Aquarela", "Toquinho", 200.0),
            ("Skipped one", "Someone", 4.0),
            ("Garota de Ipanema", "Tom Jobim, Vinicius", 180.0),
            ("Aquarela", "Toquinho", 100.0),
        ]
        .into_iter()
        .enumerate()
        {
            r.song(T0 + i as u64 * 200, title, artist, "Album");
            r.tick(secs, true);
        }
        r
    }

    #[test]
    fn dates_and_clocks() {
        assert_eq!(date(0, 0), "1970-01-01");
        assert_eq!(date(951_782_400, 0), "2000-02-29");
        assert_eq!(date(T0, 0), "2026-12-17");
        assert_eq!(clock(T0, 0), "16:05");
        assert_eq!(clock(T0, -180), "13:05", "Brasilia");
        assert_eq!(date(T0 + 8 * 3600, -180), "2026-12-17");
        assert_eq!(date(T0 + 10 * 3600, 0), "2026-12-18");
        assert_eq!(file_name(T0, -180), "recap-2026-12-17-1305.html");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(45.0), "45 s");
        assert_eq!(duration(720.0), "12 min");
        assert_eq!(duration(3900.0), "1 h 05 min");
        assert_eq!(duration(f32::NAN), "0 s");
    }

    #[test]
    fn the_same_song_twice_in_a_row_is_one_play_and_silence_is_not_counted() {
        let mut r = Recap::new(T0);
        r.song(T0, "A", "B", "C");
        r.song(T0 + 5, "A", "B", "C");
        r.tick(10.0, false);
        r.tick(20.0, true);
        r.tick(-5.0, true);
        r.tick(f32::NAN, true);
        assert_eq!(r.plays().len(), 1);
        assert_eq!(r.plays()[0].heard_s, 20.0);
    }

    #[test]
    fn rankings_count_heard_time_and_skip_short_plays() {
        let r = session();
        assert_eq!(r.skipped(), 1);
        let t = r.top_tracks();
        assert_eq!(t[0], Ranked { name: "Aquarela - Toquinho".into(), plays: 2, heard_s: 300.0 });
        assert_eq!(t.len(), 2, "the skipped song is not ranked");
        let a = r.top_artists();
        assert_eq!(a[0].name, "Toquinho");
        assert_eq!(a[1].name, "Tom Jobim", "the first of several artists");
    }

    #[test]
    fn the_page_has_the_session_and_escapes_text() {
        let mut r = session();
        r.song(T0 + 900, "<script>alert(1)</script>", "A & B", "\"x\"");
        r.tick(60.0, true);
        let h = r.to_html(0);
        assert!(h.contains("2026-12-17 \u{b7} 16:05 to"));
        assert!(h.contains("Garota de Ipanema"));
        assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!h.contains("<script>"));
        assert!(h.contains("A &amp; B"));
        assert!(h.contains("2 times"));
        assert!(!h.contains("Skipped one"), "short plays stay out of the list");
    }

    #[test]
    fn an_empty_session_still_renders() {
        let h = Recap::new(T0).to_html(0);
        assert!(h.contains("Nothing was heard"));
    }

    #[test]
    fn a_very_long_session_is_capped() {
        let mut r = Recap::new(T0);
        for i in 0..(MAX_PLAYS + 10) {
            r.song(T0 + i as u64, &format!("t{i}"), "a", "");
            r.tick(30.0, true);
        }
        assert_eq!(r.plays().len(), MAX_PLAYS);
        assert!(r.to_html(0).contains(&format!("<b>{}</b><span>songs", MAX_PLAYS + 10)));
    }
}
