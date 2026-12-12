//! EAR AND VOICE > SING A PITCH: a note shows; sing it and hold it, the tuner showing the way. Declared in
//! esperanto.rs and shares its helpers.

use super::*;

impl App {
    pub(crate) fn p_menus(&mut self, ui: &mut egui::Ui) {
        let names: Vec<&str> = RANGES.iter().map(|r| r.0).collect();
        if self.esp_menu(ui, "esp_voice", "YOUR VOICE", &names, |s| s.pitch.range, |s, v| s.pitch.range = v) {
            self.esp.pq = None;
        }
        if self.esp_menu(ui, "esp_pnotes", "NOTES", &["NATURAL NOTES ONLY", "ALL 12 NOTES"], |s| s.pitch.all12 as u8, |s, v| s.pitch.all12 = v == 1) {
            self.esp.pq = None;
        }
        self.esp_menu(ui, "esp_oct", "OCTAVE", &["MUST MATCH", "ANY OCTAVE COUNTS"], |s| s.pitch.any_oct as u8, |s, v| s.pitch.any_oct = v == 1);
    }

    pub(crate) fn p_settings(&mut self, ui: &mut egui::Ui, now: f64) {
        crate::views::centered_row(ui, "esp_p1", |ui| {
            self.esp_sing_menus(ui);
            self.esp_menu(ui, "esp_hold", "HOLD IT FOR", &["1/2 SECOND", "1 SECOND", "2 SECONDS"], |s| s.pitch.hold, |s, v| s.pitch.hold = v);
            self.esp_menu(ui, "esp_first", "BEFORE YOU SING", &["PLAY THE NOTE", "DON'T PLAY IT"], |s| s.pitch.silent as u8, |s, v| s.pitch.silent = v == 1);
            self.esp_menu(ui, "esp_auto", "AFTER A MATCH", &["NEXT NOTE RIGHT AWAY", "WAIT FOR ME"], |s| s.pitch.wait as u8, |s, v| s.pitch.wait = v == 1);
        });
        crate::views::centered_row(ui, "esp_p2", |ui| {
            self.esp_check(ui, "SOUND EFFECTS", "A chime after each answer", |s| !s.quiet, |s, v| s.quiet = !v);
            let armed = self.esp.reset_tap.is_some_and(|t| now - t < 4.0);
            if retro_btn(ui, if armed { "TAP AGAIN TO RESET" } else { "RESET SINGING PROGRESS" }, armed).clicked() && Self::esp_two_taps(&mut self.esp.reset_tap, now) {
                let st = &mut self.es().pitch;
                st.total = 0;
                st.correct = 0;
                st.streak = 0;
                st.best = 0;
                st.last20.clear();
                st.times.clear();
                st.per.clear();
                self.store_dirty = true;
                self.toast("Singing progress reset");
            }
        });
    }

    /// The next note to sing: any in your voice's range (the natural ones only, unless all twelve), never the one
    /// before; played first unless that's off.
    pub(crate) fn p_next(&mut self, now: f64) {
        let p = self.es().pitch.clone();
        let (_, lo, hi) = RANGES[(p.range as usize).min(3)];
        let pool: Vec<i32> = (lo..=hi).filter(|m| p.all12 || [0, 2, 4, 5, 7, 9, 11].contains(&m.rem_euclid(12))).filter(|m| Some(*m) != self.esp.last_m).collect();
        if pool.is_empty() {
            return;
        }
        let m = pool[self.esp_rng().int(0, pool.len() as i32 - 1) as usize];
        self.esp.qn += 1;
        self.esp.last_m = Some(m);
        self.esp.p_trail.clear();
        self.esp.p_result = None;
        let play = !p.silent;
        self.esp.pq = Some(PQ { m, t0: now + if play { 1.2 } else { 0.0 }, done: false, held: 0.0 });
        if !self.esp_open_mic() {
            self.esp.p_status = "The mic is busy recording a take.".into();
            return;
        }
        self.esp.p_status = "Sing the note and hold it. The bar fills while you're in tune.".into();
        self.esp.steady = None;
        if play {
            let sound = self.esp_sound();
            self.esp_play(vec![(m, 0.05, 1.4)], sound, now);
            self.esp_later(now + 1.1, Ev::PitchListen);
        } else {
            self.esp.steady = Some(Steady::new(0.2));
        }
        self.esp.last_tick = now;
    }

    pub(crate) fn p_hear(&mut self, now: f64) {
        if let Some(m) = self.esp.pq.as_ref().map(|p| p.m) {
            let sound = self.esp_sound();
            self.esp_play(vec![(m, 0.05, 1.4)], sound, now);
        }
    }

