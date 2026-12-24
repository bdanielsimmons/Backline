//! The tuner's sound and sums: the note it holds for you to tune to (a steady tone with a few overtones, so even a low
//! string's note comes through small speakers), the strings of the instrument picked, and how far a pitch heard is
//! from the nearest note at your A. The mic's side is audio/pitch.rs.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const SR: f32 = 44100.0;
/// The overtones over the note and how loud each is.
const PARTS: [f32; 5] = [1.0, 0.5, 0.32, 0.18, 0.1];
/// A held note lets go by itself after this long (seconds), in case it's forgotten.
const LONGEST: f32 = 300.0;

/// A note's pitch (Hz) with A4 at `a4`.
pub fn hz(m: f32, a4: f32) -> f32 {
    a4 * 2f32.powf((m - 69.0) / 12.0)
}

/// A pitch as a MIDI number (fractional) with A4 at `a4`.
pub fn midi(f: f32, a4: f32) -> f32 {
    69.0 + 12.0 * (f / a4).log2()
}

/// The nearest note and how far off it is, in cents (-50 to 50).
pub fn nearest(m: f32) -> (i32, f32) {
    let n = m.round();
    (n as i32, (m - n) * 100.0)
}

/// The open strings (as they sound, MIDI, lowest first) of the instrument picked, or none for one without strings.
pub fn strings(name: &str) -> &'static [i32] {
    match name {
        "GUITAR" => &[40, 45, 50, 55, 59, 64],
        "BASS" => &[28, 33, 38, 43],
        "VIOLIN" => &[55, 62, 69, 76],
        "VIOLA" => &[48, 55, 62, 69],
        "CELLO" => &[36, 43, 50, 57],
        _ => &[],
    }
}

/// The twelve notes in the middle of a range (as they sound, MIDI), C first, for an instrument without strings.
pub fn twelve(lo: i32, hi: i32) -> [i32; 12] {
    let mid = (lo + hi) / 2 - 6;
    let c = mid - mid.rem_euclid(12);
    std::array::from_fn(|i| {
        let m = c + i as i32;
        if m < mid {
            m + 12
        } else {
            m
        }
    })
}

/// The string a note heard is on: the one it's nearest (in the same pitch class, within an octave), if any.
pub fn string_of(strs: &[i32], m: i32) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (i, &s) in strs.iter().enumerate() {
        let d = (s - m).abs();
        if (s - m).rem_euclid(12) == 0 && d <= 12 && best.is_none_or(|(_, b)| d < b) {
            best = Some((i, d));
        }
    }
    best.map(|b| b.0)
}

/// The held note: a steady tone that fades in, and out when told to stop (or after five minutes).
pub struct Tone {
    f: f32,
    ph: [f32; PARTS.len()],
    t: usize,
    stop: Arc<AtomicBool>,
    fade: f32,
    lvl: f32,
}

impl Tone {
    /// The note at `f` Hz, and the switch that stops it.
    pub fn new(f: f32) -> (Tone, Arc<AtomicBool>) {
        let stop = Arc::new(AtomicBool::new(false));
        // (a low note gets a little more, as it's heard less)
        let lvl = if f < 110.0 { 0.2 } else { 0.16 };
        (Tone { f, ph: [0.0; PARTS.len()], t: 0, stop: stop.clone(), fade: 1.0, lvl }, stop)
    }
}

impl Iterator for Tone {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let secs = self.t as f32 / SR;
        if self.stop.load(Ordering::Relaxed) || secs > LONGEST {
            // (gone in about a fifth of a second)
            self.fade *= 0.9995;
            if self.fade < 0.001 {
                return None;
            }
        }
        let attack = (secs / 0.12).min(1.0);
        let mut x = 0.0;
        for (k, (ph, amp)) in self.ph.iter_mut().zip(PARTS).enumerate() {
            let fk = self.f * (k + 1) as f32;
            if fk < SR * 0.45 {
                *ph = (*ph + fk / SR).fract();
                x += (2.0 * PI * *ph).sin() * amp;
            }
        }
        self.t += 1;
        Some(x * self.lvl * attack * self.fade)
    }
}

impl rodio::Source for Tone {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        SR as u32
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pitch;

    #[test]
    fn reads_cents_off_at_any_a() {
        for a4 in [440.0, 442.0, 432.0] {
            for (m, off) in [(40, 0.0), (45, -12.0), (59, 7.0), (64, 22.0), (28 + 12, -30.0)] {
                let f = hz(m as f32 + off / 100.0, a4);
                let sr = 44100.0;
                let buf: Vec<f32> = (0..pitch::FRAME)
                    .map(|i| {
                        let w = 2.0 * PI * f * i as f32 / sr;
                        0.2 * w.sin() + 0.12 * (2.0 * w).sin() + 0.06 * (3.0 * w).sin()
                    })
                    .collect();
                let got = pitch::yin(&buf, sr, pitch::GATES[1]).expect("a pitch");
                let (n, c) = nearest(midi(got, a4));
                assert_eq!(n, m, "{} Hz at A={}", f, a4);
                assert!((c - off).abs() < 2.0, "{} cents read as {} at A={}", off, c, a4);
            }
        }
    }

    #[test]
    fn notes_find_their_strings() {
        let g = strings("GUITAR");
        assert_eq!(string_of(g, 40), Some(0));
        assert_eq!(string_of(g, 64), Some(5));
        assert_eq!(string_of(g, 52), Some(0));
        assert_eq!(string_of(g, 76), Some(5));
        assert_eq!(string_of(g, 41), None);
        assert!(strings("TRUMPET").is_empty());
    }

    #[test]
    fn twelve_sit_in_the_range() {
        for (lo, hi) in [(52, 82), (44, 75), (60, 93), (36, 76)] {
            let t = twelve(lo, hi);
            for (i, m) in t.iter().enumerate() {
                assert_eq!(m.rem_euclid(12), i as i32);
                assert!(*m >= lo - 2 && *m <= hi, "{} outside {}..{}", m, lo, hi);
            }
        }
    }

    #[test]
    fn the_tone_holds_its_pitch_and_stops() {
        let (mut t, stop) = Tone::new(hz(45.0, 440.0));
        let buf: Vec<f32> = (0..pitch::FRAME + 8000).filter_map(|_| t.next()).skip(8000).collect();
        let got = pitch::yin(&buf, SR, pitch::GATES[1]).expect("a pitch");
        assert!((midi(got, 440.0) - 45.0).abs() < 0.03, "heard {}", got);
        stop.store(true, Ordering::Relaxed);
        assert!(t.by_ref().take(44100).count() < 20000);
    }
}
