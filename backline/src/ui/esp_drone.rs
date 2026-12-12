//! EAR AND VOICE > HARMONY DRONE: a harmony rings like a drone; name it (and its inversion), then see it on the
//! staff, the neck, as an arpeggio and in piano hands. Declared in esperanto.rs and shares its helpers.

use super::*;

impl App {
    pub(crate) fn d_pool(&mut self) -> Vec<usize> {
        let d = &self.es().drone;
        dr_pool(d.level, &d.groups)
    }

    pub(crate) fn d_menus(&mut self, ui: &mut egui::Ui) {
        let mut items: Vec<String> = DR_LEVELS.iter().enumerate().map(|(k, l)| format!("{}  {}", k + 1, l.0.to_uppercase())).collect();
        items.push("CUSTOM".into());
        let refs: Vec<&str> = items.iter().map(|x| x.as_str()).collect();
        if self.esp_menu(ui, "esp_dlevel", "LEVEL", &refs, |s| s.drone.level, |s, v| s.drone.level = v) {
            self.d_check_pool();
        }
        self.esp_menu(ui, "esp_voicing", "VOICING", &["CLOSE", "SPREAD", "MIXED", "GUITAR SHAPE"], |s| s.drone.voicing, |s, v| s.drone.voicing = v);
        let keys = Self::key_items();
        let refs: Vec<&str> = keys.iter().map(|x| x.as_str()).collect();
        self.esp_menu(ui, "esp_droot", "ROOT", &refs, |s| if s.drone.fixed { s.drone.key + 1 } else { 0 }, |s, v| {
            s.drone.fixed = v > 0;
            if v > 0 {
                s.drone.key = v - 1;
            }
        });
        if self.esp_menu(ui, "esp_dsound", "DRONE SOUND", &["PAD", "ORGAN", "STRINGS", "PIANO"], |s| s.drone.sound, |s, v| s.drone.sound = v) {
            // (a drone ringing starts again in the new sound)
            if self.esp.drone.as_ref().is_some_and(|c| !c.stopping()) {
                if let Some(dq) = self.esp.dq.clone() {
                    self.d_drone(&dq.notes, ui.input(|i| i.time));
                }
            }
        }
    }

    /// The question left the pool (a new level, sets or inversions): it's dropped and the drone stops.
    pub(crate) fn d_check_pool(&mut self) {
        let pool = self.d_pool();
        if self.esp.dq.as_ref().is_some_and(|q| !q.answered && !pool.contains(&q.id)) {
            self.esp.dq = None;
            self.esp.d_result = None;
            if let Some(c) = self.esp.drone.take() {
                c.stop(0.4);
            }
        }
    }

