//! The route of Spotify's audio into the game, as plain logic: the queue between the capture thread and the game's
//! mixer, the block each mixer tick plays, and when the station counts as playing.
//!
//! The plugin's capture thread pushes Spotify's samples into a [`Ring`]. The game's mixer runs every few milliseconds
//! and, for each of our station's streams, asks the [`Mixer`] for the tick's block; all streams of one tick get the
//! same block (taken from the ring once). [`Activity`] turns what the plugin sees in the game into the playback
//! controller's `station_active`.

use crate::dsp::{db_to_lin, Processor};
use std::sync::atomic::{AtomicU32, Ordering};

/// Frames per channel the game's mixer produces each tick.
pub const FRAMES: usize = 256;
/// The game's mixer rate.
pub const SAMPLE_RATE: f32 = 48_000.0;
/// Ring capacity in frames (about 1.4 s), a power of two.
pub const RING_FRAMES: usize = 1 << 16;
/// Start (again) only once this much is queued: 60 ms, enough to ride out the capture's packet jitter.
pub const PREROLL_FRAMES: u32 = 2_880;
/// More than this queued (300 ms, after a stall): drop the excess back to the pre-roll so the delay stays short.
pub const MAX_QUEUE_FRAMES: u32 = 14_400;
/// A stream's headroom outside +-24 dB is not a headroom: the block is written without compensation.
pub const MAX_HEADROOM_DB: f32 = 24.0;

/// Single-producer, single-consumer queue of stereo frames. Samples are stored as `f32` bits in relaxed atomics; the
/// write position is published with release ordering, so the reader never sees a frame before its samples. If the
/// writer ever laps a stalled reader the reader skips ahead (see [`Reader`]); torn audio, never undefined behaviour.
pub struct Ring {
    data: Box<[AtomicU32]>,
    written: AtomicU32,
}

impl Default for Ring {
    fn default() -> Self {
        Ring::new()
    }
}

impl Ring {
    pub fn new() -> Ring {
        Ring { data: (0..RING_FRAMES * 2).map(|_| AtomicU32::new(0)).collect(), written: AtomicU32::new(0) }
    }

    /// Producer only: append frames.
    pub fn push(&self, frames: impl IntoIterator<Item = (f32, f32)>) {
        let mut w = self.written.load(Ordering::Relaxed);
        for (l, r) in frames {
            let at = (w as usize & (RING_FRAMES - 1)) * 2;
            self.data[at].store(l.to_bits(), Ordering::Relaxed);
            self.data[at + 1].store(r.to_bits(), Ordering::Relaxed);
            w = w.wrapping_add(1);
        }
        self.written.store(w, Ordering::Release);
    }

    fn written(&self) -> u32 {
        self.written.load(Ordering::Acquire)
    }

    fn frame(&self, at: u32) -> (f32, f32) {
        let i = (at as usize & (RING_FRAMES - 1)) * 2;
        (f32::from_bits(self.data[i].load(Ordering::Relaxed)), f32::from_bits(self.data[i + 1].load(Ordering::Relaxed)))
    }
}

/// Counters for the log.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RouteStats {
    /// Blocks of Spotify audio played.
    pub blocks: u64,
    /// The queue ran dry while playing (a gap was heard; the reader waits for the pre-roll again).
    pub underruns: u64,
    /// The queue was too long and was cut back to the pre-roll.
    pub skips: u64,
    /// Blocks of silence given to the outgoing stream of a carrier song change.
    pub muted: u64,
    /// Ticks in which two or more of our streams ran.
    pub overlap_ticks: u64,
}

/// The consumer's position in a [`Ring`].
#[derive(Debug, Default)]
pub struct Reader {
    read: u32,
    primed: bool,
}

impl Reader {
    /// Frames queued and not yet played.
    pub fn queued(&self, ring: &Ring) -> u32 {
        ring.written().wrapping_sub(self.read).min(RING_FRAMES as u32)
    }

    /// Forget everything queued (feeding stopped): the next block starts from fresh audio after the pre-roll.
    pub fn drain(&mut self, ring: &Ring) {
        self.read = ring.written();
        self.primed = false;
    }

