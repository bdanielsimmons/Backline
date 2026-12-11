//! The practice controls as values: knobs (speed, pitch, volume...), switches (Opt), the tempo, typed times.

use super::*;

pub const CHAN_NAMES: [&str; 6] = ["STEREO", "LEFT CHANNEL", "RIGHT CHANNEL", "MONO", "NO CENTER", "BASS ONLY"];

/// The settable numbers (the +/- buttons and the typed boxes next to them).
#[derive(Clone, Copy, PartialEq)]
pub enum Knob {
    Focus,
    Rest,
    Blocks,
    Loops,
    Step,
    Speed,
    LoopA,
    LoopB,
    Bpm,
    /// the metronome's own tempo (it doesn't follow the song's)
    MetroBpm,
    Beats,
    Unit,
    GapPlay,
    GapMute,
    RampBars,
    RampBpm,
    Shift,
}

/// Switches and small cycles (metronome, band, timer).
#[derive(Clone, Copy)]
pub enum Opt {
    MetroOn,
    Preset(u8),
    Level(usize),
    Sub,
    Follow,
    Sync,
    Double,
    Half,
    FindBeats,
    Band,
    BandStyleSet(u8),
    Part(usize),
    /// a part's level: which part, and up (true) or down
    PartLevel(usize, bool),
    /// times through the chart: up or down (0 = endless)
    BandLoops(bool),
    /// write the backing track to a WAV file
    BandExport,
    PomoSound,
    UnitSet(u8),
    Group,
}

/// "1:23.5", "83" -> seconds
pub fn parse_time(t: &str) -> Option<f32> {
    // the box shows "A 1:23.4" / "B 1:23.4": a leading letter is just the label
    let t = t.trim().trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim();
    match t.split_once(':') {
        Some((m, s)) => Some(m.trim().parse::<f32>().ok()? * 60.0 + s.trim().parse::<f32>().ok()?),
        None => t.parse::<f32>().ok(),
    }
    .filter(|v| *v >= 0.0)
}

pub(crate) fn knob_step(k: Knob) -> f32 {
    match k {
        Knob::Focus | Knob::Shift => 5.0,
        Knob::LoopA | Knob::LoopB => 0.2,
        _ => 1.0,
    }
}

impl App {
    pub(crate) fn knob_val(&self, k: Knob) -> f32 {
        match k {
            Knob::Focus => self.pomo_focus as f32,
            Knob::Rest => self.pomo_break as f32,
            Knob::Blocks => self.pomo_cycles as f32,
            Knob::Loops => self.trainer_n as f32,
            Knob::Step => self.trainer_step as f32,
            Knob::Speed => self.speed as f32,
            Knob::LoopA => self.loop_a.unwrap_or(0.0),
            Knob::LoopB => self.loop_b.unwrap_or(0.0),
            Knob::Bpm => (if self.bpm > 0 { self.bpm } else { self.mt_bpm }) as f32,
            Knob::MetroBpm => self.mt_bpm as f32,
            Knob::Beats => self.mt.beats as f32,
            Knob::Unit => self.mt.unit as f32,
            Knob::GapPlay => self.mt.gap_play as f32,
            Knob::GapMute => self.mt.gap_mute as f32,
            Knob::RampBars => self.mt.ramp_bars as f32,
            Knob::RampBpm => self.mt.ramp_bpm as f32,
            Knob::Shift => self.mt.shift_ms as f32,
        }
    }

    pub(crate) fn knob_set(&mut self, k: Knob, v: f32) {
        let u = |lo: f32, hi: f32| v.round().within(lo, hi) as u32;
        match k {
            Knob::Focus => self.pomo_focus = u(1.0, 180.0),
            Knob::Rest => self.pomo_break = u(1.0, 60.0),
            Knob::Blocks => self.pomo_cycles = u(1.0, 16.0),
            Knob::Loops => self.trainer_n = u(1.0, 99.0),
            Knob::Step => self.trainer_step = u(1.0, 50.0),
            Knob::Speed => self.apply(Action::Speed(u(25.0, 250.0))),
            Knob::LoopA => self.apply(Action::SetAAt(v.max(0.0))),
            Knob::LoopB => self.apply(Action::SetBAt(v.max(0.0))),
            Knob::MetroBpm => {
                self.mt_bpm = u(30.0, 400.0);
                self.mt_add = 0.0;
                self.mt_step_at = Instant::now();
            }
            Knob::Bpm => {
                let b = u(30.0, 400.0);
                self.bpm = b;
                if self.cur.is_some() && !self.stopped {
                    self.set_bpm(b as i32);
                }
                // an open tune keeps the tempo you set for it
                if let Some(i) = self.tune_open.or_else(|| self.chart_tune()) {
                    if let Some(t) = self.store.tunes.get_mut(i) {
                        t.bpm = b;
                        self.store_dirty = true;
                    }
                }
                // the count-off clicks at the new tempo
                self.sync_loop();
            }
            Knob::Beats => {
                self.mt.beats = u(1.0, 32.0);
                self.mt.preset(0);
                self.mt_group = 0;
            }
            Knob::Unit => self.mt.unit = u(1.0, 64.0) as u8,
            Knob::GapPlay => self.mt.gap_play = u(0.0, 32.0),
            Knob::GapMute => self.mt.gap_mute = u(1.0, 16.0),
            Knob::RampBars => self.mt.ramp_bars = u(0.0, 32.0),
            Knob::RampBpm => self.mt.ramp_bpm = u(1.0, 30.0),
            Knob::Shift => {
                self.mt.shift_ms = v.round().clamp(-300.0, 300.0) as i32;
                self.mt_gen += 1;
            }
        }
    }