    pub(crate) fn d_settings(&mut self, ui: &mut egui::Ui, now: f64) {
        let d = self.es().drone.clone();
        if d.level as usize >= DR_LEVELS.len() {
            crate::views::centered_row(ui, "esp_d1", |ui| {
                label(ui, "HARMONIES", 0.0);
                for (k, g) in HARM_GROUPS.iter().enumerate() {
                    if check_box(ui, &g.to_uppercase(), d.groups[k]).clicked() {
                        let st = &mut self.es().drone;
                        st.groups[k] = !st.groups[k];
                        if !st.groups.iter().any(|x| *x) {
                            st.groups[0] = true;
                        }
                        self.store_dirty = true;
                        self.d_check_pool();
                    }
                }
            });
        }
        crate::views::centered_row(ui, "esp_d2", |ui| {
            if d.voicing != 3 {
                self.esp_menu(ui, "esp_range", "RANGE", &["CLOSE  R 3 5", "OCTAVE  R 3 5 8", "10TH", "12TH", "2 OCTAVES  15TH"], |s| s.drone.range, |s, v| s.drone.range = v);
            }
            if self.esp_check(ui, "INCLUDE INVERSIONS", "Then name the inversion too", |s| s.drone.inv, |s, v| s.drone.inv = v)
                && self.esp.dq.as_ref().is_some_and(|q| !q.answered)
            {
                self.esp.dq = None;
                if let Some(c) = self.esp.drone.take() {
                    c.stop(0.4);
                }
            }
            let pos: Vec<String> = POS.iter().map(|p| p.0.to_uppercase()).collect();
            let refs: Vec<&str> = pos.iter().map(|x| x.as_str()).collect();
            self.esp_menu(ui, "esp_gpos", "GUITAR POSITION", &refs, |s| s.drone.gpos, |s, v| s.drone.gpos = v);
            self.esp_menu(ui, "esp_ring", "LET IT RING", &["UNTIL I STOP IT", "8 SECONDS", "4 SECONDS"], |s| s.drone.ring, |s, v| s.drone.ring = v);
            self.esp_check(ui, "LOW ROOT UNDERNEATH", "The root, under the lowest note", |s| s.drone.pedal, |s, v| s.drone.pedal = v);
        });
        crate::views::centered_row(ui, "esp_d3", |ui| {
            label(ui, "SHOW THE ANSWER AS", 0.0);
            for (k, name) in ["VOICING", "GUITAR CHORD", "ARPEGGIO", "PIANO"].iter().enumerate() {
                if check_box(ui, name, d.views[k]).clicked() {
                    let st = &mut self.es().drone;
                    st.views[k] = !st.views[k];
                    self.store_dirty = true;
                }
            }
        });
        crate::views::centered_row(ui, "esp_d4", |ui| {
            self.esp_menu(ui, "esp_adapt", "PRACTICE", &["MORE OF MY WEAK ONES", "ALL EQUALLY"], |s| if s.drone.adapt { 0 } else { 1 }, |s, v| s.drone.adapt = v == 0);
            self.esp_check(ui, "SOUND EFFECTS", "A chime after each answer", |s| !s.quiet, |s, v| s.quiet = !v);
            let armed = self.esp.reset_tap.is_some_and(|t| now - t < 4.0);
            if retro_btn(ui, if armed { "TAP AGAIN TO RESET" } else { "RESET HARMONY PROGRESS" }, armed).clicked() && Self::esp_two_taps(&mut self.esp.reset_tap, now) {
                let st = &mut self.es().drone;
                st.total = 0;
                st.correct = 0;
                st.streak = 0;
                st.best = 0;
                st.last20.clear();
                st.per.clear();
                self.store_dirty = true;
                self.toast("Harmony progress reset");
            }
        });
    }

    /// The next harmony: the weak ones more often (with that on), never the one before twice running.
    pub(crate) fn d_pick(&mut self) -> usize {
        let pool = self.d_pool();
        let d = self.es().drone.clone();
        let prev = self.esp.dq.as_ref().map(|q| q.id);
        let ws: Vec<f32> = pool
            .iter()
            .map(|&k| {
                if pool.len() > 1 && Some(k) == prev {
                    return 0.0;
                }
                if !d.adapt {
                    return 1.0;
                }
                let miss = d.per.get(HARM[k].id).filter(|p| !p.2.is_empty()).map_or(0.5, |p| p.2.iter().filter(|x| **x == 0).count() as f32 / p.2.len() as f32);
                1.0 + 3.0 * miss
            })
            .collect();
        let total: f32 = ws.iter().sum();
        let mut at = self.esp_rng().unit() * total;
        for (k, w) in ws.iter().enumerate() {
            if at < *w {
                return pool[k];
            }
            at -= w;
        }
        *pool.last().unwrap_or(&0)
    }

    pub(crate) fn d_new(&mut self, now: f64) {
        let id = self.d_pick();
        let d = self.es().drone.clone();
        let h = &HARM[id];
        let root = if d.fixed { 48 + d.key as i32 } else { self.esp_rng().int(48, 59) };
        let inv = if d.inv { self.esp_rng().int(0, dr_inv_count(h) as i32 - 1) as usize } else { 0 };
        let kind = if d.voicing == 2 { self.esp_rng().int(0, 1) as u8 } else { d.voicing };
        let (notes, kind, frets, in_pos) = dr_build(h, root, inv, kind, d.range, POS[(d.gpos as usize).min(6)].1);
        self.esp.qn += 1;
        self.esp.dq = Some(DQ { id, root, inv, notes: notes.clone(), kind, frets, in_pos, answered: false, right: false, picked: None, picked_inv: None, stage_inv: false });
        self.esp.d_result = None;
        self.esp.d_prompt = if d.inv {
            "Listen to it ring. What quality is it? Then you'll pick the inversion.".into()
        } else {
            "Listen to it ring. What harmony is it?".into()
        };
        self.d_drone(&notes, now);
    }

