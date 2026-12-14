//! Tempo and beat phase of the music, from the audio itself, so the player's in-car dance can follow the song.
//!
//! Method: an onset envelope (rise of the short-term log energy, 512-sample hops), its autocorrelation over the last
//! few seconds for every lag between 60 and 200 BPM (weighted gently towards 120 BPM, where dance music sits, to
//! settle half/double-tempo ambiguity), then the beat phase that best lines up with the envelope's peaks.

/// Samples per envelope frame.
pub const HOP: usize = 512;
/// Seconds of envelope kept and analysed.
pub const WINDOW_S: f32 = 8.0;
pub const MIN_BPM: f32 = 60.0;
pub const MAX_BPM: f32 = 200.0;

#[derive(Debug, Clone)]
pub struct Tracker {
    rate: f32,
    acc: f32,
    n: usize,
    last_db: f32,
    env: Vec<f32>,
    cap: usize,
    /// Total frames produced (the envelope's end, in frames since start).
    frames: u64,
}

/// A tempo estimate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    pub bpm: f32,
    /// Seconds from the end of the analysed audio back to the last beat (0 <= ago < one beat).
    pub ago_s: f32,
    /// How clearly the tempo stands out (0..1); below ~0.1 there is no steady beat.
    pub confidence: f32,
}

impl Tracker {
    pub fn new(sample_rate: f32) -> Tracker {
        let cap = (WINDOW_S * sample_rate / HOP as f32) as usize;
        Tracker { rate: sample_rate, acc: 0.0, n: 0, last_db: -100.0, env: Vec::with_capacity(cap), cap, frames: 0 }
    }

    fn frame_rate(&self) -> f32 {
        self.rate / HOP as f32
    }

    pub fn push(&mut self, l: f32, r: f32) {
        let m = 0.5 * (l + r);
        self.acc += m * m;
        self.n += 1;
        if self.n == HOP {
            let db = 10.0 * (self.acc / HOP as f32 + 1e-10).log10();
            let onset = (db - self.last_db).max(0.0);
            self.last_db = db;
            if self.env.len() == self.cap {
                self.env.remove(0);
            }
            self.env.push(onset);
            self.frames += 1;
            self.acc = 0.0;
            self.n = 0;
        }
    }

    /// The current estimate, once a few seconds of audio are in.
    pub fn estimate(&self) -> Option<Beat> {
        let fr = self.frame_rate();
        if (self.env.len() as f32) < fr * 4.0 {
            return None;
        }
        let mean = self.env.iter().sum::<f32>() / self.env.len() as f32;
        let e: Vec<f32> = self.env.iter().map(|x| x - mean).collect();
        let energy: f32 = e.iter().map(|x| x * x).sum();
        if energy <= 1e-6 {
            return None;
        }
        let lo = (fr * 60.0 / MAX_BPM).floor().max(1.0) as usize;
        let hi = (fr * 60.0 / MIN_BPM).ceil() as usize;
        let mut best = (0usize, f32::MIN, 0f32);
        for lag in lo..=hi.min(e.len() / 2) {
            let ac: f32 = e[lag..].iter().zip(&e).map(|(a, b)| a * b).sum::<f32>() / (e.len() - lag) as f32;
            let bpm = 60.0 * fr / lag as f32;
            // log-Gaussian prior around 120 BPM, one octave wide
            let w = (-0.5 * ((bpm / 120.0).log2() / 1.0).powi(2)).exp();
            let score = ac * w;
            if score > best.1 {
                best = (lag, score, ac);
            }
        }
        let (lag, _, ac) = best;
        if lag == 0 {
            return None;
        }
        // refine the period with a parabola through the neighbouring lags
        let acf = |l: usize| e[l..].iter().zip(&e).map(|(a, b)| a * b).sum::<f32>() / (e.len() - l) as f32;
        let (a, b, c) = (acf(lag - 1), ac, acf(lag + 1));
        let d = a - 2.0 * b + c;
        let shift = if d.abs() > 1e-12 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
        let period = lag as f32 + shift;
        // phase: the offset (from the end, in frames) whose comb of beats collects the most onset
        let steps = period.ceil() as usize;
        let mut phase = (0usize, f32::MIN);
        for p in 0..steps {
            let mut sum = 0.0;
            let mut k = 0.0;
            loop {
                let back = p as f32 + k * period;
                let idx = e.len() as f32 - 1.0 - back;
                if idx < 0.0 {
                    break;
                }
                sum += self.env[idx.round() as usize];
                k += 1.0;
            }
            if sum > phase.1 {
                phase = (p, sum);
            }
        }
        let confidence = (ac / (energy / e.len() as f32)).clamp(0.0, 1.0);
        Some(Beat { bpm: 60.0 * fr / period, ago_s: (phase.0 as f32 + 0.5) / fr, confidence })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click track: short noise bursts on every beat, a quieter one off the beat.
    fn clicks(bpm: f32, seconds: f32, offset_s: f32) -> Tracker {
        let rate = 48_000.0;
        let mut t = Tracker::new(rate);
        let per = 60.0 / bpm;
        let mut seed = 1u32;
        for i in 0..(seconds * rate) as usize {
            let time = i as f32 / rate - offset_s;
            let ph = time.rem_euclid(per);
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            let amp = if ph < 0.03 {
                0.8
            } else if (ph - per / 2.0).abs() < 0.015 {
                0.15
            } else {
                0.005
            };
            t.push(noise * amp, noise * amp);
        }
        t
    }

    #[test]
    fn finds_common_tempos() {
        for bpm in [88.0f32, 100.0, 120.0, 128.0, 140.0] {
            let b = clicks(bpm, 10.0, 0.0).estimate().unwrap();
            assert!((b.bpm - bpm).abs() < 2.5, "{bpm}: got {}", b.bpm);
            assert!(b.confidence > 0.1, "{bpm}: confidence {}", b.confidence);
        }
    }

    #[test]
    fn finds_the_beat_phase() {
        let bpm = 120.0;
        let per = 0.5;
        for offset in [0.0f32, 0.1, 0.25, 0.4] {
            let t = clicks(bpm, 10.0, offset);
            let b = t.estimate().unwrap();
            // the end of the analysed audio, in seconds since the start of the track
            let end = t.frames as f32 * HOP as f32 / 48_000.0;
            let beat_at = end - b.ago_s;
            let err = (beat_at - offset).rem_euclid(per);
            let err = err.min(per - err);
            assert!(err < 0.03, "offset {offset}: off by {err}");
        }
    }

    #[test]
    fn silence_and_short_input_give_nothing() {
        let mut t = Tracker::new(48_000.0);
        for _ in 0..48_000 {
            t.push(0.0, 0.0);
        }
        assert_eq!(t.estimate(), None);
        let mut t = Tracker::new(48_000.0);
        for _ in 0..48_000 * 10 {
            t.push(0.0, 0.0);
        }
        assert_eq!(t.estimate(), None);
    }
}
