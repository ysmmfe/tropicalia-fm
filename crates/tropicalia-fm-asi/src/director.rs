//! The plugin's main thread: sets the station up once the game is ready, then every 50 ms looks at the game and at
//! Spotify, asks the playback controller what to do, and does it.

use crate::game::radio::Radio;
use crate::logging::{info, warn};
use crate::media::Media;
use crate::route;
use crate::station::{self, Station};
use crate::volume::Volume;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tropicalia_fm_core::config::Config;
use tropicalia_fm_core::dsp;
use tropicalia_fm_core::playback::{Controller, Observation, Spotify, State};
use tropicalia_fm_core::route::{Activity, GameView, Mixer, SAMPLE_RATE};

const TICK: Duration = Duration::from_millis(50);
const STATUS_EVERY: Duration = Duration::from_millis(250);
const STATS_EVERY: Duration = Duration::from_secs(60);
/// The game's own output latency after a block leaves the mixer (one tick of its audio thread, about 21 ms, and a
/// margin), added to the queue when lining dancers up with what is heard.
const DANCE_LATENCY_MS: f32 = 30.0;

/// Wait (reading only) until the game has created its radio and filled the station list and the wheel's UI table.
fn wait_ready(image: usize) -> Radio {
    let t0 = Instant::now();
    let mut last = "";
    loop {
        let missing = match Radio::find(image) {
            None => "the radio object",
            Some(r) => match station::not_ready(&r) {
                None => {
                    info(&format!(
                        "game ready after {} s: {} stations, {} on the wheel",
                        t0.elapsed().as_secs(),
                        r.station_count(),
                        r.wheel_count()
                    ));
                    // let the game finish what it does right after filling the lists
                    std::thread::sleep(Duration::from_secs(3));
                    return r;
                }
                Some(m) => m,
            },
        };
        if missing != last {
            info(&format!("waiting for {missing}"));
            last = missing;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Set up the station and its label; the label is retried in the background loop if the text is not there yet.
fn set_up(image: usize, cfg: &Config) -> Option<(Radio, Station, bool)> {
    let radio = wait_ready(image);
    let st = match station::add(&radio) {
        Ok(s) => s,
        Err(e) => {
            warn(&format!("station: not added: {e}"));
            return None;
        }
    };
    let row = match station::claim_ui_row(&radio) {
        Ok(_) => true,
        Err(e) => {
            warn(&format!("station: {e}"));
            false
        }
    };
    let mut mixer = Mixer::new();
    mixer.set_processor(dsp::Processor::new(dsp::Settings::from_config(&cfg.audio, SAMPLE_RATE)));
    match route::install(image, st.page, mixer) {
        Ok(()) => info("audio: stream hook in; the station plays Spotify through the game's audio"),
        Err(e) => warn(&format!("audio: {e}")),
    }
    if route::installed() {
        if cfg.station.dance {
            match crate::dance::install(image, st.page) {
                Ok(()) => info("dance: the station's music has a beat for people on foot"),
                Err(e) => warn(&format!("dance: {e}; nobody dances to the station")),
            }
        } else {
            info("dance: off (station.dance = false); no hook in the game's dance code, no tempo analysis");
        }
    }
    info(&format!(
        "audio chain: normalize {} (target {:.1} LUFS, up to +{:.0} / -{:.0} dB), gain {:+.1} dB, limiter {}",
        cfg.audio.normalize,
        cfg.audio.target_lufs,
        cfg.audio.max_boost_db,
        cfg.audio.max_cut_db,
        cfg.audio.gain_db,
        cfg.audio.prevent_clipping
    ));
    Some((radio, st, row))
}

pub fn run(image: usize) {
    let cfg = crate::settings::get();
    crate::win::com_init();
    let Some((radio, st, row)) = set_up(image, cfg) else { return };
    crate::capture::spawn();
    crate::extras::spawn(cfg, radio, row);

    let mut media = Media::new();
    let mut volume = Volume::new(cfg.playback.exclusive);
    volume.adopt_leftover();
    let mut controller = Controller::new(&cfg.playback);
    let mut activity = Activity::default();
    let mut label_done = false;
    let mut label_tries = 0u32;
    let mut next_label = Instant::now();
    let mut spotify = Spotify::Unknown;
    let mut last_status = Instant::now() - STATUS_EVERY;
    let mut last_stats = Instant::now();
    let mut last_state = "";

    loop {
        std::thread::sleep(TICK);
        let _timed = crate::perf::DIRECTOR.time();
        let now = route::now_ms();

        if !label_done && Instant::now() >= next_label {
            match station::find_name_object(st.page) {
                Some(obj) => {
                    station::set_label(&radio, st.page, obj, &cfg.station.label);
                    label_done = true;
                    crate::extras::text_ready(image, st.page, obj);
                }
                None => {
                    label_tries += 1;
                    if label_tries == 24 {
                        station::label_missing();
                    }
                    next_label = Instant::now() + Duration::from_secs(if label_tries < 24 { 5 } else { 60 });
                }
            }
        }

        let tuned = radio.player_station();
        let view = GameView {
            now_ms: now,
            tuned_ours: tuned == Some(st.page),
            tuned_other: tuned.is_some_and(|s| s != st.page),
            stream_ms: route::last_stream_ms(),
            world_radios: cfg.station.world_radios,
        };
        let active = activity.update(&view);

        if last_status.elapsed() >= STATUS_EVERY {
            last_status = Instant::now();
            let _timed = crate::perf::MEDIA_STATUS.time();
            spotify = media.status();
        }
        let route_ready = route::installed() && crate::capture::running();
        let out = controller.tick(&Observation {
            now_ms: now,
            station_active: active,
            route_ready,
            game_paused: None,
            spotify,
        });
        let state = controller.state().name();
        if state != last_state {
            info(&format!(
                "playback: {last_state} -> {state} (station {active}, route {route_ready}, Spotify {spotify:?})"
            ));
            last_state = state;
        }
        // lower before any play goes out; restore only when the controller allows it
        if out.keep_lowered {
            volume.keep_low(spotify == Spotify::Playing);
        } else if volume.holding() {
            volume.restore();
        }
        if let Some(c) = out.command {
            if media.send(c) {
                info(&format!("playback: sent {c:?} to Spotify"));
                last_status = Instant::now() - STATUS_EVERY; // look again soon
            }
        }
        // only audio that is really lowered (and compensated) goes into the game, never the desktop level
        let feed = out.feed && volume.lowered();
        if let Some(m) = route::mixer().as_mut() {
            m.set_feed(feed, route::ring());
        }

        let shared = &crate::extras::SHARED;
        shared.ours.store(
            matches!(
                controller.state(),
                State::Starting { .. } | State::Playing | State::Leaving { .. } | State::Suspended
            ),
            Ordering::Relaxed,
        );
        shared.feeding.store(feed, Ordering::Relaxed);
        shared.spotify.store(spotify != Spotify::NotRunning, Ordering::Relaxed);
        // dancers follow what is heard: the beat as captured, plus the audio queued ahead of the game
        crate::dance::set_music(feed);
        if let Some(m) = route::mixer().as_ref() {
            crate::dance::set_delay_ms(m.queued_ms(route::ring()) + DANCE_LATENCY_MS);
        }

        if last_stats.elapsed() >= STATS_EVERY {
            last_stats = Instant::now();
            let (calls, ours) = route::counters();
            let (packets, gated) = crate::capture::counters();
            let m = route::mixer();
            let chain = m.as_ref().map_or(String::new(), |m| {
                let s = m.stats;
                let p = m.processor();
                format!(
                    "blocks {} underruns {} skips {} muted {} overlap ticks {}; queue {:.0} ms; Spotify in at {}, normalizer {:+.1} dB, limited {}",
                    s.blocks,
                    s.underruns,
                    s.skips,
                    s.muted,
                    s.overlap_ticks,
                    m.queued_ms(route::ring()),
                    p.and_then(|p| p.input_lufs()).map_or("? LUFS".into(), |l| format!("{l:.1} LUFS")),
                    p.map_or(0.0, |p| p.normalizer_db()),
                    p.map_or(0, |p| p.limited_samples())
                )
            });
            drop(m);
            info(&format!(
                "stats: stream calls {calls}, ours {ours}; capture packets {packets}, gated {gated}; {chain}; dance streams {}; state {state}", crate::dance::handed_out()
            ));
            info(&crate::perf::report());
        }
    }
}