    /// The drone rings these notes (the one ringing fades first).
    pub(crate) fn d_drone(&mut self, notes: &[i32], now: f64) {
        if let Some(c) = self.esp.drone.take() {
            c.stop(0.25);
        }
        let d = self.es().drone.clone();
        let mut notes = notes.to_vec();
        if d.pedal {
            // the root an octave or so under the lowest note (an inversion's lowest note isn't the root)
            let lo = notes.iter().copied().min().unwrap_or(48);
            let root = self.esp.dq.as_ref().map_or(lo, |q| q.root);
            let mut p = lo - 12 - (lo - 12 - root).rem_euclid(12);
            while p < 28 {
                p += 12;
            }
            notes.push(p);
        }
        let sound = match d.sound {
            1 => snd::DroneSound::Organ,
            2 => snd::DroneSound::Strings,
            3 => snd::DroneSound::Piano,
            _ => snd::DroneSound::Pad,
        };
        let ring = match d.ring {
            1 => Some(8.0),
            2 => Some(4.0),
            _ => None,
        };
        let seed = self.esp_rng().next();
        let (drone, ctl) = snd::Drone::new(&notes, sound, ring, seed);
        self.player.send(Cmd::Drone(Box::new(drone), 0.9));
        self.esp.drone = Some(ctl);
        self.esp.drone_end = Some(now + ring.map_or(if sound == snd::DroneSound::Piano { 66.0 } else { 120.0 }, |r| r as f64));
    }

    pub(crate) fn d_stop(&mut self, fade: f32) {
        if let Some(c) = self.esp.drone.take() {
            c.stop(fade);
        }
    }

    /// Notes heard another way: "arp" up and back down in the trainer's sound, "strum" plucked, else a piano chord.
    pub(crate) fn d_play(&mut self, notes: &[i32], how: &str, fade: f32, now: f64) {
        self.d_stop(fade);
        let mut ns = notes.to_vec();
        ns.sort();
        let sch: Vec<(i32, f32, f32)> = match how {
            "arp" => {
                let mut seq = ns.clone();
                seq.extend(ns.iter().rev().skip(1));
                let n = seq.len();
                seq.iter().enumerate().map(|(i, m)| (*m, 0.05 + i as f32 * 0.3, if i + 1 == n { 1.6 } else { 0.6 })).collect()
            }
            "strum" => ns.iter().enumerate().map(|(i, m)| (*m, 0.05 + i as f32 * 0.045, 2.6)).collect(),
            _ => ns.iter().map(|m| (*m, 0.05, 2.6)).collect(),
        };
        let sound = match how {
            "arp" => self.esp_sound(),
            "strum" => Sound::Guitar,
            _ => Sound::Piano,
        };
        self.esp_play(sch, sound, now);
    }

    /// A harmony clicked: the answer (or, with inversions, the quality first).
    pub(crate) fn d_answer(&mut self, k: usize, now: f64) {
        let Some(dq) = self.esp.dq.clone() else { return };
        if dq.answered {
            return;
        }
        if self.es().drone.inv {
            if let Some(q) = &mut self.esp.dq {
                q.picked = Some(k);
                q.stage_inv = true;
            }
            self.esp.d_prompt = format!("You picked {}. Now: which inversion? Listen to the lowest note.", HARM[k].name);
            return;
        }
        self.d_finish(k, 0, now);
    }

