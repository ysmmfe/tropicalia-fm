//! Audio processing for what goes into the game: loudness measurement (ITU-R BS.1770 K-weighting), an adaptive
//! loudness normalizer and a peak limiter.
//!
//! Why: the game's radio songs are mastered for about -14 LUFS at the listener (to be confirmed in game: manual test
//! A-01), the same as Spotify's default normalization. Spotify's audio reaches us
//! at whatever level its own settings leave it: streamed songs at -14 LUFS with Spotify's "Normal" normalization and
//! its slider at 100 %, but 5-15 dB lower with the slider down, the "Quiet" level, or normalization settings that
//! differ; players of similar mods have reported -25 to -29 LUFS. A fixed gain cannot fix that for everyone, and a
//! big fixed gain clips loud masters. So the level is *measured* and steered to the target, slowly enough that the
//! music's own dynamics are kept, and a limiter guarantees no sample leaves above the ceiling whatever the gain.
//!
//! Design:
//! - Loudness: K-weighted mean square of both channels, integrated with a long exponential window (`WINDOW_S`), so
//!   only the overall level is followed, not phrases or drum hits. Blocks quieter than `GATE_LUFS` (silence, fades,
//!   pauses between songs) are not measured and freeze the gain: silence never pumps the gain up.
//! - Gain: target - measured, inside +-`DEADBAND_LU` nothing moves; clamped to `[-max_cut, +max_boost]`; ramped at
//!   most `DOWN_DB_PER_S` down and `UP_DB_PER_S` up, sample by sample, so changes are inaudible.
//! - Limiter: instant attack, smooth release, ceiling `CEILING_DBFS`. Because the gain for each sample is computed
//!   from that same sample's peak, nothing goes over the ceiling (no look-ahead needed for that guarantee; the cost is
//!   a little distortion on the rare peaks it catches, which the normalizer keeps rare).

/// Loudness window (time constant of the exponential integration).
pub const WINDOW_S: f32 = 8.0;
/// The range of the player's own volume for the station, in dB.
pub const USER_MIN_DB: f32 = -30.0;
pub const USER_MAX_DB: f32 = 6.0;
/// The volume changes over about this long, so a key press is not a click.
const USER_EASE_S: f32 = 0.05;

/// Measurement gate: blocks under this are not measured and freeze the gain.
pub const GATE_LUFS: f32 = -50.0;
/// No gain change while the measurement is this close to the target.
pub const DEADBAND_LU: f32 = 1.0;
pub const DOWN_DB_PER_S: f32 = 3.0;
pub const UP_DB_PER_S: f32 = 1.5;
/// Before this much music was measured the normalizer does not move (a song's first notes are no measurement).
pub const WARMUP_S: f32 = 3.0;
pub const CEILING_DBFS: f32 = -1.0;
pub const LIMITER_RELEASE_S: f32 = 0.15;
/// Measurement blocks (gate decisions) are this long.
const BLOCK_S: f32 = 0.1;

pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

#[derive(Clone, Copy, Debug)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    #[inline]
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// The two K-weighting stages of BS.1770 (high shelf, then high pass) for any sample rate.
fn k_weighting(fs: f64) -> [Biquad; 2] {
    use std::f64::consts::PI;
    // stage 1: high shelf (+4 dB above ~1.5 kHz)
    let (f0, g, q) = (1_681.974_450_955_533, 3.999_843_853_973_347, 0.707_175_236_955_419_6);
    let k = (PI * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        z: [0.0; 2],
    };
    // stage 2: high pass (~38 Hz)
    let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
    let k = (PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let hp = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] };
    [shelf, hp]
}

/// Long-window loudness meter for interleaved stereo.
#[derive(Clone, Debug)]
pub struct Meter {
    k: [[Biquad; 2]; 2],
    block_len: usize,
    block_n: usize,
    block_sum: f64,
    /// exponentially integrated mean square of gated blocks (None: nothing measured yet)
    ms: Option<f64>,
    alpha: f64,
    measured_s: f32,
}

impl Meter {
    pub fn new(sample_rate: f32) -> Meter {
        let k = k_weighting(sample_rate as f64);
        let block_len = (sample_rate * BLOCK_S) as usize;
        Meter {
            k: [k, k],
            block_len,
            block_n: 0,
            block_sum: 0.0,
            ms: None,
            alpha: 1.0 - (-(BLOCK_S as f64) / WINDOW_S as f64).exp(),
            measured_s: 0.0,
        }
    }

