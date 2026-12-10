//! Hearing what you sing: the mic through the recorder's input (audio/record.rs), the newest 2048 samples looked at
//! every 35 ms with YIN (the first dip under a threshold, then the bottom of that dip, then a parabola through it),
//! steadied by the middle of the last nine readings and a slow follow, as EAR > EAR AND VOICE's singing checks want.

use std::sync::{Arc, Mutex};

/// Samples looked at for each reading.
pub const FRAME: usize = 2048;
/// The lowest and highest pitch it listens for (Hz).
const LOW_HZ: f32 = 65.0;
const HIGH_HZ: f32 = 1100.0;

/// How loud you sing, as the mic is set for it: the gain on the input, how loud a frame must be to count, and how
/// sure YIN must be.
#[derive(Clone, Copy)]
pub struct Gate {
    pub gain: f32,
    pub rms: f32,
    pub yin: f32,
}

/// SOFT, MEDIUM, LOUD.
pub const GATES: [Gate; 3] =
    [Gate { gain: 3.0, rms: 0.002, yin: 0.25 }, Gate { gain: 1.0, rms: 0.005, yin: 0.2 }, Gate { gain: 0.4, rms: 0.008, yin: 0.15 }];

/// The frame's loudness (root of the mean square).
pub fn rms(buf: &[f32]) -> f32 {
    if buf.is_empty() {
        return 0.0;
    }
    (buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32).sqrt()
}

/// The pitch in one frame (Hz), or None: too quiet, or nothing clear enough.
pub fn yin(buf: &[f32], sr: f32, gate: Gate) -> Option<f32> {
    let n = buf.len();
    if n < 64 || rms(buf) < gate.rms {
        return None;
    }
    let min_l = (sr / HIGH_HZ).floor() as usize;
    let max_l = (n / 2).min((sr / LOW_HZ).floor() as usize);
    let w = n - max_l;
    let mut d = vec![0.0f32; max_l + 1];
    for (l, dl) in d.iter_mut().enumerate().take(max_l).skip(1) {
        let mut s = 0.0;
        for i in 0..w {
            let x = buf[i] - buf[i + l];
            s += x * x;
        }
        *dl = s;
    }
    // the cumulative mean normalized difference
    d[0] = 1.0;
    let mut run = 0.0;
    for (l, dl) in d.iter_mut().enumerate().skip(1) {
        run += *dl;
        *dl = if run != 0.0 { *dl * l as f32 / run } else { 1.0 };
    }
    let mut t = min_l.max(2);
    let mut found = None;
    while t < max_l {
        if d[t] < gate.yin {
            while t + 1 < max_l && d[t + 1] < d[t] {
                t += 1;
            }
            found = Some(t);
            break;
        }
        t += 1;
    }
    let l = found?;
    let (a, b, c) = (d[l - 1], d[l], d[(l + 1).min(max_l)]);
    let den = a - 2.0 * b + c;
    let shift = if den != 0.0 { ((a - c) / (2.0 * den)).clamp(-1.0, 1.0) } else { 0.0 };
    Some(sr / (l as f32 + shift))
}

/// A pitch in Hz as a MIDI number (fractional: 69 is A440).
pub fn midi_of(f: f32) -> f32 {
    69.0 + 12.0 * (f / 440.0).log2()
}

/// The readings steadied: the last nine kept (three misses in a row clear them), their middle one, and a slow follow
/// of that (a jump of more than two half steps starts it over).
pub struct Steady {
    recent: Vec<f32>,
    miss: u32,
    pub smooth: Option<f32>,
    follow: f32,
}

impl Steady {
    /// `follow`: how far each reading pulls the steadied pitch (0.15 for the trainer, 0.2 for SING A PITCH).
    pub fn new(follow: f32) -> Steady {
        Steady { recent: Vec::new(), miss: 0, smooth: None, follow }
    }