    pub(crate) fn d_finish(&mut self, id: usize, inv: usize, now: f64) {
        let Some(mut dq) = self.esp.dq.clone() else { return };
        let inv_on = self.es().drone.inv;
        let right = id == dq.id && (!inv_on || inv == dq.inv);
        dq.answered = true;
        dq.right = right;
        dq.picked = Some(id);
        dq.picked_inv = Some(inv);
        dq.stage_inv = false;
        self.esp.dq = Some(dq.clone());
        {
            let d = &mut self.es().drone;
            d.total += 1;
            if right {
                d.correct += 1;
                d.streak += 1;
                d.best = d.best.max(d.streak);
            } else {
                d.streak = 0;
            }
            push_cap(&mut d.last20, right as u8, 20);
            let e = d.per.entry(HARM[dq.id].id.to_string()).or_default();
            e.1 += 1;
            e.0 += right as u32;
            push_cap(&mut e.2, right as u8, 10);
        }
        self.esp_day(right, now, 1);
        self.esp_sfx(right);
        let h = &HARM[dq.id];
        let bass = dq.notes.iter().copied().min().unwrap_or(dq.root);
        let it = format!("{}{}", h.name, if inv_on { format!(", {}", INV_NAMES[dq.inv].to_lowercase()) } else { String::new() });
        let name = chord_name(h, dq.root, bass);
        let text = if right {
            format!("Correct: {} ({})", it, name)
        } else {
            let mine = format!("{}{}", HARM[id].name, if inv_on { format!(", {}", INV_NAMES[inv.min(3)].to_lowercase()) } else { String::new() });
            let why = if id == dq.id {
                ": right quality, wrong inversion."
            } else if inv_on && inv == dq.inv {
                ": right inversion, wrong quality."
            } else {
                "."
            };
            format!("It was {} ({}). You picked {}{}", it, name, mine, why)
        };
        self.esp.d_result = Some((text, right));
        self.esp.d_prompt = if right {
            "Nice ear. Still ringing: listen to how it sounds now you know its name.".into()
        } else {
            "Listen to it again with its name in mind, then compare it with what you picked.".into()
        };
        self.store_dirty = true;
    }