    /// Take one block into `l`/`r`. False (and the buffers untouched) while pre-rolling or after an underrun.
    pub fn take(&mut self, ring: &Ring, stats: &mut RouteStats, l: &mut [f32; FRAMES], r: &mut [f32; FRAMES]) -> bool {
        let w = ring.written();
        let mut avail = w.wrapping_sub(self.read);
        if avail > RING_FRAMES as u32 {
            // lapped: the reader was stalled for longer than the ring holds
            self.read = w.wrapping_sub(PREROLL_FRAMES);
            avail = PREROLL_FRAMES;
            stats.skips += 1;
        } else if avail > MAX_QUEUE_FRAMES {
            self.read = w.wrapping_sub(PREROLL_FRAMES);
            avail = PREROLL_FRAMES;
            stats.skips += 1;
        }
        if !self.primed {
            if avail < PREROLL_FRAMES {
                return false;
            }
            self.primed = true;
        }
        if avail < FRAMES as u32 {
            self.primed = false;
            stats.underruns += 1;
            return false;
        }
        for k in 0..FRAMES {
            let (a, b) = ring.frame(self.read.wrapping_add(k as u32));
            l[k] = a;
            r[k] = b;
        }
        self.read = self.read.wrapping_add(FRAMES as u32);
        true
    }
}

/// One tick's audio: left, right, and a mono mix for single-channel streams.
#[derive(Clone)]
pub struct Block {
    pub left: [f32; FRAMES],
    pub right: [f32; FRAMES],
    pub mono: [f32; FRAMES],
}

impl Block {
    pub const SILENT: Block = Block { left: [0.0; FRAMES], right: [0.0; FRAMES], mono: [0.0; FRAMES] };

    /// The samples for channel `index` of a stream with `channels` channels.
    pub fn channel(&self, index: usize, channels: usize) -> &[f32; FRAMES] {
        if channels == 1 {
            &self.mono
        } else if index.is_multiple_of(2) {
            &self.left
        } else {
            &self.right
        }
    }
}

/// The streams of ours seen in one tick, with their headroom (as `f32` bits, to compare exactly).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Seen {
    n: usize,
    id: [usize; 4],
    headroom: [u32; 4],
}

impl Seen {
    fn add(&mut self, id: usize, headroom: f32) {
        if self.id[..self.n.min(4)].contains(&id) {
            return;
        }
        if self.n < 4 {
            self.id[self.n] = id;
            self.headroom[self.n] = headroom.to_bits();
        }
        self.n += 1;
    }
}

fn real_headroom(db: f32) -> bool {
    db.is_finite() && db.abs() <= MAX_HEADROOM_DB
}

/// The linear gain that makes up for a stream's headroom (the game plays each stream `headroom` dB quieter after
/// our block is written, so the block is raised by the same amount).
pub fn headroom_gain(db: f32) -> f32 {
    if real_headroom(db) {
        db_to_lin(db)
    } else {
        1.0
    }
}

/// What the game's mixer plays for our station, tick by tick. Owned behind one lock by the plugin's hook; every call
/// is short (a block copy).
///
/// Our station needs a real music stream (the carrier) for the game to run streams for it; everything the carrier
/// produces is replaced. When the carrier changes songs, the next song starts a little before the last one stops, and
/// both would carry our block (heard twice as loud). So with exactly two of our streams of different songs in a
/// tick, the one that had been playing alone before (the outgoing song) gets silence from the next tick on.
pub struct Mixer {
    reader: Reader,
    processor: Option<Processor>,
    feed: bool,
    tick: Option<u32>,
    block: Block,
    seen: Seen,
    incumbent: usize,
    mute: usize,
    pub stats: RouteStats,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer::new()
    }
}

impl Mixer {
    pub fn new() -> Mixer {
        Mixer {
            reader: Reader::default(),
            processor: None,
            feed: false,
            tick: None,
            block: Block::SILENT,
            seen: Seen::default(),
            incumbent: 0,
            mute: 0,
            stats: RouteStats::default(),
        }
    }

