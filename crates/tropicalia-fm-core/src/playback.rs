//! Exclusive game playback: an explicit state machine that decides when Spotify plays, pauses, and is heard only
//! through the game.
//!
//! The plugin's link thread calls [`Controller::tick`] every few hundred milliseconds with what it observed (is the
//! game playing the station, can our audio reach the game, what is Spotify's playback status) and carries out the
//! returned [`Output`]: at most one media command, whether Spotify's own output must stay lowered, and whether its
//! captured audio is fed into the game.
//!
//! Invariants (each has a test):
//! - Spotify's desktop output is restored only in [`State::Released`] (the player chose the desktop) or after a
//!   shutdown whose pause was *confirmed* by Spotify's status (or Spotify is gone). A command acknowledgement is not a
//!   confirmation.
//! - While the game owns playback, Spotify is never left playing with nothing feeding the game for longer than the
//!   leave grace plus the command timeouts.
//! - No state relies on a command succeeding: every command is re-sent after `command_timeout` and after
//!   [`MAX_ATTEMPTS`] the controller backs off in [`State::Recovering`] with the volume still lowered.
//!
//! The game's pause menu is not detected directly yet (no reliable signal has been found in the game; see
//! docs/architecture.md). When the game stops running the station's streams, the station counts as inactive and the
//! normal leave grace applies. [`Observation::game_paused`] is the hook for a direct signal: `Some(true)` pauses at
//! once, without the grace.

use crate::config::{ManualPlayPolicy, Playback};
use std::fmt;

/// Commands re-sent this often before the controller backs off.
pub const MAX_ATTEMPTS: u32 = 3;
/// Back-off after repeated command failures.
pub const RECOVERY_BACKOFF_MS: u64 = 5000;
/// Shutdown waits this long for a confirmed pause before leaving the volume to the exit guard.
pub const SHUTDOWN_DEADLINE_MS: u64 = 4000;
/// A paused status counts as confirmed only this long after the shutdown's last pause command.
pub const SHUTDOWN_SETTLE_MS: u64 = 500;

/// Spotify's playback as read from the Windows media session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spotify {
    /// No Spotify media session (not running, or not yet registered).
    NotRunning,
    Playing,
    /// Paused, stopped or changing tracks: not producing audio.
    Paused,
    /// The status could not be read this tick.
    Unknown,
}

/// One look at the world, taken by the plugin each tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Observation {
    /// Monotonic milliseconds.
    pub now_ms: u64,
    /// The game plays the station for the player (own radio, or a world radio with `world_radios`).
    pub station_active: bool,
    /// The audio hook is in and the capture runs: Spotify can be heard through the game.
    pub route_ready: bool,
    /// A direct pause-menu signal, when one is available (None: unknown).
    pub game_paused: Option<bool>,
    pub spotify: Spotify,
}