    pub(crate) fn d_view(&mut self, ui: &mut egui::Ui, now: f64, keys: bool) {
        let d = self.es().drone.clone();
        let dq = self.esp.dq.clone();
        let ringing = self.esp.drone.as_ref().is_some_and(|c| !c.stopping()) && self.esp.drone_end.is_some_and(|e| now < e);
        if ringing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        let pool = self.d_pool();
        if keys {
            let k = |key: egui::Key| ui.input(|i| i.key_pressed(key) && !i.modifiers.ctrl && !i.modifiers.alt);
            if k(egui::Key::Space) {
                match &dq {
                    Some(q) if !q.answered => {
                        let n = q.notes.clone();
                        self.d_drone(&n, now);
                    }
                    _ => self.d_new(now),
                }
            }
            if k(egui::Key::Enter) && dq.as_ref().is_some_and(|q| q.answered) {
                self.d_new(now);
            }
            if k(egui::Key::S) {
                self.d_stop(0.8);
            }
            if k(egui::Key::A) {
                if let Some(q) = &dq {
                    let n = q.notes.clone();
                    self.d_play(&n, "arp", 0.3, now);
                }
            }
            let nums = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9];
            if let Some(q) = &dq {
                if !q.answered {
                    for (n, key) in nums.iter().enumerate() {
                        if k(*key) {
                            if q.stage_inv {
                                let count = dr_inv_count(&HARM[q.picked.unwrap_or(q.id)]).max(3);
                                if n < count {
                                    self.d_finish(q.picked.unwrap_or(q.id), n, now);
                                }
                            } else if let Some(id) = pool.get(n) {
                                self.d_answer(*id, now);
                            }
                        }
                    }
                }
            }
        }
        let dq = self.esp.dq.clone();
        let prompt = if dq.is_none() { "Press START. A harmony will ring like a drone: listen, then pick what it is.".to_string() } else { self.esp.d_prompt.clone() };
        ui.add_space(4.0);
        say(ui, &prompt, 2.0, pal().ink);
        ui.add_space(6.0);
        crate::views::centered_row(ui, "esp_db", |ui| {
            let play = if dq.is_none() { "START" } else { "REPLAY" };
            if dq.as_ref().is_none_or(|q| !q.answered) && retro_btn(ui, play, false).tip(key_tip(play, "Space")).clicked() {
                match &dq {
                    Some(q) => {
                        let n = q.notes.clone();
                        self.d_drone(&n, now);
                    }
                    None => self.d_new(now),
                }
            }
            if let Some(q) = &dq {
                if q.answered && retro_btn(ui, "NEXT", false).tip("Next  (Enter)").clicked() {
                    self.d_new(now);
                }
                // the ways to hear it, one strip (style sheet 13)
                crate::strip(ui, |ui| {
                    if q.answered {
                        if retro_btn(ui, "HEAR IT AGAIN", false).clicked() {
                            let n = q.notes.clone();
                            self.d_drone(&n, now);
                        }
                        if !q.right {
                            if let Some(p) = q.picked {
                                let h = &HARM[p];
                                if retro_btn(ui, &format!("HEAR {}", h.name.to_uppercase()), false).tip("What you picked, voiced the same way").clicked() {
                                    let b = q.picked_inv.unwrap_or(0).min(dr_inv_count(h) - 1);
                                    let (n, ..) = dr_build(h, q.root, b, q.kind, d.range, POS[(d.gpos as usize).min(6)].1);
                                    self.d_drone(&n, now);
                                }
                            }
                        }
                    }
                    if retro_btn(ui, "HEAR IT AS AN ARPEGGIO", false).tip("Hear it as an arpeggio  (A)").clicked() {
                        let n = q.notes.clone();
                        self.d_play(&n, "arp", 0.3, now);
                    }
                });
                if retro_btn(ui, "STOP", false).tip("Stop  (S)").clicked() {
                    self.d_stop(0.8);
                }
            }
            if ringing {
                label(ui, "RINGING", 0.0);
            }
        });
        if let Some((t, ok)) = self.esp.d_result.clone() {
            ui.add_space(4.0);
            say(ui, &t, 2.0, if ok { dr::good() } else { dr::bad() });
        }
        ui.add_space(8.0);
        // the pad
        let dq = self.esp.dq.clone();
        let stage_inv = dq.as_ref().is_some_and(|q| q.stage_inv);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (k, &id) in pool.iter().enumerate() {
                let h = &HARM[id];
                let degs: Vec<String> = dr_tones(h).iter().map(|i| dr_deg(*i, h.iv)).collect();
                let big = if k < 9 { format!("{}  {}", k + 1, h.name) } else { h.name.to_string() };
                let sym = if h.sym.is_empty() { "maj" } else { h.sym };
                let small = format!("{} \u{00b7} {}", sym, degs.join(" "));
                let st = match &dq {
                    Some(q) if q.answered => {
                        if id == q.id {
                            PadState::Right
                        } else if q.picked == Some(id) {
                            PadState::Wrong
                        } else {
                            PadState::Dim
                        }
                    }
                    Some(q) if q.stage_inv => {
                        if q.picked == Some(id) {
                            PadState::Picked
                        } else {
                            PadState::Dim
                        }
                    }
                    _ => PadState::Plain,
                };
                let on = dq.as_ref().is_some_and(|q| !q.answered);
                if dr::pad_btn(ui, &big, &small, st, 168.0, on).clicked() {
                    self.d_answer(id, now);
                }
            }
        });
        // the inversion pad
        if let Some(q) = &dq {
            if stage_inv || (q.answered && d.inv) {
                ui.add_space(8.0);
                let picked = q.picked.unwrap_or(q.id);
                let n = dr_inv_count(&HARM[picked]).max(if q.answered { dr_inv_count(&HARM[q.id]) } else { 0 });
                let count = n.clamp(3, 4);
                let t = dr_tones(&HARM[picked]);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for k in 0..count {
                        let small = if k == 0 {
                            "root in the bass".to_string()
                        } else {
                            let tone = match t.get(k) {
                                Some(i) if *i < 12 => dr_deg(*i, HARM[picked].iv),
                                _ => ["R", "3", "5", "7"][k].to_string(),
                            };
                            format!("{} in the bass", tone)
                        };
                        let st = if q.answered {
                            if k == q.inv {
                                PadState::Right
                            } else if q.picked_inv == Some(k) {
                                PadState::Wrong
                            } else {
                                PadState::Dim
                            }
                        } else {
                            PadState::Plain
                        };
                        if dr::pad_btn(ui, &format!("{}  {}", k + 1, INV_NAMES[k]), &small, st, 168.0, !q.answered).clicked() {
                            self.d_finish(picked, k, now);
                        }
                    }
                });
            }
            if q.answered {
                ui.add_space(12.0);
                self.d_answer_views(ui, q, now);
            }
        }
        ui.add_space(14.0);
        self.d_progress(ui, now);
    }

    /// After an answer: the voicing on the staff, the guitar chord, the arpeggio, piano hands; each with PLAY.
    pub(crate) fn d_answer_views(&mut self, ui: &mut egui::Ui, q: &DQ, now: f64) {
        let d = self.es().drone.clone();
        let h = &HARM[q.id];
        let mut notes = q.notes.clone();
        notes.sort();
        let bass = notes[0];
        let name = chord_name(h, q.root, bass);
        let sn = |m: i32| StaffNote { sp: spell_in(q.root, m, h.iv), m, col: if (m - q.root).rem_euclid(12) == 0 { dr::root_col() } else { dr::note_col() } };
        let names = |ns: &[i32]| ns.iter().map(|m| format!("{} {}", spell_in(q.root, *m, h.iv).name(), dr_lab_of(q.root, *m, h.iv))).collect::<Vec<_>>().join("   ");
        let inv_txt = if d.inv { format!(", {}", INV_NAMES[q.inv].to_lowercase()) } else { String::new() };
        let pos = POS[(d.gpos as usize).min(6)];
        if d.views[0] {
            mini_header(ui, "THE VOICING YOU HEARD");
            dr::grand_staff(ui, &[notes.iter().map(|m| sn(*m)).collect()], std::slice::from_ref(&name), 60.0, "");
            let kind = ["Close voicing", "Spread voicing", "Close voicing", "Guitar shape"][(q.kind as usize).min(3)];
            say(ui, &format!("{}{}. Low to high: {}", kind, inv_txt, names(&notes)), 1.5, pal().ink2);
            if retro_btn(ui, "PLAY", false).clicked() {
                self.d_play(&notes, "chord", 0.4, now);
            }
            ui.add_space(10.0);
        }
        if d.views[1] {
            mini_header(ui, "GUITAR CHORD");
            let (frets, how) = if let Some(f) = q.frets {
                let none_at = if !q.in_pos && pos.1 >= 0 {
                    format!(" (none at {})", if pos.1 == 0 { "open position".to_string() } else { format!("the {}", pos.0.to_lowercase()) })
                } else {
                    String::new()
                };
                (Some(f), format!("The shape you heard{}", none_at))
            } else if let Some((f, shift, ip)) = guitar_exact(&notes, pos.1) {
                let mut how = match shift {
                    0 => "The exact notes you heard".to_string(),
                    s if s > 0 => "The voicing you heard, an octave higher".to_string(),
                    _ => "The voicing you heard, an octave lower".to_string(),
                };
                if !ip && pos.1 >= 0 {
                    how.push_str(&format!(" (it doesn't fit at {})", if pos.1 == 0 { "open position".to_string() } else { format!("the {}", pos.0.to_lowercase()) }));
                }
                (Some(f), how)
            } else {
                let b = dr_tones(h).iter().position(|t| (q.root + t - bass).rem_euclid(12) == 0).unwrap_or(0);
                match guitar_shape(h, q.root, b, pos.1) {
                    Some((f, ip)) => {
                        let mut how = "That voicing doesn't fit one hand on guitar, so here is the nearest shape with the same bass note".to_string();
                        if !ip && pos.1 >= 0 {
                            how.push_str(&format!(" (none at {})", if pos.1 == 0 { "open position".to_string() } else { format!("the {}", pos.0.to_lowercase()) }));
                        }
                        (Some(f), how)
                    }
                    None => (None, String::new()),
                }
            };
            match frets {
                Some(f) => {
                    let txt: Vec<String> = f.iter().map(|x| if *x < 0 { "x".to_string() } else { x.to_string() }).collect();
                    say(ui, &format!("{}. Low E to high E: {}", how, txt.join(" ")), 1.5, pal().ink2);
                    let root = q.root;
                    let iv = h.iv;
                    dr::chord_box(ui, &f, &|m| {
                        let col = if (m - root).rem_euclid(12) == 0 { dr::root_col() } else { Color32::from_gray(245) };
                        (dr_lab_of(root, m, iv), col)
                    });
                    let lo = midi_of_frets(&f).first().copied().unwrap_or(bass);
                    say(ui, &chord_name(h, q.root, lo), 1.5, pal().ink);
                    if retro_btn(ui, "PLAY", false).clicked() {
                        self.d_play(&midi_of_frets(&f), "strum", 0.4, now);
                    }
                }
                None => say(ui, "No easy guitar shape for this one.", 1.5, pal().dim),
            }
            ui.add_space(10.0);
        }
        if d.views[2] {
            mini_header(ui, "ARPEGGIO");
            let mut seq = notes.clone();
            seq.extend(notes.iter().rev().skip(1));
            let cols: Vec<Vec<StaffNote>> = seq.iter().map(|m| vec![sn(*m)]).collect();
            let labels: Vec<String> = seq.iter().map(|m| dr_lab_of(q.root, *m, h.iv)).collect();
            dr::grand_staff(ui, &cols, &labels, if seq.len() > 6 { 30.0 } else { 40.0 }, "");
            say(ui, &format!("The voicing you heard, up and back down: {}", names(&notes)), 1.5, pal().ink2);
            if retro_btn(ui, "PLAY", false).clicked() {
                self.d_play(&notes, "arp", 0.4, now);
            }
            ui.add_space(10.0);
        }
        if d.views[3] {
            mini_header(ui, "PIANO");
            let (lh, rh) = hands(&notes);
            let cols = vec![notes.iter().map(|m| sn(*m)).collect::<Vec<_>>()];
            dr::grand_staff(ui, &cols, &[name], 60.0, "");
            say(ui, &format!("Left hand: {}", names(&lh)), 1.5, pal().ink2);
            say(ui, &format!("Right hand: {}", names(&rh)), 1.5, pal().ink2);
            if retro_btn(ui, "PLAY", false).clicked() {
                self.d_play(&notes, "chord", 0.4, now);
            }
        }
    }

    pub(crate) fn d_progress(&mut self, ui: &mut egui::Ui, _now: f64) {
        section_header(ui, "PROGRESS");
        let d = self.es().drone.clone();
        let l20 = if d.last20.is_empty() { "-".to_string() } else { format!("{}%", (d.last20.iter().filter(|x| **x == 1).count() as f32 / d.last20.len() as f32 * 100.0).round()) };
        dr::tiles(ui, &[("LAST 20", l20), ("CORRECT", format!("{} / {}", d.correct, d.total)), ("STREAK", d.streak.to_string()), ("BEST STREAK", d.best.to_string())]);
        dots(ui, &d.last20);
        let mut rows: Vec<(f32, String)> = harm_real()
            .iter()
            .filter_map(|h| {
                let (hits, t, r) = d.per.get(h.id)?;
                if *t == 0 {
                    return None;
                }
                let rate = if r.is_empty() { *hits as f32 / *t as f32 } else { r.iter().map(|x| *x as f32).sum::<f32>() / r.len() as f32 };
                Some((rate, format!("{}: {}% ({}/{})", h.name, (rate * 100.0).round(), hits, t)))
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        if rows.is_empty() {
            say(ui, "Answer a few to see which harmonies you know best.", 1.5, pal().dim);
        } else {
            mini_header(ui, "EACH HARMONY, WEAKEST FIRST");
            ui.horizontal_wrapped(|ui| {
                for (rate, r) in rows {
                    let (rr, _) = ui.allocate_exact_size(Vec2::new((crate::text_w(&r, 1.6) + 16.0).max(150.0), 20.0), Sense::hover());
                    ptext(ui.painter(), Pos2::new(rr.min.x + 4.0, rr.center().y), Align::Min, &r, 1.6, if rate < 0.6 { dr::bad() } else { pal().ink2 });
                }
            });
        }
    }
}