    /// The audio chain applied to every block (normalizer, gain, limiter).
    pub fn set_processor(&mut self, p: Processor) {
        self.processor = Some(p);
    }

    pub fn processor(&self) -> Option<&Processor> {
        self.processor.as_ref()
    }

    pub fn processor_mut(&mut self) -> Option<&mut Processor> {
        self.processor.as_mut()
    }

    /// Whether Spotify's captured audio may be played. While false every block is silence and the queue is drained.
    pub fn set_feed(&mut self, feed: bool, ring: &Ring) {
        if feed && !self.feed {
            self.reader.drain(ring);
        }
        self.feed = feed;
    }

    pub fn queued_ms(&self, ring: &Ring) -> f32 {
        self.reader.queued(ring) as f32 * 1000.0 / SAMPLE_RATE
    }

    /// The block for stream `id` in mixer tick `tick`, and the gain to write it with.
    pub fn render(&mut self, ring: &Ring, tick: u32, id: usize, headroom_db: f32) -> (&Block, f32) {
        if self.tick != Some(tick) {
            self.next_tick(ring, tick);
        }
        self.seen.add(id, headroom_db);
        if id == self.mute {
            self.stats.muted += 1;
            return (&Block::SILENT, 1.0);
        }
        (&self.block, headroom_gain(headroom_db))
    }

    fn next_tick(&mut self, ring: &Ring, tick: u32) {
        let consecutive = self.tick.is_some_and(|t| tick == t.wrapping_add(1));
        let last = std::mem::take(&mut self.seen);
        if last.n >= 2 {
            self.stats.overlap_ticks += 1;
        }
        self.mute = 0;
        if !consecutive {
            self.incumbent = 0;
        } else if last.n == 1 {
            self.incumbent = last.id[0];
        } else if last.n == 2
            && self.incumbent != 0
            && last.id.contains(&self.incumbent)
            && last.headroom[0] != last.headroom[1]
            && real_headroom(f32::from_bits(last.headroom[0]))
            && real_headroom(f32::from_bits(last.headroom[1]))
        {
            self.mute = self.incumbent;
        }
        self.tick = Some(tick);
        let b = &mut self.block;
        if self.feed && self.reader.take(ring, &mut self.stats, &mut b.left, &mut b.right) {
            self.stats.blocks += 1;
            for k in 0..FRAMES {
                if let Some(p) = self.processor.as_mut() {
                    p.frame(&mut b.left[k], &mut b.right[k]);
                }
                b.mono[k] = 0.5 * (b.left[k] + b.right[k]);
            }
        } else {
            *b = Block::SILENT;
        }
    }
}

/// Our station's streams count as running if one ran this recently.
pub const STREAM_FRESH_MS: u64 = 500;
/// After the player tunes in, the game takes a moment to start the station's streams; the station counts as playing
/// meanwhile.
pub const TUNE_IN_MS: u64 = 3_000;

/// What the plugin sees in the game each tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameView {
    pub now_ms: u64,
    /// The player's radio is on and tuned to our station.
    pub tuned_ours: bool,
    /// The player's radio is on and tuned to another station.
    pub tuned_other: bool,
    /// When one of our station's streams last ran (None: never).
    pub stream_ms: Option<u64>,
    /// `world_radios` setting: radios in the world tuned to our station play Spotify too.
    pub world_radios: bool,
}

/// Decides whether the station plays for the player.
///
/// - Tuned to it on the player's own radio: yes, as long as its streams run (the pause menu stops them).
/// - After that, while the game goes on running its streams (the player left the car with the radio on, a cutscene):
///   yes, until the streams stop or the player tunes elsewhere.
/// - With `world_radios`: whenever the game runs its streams at all.
#[derive(Debug, Default)]
pub struct Activity {
    tuned_at: Option<u64>,
    own_run: bool,
}

