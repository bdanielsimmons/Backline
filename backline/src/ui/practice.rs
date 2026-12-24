//! The PRACTICE panel: the waveform with its loops and marks, the A-B loop and speed, saved loops and bookmarks
//! with their notes, and the tools behind its tabs (trainer, pitch, stems, record).

use crate::Within;
use super::*;

// little 7x7 pictures for the stems: drums, bass (a woofer), other (keys), vocals (a mic) (the modern skins draw them
// smooth: `vicon::stem`)
pub(crate) const STEM_ICONS: [[&str; 7]; 6] = [
    [".#####.", "#######", "#.....#", "#.....#", "#.....#", ".#####.", "#.....#"],
    [".#####.", "#.....#", "#.###.#", "#.###.#", "#.###.#", "#.....#", ".#####."],
    ["#######", "#.#.#.#", "#.#.#.#", "#.#.#.#", "#.#.#.#", "#.#.#.#", "#######"],
    // vocals: a hand mic, its grille over the handle
    [".#####.", "#.#.#.#", "##.#.##", ".#####.", "..###..", "..###..", "...#..."],
    // guitar: strings running down from the nut, a fret across
    ["#######", "#######", "#.#.#.#", "#.#.#.#", "#######", "#.#.#.#", "#.#.#.#"],
    // piano: the black keys hanging over the white
    ["#######", "#.#.#.#", "#.#.#.#", "#.....#", "#.....#", "#.....#", "#######"],
];

/// Icon button for one stem: pressed in (bright) while the stem is playing.
pub(crate) fn stem_btn(ui: &mut egui::Ui, i: usize, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, bh()), Sense::click());
    crate::raised_h(ui.painter(), rect, resp.is_pointer_button_down_on() || on, resp.hovered() && !on);
    let dy = if on { 1.0 } else { 0.0 };
    let o = Pos2::new((rect.center().x - 7.0).round(), (rect.center().y - 7.0 + dy).round());
    crate::pixmap(ui.painter(), o, 2.0, &STEM_ICONS[i][..], if on { pal().ink } else { pal().dim });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The whole song's strip along the top of every practice waveform.
pub(crate) const STRIP_H: f32 = 20.0;

