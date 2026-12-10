//! EAR > EAR AND VOICE's sounds, made here rather than sampled: a piano of six partials, a plucked string (Karplus-Strong),
//! a plain sine, the drone's pad, organ and strings (made as they play, so a drone rings until it's stopped), and the
//! right and wrong chimes. Everything goes through one master (a little under half level, then a gentle compressor).

use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

pub const SR: f32 = 44100.0;

/// The trainer's sounds.
#[derive(Clone, Copy, PartialEq)]
pub enum Sound {
    Piano,
    Guitar,
    Sine,
}

pub fn freq(m: f32) -> f32 {
    440.0 * 2f32.powf((m - 69.0) / 12.0)
}

/// A value moving exponentially from `a` to `b` over `len` seconds, at `t` seconds in.
fn exp_ramp(a: f32, b: f32, t: f32, len: f32) -> f32 {
    if t <= 0.0 {
        a
    } else if t >= len {
        b
    } else {
        a * (b / a).powf(t / len)
    }
}

/// A two-pole low-pass (the usual biquad), its cutoff movable.
#[derive(Clone, Default)]
struct Lp {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Lp {
    fn new(cut: f32, q: f32) -> Lp {
        let mut l = Lp::default();
        l.set(cut, q);
        l
    }
    fn set(&mut self, cut: f32, q: f32) {
        let w = 2.0 * PI * cut.clamp(20.0, SR * 0.45) / SR;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        self.b0 = (1.0 - c) / 2.0 / a0;
        self.b1 = (1.0 - c) / a0;
        self.b2 = self.b0;
        self.a1 = -2.0 * c / a0;
        self.a2 = (1.0 - alpha) / a0;
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// The master: under half level, then a compressor (from 14 dB down, 4 to 1, quick to catch and slow to let go),
/// then a soft ceiling so nothing clips.
struct Master {
    env: f32,
}

impl Master {
    fn new() -> Master {
        Master { env: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let x = x * 0.55;
        let a = x.abs();
        // (catches in 3 ms, lets go over a quarter second)
        let k = if a > self.env { 0.0076 } else { 0.00009 };
        self.env += (a - self.env) * k;
        let th = 0.2;
        let g = if self.env > th { (th + (self.env - th) / 4.0) / self.env } else { 1.0 };
        let y = x * g;
        // (a soft ceiling)
        y.tanh()
    }
}

/// A buffer of sound being put together (mono, 44.1 kHz).
#[derive(Default)]
pub struct Mix {
    pub buf: Vec<f32>,
}

impl Mix {
    pub fn new() -> Mix {
        Mix { buf: Vec::new() }
    }
    fn add(&mut self, at: f32, s: &[f32]) {
        let off = (at.max(0.0) * SR) as usize;
        if self.buf.len() < off + s.len() {
            self.buf.resize(off + s.len(), 0.0);
        }
        for (i, x) in s.iter().enumerate() {
            self.buf[off + i] += x;
        }
    }
    /// A note in this sound, starting `at` seconds in, lasting `dur`.
    pub fn tone(&mut self, sound: Sound, m: i32, at: f32, dur: f32) {
        let s = match sound {
            Sound::Piano => piano(m as f32, dur),
            Sound::Guitar => pluck(m, dur),
            Sound::Sine => sine(m as f32, dur),
        };
        self.add(at, &s);
    }
    /// Through the master, as 16-bit samples to play.
    pub fn done(&self) -> Vec<i16> {
        let mut m = Master::new();
        self.buf.iter().map(|x| (m.run(*x) * 32767.0 * 0.95) as i16).collect()
    }
}

/// A piano note: a triangle for the fundamental and five sines over it (stretched a hair), a quick strike falling
/// to a hum and away, through a low-pass that closes as it dies.
fn piano(m: f32, dur: f32) -> Vec<f32> {
    let f = freq(m);
    let n = ((dur + 0.05) * SR) as usize;
    let parts = [(1.0f32, 1.0f32), (2.0, 0.45), (3.0, 0.22), (4.0, 0.12), (5.0, 0.06), (6.0, 0.03)];
    let mut lp = Lp::new(f * 9.0, 0.8);
    let (c0, c1) = ((9.0 * f).min(9000.0), (2.5 * f).max(400.0));
    let mut out = Vec::with_capacity(n);
    let mut ph = [0.0f32; 6];
    for i in 0..n {
        let t = i as f32 / SR;
        let mut x = 0.0;
        for (k, (h, amp)) in parts.iter().enumerate() {
            let fh = if *h >= 2.0 { f * h * (1.0 + 0.0006 * h) } else { f };
            if fh > SR * 0.45 {
                continue;
            }
            ph[k] = (ph[k] + fh / SR).fract();
            let w = if k == 0 { 4.0 * (ph[k] - 0.5).abs() - 1.0 } else { (2.0 * PI * ph[k]).sin() };
            x += w * amp;
        }
        let env = if t < 0.006 {
            exp_ramp(0.0001, 0.32, t, 0.006)
        } else if t < 0.35 {
            exp_ramp(0.32, 0.12, t - 0.006, 0.344)
        } else {
            exp_ramp(0.12, 0.0001, t - 0.35, (dur - 0.35).max(0.01))
        };
        if i % 32 == 0 {
            lp.set(exp_ramp(c0, c1, t, dur.max(0.01)), 0.8);
        }
        out.push(lp.run(x * env));
    }
    out
}

/// A plain sine: in over 20 ms, held, out over the last quarter second.
fn sine(m: f32, dur: f32) -> Vec<f32> {
    let f = freq(m);
    let n = ((dur + 0.05) * SR) as usize;
    let hold = (dur - 0.25).max(0.03);
    (0..n)
        .map(|i| {
            let t = i as f32 / SR;
            let env = if t < 0.02 {
                exp_ramp(0.0001, 0.3, t, 0.02)
            } else if t < hold {
                0.3
            } else {
                exp_ramp(0.3, 0.0001, t - hold, (dur - hold).max(0.01))
            };
            (2.0 * PI * f * t).sin() * env
        })
        .collect()
}

/// A small steady random source (each note's pluck the same every time).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// A plucked string (Karplus-Strong): a burst of noise, softened twice, going round a loop a period long that
/// averages and loses a little each time; read at the rate that puts it in tune.
fn pluck(m: i32, dur: f32) -> Vec<f32> {
    let f = freq(m as f32);
    let p = ((SR / f).round() as usize).max(4);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (m as u64).wrapping_mul(0x1000_0001));
    let mut r: Vec<f32> = (0..p).map(|_| rng.next() * 2.0 - 1.0).collect();
    for _ in 0..2 {
        for i in 0..p {
            r[i] = 0.5 * (r[i] + r[(i + 1) % p]);
        }
    }
    let decay = 0.9985 - (f / 60000.0).min(0.004);
    let len = (3.0 * SR) as usize;
    let mut ks = Vec::with_capacity(len);
    let mut at = 0;
    for _ in 0..len {
        ks.push(r[at]);
        let nx = (at + 1) % p;
        r[at] = decay * 0.5 * (r[at] + r[nx]);
        at = nx;
    }
    let peak = ks.iter().fold(0.0f32, |a, x| a.max(x.abs())).max(1e-6);
    let rate = f * (p as f32 + 0.5) / SR;
    let n = (((dur + 0.05) * SR) as usize).min(((len as f32 - 2.0) / rate) as usize);
    let mut lp = Lp::new((10.0 * f).min(8000.0), 0.8);
    let hold = (dur - 0.15).max(0.05);
    (0..n)
        .map(|i| {
            let x = i as f32 * rate;
            let j = x as usize;
            let fr = x - j as f32;
            let s = (ks[j] + (ks[j + 1] - ks[j]) * fr) / peak;
            let t = i as f32 / SR;
            let env = if t < hold { 0.42 } else { exp_ramp(0.42, 0.0001, t - hold, (dur - hold).max(0.01)) };
            lp.run(s) * env
        })
        .collect()
}

/// The chime for an answer: two bright notes up for right, a soft low "bwomp" for wrong.
pub fn sfx(right: bool) -> Vec<i16> {
    let mut mix = Mix::new();
    let t0 = 0.02;
    if right {
        for (f, start, dur, tri, peak) in
            [(1046.5f32, 0.0f32, 0.32f32, true, 0.22f32), (2093.0, 0.0, 0.18, false, 0.05), (1568.0, 0.095, 0.5, true, 0.24), (3136.0, 0.095, 0.25, false, 0.05)]
        {
            let n = (dur * SR) as usize;
            let s: Vec<f32> = (0..n)
                .map(|i| {
                    let t = i as f32 / SR;
                    let ph = (f * t).fract();
                    let w = if tri { 4.0 * (ph - 0.5).abs() - 1.0 } else { (2.0 * PI * ph).sin() };
                    let env = if t < 0.008 { exp_ramp(0.0001, peak, t, 0.008) } else { exp_ramp(peak, 0.0001, t - 0.008, dur - 0.008) };
                    w * env * 0.9
                })
                .collect();
            mix.add(t0 + start, &s);
        }
    } else {
        for (f, start, dur) in [(233.0f32, 0.0f32, 0.17f32), (175.0, 0.16, 0.32)] {
            let n = (dur * SR) as usize;
            let mut lp = Lp::new(700.0, 0.7);
            let mut ph = 0.0f32;
            let s: Vec<f32> = (0..n)
                .map(|i| {
                    let t = i as f32 / SR;
                    let fq = exp_ramp(f, f * 0.92, t, dur);
                    ph = (ph + fq / SR).fract();
                    let w = if ph < 0.5 { 1.0 } else { -1.0 };
                    let env = if t < 0.01 { exp_ramp(0.0001, 0.16, t, 0.01) } else { exp_ramp(0.16, 0.0001, t - 0.01, dur - 0.01) };
                    lp.run(w) * env * 0.9
                })
                .collect();
            mix.add(t0 + start, &s);
        }
    }
    mix.done()
}

// ------------------------------------------------------------------ the drone

/// The drone's sounds.
#[derive(Clone, Copy, PartialEq)]
pub enum DroneSound {
    Pad,
    Organ,
    Strings,
    Piano,
}

/// How the drone is told to stop: the fade (in ms) it should take, 0 while it rings.
#[derive(Default)]
pub struct DroneCtl {
    fade_ms: AtomicU32,
}

impl DroneCtl {
    /// Fade out over `secs`.
    pub fn stop(&self, secs: f32) {
        let ms = (secs * 1000.0).max(1.0) as u32;
        let _ = self.fade_ms.compare_exchange(0, ms, Ordering::SeqCst, Ordering::SeqCst);
    }
    pub fn stopping(&self) -> bool {
        self.fade_ms.load(Ordering::SeqCst) != 0
    }
}

/// A saw wave without the harsh fold-over (polyBLEP).
fn saw(ph: f32, dt: f32) -> f32 {
    let mut v = 2.0 * ph - 1.0;
    if ph < dt {
        let t = ph / dt;
        v -= t + t - t * t - 1.0;
    } else if ph > 1.0 - dt {
        let t = (ph - 1.0) / dt;
        v -= t * t + t + t + 1.0;
    }
    v
}

/// One note of the drone.
struct Voice {
    f: f32,
    lvl: f32,
    attack: f32,
    /// (phase, detune in cents, amp) for each saw or sine
    osc: Vec<(f32, f32, f32)>,
    sine_ph: f32,
    lp: Lp,
    cut: f32,
    lfo_ph: f32,
    lfo_hz: f32,
    lfo_depth: f32,
}

/// A drone: its notes held in one sound, made as it plays. It stops on its own after `ring` seconds (or 120 with no
/// limit), or when told to through its control; the piano strikes again every 6 seconds, ten times.
pub struct Drone {
    sound: DroneSound,
    voices: Vec<Voice>,
    /// the piano's notes, each struck note made once, and when each strike starts (in samples)
    piano: Vec<Vec<f32>>,
    strikes: Vec<usize>,
    t: usize,
    ring: Option<f32>,
    ctl: Arc<DroneCtl>,
    /// the fade once it's stopping: its level, and its step each sample
    fade: f32,
    fade_k: Option<f32>,
    rel: f32,
    master: Master,
}

impl Drone {
    /// `notes` (MIDI), `ring`: seconds before it fades on its own (None: until stopped).
    pub fn new(notes: &[i32], sound: DroneSound, ring: Option<f32>, seed: u64) -> (Drone, Arc<DroneCtl>) {
        let ctl = Arc::new(DroneCtl::default());
        let n = notes.len().max(1) as f32;
        let mut rng = Rng(seed | 1);
        let mut voices = Vec::new();
        let mut piano_notes = Vec::new();
        let mut strikes = Vec::new();
        if sound == DroneSound::Piano {
            for m in notes {
                piano_notes.push(piano(*m as f32, 7.5));
            }
            let times = if ring.is_none() { 10 } else { 1 };
            for k in 0..times {
                strikes.push((k as f32 * 6.0 * SR) as usize);
            }
        } else {
            for &m in notes {
                let f = freq(m as f32);
                let base = match sound {
                    DroneSound::Organ => 0.13,
                    DroneSound::Strings => 0.12,
                    _ => 0.15,
                };
                let lvl = base / n.sqrt() * if m < 48 { 1.15 } else { 1.0 };
                let attack = match sound {
                    DroneSound::Organ => 0.06,
                    DroneSound::Strings => 0.9,
                    _ => 0.55,
                };
                let osc: Vec<(f32, f32, f32)> = match sound {
                    DroneSound::Organ => [(1.0, 0.6), (2.0, 0.38), (3.0, 0.2), (4.0, 0.14), (6.0, 0.06), (8.0, 0.04)]
                        .iter()
                        .map(|(h, a)| (0.0, *h, *a))
                        .collect(),
                    DroneSound::Strings => [-9.0, -3.0, 4.0, 10.0].iter().map(|c| (rng.next(), *c, 0.25)).collect(),
                    _ => [-7.0, 7.0].iter().map(|c| (rng.next(), *c, 0.5)).collect(),
                };
                let (cut, depth) = match sound {
                    DroneSound::Strings => ((6.0 * f).min(5200.0), f * 0.8),
                    _ => ((4.2 * f).min(2600.0), f * 0.9),
                };
                let lfo_hz = if sound == DroneSound::Organ { 5.6 } else { 0.18 + rng.next() * 0.08 };
                voices.push(Voice {
                    f,
                    lvl,
                    attack,
                    osc,
                    sine_ph: 0.0,
                    lp: Lp::new(cut, 0.5),
                    cut,
                    lfo_ph: rng.next(),
                    lfo_hz,
                    lfo_depth: depth,
                });
            }
        }
        let ring = match (ring, sound) {
            (Some(r), _) => Some(r),
            (None, DroneSound::Piano) => None,
            // (with no limit, a safety stop after two minutes)
            (None, _) => Some(120.0),
        };
        (
            Drone {
                sound,
                voices,
                piano: piano_notes,
                strikes,
                t: 0,
                ring,
                ctl: ctl.clone(),
                fade: 1.0,
                fade_k: None,
                rel: 1.0,
                master: Master::new(),
            },
            ctl,
        )
    }

    fn sample(&mut self) -> f32 {
        let t = self.t as f32 / SR;
        let mut x = 0.0;
        if self.sound == DroneSound::Piano {
            for &s in &self.strikes {
                if self.t >= s {
                    let k = self.t - s;
                    for p in &self.piano {
                        if let Some(v) = p.get(k) {
                            x += v;
                        }
                    }
                }
            }
        }
        for v in self.voices.iter_mut() {
            let env = if t < v.attack { exp_ramp(0.0001, v.lvl, t, v.attack) } else { v.lvl };
            v.lfo_ph = (v.lfo_ph + v.lfo_hz / SR).fract();
            let lfo = (2.0 * PI * v.lfo_ph).sin();
            let y = match self.sound {
                DroneSound::Organ => {
                    let mut s = 0.0;
                    for o in v.osc.iter_mut() {
                        let fh = v.f * o.1;
                        if fh < SR * 0.45 {
                            o.0 = (o.0 + fh / SR).fract();
                            s += (2.0 * PI * o.0).sin() * o.2;
                        }
                    }
                    s * (env + lfo * v.lvl * 0.08)
                }
                _ => {
                    let strings = self.sound == DroneSound::Strings;
                    // (strings: a vibrato of 6 cents at 5.2 Hz on every saw)
                    let vib = if strings { 6.0 * (2.0 * PI * 5.2 * t).sin() } else { 0.0 };
                    let mut s = 0.0;
                    for o in v.osc.iter_mut() {
                        let fh = v.f * 2f32.powf((o.1 + vib) / 1200.0);
                        let dt = fh / SR;
                        o.0 = (o.0 + dt).fract();
                        s += saw(o.0, dt) * o.2;
                    }
                    if self.t % 32 == 0 {
                        v.lp.set((v.cut + lfo * v.lfo_depth).max(40.0), 0.5);
                    }
                    let mut y = v.lp.run(s);
                    if !strings {
                        v.sine_ph = (v.sine_ph + v.f / SR).fract();
                        y += (2.0 * PI * v.sine_ph).sin() * 0.5;
                    }
                    y * env
                }
            };
            x += y;
        }
        x
    }
}

impl Iterator for Drone {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // stopping: told to, or its time is up
        if self.fade_k.is_none() {
            let ms = self.ctl.fade_ms.load(Ordering::Relaxed);
            let secs = if ms > 0 {
                Some(ms as f32 / 1000.0)
            } else if self.ring.is_some_and(|r| self.t as f32 / SR >= r) {
                Some(if self.ring == Some(120.0) { 2.0 } else { 1.2 })
            } else {
                None
            };
            if let Some(s) = secs {
                // (the level falls by e every third of the fade)
                self.fade_k = Some((-3.0 / (s.max(0.05) * SR)).exp());
            }
        }
        if let Some(k) = self.fade_k {
            self.fade *= k;
            // (and each note lets go over 1.4 s)
            self.rel *= 0.000_1f32.powf(1.0 / (1.4 * SR));
            if self.fade.min(self.rel) < 0.0001 {
                return None;
            }
        }
        // the piano, done ringing
        if self.sound == DroneSound::Piano {
            let last = self.strikes.last().copied().unwrap_or(0) + (7.6 * SR) as usize;
            if self.t > last {
                return None;
            }
        }
        let x = self.sample() * self.fade * self.rel;
        self.t += 1;
        Some(self.master.run(x) * 0.95)
    }
}

impl rodio::Source for Drone {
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

