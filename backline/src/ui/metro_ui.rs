//! The metronome: its pill, its panel (meter, sound, speed trainer, following the song), the pendulum and the
//! beat bars. Declared in tools.rs and shares its helpers.

use super::*;

impl App {
    // ------------------------------------------------------------ METRONOME
    /// The metronome as a small pill: the left part starts or stops it, the rest opens the full metronome.
    pub(crate) fn metro_pill(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        self.tm.metro_pill = Some((ui.ctx().cumulative_pass_nr(), r));
        let on = self.mt.on;
        let id = ui.id().with("metro_pill");
        let split = r.min.x + r.height();
        let left = Rect::from_min_max(r.min, Pos2::new(split, r.max.y));
        let right = Rect::from_min_max(Pos2::new(split, r.min.y), r.max);
        let lr = ui.interact(left, id.with("go"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(if on {
            "Stop metronome"
        } else {
            "Start metronome"
        });
        let rr = ui
            .interact(right, id.with("open"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip("Metronome");
        let p = ui.painter().clone();
        pill_face(&p, r, self.metro_open, lr.hovered() || rr.hovered());
        let dot = Rect::from_center_size(left.center() + Vec2::new(2.0, 0.0), Vec2::splat(r.height() * 0.4));
        if on {
            ui.ctx().request_repaint();
            // the dot flashes on the beat
            let (beat, frac, muted) = self.metro_pos();
            let hit = if beat.is_some() && !muted { (1.0 - frac / 0.35).clamp(0.0, 1.0) } else { 0.0 };
            p.circle_filled(dot.center(), r.height() * (0.14 + 0.06 * hit), mix(pal().ink2, pal().red, hit));
        } else {
            crate::vicon::named(&p, dot, "play", if lr.hovered() { pal().ink } else { pal().ink2 });
        }
        // a note, the tempo, the meter
        let note = Rect::from_center_size(Pos2::new(right.min.x + 9.0, right.center().y), Vec2::splat(r.height() * 0.5));
        crate::vicon::named(&p, note, "note", pal().ink2);
        let words = Rect::from_min_max(Pos2::new(note.max.x + 2.0, r.min.y), r.max);
        pill_words(&p, words, &format!("{} BPM", self.mt_bpm), &format!("{}/{}", self.mt.beats, self.mt.unit), pal().ink);
        if lr.clicked() {
            acts.push(Action::Opt(Opt::MetroOn));
        }
        if rr.clicked() {
            if !self.metro_open {
                self.timer_open = false;
            }
            acts.push(Action::MetroPanel);
        }
    }

    pub(crate) fn metro_box(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        float_panel(ui, "METRONOME", |ui| {
            let full_w = (ui.ctx().screen_rect().width() - 48.0).clamp(300.0, 680.0);
            ui.set_width(full_w);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            let on = self.mt.on;
            // the top bar: start, tempo, tap, the meter, close
            ui.horizontal_wrapped(|ui| {
                if icon_pill(ui, if on { "stop" } else { "play" }, if on { "STOP" } else { "START" }, 96.0, on).clicked() {
                    acts.push(Action::Opt(Opt::MetroOn));
                }
                ui.add_space(6.0);
                label(ui, "BPM", 36.0);
                let s = self.mt_bpm.to_string();
                self.num_step(
                    ui,
                    acts,
                    F_BPM,
                    52.0,
                    Knob::MetroBpm,
                    s,
                    "Metronome tempo",
                );
                if retro_btn_w(ui, "TAP", 52.0, false).tip("Tap tempo").clicked() {
                    acts.push(Action::TapTempo);
                }
                let gs = band::groupings(self.mt.beats);
                let meter = match self.mt_group {
                    k if k > 0 && k <= gs.len() => format!(
                        "{}/{}  {}",
                        self.mt.beats,
                        self.mt.unit,
                        gs[k - 1].iter().map(|n| n.to_string()).collect::<Vec<_>>().join("+")
                    ),
                    _ => format!("{}/{}", self.mt.beats, self.mt.unit),
                };
                lcd_box(ui, &meter, 60.0, pal().ink);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ibutton(ui, "close", "Close", false).clicked() {
                        acts.push(Action::MetroPanel);
                    }
                });
            });
            // the pendulum and the beats: each bar's height is that beat's volume; click one to change it
            ui.horizontal(|ui| {
                let h = 76.0;
                let (pr, _) = ui.allocate_exact_size(Vec2::new(h, h), Sense::hover());
                self.pendulum(ui, pr);
                let w = ui.available_width();
                self.beat_bars(ui, acts, w, h);
            });
            if on {
                ui.ctx().request_repaint();
            }
            // four boxes: meter, sound, trainer, with the track
            let two = full_w >= 600.0;
            let col_w = if two { (full_w - 10.0) / 2.0 } else { full_w };
            let meter_box = |me: &mut Self, ui: &mut egui::Ui, acts: &mut Vec<Action>| {
                group_box(ui, "METER", col_w, |ui| me.metro_meter(ui, acts));
            };
            if two {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        meter_box(self, ui, acts);
                        group_box(ui, "TRAINER", col_w, |ui| self.metro_trainer(ui, acts));
                    });
                    ui.vertical(|ui| {
                        group_box(ui, "SOUND", col_w, |ui| self.metro_sound(ui, acts));
                        group_box(ui, "TRACK SYNC", col_w, |ui| self.metro_track(ui, acts));
                    });
                });
            } else {
                meter_box(self, ui, acts);
                group_box(ui, "SOUND", col_w, |ui| self.metro_sound(ui, acts));
                group_box(ui, "TRAINER", col_w, |ui| self.metro_trainer(ui, acts));
                group_box(ui, "TRACK SYNC", col_w, |ui| self.metro_track(ui, acts));
            }
        });
    }

    /// Beats per bar, what one beat is, and the accent groups.
    pub(crate) fn metro_meter(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.horizontal_wrapped(|ui| {
            let s = self.mt.beats.to_string();
            self.num_step(
                ui,
                acts,
                F_BEATS,
                36.0,
                Knob::Beats,
                s,
                "Beats per bar (1-32) · Or type a meter, like 11/17",
            );
            label(ui, "/", 14.0);
            let shown = self.mt.unit.to_string();
            if let Some(txt) = self.entry(ui, F_UNIT, 44.0, &shown) {
                acts.push(Action::SetKnob(Knob::Unit, txt));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for n in [4u8, 8, 16] {
                if retro_btn_w(ui, &n.to_string(), 38.0, self.mt.unit == n)
                    .tip("Beat unit")
                    .clicked()
                {
                    acts.push(Action::Opt(Opt::UnitSet(n)));
                }
            }
        });
        let gs = band::groupings(self.mt.beats);
        if gs.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                label(ui, "ACCENT", 60.0);
                let txt = match self.mt_group {
                    k if k > 0 && k <= gs.len() => gs[k - 1].iter().map(|n| n.to_string()).collect::<Vec<_>>().join("+"),
                    _ => "GROUPS".to_string(),
                };
                if retro_btn_w(ui, &txt, 140.0, self.mt_group > 0)
                    .tip("Accent grouping · Click to cycle")
                    .clicked()
                {
                    acts.push(Action::Opt(Opt::Group));
                }
            });
        }
    }

    /// Subdivisions, beat-volume presets and the metronome's own volume.
    pub(crate) fn metro_sound(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let sub = ["NO SUBDIV", "EIGHTHS", "TRIPLETS", "SIXTEENTHS"][(self.mt.sub as usize).min(3)];
        if retro_btn_w(ui, sub, 130.0, self.mt.sub > 0)
            .tip("Subdivisions · Click to cycle")
            .clicked()
        {
            acts.push(Action::Opt(Opt::Sub));
        }
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["ALL", "2 & 4", "1 ONLY"].iter().enumerate() {
                if retro_btn_w(ui, name, 66.0, false).tip("Beat volume preset").clicked() {
                    acts.push(Action::Opt(Opt::Preset(i as u8)));
                }
            }
        });
        // its own volume: louder or softer against the song, without touching the main volume
        ui.horizontal(|ui| {
            label(ui, "VOL", 36.0);
            let (r, resp) =
                ui.allocate_exact_size(Vec2::new((ui.available_width() - 8.0).clamp(80.0, 180.0), bh()), Sense::click_and_drag());
            inset(ui.painter(), r, pal().display);
            let inner = r.shrink(4.0);
            let fill = Rect::from_min_size(inner.min, Vec2::new(inner.width() * self.mt_vol, inner.height()));
            ui.painter().rect_filled(fill, if crate::winamp_ui::chrome_on() { 3.0 } else { 0.0 }, pal().ink2);
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                .tip("Metronome volume");
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
                self.mt_vol = ((p.x - inner.min.x) / inner.width()).clamp(0.0, 1.0);
                self.player.send(crate::player::Cmd::MetroVolume(self.mt_vol * self.mt_vol));
                self.dirty = true;
            }
        });
    }

    /// Bars of click then bars of silence; getting faster every few bars.
    pub(crate) fn metro_trainer(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.horizontal_wrapped(|ui| {
            label(ui, "GAP PLAY", 80.0);
            let p = if self.mt.gap_play == 0 { "OFF".to_string() } else { self.mt.gap_play.to_string() };
            self.num_step(ui, acts, F_GAP_PLAY, 44.0, Knob::GapPlay, p, "Bars of click before the gap (0 = off)");
        });
        ui.horizontal_wrapped(|ui| {
            label(ui, "THEN MUTE", 80.0);
            let m = self.mt.gap_mute.to_string();
            self.num_step(ui, acts, F_GAP_MUTE, 36.0, Knob::GapMute, m, "Bars of silence");
        });
        ui.horizontal_wrapped(|ui| {
            label(ui, "FASTER", 80.0);
            let r = if self.mt.ramp_bars == 0 { "OFF".to_string() } else { self.mt.ramp_bars.to_string() };
            self.num_step(ui, acts, F_RAMP_BARS, 44.0, Knob::RampBars, r, "Speed up every N bars (0 = off)");
            label(ui, "BARS", 40.0);
        });
        ui.horizontal_wrapped(|ui| {
            label(ui, "BY", 80.0);
            let b = self.mt.ramp_bpm.to_string();
            self.num_step(ui, acts, F_RAMP_BPM, 36.0, Knob::RampBpm, b, "BPM added each step");
            label(ui, "BPM", 40.0);
        });
    }

    /// Following the playing track: its speed, its beat.
    pub(crate) fn metro_track(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        if self.cur.is_none() || self.stopped {
            dim_line(ui, "PLAY A TRACK TO CLICK ALONG WITH IT.", 1.0, pal().dim);
            return;
        }
        if check_box(ui, "FOLLOW SPEED", self.mt.follow).tip("Metronome follows playback speed").clicked() {
            acts.push(Action::Opt(Opt::Follow));
        }
        ui.horizontal_wrapped(|ui| {
            let tip = "Lock the metronome to the track's beat";
            if check_box(ui, "LOCK TO TRACK", self.mt.sync).tip(tip).clicked() {
                acts.push(Action::Opt(Opt::Sync));
            }
            let busy = self.beat_busy;
            if retro_btn_w(ui, if busy { "LISTENING..." } else { "FIND BEAT" }, 110.0, busy).clicked() {
                acts.push(Action::Opt(Opt::FindBeats));
            }
        });
        if self.mt.sync {
            let tid = self.cur_track().map(|x| x.id);
            let (msg, red) = if self.beat_busy {
                ("FINDING THE BEAT...", false)
            } else if tid.is_some_and(|i| self.beat_failed.contains(&i)) {
                ("NO STEADY BEAT FOUND. USING YOUR OWN TEMPO", true)
            } else if self.beat.map(|b| b.0) == tid && self.beat.is_some() {
                ("LOCKED TO THE TRACK", false)
            } else {
                ("WAITING. PLAY THE TRACK ONCE, THEN THE BEAT IS FOUND.", false)
            };
            dim_line(ui, msg, 1.0, if red { pal().red } else { pal().ink2 });
        }
        if self.beat.is_some() {
            ui.horizontal_wrapped(|ui| {
                label(ui, "TRACK BEAT", 90.0);
                let bpm = self.beat.map_or(0.0, |b| 60.0 / b.1);
                lcd_box(ui, &format!("{:.0} BPM", bpm), 80.0, pal().ink);
                if retro_btn_w(ui, "x2", 40.0, false).tip("Double tempo").clicked() {
                    acts.push(Action::Opt(Opt::Double));
                }
                if retro_btn_w(ui, "/2", 40.0, false).tip("Halve tempo").clicked() {
                    acts.push(Action::Opt(Opt::Half));
                }
            });
            ui.horizontal_wrapped(|ui| {
                label(ui, "OFFSET", 90.0);
                let s = format!("{}", self.mt.shift_ms);
                self.num_step(ui, acts, F_SHIFT, 52.0, Knob::Shift, s, "Metronome offset (ms)");
                label(ui, "MS", 30.0);
            });
        }
    }

    /// Tempo shown in the box: the playing track's, else the metronome's own.
    pub(crate) fn knob_bpm(&self) -> u32 {
        if self.bpm > 0 {
            self.bpm
        } else {
            self.mt_bpm
        }
    }

    /// Where the metronome is in the bar: the beat, how far into it, and whether the gap trainer has it silent.
    pub(crate) fn metro_pos(&self) -> (Option<usize>, f32, bool) {
        let beats = self.mt.beats.clamp(1, 32) as usize;
        match (self.mt.on, self.mt_vis) {
            (true, Some((t0, spb, cycle))) => {
                let now = Instant::now();
                if now < t0 {
                    (None, 0.0, false)
                } else {
                    let e = (now - t0).as_secs_f32() / spb.max(0.05);
                    let n = e.floor() as usize % cycle.max(1);
                    let silent = self.mt.gap_play > 0 && n >= self.mt.gap_play as usize * beats;
                    (Some(n % beats), e.fract(), silent)
                }
            }
            _ => (None, 0.0, false),
        }
    }

    /// A swinging pendulum in `rect`; its tip flashes on the beat.
    pub(crate) fn pendulum(&self, ui: &egui::Ui, rect: Rect) {
        let (_, frac, muted) = self.metro_pos();
        inset(ui.painter(), rect, pal().display);
        let p = ui.painter();
        let k = rect.height() / 132.0;
        let pivot = Pos2::new(rect.center().x, rect.max.y - 14.0 * k);
        let phase = match (self.mt.on, self.mt_vis) {
            (true, Some((t0, spb, _))) if Instant::now() >= t0 => Some((Instant::now() - t0).as_secs_f32() / spb.max(0.05)),
            _ => None,
        };
        let swing = phase.map_or(0.0, |e| (std::f32::consts::PI * e).cos());
        let len = 106.0 * k;
        for a in [-0.62f32, 0.0, 0.62] {
            let q = pivot + Vec2::new(a.sin() * (len + 6.0 * k), -a.cos() * (len + 6.0 * k));
            fill_rect(p, Rect::from_center_size(q, Vec2::new(2.0, 4.0)), pal().groove);
        }
        let rod = |ang: f32, col: egui::Color32| {
            let tip = pivot + Vec2::new(ang.sin() * len, -ang.cos() * len);
            p.line_segment([pivot, tip], egui::Stroke::new(2.0_f32, col));
            tip
        };
        // two faint afterimages so the motion reads as smooth
        if let Some(e) = phase {
            for (back, col) in [(0.16f32, pal().display_ghost), (0.08, pal().groove)] {
                let _ = rod(0.62 * (std::f32::consts::PI * (e - back)).cos(), col);
            }
        }
        let tip = rod(swing * 0.62, pal().ink2);
        let weight = pivot + (tip - pivot) * 0.7;
        fill_rect(p, Rect::from_center_size(weight, Vec2::new(14.0 * k, 10.0 * k)), pal().ink);
        let hit = if self.mt.on && !muted { (1.0 - frac / 0.35).clamp(0.0, 1.0) } else { 0.0 };
        p.circle_filled(tip, 6.0 * k + 1.0, pal().ink);
        p.circle_filled(tip, 4.0 * k + 0.5, mix(pal().display, pal().red, hit));
        fill_rect(p, Rect::from_center_size(pivot, Vec2::new(30.0 * k, 8.0 * k)), pal().ink);
    }

    /// The beats as bars: each one's height is its volume (loud, normal, quiet, silent), the accent groups set apart.
    /// Click a beat to step its volume.
    pub(crate) fn beat_bars(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, w: f32, h: f32) {
        let beats = self.mt.beats.clamp(1, 32) as usize;
        let (beat_no, frac, muted) = self.metro_pos();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let gs = band::groupings(self.mt.beats);
        let groups: Vec<u32> = match self.mt_group {
            k if k > 0 && k <= gs.len() => gs[k - 1].clone(),
            _ => vec![beats as u32],
        };
        let mut starts = vec![false; beats];
        let mut at = 0usize;
        for g in &groups {
            if at > 0 && at < beats {
                starts[at] = true;
            }
            at += *g as usize;
        }
        let gaps = starts.iter().filter(|s| **s).count() as f32;
        let (gap, big) = (4.0, 14.0);
        let bw = ((w - gap * (beats as f32 - 1.0) - (big - gap) * gaps) / beats as f32).clamp(6.0, 56.0);
        let total = bw * beats as f32 + gap * (beats as f32 - 1.0) + (big - gap) * gaps;
        let mut x = rect.min.x + ((w - total) / 2.0).max(0.0);
        let num_h = if bw >= 12.0 { 14.0 } else { 0.0 };
        let (top, base) = (rect.min.y + 2.0, rect.max.y - num_h - 2.0);
        let round = if crate::winamp_ui::chrome_on() { 3.0 } else { 0.0 };
        for b in 0..beats {
            if starts[b] {
                x += big - gap;
            }
            let slot = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bw, rect.max.y));
            let lvl = self.mt.levels[b].min(3) as usize;
            let now = beat_no == Some(b) && !muted && lvl > 0;
            let resp = ui
                .interact(slot, ui.id().with(("beat", b)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip("Beat volume · Click to cycle");
            let p = ui.painter();
            let well = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bw, base));
            p.rect_filled(well, round, pal().display);
            let full = well.height() - 4.0;
            let fh = [0.0, 0.34, 0.67, 1.0][lvl] * full;
            if lvl == 0 {
                p.rect_stroke(
                    Rect::from_min_max(Pos2::new(x + 2.0, base - 6.0), Pos2::new(x + bw - 2.0, base - 2.0)),
                    1.0,
                    egui::Stroke::new(1.0_f32, pal().dim),
                );
            } else {
                let bar = Rect::from_min_max(Pos2::new(x + 2.0, base - 2.0 - fh), Pos2::new(x + bw - 2.0, base - 2.0));
                let col = if now {
                    mix(pal().red, pal().ink2, (frac / 0.6).clamp(0.0, 1.0))
                } else if resp.hovered() {
                    pal().ink
                } else {
                    pal().ink2
                };
                p.rect_filled(bar, round, col);
            }
            if now {
                p.rect_stroke(well, round, egui::Stroke::new(2.0_f32, pal().red));
            }
            if num_h > 0.0 {
                let col = if now { pal().red } else { pal().dim };
                ptext(p, Pos2::new(slot.center().x, base + num_h / 2.0 + 1.0), Align::Center, &(b + 1).to_string(), 1.0, col);
            }
            if resp.clicked() {
                acts.push(Action::Opt(Opt::Level(b)));
            }
            x += bw + gap;
        }
        if muted {
            ptext(ui.painter(), rect.min + Vec2::new(6.0, 8.0), Align::Min, "MUTED", 1.0, pal().red);
        }
    }
}