impl App {
    // ------------------------------------------------------------- PRACTICE
    /// Transcribing tools: waveform, A-B loop, saved sections, slow-down and the extras behind MORE.
    pub(crate) fn practice_ui(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let inner = ui.max_rect();
        window_deco(ui, inner, "PRACTICE");
        // the focus timer, the tuner and the metronome: a pill each in the title strip (click the dot or the mic to
        // start or stop, the words to open its panel)
        let sc = crate::font::ui_scale();
        // (the timer's pill as wide waiting as running, so starting it moves nothing; short while it waits only in a
        // narrow window, to keep room for the window's name)
        let tw = if self.pomo == 0 && inner.width() < 640.0 * sc { 100.0 } else { 170.0 };
        // (the tuner's: just its two icons in a narrow window)
        let nw = if inner.width() < 640.0 * sc { 52.0 } else { 104.0 };
        let (tw, mw, ew, nw, h) = (tw * sc, 140.0 * sc, 104.0 * sc, nw * sc, 24.0);
        let mr = crate::title_slot(inner, crate::title_right(inner), mw, h);
        let nr = crate::title_slot(inner, mr.min.x - 8.0, nw, h);
        let tr = crate::title_slot(inner, nr.min.x - 8.0, tw, h);
        let er = crate::title_slot(inner, tr.min.x - 8.0, ew, h);
        self.export_pill(ui, er, acts);
        self.timer_pill(ui, tr, acts);
        self.tuner_pill(ui, nr, acts);
        self.metro_pill(ui, mr, acts);
        // the panel's contents scroll when the panel is short, rather than running past its edge
        // (no drag-to-scroll: dragging on the waveform sets loops)
        // everything inside grows and shrinks with the panel, gently (the square root of the size change), from a
        // little smaller to about twice as big
        // the page: PAGE_PAD in from the frame all round, so nothing runs into it
        let body = crate::page_rect(inner);
        let size = body.size();
        let s = (size.y / 250.0).min(size.x / 760.0).max(0.1).sqrt().clamp(0.85, 2.0);
        // the waveform's height is yours to drag (the handle under it)
        let wave_h = 54.0 * s * self.wv_h.clamp(0.6, 4.0);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body), |ui| {
            crate::font::with_scale(s, || {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .drag_to_scroll(false)
                    .show(ui, |ui| self.practice_body(ui, acts, wave_h));
            });
        });
    }

    /// Bookmark `k` of song `id` moved `by` seconds, on the tenth (kept inside the song when its length `len` is known),
    /// the song's list kept in order. Returns where it is now.
    pub(crate) fn nudge_mark(&mut self, id: i64, k: usize, by: f32, len: f32) -> Option<f32> {
        let list = self.store.marks.get_mut(&id)?;
        let m = list.get_mut(k)?;
        let end = if len > 0.0 { len } else { f32::MAX };
        m.t = (((m.t + by) * 10.0).round() / 10.0).clamp(0.0, end);
        let t = m.t;
        list.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.store_dirty = true;
        Some(t)
    }

    /// A bookmark on this song at `t`: the colour picked for them, or a random one of the swatches.
    pub(crate) fn add_mark(&mut self, id: i64, t: f32) {
        let col = self.mark_col.unwrap_or_else(|| {
            let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
            let used: Vec<[u8; 3]> = self.store.marks.get(&id).map(|l| l.iter().map(|m| m.col).collect()).unwrap_or_default();
            // a colour not on this song yet, when there is one
            let free: Vec<[u8; 3]> = MARK_COLS.iter().copied().filter(|c| !used.contains(c)).collect();
            let pool = if free.is_empty() { MARK_COLS.to_vec() } else { free };
            pool[n as usize % pool.len()]
        });
        let list = self.store.marks.entry(id).or_default();
        list.push(crate::store::Bookmark { t, col, saved: crate::store::today_str(), ..Default::default() });
        list.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.store_dirty = true;
        self.set_note(&format!("BOOKMARK AT {}", fmt_t(t)));
        self.keep_for_practice(id);
        // remembered, so LOOPS can name and play it (as a saved loop's song is)
        if let Some(song) = self.cur_track().filter(|s| s.id == id && !self.is_demo(id)) {
            self.remember_song(&song);
        }
    }

    /// The note view in the waveform's place: the song by pitch (`notes::NoteMap`) as a heat map, a keyboard down the
    /// left lighting the loudest notes where it's playing, and the name of the note under the mouse.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn notes_strip(&mut self, ui: &egui::Ui, p: &egui::Painter, keys: Rect, inn: Rect, start: f32, span: f32, shown: f32, id: i64) {
        use crate::notes::{FPS, LO, ROWS};
        self.start_notes(id);
        let Some(m) = self.notes.2.clone().filter(|_| self.notes.0 == id) else {
            let msg = if self.notes_busy {
                "ANALYZING NOTES..."
            } else if self.notes.0 == id && self.notes.1 == 0 && stems::have_stems(id) {
                "TURN A STEM ON TO SEE ITS NOTES"
            } else {
                "NO NOTES TO SHOW"
            };
            ptext(p, inn.center(), Align::Center, msg, 1.0, pal().ink2);
            return;
        };
        const CH: usize = 2048;
        if self.notes_tex.is_empty() {
            // heat colours, the same on every skin: dark purple, through red and orange, to pale yellow
            const HEAT: [[f32; 3]; 8] = [
                [6.0, 4.0, 16.0],
                [40.0, 11.0, 84.0],
                [101.0, 21.0, 110.0],
                [159.0, 42.0, 99.0],
                [212.0, 72.0, 66.0],
                [245.0, 125.0, 21.0],
                [250.0, 193.0, 39.0],
                [252.0, 255.0, 164.0],
            ];
            let lut: Vec<egui::Color32> = (0..256)
                .map(|i| {
                    let v = i as f32 / 255.0 * 7.0;
                    let (k, f) = ((v as usize).min(6), v - (v as usize).min(6) as f32);
                    let mix = |j: usize| (HEAT[k][j] + (HEAT[k + 1][j] - HEAT[k][j]) * f) as u8;
                    egui::Color32::from_rgb(mix(0), mix(1), mix(2))
                })
                .collect();
            let lo = lut[0];
            for k in 0..m.cols.div_ceil(CH) {
                let (c0, c1) = (k * CH, ((k + 1) * CH).min(m.cols));
                let w = c1 - c0;
                let mut img = egui::ColorImage::new([w, ROWS], lo);
                for c in c0..c1 {
                    for r in 0..ROWS {
                        img.pixels[(ROWS - 1 - r) * w + (c - c0)] = lut[m.at(c, r) as usize];
                    }
                }
                self.notes_tex.push(ui.ctx().load_texture(format!("notes{}_{}", id, k), img, egui::TextureOptions::LINEAR));
            }
        }
        let (c0, c1) = (start * FPS, (start + span) * FPS);
        let x_of = |c: f32| inn.min.x + (c / FPS - start) / span * inn.width();
        for (k, tex) in self.notes_tex.iter().enumerate() {
            let w = tex.size()[0] as f32;
            let (k0, k1) = ((k * CH) as f32, (k * CH) as f32 + w);
            let (a, b) = (c0.max(k0), c1.min(k1));
            if b <= a {
                continue;
            }
            let r = Rect::from_min_max(Pos2::new(x_of(a), inn.min.y), Pos2::new(x_of(b), inn.max.y));
            let uv = Rect::from_min_max(Pos2::new((a - k0) / w, 0.0), Pos2::new((b - k0) / w, 1.0));
            p.image(tex.id(), r, uv, egui::Color32::WHITE);
        }
        // a faint line at every C; the keyboard, its keys lit where the sound is loudest now; and the names down the
        // side: every note when the rows are tall enough (drag the strip taller), else the C's and the notes lit
        const NAMES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
        let name_of = |midi: i32| format!("{}{}", NAMES[midi.rem_euclid(12) as usize], midi / 12 - 1);
        let lit_col = egui::Color32::from_rgb(252, 200, 60);
        let rh = inn.height() / ROWS as f32;
        let y_of = |r: usize| inn.max.y - (r + 1) as f32 * rh;
        let col = ((shown * FPS) as usize).min(m.cols.saturating_sub(1));
        let peak = (0..ROWS).map(|r| m.at(col, r)).max().unwrap_or(0) as u32;
        let name_x = keys.max.x + 3.0;
        let every = rh >= 9.0;
        let mut last_label = f32::MAX;
        for r in 0..ROWS {
            let midi = LO + r as i32;
            let y = y_of(r);
            if midi % 12 == 0 {
                fill_rect(p, Rect::from_min_max(Pos2::new(inn.min.x, y + rh - 0.5), Pos2::new(inn.max.x, y + rh)), egui::Color32::from_white_alpha(28));
            }
            let black = matches!(midi.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let lit = peak > 120 && m.at(col, r) as u32 * 10 >= peak * 9;
            let w = if black { keys.width() * 0.6 } else { keys.width() };
            let c = if lit {
                lit_col
            } else if black {
                egui::Color32::from_gray(28)
            } else {
                egui::Color32::from_gray(200)
            };
            p.rect_filled(Rect::from_min_size(Pos2::new(keys.min.x, y), Vec2::new(w, (rh - 0.5).max(0.5))), 0.0, c);
            // (labels go bottom to top; one only where it won't sit on the last)
            if (every || lit || midi % 12 == 0) && last_label - (y + rh / 2.0) >= 9.0 {
                let col = if lit {
                    lit_col
                } else if midi % 12 == 0 {
                    egui::Color32::from_gray(225)
                } else {
                    egui::Color32::from_gray(if black { 110 } else { 160 })
                };
                ptext(p, Pos2::new(name_x, y + rh / 2.0), Align::Min, &name_of(midi), 0.7, col);
                last_label = y + rh / 2.0;
            }
        }
        // the note under the mouse
        if let Some(pp) = ui.input(|i| i.pointer.hover_pos()).filter(|pp| inn.contains(*pp) || keys.contains(*pp)) {
            let r = (((inn.max.y - pp.y) / rh) as i32).clamp(0, ROWS as i32 - 1);
            let name = name_of(LO + r);
            let at = Pos2::new(pp.x + 12.0, pp.y - 8.0);
            let w = crate::font::text_w(&name, 1.0) + 8.0;
            p.rect_filled(Rect::from_min_size(at, Vec2::new(w, 16.0)), 3.0, egui::Color32::from_black_alpha(200));
            ptext(p, Pos2::new(at.x + 4.0, at.y + 8.0), Align::Min, &name, 1.0, egui::Color32::from_gray(240));
        }
    }

    pub(crate) fn practice_body(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, wave_h: f32) {
        let dur = self.track_len();
        let pos = self.pos();
        let tid = self.cur_track().map(|t| t.id);
        let active = self.cur.is_some() && !self.stopped && dur > 0.0;
        // the note view takes the waveform's room and the song strip's (the same height either way, so the keys along
        // its foot and everything under it stay put when it's switched; drag the handle for taller rows)
        let wave_h = if self.wv_notes && active { wave_h + STRIP_H } else { wave_h };
        self.practice_wave(ui, acts, wave_h, false, false);
        let both = self.loop_a.is_some() && self.loop_b.is_some();
        ui.add_space(6.0);
        self.practice_tools_rows(ui, acts, pos, tid, active, both);
    }

    /// Practising in Now Playing, every style the same: the waveform as tall as the room allows (the whole song in a
    /// strip above it), then the practice tabs and their tools in what's left. Only the tools scroll, never the page.
    /// `amp`: Hardware's or Studio's screen colours.
    /// Which end of the loop (1: A, 2: B; 0: neither) is within `tol` pixels of `x` on a timeline drawn by `x_at`.
    pub(crate) fn loop_end_at(&self, x: f32, tol: f32, x_at: impl Fn(f32) -> f32) -> u8 {
        [(1u8, self.loop_a), (2u8, self.loop_b)]
            .into_iter()
            .filter_map(|(k, v)| v.map(|t| (k, (x_at(t) - x).abs())))
            .filter(|c| c.1 < tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |c| c.0)
    }

    /// An end of the loop to `t` (1: A, 2: B, 0: the nearer one), never closer than 0.2 s to the other end.
    pub(crate) fn loop_end_to(&self, end: u8, t: f32, acts: &mut Vec<Action>) {
        let end = match (end, self.loop_a, self.loop_b) {
            (0, Some(a), Some(b)) => if (t - a).abs() <= (t - b).abs() { 1 } else { 2 },
            (0, None, _) => 1,
            (0, _, _) => 2,
            (e, _, _) => e,
        };
        if end == 1 {
            acts.push(Action::SetAAt(self.loop_b.map_or(t, |b| t.min(b - 0.2))));
        } else {
            acts.push(Action::SetBAt(self.loop_a.map_or(t, |a| t.max(a + 0.2))));
        }
    }

    pub(crate) fn practice_stack(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>, amp: bool) {
        let dur = self.track_len();
        let pos = self.pos();
        let tid = self.cur_track().map(|t| t.id);
        let active = self.cur.is_some() && !self.stopped && dur > 0.0;
        let both = self.loop_a.is_some() && self.loop_b.is_some();
        let tools_h = (r.height() * 0.44).clamp(190.0, 300.0).min((r.height() - 140.0).max(80.0));
        let wave = Rect::from_min_max(r.min, Pos2::new(r.max.x, r.max.y - tools_h - 10.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(wave).layout(egui::Layout::top_down(Align::Min)));
        c.set_clip_rect(wave.expand(2.0).intersect(ui.clip_rect()));
        let strip = if active && !self.wv_notes { STRIP_H } else { 0.0 };
        self.practice_wave(&mut c, acts, (wave.height() - strip).max(40.0), amp, true);
        let tools = Rect::from_min_max(Pos2::new(r.min.x, wave.max.y + 10.0), r.max);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(tools).layout(egui::Layout::top_down(Align::Min)));
        c.set_clip_rect(tools.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("prac_stack_tools").auto_shrink([false, false]).show(&mut c, |ui| {
            self.practice_tools_rows(ui, acts, pos, tid, active, both);
        });
    }

    /// The practice waveform, `wave_h` tall (the whole song's strip above it adds `STRIP_H`): the song's shape (or its
    /// notes), the loop, bookmarks, saved loops, zoom, and every mouse move the practice panel has. `amp`: Hardware's
    /// or Studio's screen colours. `fill`: sized by what holds it (Now Playing), so no resize handle.
    pub(crate) fn practice_wave(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, wave_h: f32, amp: bool, fill: bool) {
        let notes_on = self.wv_notes;
        let dur = self.track_len();
        let pos = self.pos();
        let tid = self.cur_track().map(|t| t.id);
        let active = self.cur.is_some() && !self.stopped && dur > 0.0;
        let shown = self.seek_drag.unwrap_or(pos);
        let both = self.loop_a.is_some() && self.loop_b.is_some();
        let shift = ui.input(|i| i.modifiers.shift);
        // its colours: the panel's, or the amp's screen colour (the part heard bright, the rest dim)
        let amber = crate::styles::amber();
        let studio = crate::studio::on();
        let (col_heard, col_ahead, ink) = if amp && studio {
            (crate::studio::ink(), crate::studio::ink().gamma_multiply(0.32), crate::studio::ink())
        } else if amp {
            (amber, amber.gamma_multiply(0.3), egui::Color32::from_rgb(255, 236, 204))
        } else {
            (pal().ink2.gamma_multiply(0.85), pal().ink2.gamma_multiply(0.55), pal().ink)
        };
        let label_ink = if amp { amber } else { egui::Color32::from_gray(235) };

        // ---- waveform timeline, the whole song in a strip along its top (every style, the owner's pick)
        let strip_on = active && !notes_on;
        let strip_h = if strip_on { STRIP_H } else { 0.0 };
        let (bar, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), wave_h + strip_h), Sense::click_and_drag());
        // a handle along its bottom edge: drag it down for a taller waveform, up for a shorter one; double-click resets
        if !fill {
            let grip = Rect::from_min_max(Pos2::new(bar.min.x, bar.max.y - 2.0), Pos2::new(bar.max.x, bar.max.y + 5.0));
            let g = ui
                .interact(grip, ui.id().with("wv_height"), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .tip("Resize · Double-click to reset");
            if g.dragged() {
                let base = wave_h / self.wv_h.clamp(0.6, 4.0);
                self.wv_h = (self.wv_h + g.drag_delta().y / base.max(1.0)).clamp(0.6, 4.0);
                self.dirty = true;
            }
            if g.double_clicked() {
                self.wv_h = 1.0;
                self.dirty = true;
            }
            let shade = if g.hovered() || g.dragged() { pal().ink } else { pal().ink2.gamma_multiply(0.5) };
            ui.painter().rect_filled(
                Rect::from_center_size(Pos2::new(bar.center().x, bar.max.y + 1.5), Vec2::new(36.0, 3.0)),
                1.0,
                shade,
            );
        }
        let resp = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip("Click: jump · Right-drag: loop · Ctrl+click: move loop end · Alt+click: bookmark · Right-click: more");
        if amp && studio {
            // (Studio: a screen within the screen, a fine line of ink round it)
            ui.painter().rect_filled(bar, 0.0, crate::studio::key_col());
            ui.painter().rect_stroke(bar, 0.0, egui::Stroke::new(1.0_f32, crate::studio::ink()));
        } else if amp {
            // dark glass
            ui.painter().rect_filled(bar, 3.0, egui::Color32::from_rgb(9, 8, 7));
            ui.painter().rect_stroke(bar, 3.0, egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(14)));
        } else {
            inset(ui.painter(), bar, pal().display);
        }
        let mut inn = bar.shrink2(Vec2::new(5.0, 5.0));
        inn.min.y += strip_h;
        let top = bar.min.y + strip_h;
        // (the note view's keyboard down the left)
        let keys = Rect::from_min_max(inn.min, Pos2::new(inn.min.x + 18.0, inn.max.y));
        if notes_on {
            inn.min.x += 48.0;
        }
        // zoom (like Audacity's): the mouse wheel over the waveform zooms in and out where the mouse is; + and -
        // zoom where the song is playing, FIT shows it all. Only the time gets finer - the height stays
        let dur1 = dur.max(0.001);
        let mut zoom = self.wv_zoom.clamp(1.0, 400.0);
        let mut start = self.wv_start;
        let wheel = if resp.hovered() && active { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
        if wheel != 0.0 {
            // the wheel is the waveform's here, not the panel's scroll
            ui.input_mut(|i| {
                i.smooth_scroll_delta = Vec2::ZERO;
                i.raw_scroll_delta = Vec2::ZERO;
            });
            if let Some(m) = ui.input(|i| i.pointer.hover_pos()) {
                let frac = ((m.x - inn.min.x) / inn.width()).clamp(0.0, 1.0);
                let under = start + frac * dur1 / zoom;
                zoom = (zoom * (wheel / 120.0).exp2()).clamp(1.0, 400.0);
                start = under - frac * dur1 / zoom;
            }
        }
        // the zoom buttons, each as wide as its text (at any text size), one after the other
        let chip_w = |t: &str| (crate::font::text_w(t, 1.0) + 12.0).max(18.0);
        let chip_at = |k: f32, w: f32| Rect::from_min_size(Pos2::new(bar.min.x + 6.0 + k, bar.max.y - 24.0), Vec2::new(w, 16.0));
        let span = dur1 / zoom;
        // zoomed: the view keeps up with the song (turning the page as it reaches the edge), unless you are dragging
        let dragging = self.sel_anchor.is_some() || self.marker_drag != 0 || self.seek_drag.is_some() || wheel != 0.0;
        // clicking or dragging on a view you moved: it stays put (the time under the pointer is the one you clicked,
        // not one in the view the song is at), then follows the song again as after looking; zooming, or clicking
        // a view that follows: it follows the song again at once
        if (resp.clicked() || resp.drag_started()) && self.wv_free {
            self.wv_free_t = ui.input(|i| i.time);
        } else if resp.clicked() || resp.drag_started() || wheel != 0.0 {
            self.wv_free = false;
        }
        // looked elsewhere: the view stays while you look, then follows the song again, as soon as the song reaches a
        // third of the way across it or a few seconds after you let go (not while paused)
        if self.wv_free {
            let now = ui.input(|i| i.time);
            if self.paused || !active {
                self.wv_free_t = now;
            }
            let away = now - self.wv_free_t;
            let third = start + span / 3.0;
            if away > 4.0 || (away > 0.25 && shown >= third && shown <= third + span * 0.05) {
                self.wv_free = false;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if zoom > 1.0 && !dragging && !self.wv_free {
            match (self.loop_a, self.loop_b) {
                // looping a part that fits: the whole loop stays in view
                (Some(a), Some(b)) if self.loop_on && b - a <= span * 0.95 => {
                    if a < start || b > start + span {
                        start = a - (span - (b - a)) / 2.0;
                    }
                }
                // FOLLOW: the song slides under the playhead, a third of the way across (always a little of what's coming)
                _ if self.wv_follow => start = shown - span / 3.0,
                // or a page at a time
                _ if shown < start || shown > start + span => start = shown - span * 0.05,
                _ => {}
            }
        }
        if zoom > 1.0 && self.wv_follow && active && !self.paused {
            ui.ctx().request_repaint();
        }
        let start = start.within(0.0, (dur1 - span).max(0.0));
        self.wv_zoom = zoom;
        self.wv_start = start;
        let at = |t: f32| inn.min.x + inn.width() * ((t - start) / span).clamp(0.0, 1.0);
        let time_at = |x: f32| start + ((x - inn.min.x) / inn.width()).clamp(0.0, 1.0) * span;
        if active {
            let p = ui.painter().clone();
            // waveform
            // zoomed in to under ~40 ms a pixel: the fine outline, every pick attack its own spike; the part already
            // played a little brighter. Coloured by sound: warm where it's low, cool where it's bright (`wave_tone`)
            let draw = self.wv_draw;
            let tone_pal: [egui::Color32; 3] = if amp && studio {
                [egui::Color32::from_rgb(154, 50, 22), crate::studio::ink(), egui::Color32::from_rgb(42, 86, 184)]
            } else if amp {
                [amber, egui::Color32::from_rgb(125, 255, 154), egui::Color32::from_rgb(127, 216, 255)]
            } else {
                [egui::Color32::from_rgb(255, 107, 61), egui::Color32::from_rgb(255, 211, 90), egui::Color32::from_rgb(95, 180, 255)]
            };
            let tone_col = move |v: u8| {
                let u = v as f32 / 255.0;
                if u < 0.5 {
                    tone_pal[0].lerp_to_gamma(tone_pal[1], u * 2.0)
                } else {
                    tone_pal[1].lerp_to_gamma(tone_pal[2], (u - 0.5) * 2.0)
                }
            };
            if let (true, Some(id)) = (notes_on, tid) {
                self.notes_strip(ui, &p, keys, inn, start, span, shown, id);
            } else {
                let fine = match (tid, &self.wave_fine) {
                    (Some(id), (fid, Some(f))) if *fid == id && f.len() > 2 && span / inn.width().max(1.0) < 0.04 => Some(f),
                    _ => None,
                };
                let coarse = match (tid, &self.wave) {
                    (Some(id), (wid, Some(w))) if *wid == id && w.len() > 2 => Some(w),
                    _ => None,
                };
                let tone = &self.wave_tone;
                let colour = |x: f32, t: f32| -> egui::Color32 {
                    let heard = x < at(shown);
                    match tone.get((t.max(0.0) * 50.0) as usize) {
                        Some(v) if draw == 1 => {
                            let c = tone_col(*v);
                            if heard {
                                c
                            } else {
                                c.gamma_multiply(0.42)
                            }
                        }
                        _ if heard => col_heard,
                        _ => col_ahead,
                    }
                };
                // each column's low and high (-1 to 1): from the fine outline, or the envelope (the same up and down)
                let pitch = if draw == 2 { 3.0 } else if fine.is_some() { 1.0 } else { 2.0 };
                let cols = (inn.width() / pitch).max(1.0) as usize;
                let (mid, half) = (inn.center().y, inn.height() * 0.5);
                for c in 0..cols {
                    let (t0, t1) = (start + span * c as f32 / cols as f32, start + span * (c + 1) as f32 / cols as f32);
                    let (lo, hi) = match (fine, coarse) {
                        (Some(f), _) => {
                            let n = f.len();
                            let a = ((t0 * 1000.0) as usize).min(n - 1);
                            let b = ((t1 * 1000.0) as usize).within(a + 1, n);
                            let (l, h) = f[a..b].iter().fold((0i8, 0i8), |(l, h), p| (l.min(p[0]), h.max(p[1])));
                            (l as f32 / 127.0, h as f32 / 127.0)
                        }
                        (_, Some(w)) => {
                            let n = w.len() as f32;
                            let a = (t0 / dur1 * n) as usize;
                            let b = ((t1 / dur1 * n) as usize).max(a + 1).min(w.len());
                            let m = w[a.min(w.len() - 1)..b].iter().copied().max().unwrap_or(0) as f32 / 255.0;
                            (-m, m)
                        }
                        _ => (0.0, 0.0),
                    };
                    let x = inn.min.x + c as f32 * pitch;
                    let col = colour(x, t0);
                    if draw == 2 {
                        // blocks: lit three-pixel steps out from the middle (the gaps cut through after)
                        let h = (lo.abs().max(hi.abs()) * half / 3.0).round() * 3.0;
                        fill_rect(&p, Rect::from_min_max(Pos2::new(x, mid - h), Pos2::new(x + 2.0, mid + h)), col);
                    } else {
                        let (y0, y1) = (mid - hi * half, mid - lo * half);
                        let w = if pitch == 1.0 { 1.0 } else { 1.5 };
                        fill_rect(&p, Rect::from_min_max(Pos2::new(x, y0.min(mid - 0.5)), Pos2::new(x + w, y1.max(mid + 0.5))), col);
                    }
                }
                if draw == 2 {
                    // (the rows between the blocks, in the screen's own colour)
                    let gap = if amp && studio {
                        crate::studio::key_col()
                    } else if amp {
                        egui::Color32::from_rgb(9, 8, 7)
                    } else {
                        pal().display
                    };
                    let mut y = mid + 1.5;
                    while y < inn.max.y {
                        fill_rect(&p, Rect::from_min_max(Pos2::new(inn.min.x, y - 0.5), Pos2::new(inn.max.x, y + 0.5)), gap);
                        fill_rect(&p, Rect::from_min_max(Pos2::new(inn.min.x, 2.0 * mid - y - 0.5), Pos2::new(inn.max.x, 2.0 * mid - y + 0.5)), gap);
                        y += 3.0;
                    }
                }
            }
            // the whole song along the top: the part played brighter, the loop shaded, the part in view framed; click or
            // drag it to look somewhere else
            if strip_on {
                let sr = Rect::from_min_max(Pos2::new(inn.min.x, bar.min.y + 5.0), Pos2::new(inn.max.x, top - 2.0));
                if let (Some(id), (wid, Some(w))) = (tid, &self.wave) {
                    if *wid == id && w.len() > 2 {
                        let cols = (sr.width() / 2.0).max(1.0) as usize;
                        let (mid, n) = (sr.center().y, w.len());
                        for c in 0..cols {
                            let a = (c * n / cols).min(n - 1);
                            let b = ((c + 1) * n / cols).max(a + 1).min(n);
                            let h = (w[a..b].iter().copied().max().unwrap_or(0) as f32 / 255.0) * (sr.height() * 0.5 - 1.0);
                            let x = sr.min.x + c as f32 * 2.0;
                            let t = dur1 * c as f32 / cols as f32;
                            let heard = t < shown;
                            let col = match self.wave_tone.get((t * 50.0) as usize) {
                                Some(v) if draw == 1 => {
                                    let k = tone_col(*v);
                                    if heard {
                                        k
                                    } else {
                                        k.gamma_multiply(0.42)
                                    }
                                }
                                _ if heard => col_heard.gamma_multiply(0.9),
                                _ => col_ahead,
                            };
                            fill_rect(&p, Rect::from_min_max(Pos2::new(x, mid - h - 0.5), Pos2::new(x + 1.5, mid + h + 0.5)), col);
                        }
                    }
                }
                let sx = |t: f32| sr.min.x + sr.width() * (t / dur1).clamp(0.0, 1.0);
                if let (Some(a), Some(b)) = (self.loop_a, self.loop_b) {
                    fill_rect(&p, Rect::from_min_max(Pos2::new(sx(a), sr.min.y), Pos2::new(sx(b).max(sx(a) + 1.0), sr.max.y)), crate::skin::loop_col().gamma_multiply(0.3));
                }
                let view = Rect::from_min_max(Pos2::new(sx(start), sr.min.y - 1.0), Pos2::new(sx(start + span).max(sx(start) + 3.0), sr.max.y + 1.0));
                p.rect_stroke(view, 1.0, egui::Stroke::new(1.0_f32, ink));
                fill_rect(&p, Rect::from_min_max(Pos2::new(sx(shown) - 0.5, sr.min.y), Pos2::new(sx(shown) + 0.5, sr.max.y)), ink);
                let r = ui
                    .interact(sr.expand2(Vec2::new(0.0, 2.0)), ui.id().with("wv_strip"), Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .tip("Song overview · Click or drag to look around");
                if let Some(pp) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
                    let t = ((pp.x - sr.min.x) / sr.width()).clamp(0.0, 1.0) * dur1;
                    self.wv_start = (t - span / 2.0).within(0.0, (dur1 - span).max(0.0));
                    self.wv_free = true;
                    self.wv_free_t = ui.input(|i| i.time);
                }
            }
            // (room for names on the waveform: bookmark flags along the top, saved loops in lanes along the foot)
            let roomy = inn.height() >= 120.0;
            let glass = if amp && studio {
                crate::studio::key_col()
            } else if amp {
                egui::Color32::from_rgb(9, 8, 7)
            } else {
                pal().display
            };
            let lc = if amp && studio { crate::studio::ink() } else { crate::skin::loop_col() };
            let lc_fg = if amp && studio { crate::studio::scr() } else { egui::Color32::from_gray(14) };
            // the loop in the spotlight: everything outside it dimmed (more while it loops), a faint wash inside
            if let (Some(a), Some(b)) = (self.loop_a, self.loop_b) {
                let k = if self.loop_on { 0.62 } else { 0.36 };
                let (xa, xb) = (at(a), at(b));
                if xa > inn.min.x {
                    fill_rect(&p, Rect::from_min_max(Pos2::new(inn.min.x, inn.min.y), Pos2::new(xa, inn.max.y)), glass.gamma_multiply(k));
                }
                if xb < inn.max.x {
                    fill_rect(&p, Rect::from_min_max(Pos2::new(xb, inn.min.y), Pos2::new(inn.max.x, inn.max.y)), glass.gamma_multiply(k));
                }
                if self.loop_on {
                    fill_rect(&p, Rect::from_min_max(Pos2::new(xa, inn.min.y), Pos2::new(xb, inn.max.y)), lc.gamma_multiply(0.08));
                }
            }
            for t in [self.loop_a, self.loop_b].into_iter().flatten() {
                if t >= start && t <= start + span {
                    fill_rect(&p, Rect::from_min_max(Pos2::new(at(t) - 1.0, top + 2.0), Pos2::new(at(t) + 1.0, bar.max.y - 2.0)), lc);
                }
            }
            // saved loops: named bands along the foot, above the zoom keys; ones that overlap stack in lanes (three at
            // most, then the lane that ends first takes it); click one to loop it. Short of room, a thin line each
            let mut bands: Vec<(Rect, usize, String)> = Vec::new();
            let foot = bar.max.y - 27.0;
            let mut lanes_used = 0usize;
            if let Some(list) = tid.filter(|id| !self.is_demo(*id)).and_then(|id| self.store.sections.get(&id)) {
                let mut order: Vec<usize> = (0..list.len()).collect();
                order.sort_by(|x, y| list[*x].a.total_cmp(&list[*y].a));
                let mut ends: Vec<f32> = Vec::new();
                for i in order {
                    let sc = &list[i];
                    let lane = match ends.iter().position(|e| *e <= sc.a + 0.01) {
                        Some(l) => l,
                        None if ends.len() < 3 => {
                            ends.push(0.0);
                            ends.len() - 1
                        }
                        None => ends.iter().enumerate().min_by(|x, y| x.1.total_cmp(y.1)).map_or(0, |x| x.0),
                    };
                    ends[lane] = ends[lane].max(sc.b);
                    if sc.b < start || sc.a > start + span {
                        continue;
                    }
                    let (x0, x1) = (at(sc.a), at(sc.b).max(at(sc.a) + 2.0));
                    if !roomy {
                        fill_rect(&p, Rect::from_min_max(Pos2::new(x0, inn.max.y - 3.0), Pos2::new(x1, inn.max.y)), ink.gamma_multiply(0.6));
                        continue;
                    }
                    lanes_used = lanes_used.max(lane + 1);
                    let y1 = foot - lane as f32 * 14.0;
                    let r = Rect::from_min_max(Pos2::new(x0, y1 - 12.0), Pos2::new(x1, y1));
                    fill_rect(&p, r, glass.gamma_multiply(0.7));
                    fill_rect(&p, r, ink.gamma_multiply(0.2));
                    fill_rect(&p, Rect::from_min_max(r.min, Pos2::new(r.min.x + 2.0, r.max.y)), ink.gamma_multiply(0.85));
                    let name = if sc.name.is_empty() { "Loop".to_string() } else { sc.name.clone() };
                    if r.width() > 26.0 {
                        crate::font::keep_caps(|| {
                            let lab = crate::font::fit(&name, 0.8, r.width() - 9.0);
                            ptext(&p.with_clip_rect(r), Pos2::new(r.min.x + 5.0, r.center().y), Align::Min, &lab, 0.8, ink);
                        });
                    }
                    bands.push((r, i, format!("{}  {} - {} · Click to loop", name, fmt_t(sc.a), fmt_t(sc.b))));
                }
            }
            for (r, i, tip) in bands {
                let h = ui.interact(r, ui.id().with(("wv_band", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
                if h.hovered() {
                    p.rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, ink));
                }
                if h.clicked() {
                    acts.push(Action::GoSection(i));
                }
            }
            // the line where you are, with a dark edge so it shows over the song (glowing a little on Hardware's amp)
            if amp && !studio {
                p.rect_filled(Rect::from_min_max(Pos2::new(at(shown) - 3.0, top + 2.0), Pos2::new(at(shown) + 3.0, bar.max.y - 2.0)), 2.0, egui::Color32::from_rgba_premultiplied(60, 46, 26, 0));
            }
            fill_rect(&p, Rect::from_min_max(Pos2::new(at(shown) - 2.5, top + 2.0), Pos2::new(at(shown) + 2.5, bar.max.y - 2.0)), glass.gamma_multiply(0.85));
            fill_rect(
                &p,
                Rect::from_min_max(Pos2::new(at(shown) - 1.0, top + 2.0), Pos2::new(at(shown) + 1.0, bar.max.y - 2.0)),
                ink,
            );
            let readout_txt = format!("{} / {}", fmt_t(shown), fmt_time(dur));
            ptext(&p, Pos2::new(bar.max.x - 8.0, top + 8.0), Align::Max, &readout_txt, 1.0, if amp { label_ink } else { pal().ink });
            // time marks along the top, as close as the zoom allows (a second, a tenth of one...)
            let step = [0.1f32, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0]
                .into_iter()
                .find(|s| span / s <= 9.0)
                .unwrap_or(600.0);
            let mut t = (start / step).ceil() * step;
            // (no labels under the time readout in the corner)
            let readout = bar.max.x - 8.0 - crate::font::text_w(&readout_txt, 1.0) - 40.0;
            while t <= start + span + 1e-3 {
                let x = at(t);
                fill_rect(&p, Rect::from_min_max(Pos2::new(x, top + 2.0), Pos2::new(x + 1.0, top + 7.0)), if amp { label_ink.gamma_multiply(0.7) } else { pal().ink });
                if x < readout {
                    let (m, s) = ((t / 60.0).floor() as u32, t % 60.0);
                    let lab = if step < 1.0 { format!("{}:{:04.1}", m, s) } else { format!("{}:{:02}", m, s.round() as u32) };
                    let lw = crate::font::text_w(&lab, 0.7);
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(x + 1.5, top + 2.0), Vec2::new(lw + 4.0, 10.0)),
                        1.0,
                        if amp && studio { crate::studio::scr() } else { egui::Color32::from_black_alpha(190) },
                    );
                    ptext(&p, Pos2::new(x + 3.0, top + 7.0), Align::Min, &lab, 0.7, label_ink);
                }
                t += step;
            }
            for (v, lab) in [(self.loop_a, "A"), (self.loop_b, "B")] {
                if let Some(t) = v.filter(|t| *t >= start && *t <= start + span) {
                    // (a short waveform: just the letter, clear of the zoom keys along its foot)
                    if inn.height() < 70.0 {
                        ptext(&p, Pos2::new(at(t) + 4.0, inn.min.y + 5.0), Align::Min, lab, 1.0, lc);
                        continue;
                    }
                    let txt = format!("{} {}", lab, fmt_t(t));
                    let w = crate::font::text_w(&txt, 0.8) + 10.0;
                    let x = if lab == "A" { at(t) - 1.0 } else { at(t) - w + 1.0 };
                    let r = Rect::from_min_size(Pos2::new(x, top + 2.0), Vec2::new(w, 13.0));
                    p.rect_filled(r, 1.0, lc);
                    ptext(&p, r.center(), Align::Center, &txt, 0.8, lc_fg);
                }
            }
            if let (Some(a), Some(b), true) = (self.loop_a, self.loop_b, roomy) {
                let (xa, xb) = (at(a), at(b));
                let txt = format!("{:.1} s", b - a);
                let w = crate::font::text_w(&txt, 0.9) + 12.0;
                if xb - xa > w + 8.0 {
                    let y = foot - lanes_used as f32 * 14.0 - 10.0;
                    let r = Rect::from_center_size(Pos2::new((xa + xb) / 2.0, y), Vec2::new(w, 15.0));
                    p.rect_filled(r, 2.0, glass.gamma_multiply(0.85));
                    ptext(&p, r.center(), Align::Center, &txt, 0.9, ink);
                }
            }
            // zoomed: a scrollbar along the bottom to move through the song (drag it, or click where to look)
            if self.wv_zoom > 1.0 && !strip_on {
                let track = Rect::from_min_max(Pos2::new(inn.min.x, bar.max.y - 7.0), Pos2::new(inn.max.x, bar.max.y - 3.0));
                let r = ui
                    .interact(track.expand2(Vec2::new(0.0, 4.0)), ui.id().with("wv_scroll"), Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .tip("Scroll through the song");
                fill_rect(&p, track, pal().ink.gamma_multiply(0.15));
                let w = (track.width() * span / dur1).max(14.0);
                let x0 = track.min.x + (track.width() - w) * (start / (dur1 - span).max(0.001));
                let thumb = Rect::from_min_size(Pos2::new(x0, track.min.y - 1.0), Vec2::new(w, track.height() + 2.0));
                fill_rect(&p, thumb, if r.hovered() || r.dragged() { pal().ink } else { pal().ink2 });
                if let Some(pp) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
                    let frac = ((pp.x - track.min.x - w / 2.0) / (track.width() - w).max(1.0)).clamp(0.0, 1.0);
                    self.wv_start = frac * (dur1 - span).max(0.0);
                    self.wv_free = true;
                    self.wv_free_t = ui.input(|i| i.time);
                }
            }
            // zoom buttons, over the waveform's corner (they take effect from the next frame)
            let zoom_by = |me: &mut Self, by: f32| {
                let frac = ((shown - start) / span).clamp(0.0, 1.0);
                me.wv_zoom = (me.wv_zoom * by).clamp(1.0, 400.0);
                me.wv_start = shown - frac * dur1 / me.wv_zoom;
                me.wv_free = false;
            };
            let (w1, w2, w3) = (chip_w("-"), chip_w("+"), chip_w("FIT"));
            // bookmarks: + MARK drops one where the song is; right-click it for the colour they get
            if let Some(id) = tid.filter(|id| !self.is_demo(*id)) {
                let w4 = chip_w("+ MARK");
                let mb = crate::chip(ui, chip_at(w1 + w2 + w3 + 9.0, w4), "+ MARK", false, "wv_mark").tip(
                    format!("{} · Right-click for color", self.bound_tip("Add bookmark", &[crate::prefs::Cmd::Bookmark])),
                );
                if mb.clicked() {
                    self.add_mark(id, shown);
                }
                let one = self.mark_col;
                mb.context_menu(|ui| {
                    if menu_item(ui, if one.is_none() { "* Random Colors" } else { "  Random Colors" }) {
                        self.mark_col = None;
                        self.dirty = true;
                        ui.close_menu();
                    }
                    crate::views::dim_line(ui, "OR ALL ONE COLOR", 1.0, pal().dim);
                    if let Some(c) = mark_swatches(ui, one) {
                        self.mark_col = Some(c);
                        self.dirty = true;
                        ui.close_menu();
                    }
                    if self.store.marks.get(&id).is_some_and(|m| !m.is_empty()) && menu_item(ui, "Remove This Song's Bookmarks") {
                        self.store.marks.remove(&id);
                        self.store_dirty = true;
                        ui.close_menu();
                    }
                });
                // each bookmark: a line in its colour and a numbered flag along the bottom
                let marks = self.store.marks.get(&id).cloned().unwrap_or_default();
                let mut drop = None;
                let mut recolour = None;
                let mut rename = None;
                // (where each row of flags ends so far: a flag that would land on the one before drops a row)
                let mut row_end = [f32::MIN; 2];
                for (k, m) in marks.iter().enumerate() {
                    if m.t < start || m.t > start + span {
                        continue;
                    }
                    let col = egui::Color32::from_rgb(m.col[0], m.col[1], m.col[2]);
                    let x = at(m.t);
                    fill_rect(
                        &p,
                        Rect::from_min_max(Pos2::new(x - 1.0, top + 12.0), Pos2::new(x + 1.0, bar.max.y - 2.0)),
                        col,
                    );
                    // a short flag (the number, or the name cut to fit, never past the next bookmark); the whole
                    // name is in its tip
                    let next_x = marks.get(k + 1).map_or(inn.max.x, |n| at(n.t));
                    let room = (next_x - x - 3.0).clamp(14.0, 70.0);
                    let full = if m.name.is_empty() { (k + 1).to_string() } else { m.name.clone() };
                    // (as you typed it: capitals stay capitals)
                    let lab = crate::font::keep_caps(|| crate::font::fit(&full, 1.0, room - 8.0));
                    let fw = (crate::font::keep_caps(|| crate::font::text_w(&lab, 1.0)) + 8.0).min(room);
                    let row = if x >= row_end[0] { 0 } else { 1 };
                    row_end[row] = x + fw + 2.0;
                    let y = if roomy { top + 18.0 } else { bar.max.y - 40.0 } + row as f32 * 15.0;
                    let flag = Rect::from_min_size(Pos2::new(x, y), Vec2::new(fw, 13.0));
                    p.rect_filled(flag, 1.0, col);
                    crate::font::keep_caps(|| ptext(&p, flag.center(), Align::Center, &lab, 1.0, egui::Color32::from_gray(12)));
                    let fr = ui
                        .interact(flag.expand(2.0), ui.id().with(("wv_bm", k)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .tip(mark_tip(m, k, &fmt_t(m.t)));
                    if fr.clicked() && ui.input(|i| i.modifiers.alt) {
                        drop = Some(k);
                    } else if fr.clicked() {
                        acts.push(Action::Seek(m.t));
                    }
                    fr.context_menu(|ui| {
                        if menu_item(ui, "Rename / Add a Note...") {
                            rename = Some(k);
                            ui.close_menu();
                        }
                        if let Some(c) = mark_swatches(ui, Some(m.col)) {
                            recolour = Some((k, c));
                            ui.close_menu();
                        }
                        if menu_item(ui, "Remove This Bookmark") {
                            drop = Some(k);
                            ui.close_menu();
                        }
                    });
                }
                // rename / a note: the BOOKMARKS tab, its note open to write in (its name is on its row)
                if let Some(k) = rename {
                    self.more = true;
                    self.mtab = 3;
                    if let Some(m) = marks.get(k) {
                        self.edit_mark(id, k, m, true);
                    }
                }
                if let Some(list) = self.store.marks.get_mut(&id) {
                    if let Some((k, c)) = recolour {
                        list[k].col = c;
                        self.store_dirty = true;
                    }
                    if let Some(k) = drop {
                        list.remove(k);
                        self.store_dirty = true;
                    }
                }
            }
            if crate::chip(ui, chip_at(0.0, w1), "-", false, "wv_out").tip("Zoom out").clicked() {
                zoom_by(self, 0.5);
            }
            if crate::chip(ui, chip_at(w1 + 3.0, w2), "+", false, "wv_in")
                .tip("Zoom in · Or scroll on the waveform")
                .clicked()
            {
                zoom_by(self, 2.0);
            }
            // the note view, on or off
            let nx = w1 + w2 + w3 + 12.0 + chip_w("+ MARK");
            if crate::chip(ui, chip_at(nx, chip_w("NOTES")), "NOTES", self.wv_notes, "wv_notes")
                .tip("Pitch view")
                .clicked()
            {
                self.wv_notes = !self.wv_notes;
                self.dirty = true;
            }
            if crate::chip(ui, chip_at(nx + chip_w("NOTES") + 3.0, chip_w("FOLLOW")), "FOLLOW", self.wv_follow, "wv_follow")
                .tip("Follow playhead · Off: page by page")
                .clicked()
            {
                self.wv_follow = !self.wv_follow;
                self.wv_free = false;
                self.dirty = true;
            }
            // FIT: the loop with a little either side; again (or with no loop) the whole song
            let fit_tip = if both { "Fit loop · Again for the whole song" } else { "Fit song" };
            if (self.wv_zoom > 1.0 || both) && crate::chip(ui, chip_at(w1 + w2 + 6.0, w3), "FIT", false, "wv_fit").tip(fit_tip).clicked() {
                match (self.loop_a, self.loop_b) {
                    (Some(a), Some(b)) if !(span <= (b - a) * 1.3 && a >= start && b <= start + span) => {
                        let sp = ((b - a) * 1.2).max(0.5);
                        self.wv_zoom = (dur1 / sp).clamp(1.0, 400.0);
                        self.wv_start = a - (b - a) * 0.1;
                        self.wv_free = true;
                        self.wv_free_t = ui.input(|i| i.time);
                    }
                    _ => {
                        self.wv_zoom = 1.0;
                        self.wv_start = 0.0;
                        self.wv_free = false;
                    }
                }
            }

            // shift + drag (or a drag with the right button) selects a loop; plain click / drag seeks. (A drag counts
            // from where the button went down: egui calls it a drag only some pixels on, past a marker's reach.)
            let pressed_at = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            if resp.drag_started_by(egui::PointerButton::Secondary) || (resp.drag_started() && shift) {
                if let Some(pp) = pressed_at {
                    self.sel_anchor = Some(time_at(pp.x));
                }
            }
            // a drag that starts on A or B moves that marker (ctrl + drag near one too); the pointer shows it can
            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            if self.marker_drag == 0 && !shift && resp.hovered() {
                if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                    if self.loop_end_at(pp.x, 7.0, at) != 0 {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                }
            }
            if resp.drag_started_by(egui::PointerButton::Primary) && !shift && !ctrl {
                if let Some(pp) = pressed_at {
                    self.marker_drag = self.loop_end_at(pp.x, 7.0, at);
                }
            }
            if resp.drag_started() && ctrl {
                if let Some(pp) = pressed_at {
                    self.marker_drag = self.loop_end_at(pp.x, 14.0, at);
                }
            }
            // shift + drag inside the loop slides the whole loop, keeping its length
            if resp.drag_started() && shift && !ctrl {
                if let (Some(a), Some(b), Some(pp)) = (self.loop_a, self.loop_b, pressed_at) {
                    let t = time_at(pp.x);
                    if t > a && t < b {
                        self.marker_drag = 3;
                        self.pan_off = t - a;
                        self.pan_len = b - a;
                        self.sel_anchor = None;
                    }
                }
            }
            if self.marker_drag != 0 {
                if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                    let t = time_at(pp.x);
                    if self.marker_drag == 3 {
                        let a = (t - self.pan_off).within(0.0, (dur - self.pan_len).max(0.0));
                        acts.push(Action::SetAAt(a));
                        acts.push(Action::SetBAt(a + self.pan_len));
                    } else {
                        self.loop_end_to(self.marker_drag, t, acts);
                    }
                }
                if resp.drag_stopped() {
                    self.marker_drag = 0;
                }
            } else if let Some(anc) = self.sel_anchor {
                if let Some(pp) = ui.input(|i| i.pointer.hover_pos()) {
                    let (x1, x2) = (at(anc), pp.x.within(inn.min.x, inn.max.x));
                    let (lo, hi) = if x1 < x2 { (x1, x2) } else { (x2, x1) };
                    fill_rect(
                        &p,
                        Rect::from_min_max(Pos2::new(lo, inn.min.y), Pos2::new(hi, inn.max.y)),
                        crate::skin::loop_col().gamma_multiply(0.3),
                    );
                }
                if resp.drag_stopped() {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        let t = time_at(pp.x);
                        let (a, b) = if anc < t { (anc, t) } else { (t, anc) };
                        if b - a > 0.3 {
                            acts.push(Action::SetAAt(a));
                            acts.push(Action::SetBAt(b));
                        }
                    }
                    self.sel_anchor = None;
                }
            } else if resp.clicked() && ctrl && both {
                // ctrl + click: the nearer end of the loop moves there (the song plays on)
                if let Some(pp) = resp.interact_pointer_pos() {
                    self.loop_end_to(0, time_at(pp.x), acts);
                }
            } else if resp.clicked() && ui.input(|i| i.modifiers.alt) {
                // alt + click: a bookmark there - or, on one, takes it away (the song plays on)
                if let (Some(id), Some(pp)) = (tid.filter(|id| !self.is_demo(*id)), resp.interact_pointer_pos()) {
                    let near = self.store.marks.get(&id).and_then(|l| l.iter().position(|m| (at(m.t) - pp.x).abs() <= 6.0));
                    match near {
                        Some(k) => {
                            if let Some(l) = self.store.marks.get_mut(&id) {
                                l.remove(k);
                            }
                            self.store_dirty = true;
                            self.set_note("BOOKMARK REMOVED");
                        }
                        None => self.add_mark(id, time_at(pp.x)),
                    }
                }
            } else {
                if resp.dragged() || resp.clicked() {
                    if let Some(pp) = resp.interact_pointer_pos() {
                        self.seek_drag = Some(time_at(pp.x));
                    }
                }
                if resp.drag_stopped() || resp.clicked() {
                    if let Some(t) = self.seek_drag.take() {
                        acts.push(Action::Seek(t));
                    }
                }
            }
            if self.sel_anchor.is_none() && self.marker_drag == 0 {
                crate::widgets::seek_label(ui, &resp, inn, 0.0, time_at);
            }
            if resp.secondary_clicked() {
                if let Some(pp) = resp.interact_pointer_pos() {
                    self.menu_t = time_at(pp.x);
                }
            }
            let (mt, lo, pr) = (self.menu_t, self.loop_on, self.practice);
            let mut mark_here = false;
            let mut draw_pick = None;
            resp.context_menu(|ui| {
                crate::loop_menu(ui, acts, mt, both, lo, pr);
                if menu_item(ui, &format!("Bookmark Here  {}", fmt_t(mt))) {
                    mark_here = true;
                    ui.close_menu();
                }
                crate::sub_menu(ui, "Draw the Song", |ui| {
                    for (i, name) in ["Bars", "Colored by Sound", "Blocks"].iter().enumerate() {
                        if menu_item(ui, &format!("{}{}", if draw as usize == i { "> " } else { "   " }, name)) {
                            draw_pick = Some(i as u8);
                            ui.close_menu();
                        }
                    }
                });
            });
            if let Some(d) = draw_pick {
                self.wv_draw = d;
                self.dirty = true;
            }
            if let Some(id) = tid.filter(|id| mark_here && !self.is_demo(*id)) {
                self.add_mark(id, mt);
            }
        } else {
            ptext(ui.painter(), bar.center(), Align::Center, "PLAY A TRACK TO START", 2.0, if amp { amber } else { pal().dim });
        }
    }

    /// The practice panel under its waveform: the tabs, the loop and speed tools (or the bigger tools), saved loops.
    pub(crate) fn practice_tools_rows(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, pos: f32, tid: Option<i64>, active: bool, both: bool) {
        // ---- the panel's tabs: the loop and speed tools first, then the bigger tools (TRAINER, PITCH & EAR, STEMS)
        let cur = if self.more { self.mtab as usize + 1 } else { 0 };
        // (short names, so the six fit on one row; centred over the tools under them, which are centred too)
        const TABS: [&str; 6] = ["LOOP", "TRAINER", "PITCH", "STEMS", "BOOKMARKS", "RECORD"];
        // (RECORD unplugged: its tab hidden, and a panel left on it opens on LOOP)
        let tabs: &[&str] = if crate::record_ui::RECORD_ON { &TABS } else { &TABS[..5] };
        let cur = if cur < tabs.len() {
            cur
        } else {
            self.more = false;
            0
        };
        let tw = tabs.iter().map(|n| text_w(n, 2.0) + 22.0).sum::<f32>() + 8.0;
        let room = ui.available_width();
        let picked = if crate::winamp_ui::chrome_on() && tw < room {
            ui.horizontal(|ui| {
                ui.add_space(((room - tw) / 2.0).floor());
                ui.allocate_ui(Vec2::new(tw, 40.0), |ui| tab_row(ui, tabs, cur)).inner
            })
            .inner
        } else {
            tab_row(ui, tabs, cur)
        };
        if let Some(i) = picked {
            self.more = i > 0;
            if i > 0 {
                self.mtab = (i - 1) as u8;
            }
        }
        ui.add_space(4.0);
        if self.more {
            self.more_tools(ui, acts);
            return;
        }

        // ---- A and B, then the loop's own buttons
        let a_txt = self.loop_a.map(fmt_t).unwrap_or_else(|| "-:--.-".to_string());
        let b_txt = self.loop_b.map(fmt_t).unwrap_or_else(|| "-:--.-".to_string());
        // three rows, each centred: A and B; the loop's buttons and moving about; the speed
        centered_row(ui, "ab_row", |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            crate::strip(ui, |ui| {
                if retro_btn_w(ui, "A", 34.0, false).tip(self.bound_tip("Set loop start", &[crate::prefs::Cmd::MarkA])).clicked() && active {
                    acts.push(Action::SetAAt(pos));
                }
                self.num_step(
                    ui,
                    acts,
                    F_LOOP_A,
                    78.0,
                    Knob::LoopA,
                    a_txt,
                    "Nudge loop start · Or type a time, like 1:23.5",
                );
            });
            divider(ui);
            crate::strip(ui, |ui| {
                if retro_btn_w(ui, "B", 34.0, false).tip(self.bound_tip("Set loop end", &[crate::prefs::Cmd::MarkB])).clicked() && active {
                    acts.push(Action::SetBAt(pos));
                }
                self.num_step(
                    ui,
                    acts,
                    F_LOOP_B,
                    78.0,
                    Knob::LoopB,
                    b_txt,
                    "Nudge loop end · Or type a time, like 2:05",
                );
            });
        });
        ui.add_space(6.0);
        centered_row(ui, "loop_btns", |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let ink = pal().ink;
            if crate::icon_btn_w(ui, &crate::IC_REW, false, ink, 34.0).tip(self.bound_tip("Back 2 seconds", &[crate::prefs::Cmd::Back2])).clicked() {
                acts.push(Action::SeekRel(-2.0));
            }
            if crate::icon_btn_w(ui, &crate::IC_PREV, false, ink, 34.0)
                .tip(self.bound_tip("Restart loop", &[crate::prefs::Cmd::ToA]))
                .clicked()
            {
                acts.push(Action::Seek(self.loop_a.unwrap_or(0.0)));
            }
            divider(ui);
            if crate::icon_btn_w(ui, &crate::IC_REP, self.loop_on && both, ink, 34.0).tip(self.bound_tip("Loop on/off", &[crate::prefs::Cmd::LoopToggle])).clicked() {
                acts.push(Action::LoopToggle);
            }
            if crate::icon_btn_w(ui, &crate::IC_X, false, ink, 34.0).tip("Clear loop").clicked() {
                acts.push(Action::LoopClear);
            }
            divider(ui);
            // the whole loop on to the next phrase, or back to the one before (same length)
            if crate::icon_btn_w(ui, &crate::IC_BACK, false, ink, 34.0).tip("Shift loop back").clicked()
                && both
            {
                acts.push(Action::ShiftLoop(false));
            }
            if crate::icon_btn_w(ui, &crate::IC_FWD, false, ink, 34.0)
                .tip("Shift loop forward")
                .clicked()
                && both
            {
                acts.push(Action::ShiftLoop(true));
            }
        });
        ui.add_space(6.0);
        self.speed_row(ui, acts);
        ui.add_space(14.0);

        // ---- saved loops for this track: which one is looping now (or that it isn't saved yet)
        if let (Some(a), Some(b), Some(id)) = (self.loop_a, self.loop_b, tid) {
            let saved = self
                .store
                .sections
                .get(&id)
                .and_then(|l| l.iter().find(|s| (s.a - a).abs() < 0.05 && (s.b - b).abs() < 0.05))
                .map(|s| s.name.to_uppercase());
            let what = match (&saved, self.loop_on) {
                (Some(n), true) => format!("LOOPING: {}", n),
                (Some(n), false) => format!("LOOP SET: {} (OFF)", n),
                (None, true) => "LOOPING, UNSAVED. NAME IT AND PRESS SAVE LOOP.".to_string(),
                (None, false) => "LOOP SET, OFF, UNSAVED".to_string(),
            };
            dim_line(ui, &what, 1.0, if saved.is_some() { pal().ink } else { pal().ink2 });
        }
        ui.horizontal_wrapped(|ui| {
            // the save button's real width; if the name box cannot keep a usable size, the button drops to the next line
            let bw = 10.0 + 18.0 + 8.0 + text_w("SAVE LOOP", 2.0) + 10.0;
            let w = (ui.available_width() - bw - 12.0).max(150.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
            let o = field(ui, &mut self.ed, F_SEC, &mut self.sec_name, rect, "Name this loop (bridge, head, lick)", false);
            if o.enter {
                acts.push(Action::SaveSection);
            }
            if crate::ibtn(ui, &crate::IC_BOOK, "SAVE LOOP", false).tip("Save A-B loop to this track").clicked() {
                acts.push(Action::SaveSection);
            }
        });
        self.saved_loops(ui, acts, tid);

        ui.add_space(6.0);
    }

    /// The speed: - / + a percent at a time (click the number to type any, 25 to 250), the usual speeds on the
    /// chevron. On every tab of the panel, so it's never a trip back to LOOP.
    pub(crate) fn speed_row(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        centered_row(ui, "speed_row", |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            label(ui, "SPEED", 0.0);
            // - / + for 1% at a time (click the number to type any, 25 to 250), and the usual speeds in a drop-down
            // from the chevron at the strip's end
            crate::strip(ui, |ui| {
                self.num_step(
                    ui,
                    acts,
                    F_SPEED,
                    64.0,
                    Knob::Speed,
                    format!("{}%", self.speed),
                    "Speed · Or type one, 25 to 250%",
                );
                let sp = retro_btn_w(ui, "", 30.0, false).tip("Speed presets");
                crate::chevron(ui.painter(), sp.rect.center(), 3.5, crate::key_text(false));
                let menu = ui.id().with("speed_menu");
                if sp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(menu));
                }
                egui::popup::popup_below_widget(ui, menu, &sp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.set_min_width(110.0);
                    for pct in [25u32, 30, 40, 50, 60, 70, 75, 80, 85, 90, 95, 100, 110, 125, 150] {
                        let mark = if self.speed == pct { "> " } else { "   " };
                        if menu_item(ui, &format!("{}{}%", mark, pct)) {
                            acts.push(Action::Speed(pct));
                        }
                    }
                });
            });
        });
    }

    /// The practice panel's saved loops of this song, by group: click one to loop it; right-click to rename it, add a
    /// note, put it in a group or delete it (asked first).
    pub(crate) fn saved_loops(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, tid: Option<i64>) {
        let Some(id) = tid.filter(|id| !self.is_demo(*id)) else { return };
        let secs: Vec<crate::store::Section> = self.store.sections.get(&id).cloned().unwrap_or_default();
        if secs.is_empty() {
            label(ui, "SAVED LOOPS OF THIS TRACK SHOW UP HERE", 300.0);
            return;
        }
        // groups in the order they first appear, loops with no group first
        let mut groups: Vec<String> = vec![String::new()];
        for s in &secs {
            if !groups.contains(&s.group) {
                groups.push(s.group.clone());
            }
        }
        let mut named: Vec<String> = self.store.groups();
        for g in groups.iter().filter(|g| !g.is_empty()) {
            if !named.contains(g) {
                named.push(g.clone());
            }
        }
        for g in &groups {
            let members: Vec<usize> = (0..secs.len()).filter(|i| secs[*i].group == *g).collect();
            if members.is_empty() {
                continue;
            }
            let noted: Vec<bool> = members.iter().map(|&i| !secs[i].note.trim().is_empty()).collect();
            // (the group's name before its first loops; the rest of the group lines up after it)
            let mut lab_w = 0.0;
            for (n, run) in note_runs(&noted).into_iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    if !g.is_empty() {
                        if n == 0 {
                            let x0 = ui.cursor().min.x;
                            label(ui, &g.to_uppercase(), (text_w(&g.to_uppercase(), 1.0) + 16.0).min(160.0));
                            lab_w = ui.cursor().min.x - x0;
                        } else {
                            ui.add_space(lab_w - 6.0);
                        }
                    }
                    for &i in &members[run.clone()] {
                        self.loop_pill(ui, acts, id, i, &secs[i], &named);
                    }
                });
                if run.len() == 1 && noted[run.start] {
                    let i = members[run.start];
                    if note_under(ui, &secs[i].note, lab_w + 10.0).clicked() {
                        self.edit_loop(id, i, &secs[i], true);
                    }
                }
                if self.edit_in_practice && self.clip_edit.is_some_and(|(lid, k)| lid == id && members[run.clone()].contains(&k)) {
                    self.loop_editor(ui, acts);
                }
            }
        }
        if let Some((_, i)) = self.loop_ask.filter(|(lid, _)| *lid == id) {
            ui.horizontal_wrapped(|ui| {
                let name = secs.get(i).map(|s| s.name.to_uppercase()).unwrap_or_default();
                label(ui, &format!("DELETE {}?", name), (text_w(&name, 1.0) + 90.0).min(320.0));
                if retro_btn(ui, "DELETE", false).clicked() {
                    acts.push(Action::DeleteSection(i));
                    self.loop_ask = None;
                }
                if retro_btn(ui, "CANCEL", false).clicked() {
                    self.loop_ask = None;
                }
            });
        }
    }

    /// One saved loop in the practice panel: a pill to play it, right-click to rename, note, group or delete it.
    pub(crate) fn loop_pill(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, id: i64, i: usize, s: &store::Section, named: &[String]) {
        {
            {
                {
                    let w = (text_w(&s.name, 2.0) + 20.0).clamp(44.0, 180.0);
                    let on = self.loop_on
                        && self.loop_a.is_some_and(|x| (x - s.a).abs() < 0.05)
                        && self.loop_b.is_some_and(|x| (x - s.b).abs() < 0.05);
                    let tip = if s.note.is_empty() {
                        format!("{} - {} · Right-click for more", fmt_t(s.a), fmt_t(s.b))
                    } else {
                        format!("{} - {} · Right-click to edit note", fmt_t(s.a), fmt_t(s.b))
                    };
                    let r = retro_btn_w(ui, &s.name, w, on).tip(tip);
                    if r.clicked() {
                        acts.push(Action::GoSection(i));
                    }
                    r.context_menu(|ui| {
                        if menu_item(ui, if s.note.is_empty() { "Rename / Add a Note..." } else { "Rename / Edit the Note..." }) {
                            self.edit_loop(id, i, s, true);
                            ui.close_menu();
                        }
                        for other in named.iter().filter(|o| **o != s.group) {
                            if menu_item(ui, &format!("Move to {}", other)) {
                                acts.push(Action::LoopGroup(id, i, other.clone()));
                                ui.close_menu();
                            }
                        }
                        if menu_item(ui, "Move to a New Group...") {
                            self.edit_loop(id, i, s, true);
                            self.clip_group = String::new();
                            self.ed.id = crate::tools::F_CLIP_GROUP;
                            self.ed.anchor = None;
                            ui.close_menu();
                        }
                        if !s.group.is_empty() && menu_item(ui, "Remove from Group") {
                            acts.push(Action::LoopGroup(id, i, String::new()));
                            ui.close_menu();
                        }
                        if menu_item(ui, "Delete This Loop...") {
                            self.loop_ask = Some((id, i));
                            ui.close_menu();
                        }
                    });
                }
            }
        }
    }

    /// Opens a loop's editor (its name, note and group), its note ready to write in; `in_practice`: in the practice
    /// panel, else on the LOOPS page.
    pub(crate) fn edit_loop(&mut self, id: i64, i: usize, s: &store::Section, in_practice: bool) {
        self.mark_edit = None;
        self.clip_edit = Some((id, i));
        self.edit_in_practice = in_practice;
        self.clip_name = s.name.clone();
        self.clip_note = s.note.clone();
        self.clip_group = s.group.clone();
        self.write_note();
    }

    /// Opens a bookmark's editor (its name and note), its note ready to write in.
    pub(crate) fn edit_mark(&mut self, id: i64, k: usize, m: &store::Bookmark, in_practice: bool) {
        self.clip_edit = None;
        self.mark_edit = Some((id, k));
        self.edit_in_practice = in_practice;
        self.clip_name = m.name.clone();
        self.clip_note = m.note.clone();
        self.write_note();
    }

    /// The note box takes the keys, the caret at its end.
    pub(crate) fn write_note(&mut self) {
        self.ed.id = crate::tools::F_CLIP_NOTE;
        self.ed.cur = self.clip_note.chars().count();
        self.ed.anchor = None;
    }

    /// Editing a loop: its name, a note, the group it's in (with this song's other groups to pick from).
    pub(crate) fn loop_editor(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let Some((id, i)) = self.clip_edit else { return };
        let o1 = field_row(
            ui,
            &mut self.ed,
            crate::tools::F_CLIP_NAME,
            "NAME",
            &mut self.clip_name,
            "funky riff, the lick at 2:10",
            None,
        );
        note_row(ui, &mut self.ed, crate::tools::F_CLIP_NOTE, &mut self.clip_note, "what it is, what to work on");
        let o3 = field_row(
            ui,
            &mut self.ed,
            crate::tools::F_CLIP_GROUP,
            "GROUP",
            &mut self.clip_group,
            "solo licks, head, comping (empty: none)",
            None,
        );
        let mut groups: Vec<String> = self.store.groups();
        for s in self.store.sections.get(&id).into_iter().flatten() {
            if !s.group.is_empty() && !groups.contains(&s.group) {
                groups.push(s.group.clone());
            }
        }
        let mut done = o1.enter || o3.enter || save_keys(ui);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.0);
            for g in &groups {
                if retro_btn(ui, &crate::font::as_label(g), *g == self.clip_group).tip("Put in this group").clicked() {
                    self.clip_group = g.clone();
                }
            }
            if retro_btn(ui, "SAVE", false).clicked() {
                done = true;
            }
            if retro_btn(ui, "CANCEL", false).clicked() {
                self.clip_edit = None;
                self.ed.id = 0;
            }
        });
        if done {
            acts.push(Action::EditLoop(id, i, self.clip_name.clone(), self.clip_note.clone(), self.clip_group.clone()));
            self.clip_edit = None;
            self.ed.id = 0;
        }
        ui.add_space(6.0);
    }

    /// BOOKMARKS: this song's bookmarks in time order - jump to one, name it, recolour or remove it.
    pub(crate) fn bookmarks_tab(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let Some(id) = self.cur_track().map(|t| t.id).filter(|id| !self.is_demo(*id)) else {
            crate::views::dim_line(ui, "PLAY A SONG TO BOOKMARK IT", 1.0, pal().dim);
            return;
        };
        let now = self.pos();
        if let Some(t) = self.cur_track() {
            let song = if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) };
            dim_line(ui, &format!("BOOKMARKS IN {}", song.to_uppercase()), 2.0, pal().ink);
        }
        centered_row(ui, "marks_add", |ui| {
            if retro_btn(ui, &format!("+ BOOKMARK AT {}", fmt_t(now)), false)
                .tip(format!("{} · Or Alt+click the waveform", self.bound_tip("Add bookmark", &[crate::prefs::Cmd::Bookmark])))
                .clicked()
            {
                self.add_mark(id, now);
            }
            let n = self.store.marks.get(&id).map_or(0, |l| l.len());
            if n > 0 && retro_btn(ui, "REMOVE ALL", false).tip("Remove all bookmarks").clicked() {
                self.store.marks.remove(&id);
                self.store_dirty = true;
            }
        });
        ui.add_space(4.0);
        let n = self.store.marks.get(&id).map_or(0, |l| l.len());
        if n == 0 {
            para(ui, "No bookmarks yet. Mark the spots you come back to, like the solo or a tricky bar.", pal().ink2);
            return;
        }
        let mut drop = None;
        let mut recolour = None;
        let mut nudge = None;
        for k in 0..n {
            let m = self.store.marks[&id][k].clone();
            let mut write = false;
            ui.horizontal(|ui| {
                let col = egui::Color32::from_rgb(m.col[0], m.col[1], m.col[2]);
                // its colour: right-click for another
                let (sw, sr) = ui.allocate_exact_size(Vec2::new(22.0, bh()), Sense::click());
                ui.painter().rect_filled(sw.shrink2(Vec2::new(2.0, 4.0)), 2.0, col);
                ptext(ui.painter(), sw.center(), Align::Center, &(k + 1).to_string(), 1.0, egui::Color32::from_gray(12));
                let note_item = if m.note.is_empty() { "Add a note..." } else { "Edit the note..." };
                sr.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Right-click for note and color").context_menu(|ui| {
                    if menu_item(ui, note_item) {
                        write = true;
                        ui.close_menu();
                    }
                    if let Some(c) = mark_swatches(ui, Some(m.col)) {
                        recolour = Some((k, c));
                        ui.close_menu();
                    }
                });
                // its time between arrows that move it a tenth of a second (a second with Shift)
                let step = if ui.input(|i| i.modifiers.shift) { 1.0 } else { 0.1 };
                if retro_btn_w(ui, "<", 22.0, false).tip("Move earlier · Shift: a second").clicked() {
                    nudge = Some((k, -step));
                }
                let tb = retro_btn_w(ui, &fmt_t(m.t), 70.0, false).tip("Jump here · Right-click for more");
                if tb.clicked() {
                    acts.push(Action::Seek(m.t));
                }
                tb.context_menu(|ui| {
                    if menu_item(ui, note_item) {
                        write = true;
                        ui.close_menu();
                    }
                    if menu_item(ui, "Remove This Bookmark") {
                        drop = Some(k);
                        ui.close_menu();
                    }
                });
                if retro_btn_w(ui, ">", 22.0, false).tip("Move later · Shift: a second").clicked() {
                    nudge = Some((k, step));
                }
                let w = (ui.available_width() - 40.0).clamp(80.0, 720.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
                let fid = 5000 + k as u32;
                if let Some(list) = self.store.marks.get_mut(&id) {
                    let o = field(ui, &mut self.ed, fid, &mut list[k].name, r, "Name it (solo, bridge, key change)", false);
                    if o.changed {
                        self.store_dirty = true;
                    }
                }
                if retro_btn_w(ui, "X", 28.0, false).tip("Remove bookmark").clicked() {
                    drop = Some(k);
                }
            });
            // its note under it, lined up with its name: a click edits it
            let indent = 22.0 + 22.0 + 70.0 + 22.0 + ui.spacing().item_spacing.x * 4.0 + 8.0;
            if !m.note.trim().is_empty() && note_under(ui, &m.note, indent).clicked() {
                write = true;
            }
            if write {
                self.edit_mark(id, k, &m, true);
            }
            if self.edit_in_practice && self.mark_edit == Some((id, k)) {
                self.mark_editor(ui, false);
            }
        }
        if let Some(list) = self.store.marks.get_mut(&id) {
            if let Some((k, c)) = recolour {
                list[k].col = c;
                self.store_dirty = true;
            }
            if let Some(k) = drop {
                list.remove(k);
                self.store_dirty = true;
            }
        }
        // (moved after the list is drawn, as it may change places; heard from its new spot)
        if let Some((k, by)) = nudge {
            let len = self.cur_track().map_or(0.0, |t| t.duration).max(self.track_len());
            if let Some(t) = self.nudge_mark(id, k, by, len) {
                acts.push(Action::Seek(t));
            }
        }
    }

    /// The practice panel's other tabs: TRAINER (0), PITCH (1), STEMS (2), BOOKMARKS (3).
    pub(crate) fn more_tools(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let tid = self.cur_track().map(|t| t.id);
        // what the tab is for, in a line; then the speed, the same on every tab
        let about = match self.mtab {
            0 => Some("Speeds the loop up as you get it, or takes it through all 12 keys"),
            1 => Some("Change the song's key, or tune an out-of-tune record to your instrument"),
            2 => Some("Split the song into parts: mute one to play it yourself, or solo it to hear it"),
            _ => None,
        };
        if let Some(a) = about {
            dim_centered(ui, a);
        }
        self.speed_row(ui, acts);
        ui.add_space(8.0);
        if self.mtab == 3 {
            self.bookmarks_tab(ui, acts);
            return;
        }
        if self.mtab == 4 {
            self.record_tab(ui, acts);
            return;
        }
        match self.mtab {
            0 => {
                // the count-off is its own thing: clicks before every pass of the loop, with or without the trainer
                centered_row(ui, "trainer_0", |ui| {
                    label(ui, "COUNT-OFF", 92.0);
                    let ci = crate::controls::count_in_words(self.count_in, self.bar_beats());
                    self.num_step(
                        ui,
                        acts,
                        crate::tools::F_COUNT_IN,
                        64.0,
                        Knob::CountIn,
                        ci,
                        "Count-off before each pass of the loop, a beat at a time · Type a number of beats, or 2 bars",
                    );
                    // the song's tempo the count-off clicks at: found by itself, or set here if that is wrong
                    ui.add_space(2.0);
                    label(ui, "BPM", 36.0);
                    let s = if self.bpm > 0 { self.bpm.to_string() } else { "---".to_string() };
                    self.num_step(
                        ui,
                        acts,
                        crate::tools::F_PR_BPM,
                        46.0,
                        Knob::Bpm,
                        s,
                        "Song tempo (detected) · Or type it",
                    );
                    if retro_btn_w(ui, "TAP", 52.0, false).tip("Tap tempo").clicked() {
                        acts.push(Action::TapTempo);
                    }
                });
                ui.add_space(8.0);
                centered_row(ui, "trainer_1", |ui| {
                    label(ui, "TRAIN", 56.0);
                    if retro_btn_w(ui, if self.trainer { "ON" } else { "OFF" }, 56.0, self.trainer)
                        .tip("Speed trainer")
                        .clicked()
                    {
                        acts.push(Action::Trainer);
                    }
                    if self.trainer {
                        lcd_box(ui, &format!("PASS {}/{}", self.passes, self.trainer_n), 100.0, pal().ink);
                        if self.trainer_keys {
                            lcd_box(ui, &format!("KEY {}/12", self.keys_done + 1), 90.0, pal().ink);
                        }
                    }
                });
                centered_row(ui, "trainer_2", |ui| {
                    label(ui, "THEN", 60.0);
                    if retro_btn(ui, "FASTER", !self.trainer_keys).tip("Speed up after each set").clicked() {
                        acts.push(Action::TrainerKeys(false));
                    }
                    if retro_btn(ui, "UP A 4TH - 12 KEYS", self.trainer_keys)
                        .tip("Move up a 4th after each set, through all 12 keys")
                        .clicked()
                    {
                        acts.push(Action::TrainerKeys(true));
                    }
                });
                let keys = self.trainer_keys;
                centered_row(ui, "trainer_3", |ui| {
                    label(ui, "EVERY", 60.0);
                    self.num_step(
                        ui,
                        acts,
                        F_TR_LOOPS,
                        44.0,
                        Knob::Loops,
                        self.trainer_n.to_string(),
                        "Passes before the next step",
                    );
                    label(ui, "LOOPS", 56.0);
                    // (through the keys the speed stays put: nothing to step)
                    if !keys {
                        self.num_step(
                            ui,
                            acts,
                            F_TR_STEP,
                            52.0,
                            Knob::Step,
                            format!("+{}%", self.trainer_step),
                            "Speed increase per step",
                        );
                    }
                });
                dim_centered(
                    ui,
                    if keys {
                        "UP A 4TH EACH TIME, AT THE SPEED ABOVE, TILL ALL 12 KEYS ARE DONE"
                    } else {
                        "STARTS AT THE SPEED ABOVE AND STOPS AT 100%"
                    },
                );
                ui.add_space(8.0);
                centered_row(ui, "trainer_4", |ui| {
                    if retro_btn_w(ui, if self.lib_hidden { "SHOW LIBRARY" } else { "HIDE LIBRARY" }, 130.0, self.lib_hidden)
                        .tip("Show or hide the library")
                        .clicked()
                    {
                        acts.push(Action::ToggleLibrary);
                    }
                });
            }
            1 => {
                // the pitch in two parts: the key (whole half steps) and the fine tuning (cents, -50 to +50)
                let key = (self.semis as f32 / 100.0).round() as i32;
                let fine = self.semis - key * 100;
                let rec_a = tid.and_then(crate::meta::get).and_then(|i| i.a4).unwrap_or(440.0);
                centered_row(ui, "pitch_0", |ui| {
                    label(ui, "KEY", 56.0);
                    if retro_btn_w(ui, "-", 28.0, false).tip("Down a half step · Same speed").clicked() {
                        acts.push(Action::Transpose(-100));
                    }
                    // half steps, to read or to type (+2, -3); Enter sets it
                    if self.ed.id != crate::tools::F_PITCH {
                        self.pitch_text = if key == 0 { "0".to_string() } else { format!("{:+}", key) };
                    }
                    let (pr, _) = ui.allocate_exact_size(Vec2::new(54.0, bh()), Sense::hover());
                    let o = field(ui, &mut self.ed, crate::tools::F_PITCH, &mut self.pitch_text, pr, "0", false);
                    if o.enter {
                        let s = self.pitch_text.trim().replace(' ', "");
                        if let Ok(x) = s.parse::<f32>() {
                            let want = ((x * 100.0).round() as i32 + fine).clamp(-1200, 1200);
                            acts.push(Action::Transpose(want - self.semis));
                        }
                        self.ed.id = 0;
                    }
                    if retro_btn_w(ui, "+", 28.0, false).tip("Up a half step · Same speed").clicked() {
                        acts.push(Action::Transpose(100));
                    }
                    label(ui, "HALF STEPS", 0.0);
                });
                centered_row(ui, "pitch_f", |ui| {
                    label(ui, "FINE", 56.0);
                    if retro_btn_w(ui, "-10", 40.0, false).tip("Down 10 cents").clicked() {
                        acts.push(Action::Transpose(-10));
                    }
                    // cents, to read or to type (15, -20), or the A to hear the record at (445hz)
                    if self.ed.id != crate::tools::F_PITCH_FINE {
                        self.pitch_fine_text = if fine == 0 { "0".to_string() } else { format!("{:+}", fine) };
                    }
                    let (pr, _) = ui.allocate_exact_size(Vec2::new(54.0, bh()), Sense::hover());
                    let o = field(ui, &mut self.ed, crate::tools::F_PITCH_FINE, &mut self.pitch_fine_text, pr, "0", false);
                    if o.enter {
                        let s = self.pitch_fine_text.trim().to_lowercase().replace(' ', "");
                        let want = if s.ends_with("hz") {
                            crate::meta::parse_hz(&s).map(|hz| crate::meta::cents_between(rec_a, hz).round() as i32)
                        } else {
                            s.trim_end_matches('c').parse::<f32>().ok().map(|c| key * 100 + c.round() as i32)
                        };
                        if let Some(w) = want {
                            acts.push(Action::Transpose(w.clamp(-1200, 1200) - self.semis));
                        }
                        self.ed.id = 0;
                    }
                    if retro_btn_w(ui, "+10", 40.0, false).tip("Up 10 cents").clicked() {
                        acts.push(Action::Transpose(10));
                    }
                    label(ui, "CENTS", 0.0);
                });
                ui.add_space(6.0);
                dim_centered(ui, "RECORD OUT OF TUNE WITH YOU? PRESS FIND, THEN MATCH");
                // the tuning: the A the record is at (found, or typed), the A you play at, and the shift between
                let cur_id = self.cur_track().map(|t| t.id);
                let rec_a = cur_id.and_then(crate::meta::get).and_then(|i| i.a4);
                let unclear = matches!(self.tuning, Some((id, _, conf)) if Some(id) == cur_id && conf < 0.0);
                let hz = |a: f32| if (a - a.round()).abs() < 0.05 { format!("{:.0}", a) } else { format!("{:.1}", a) };
                centered_row(ui, "pitch_t0", |ui| {
                    label(ui, "RECORD A =", 100.0);
                    if self.ed.id != crate::tools::F_REC_A {
                        self.rec_a_text = rec_a.map_or(String::new(), hz);
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, bh()), Sense::hover());
                    let o = field(ui, &mut self.ed, crate::tools::F_REC_A, &mut self.rec_a_text, r, "---", false);
                    if o.enter {
                        // a typed A (452), or nothing to forget it
                        if let Some(id) = cur_id {
                            let t = self.rec_a_text.trim().to_string();
                            if t.is_empty() {
                                crate::meta::set_a4(id, None);
                                self.store_dirty = true;
                            } else if let Some(a) = crate::meta::parse_hz(&t) {
                                crate::meta::set_a4(id, Some(a));
                                self.store_dirty = true;
                            }
                        }
                        self.ed.id = 0;
                    }
                    label(ui, "HZ", 28.0);
                    let find = if self.tuning_busy {
                        "LISTENING..."
                    } else if unclear {
                        "UNCLEAR: AGAIN"
                    } else {
                        "FIND"
                    };
                    if retro_btn_w(ui, find, if find == "FIND" { 60.0 } else { 130.0 }, false)
                        .tip("Detect the record's tuning · Or type it, like 452")
                        .clicked()
                    {
                        acts.push(Action::FindTuning);
                    }
                });
                centered_row(ui, "pitch_t1", |ui| {
                    label(ui, "YOUR A =", 100.0);
                    if self.ed.id != crate::tools::F_MY_A {
                        self.my_a_text = hz(self.my_a);
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, bh()), Sense::hover());
                    let o = field(ui, &mut self.ed, crate::tools::F_MY_A, &mut self.my_a_text, r, "440", false);
                    if o.enter {
                        if let Some(a) = crate::meta::parse_hz(&self.my_a_text) {
                            self.my_a = a;
                            self.dirty = true;
                        }
                        self.ed.id = 0;
                    }
                    label(ui, "HZ", 28.0);
                    match rec_a {
                        Some(a) => {
                            let c = crate::meta::cents_between(a, self.my_a).round() as i32;
                            let txt = if c == 0 { "IN TUNE".to_string() } else { format!("MATCH ({:+}c)", c) };
                            let tip = format!(
                                "Shift A = {} to A = {}  ({:+} cents)",
                                hz(a),
                                hz(self.my_a),
                                c
                            );
                            if retro_btn_w(ui, &txt, 124.0, self.semis == c).tip(&tip).clicked() {
                                acts.push(Action::Transpose(c - self.semis));
                            }
                        }
                        None => {
                            retro_btn_w(ui, "MATCH", 80.0, false).tip("Find or type the record's A first");
                        }
                    }
                });
                // what you hear now, in cents and in Hz
                let line = match rec_a {
                    Some(a) => format!(
                        "Now {:+}c: the record's A {} sounds at {} Hz",
                        self.semis,
                        hz(a),
                        hz(a * 2f32.powf(self.semis as f32 / 1200.0))
                    ),
                    None => format!("Now {:+}c. Type 445hz in Fine to hear the record at A = 445 Hz", self.semis),
                };
                dim_centered(ui, &line);
                ui.add_space(4.0);
                // back to the record's pitch, the ear mode and saving it
                centered_row(ui, "pitch_1", |ui| {
                    if self.semis != 0 {
                        if retro_btn(ui, "AS RECORDED", false).tip("Back to the record's own pitch").clicked() {
                            acts.push(Action::Transpose(-self.semis));
                        }
                        ui.add_space(8.0);
                    }
                    label(ui, "HEAR", 48.0);
                    if retro_btn_w(ui, CHAN_NAMES[self.chan as usize % 6], 100.0, self.chan != 0)
                        .tip("Which side of the mix you hear · Click for the next (No center takes out what's in the middle, often the vocal)")
                        .clicked()
                    {
                        acts.push(Action::Chan);
                    }
                });
            }
            _ => {
                let mut stem_note: Option<String> = None;
                let mut stem_files = None;
                // (the 6-part model, unless this computer only has the old 4-part one)
                let six = stems::uses_six();
                let demo = tid.is_some_and(|id| self.is_demo(id));
                // (how many parts the playing song is in: 0 not split)
                let parts = tid.filter(|id| !demo && stems::have_stems(*id)).map_or(0, stems::count);
                let split_tip = if six {
                    "Split into drums, bass, vocals, guitar, piano and other"
                } else {
                    "Split into drums, bass, vocals and other"
                };
                // a split or the tool's download going on; this song's place: splitting now, or waiting in line
                let busy = self.stem_busy != 0;
                let job_here = self.stem_busy == 2 && self.stem_job.as_ref().is_some_and(|j| Some(j.0.id) == tid);
                let waiting = self.stem_line.len();
                let in_line = self.stem_line.iter().position(|j| Some(j.0.id) == tid);
                // (under it: whose song is splitting when it isn't this one, its name as written, and how many wait)
                let job_note = match self.stem_job.as_ref().filter(|_| self.stem_busy == 2) {
                    Some(j) if !job_here && waiting > 0 => Some(format!("SPLITTING: {}   ·   {} waiting", j.0.title, waiting)),
                    Some(j) if !job_here => Some(format!("SPLITTING: {}", j.0.title)),
                    Some(_) if waiting > 0 => Some(format!("{} WAITING", waiting)),
                    _ => None,
                };
                // the progress, Cancel, and (songs waiting) Clear Line
                let sb = self.stem_busy;
                let progress = |ui: &mut egui::Ui, acts: &mut Vec<Action>| {
                    if sb == 1 {
                        lcd_box(ui, &stems::stage_text(), 300.0, pal().ink2);
                    } else {
                        let (d, t) = (stems::DONE.load(Ordering::Relaxed), stems::TOTAL.load(Ordering::Relaxed));
                        lcd_box(ui, &format!("{} {}/{}", stems::stage_text(), d, t), 240.0, pal().ink2);
                        if retro_btn(ui, "CANCEL", false).tip("Stops this split · The songs in line go on").clicked() {
                            acts.push(Action::StemCancel);
                        }
                    }
                    if waiting > 0 && retro_btn(ui, "CLEAR LINE", false).tip("Takes the waiting songs out of the line").clicked() {
                        acts.push(Action::StemLineClear);
                    }
                };
                let mut drew_progress = false;
                centered_row(ui, "stems_0", |ui| {
                    label(ui, "STEMS", 56.0);
                    if demo {
                        // the tour's song shows the button you would see on any song not split yet
                        if retro_btn_w(ui, "SPLIT THIS TRACK", 190.0, false).tip(split_tip).clicked() {
                            self.set_note("NOT DURING THE TOUR");
                        }
                    } else if parts > 0 {
                        // (a song's stems stay in reach while another song splits, or this one gets guitar and piano)
                        for (i, name) in stems::NAMES.iter().enumerate().take(parts) {
                            let r = stem_btn(ui, i, self.stem_on[i]).tip(format!("{} · Click to {} · Right-click to solo", name, if self.stem_on[i] { "mute" } else { "unmute" }));
                            if r.clicked() {
                                acts.push(Action::StemToggle(i));
                            }
                            r.context_menu(|ui| {
                                if menu_item(ui, "Solo This Stem") {
                                    acts.push(Action::StemSolo(i));
                                    ui.close_menu();
                                }
                            });
                        }
                        if retro_btn_w(ui, "ALL", 44.0, false).clicked() {
                            acts.push(Action::StemAll);
                        }
                        // what they take on this computer
                        if let Some(id) = tid {
                            let (this, all) = stems::sizes(id);
                            stem_note = Some(format!("THIS SONG'S STEMS: {}   ALL STEMS: {}", cache::fmt_size(this), cache::fmt_size(all)));
                            // (not while guitar and piano are being added to them)
                            if !job_here {
                                stem_files = Some(id);
                            }
                        }
                    } else if job_here || sb == 1 {
                        progress(ui, acts);
                        drew_progress = true;
                    } else if let Some(k) = in_line {
                        // waiting its turn
                        let place = if k == 0 { "NEXT IN LINE".to_string() } else { format!("IN LINE: {} OF {}", k + 1, waiting) };
                        lcd_box(ui, &place, 240.0, pal().ink2);
                        if let Some(id) = tid {
                            if retro_btn(ui, "REMOVE", false).tip("Takes it out of the split line").clicked() {
                                acts.push(Action::StemUnline(id));
                            }
                        }
                    } else if !stems::tool_ready() {
                        if retro_btn_w(ui, "GET STEMS TOOL (150 MB)", 240.0, false)
                            .tip("One-time download · Splits songs into drums, bass, vocals, guitar, piano and other on this PC")
                            .clicked()
                        {
                            acts.push(Action::StemGet);
                        }
                    } else {
                        let len = self.track_len();
                        // (one splitting: this one waits its turn)
                        let tip = if busy { format!("{} · Splits after the songs ahead of it", split_tip) } else { split_tip.to_string() };
                        if retro_btn_w(ui, "SPLIT THIS TRACK", 190.0, false).tip(tip).clicked() {
                            acts.push(Action::StemSplit);
                        }
                        // what it will cost before you press it
                        let t = stems::time_guess(len, six);
                        let time = if t < 90 { format!("{} SEC", t.div_ceil(5) * 5) } else { format!("{} MIN", t.div_ceil(60)) };
                        stem_note = Some(format!("ABOUT {} AND {} ON DISK", time, cache::fmt_size(stems::size_guess(len, six))));
                    }
                });
                if let Some(t) = &stem_note {
                    dim_centered(ui, t);
                }
                // the split going on, when the row above shows something else
                if busy && !drew_progress {
                    centered_row(ui, "stems_busy", |ui| progress(ui, acts));
                }
                if let Some(t) = &job_note {
                    if waiting == 0 {
                        dim_centered(ui, t);
                    } else {
                        // a click on it: the songs waiting their turn, each one with Remove
                        use crate::font::{ptext_fit, spx, text_w, ui_scale};
                        let shown = if crate::winamp_ui::chrome_on() { crate::winamp_ui::caps_words(t) } else { t.clone() };
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0 * spx(1.5) + 8.0), Sense::hover());
                        let tw = text_w(&shown, 1.5).min(r.width() - 40.0);
                        let hit = Rect::from_center_size(r.center(), Vec2::new(tw + 34.0, r.height()));
                        let h = ui.interact(hit, ui.id().with("stem_line_btn"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("The songs waiting to split");
                        let col = if h.hovered() { pal().ink } else { pal().ink2 };
                        let c = Pos2::new(r.center().x - 8.0, r.center().y);
                        ptext_fit(ui.painter(), c, Align::Center, &shown, 1.5, r.width() - 40.0, col);
                        crate::chevron(ui.painter(), Pos2::new(c.x + tw / 2.0 + 12.0, c.y), 3.5, col);
                        let pop = ui.id().with("stem_line_pop");
                        // (BACKLINE_MENU=stemline: a test copy shows it open)
                        let pictured = std::env::var("BACKLINE_MENU").as_deref() == Ok("stemline") && !ui.memory(|m| m.is_popup_open(pop));
                        if h.clicked() || pictured {
                            ui.memory_mut(|m| m.toggle_popup(pop));
                        }
                        egui::popup_below_widget(ui, pop, &h, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                            let sc = ui_scale();
                            ui.set_min_width(360.0 * sc);
                            let line = |ui: &mut egui::Ui, text: &str, col: Color32| {
                                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(360.0 * sc), 7.0 * spx(1.5) + 8.0), Sense::hover());
                                ptext_fit(ui.painter(), Pos2::new(r.min.x + 8.0, r.center().y), Align::Min, text, 1.5, r.width() - 16.0, col);
                            };
                            let name = |t: &crate::Track, add: bool| {
                                let who = t.artists_text();
                                format!("{}{}{}", t.title, if who.is_empty() { String::new() } else { format!(" · {}", who) }, if add { " (guitar and piano)" } else { "" })
                            };
                            if let Some(j) = self.stem_job.as_ref().filter(|_| self.stem_busy == 2) {
                                line(ui, "SPLITTING NOW", pal().ink2);
                                line(ui, &name(&j.0, j.1), pal().ink);
                                ui.add_space(4.0);
                            }
                            line(ui, &format!("WAITING ({})", waiting), pal().ink2);
                            for (k, (t, add)) in self.stem_line.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if retro_btn(ui, "REMOVE", false).tip("Takes it out of the split line").clicked() {
                                        acts.push(Action::StemUnline(t.id));
                                    }
                                    line(ui, &format!("{}. {}", k + 1, name(t, *add)), pal().ink);
                                });
                            }
                            ui.add_space(4.0);
                            if retro_btn(ui, "CLEAR LINE", false).tip("Takes the waiting songs out of the line").clicked() {
                                acts.push(Action::StemLineClear);
                                ui.memory_mut(|m| m.close_popup());
                            }
                        });
                    }
                }
                // only the old 4-part model here: the upgrade to six (it replaces that one); a song already in four, with
                // the 6-part model here, gets guitar and piano taken out of its OTHER (its other stems stay as they are;
                // one splitting: it waits its turn)
                if !demo {
                    let upgrade = self.stem_busy == 0 && stems::only_four();
                    let add = !stems::only_four() && parts == 4 && stems::tool_ready() && !job_here;
                    if upgrade || add {
                        centered_row(ui, "stems_six", |ui| {
                            if let (Some(k), Some(id), false) = (in_line, tid, upgrade) {
                                // (waiting its turn)
                                let place = if k == 0 { "NEXT IN LINE".to_string() } else { format!("IN LINE: {} OF {}", k + 1, waiting) };
                                lcd_box(ui, &format!("GUITAR AND PIANO: {}", place), 330.0, pal().ink2);
                                if retro_btn(ui, "REMOVE", false).tip("Takes it out of the split line").clicked() {
                                    acts.push(Action::StemUnline(id));
                                }
                            } else if upgrade {
                                if retro_btn_w(ui, "UPGRADE TO 6 PARTS (136 MB)", 280.0, false)
                                    .tip("Adds guitar and piano stems · Replaces the 4-part model")
                                    .clicked()
                                {
                                    acts.push(Action::StemGet);
                                }
                            } else if retro_btn_w(ui, "ADD GUITAR AND PIANO", 210.0, false)
                                .tip("Takes them out of Other · Drums, bass and vocals stay as they are")
                                .clicked()
                            {
                                acts.push(Action::StemAddSix);
                            }
                        });
                    }
                }
                // this song's stem files: show them, save the loop as WAVs, or delete them (a second click to be sure)
                if let Some(id) = stem_files {
                    let sure_key = egui::Id::new("stem_del_sure");
                    let now = ui.input(|i| i.time);
                    let sure = ui.ctx().data(|d| d.get_temp::<(i64, f64)>(sure_key)).is_some_and(|(i, t)| i == id && now - t < 4.0);
                    centered_row(ui, "stems_files", |ui| {
                        if retro_btn_w(ui, "OPEN FOLDER", 130.0, false)
                            .tip("Show stem files")
                            .clicked()
                        {
                            acts.push(Action::StemOpen(id));
                        }
                        let text = if sure { "CLICK AGAIN TO DELETE" } else { "DELETE THESE STEMS" };
                        if retro_btn_w(ui, text, 210.0, sure)
                            .tip("Delete stems to free space (the song stays)")
                            .clicked()
                        {
                            if sure {
                                ui.ctx().data_mut(|d| d.remove::<(i64, f64)>(sure_key));
                                acts.push(Action::StemDelete(id));
                            } else {
                                ui.ctx().data_mut(|d| d.insert_temp(sure_key, (id, now)));
                            }
                        }
                    });
                    if sure {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    }
                }
            }
        }
    }

}
