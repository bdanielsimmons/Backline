//! The metronome and the backing band: their tempo, starting and stopping, where in the chart they are, saving the band.

use super::*;

impl App {
    /// Tempo the metronome clicks at right now (beats per real minute).
    pub(crate) fn metro_tempo(&self, playing: bool) -> f32 {
        // its own tempo: the song's BPM and the band's are set apart from it
        let base = self.mt_bpm as f32 + self.mt_add;
        if self.mt.follow && self.practice && playing {
            base * self.speed as f32 / 100.0
        } else {
            base
        }
    }

    /// Keep the metronome and the band going: tempo changes, speed-up drill, locking to the track.
    pub(crate) fn update_metro(&mut self, playing: bool) {
        self.band_tick();
        let tid = self.cur_track().map(|t| t.id);
        let ratio = if self.practice && playing { self.speed as f32 / 100.0 } else { 1.0 };
        // the song's beats known and the song at its own speed: the clicks go into the song itself (see below)
        let in_song = self.mt.on && self.mt.sync && playing && (ratio - 1.0).abs() < 0.001
            && self.beat.is_some_and(|b| Some(b.0) == tid)
            && self.beat_grid.as_ref().is_some_and(|g| Some(g.0) == tid);
        if !in_song {
            self.player.ctl.set_song_clicks(None);
        }
        if !self.mt.on {
            if self.mt_sig != 0 {
                self.player.send(Cmd::Pcm(0, Vec::new(), Vec::new(), 0.0));
                self.mt_sig = 0;
                self.mt_vis = None;
            }
            return;
        }
        // locking needs the track's beat: look for it by itself once the audio is stored
        let sync_wanted = self.mt.sync && !tid.is_some_and(|t| self.beat_failed.contains(&t));
        if sync_wanted && playing && !self.beat_busy && self.beat.map(|b| b.0) != tid {
            if let Some(id) = tid {
                let stored = cache::has(id) || matches!(self.srcmap.get(&id), Some(Src::File(_)));
                if stored {
                    self.opt(Opt::FindBeats);
                }
            }
        }
        let locked = sync_wanted && playing && self.beat.is_some_and(|b| Some(b.0) == tid);
        if sync_wanted && !locked {
            // locking was asked for but there is nothing to lock to yet
            if self.mt_sig != 0 {
                self.player.send(Cmd::Pcm(0, Vec::new(), Vec::new(), 0.0));
                self.mt_sig = 0;
                self.mt_vis = None;
            }
            return;
        }
        if !locked && self.mt.ramp_bars > 0 {
            let tempo = self.metro_tempo(playing);
            let bar = self.mt.beats as f32 * 60.0 / self.mt.pulse(tempo.max(20.0));
            if self.mt_step_at.elapsed().as_secs_f32() >= self.mt.ramp_bars as f32 * bar {
                if tempo + self.mt.ramp_bpm as f32 <= self.mt.ramp_max as f32 {
                    self.mt_add += self.mt.ramp_bpm as f32;
                }
                self.mt_step_at = Instant::now();
            }
        }
        if locked {
            let pos = self.pos();
            let (last, at) = self.mt_pos;
            // (the song's beats known: the clicks are laid on them ahead of time, so only a seek, or nearing the end
            // of what is laid out, lays them again - never a re-aim in the middle, which would stutter)
            let gridded = self.beat_grid.as_ref().is_some_and(|g| Some(g.0) == tid);
            let jumped = (pos - (last + at.elapsed().as_secs_f32() * ratio)).abs() > 0.25;
            let due = if gridded {
                pos > self.mt_lead_end - 6.0 || pos < self.mt_lead_end - 60.0
            } else {
                self.mt_sync_at.elapsed().as_secs() >= 12
            };
            // (in the song, the audio side follows seeks and loops by itself)
            if (jumped || due) && !in_song {
                self.mt_gen += 1;
                self.mt_sync_at = Instant::now();
            }
            self.mt_pos = (pos, Instant::now());
        }
        // locked to a song whose beats are known: the local beat length and the next real beat, from the list (x2 and
        // /2 scale it as they scale the usual one)
        let grid_now = if locked {
            self.beat_grid.as_ref().filter(|g| Some(g.0) == tid).and_then(|(_, grid, usual)| {
                let scale = self.beat.map_or(1.0, |b| b.1) / usual;
                band::next_beat(grid, self.pos()).map(|(next, local)| (next, local * scale))
            })
        } else {
            None
        };
        // (the usual beat length for what is sent: the local one changes every frame and would rebuild the click)
        let period = self.beat.map_or(0.5, |b| b.1);
        let tempo = if locked { 60.0 * ratio / period } else { self.metro_tempo(playing) };
        let m = &self.mt;
        let mut sig = (tempo * 10.0) as u64 ^ ((m.beats as u64) << 20) ^ ((m.sub as u64) << 24) ^ ((m.gap_play as u64) << 28);
        sig ^= (m.gap_mute as u64) << 34 ^ (locked as u64) << 40 ^ (self.mt_gen as u64) << 41 ^ (m.unit as u64) << 52;
        for l in &m.levels[..m.beats.clamp(1, 32) as usize] {
            sig = sig.wrapping_mul(31).wrapping_add(*l as u64 + 1);
        }
        sig |= 1 << 63;
        if sig == self.mt_sig {
            return;
        }
        self.mt_sig = sig;
        let mut cfg = self.mt.clone();
        let mut lead = Vec::new();
        let mut wait = 0.0f32;
        if locked {
            cfg.beats = 1;
            cfg.levels = [2; 32];
            cfg.unit = 4;
            cfg.gap_play = 0;
            if let Some((_, period0, phase)) = self.beat {
                let pos = self.pos();
                let next = match grid_now {
                    Some((g, _)) => g,
                    None => phase + ((pos - phase) / period0).ceil().max(0.0) * period0,
                };
                let each = period / ratio;
                wait = ((next - pos).max(0.0) / ratio + self.mt.shift_ms as f32 / 1000.0).rem_euclid(each);
                lead = vec![0i16; (wait * band::RATE) as usize];
            }
        }
        let mut body = band::click_loop(&cfg, tempo);
        // the song's beats known and the song at its own speed: the clicks go into the song itself, on its beats, so
        // nothing can drift; the separate click stream stays quiet. (Slowed down, the song is stretched, which would
        // smear a click inside it: then the laid-out stream below is used.)
        if in_song {
            if let Some((_, grid, _)) = self.beat_grid.as_ref() {
                let (hi, lo) = band::click_sounds();
                let beats: Vec<f64> = grid.iter().map(|b| *b as f64 + self.mt.shift_ms as f64 / 1000.0).collect();
                let n = self.mt.beats.max(1) as usize;
                let accent: Vec<bool> = (0..beats.len()).map(|k| k % n == 0).collect();
                self.player.ctl.set_song_clicks(Some(crate::player::SongClicks { beats, accent, hi, lo, gain: 0.8 }));
            }
            self.mt_vis = Some((Instant::now() + Duration::from_secs_f32(wait), period, 1));
            self.player.send(Cmd::Pcm(0, Vec::new(), Vec::new(), 0.0));
            return;
        }
        if locked {
            if let Some((_, grid, _)) = self.beat_grid.as_ref().filter(|g| Some(g.0) == tid) {
                let pos = self.pos();
                let shift = self.mt.shift_ms as f32 / 1000.0;
                let vol = 1.0;
                lead = band::grid_clicks(grid, pos, 40.0, ratio, shift, self.mt.beats.max(1), vol);
                self.mt_lead_end = pos + 40.0;
                wait = 0.0;
                if let Some((next, _)) = band::next_beat(grid, pos + 40.0) {
                    // the loop after it starts on the beat after the laid-out stretch
                    let gap = (((next - (pos + 40.0)) / ratio) * band::RATE) as usize;
                    lead.extend(std::iter::repeat_n(0i16, gap));
                }
                let _ = &mut body;
            }
        }
        let cycle =
            cfg.beats.clamp(1, 32) as usize * if cfg.gap_play > 0 { (cfg.gap_play + cfg.gap_mute.max(1)) as usize } else { 1 };
        self.mt_vis = Some((Instant::now() + Duration::from_secs_f32(wait), 60.0 / cfg.pulse(tempo), cycle));
        self.player.send(Cmd::Pcm(0, lead, body, 0.8));
    }