impl Observation {
    /// The station can actually be served right now.
    fn wants_music(&self) -> bool {
        self.station_active && self.route_ready && self.game_paused != Some(true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Play,
    Pause,
}

/// What the plugin must do after a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output {
    /// Send this to Spotify now (None: nothing).
    pub command: Option<Command>,
    /// Spotify's own (desktop) output must be kept at the inaudible level. false: it may be restored.
    pub keep_lowered: bool,
    /// Feed the captured Spotify audio into the game.
    pub feed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No Spotify session. The volume stays lowered (nothing to lower until it starts; then at once, so a Spotify
    /// restarted mid-game is never heard on the desktop).
    Disconnected,
    /// The station is not playing; Spotify is paused and silent.
    Idle,
    /// Play was sent; waiting for Spotify to report Playing.
    Starting { since_ms: u64, attempts: u32 },
    /// Spotify plays through the game.
    Playing,
    /// The station stopped (wheel scrolled past, car left, game paused); Spotify keeps playing silently until the
    /// grace ends, so a short gap is bridged.
    Leaving { since_ms: u64 },
    /// Pause was sent; waiting for Spotify to report it.
    Pausing { since_ms: u64, attempts: u32 },
    /// The player paused Spotify while the station was selected (controller, or Spotify itself): stay paused until
    /// they resume or leave the station.
    Suspended,
    /// Commands kept failing; nothing is sent until the back-off ends. Volume stays lowered.
    Recovering { until_ms: u64 },
    /// `manual_play = "release"`: Spotify was started by hand while the station was off; it belongs to the desktop
    /// (volume restored) until the station is selected again.
    Released,
    /// Game closing: pause, confirm, then hand the volume back.
    ShuttingDown { since_ms: u64, last_sent_ms: u64, attempts: u32 },
    /// Shutdown finished. `confirmed`: Spotify was seen paused (or gone), so its volume may be restored.
    Finished { confirmed: bool },
}

impl State {
    pub fn name(&self) -> &'static str {
        match self {
            State::Disconnected => "Disconnected",
            State::Idle => "Idle",
            State::Starting { .. } => "Starting",
            State::Playing => "Playing",
            State::Leaving { .. } => "Leaving",
            State::Pausing { .. } => "Pausing",
            State::Suspended => "Suspended",
            State::Recovering { .. } => "Recovering",
            State::Released => "Released",
            State::ShuttingDown { .. } => "ShuttingDown",
            State::Finished { .. } => "Finished",
        }
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone)]
pub struct Controller {
    state: State,
    leave_grace_ms: u64,
    command_timeout_ms: u64,
    manual_play: ManualPlayPolicy,
    /// `exclusive = false`: Spotify belongs to the desktop whenever the station does not play it (volume restored
    /// once it is confirmed paused or was started by hand).
    exclusive: bool,
    /// Classic mode with `pause_on_start`: Spotify found playing at the first look is paused once.
    pause_once: bool,
    /// The last command we sent, so a status change we caused is not taken for the player's.
    expect: Option<Command>,
}

impl Controller {
    pub fn new(cfg: &Playback) -> Self {
        Controller {
            state: State::Disconnected,
            leave_grace_ms: cfg.leave_grace_ms,
            command_timeout_ms: cfg.command_timeout_ms,
            manual_play: if cfg.exclusive { cfg.manual_play } else { ManualPlayPolicy::Release },
            exclusive: cfg.exclusive,
            pause_once: !cfg.exclusive && cfg.pause_on_start,
            expect: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The game is closing (or the plugin unloading): from now on the controller only pauses and confirms.
    pub fn begin_shutdown(&mut self, now_ms: u64) {
        if !matches!(self.state, State::ShuttingDown { .. } | State::Finished { .. }) {
            self.state = State::ShuttingDown { since_ms: now_ms, last_sent_ms: 0, attempts: 0 };
        }
    }

    /// Shutdown is over (see [`State::Finished`]).
    pub fn finished(&self) -> Option<bool> {
        match self.state {
            State::Finished { confirmed } => Some(confirmed),
            _ => None,
        }
    }

    pub fn tick(&mut self, o: &Observation) -> Output {
        let (next, command) = self.step(o);
        self.state = next;
        if command.is_some() {
            self.expect = command;
        }
        if o.spotify != Spotify::Unknown && o.spotify != Spotify::NotRunning {
            self.pause_once = false;
        }
        let keep_lowered = match self.state {
            State::Released => false,
            State::Idle | State::Disconnected if !self.exclusive => false,
            State::Finished { confirmed } => !confirmed,
            _ => true,
        };
        let feed = matches!(self.state, State::Starting { .. } | State::Playing | State::Leaving { .. });
        Output { command, keep_lowered, feed }
    }

    fn step(&mut self, o: &Observation) -> (State, Option<Command>) {
        let now = o.now_ms;
        let timeout = self.command_timeout_ms;
        // shutdown first: it ignores the station entirely
        match self.state {
            State::ShuttingDown { since_ms, last_sent_ms, attempts } => {
                // A pause is always sent first, even when Spotify already reads as paused: a play sent just before
                // may still be on its way, and commands are handled in order. Only a paused status seen a while
                // after our last pause counts as confirmed.
                let settled = attempts > 0 && now.saturating_sub(last_sent_ms) >= SHUTDOWN_SETTLE_MS;
                return match o.spotify {
                    Spotify::NotRunning => (State::Finished { confirmed: true }, None),
                    Spotify::Paused if settled => (State::Finished { confirmed: true }, None),
                    _ if now.saturating_sub(since_ms) >= SHUTDOWN_DEADLINE_MS => {
                        (State::Finished { confirmed: false }, None)
                    }
                    s if attempts == 0
                        || (s == Spotify::Playing && now.saturating_sub(last_sent_ms) >= timeout.min(1000)) =>
                    {
                        (
                            State::ShuttingDown { since_ms, last_sent_ms: now, attempts: attempts + 1 },
                            Some(Command::Pause),
                        )
                    }
                    _ => (self.state, None),
                };
            }
            State::Finished { .. } => return (self.state, None),
            _ => {}
        }
        if o.spotify == Spotify::NotRunning {
            self.expect = None;
            return (State::Disconnected, None);
        }
        if o.spotify == Spotify::Unknown {
            // nothing new to go by: hold, but let pending commands time out
            return match self.state {
                State::Starting { since_ms, attempts } | State::Pausing { since_ms, attempts }
                    if now.saturating_sub(since_ms) >= timeout && attempts >= MAX_ATTEMPTS =>
                {
                    (State::Recovering { until_ms: now + RECOVERY_BACKOFF_MS }, None)
                }
                s => (s, None),
            };
        }
        let want = o.wants_music();
        let playing = o.spotify == Spotify::Playing;
        match self.state {
            State::Disconnected | State::Idle => {
                if want {
                    self.start(now, playing)
                } else if playing {
                    self.manual(now)
                } else {
                    (State::Idle, None)
                }
            }
            State::Starting { since_ms, attempts } => {
                if !want {
                    // the play may still land: pause, and confirm it
                    if playing || self.expect == Some(Command::Play) {
                        (State::Pausing { since_ms: now, attempts: 1 }, Some(Command::Pause))
                    } else {
                        (State::Idle, None)
                    }
                } else if playing {
                    (State::Playing, None)
                } else if now.saturating_sub(since_ms) >= timeout {
                    if attempts >= MAX_ATTEMPTS {
                        (State::Recovering { until_ms: now + RECOVERY_BACKOFF_MS }, None)
                    } else {
                        (State::Starting { since_ms: now, attempts: attempts + 1 }, Some(Command::Play))
                    }
                } else {
                    (self.state, None)
                }
            }
            State::Playing => {
                if !playing {
                    // we sent nothing: the player paused it (controller or Spotify itself)
                    if want {
                        (State::Suspended, None)
                    } else {
                        (State::Idle, None)
                    }
                } else if want {
                    (State::Playing, None)
                } else if o.game_paused == Some(true) || self.leave_grace_ms == 0 {
                    (State::Pausing { since_ms: now, attempts: 1 }, Some(Command::Pause))
                } else {
                    (State::Leaving { since_ms: now }, None)
                }
            }
            State::Leaving { since_ms } => {
                if !playing {
                    (State::Idle, None)
                } else if want {
                    (State::Playing, None)
                } else if o.game_paused == Some(true) || now.saturating_sub(since_ms) >= self.leave_grace_ms {
                    (State::Pausing { since_ms: now, attempts: 1 }, Some(Command::Pause))
                } else {
                    (self.state, None)
                }
            }
            State::Pausing { since_ms, attempts } => {
                if !playing {
                    if want {
                        self.start(now, false)
                    } else {
                        (State::Idle, None)
                    }
                } else if want {
                    // back on the station before the pause took effect: keep playing
                    (State::Playing, None)
                } else if now.saturating_sub(since_ms) >= timeout {
                    if attempts >= MAX_ATTEMPTS {
                        (State::Recovering { until_ms: now + RECOVERY_BACKOFF_MS }, None)
                    } else {
                        (State::Pausing { since_ms: now, attempts: attempts + 1 }, Some(Command::Pause))
                    }
                } else {
                    (self.state, None)
                }
            }
            State::Suspended => {
                if !want {
                    (State::Idle, None)
                } else if playing {
                    (State::Playing, None) // the player resumed
                } else {
                    (State::Suspended, None)
                }
            }
            State::Recovering { until_ms } => {
                if now < until_ms {
                    // hold, but take good news when it comes
                    if want && playing {
                        (State::Playing, None)
                    } else if !want && !playing {
                        (State::Idle, None)
                    } else {
                        (self.state, None)
                    }
                } else {
                    self.state = State::Idle;
                    self.expect = None;
                    self.step(o)
                }
            }
            State::Released => {
                if want {
                    self.start(now, playing)
                } else {
                    (State::Released, None)
                }
            }
            State::ShuttingDown { .. } | State::Finished { .. } => unreachable!("handled above"),
        }
    }

    fn start(&mut self, now: u64, playing: bool) -> (State, Option<Command>) {
        if playing {
            (State::Playing, None)
        } else {
            (State::Starting { since_ms: now, attempts: 1 }, Some(Command::Play))
        }
    }

    /// Spotify plays although the station does not: started by hand (or still playing from before the game).
    fn manual(&mut self, now: u64) -> (State, Option<Command>) {
        if self.pause_once {
            return (State::Pausing { since_ms: now, attempts: 1 }, Some(Command::Pause));
        }
        match self.manual_play {
            ManualPlayPolicy::Pause => (State::Pausing { since_ms: now, attempts: 1 }, Some(Command::Pause)),
            ManualPlayPolicy::Release => (State::Released, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    /// A simulated Spotify that obeys commands after `lag_ms` (or never, when `deaf`), plus the game's side.
    struct Sim {
        c: Controller,
        now: u64,
        spotify: Spotify,
        pending: Option<(Command, u64)>,
        lag_ms: u64,
        deaf: bool,
        station: bool,
        route: bool,
        paused_menu: Option<bool>,
        sent: Vec<Command>,
        /// Milliseconds during which Spotify played with its volume restored (audible on the desktop).
        audible_ms: u64,
        /// Milliseconds during which Spotify played, lowered, with nothing feeding the game.
        wasted_ms: u64,
    }

    impl Sim {
        fn new(policy: ManualPlayPolicy) -> Sim {
            let mut p = Config::default().playback;
            p.exclusive = true;
            p.manual_play = policy;
            Sim {
                c: Controller::new(&p),
                now: 1000,
                spotify: Spotify::Paused,
                pending: None,
                lag_ms: 300,
                deaf: false,
                station: false,
                route: true,
                paused_menu: None,
                sent: vec![],
                audible_ms: 0,
                wasted_ms: 0,
            }
        }

        fn obs(&self) -> Observation {
            Observation {
                now_ms: self.now,
                station_active: self.station,
                route_ready: self.route,
                game_paused: self.paused_menu,
                spotify: self.spotify,
            }
        }

        /// Run for `ms` in 250 ms ticks; returns the last output.
        fn run(&mut self, ms: u64) -> Output {
            let mut last = None;
            let end = self.now + ms;
            while self.now < end {
                if let Some((cmd, at)) = self.pending {
                    if !self.deaf && self.now >= at && self.spotify != Spotify::NotRunning {
                        self.spotify = if cmd == Command::Play { Spotify::Playing } else { Spotify::Paused };
                        self.pending = None;
                    }
                }
                let out = self.c.tick(&self.obs());
                if let Some(cmd) = out.command {
                    self.sent.push(cmd);
                    // a repeated command does not delay the one already on its way
                    if self.pending.map(|(c, _)| c) != Some(cmd) {
                        self.pending = Some((cmd, self.now + self.lag_ms));
                    }
                }
                if self.spotify == Spotify::Playing && !out.keep_lowered {
                    self.audible_ms += 250;
                }
                if self.spotify == Spotify::Playing && out.keep_lowered && !out.feed {
                    self.wasted_ms += 250;
                }
                last = Some(out);
                self.now += 250;
            }
            last.unwrap()
        }

        fn state(&self) -> &'static str {
            self.c.state().name()
        }
    }

    fn classic(pause_on_start: bool) -> Sim {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        let mut p = Config::default().playback;
        p.exclusive = false;
        p.pause_on_start = pause_on_start;
        s.c = Controller::new(&p);
        s
    }

    #[test]
    fn classic_mode_gives_spotify_back_to_the_desktop_after_a_confirmed_pause() {
        let mut s = classic(true);
        assert!(!s.run(500).keep_lowered, "nothing playing for the game: volume untouched");
        s.station = true;
        let out = s.run(1000);
        assert!(out.feed && out.keep_lowered);
        s.station = false;
        s.run(1000);
        assert!(s.run(2000).keep_lowered || s.spotify == Spotify::Paused);
        assert_eq!(s.state(), "Idle");
        assert!(!s.run(250).keep_lowered);
        // started by hand: it belongs to the desktop
        s.spotify = Spotify::Playing;
        let out = s.run(500);
        assert_eq!(s.state(), "Released");
        assert!(!out.keep_lowered);
        assert_eq!(s.sent, vec![Command::Play, Command::Pause]);
        assert_eq!(s.audible_ms, 500, "only the music the player started by hand");
    }

    #[test]
    fn classic_mode_pauses_once_at_start_when_asked() {
        let mut s = classic(true);
        s.spotify = Spotify::Playing;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Paused);
        s.spotify = Spotify::Playing;
        s.run(500);
        assert_eq!(s.state(), "Released", "only the first look pauses");
        let mut s = classic(false);
        s.spotify = Spotify::Playing;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing);
        assert!(s.sent.is_empty());
    }

    #[test]
    fn the_documented_user_flow() {
        // Spotify open, playlist chosen, first track paused, game started
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        assert!(s.run(1000).keep_lowered, "the game owns Spotify from the start");
        assert_eq!(s.state(), "Idle");
        // select the station: music starts through the game
        s.station = true;
        let out = s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing);
        assert_eq!(s.state(), "Playing");
        assert!(out.feed && out.keep_lowered);
        // change to another station: paused after the grace
        s.station = false;
        s.run(1000);
        assert_eq!(s.state(), "Leaving");
        assert_eq!(s.spotify, Spotify::Playing, "a short gap is bridged");
        s.run(2000);
        assert_eq!(s.spotify, Spotify::Paused);
        assert_eq!(s.state(), "Idle");
        // back to the station
        s.station = true;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing);
        // close the game
        s.c.begin_shutdown(s.now);
        let out = s.run(1500);
        assert_eq!(s.spotify, Spotify::Paused);
        assert_eq!(s.c.finished(), Some(true));
        assert!(!out.keep_lowered, "volume back only after the pause was seen");
        assert_eq!(s.audible_ms, 0, "Spotify was never heard on the desktop");
        assert_eq!(s.sent, vec![Command::Play, Command::Pause, Command::Play, Command::Pause]);
    }

