//! The focus timer: its pill in the practice window's title strip, its panel, the timer running (work and rest,
//! blocks, +5 and skip) and the chime's volume. Declared in tools.rs and shares its helpers.

use super::*;

impl App {
    /// What the timer does around the blocks: the minutes into the diary, a long rest, the music, the next block.
    pub(crate) fn timer_logic(&mut self, acts: &mut Vec<Action>) {
        let (prev, now) = (self.tm.last, self.pomo);
        if prev != now {
            let today = crate::store::today_str();
            match (prev, now) {
                // a focus block begins
                (0 | 3, 1) => {
                    self.tm.total = self.pomo_focus as u64 * 60;
                    self.tm.base = self.store.secs_on(&today);
                    if prev == 3 && self.tm.paused_by_us && self.paused && self.cur.is_some() && !self.stopped {
                        acts.push(Action::PauseBtn);
                    }
                    self.tm.paused_by_us = false;
                }
                // a focus block done (the timer ran out, not STOP)
                (1, 2) | (1, 0) if self.pomo_flash.is_some() => {
                    if self.tm.log_diary {
                        // what the diary didn't already count while you played along
                        let logged = self.store.secs_on(&today).saturating_sub(self.tm.base);
                        let add = (self.tm.total as u32).saturating_sub(logged);
                        if add >= 60 {
                            let label = self.practice_label();
                            *self.store.day_mut(&today).secs.entry(label).or_insert(0) += add;
                            self.store_dirty = true;
                        }
                    }
                    if self.tm.was_playing && self.paused {
                        if !self.tm.rest_pause {
                            acts.push(Action::PauseBtn);
                        } else if now == 2 {
                            self.tm.paused_by_us = true;
                        }
                    }
                    if now == 2 {
                        let long = self.tm.long_every > 0 && self.pomo_n.is_multiple_of(self.tm.long_every);
                        let mins = if long { self.tm.long_mins } else { self.pomo_break } as u64;
                        if long {
                            self.pomo_end = Some(Instant::now() + Duration::from_secs(mins * 60));
                            self.set_note(&format!("LONG BREAK: {} MIN. GET UP AND MOVE AROUND", mins));
                        }
                        self.tm.total = mins * 60;
                    }
                }
                (2, 3) if self.tm.auto_next => acts.push(Action::Pomo),
                // carried over from last time
                (0, 4) => {
                    self.tm.total = if self.pomo_was == 1 { self.pomo_focus } else { self.pomo_break } as u64 * 60;
                    self.tm.base = self.store.secs_on(&today);
                }
                _ => {}
            }
            self.tm.last = now;
        }
        self.tm.was_playing = self.cur.is_some() && !self.stopped && !self.paused;
    }

    /// Seconds left in this part of the timer.
    pub(crate) fn pomo_secs_left(&self) -> u64 {
        match self.pomo {
            1 | 2 => self.pomo_end.map_or(0, |e| e.saturating_duration_since(Instant::now()).as_secs()),
            4 => self.pomo_left,
            _ => 0,
        }
    }

    /// Five more minutes on this block or rest.
    pub(crate) fn pomo_add5(&mut self) {
        match self.pomo {
            1 | 2 => {
                if let Some(e) = self.pomo_end.as_mut() {
                    *e += Duration::from_secs(300);
                }
            }
            4 => self.pomo_left += 300,
            _ => return,
        }
        self.tm.total += 300;
        self.dirty = true;
    }

    /// End this block (or rest) now.
    pub(crate) fn pomo_skip(&mut self) {
        let left = self.pomo_secs_left();
        match self.pomo {
            1 | 2 => {}
            4 => self.pomo = self.pomo_was.clamp(1, 2),
            _ => return,
        }
        self.tm.total = self.tm.total.saturating_sub(left);
        self.pomo_end = Some(Instant::now());
        self.dirty = true;
    }

    /// The timer as a small pill (for a title strip): the dot starts or pauses it, the words open the full timer.
    pub(crate) fn timer_pill(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        self.tm.timer_pill = Some((ui.ctx().cumulative_pass_nr(), r));
        self.draw_timer_pill(ui, r, acts);
    }