    // ------------------------------------------------------------------ band
    pub(crate) fn band_sig_now(&self) -> u64 {
        let bpm = (if self.bpm > 0 { self.bpm } else { self.mt_bpm }) as u64;
        let lv: u64 = self.band_levels().iter().enumerate().map(|(i, l)| ((l * 10.0).round() as u64) << (i * 5)).sum();
        // picking other bars to loop changes what the band plays
        let sel = self.chart_sel.map_or(0, |(a, b)| 1 + a as u64 * 997 + b as u64) << 48;
        bpm ^ (self.band_style as u64) << 12 ^ lv << 20 ^ (self.band_loops as u64) << 40 ^ sel
    }

    /// The bars the band plays: the ones dragged across on the lead sheet (in a loop), else the whole tune with its
    /// repeats and endings.
    pub(crate) fn band_bars(&self, chart: &crate::chart::Chart) -> Vec<usize> {
        match self.chart_sel {
            Some((a, b)) if a <= b && b < chart.bars.len() => (a..=b).collect(),
            _ => chart.play_order(),
        }
    }

    /// Each part's level, with a muted part at 0.
    pub(crate) fn band_levels(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| if self.band_parts[i] { self.band_lv[i] } else { 0.0 })
    }

    /// The backing track as a file: the count-in, the chart as many times as LOOPS says (once when endless),
    /// and an ending. Asks where to save it.
    pub(crate) fn band_export(&mut self) {
        let Some(text) = self.chart_text() else {
            self.set_note("NO CHART TO EXPORT YET");
            return;
        };
        let chart = crate::chart::parse_friendly(&text);
        if chart.bars.is_empty() {
            return;
        }
        let once = self.band_bars(&chart);
        let order: Vec<usize> = (0..self.band_loops.max(1)).flat_map(|_| once.iter().copied()).collect();
        let bpm = (if self.bpm > 0 { self.bpm } else { self.mt_bpm }) as f32;
        let (style, lv, beats) = (self.band_style, self.band_levels(), chart.beats);
        let name = self.chart_tune().map(|i| self.store.tunes[i].name.clone()).unwrap_or_else(|| "backing track".to_string());
        let file = format!(
            "{} - {} {} bpm x{}.wav",
            crate::safe_name(&name),
            band::STYLES[style as usize % band::STYLES.len()].to_lowercase(),
            bpm.round(),
            self.band_loops.max(1)
        );
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let Some(path) = rfd::FileDialog::new()
                .set_title("Save the backing track")
                .set_file_name(&file)
                .add_filter("WAV audio", &["wav"])
                .save_file()
            else {
                return;
            };
            let mut pcm = band::count_in(beats, bpm);
            pcm.extend(band::render(&chart, &order, bpm, style, lv, true));
            let r = std::fs::write(&path, band::wav(&pcm)).map(|_| path.to_string_lossy().to_string()).map_err(|e| e.to_string());
            let _ = tx.send(Msg::BandSaved(r));
            ctx.request_repaint();
        });
    }

    pub(crate) fn band_start(&mut self) {
        let Some(text) = self.chart_text() else {
            self.set_note("NO CHART TO PLAY YET");
            return;
        };
        let chart = crate::chart::parse_friendly(&text);
        if chart.bars.is_empty() {
            return;
        }
        let order = self.band_bars(&chart);
        let bpm = (if self.bpm > 0 { self.bpm } else { self.mt_bpm }) as f32;
        // the parts are rendered again only when the chart, bars, tempo or style changed; levels just remix them
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&text, &order, bpm.to_bits(), self.band_style).hash(&mut h);
            h.finish()
        };
        let stems = match &self.band_stems {
            Some((k, s)) if *k == key => s.clone(),
            _ => {
                let s = std::sync::Arc::new(band::render_parts(&chart, &order, bpm, self.band_style, false));
                self.band_stems = Some((key, s.clone()));
                s
            }
        };
        let mut body = band::mix_parts(&stems, self.band_levels());
        let bar = chart.beats as f32 * 60.0 / bpm;
        let starts = chart.starts(&order);
        let chorus_secs = starts.last().copied().unwrap_or(0.0) * 60.0 / bpm;
        // already playing: carry on from the same spot in the chart (no count-in, no jump back to the top)
        let resume = if self.band_on && self.band_order.len() == order.len() && !body.is_empty() {
            let t = self.band_t0.elapsed().as_secs_f32() - self.band_lead;
            let old_chorus = self.band_secs();
            (t > 0.0 && old_chorus > 0.0).then(|| {
                let passes = (t / old_chorus).floor();
                let frac = (t / old_chorus).fract();
                (passes, frac)
            })
        } else {
            None
        };
        let lead = match resume {
            Some((passes, frac)) => {
                let at = ((frac * body.len() as f32) as usize).min(body.len() - 1);
                body.rotate_left(at);
                let chorus = chorus_secs;
                // keep the clock in step: as if it had started that long ago at the new tempo
                self.band_t0 = Instant::now() - Duration::from_secs_f32(bar + (passes + frac) * chorus);
                Vec::new()
            }
            None => {
                self.band_t0 = Instant::now();
                band::count_in(chart.beats, bpm)
            }
        };
        self.band_bar = bar;
        self.band_beat = 60.0 / bpm.max(1.0);
        self.band_starts = starts;
        self.band_lead = bar;
        self.band_order = order;
        self.band_on = true;
        // (the band's player was STUDY's PLAY THROUGH's: the chart's band has it now)
        self.study_play = None;
        self.band_chart = text;
        self.band_sig = self.band_sig_now();
        self.player.send(Cmd::Pcm(1, lead, body, 0.9));
    }

    pub(crate) fn band_stop(&mut self) {
        if self.band_on {
            self.player.send(Cmd::Pcm(1, Vec::new(), Vec::new(), 0.0));
            self.band_on = false;
        }
    }

    /// How long the band takes to play its bars once through, in seconds.
    pub(crate) fn band_secs(&self) -> f32 {
        self.band_starts.last().copied().unwrap_or(0.0) * self.band_beat
    }

    /// Where the band is now: (position in its bar order, beats into that bar). None before it starts.
    pub(crate) fn band_where(&self) -> Option<(usize, f32)> {
        let t = self.band_t0.elapsed().as_secs_f32() - self.band_lead;
        let total = self.band_starts.last().copied().unwrap_or(0.0);
        if t < 0.0 || self.band_order.is_empty() || total <= 0.0 {
            return None;
        }
        let beat = (t / self.band_beat.max(0.01)) % total;
        let k = self.band_starts.windows(2).position(|w| beat >= w[0] && beat < w[1]).unwrap_or(0);
        Some((k, beat - self.band_starts[k]))
    }

    /// Restart the band when its tempo, style or parts changed; stop it after its LOOPS times through.
    pub(crate) fn band_tick(&mut self) {
        if self.band_on && self.band_sig != self.band_sig_now() {
            self.band_start();
        }
        if self.band_on && self.band_loops > 0 {
            let chorus = self.band_secs();
            let done = self.band_lead + chorus * self.band_loops as f32;
            if self.band_t0.elapsed().as_secs_f32() >= done {
                self.band_stop();
                self.set_note(&format!("THE BAND PLAYED IT {} TIMES", self.band_loops));
            }
        }
    }
}