    #[test]
    fn scrolling_past_the_station_does_not_pause() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        for _ in 0..5 {
            s.station = false;
            s.run(750);
            s.station = true;
            s.run(500);
        }
        assert_eq!(s.sent, vec![Command::Play]);
        assert_eq!(s.state(), "Playing");
    }

    #[test]
    fn a_direct_pause_menu_signal_pauses_without_grace() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.paused_menu = Some(true);
        s.run(250);
        assert_eq!(s.sent.last(), Some(&Command::Pause));
        s.run(500);
        assert_eq!(s.spotify, Spotify::Paused);
        s.paused_menu = Some(false);
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing, "resuming the game resumes the music");
    }

    #[test]
    fn game_pause_seen_as_streams_stopping_pauses_after_the_grace() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.station = false; // the game stops running the station's streams in its pause menu
        s.run(3000);
        assert_eq!(s.spotify, Spotify::Paused);
        s.station = true;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing);
    }

    #[test]
    fn no_audio_route_means_no_playback() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.route = false;
        s.station = true;
        let out = s.run(2000);
        assert_eq!(s.spotify, Spotify::Paused, "without the hook Spotify would only be heard on the desktop");
        assert!(out.keep_lowered && !out.feed);
        s.route = true;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing);
    }

    #[test]
    fn manual_play_is_paused_again_by_default() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.run(500);
        s.spotify = Spotify::Playing; // the player pressed play in Spotify
        s.run(1500);
        assert_eq!(s.spotify, Spotify::Paused);
        assert_eq!(s.audible_ms, 0);
        assert_eq!(s.state(), "Idle");
    }

    #[test]
    fn manual_play_can_release_spotify_to_the_desktop() {
        let mut s = Sim::new(ManualPlayPolicy::Release);
        s.run(500);
        s.spotify = Spotify::Playing;
        let out = s.run(500);
        assert_eq!(s.state(), "Released");
        assert!(!out.keep_lowered, "the player chose the desktop: its volume comes back");
        // selecting the station takes it back without a pause/play cycle
        s.station = true;
        let out = s.run(500);
        assert_eq!(s.state(), "Playing");
        assert!(out.keep_lowered && out.feed);
        assert!(s.sent.is_empty());
    }

    #[test]
    fn the_player_pausing_on_the_station_is_respected() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.spotify = Spotify::Paused; // controller pause or Spotify's own button
        s.run(3000);
        assert_eq!(s.state(), "Suspended");
        assert_eq!(s.sent, vec![Command::Play], "not restarted behind the player's back");
        s.spotify = Spotify::Playing;
        s.run(500);
        assert_eq!(s.state(), "Playing");
        // leaving while suspended and coming back starts the music again
        s.spotify = Spotify::Paused;
        s.run(500);
        s.station = false;
        s.run(500);
        assert_eq!(s.state(), "Idle");
        s.station = true;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing);
    }

    #[test]
    fn slow_spotify_is_waited_for_not_spammed() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.lag_ms = 2000;
        s.station = true;
        s.run(3000);
        assert_eq!(s.spotify, Spotify::Playing);
        assert_eq!(s.sent, vec![Command::Play]);
    }

    #[test]
    fn unresponsive_spotify_backs_off_with_the_volume_down() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.deaf = true;
        let out = s.run(10_000);
        assert_eq!(s.sent.len() as u32, MAX_ATTEMPTS);
        assert_eq!(s.state(), "Recovering");
        assert!(out.keep_lowered && !out.feed);
        s.deaf = false;
        s.run(6000);
        assert_eq!(s.spotify, Spotify::Playing, "tries again after the back-off");
    }

    #[test]
    fn pause_that_never_lands_keeps_the_volume_down() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.deaf = true;
        s.station = false;
        let out = s.run(20_000);
        assert!(out.keep_lowered, "never restored while Spotify may still be playing");
        assert_eq!(s.audible_ms, 0);
    }

    #[test]
    fn spotify_closed_and_reopened_mid_game() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.spotify = Spotify::NotRunning;
        let out = s.run(1000);
        assert_eq!(s.state(), "Disconnected");
        assert!(out.keep_lowered, "a restarted Spotify must not come back loud");
        s.spotify = Spotify::Paused;
        s.run(1000);
        assert_eq!(s.spotify, Spotify::Playing, "the station is still on: playback resumes");
    }

    #[test]
    fn status_read_errors_do_not_trigger_commands() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        let sent = s.sent.len();
        s.spotify = Spotify::Unknown;
        s.station = false;
        s.run(2000);
        assert_eq!(s.sent.len(), sent);
        assert_eq!(s.state(), "Playing");
    }

    #[test]
    fn shutdown_waits_for_a_confirmed_pause() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.lag_ms = 700;
        s.c.begin_shutdown(s.now);
        let out = s.run(250);
        assert!(out.keep_lowered, "pause sent, not yet seen");
        assert_eq!(out.command, Some(Command::Pause));
        let out = s.run(1000);
        assert_eq!(s.c.finished(), Some(true));
        assert!(!out.keep_lowered);
        assert_eq!(s.audible_ms, 0);
    }

    #[test]
    fn shutdown_without_confirmation_leaves_the_volume_to_the_exit_guard() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.station = true;
        s.run(1000);
        s.deaf = true;
        s.c.begin_shutdown(s.now);
        let out = s.run(SHUTDOWN_DEADLINE_MS + 500);
        assert_eq!(s.c.finished(), Some(false));
        assert!(out.keep_lowered);
        assert!(s.sent.iter().filter(|c| **c == Command::Pause).count() >= 2, "pause re-sent while waiting");
    }

    #[test]
    fn shutdown_with_spotify_closed_restores_at_once() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.spotify = Spotify::NotRunning;
        s.run(500);
        s.c.begin_shutdown(s.now);
        let out = s.run(250);
        assert_eq!(s.c.finished(), Some(true));
        assert!(!out.keep_lowered);
    }

    #[test]
    fn shutdown_right_after_a_play_command_does_not_end_loud() {
        let mut s = Sim::new(ManualPlayPolicy::Pause);
        s.lag_ms = 1500;
        s.station = true;
        s.run(250); // play sent, still on its way
        assert_eq!(s.spotify, Spotify::Paused);
        s.c.begin_shutdown(s.now);
        s.run(SHUTDOWN_DEADLINE_MS + 2000);
        assert_eq!(s.c.finished(), Some(true));
        assert_eq!(s.spotify, Spotify::Paused);
        assert_eq!(s.audible_ms, 0);
    }

    #[test]
    fn never_audible_and_never_long_unfed_under_random_input() {
        // a small deterministic fuzz over station flapping, lag and Spotify hiccups
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..200 {
            let mut s = Sim::new(ManualPlayPolicy::Pause);
            s.lag_ms = rnd() % 2000;
            for _ in 0..40 {
                match rnd() % 10 {
                    0..=4 => s.station = !s.station,
                    5 => s.route = !s.route,
                    6 => s.spotify = Spotify::Unknown,
                    7 if s.spotify != Spotify::NotRunning => s.spotify = Spotify::Playing, // hand on the play button
                    8 => s.paused_menu = Some(rnd() % 2 == 0),
                    _ => {}
                }
                s.run(250 * (1 + rnd() % 12));
                if s.spotify == Spotify::Unknown {
                    s.spotify = Spotify::Paused;
                }
            }
            assert_eq!(s.audible_ms, 0, "exclusive mode must never let Spotify be heard on the desktop");
            s.c.begin_shutdown(s.now);
            s.run(SHUTDOWN_DEADLINE_MS + 500);
            assert_eq!(
                s.c.finished(),
                Some(true),
                "a responsive Spotify always confirms the pause: {:?} {:?} lag {} pending {:?}",
                s.c.state(),
                s.spotify,
                s.lag_ms,
                s.pending
            );
            assert_eq!(s.audible_ms, 0);
        }
    }
}
