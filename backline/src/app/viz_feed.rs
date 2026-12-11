//! What the visualizers are fed: the latest samples as bands, peaks and a waveform, and the bars' colours.

use super::*;

/// The latest samples (`rate` a second) as the visualizers see them: `bands` from 50 Hz to 12 kHz (`nb` of them,
/// 0..1, up at once and down slowly), their falling `peaks`, and `wave`, the loudest swing in each slice; `gain` is the
/// sensitivity. No samples (nothing playing): everything settles down.
#[allow(clippy::too_many_arguments)]
pub(crate) fn analyse(
    bands: &mut Vec<f32>,
    peaks: &mut Vec<f32>,
    wave: &mut Vec<f32>,
    samples: &[f32],
    rate: f32,
    nb: usize,
    gain: f32,
    dt: f32,
) {
    // (the bars, their caps and the wave ease at the same pace however often the window draws: Now Playing draws as
    // often as the screen refreshes, 165 a second here, the mini player about 50; at 0.06 a frame the bars fell three
    // times faster in Now Playing and flickered. The pace now is what 50 a second gave)
    let dt = dt.clamp(0.0, 0.25);
    let fall = 3.0 * dt;
    let cap_fall = 0.6 * dt;
    let keep = 0.45f32.powf(dt * 50.0);
    let n = samples.len();
    if bands.len() != nb {
        *bands = vec![0.0; nb];
        *peaks = vec![0.0; nb];
    }
    let mut target = vec![0.0f32; nb];
    if n >= 512 && rate > 0.0 {
        let denom = (n - 1) as f32;
        let xs: Vec<f32> = samples
            .iter()
            .enumerate()
            .map(|(i, v)| v * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / denom).cos()))
            .collect();
        for i in 0..nb {
            let f = 50.0 * (12000.0f32 / 50.0).powf(i as f32 / (nb - 1) as f32);
            if f >= rate / 2.0 {
                continue;
            }
            let amp = goertzel(&xs, f, rate) * 2.0;
            let db = 20.0 * (amp + 1e-6).log10();
            target[i] = ((db + 64.0 + 23.0 * i as f32 / nb as f32) / 54.0 * gain).clamp(0.0, 1.0);
        }
    }
    // waveform: the loudest swing in each slice of the latest samples
    if wave.len() != WAVE_N {
        *wave = vec![0.0; WAVE_N];
    }
    for k in 0..WAVE_N {
        let tv = if n >= WAVE_N {
            let (a, b) = (k * n / WAVE_N, ((k + 1) * n / WAVE_N).max(k * n / WAVE_N + 1));
            let mut best = 0.0f32;
            for v in &samples[a..b.min(n)] {
                if v.abs() > best.abs() {
                    best = *v;
                }
            }
            (best * 1.6 * gain).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        wave[k] = wave[k] * keep + tv * (1.0 - keep);
    }
    for i in 0..nb {
        let old = bands[i];
        bands[i] = if target[i] > old { target[i] } else { (old - fall).max(target[i]) };
        peaks[i] = bands[i].max(peaks[i] - cap_fall);
    }
}

impl App {
    /// Bar colours for the visualizer: None = the skin's own, else (main, cap).
    pub(crate) fn viz_tint(&self, color: u8) -> Option<(Color32, Color32)> {
        if color == 0 {
            if let Some(v) = self.wa_art.as_ref().map(|t| &t.vis).filter(|v| v.len() >= 24) {
                return Some((v[12], v[2]));
            }
        }
        match color {
            2 => Some((Color32::from_rgb(70, 220, 110), Color32::from_rgb(255, 72, 60))),
            1 => {
                let t = self.cur_track()?;
                let avg = self
                    .images
                    .avg
                    .get(&cover_url(&t.cover, 640))
                    .or_else(|| self.images.avg.get(&cover_url(&t.cover, 160)))
                    .copied()?;
                // the cover's own colour lifted to a readable level, with a gentle complementary tip
                let (h, sat, _) = rgb_to_hsv(avg[1]);
                let (h0, s0, _) = rgb_to_hsv(avg[0]);
                let h = if sat < 0.12 { h0 } else { h };
                let s = if sat < 0.12 { s0 } else { sat };
                let pri = hsv_to_rgb(h, s.clamp(0.35, 0.85), 0.9);
                let sec = hsv_to_rgb((h + 0.42) % 1.0, 0.5, 1.0);
                Some((pri, sec))
            }
            _ => None,
        }
    }

    /// Bands, peaks and wave shaped for one visualizer: its own bar count and sensitivity.
    pub(crate) fn viz_data(&self, i: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let c = self.viz[i];
        let k = c.gain / self.viz[0].gain.max(self.viz[1].gain);
        (viz::resample(&self.bands, c.n, k), viz::resample(&self.peaks, c.n, k), self.viz_wave.iter().map(|v| v * k).collect())
    }

    /// The spectrum for this frame (`dt`: the time since the last, so the bars fall at one pace however often the
    /// window draws).
    pub(crate) fn update_bands(&mut self, dt: f32) {
        let active = self.cur.is_some() && !self.paused && !self.stopped && !self.buffering;
        let (samples, rate) = if active {
            let v = self.player.viz.lock().unwrap();
            let n = v.samples.len().min(2048);
            (v.samples[v.samples.len() - n..].to_vec(), v.rate as f32)
        } else {
            (Vec::new(), 44100.0)
        };
        // analysed once at the finer of the two bar counts and the higher sensitivity; each view reshapes it
        let terrain = crate::studio::on() && self.art_view && self.studio_np == 5 && self.studio_vis == 2;
        let nb = self.viz[0].n.max(self.viz[1].n).clamp(8, 96).max(if terrain { self.studio_terr_n.clamp(16, 200) } else { 0 });
        let gain = self.viz[0].gain.max(self.viz[1].gain);
        analyse(&mut self.bands, &mut self.peaks, &mut self.viz_wave, &samples, rate, nb, gain, dt);
    }
}