impl App {
    /// A line's sound: the notes, `gap` seconds apart, over its backing - nothing, the root held, the chord
    /// strummed each bar, or the band on the chord (four beats a bar at the line's tempo).
    pub(crate) fn line_pcm(&self, notes: &[Vec<i32>], gap: f32) -> Vec<i16> {
        let line = band::line_sound(notes, gap);
        let Some((mode, chord)) = self.ln_backing.as_ref().filter(|b| b.0 > 0 && !b.1.is_empty()) else { return line };
        let bar = 4.0 * 60.0 / self.ln_bpm.max(20) as f32;
        let len = notes.len() as f32 * gap;
        let bars = (len / bar).ceil().max(1.0) as usize;
        let back: Vec<i16> = match (mode, self.ln_prog.as_ref().filter(|p| !p.2.is_empty())) {
            // over changes: the band plays the chart; the drone and the chord follow it, struck as each chord comes
            (3, Some((text, order, _))) => {
                let chart = crate::chart::parse_friendly(text);
                let lv = [0, 1, 2].map(|i| if self.band_parts[i] { self.band_lv[i] } else { 0.0 });
                band::render(&chart, order, self.ln_bpm as f32, self.band_style, lv, false)
            }
            (_, Some((_, _, chords))) => {
                let beat = 60.0 / self.ln_bpm.max(20) as f32;
                let mut mix: Vec<f32> = Vec::new();
                let mut t = 0.0;
                for (notes, beats) in chords {
                    let d = beats * beat;
                    let strike: Vec<i32> = if *mode == 1 { vec![notes[0] - 12] } else { notes.clone() };
                    let at = (t * band::RATE) as usize;
                    for (i, x) in band::sequence_sound(&[strike], d).into_iter().enumerate() {
                        if mix.len() <= at + i {
                            mix.resize(at + i + 1, 0.0);
                        }
                        mix[at + i] += x as f32;
                    }
                    t += d;
                }
                mix.into_iter().map(|x| x.clamp(-32768.0, 32767.0) as i16).collect()
            }
            (mode, None) => match mode {
                // the root, low, struck each bar so it never dies away
                1 => band::sequence_sound(&vec![vec![chord[0] - 12]; bars], bar),
                // the chord, strummed on the one of each bar
                2 => band::sequence_sound(&vec![chord.clone(); bars], bar),
                // the band on the chord
                _ => {
                    let name = format!(
                        "{}{}",
                        theory::note_name(chord[0], lines::key_sharps(chord[0])),
                        if chord.get(1).is_some_and(|t| t - chord[0] == 3) { "m7" } else { "6" }
                    );
                    let text = format!("T44 {}|", format!("| {} ", name).repeat(bars));
                    let chart = crate::chart::parse_friendly(&text);
                    let order: Vec<usize> = (0..chart.bars.len()).collect();
                    let lv = [0, 1, 2].map(|i| if self.band_parts[i] { self.band_lv[i] } else { 0.0 });
                    band::render(&chart, &order, self.ln_bpm as f32, self.band_style, lv, false)
                }
            },
        };
        // the two together; the line a little louder than what it sits on
        let n = line.len().max(back.len());
        (0..n)
            .map(|i| {
                let a = line.get(i).copied().unwrap_or(0) as f32;
                let b = back.get(i).copied().unwrap_or(0) as f32 * 0.6;
                (a + b).clamp(-32768.0, 32767.0) as i16
            })
            .collect()
    }
}