    /// Feed one stereo frame. Returns true when a block was completed.
    #[inline]
    pub fn push(&mut self, l: f32, r: f32) -> bool {
        let sl = self.k[0][0].run(l as f64);
        let yl = self.k[0][1].run(sl);
        let sr = self.k[1][0].run(r as f64);
        let yr = self.k[1][1].run(sr);
        self.block_sum += yl * yl + yr * yr;
        self.block_n += 1;
        if self.block_n < self.block_len {
            return false;
        }
        let ms = self.block_sum / self.block_n as f64;
        self.block_n = 0;
        self.block_sum = 0.0;
        if loudness_of(ms) >= GATE_LUFS {
            self.ms = Some(match self.ms {
                None => ms,
                Some(m) => m + self.alpha * (ms - m),
            });
            self.measured_s += BLOCK_S;
        }
        true
    }

    /// Integrated loudness of the measured music (LUFS); None before anything passed the gate.
    pub fn loudness(&self) -> Option<f32> {
        self.ms.map(loudness_of)
    }

    /// Seconds of music measured so far.
    pub fn measured_s(&self) -> f32 {
        self.measured_s
    }
}

fn loudness_of(mean_square_sum: f64) -> f32 {
    (-0.691 + 10.0 * mean_square_sum.max(1e-20).log10()) as f32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub sample_rate: f32,
    pub normalize: bool,
    pub target_lufs: f32,
    pub max_boost_db: f32,
    pub max_cut_db: f32,
    pub gain_db: f32,
    pub limiter: bool,
}

impl Settings {
    pub fn from_config(a: &crate::config::Audio, sample_rate: f32) -> Settings {
        Settings {
            sample_rate,
            normalize: a.normalize,
            target_lufs: a.target_lufs,
            max_boost_db: a.max_boost_db,
            max_cut_db: a.max_cut_db,
            gain_db: a.gain_db,
            limiter: a.prevent_clipping,
        }
    }
}

/// The whole chain: meter -> normalizer gain -> fixed gain -> limiter. Runs on the game's audio thread: no
/// allocation, no locks, a few multiply-adds per sample.
#[derive(Clone, Debug)]
pub struct Processor {
    s: Settings,
    meter: Meter,
    /// normalizer gain now and where it is heading (dB)
    norm_db: f32,
    want_db: f32,
    up_step: f32,
    down_step: f32,
    fixed: f32,
    /// the player's own volume for the station: where it is and where it is going (linear), eased in 50 ms
    user: f32,
    user_target: f32,
    user_k: f32,
    ceiling: f32,
    env: f32,
    release: f32,
    limited: u64,
}

impl Processor {
    pub fn new(s: Settings) -> Processor {
        Processor {
            s,
            meter: Meter::new(s.sample_rate),
            norm_db: 0.0,
            want_db: 0.0,
            up_step: UP_DB_PER_S / s.sample_rate,
            down_step: DOWN_DB_PER_S / s.sample_rate,
            fixed: db_to_lin(s.gain_db),
            user: 1.0,
            user_target: 1.0,
            user_k: 1.0 - (-1.0 / (USER_EASE_S * s.sample_rate)).exp(),
            ceiling: db_to_lin(CEILING_DBFS),
            env: 0.0,
            release: (-1.0 / (LIMITER_RELEASE_S * s.sample_rate)).exp(),
            limited: 0,
        }
    }

    /// The player's own volume for the station, in dB (clamped to `USER_MIN_DB..=USER_MAX_DB`). It comes after the
    /// normalizer, so it moves the level the normalizer settled on, and before the limiter, so it can never clip.
    pub fn set_user_db(&mut self, db: f32) {
        let db = if db.is_finite() { db.clamp(USER_MIN_DB, USER_MAX_DB) } else { 0.0 };
        self.user_target = db_to_lin(db);
    }

    pub fn settings(&self) -> &Settings {
        &self.s
    }

    /// The normalizer's gain now (dB).
    pub fn normalizer_db(&self) -> f32 {
        self.norm_db
    }

    /// Loudness measured before the normalizer (LUFS).
    pub fn input_lufs(&self) -> Option<f32> {
        self.meter.loudness()
    }

    /// Samples the limiter had to turn down so far.
    pub fn limited_samples(&self) -> u64 {
        self.limited
    }