    pub(crate) fn opt(&mut self, o: Opt) {
        match o {
            Opt::MetroOn => {
                self.mt.on = !self.mt.on;
                self.mt_add = 0.0;
                self.mt_step_at = Instant::now();
                if !self.mt.on {
                    // silence it right now (the click loop plays forever until told to stop)
                    self.player.send(Cmd::Pcm(0, Vec::new(), Vec::new(), 0.0));
                    self.mt_vis = None;
                }
                self.mt_sig = 0;
            }
            Opt::Preset(n) => {
                self.mt.preset(n);
                self.mt_group = 0;
            }
            Opt::UnitSet(n) => self.mt.unit = n.clamp(1, 64),
            Opt::Group => {
                let gs = band::groupings(self.mt.beats);
                if gs.is_empty() {
                    return;
                }
                self.mt_group = (self.mt_group + 1) % (gs.len() + 1);
                match self.mt_group {
                    0 => self.mt.preset(0),
                    k => self.mt.apply_group(&gs[k - 1]),
                }
            }
            Opt::Level(i) => {
                self.mt_group = 0;
                let l = &mut self.mt.levels[i.min(31)];
                *l = if *l == 0 { 3 } else { *l - 1 };
            }
            Opt::Sub => self.mt.sub = (self.mt.sub + 1) % 4,
            Opt::Follow => self.mt.follow = !self.mt.follow,
            Opt::Sync => {
                self.mt.sync = !self.mt.sync;
                if self.mt.sync && self.beat.map(|b| b.0) != self.cur_track().map(|t| t.id) {
                    self.opt(Opt::FindBeats);
                }
            }
            Opt::Double | Opt::Half => {
                if let Some(b) = self.beat.as_mut() {
                    b.1 *= if matches!(o, Opt::Double) { 0.5 } else { 2.0 };
                    self.mt_gen += 1;
                }
            }
            Opt::FindBeats => {
                let Some(t) = self.cur_track() else {
                    self.set_note("PLAY A TRACK FIRST");
                    return;
                };
                if self.beat_busy {
                    return;
                }
                self.beat_failed.remove(&t.id);
                // worked out already as the song started (or on its way): no file needed
                if let Some(r) = self.beat_known.get(&t.id).cloned() {
                    self.beat_busy = true;
                    let _ = self.tx.send(Msg::Beats(t.id, r));
                    return;
                }
                if self.cur.is_some() && !self.stopped {
                    self.beat_wait = Some(t.id);
                    self.beat_busy = true;
                    self.set_note("FINDING THE BEAT...");
                    return;
                }
                let bytes = match self.srcmap.get(&t.id) {
                    Some(Src::File(p)) => std::fs::read(p).ok(),
                    _ => cache::get(t.id),
                };
                let Some(bytes) = bytes else {
                    self.set_note("PLAY THE TRACK ONCE FIRST, THEN FIND THE BEAT");
                    return;
                };
                self.beat_busy = true;
                self.set_note("FINDING THE BEAT...");
                let (tx, ctx, id) = (self.tx.clone(), self.ctx.clone(), t.id);
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Beats(id, band::detect_beats(bytes)));
                    ctx.request_repaint();
                });
            }
            Opt::Band => {
                if self.band_on {
                    self.band_stop();
                } else {
                    self.band_start();
                }
            }
            Opt::BandStyleSet(i) => self.band_style = i,
            Opt::Part(i) => self.band_parts[i.min(2)] = !self.band_parts[i.min(2)],
            Opt::PartLevel(i, up) => {
                let l = &mut self.band_lv[i.min(2)];
                *l = ((*l + if up { 0.1 } else { -0.1 }) * 10.0).round().clamp(0.0, 15.0) / 10.0;
            }
            Opt::BandLoops(up) => {
                self.band_loops = if up { (self.band_loops + 1).min(99) } else { self.band_loops.saturating_sub(1) }
            }
            Opt::BandExport => self.band_export(),
            Opt::PomoSound => self.pomo_sound = !self.pomo_sound,
        }
    }

    pub(crate) fn set_bpm(&mut self, b: i32) {
        let b = b.clamp(30, 400) as u32;
        self.bpm = b;
        if let Some(t) = self.cur_track() {
            self.store.bpm.insert(t.id, b);
            if let Some(i) = self.store.tune_of(t.id) {
                if self.store.tunes[i].bpm == 0 {
                    self.store.tunes[i].bpm = b;
                }
            }
            self.store_dirty = true;
        }
        self.sync_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_times() {
        assert_eq!(parse_time("1:23.5"), Some(83.5));
        assert_eq!(parse_time("83"), Some(83.0));
        assert_eq!(parse_time(" 0:05 "), Some(5.0));
        // the box shows its label ("A 1:23.4"): typing over it must not break
        assert_eq!(parse_time("A 13.3"), Some(13.3));
        assert_eq!(parse_time("B 2:05"), Some(125.0));
        assert_eq!(parse_time("13.3"), Some(13.3), "13.3 stays 13.3 (it used to land on 13.4)");
        for bad in ["", "abc", "-5", "1:xx", ":"] {
            assert_eq!(parse_time(bad), None, "{:?}", bad);
        }
    }

    #[test]
    fn knob_steps() {
        assert_eq!(knob_step(Knob::LoopA), 0.2);
        assert_eq!(knob_step(Knob::Speed), 1.0);
    }
}