    /// Every 35 ms while a note is on: in tune adds to the hold, off takes away twice as fast.
    pub(crate) fn p_tick(&mut self, now: f64) {
        let raw = self.esp_hear(now);
        let dt = (now - self.esp.last_tick).clamp(0.0, 0.2) as f32;
        let Some(pq) = &self.esp.pq else { return };
        if pq.done {
            return;
        }
        let target = pq.m;
        let Some(steady) = self.esp.steady.as_mut() else { return };
        let smooth = steady.push(raw);
        let p = self.es().pitch.clone();
        let (tol, _) = self.esp_sens();
        let hold_s = [0.5f32, 1.0, 2.0][(p.hold as usize).min(2)];
        let mut held = self.esp.pq.as_ref().unwrap().held;
        let diff = smooth.map(|m| {
            let d = m - target as f32;
            if p.any_oct {
                (d % 12.0 + 18.0).rem_euclid(12.0) - 6.0
            } else {
                d
            }
        });
        match diff {
            Some(d) if d.abs() <= tol => held += dt,
            Some(_) => held = (held - 2.0 * dt).max(0.0),
            None => held = (held - dt).max(0.0),
        }
        if let Some(pq) = &mut self.esp.pq {
            pq.held = held;
        }
        let ok = diff.is_some_and(|d| d.abs() <= tol);
        self.esp.p_trail.push((now, diff, ok));
        self.esp.p_trail.retain(|x| now - x.0 <= 8.0);
        if ok || now - self.esp.p_set_at >= 0.12 {
            self.esp.p_set_at = now;
            self.esp.tuner = TunerNow { diff, m: smooth, sung: smooth.map_or("-".into(), |m| note_name(m.round() as i32)), hold: Some(held / hold_s) };
        } else {
            self.esp.tuner.m = smooth;
        }
        if held >= hold_s {
            self.p_done(true, now);
        } else if now - self.esp.pq.as_ref().unwrap().t0 > 25.0 {
            self.esp.p_status = "Time's up on that one. Listen to it, then try the next.".into();
            self.p_done(false, now);
        }
    }

    pub(crate) fn p_done(&mut self, right: bool, now: f64) {
        let Some(pq) = &mut self.esp.pq else { return };
        if pq.done {
            return;
        }
        pq.done = true;
        let (m, t0) = (pq.m, pq.t0);
        let secs = (now - t0).max(0.0);
        let key = spell_pc(m).name_oct();
        let wait = {
            let p = &mut self.es().pitch;
            p.total += 1;
            if right {
                p.correct += 1;
                p.streak += 1;
                p.best = p.best.max(p.streak);
                push_cap(&mut p.times, round1(secs), 20);
            } else {
                p.streak = 0;
            }
            push_cap(&mut p.last20, right as u8, 20);
            let e = p.per.entry(key.clone()).or_default();
            e.1 += 1;
            e.0 += right as u32;
            p.wait
        };
        self.esp_day(right, now, 2);
        self.esp_sfx(right);
        if right {
            self.esp.p_result = Some((format!("Got it: {} in {:.1} s", key, secs), true));
            if !wait {
                self.esp.p_status = "Nice. Next note coming...".into();
                self.esp_later(now + 1.3, Ev::PitchNext);
            } else {
                self.esp.p_status = "Press Space or NEXT NOTE for another.".into();
            }
        } else {
            self.esp.p_result = Some((format!("That was {}. Here it is.", key), false));
            let sound = self.esp_sound();
            self.esp_play(vec![(m, 0.5, 1.6)], sound, now);
            if self.esp.p_status.is_empty() || !self.esp.p_status.starts_with("Time") {
                self.esp.p_status = "Press NEXT NOTE when you're ready.".into();
            }
        }
        self.store_dirty = true;
    }

    pub(crate) fn p_skip(&mut self, now: f64) {
        if self.esp.pq.as_ref().is_some_and(|p| !p.done) {
            self.esp.p_status.clear();
            self.p_done(false, now);
        } else {
            self.p_next(now);
        }
    }

