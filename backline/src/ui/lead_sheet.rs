//! CHART: the lead sheet page (`chart_ui`): its tools and lock, the sheet itself, the grid of bars and the band
//! bar at its foot. Declared in tools.rs and shares its helpers.

use super::*;

impl App {
    /// Puts `chart` up on the Chart page as the one to practice (`title` its name), nothing picked in it, written in
    /// the key of the instrument you play.
    pub(crate) fn set_prac_chart(&mut self, title: String, chart: String) {
        self.prac_chart = Some((title, chart));
        self.chart_sel = None;
        self.chart_tr = crate::instrument::cur().chart();
    }

    // ---------------------------------------------------------- LEAD SHEET
    /// The lead sheet: a header (name, key, transpose, edit), the chart, and the band as one bar at the foot.
    pub(crate) fn chart_ui(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        crate::tour::mark("SHEET", ui.clip_rect());
        // follow the player (the default), or keep what is on show; a stopped song keeps its sheet up
        let playing = self.cur_track();
        let ti = self.chart_tune();
        let playing_title = playing.as_ref().map(|t| t.title.clone());
        // what is on show: a saved tune, or whatever is playing (looked up on its own)
        let (name, key, bpm, info, text, live) = match (ti, playing_title) {
            // a practice progression from CHORDS (its pill above says what it is: no line under the title)
            _ if self.prac_chart.is_some() => {
                let (title, chart) = self.prac_chart.clone().unwrap_or_default();
                (title, String::new(), 0, String::new(), chart, false)
            }
            (Some(i), _) => {
                let t = &self.store.tunes[i];
                // its writer and year looked up (once a session) like on its own page
                if t.written_by.is_empty() || t.year.is_empty() || t.looked.is_empty() {
                    acts.push(Action::TuneDetails(i));
                }
                (t.name.clone(), t.key.clone(), t.bpm, t.credit_line(), t.chart.clone(), false)
            }
            (None, Some(title)) => {
                let q = chart::clean_title(&title);
                if self.live_q != q && !self.chart_busy {
                    acts.push(Action::LiveChart(q.clone(), None));
                }
                let (txt, key, comp) = if self.live_q == q { self.live.clone().unwrap_or_default() } else { Default::default() };
                let info = if comp.is_empty() { String::new() } else { format!("written by {}", comp) };
                (q, key, 0, info, txt, true)
            }
            (None, None) => {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| self.sheet_lock(ui, None));
                });
                ui.add_space(8.0);
                para(ui, "Play a song or open a tune to see its changes.", pal().ink2);
                para(ui, "Or paste an iReal Pro link to import a chart.", pal().ink2);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 90.0).max(80.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
                    let _ = field(ui, &mut self.ed, F_IREAL, &mut self.ireal_in, rect, "irealb://...", false);
                    if retro_btn_w(ui, "IMPORT", 80.0, false).clicked() {
                        acts.push(Action::ImportIreal(None));
                    }
                });
                return;
            }
        };
        // a tune with no chart yet is looked up once on its own
        if let (Some(i), true) = (ti, text.trim().is_empty()) {
            if !self.chart_tried.contains(&name) && !self.chart_busy {
                self.chart_tried.insert(name.clone());
                acts.push(Action::FindChart(i, None));
            }
        }
        let busy = self.chart_busy;
        let chart = self.chart_for(&text);
        let has = !chart.bars.is_empty();

        // ---- the header: the name on a line of its own (the page's title); under it the key, transpose and
        // numerals on the left, look again / edit and follow / lock on the right
        ui.add_space(4.0);
        {
            let (nr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), bh() + 8.0), Sense::hover());
            crate::winamp_ui::as_title(|| {
                crate::ui_text(
                    ui.painter(),
                    Pos2::new(nr.min.x + 2.0, nr.center().y),
                    Align::Min,
                    &name,
                    3.0,
                    nr.width() - 4.0,
                    pal().ink,
                )
            });
        }
        let pid = playing.as_ref().map(|t| t.id);
        let mut tools_below = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if retro_btn_w(ui, "-", 28.0, false).tip("Down a half step").clicked() {
                self.chart_tr = (self.chart_tr - 1).rem_euclid(12);
            }
            // the key chip: every key, and the horn transpositions
            let tonic = chart::tonic(&key, &chart);
            let names = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
            let inst = crate::instrument::cur();
            let chip = match tonic {
                Some(t) => format!("KEY {}", names[(t + self.chart_tr).rem_euclid(12) as usize]),
                None if self.chart_tr == 0 => "CONCERT".to_string(),
                // (your horn's part)
                None if self.chart_tr == inst.chart() => format!("{} PART", inst.key),
                None => format!("+{}", self.chart_tr),
            };
            // (as wide as its widest key, so changing key moves nothing beside it)
            let faces = ["CONCERT", "KEY Db", "KEY Eb", "KEY Gb", "KEY Ab", "KEY Bb", "+10", "+11", "Bb PART", "Eb PART"];
            let kr = retro_btn_fit(ui, &chip, &faces, self.chart_tr != 0).tip("Key · Click for any key or horn part");
            let mut keys: Vec<(String, i32)> =
                vec![("CONCERT (C)".into(), 0), ("Bb HORNS".into(), 2), ("Eb HORNS".into(), 9), ("F HORN".into(), 7)];
            let t0 = tonic.unwrap_or(0);
            for (n, nm) in names.iter().enumerate() {
                keys.push((format!("IN KEY OF {}", nm), (n as i32 - t0).rem_euclid(12)));
            }
            let cur = keys.iter().position(|k| k.1 == self.chart_tr).unwrap_or(0);
            let mut pick = None;
            popup(ui, "sheet_key", &kr, 220.0, false, |ui| {
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (i, k) in keys.iter().enumerate() {
                        let mark = if i == cur { "> " } else { "   " };
                        if crate::menu_item(ui, &format!("{}{}", mark, k.0)) {
                            pick = Some(k.1);
                        }
                    }
                });
                pick.is_some()
            });
            if let Some(t) = pick {
                self.chart_tr = t;
            }
            if retro_btn_w(ui, "+", 28.0, false).tip("Up a half step").clicked() {
                self.chart_tr = (self.chart_tr + 1).rem_euclid(12);
            }
            ui.add_space(6.0);
            if retro_btn(ui, "I-IV-V", self.chart_rn)
                .tip("Roman numerals")
                .clicked()
            {
                acts.push(Action::ToggleNumerals);
            }
            // (Follow / Lock and the tools on the right; a row too narrow for them too, they go on a row of their own)
            let save_w = if ti.is_none() && self.prac_chart.is_none() && has { text_w("SAVE TO TUNES", 2.0) + 24.0 } else { 0.0 };
            let need = text_w("FOLLOWING", 1.6) + 34.0 + 2.0 * (bh() + 8.0) + save_w;
            if ui.available_width() >= need + 8.0 {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| self.sheet_tools(ui, acts, ti, busy, has, pid));
            } else {
                tools_below = true;
            }
        });
        if tools_below {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| self.sheet_tools(ui, acts, ti, busy, has, pid));
            });
        }
        let mut sub = String::new();
        if !key.is_empty() {
            sub.push_str(&format!("Key {}    ", key));
        }
        if bpm > 0 {
            sub.push_str(&format!("{} BPM    ", bpm));
        }
        if let Some(first) = info.lines().next() {
            sub.push_str(first);
        }
        if !sub.trim().is_empty() {
            dim_line(ui, sub.trim(), 1.0, pal().ink2);
        }
        if has && self.band_on && self.band_chart != text {
            self.band_stop();
        }

        // ---- the body above, the band at the foot
        let mut rest = ui.available_rect_before_wrap();
        // (never past the window's foot, whatever room the layout claims)
        if !rest.max.y.is_finite() || rest.max.y > ui.clip_rect().max.y {
            rest.max.y = ui.clip_rect().max.y.max(rest.min.y);
        }
        let fkey = egui::Id::new("sheet_foot_h");
        let foot_h = if has { ui.ctx().data(|d| d.get_temp::<f32>(fkey)).unwrap_or(bh() + 14.0) } else { 0.0 };
        let body = Rect::from_min_max(rest.min, Pos2::new(rest.max.x, (rest.max.y - foot_h).max(rest.min.y)));
        let clip = ui.clip_rect();
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(clip));
            self.sheet_body(ui, acts, &chart, &name, &key, &text, ti, live, busy);
        });
        if has {
            let foot = Rect::from_min_max(Pos2::new(rest.min.x, rest.max.y - foot_h), rest.max);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(foot), |ui| {
                ui.set_clip_rect(foot.intersect(clip));
                let h = self.band_bar(ui, acts);
                if (h - foot_h).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(fkey, h));
                    ui.ctx().request_repaint();
                }
            });
        }
    }

    /// The lead sheet's tools on the right of its header: Follow / Lock, edit, look again, save.
    pub(crate) fn sheet_tools(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, ti: Option<usize>, busy: bool, has: bool, pid: Option<i64>) {
        self.sheet_lock(ui, pid);
        if let Some(i) = ti {
            let tip = if self.chart_edit { "Done editing" } else { "Edit chart" };
            if ibutton(ui, "pencil", tip, self.chart_edit).clicked() {
                self.chart_edit = !self.chart_edit;
                self.ed.id = 0;
            }
            if ibutton(ui, "refresh", if busy { "Searching..." } else { "Search again" }, busy).clicked() {
                acts.push(Action::FindChart(i, None));
            }
        } else if self.prac_chart.is_some() {
            if ibutton(ui, "close", "Close", false).clicked() {
                self.prac_chart = None;
            }
        } else {
            if ibutton(ui, "refresh", if busy { "Searching..." } else { "Search again" }, busy).clicked() {
                self.live_q.clear();
            }
            if has
                && retro_btn(ui, "SAVE TO TUNES", false)
                    .tip("Save the chart as an editable tune")
                    .clicked()
            {
                acts.push(Action::SaveLive);
            }
        }
    }

    /// Follow the player (the default) or keep this lead sheet: a lock that lights when it keeps it.
    pub(crate) fn sheet_lock(&mut self, ui: &mut egui::Ui, playing: Option<i64>) {
        let tip = if self.chart_lock {
            "Locked to this chart · Click to follow the player"
        } else {
            "Following the player · Click to lock this chart"
        };
        // an open or shut padlock and its word: clear at a glance which it is
        let (icon, word) = if self.chart_lock { ("lock", "LOCKED") } else { ("unlock", "FOLLOWING") };
        // (as wide as the longer word either way, so switching moves nothing beside it)
        let w = text_w("FOLLOWING", 1.6).max(text_w("LOCKED", 1.6)) + 34.0;
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter();
        let col = if self.chart_lock { pal().bar_txt } else { pal().ink2 };
        p.rect_filled(r, crate::corner(), if self.chart_lock { pal().display } else { pal().panel.lerp_to_gamma(pal().display, 0.35) });
        p.rect_stroke(
            r,
            r.height() / 2.0,
            egui::Stroke::new(1.0_f32, if self.chart_lock { pal().bar_txt } else { pal().panel_hover }),
        );
        crate::vicon::named(
            p,
            Rect::from_center_size(Pos2::new(r.min.x + 14.0, r.center().y), Vec2::splat(r.height() * 0.5)),
            icon,
            col,
        );
        crate::winamp_ui::as_title(|| {
            crate::ui_text(p, Pos2::new(r.min.x + 26.0, r.center().y), Align::Min, word, 1.6, w - 28.0, col)
        });
        if resp.tip(tip).clicked() {
            if self.chart_lock {
                self.chart_lock = false;
                if let Some(id) = playing {
                    self.chart_follow(id);
                }
            } else {
                self.chart_lock = true;
            }
            self.dirty = true;
        }
    }

    /// The middle of the lead sheet: the chord the band is on, then the chart (or its editor, or a search for it).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sheet_body(
        &mut self,
        ui: &mut egui::Ui,
        acts: &mut Vec<Action>,
        chart: &chart::Chart,
        name: &str,
        key: &str,
        text: &str,
        ti: Option<usize>,
        live: bool,
        busy: bool,
    ) {
        let has = !chart.bars.is_empty();
        // the chord the band is on, on a piano and a guitar box
        if has && self.band_on {
            let ch = crate::chart::parse_friendly(text);
            self.instrument_view(ui, &ch);
        }
        ui.add_space(2.0);

        if self.chart_edit && ti.is_some() {
            let ti = ti.unwrap_or(0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                para(ui, "Type the changes with | between bars. Marks: *A section, T44 time, { } repeat, [1 [2 endings, % repeat bar, @coda @segno @fine @dc.", pal().ink2);
                para(ui, "T44 *A { Dm7 G7 | Cmaj7 } | *B | Em7b5 A7 | Dm7 G7 |", pal().ink);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
                let o = field(ui, &mut self.ed, F_CHART, &mut self.store.tunes[ti].chart, rect, "T44 *A | Dm7 G7 | Cmaj7 |", true);
                self.store_dirty |= o.changed;
                // a plain chord list pasted from a website (no bar lines, notes in between) made into a chart
                ui.horizontal_wrapped(|ui| {
                    if retro_btn(ui, "TIDY PASTED CHORDS", false)
                        .tip("Turn a pasted chord list into bars and sections")
                        .clicked()
                    {
                        let tidy = crate::chart::from_loose(&self.store.tunes[ti].chart);
                        if tidy.trim() != "T44" {
                            self.store.tunes[ti].chart = tidy;
                            self.store_dirty = true;
                        }
                    }
                    label(ui, "EACH CHORD BECOMES ONE BAR", 260.0);
                });
                ui.add_space(8.0);
                para(ui, "Or paste an iReal Pro link to fill in the changes, key, tempo and composer.", pal().ink2);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 90.0).max(80.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
                    let _ = field(ui, &mut self.ed, F_IREAL, &mut self.ireal_in, rect, "irealb://...", false);
                    if retro_btn_w(ui, "IMPORT", 80.0, false).clicked() {
                        acts.push(Action::ImportIreal(Some(ti)));
                    }
                });
                if retro_btn_w(ui, "DONE", 80.0, true).clicked() {
                    self.chart_edit = false;
                    self.ed.id = 0;
                }
            });
            return;
        }

        if !has {
            ui.add_space(6.0);
            if busy {
                para(ui, "Searching for the changes...", pal().ink2);
            } else {
                para(ui, "No chart found (the list covers jazz standards). Try another title or a line of the lyrics.", pal().ink2);
            }
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 90.0).max(80.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
                let o = field(ui, &mut self.ed, F_CHART_Q, &mut self.chart_q, rect, "Other title or lyrics of the song", false);
                if (o.enter || retro_btn_w(ui, "FIND", 80.0, false).clicked()) && !self.chart_q.trim().is_empty() {
                    let q = self.chart_q.trim().to_string();
                    acts.push(match ti {
                        Some(i) => Action::FindChart(i, Some(q)),
                        None => Action::LiveChart(name.to_string(), Some(q)),
                    });
                }
            });
            if !self.chart_sugg.is_empty() {
                dim_line(ui, "DID YOU MEAN:", 2.0, pal().ink2);
                for s in self.chart_sugg.clone() {
                    if retro_btn_w(ui, &s, (text_w(&s, 2.0) + 24.0).min(ui.available_width()), false).clicked() {
                        acts.push(match ti {
                            Some(i) => Action::FindChart(i, Some(s.clone())),
                            None => Action::LiveChart(name.to_string(), Some(s.clone())),
                        });
                    }
                }
            }
            para(ui, "Or use the pencil to type the changes or paste an iReal Pro link.", pal().ink2);
            if live {
                para(ui, "To edit the chart, use SAVE TO TUNES first.", pal().dim);
            }
            return;
        }
        self.chart_grid(ui, chart, key, ti);
    }

    /// The band as one bar: play / stop, the loop, tempo, style, the mixer and the rest. Returns its height.
    pub(crate) fn band_bar(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) -> f32 {
        let top = ui.max_rect().min.y;
        let r = ui.max_rect();
        ui.painter().line_segment(
            [Pos2::new(r.min.x, top + 1.0), Pos2::new(r.max.x, top + 1.0)],
            egui::Stroke::new(1.0_f32, pal().groove),
        );
        ui.add_space(7.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let on = self.band_on;
            if icon_pill(ui, if on { "stop" } else { "play" }, if on { "STOP BAND" } else { "PLAY BAND" }, 130.0, on)
                .tip("Backing band: bass, chords and drums")
                .clicked()
            {
                acts.push(Action::Opt(Opt::Band));
            }
            if let Some((a, b)) = self.chart_sel {
                if retro_btn(ui, &format!("BARS {}-{}  X", a + 1, b + 1), true)
                    .tip("Clear loop")
                    .clicked()
                {
                    self.chart_sel = None;
                }
            }
            ui.add_space(4.0);
            label(ui, "BPM", 36.0);
            let s = self.knob_bpm().to_string();
            self.num_step(ui, acts, F_BAND_BPM, 46.0, Knob::Bpm, s, "Band tempo");
            // the style: a list that opens upward, inside the window
            let cur = self.band_style as usize % band::STYLES.len();
            let sr = retro_btn(ui, band::STYLES[cur], false).tip("Band style");
            let mut pick = None;
            popup(ui, "band_style", &sr, 200.0, true, |ui| {
                for (i, st) in band::STYLES.iter().enumerate() {
                    let mark = if i == cur { "> " } else { "   " };
                    if crate::menu_item(ui, &format!("{}{}", mark, st)) {
                        pick = Some(i);
                    }
                }
                pick.is_some()
            });
            if let Some(i) = pick {
                acts.push(Action::Opt(Opt::BandStyleSet(i as u8)));
            }
            // the mixer: each part on / off and how loud, and how many times through
            let mr = ibutton(ui, "sliders", "Mixer", false);
            popup(ui, "band_mix", &mr, 330.0, true, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                for (i, n) in ["BASS", "CHORDS", "DRUMS"].iter().enumerate() {
                    ui.horizontal(|ui| {
                        if retro_btn_w(ui, n, 84.0, self.band_parts[i]).tip("Part on/off").clicked() {
                            acts.push(Action::Opt(Opt::Part(i)));
                        }
                        ui.add_space(6.0);
                        if retro_btn_w(ui, "-", 28.0, false).tip("Softer").clicked() {
                            acts.push(Action::Opt(Opt::PartLevel(i, false)));
                        }
                        lcd_box(ui, &format!("{}%", (self.band_lv[i] * 100.0).round()), 60.0, pal().ink);
                        if retro_btn_w(ui, "+", 28.0, false).tip("Louder").clicked() {
                            acts.push(Action::Opt(Opt::PartLevel(i, true)));
                        }
                    });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    label(ui, "LOOPS", 84.0);
                    ui.add_space(6.0);
                    if retro_btn_w(ui, "-", 28.0, false).clicked() {
                        acts.push(Action::Opt(Opt::BandLoops(false)));
                    }
                    let loops = if self.band_loops == 0 { "ENDLESS".to_string() } else { format!("{}x", self.band_loops) };
                    lcd_box(ui, &loops, 84.0, pal().ink);
                    if retro_btn_w(ui, "+", 28.0, false).tip("Times through the chart").clicked() {
                        acts.push(Action::Opt(Opt::BandLoops(true)));
                    }
                });
                false
            });
            // the rest: keep the band as a file
            let xr = ibutton(ui, "more", "More", false);
            popup(ui, "band_more", &xr, 220.0, true, |ui| {
                let hit = retro_btn_w(ui, "EXPORT WAV", 190.0, false)
                    .tip("Save the band as WAV (count-in, LOOPS times, ending)")
                    .clicked();
                if hit {
                    acts.push(Action::Opt(Opt::BandExport));
                }
                hit
            });
        });
        ui.add_space(4.0);
        ui.min_rect().max.y - top
    }

    /// The bars of the chart: repeat signs, endings, coda marks, numerals and the band's position.
    pub(crate) fn chart_grid(&mut self, ui: &mut egui::Ui, chart: &chart::Chart, key: &str, ti: Option<usize>) {
        if self.chart_drag.is_some() && !ui.input(|i| i.pointer.primary_down()) {
            self.chart_drag = None;
        }
        // Esc with the mouse over the sheet lets go of the loop too
        if self.chart_sel.is_some() && ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.chart_sel = None;
        }
        if self.chart_sel.is_some_and(|(_, b)| b >= chart.bars.len()) {
            self.chart_sel = None;
        }
        let mut req: Option<(usize, String)> = None;
        let tr = self.chart_tr;
        let tonic = if self.chart_rn { chart::tonic(key, chart) } else { None };
        // which bar the band is on, and which beat
        let (now_bar, now_beat) = if self.band_on {
            ui.ctx().request_repaint();
            match self.band_where() {
                Some((k, beat)) => (self.band_order.get(k).copied(), beat as usize),
                None => (None, 0),
            }
        } else {
            (None, 0)
        };
        // bars inside a 1st / 2nd ending bracket
        let mut in_end = vec![false; chart.bars.len()];
        let mut open = false;
        for (i, b) in chart.bars.iter().enumerate() {
            if !b.ending.is_empty() {
                open = true;
            } else if i > 0 && (chart.bars[i - 1].end_rep || !b.label.is_empty() || b.start_rep) {
                open = false;
            }
            in_end[i] = open;
        }
        // dragging across bars picks them, so it must not scroll the sheet
        egui::ScrollArea::vertical().auto_shrink([false, false]).drag_to_scroll(false).show(ui, |ui| {
            // picking bars past the edge of the sheet: held near (or past) its top or bottom, it scrolls along, faster
            // the further out the pointer is
            if self.chart_drag.is_some() && ui.input(|i| i.pointer.primary_down()) {
                let view = ui.clip_rect();
                if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
                    let edge = 36.0;
                    let dy = if pp.y > view.max.y - edge {
                        -((pp.y - (view.max.y - edge)) * 0.35).clamp(2.0, 30.0)
                    } else if pp.y < view.min.y + edge {
                        ((view.min.y + edge - pp.y) * 0.35).clamp(2.0, 30.0)
                    } else {
                        0.0
                    };
                    if dy != 0.0 {
                        ui.scroll_with_delta(Vec2::new(0.0, dy));
                        ui.ctx().request_repaint();
                    }
                }
            }
            ui.add_space(4.0);
            let w = ui.available_width() - 6.0;
            let per: usize = if w >= 760.0 { 8 } else { 4 };
            let gap = 6.0;
            let cw = ((w - gap * (per as f32 - 1.0)) / per as f32).floor().max(40.0);
            // the bars grow to fill the sheet's height (up to twice their size), the chord names with them
            let base = if tonic.is_some() { 64.0 } else { 54.0 };
            let rows = chart.bars.len().div_ceil(per).max(1) as f32;
            let ch = ((ui.available_height() - 12.0) / rows - 8.0).within(base, base * 2.0).floor();
            let z = ch / base;
            for (ri, row) in chart.bars.chunks(per).enumerate() {
                let (rr, _) = ui.allocate_exact_size(Vec2::new(w, ch + 8.0), Sense::hover());
                if !ui.is_rect_visible(rr) {
                    continue;
                }
                for (ci, bar) in row.iter().enumerate() {
                    let idx = ri * per + ci;
                    let cell =
                        Rect::from_min_size(Pos2::new(rr.min.x + ci as f32 * (cw + gap), rr.min.y + 4.0), Vec2::new(cw, ch));
                    let p = ui.painter();
                    let now = now_bar == Some(idx);
                    let picked = self.chart_sel.is_some_and(|(a, b)| a <= idx && idx <= b);
                    inset(p, cell, if now { pal().sel } else { pal().display });
                    if picked {
                        p.rect_filled(cell.shrink(2.0), 2.0, pal().bar_txt.gamma_multiply(0.18));
                        outline(p, cell, 1.0, pal().bar_txt);
                    }
                    // drag across bars to loop just those (as in iReal Pro)
                    // one response for both: a click edits the bar, a drag picks bars
                    let drag = ui.interact(cell, ui.id().with(("bar", idx)), Sense::click_and_drag());
                    if drag.drag_started() {
                        self.chart_drag = Some(idx);
                    }
                    if let Some(start) = self.chart_drag {
                        // (over the bar, or past the sheet's edge with this the last bar shown that way)
                        let over = ui.input(|i| i.pointer.interact_pos()).is_some_and(|pos| {
                            let view = ui.clip_rect();
                            cell.contains(pos)
                                || (pos.y > view.max.y && cell.max.y > view.max.y - ch && cell.x_range().contains(pos.x))
                                || (pos.y < view.min.y && cell.min.y < view.min.y + ch && cell.x_range().contains(pos.x))
                        });
                        if over && ui.input(|i| i.pointer.primary_down()) {
                            let sel = (start.min(idx), start.max(idx));
                            if self.chart_sel != Some(sel) {
                                self.chart_sel = Some(sel);
                            }
                        }
                    }
                    // a double click anywhere on the sheet lets go of the loop
                    if drag.double_clicked() && self.chart_sel.is_some() {
                        self.chart_sel = None;
                    }
                    let looping = self.chart_sel.is_some();
                    if ti.is_none() && looping {
                        drag.context_menu(|ui| {
                            if crate::menu_item(ui, "Clear Loop") {
                                self.chart_sel = None;
                                ui.close_menu();
                            }
                        });
                    }
                    if ti.is_some() {
                        let rsp = drag.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                        if rsp.clicked() {
                            self.bar_edit = Some((idx, bar.chords.join(" ")));
                            self.ed.id = F_BAR;
                            self.ed.anchor = None;
                            self.ed.cur = bar.chords.join(" ").chars().count();
                        }
                        rsp.context_menu(|ui| {
                            if looping && crate::menu_item(ui, "Clear Loop") {
                                self.chart_sel = None;
                                ui.close_menu();
                            }
                            for (lab, op) in [
                                ("Duplicate bar", "ins"),
                                ("Delete this bar", "del"),
                                ("Start repeat  { ", "{"),
                                ("End repeat  } ", "}"),
                                ("1st ending", "[1"),
                                ("2nd ending", "[2"),
                                ("Section A", "*A"),
                                ("Section B", "*B"),
                                ("Section C", "*C"),
                                ("No section label", "*"),
                                ("Segno", "@segno"),
                                ("Coda", "@coda"),
                                ("To Coda", "@tocoda"),
                                ("Fine", "@fine"),
                                ("D.C. al Coda", "@dccoda"),
                                ("D.S. al Coda", "@dscoda"),
                                ("D.C. al Fine", "@dcfine"),
                            ] {
                                if crate::menu_item(ui, lab) {
                                    req = Some((idx, op.to_string()));
                                    ui.close_menu();
                                }
                            }
                            if crate::menu_item(ui, "Edit the Chords") {
                                req = Some((idx, "text".to_string()));
                                ui.close_menu();
                            }
                        });
                    }
                    // ending bracket
                    if in_end[idx] {
                        fill_rect(
                            p,
                            Rect::from_min_size(cell.min + Vec2::new(2.0, 2.0), Vec2::new(cell.width() - 4.0, 2.0)),
                            pal().ink,
                        );
                        if !bar.ending.is_empty() {
                            fill_rect(p, Rect::from_min_size(cell.min + Vec2::new(2.0, 2.0), Vec2::new(2.0, 16.0)), pal().ink);
                            ptext(p, cell.min + Vec2::new(8.0, 12.0), Align::Min, &bar.ending, 1.0, pal().ink);
                        }
                    }
                    // repeat signs
                    for (on, left) in [(bar.start_rep, true), (bar.end_rep, false)] {
                        if !on {
                            continue;
                        }
                        let x = if left { cell.min.x + 5.0 } else { cell.max.x - 8.0 };
                        fill_rect(p, Rect::from_min_size(Pos2::new(x, cell.min.y + 5.0), Vec2::new(3.0, ch - 10.0)), pal().ink);
                        let dx = if left { x + 6.0 } else { x - 5.0 };
                        for dy in [ch * 0.38, ch * 0.62] {
                            fill_rect(p, Rect::from_min_size(Pos2::new(dx, cell.min.y + dy), Vec2::splat(3.0)), pal().ink);
                        }
                    }
                    // a change of meter: the time signature, stacked the way it is printed
                    if !bar.time.is_empty() {
                        let (num, den) = chart::meter(&bar.time);
                        let x = cell.min.x + if bar.start_rep { 22.0 } else { 9.0 };
                        let y = cell.center().y;
                        ptext(p, Pos2::new(x, y - 7.0), Align::Center, &num.to_string(), 1.5, pal().ink);
                        ptext(p, Pos2::new(x, y + 7.0), Align::Center, &den.to_string(), 1.5, pal().ink);
                    }
                    let mut top = 0.0;
                    if !bar.label.is_empty() {
                        let lw = text_w(&bar.label, 2.0) + 10.0;
                        let tag = Rect::from_min_size(cell.min + Vec2::new(14.0, 4.0), Vec2::new(lw, 16.0));
                        fill_rect(p, tag, pal().edge);
                        ptext(p, tag.center(), Align::Center, &bar.label, 2.0, pal().accent);
                        top = 6.0;
                    }
                    if !bar.marks.is_empty() {
                        ptext_fit(
                            p,
                            Pos2::new(cell.max.x - 6.0, cell.min.y + 10.0),
                            Align::Max,
                            &bar.marks.join(" "),
                            1.0,
                            cell.width() - 40.0,
                            pal().red,
                        );
                    }
                    let cy = cell.center().y + top - if tonic.is_some() { 4.0 } else { 0.0 };
                    if bar.repeat {
                        // a chord that goes on: the repeat sign, drawn as a pixel slash with two dots
                        let c = Pos2::new(cell.center().x, cy);
                        for k in -3..=3i32 {
                            fill_rect(
                                p,
                                Rect::from_center_size(c + Vec2::new(k as f32 * 4.0, -k as f32 * 4.0), Vec2::splat(4.0)),
                                pal().ink2,
                            );
                        }
                        fill_rect(p, Rect::from_center_size(c + Vec2::new(-13.0, -9.0), Vec2::splat(4.0)), pal().ink2);
                        fill_rect(p, Rect::from_center_size(c + Vec2::new(13.0, 9.0), Vec2::splat(4.0)), pal().ink2);
                    } else {
                        let n = bar.chords.len().max(1);
                        // (two or more share the bar: all of it but what the repeat signs take)
                        let (l, r) = if n == 1 {
                            (12.0, 12.0)
                        } else {
                            (if bar.start_rep { 16.0 } else { 5.0 }, if bar.end_rep { 16.0 } else { 5.0 })
                        };
                        let slot = (cell.width() - l - r) / n as f32;
                        let room = slot - if n == 1 { 4.0 } else { 3.0 };
                        let shown: Vec<String> = bar.chords.iter().map(|c| chart::transpose(c, tr)).collect();
                        let romans: Vec<String> = tonic.map(|t| bar.chords.iter().map(|c| chart::roman(c, t)).collect()).unwrap_or_default();
                        // whole names, smaller when long (never "Ab..."), the bar's chords all one size
                        let base = (if n == 1 { 3.0 } else { 2.0 }) * z;
                        let px = shown.iter().map(|s| crate::font::whole_px(s, base, room)).fold(base, f32::min);
                        let rpx = romans.iter().map(|s| crate::font::whole_px(s, z, room)).fold(z, f32::min);
                        for (k, name) in shown.iter().enumerate() {
                            let cx = cell.min.x + l + slot * (k as f32 + 0.5);
                            if let Some(rn) = romans.get(k) {
                                crate::font::ptext_whole(p, Pos2::new(cx, cy + 19.0 * z), Align::Center, rn, rpx, room, pal().ink2);
                            }
                            crate::font::ptext_whole(
                                p,
                                Pos2::new(cx, cy - if tonic.is_some() { 5.0 * z } else { 0.0 }),
                                Align::Center,
                                name,
                                px,
                                room,
                                pal().ink,
                            );
                        }
                    }
                    ptext(p, Pos2::new(cell.max.x - 5.0, cell.max.y - 6.0), Align::Max, &(idx + 1).to_string(), 1.0, pal().dim);
                    if now {
                        outline(p, cell, 2.0, pal().red);
                        // beat pips along the bottom
                        for b in 0..chart.bar_len(idx).ceil() as usize {
                            let r = Rect::from_min_size(
                                Pos2::new(cell.min.x + 12.0 + b as f32 * 8.0, cell.max.y - 8.0),
                                Vec2::splat(4.0),
                            );
                            fill_rect(p, r, if b == now_beat { pal().red } else { pal().groove });
                        }
                    }
                }
            }
            ui.add_space(14.0);
        });
        // the little bar editor: type the chords (Enter), or join / split / hold / delete with a click
        if let (Some((bi, _)), Some(_)) = (self.bar_edit.clone(), ti) {
            let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let mut op: Option<String> = None;
            egui::Area::new(egui::Id::new("bar_editor"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    crate::widgets::float_frame(
                        ui, "", egui::Frame::none().fill(pal().panel).stroke(egui::Stroke::new(2.0_f32, pal().edge)).inner_margin(12.0),
                        |ui| {
                            ui.set_width(420.0);
                            crate::title_line(ui, &format!("BAR {}", bi + 1), 2.5, pal().ink);
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), bh()), Sense::hover());
                            if let Some((_, buf)) = self.bar_edit.as_mut() {
                                let o = field(ui, &mut self.ed, F_BAR, buf, rect, "Dm7 G7", false);
                                if o.enter {
                                    op = Some(format!("set:{}", buf));
                                }
                            }
                            crate::views::dim_line(
                                ui,
                                "TYPE THE CHORDS WITH A SPACE BETWEEN THEM. PRESS ENTER TO SAVE.",
                                1.0,
                                pal().dim,
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for (lab, o, tip) in [
                                    ("JOIN NEXT", "join", "Merge the next bar into this one"),
                                    ("SPLIT", "split", "Split into two bars"),
                                    ("+ BAR", "ins", "Duplicate bar"),
                                    ("DELETE", "del", "Delete bar"),
                                ] {
                                    if retro_btn(ui, lab, false).tip(tip).clicked() {
                                        op = Some(o.to_string());
                                    }
                                }
                                if retro_btn(ui, "DONE", true).clicked() {
                                    close = true;
                                }
                            });
                        },
                    );
                });
            if let (Some(o), Some(tune)) = (op, ti) {
                let mut c = chart.clone();
                c.edit(bi, &o);
                self.store.tunes[tune].chart = c.to_text();
                self.store_dirty = true;
                let after = crate::chart::parse_friendly(&self.store.tunes[tune].chart);
                match after.bars.get(bi) {
                    // stay on the bar after joining / splitting / holding; close after typing or deleting
                    Some(b) if !o.starts_with("set:") && o != "del" => {
                        self.bar_edit = Some((bi, b.chords.join(" ")));
                    }
                    _ => close = true,
                }
            }
            if close {
                self.bar_edit = None;
                self.ed.id = 0;
            }
        }
        if let (Some((i, op)), Some(tune)) = (req, ti) {
            if op == "text" {
                self.chart_edit = true;
                self.ed.id = 0;
            } else {
                let mut c = chart.clone();
                c.edit(i, &op);
                self.store.tunes[tune].chart = c.to_text();
                self.store_dirty = true;
            }
        }
    }
}