    /// One reading in (a MIDI number, or None for nothing heard); the steadied pitch out.
    pub fn push(&mut self, raw: Option<f32>) -> Option<f32> {
        match raw {
            Some(m) => {
                self.miss = 0;
                self.recent.push(m);
                if self.recent.len() > 9 {
                    self.recent.remove(0);
                }
            }
            None => {
                self.miss += 1;
                if self.miss >= 3 {
                    self.recent.clear();
                }
            }
        }
        let med = if self.recent.len() >= 3 {
            let mut s = self.recent.clone();
            s.sort_by(|a, b| a.total_cmp(b));
            Some(s[s.len() >> 1])
        } else {
            None
        };
        self.smooth = match (med, self.smooth) {
            (None, _) => None,
            (Some(m), None) => Some(m),
            (Some(m), Some(s)) if (m - s).abs() > 2.0 => Some(m),
            (Some(m), Some(s)) => Some(s + self.follow * (m - s)),
        };
        self.smooth
    }
}

/// The mic as it listens: the input's buffer (the recorder's), with only the newest frame kept.
pub struct Mic {
    buf: Arc<Mutex<crate::record::InBuf>>,
}

impl Mic {
    pub fn open(device: Option<String>) -> Mic {
        Mic { buf: crate::record::start(device) }
    }

    /// The input went wrong: what it says.
    pub fn err(&self) -> String {
        self.buf.lock().map(|b| b.err.clone()).unwrap_or_default()
    }

    /// The newest frame, the gain on it, and the input's rate; what came before it is let go. None until a whole
    /// frame has come in.
    pub fn frame(&self, gain: f32) -> Option<(Vec<f32>, f32)> {
        let mut b = self.buf.lock().ok()?;
        let n = b.samples.len();
        if n < FRAME {
            return None;
        }
        let f: Vec<f32> = b.samples[n - FRAME..].iter().map(|x| *x as f32 / 32768.0 * gain).collect();
        // (keep the frame's worth, so the next look still has a whole frame even if little came in)
        b.samples.drain(..n - FRAME);
        Some((f, b.rate as f32))
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        crate::record::stop();
    }
}

/// The level meter: the frame's loudness as 0..100 (-60 dB to 0 dB).
pub fn meter_pct(rms: f32) -> f32 {
    let db = if rms > 0.0 { 20.0 * rms.log10() } else { -90.0 };
    ((db + 60.0) / 60.0 * 100.0).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, sr: f32, amp: f32) -> Vec<f32> {
        (0..FRAME).map(|i| amp * (2.0 * std::f32::consts::PI * f * i as f32 / sr).sin()).collect()
    }

    #[test]
    fn finds_a_sung_pitch() {
        for (f, sr) in [(110.0, 44100.0), (220.0, 48000.0), (261.63, 44100.0), (440.0, 48000.0), (880.0, 44100.0)] {
            let got = yin(&sine(f, sr, 0.3), sr, GATES[1]).expect("a pitch");
            let cents = 1200.0 * (got / f).log2();
            assert!(cents.abs() < 5.0, "{} Hz heard as {} Hz", f, got);
        }
    }

    #[test]
    fn a_voice_with_overtones_is_not_heard_an_octave_up() {
        let sr = 44100.0;
        let f = 196.0;
        let buf: Vec<f32> = (0..FRAME)
            .map(|i| {
                let t = i as f32 / sr;
                let w = 2.0 * std::f32::consts::PI * f * t;
                0.2 * w.sin() + 0.15 * (2.0 * w).sin() + 0.08 * (3.0 * w).sin()
            })
            .collect();
        let got = yin(&buf, sr, GATES[1]).expect("a pitch");
        assert!((midi_of(got) - midi_of(f)).abs() < 0.2, "heard {}", got);
    }

    #[test]
    fn quiet_is_nothing() {
        assert!(yin(&sine(220.0, 44100.0, 0.001), 44100.0, GATES[1]).is_none());
        assert!(yin(&vec![0.0; FRAME], 44100.0, GATES[0]).is_none());
    }

    #[test]
    fn the_middle_reading_wins_and_misses_clear_it() {
        let mut s = Steady::new(0.15);
        assert_eq!(s.push(Some(60.0)), None);
        assert_eq!(s.push(Some(60.2)), None);
        assert!(s.push(Some(72.0)).is_some_and(|m| (m - 60.2).abs() < 0.01));
        s.push(None);
        s.push(None);
        assert_eq!(s.push(None), None);
    }
}