    pub(crate) fn p_view(&mut self, ui: &mut egui::Ui, now: f64, keys: bool) {
        let p = self.es().pitch.clone();
        if self.esp.pq.as_ref().is_some_and(|q| !q.done) {
            if now - self.esp.last_tick >= 0.035 {
                self.p_tick(now);
                self.esp.last_tick = now;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(35));
        }
        if keys {
            let k = |key: egui::Key| ui.input(|i| i.key_pressed(key) && !i.modifiers.ctrl && !i.modifiers.alt);
            if k(egui::Key::Space) {
                self.p_next(now);
            }
            if k(egui::Key::H) {
                self.p_hear(now);
            }
            if k(egui::Key::K) {
                self.p_skip(now);
            }
        }
        // the note to sing
        let pq_m = self.esp.pq.as_ref().map(|q| q.m);
        match pq_m {
            Some(m) => {
                let sp = spell_pc(m);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(620.0), 70.0), Sense::hover());
                let p2 = ui.painter();
                let w = ptext(p2, Pos2::new(r.min.x + 10.0, r.min.y + 30.0), Align::Min, &sp.name(), 6.0, pal().ink);
                ptext(p2, Pos2::new(r.min.x + 14.0 + w, r.min.y + 44.0), Align::Min, &(sp.dia.div_euclid(7)).to_string(), 2.6, pal().ink2);
                let hz = snd::freq(m as f32).round();
                ptext(p2, Pos2::new(r.min.x + 10.0, r.max.y - 6.0), Align::Min, &format!("{} \u{00b7} {} Hz", if p.any_oct { "Any octave counts" } else { "In this octave" }, hz), 1.5, pal().ink2);
                dr::grand_staff(ui, &[vec![StaffNote { sp, m, col: dr::root_col() }]], &[], 70.0, "");
            }
            None => {
                dr::grand_staff(ui, &[], &[], 70.0, "Press START: your note shows here");
            }
        }
        ui.add_space(6.0);
        crate::views::centered_row(ui, "esp_pb", |ui| {
            if retro_btn(ui, if pq_m.is_none() { "START" } else { "NEXT NOTE" }, false).tip(if pq_m.is_none() { "Start  (Space)" } else { "Next note  (Space)" }).clicked() {
                self.p_next(now);
            }
            if pq_m.is_some() {
                if retro_btn(ui, "HEAR THE NOTE", false).tip("Hear the note  (H)").clicked() {
                    self.p_hear(now);
                }
                if retro_btn(ui, "SKIP", false).tip("Skip  (K)").clicked() {
                    self.p_skip(now);
                }
            }
            dr::meter(ui, self.esp.rms, self.esp.mic.is_some());
        });
        if let Some(m) = &self.esp.mic {
            let e = m.err();
            if !e.is_empty() {
                say(ui, &format!("The mic isn't working: {}", e.to_lowercase()), 1.5, dr::bad());
            }
        }
        if !self.esp.p_status.is_empty() {
            say(ui, &self.esp.p_status.clone(), 1.5, pal().ink2);
        }
        if let Some((t, ok)) = self.esp.p_result.clone() {
            say(ui, &t, 2.0, if ok { dr::good() } else { dr::bad() });
        }
        ui.add_space(6.0);
        let (tol, _) = self.esp_sens();
        if let Some(m) = pq_m {
            let t = self.esp.tuner.clone();
            let mut centre = if self.esp.centre == 0 { m } else { self.esp.centre };
            dr::tuner(
                ui,
                &dr::TunerIn {
                    diff: t.diff,
                    sung: if t.sung.is_empty() { "-" } else { &t.sung },
                    tol: tol * 2.0,
                    hold: t.hold,
                    exact: !p.any_oct,
                    m: t.m,
                    target: m,
                    any: p.any_oct,
                    fine_tol: 10.0,
                },
                &mut centre,
            );
            self.esp.centre = centre;
            ui.add_space(6.0);
        }
        dr::trace(ui, &self.esp.p_trail, tol, if pq_m.is_some() { "target" } else { "" }, now);
        ui.add_space(14.0);
        section_header(ui, "PROGRESS");
        let l20 = if p.last20.is_empty() { "-".to_string() } else { format!("{}%", (p.last20.iter().filter(|x| **x == 1).count() as f32 / p.last20.len() as f32 * 100.0).round()) };
        let avg = if p.times.is_empty() { "-".to_string() } else { format!("{:.1} s", p.times.iter().sum::<f32>() / p.times.len() as f32) };
        dr::tiles(ui, &[("LAST 20", l20), ("MATCHED", format!("{} / {}", p.correct, p.total)), ("STREAK", p.streak.to_string()), ("AVG TIME TO FIND IT", avg)]);
        dots(ui, &p.last20);
        let mut rows: Vec<(i32, String)> = p
            .per
            .iter()
            .map(|(k, (h, t))| {
                // (sorted by pitch: the letter, its sign and octave read back)
                let m = name_pitch(k).unwrap_or(0);
                (m, format!("{} {}/{}", k, h, t))
            })
            .collect();
        rows.sort();
        if !rows.is_empty() {
            mini_header(ui, "EACH NOTE");
            ui.horizontal_wrapped(|ui| {
                for (_, r) in rows {
                    label(ui, &r, 90.0);
                }
            });
        }
    }
}