impl Activity {
    pub fn update(&mut self, v: &GameView) -> bool {
        let stream = v.stream_ms.is_some_and(|t| v.now_ms.saturating_sub(t) <= STREAM_FRESH_MS);
        if v.tuned_ours {
            self.tuned_at.get_or_insert(v.now_ms);
            self.own_run = true;
        } else {
            self.tuned_at = None;
            if v.tuned_other || !stream {
                self.own_run = false;
            }
        }
        let starting = self.tuned_at.is_some_and(|t| v.now_ms.saturating_sub(t) < TUNE_IN_MS);
        (v.tuned_ours && (stream || starting)) || (self.own_run && stream) || (v.world_radios && stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(ring: &Ring, n: usize, v: f32) {
        ring.push((0..n).map(|_| (v, -v)));
    }

    #[test]
    fn reader_waits_for_the_preroll_then_plays_in_order() {
        let ring = Ring::new();
        let mut rd = Reader::default();
        let mut st = RouteStats::default();
        let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
        ring.push((0..PREROLL_FRAMES as usize - 1).map(|i| (i as f32, 0.0)));
        assert!(!rd.take(&ring, &mut st, &mut l, &mut r));
        ring.push([(1e6, 0.0)]);
        assert!(rd.take(&ring, &mut st, &mut l, &mut r));
        assert_eq!(l[0], 0.0);
        assert_eq!(l[255], 255.0);
        assert!(rd.take(&ring, &mut st, &mut l, &mut r));
        assert_eq!(l[0], 256.0);
    }

    #[test]
    fn underrun_restarts_the_preroll_and_long_queues_are_cut() {
        let ring = Ring::new();
        let mut rd = Reader::default();
        let mut st = RouteStats::default();
        let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
        fill(&ring, PREROLL_FRAMES as usize, 0.5);
        let mut played = 0;
        while rd.take(&ring, &mut st, &mut l, &mut r) {
            played += 1;
        }
        assert_eq!(played, PREROLL_FRAMES as usize / FRAMES);
        assert_eq!(st.underruns, 1);
        fill(&ring, 100, 0.5);
        assert!(!rd.take(&ring, &mut st, &mut l, &mut r), "pre-roll again after an underrun");
        fill(&ring, MAX_QUEUE_FRAMES as usize + 10, 0.5);
        assert!(rd.take(&ring, &mut st, &mut l, &mut r));
        assert_eq!(st.skips, 1);
        assert_eq!(rd.queued(&ring), PREROLL_FRAMES - FRAMES as u32);
    }

    #[test]
    fn a_lapped_reader_skips_ahead() {
        let ring = Ring::new();
        let mut rd = Reader::default();
        let mut st = RouteStats::default();
        let (mut l, mut r) = ([0.0; FRAMES], [0.0; FRAMES]);
        fill(&ring, RING_FRAMES + 1000, 0.25);
        assert!(rd.take(&ring, &mut st, &mut l, &mut r));
        assert_eq!(st.skips, 1);
        assert_eq!(l[0], 0.25);
    }

    fn feeding_mixer(ring: &Ring) -> Mixer {
        let mut m = Mixer::new();
        m.set_feed(true, ring);
        fill(ring, 20_000, 0.1);
        m
    }

    #[test]
    fn every_stream_of_a_tick_gets_the_same_block_with_its_own_headroom() {
        let ring = Ring::new();
        let mut m = Mixer::new();
        m.set_feed(true, &ring);
        fill(&ring, 4_000, 0.1);
        let (b, g) = m.render(&ring, 1, 0xa, 6.0);
        let first = b.left[0];
        assert!((g - db_to_lin(6.0)).abs() < 1e-6);
        let (b, g) = m.render(&ring, 1, 0xb, 0.0);
        assert_eq!(b.left[0], first);
        assert_eq!(g, 1.0);
        assert!((b.right[3] + 0.1).abs() < 1e-6);
        assert_eq!(b.mono[3], 0.0);
        assert_eq!(m.stats.blocks, 1, "one block per tick");
        assert_eq!(headroom_gain(f32::NAN), 1.0);
        assert_eq!(headroom_gain(80.0), 1.0);
    }

    #[test]
    fn without_feed_every_block_is_silence() {
        let ring = Ring::new();
        let mut m = Mixer::new();
        fill(&ring, 20_000, 0.7);
        let (b, _) = m.render(&ring, 1, 1, 0.0);
        assert!(b.left.iter().all(|&x| x == 0.0));
        m.set_feed(true, &ring);
        let (b, _) = m.render(&ring, 2, 1, 0.0);
        assert!(b.left.iter().all(|&x| x == 0.0), "old audio is drained when feeding starts");
    }

    #[test]
    fn the_outgoing_song_is_muted_during_a_carrier_change() {
        let ring = Ring::new();
        let mut m = feeding_mixer(&ring);
        let loud = |b: &Block| b.left.iter().any(|&x| x != 0.0);
        // song A alone
        for t in 1..=3 {
            assert!(loud(m.render(&ring, t, 0xa, 2.67).0));
        }
        // song B starts while A plays out: both get audio in the first tick, A gets silence after
        assert!(loud(m.render(&ring, 4, 0xa, 2.67).0));
        assert!(loud(m.render(&ring, 4, 0xb, 2.16).0));
        assert!(!loud(m.render(&ring, 5, 0xa, 2.67).0));
        assert!(loud(m.render(&ring, 5, 0xb, 2.16).0));
        assert_eq!(m.stats.muted, 1);
        // B alone, then B is the incumbent
        assert!(loud(m.render(&ring, 6, 0xb, 2.16).0));
        assert!(loud(m.render(&ring, 7, 0xb, 2.16).0));
        assert_eq!(m.stats.overlap_ticks, 2);
    }

    #[test]
    fn two_radios_on_the_same_song_both_keep_the_audio() {
        let ring = Ring::new();
        let mut m = feeding_mixer(&ring);
        m.render(&ring, 1, 0xa, 1.0);
        for t in 2..6 {
            assert!(m.render(&ring, t, 0xa, 1.0).0.left[0] != 0.0);
            assert!(m.render(&ring, t, 0xc, 1.0).0.left[0] != 0.0);
        }
        assert_eq!(m.stats.muted, 0);
    }

    #[test]
    fn a_gap_in_ticks_forgets_the_incumbent() {
        let ring = Ring::new();
        let mut m = feeding_mixer(&ring);
        m.render(&ring, 1, 0xa, 1.0);
        m.render(&ring, 9, 0xa, 1.0);
        m.render(&ring, 9, 0xb, 2.0);
        assert!(m.render(&ring, 10, 0xa, 1.0).0.left[0] != 0.0);
        assert_eq!(m.stats.muted, 0);
    }

    fn view(now_ms: u64, tuned_ours: bool, tuned_other: bool, stream_ms: Option<u64>) -> GameView {
        GameView { now_ms, tuned_ours, tuned_other, stream_ms, world_radios: false }
    }

    #[test]
    fn tuning_in_counts_at_once_and_stops_when_the_streams_stop() {
        let mut a = Activity::default();
        assert!(a.update(&view(0, true, false, None)), "starting");
        assert!(a.update(&view(2_000, true, false, None)));
        assert!(!a.update(&view(3_500, true, false, None)), "never started");
        let mut a = Activity::default();
        assert!(a.update(&view(0, true, false, Some(0))));
        assert!(a.update(&view(5_000, true, false, Some(4_900))));
        assert!(!a.update(&view(6_000, true, false, Some(4_900))), "pause menu: streams stopped");
    }

    #[test]
    fn leaving_the_car_keeps_playing_while_the_game_does() {
        let mut a = Activity::default();
        assert!(a.update(&view(0, true, false, Some(0))));
        assert!(a.update(&view(1_000, false, false, Some(990))), "out of the car, radio still running");
        assert!(!a.update(&view(2_000, false, false, Some(1_000))), "streams stopped");
        assert!(!a.update(&view(2_100, false, false, Some(2_100))), "a world radio does not count by default");
        let mut a = Activity::default();
        a.update(&view(0, true, false, Some(0)));
        assert!(!a.update(&view(100, false, true, Some(100))), "tuned to another station");
    }

    #[test]
    fn world_radios_count_when_enabled() {
        let mut a = Activity::default();
        let mut v = view(1_000, false, false, Some(900));
        assert!(!a.update(&v));
        v.world_radios = true;
        assert!(a.update(&v));
    }
}