    /// Process one stereo frame in place.
    #[inline]
    pub fn frame(&mut self, l: &mut f32, r: &mut f32) {
        if self.s.normalize {
            if self.meter.push(*l, *r) {
                self.retarget();
            }
            if self.norm_db < self.want_db {
                self.norm_db = (self.norm_db + self.up_step).min(self.want_db);
            } else if self.norm_db > self.want_db {
                self.norm_db = (self.norm_db - self.down_step).max(self.want_db);
            }
        }
        if self.user != self.user_target {
            self.user += (self.user_target - self.user) * self.user_k;
            if (self.user - self.user_target).abs() < 1e-5 {
                self.user = self.user_target;
            }
        }
        let g = self.fixed * self.user * if self.norm_db == 0.0 { 1.0 } else { db_to_lin(self.norm_db) };
        let (mut a, mut b) = (*l * g, *r * g);
        if self.s.limiter {
            let peak = a.abs().max(b.abs());
            self.env = if peak > self.env { peak } else { peak + self.release * (self.env - peak) };
            if self.env > self.ceiling {
                let k = self.ceiling / self.env;
                a *= k;
                b *= k;
                self.limited += 1;
            }
        }
        *l = a;
        *r = b;
    }

    /// Process interleaved stereo in place.
    pub fn process(&mut self, interleaved: &mut [f32]) {
        for [l, r] in interleaved.as_chunks_mut::<2>().0 {
            self.frame(l, r);
        }
    }

    fn retarget(&mut self) {
        let Some(measured) = self.meter.loudness() else { return };
        if self.meter.measured_s() < WARMUP_S {
            return;
        }
        // the meter sees the signal before the normalizer: the gain that would put it on target
        let needed = self.s.target_lufs - measured;
        if (needed - self.want_db).abs() <= DEADBAND_LU {
            return;
        }
        self.want_db = needed.clamp(-self.s.max_cut_db, self.s.max_boost_db);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn sine(freq: f32, amp: f32, seconds: f32) -> Vec<f32> {
        let n = (FS * seconds) as usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = amp * (2.0 * std::f32::consts::PI * freq * i as f32 / FS).sin();
            v.push(x);
            v.push(x);
        }
        v
    }

    /// Deterministic pink-ish noise (sum of octaves of white noise), like music's spectrum.
    fn noise(amp: f32, seconds: f32, seed: u64) -> Vec<f32> {
        let n = (FS * seconds) as usize;
        let mut s = seed | 1;
        let mut rows = [0f32; 8];
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            for (k, row) in rows.iter_mut().enumerate() {
                if i % (1 << k) == 0 {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    *row = (s >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0;
                }
            }
            let x = amp * rows.iter().sum::<f32>() / 8.0;
            v.push(x);
            v.push(x * 0.9);
        }
        v
    }

    fn measure(signal: &[f32]) -> f32 {
        let mut m = Meter::new(FS);
        for [l, r] in signal.as_chunks::<2>().0 {
            m.push(*l, *r);
        }
        m.loudness().unwrap()
    }