    pub(crate) fn draw_timer_pill(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        if matches!(self.pomo, 1..=3) {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        let id = ui.id().with("timer_pill");
        let split = r.min.x + r.height();
        let left = Rect::from_min_max(r.min, Pos2::new(split, r.max.y));
        let right = Rect::from_min_max(Pos2::new(split, r.min.y), r.max);
        let go_tip = match self.pomo {
            0 => "Start focus block",
            3 => "Next focus block",
            4 => "Resume",
            _ => "Pause timer",
        };
        let lr = ui.interact(left, id.with("go"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(go_tip);
        let rr = ui
            .interact(right, id.with("open"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip("Focus timer");
        let p = ui.painter().clone();
        pill_face(&p, r, self.timer_open, lr.hovered() || rr.hovered());
        let t = ui.input(|i| i.time);
        let dot = Rect::from_center_size(left.center() + Vec2::new(2.0, 0.0), Vec2::splat(r.height() * 0.42));
        match self.pomo {
            1 | 2 => {
                p.circle_filled(dot.center(), r.height() * 0.17, if self.pomo == 1 { pal().red } else { pal().ink2 });
            }
            3 => {
                if ((t * 2.5) as u32).is_multiple_of(2) {
                    p.circle_filled(dot.center(), r.height() * 0.17, pal().red);
                }
            }
            4 => crate::vicon::named(&p, dot, "pause", pal().dim),
            _ => crate::vicon::named(&p, dot, "play", if lr.hovered() { pal().ink } else { pal().ink2 }),
        }
        let left_s = self.pomo_secs_left();
        let clock = format!("{}:{:02}", left_s / 60, left_s % 60);
        let (main, tail) = match self.pomo {
            1 => (format!("FOCUS {}", clock), format!("{}/{}", self.pomo_n, self.pomo_cycles)),
            2 => (format!("BREAK {}", clock), String::new()),
            3 => ("BREAK OVER".to_string(), String::new()),
            4 => (format!("PAUSED {}", clock), format!("{}/{}", self.pomo_n, self.pomo_cycles)),
            _ => ("TIMER".to_string(), String::new()),
        };
        pill_words(&p, right, &main, &tail, if self.pomo == 4 { pal().dim } else { pal().ink });
        if lr.clicked() {
            acts.push(match self.pomo {
                0 | 3 => Action::Pomo,
                _ => Action::PomoHold,
            });
        }
        if rr.clicked() {
            if !self.timer_open {
                self.metro_open = false;
            }
            acts.push(Action::TimerPanel);
        }
    }

    /// The full focus timer: a ring counting down, the controls, and the settings.
    pub(crate) fn timer_box(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, blink: bool) {
        float_panel(ui, "FOCUS TIMER", |ui| {
            let w = 320.0;
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            let running = matches!(self.pomo, 1..=4);
            // title, settings while it runs, close
            ui.horizontal(|ui| {
                let (tr, _) = ui.allocate_exact_size(Vec2::new(160.0, bh()), Sense::hover());
                panel_title(ui.painter(), tr, "FOCUS TIMER");
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ibutton(ui, "close", "Close", false).clicked() {
                        acts.push(Action::TimerPanel);
                    }
                    if running && ibutton(ui, "gear", "Settings", self.tm.show_set).clicked() {
                        self.tm.show_set = !self.tm.show_set;
                    }
                });
            });
            // the ring: what is left of this part
            let left = self.pomo_secs_left();
            let total = match self.tm.total {
                0 => (if self.pomo == 2 || self.pomo_was == 2 && self.pomo == 4 { self.pomo_break } else { self.pomo_focus }) as u64 * 60,
                t => t,
            };
            let (frac, clock, phase) = match self.pomo {
                1 | 2 | 4 => {
                    let ph = match (self.pomo, self.pomo_was) {
                        (1, _) | (4, 1) => "FOCUS",
                        _ => "BREAK",
                    };
                    let ph = if self.pomo == 4 { format!("{} - PAUSED", ph) } else { ph.to_string() };
                    ((left as f32 / total.max(1) as f32).clamp(0.0, 1.0), format!("{}:{:02}", left / 60, left % 60), ph)
                }
                3 => (0.0, "0:00".to_string(), "BREAK OVER".to_string()),
                _ => (1.0, format!("{}:00", self.pomo_focus), "READY".to_string()),
            };
            let (rr, _) = ui.allocate_exact_size(Vec2::new(w, 150.0), Sense::hover());
            let c = rr.center();
            let rad = 62.0;
            let p = ui.painter();
            p.circle_stroke(c, rad, egui::Stroke::new(7.0_f32, pal().groove));
            let col = match self.pomo {
                1 => pal().red,
                4 => pal().dim,
                _ => pal().ink2,
            };
            if frac > 0.0 {
                let n = (72.0 * frac).ceil().max(2.0) as usize;
                let pts: Vec<Pos2> = (0..=n)
                    .map(|i| {
                        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * i as f32 / n as f32;
                        c + Vec2::new(a.cos(), a.sin()) * rad
                    })
                    .collect();
                p.add(egui::Shape::line(pts, egui::Stroke::new(7.0_f32, col)));
            }
            let ink = if self.pomo == 3 && blink { pal().red } else { pal().ink };
            ptext(p, c + Vec2::new(0.0, -26.0), Align::Center, &phase, 1.0, pal().ink2);
            ptext(p, c, Align::Center, &clock, 3.0, ink);
            let blocks = match self.pomo {
                0 => format!("{} BLOCKS", self.pomo_cycles),
                3 => format!("NEXT: {} OF {}", self.pomo_n + 1, self.pomo_cycles),
                _ => format!("BLOCK {} OF {}", self.pomo_n, self.pomo_cycles),
            };
            ptext(p, c + Vec2::new(0.0, 26.0), Align::Center, &blocks, 1.0, pal().ink2);
            // the controls, in the middle
            ui.horizontal(|ui| {
                match self.pomo {
                    0 => {
                        ui.add_space((w - 120.0) / 2.0);
                        if icon_pill(ui, "play", "START", 120.0, false).tip("Start focus block").clicked() {
                            acts.push(Action::Pomo);
                        }
                    }
                    3 => {
                        ui.add_space((w - 150.0 - 8.0 - bh()) / 2.0);
                        if icon_pill(ui, "play", "NEXT FOCUS", 150.0, blink).tip("Next focus block").clicked() {
                            acts.push(Action::Pomo);
                        }
                        if ibutton(ui, "stop", "Stop timer", false).clicked() {
                            acts.push(Action::Pomo);
                            acts.push(Action::Pomo);
                        }
                    }
                    _ => {
                        ui.add_space((w - 4.0 * bh() - 3.0 * 14.0) / 2.0);
                        ui.spacing_mut().item_spacing.x = 14.0;
                        let held = self.pomo == 4;
                        let (ic, tip) = if held { ("play", "Resume") } else { ("pause", "Pause timer") };
                        if ibutton(ui, ic, tip, held).clicked() {
                            acts.push(Action::PomoHold);
                        }
                        if ibutton(ui, "plus5", "Add 5 minutes", false).clicked() {
                            self.pomo_add5();
                        }
                        let skip = if self.pomo == 2 || held && self.pomo_was == 2 { "Skip break" } else { "End block" };
                        if ibutton(ui, "skip", skip, false).clicked() {
                            self.pomo_skip();
                        }
                        if ibutton(ui, "stop", "Stop and reset", false).clicked() {
                            acts.push(Action::Pomo);
                        }
                    }
                }
            });
            if running && !self.tm.show_set {
                return;
            }
            ui.add_space(4.0);
            // presets, then your own lengths
            ui.horizontal(|ui| {
                label(ui, "PRESET", 70.0);
                for (f, r) in [(25u32, 5u32), (50, 10)] {
                    let on = self.pomo_focus == f && self.pomo_break == r;
                    if retro_btn_w(ui, &format!("{} / {}", f, r), 76.0, on)
                        .tip(format!("{} min focus, {} min break", f, r))
                        .clicked()
                    {
                        acts.push(Action::SetKnob(Knob::Focus, f.to_string()));
                        acts.push(Action::SetKnob(Knob::Rest, r.to_string()));
                    }
                }
            });
            ui.horizontal(|ui| {
                label(ui, "FOCUS", 70.0);
                let s = self.pomo_focus.to_string();
                self.num_step(ui, acts, F_FOCUS, 44.0, Knob::Focus, s, "Focus length (minutes)");
                label(ui, "MIN", 30.0);
            });
            ui.horizontal(|ui| {
                label(ui, "BREAK", 70.0);
                let s = self.pomo_break.to_string();
                self.num_step(ui, acts, F_REST, 44.0, Knob::Rest, s, "Break length (minutes)");
                label(ui, "MIN", 30.0);
            });
            ui.horizontal(|ui| {
                label(ui, "BLOCKS", 70.0);
                let s = self.pomo_cycles.to_string();
                self.num_step(ui, acts, F_BLOCKS, 44.0, Knob::Blocks, s, "Number of blocks");
            });
            ui.horizontal(|ui| {
                label(ui, "LONG BREAK", 70.0);
                let v = self.tm.long_every;
                let shown = if v == 0 { "OFF".to_string() } else { v.to_string() };
                if let Some(n) = self.step_u32(ui, F_LONG_EVERY, v, 0, 16, 44.0, shown, "Long break every N blocks (0 = off)") {
                    self.tm.long_every = n;
                    self.dirty = true;
                }
                if self.tm.long_every > 0 {
                    let v = self.tm.long_mins;
                    if let Some(n) = self.step_u32(ui, F_LONG_MINS, v, 1, 90, 40.0, v.to_string(), "Long break length (minutes)") {
                        self.tm.long_mins = n;
                        self.dirty = true;
                    }
                    label(ui, "MIN", 30.0);
                }
            });
            ui.add_space(2.0);
            if check_box(ui, "SOUND", self.pomo_sound)
                .tip("Chime when a block ends")
                .clicked()
            {
                acts.push(Action::Opt(Opt::PomoSound));
            }
            self.chime_slider(ui);
            let flags: [(&str, &str, u8); 3] = [
                ("AUTO-START NEXT BLOCK", "Start the next block when a break ends", 0),
                ("PAUSE MUSIC DURING BREAKS", "Music resumes with the next block", 1),
                ("ADD FOCUS TIME TO THE DIARY", "Count finished blocks as practice (no double counting)", 2),
            ];
            for (name, tip, k) in flags {
                let on = [self.tm.auto_next, self.tm.rest_pause, self.tm.log_diary][k as usize];
                if check_box(ui, name, on).tip(tip).clicked() {
                    match k {
                        0 => self.tm.auto_next = !on,
                        1 => self.tm.rest_pause = !on,
                        _ => self.tm.log_diary = !on,
                    }
                    self.dirty = true;
                }
            }
        });
    }

    /// The chime's volume (the focus timer's and My Plan's), apart from the music's: CHIME, a line to click or drag
    /// along, how loud in per cent, and HEAR to try it.
    pub(crate) fn chime_slider(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            crate::views::label(ui, "CHIME", 64.0);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(150.0, bh()), Sense::click_and_drag());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Chime volume");
            let line = Rect::from_min_max(Pos2::new(r.min.x + 4.0, r.center().y - 2.0), Pos2::new(r.max.x - 4.0, r.center().y + 2.0));
            if resp.clicked() || resp.dragged() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    self.chime_vol = ((pp.x - line.min.x) / line.width()).clamp(0.0, 1.0);
                    self.dirty = true;
                }
            }
            // (let go after a drag: hear how loud it is now)
            if resp.drag_stopped() {
                self.player.send(crate::player::Cmd::Chime(self.chime_vol));
            }
            let p = ui.painter();
            p.rect_filled(line, 2.0, pal().ink.gamma_multiply(0.18));
            p.rect_filled(Rect::from_min_size(line.min, Vec2::new(line.width() * self.chime_vol, line.height())), 2.0, pal().ink);
            p.circle_filled(Pos2::new(line.min.x + line.width() * self.chime_vol, line.center().y), 6.0, pal().ink);
            label(ui, &format!("{}%", (self.chime_vol * 100.0).round() as u32), 44.0);
            if retro_btn(ui, "HEAR", false).tip("Preview chime").clicked() {
                self.player.send(crate::player::Cmd::Chime(self.chime_vol));
            }
        });
    }
}