    fn loud(s: &[i16]) -> f32 {
        (s.iter().map(|x| (*x as f32 / 32768.0).powi(2)).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn every_sound_makes_a_note_that_fits() {
        for snd in [Sound::Piano, Sound::Guitar, Sound::Sine] {
            let mut m = Mix::new();
            for (k, n) in [48, 60, 64, 67, 71, 74].iter().enumerate() {
                m.tone(snd, *n, k as f32 * 0.1, 1.9 - k as f32 * 0.1);
            }
            let s = m.done();
            assert!(s.len() > (1.8 * SR) as usize);
            let l = loud(&s);
            assert!(l > 0.02 && l < 0.7, "level {}", l);
        }
    }

    #[test]
    fn a_plucked_a_is_in_tune() {
        let s = pluck(57, 1.0);
        let a = (0.2 * SR) as usize;
        let hz = crate::pitch::yin(&s[a..a + crate::pitch::FRAME], SR, crate::pitch::GATES[0]).expect("a pitch");
        assert!((hz - 220.0).abs() < 2.0, "{} Hz", hz);
    }

    #[test]
    fn a_drone_rings_then_fades_when_told() {
        for snd in [DroneSound::Pad, DroneSound::Organ, DroneSound::Strings, DroneSound::Piano] {
            let (mut d, ctl) = Drone::new(&[48, 52, 55, 59], snd, None, 7);
            let first: Vec<f32> = (0..(SR as usize)).filter_map(|_| d.next()).collect();
            assert_eq!(first.len(), SR as usize);
            assert!(first.iter().any(|x| x.abs() > 0.01));
            ctl.stop(0.3);
            let rest = d.by_ref().take((5.0 * SR) as usize).count();
            assert!(rest < (2.0 * SR) as usize, "still ringing after the fade: {}", rest);
        }
    }

    #[test]
    fn a_timed_drone_stops_by_itself() {
        let (d, _ctl) = Drone::new(&[50, 57], DroneSound::Organ, Some(1.0), 3);
        let n = d.take((10.0 * SR) as usize).count();
        assert!(n < (3.5 * SR) as usize && n > (1.0 * SR) as usize);
    }

    #[test]
    fn both_chimes_play() {
        assert!(loud(&sfx(true)) > 0.01);
        assert!(loud(&sfx(false)) > 0.005);
    }
}