    fn peak(signal: &[f32]) -> f32 {
        signal.iter().fold(0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn meter_matches_bs1770_reference_tone() {
        // BS.1770: a 997 Hz sine at 0 dBFS in both channels reads 0 LUFS (each channel alone -3.01).
        let l = measure(&sine(997.0, 1.0, 10.0));
        assert!((l - 0.0).abs() < 0.1, "{l}");
        let l = measure(&sine(997.0, db_to_lin(-20.0), 10.0));
        assert!((l + 20.0).abs() < 0.1, "{l}");
    }

    #[test]
    fn k_weighting_shapes_the_spectrum() {
        // reference response of the BS.1770 48 kHz filters: +0.69 dB at 997 Hz (which the -0.691 offset cancels),
        // +4.04 dB at 10 kHz, -13.3 dB at 20 Hz
        let hi = measure(&sine(10_000.0, db_to_lin(-20.0), 5.0));
        assert!((hi - (-20.0 + 4.04 - 0.69)).abs() < 0.1, "{hi}");
        let lo = measure(&sine(20.0, db_to_lin(-20.0), 5.0));
        assert!(lo < -25.0, "{lo}");
    }

    #[test]
    fn silence_is_not_measured() {
        let mut m = Meter::new(FS);
        for _ in 0..(FS as usize * 5) {
            m.push(0.0, 0.0);
        }
        assert_eq!(m.loudness(), None);
    }

    fn run(p: &mut Processor, mut signal: Vec<f32>) -> Vec<f32> {
        p.process(&mut signal);
        signal
    }

    fn settings() -> Settings {
        let mut s = Settings::from_config(&crate::config::Config::default().audio, FS);
        s.max_boost_db = 12.0;
        s
    }

    #[test]
    fn a_quiet_spotify_is_brought_to_the_target() {
        // music 10 dB under the game's level (Spotify slider low, "Quiet" mode, ...)
        let input = noise(0.2, 40.0, 7);
        let before = measure(&input);
        let mut p = Processor::new(Settings { target_lufs: before + 10.0, ..settings() });
        let out = run(&mut p, input.clone());
        let tail = &out[out.len() - (FS as usize * 2 * 10)..];
        let after = measure(tail);
        assert!((after - (before + 10.0)).abs() < 1.5, "before {before} after {after}");
        assert!(peak(&out) <= db_to_lin(CEILING_DBFS) + 1e-6, "never over the ceiling");
    }

    #[test]
    fn the_boost_is_bounded() {
        let input = noise(0.01, 60.0, 3);
        let before = measure(&input);
        let mut p = Processor::new(Settings { target_lufs: before + 30.0, ..settings() });
        run(&mut p, input);
        assert!(p.normalizer_db() <= 12.0 + 1e-3);
        assert!(p.normalizer_db() > 11.0, "{}", p.normalizer_db());
    }

    #[test]
    fn a_loud_master_is_turned_down_and_never_clips() {
        let input = noise(1.6, 30.0, 11); // over full scale already
        let before = measure(&input);
        let mut p = Processor::new(Settings { target_lufs: before - 4.0, ..settings() });
        let out = run(&mut p, input);
        assert!(p.normalizer_db() < -3.0, "{}", p.normalizer_db());
        assert!(peak(&out) <= db_to_lin(CEILING_DBFS) + 1e-6);
        assert!(p.limited_samples() > 0);
    }

    #[test]
    fn music_on_target_is_left_alone() {
        let input = noise(0.3, 20.0, 5);
        let level = measure(&input);
        let mut p = Processor::new(Settings { target_lufs: level, ..settings() });
        let out = run(&mut p, input.clone());
        assert_eq!(p.normalizer_db(), 0.0, "inside the deadband nothing moves");
        // and the signal is bit-identical where the limiter is idle
        let unlimited = out.iter().zip(&input).filter(|(a, b)| a != b).count();
        assert_eq!(unlimited as u64, p.limited_samples() * 2);
    }

    #[test]
    fn silence_does_not_pump_the_gain() {
        let mut p = Processor::new(Settings { target_lufs: -14.0, ..settings() });
        let mut signal = noise(0.25, 10.0, 9);
        let tuned = {
            run(&mut p, signal.clone());
            p.normalizer_db()
        };
        signal.iter_mut().for_each(|x| *x = 0.0);
        run(&mut p, signal); // ten seconds of pause between songs
        assert!((p.normalizer_db() - tuned).abs() < 0.01, "{} vs {tuned}", p.normalizer_db());
    }

    #[test]
    fn gain_changes_are_slow_ramps() {
        let mut p = Processor::new(Settings { target_lufs: -14.0, ..settings() });
        let mut signal = noise(0.05, 20.0, 13);
        let mut last = 0.0;
        let mut worst = 0f32;
        for block in signal.chunks_mut(512) {
            p.process(block);
            worst = worst.max((p.normalizer_db() - last).abs());
            last = p.normalizer_db();
        }
        // 256 frames at UP_DB_PER_S
        assert!(worst <= UP_DB_PER_S * 256.0 / FS + 1e-4, "{worst}");
    }

    #[test]
    fn the_players_volume_eases_in_and_is_clamped() {
        let mut p = Processor::new(Settings { normalize: false, limiter: false, ..settings() });
        p.set_user_db(-6.0);
        let (mut l, mut r) = (0.5f32, 0.5f32);
        p.frame(&mut l, &mut r);
        assert!(l > 0.49, "no jump on the first sample: {l}");
        for _ in 0..(FS as usize / 2) {
            l = 0.5;
            r = 0.5;
            p.frame(&mut l, &mut r);
        }
        assert!((l - 0.5 * db_to_lin(-6.0)).abs() < 1e-3, "{l}");
        p.set_user_db(99.0);
        for _ in 0..(FS as usize / 2) {
            l = 0.1;
            r = 0.1;
            p.frame(&mut l, &mut r);
        }
        assert!((l - 0.1 * db_to_lin(USER_MAX_DB)).abs() < 1e-3);
        p.set_user_db(f32::NAN);
        assert_eq!(p.user_target, 1.0);
    }

    #[test]
    fn fixed_gain_and_disabled_stages() {
        let s = Settings { normalize: false, limiter: false, gain_db: -6.0, ..settings() };
        let mut p = Processor::new(s);
        let mut x = [0.5f32, -0.5];
        p.process(&mut x);
        assert!((x[0] - 0.5 * db_to_lin(-6.0)).abs() < 1e-6);
        let mut p = Processor::new(Settings { normalize: false, limiter: false, gain_db: 0.0, ..settings() });
        let mut x = [3.0f32, -3.0];
        p.process(&mut x);
        assert_eq!(x, [3.0, -3.0], "with everything off the chain is transparent");
    }
}
