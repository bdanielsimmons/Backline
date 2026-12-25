//! The tuner: its pill in the practice window's title strip (the left part turns the mic on or off; listening, it
//! shows the note heard) and its panel (the note and a needle, your A, and the strings: click one to hear its note
//! held). Declared in tools.rs and shares its helpers; the held note and the sums are in audio/tuner.rs, the mic in
//! audio/pitch.rs.

use super::*;
use crate::pitch::{self, Gate, Mic, Steady};
use crate::tuner as tn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// How close (cents) counts as in tune.
const IN_TUNE: f32 = 3.0;
/// How loud a note must be for the tuner to read it, and how sure the reading must be.
const GATE: Gate = Gate { gain: 2.0, rms: 0.003, yin: 0.2 };
/// How long the last note heard stays on show (dimmed) once it fades (seconds).
const LINGER: f64 = 1.5;

/// In tune: green, a deeper one on a light look so it reads; Studio draws everything in its screen's ink (in tune, the
/// note is inverted instead).
fn green() -> Color32 {
    if crate::studio::on() {
        return crate::studio::ink();
    }
    let (light, deep) = (Color32::from_rgb(56, 196, 90), Color32::from_rgb(24, 128, 56));
    let bg = pal().app_bg;
    if crate::skin::contrast(deep, bg) > crate::skin::contrast(light, bg) {
        deep
    } else {
        light
    }
}

/// The tuner as it runs.
#[derive(Default)]
pub(crate) struct Tuner {
    /// the mic, while listening
    mic: Option<Mic>,
    /// listening started by opening the panel (closing it stops it again)
    by_panel: bool,
    steady: Option<Steady>,
    /// when the mic was last looked at
    last_look: f64,
    /// the note heard now (MIDI at your A, steadied), and the last one heard and when
    heard: Option<f32>,
    last: Option<(f32, f64)>,
    /// the note held for you to tune to (as it sounds), and its off switch
    tone: Option<(i32, Arc<AtomicBool>)>,
    /// where the pill was drawn, and in which frame
    pub pill: Option<(u64, Rect)>,
}

/// What the tuner shows: the nearest note, how far off (cents), and whether it's being heard now.
struct Shown {
    note: i32,
    cents: f32,
    fresh: bool,
}

impl App {
    /// Listening on or off (not while a take is being recorded); `by_panel`: the panel opening started it.
    pub(crate) fn tuner_listen(&mut self, on: bool, by_panel: bool) {
        if on {
            if self.tn.mic.is_none() && self.rec_buf.is_none() {
                self.tn.mic = Some(Mic::open(self.rec_dev.clone()));
                self.tn.steady = Some(Steady::new(0.25));
                self.tn.by_panel = by_panel;
            }
        } else {
            self.tn.mic = None;
            self.tn.heard = None;
            self.tn.last = None;
            self.tn.by_panel = false;
        }
    }

    /// The note `m` (as it sounds) held for you, or let go if it's the one held; None lets go of any.
    fn tuner_tone(&mut self, m: Option<i32>) {
        let was = self.tn.tone.take();
        if let Some((_, stop)) = &was {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(m) = m.filter(|m| was.as_ref().is_none_or(|(w, _)| w != m)) {
            let (src, stop) = tn::Tone::new(tn::hz(m as f32, self.my_a));
            self.player.send(crate::player::Cmd::Drone(Box::new(src), 0.9));
            self.tn.tone = Some((m, stop));
        }
    }

    /// Each frame: the mic looked at every 35 ms while listening; the held note let go when the panel shuts, and the
    /// mic when the panel that started it shuts or the tuner can't be seen.
    pub(crate) fn tuner_tick(&mut self, ctx: &egui::Context) {
        let pill = self.tn.pill.is_some_and(|(f, _)| f + 1 >= ctx.cumulative_pass_nr());
        let tools = crate::practice_tools();
        if !self.tuner_open || !tools {
            if self.tn.tone.is_some() {
                self.tuner_tone(None);
            }
            if self.tn.mic.is_some() && (self.tn.by_panel || !pill || !tools) {
                self.tuner_listen(false, false);
            }
        }
        let Some(mic) = &self.tn.mic else { return };
        ctx.request_repaint_after(Duration::from_millis(35));
        let now = ctx.input(|i| i.time);
        if now - self.tn.last_look < 0.035 {
            return;
        }
        self.tn.last_look = now;
        let Some((frame, sr)) = mic.frame(GATE.gain) else { return };
        let raw = pitch::yin(&frame, sr, GATE).map(|f| tn::midi(f, self.my_a));
        let m = self.tn.steady.get_or_insert_with(|| Steady::new(0.25)).push(raw);
        self.tn.heard = m;
        if let Some(m) = m {
            self.tn.last = Some((m, now));
        }
    }

    /// A test copy's tuner hearing `m` (no mic).
    pub(crate) fn tuner_demo(&mut self, m: f32) {
        self.tn.heard = Some(m);
    }

    /// The note on show: the one heard, or the last one for a moment after.
    fn tuner_shown(&self, now: f64) -> Option<Shown> {
        let (m, fresh) = match (self.tn.heard, self.tn.last) {
            (Some(m), _) => (m, true),
            (None, Some((m, t))) if now - t < LINGER => (m, false),
            _ => return None,
        };
        let (note, cents) = tn::nearest(m);
        Some(Shown { note, cents, fresh })
    }

    /// A note's name as the instrument picked reads it (a Bb horn's concert Bb is its C).
    fn tuner_name(m: i32) -> &'static str {
        crate::esp_core::pc_name(m + crate::instrument::cur().chart())
    }

    /// The tuner as a small pill: the left part turns the mic on or off, the rest opens the tuner.
    pub(crate) fn tuner_pill(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        self.tn.pill = Some((ui.ctx().cumulative_pass_nr(), r));
        let on = self.tn.mic.is_some();
        let id = ui.id().with("tuner_pill");
        let split = r.min.x + r.height();
        let left = Rect::from_min_max(r.min, Pos2::new(split, r.max.y));
        let right = Rect::from_min_max(Pos2::new(split, r.min.y), r.max);
        let lr = ui
            .interact(left, id.with("mic"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(if on { "Stop listening" } else { "Listen with the mic" });
        let rr = ui.interact(right, id.with("open"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("Tuner");
        let p = ui.painter().clone();
        pill_face(&p, r, self.tuner_open, lr.hovered() || rr.hovered());
        let now = ui.input(|i| i.time);
        let shown = self.tuner_shown(now);
        let col = match &shown {
            Some(s) if s.cents.abs() <= IN_TUNE => green(),
            Some(_) => pal().ink,
            None => pal().ink2,
        };
        let col = if shown.as_ref().is_some_and(|s| !s.fresh) { col.gamma_multiply(0.5) } else { col };
        let mic = Rect::from_center_size(left.center() + Vec2::new(2.0, 0.0), Vec2::splat(r.height() * 0.5));
        let mic_col = if on {
            pal().red
        } else if lr.hovered() {
            pal().ink
        } else {
            pal().ink2
        };
        crate::vicon::named(&p, mic, "mic", mic_col);
        let fork = Rect::from_center_size(Pos2::new(right.min.x + 9.0, right.center().y), Vec2::splat(r.height() * 0.5));
        crate::vicon::named(&p, fork, "fork", pal().ink2);
        let words = Rect::from_min_max(Pos2::new(fork.max.x + 2.0, r.min.y), r.max);
        if words.width() >= 36.0 {
            match &shown {
                Some(s) => pill_words(&p, words, &format!("{} {:+.0}", Self::tuner_name(s.note), s.cents), "", col),
                None => pill_words(&p, words, "TUNER", "", pal().ink),
            }
        }
        if lr.clicked() {
            self.tuner_listen(!on, false);
        }
        if rr.clicked() {
            acts.push(Action::TunerPanel);
        }
    }

    /// The tuner's panel: listen and your A along the top, the note and its needle, the strings under.
    pub(crate) fn tuner_box(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        float_panel(ui, "TUNER", |ui| {
            let w = (ui.ctx().screen_rect().width() - 48.0).clamp(300.0, 460.0);
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            let on = self.tn.mic.is_some();
            ui.horizontal_wrapped(|ui| {
                let tip = if on { "Stop listening" } else { "Listen with the mic" };
                if icon_pill(ui, "mic", if on { "LISTENING" } else { "LISTEN" }, 124.0, on).tip(tip).clicked() {
                    self.tuner_listen(!on, false);
                }
                ui.add_space(6.0);
                label(ui, "A =", 30.0);
                let a = self.my_a.round() as u32;
                let tip = "The A you tune to (440 is standard)";
                if let Some(v) = self.step_u32(ui, F_TUNER_A, a, 380, 500, 52.0, a.to_string(), tip) {
                    self.my_a = v as f32;
                    self.dirty = true;
                    // (a note held moves with it)
                    if let Some(m) = self.tn.tone.as_ref().map(|t| t.0) {
                        self.tuner_tone(None);
                        self.tuner_tone(Some(m));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ibutton(ui, "close", "Close", false).clicked() {
                        acts.push(Action::TunerPanel);
                    }
                });
            });
            let now = ui.input(|i| i.time);
            self.tuner_needle(ui, w, now);
            self.tuner_strings(ui, w, now);
        });
    }

    /// The note heard, big, how far off it is, and the needle over a quarter tone either side.
    fn tuner_needle(&mut self, ui: &mut egui::Ui, w: f32, now: f64) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 112.0), Sense::hover());
        let p = ui.painter();
        let shown = self.tuner_shown(now);
        let ok = shown.as_ref().is_some_and(|s| s.cents.abs() <= IN_TUNE);
        let dim = shown.as_ref().is_some_and(|s| !s.fresh);
        let fade = |c: Color32| if dim { c.gamma_multiply(0.45) } else { c };
        let cx = rect.center().x;
        let err = self.tn.mic.as_ref().map(|m| m.err()).unwrap_or_default();
        match &shown {
            Some(s) => {
                let mut col = fade(if ok { green() } else { pal().ink });
                if ok && crate::studio::on() {
                    // (Studio: in tune, the note in the glass's colour on a block of ink, as its keys go when on)
                    let nw = text_w(Self::tuner_name(s.note), 5.0);
                    let block = Rect::from_center_size(Pos2::new(cx, rect.min.y + 26.0), Vec2::new(nw + 24.0, 44.0));
                    p.rect_filled(block, 0.0, col);
                    col = crate::studio::scr();
                }
                ptext(p, Pos2::new(cx, rect.min.y + 26.0), Align::Center, Self::tuner_name(s.note), 5.0, col);
                let c = s.cents.round() as i32;
                let words = if ok { "In tune".to_string() } else { format!("{:+} cents", c) };
                ptext(p, Pos2::new(cx, rect.min.y + 58.0), Align::Center, &words, 1.4, fade(if ok { green() } else { pal().ink2 }));
            }
            None => {
                ptext(p, Pos2::new(cx, rect.min.y + 26.0), Align::Center, "-", 5.0, pal().dim);
                let words = if !err.is_empty() {
                    let e = err.to_lowercase();
                    e[..1].to_uppercase() + &e[1..]
                } else if self.tn.mic.is_some() {
                    "Play a note".to_string()
                } else {
                    "Listen, or pick a note to hear".to_string()
                };
                let col = if err.is_empty() { pal().ink2 } else { pal().red };
                crate::font::ptext_fit(p, Pos2::new(cx, rect.min.y + 58.0), Align::Center, &words, 1.4, w - 20.0, col);
            }
        }
        // the scale: 50 cents either side, a tick every 10, the in-tune zone in the middle
        let sw = (w - 70.0).min(380.0);
        let sr = Rect::from_center_size(Pos2::new(cx, rect.min.y + 86.0), Vec2::new(sw, 10.0));
        let zone = IN_TUNE / 50.0 * sw;
        let zr = Rect::from_center_size(sr.center(), Vec2::new(zone, sr.height()));
        if crate::studio::on() {
            // (Studio: the track faint ink in a line of ink, square, the zone solid)
            p.rect_filled(sr, 0.0, crate::studio::ghost());
            p.rect_filled(zr, 0.0, crate::studio::dim());
            p.rect_stroke(sr, 0.0, (1.0_f32, crate::studio::ink()));
        } else {
            p.rect_filled(sr, 5.0, pal().display);
            p.rect_filled(zr, 2.0, green().gamma_multiply(0.35));
        }
        for k in -5i32..=5 {
            let x = cx + k as f32 / 10.0 * sw;
            let long = k == 0 || k.abs() == 5;
            let col = if k == 0 { green() } else { pal().ink2 };
            p.line_segment([Pos2::new(x, sr.max.y + 3.0), Pos2::new(x, sr.max.y + if long { 9.0 } else { 6.0 })], (1.0_f32, col));
        }
        ptext(p, Pos2::new(sr.min.x - 8.0, sr.center().y), Align::Max, "flat", 1.2, pal().dim);
        ptext(p, Pos2::new(sr.max.x + 8.0, sr.center().y), Align::Min, "sharp", 1.2, pal().dim);
        if let Some(s) = &shown {
            let x = cx + s.cents.clamp(-50.0, 50.0) / 100.0 * sw;
            let col = fade(if ok { green() } else { pal().ink });
            p.rect_filled(Rect::from_center_size(Pos2::new(x, sr.center().y), Vec2::new(4.0, sr.height() + 12.0)), 2.0, col);
        }
    }

    /// The strings of the instrument picked (or the twelve notes, for one without): click one to hear its note held,
    /// again to stop it; the one you're playing is marked under it.
    fn tuner_strings(&mut self, ui: &mut egui::Ui, w: f32, now: f64) {
        let inst = crate::instrument::cur();
        let strs = tn::strings(inst.name);
        let mut notes: Vec<i32> = if strs.is_empty() { tn::twelve(inst.lo, inst.hi).to_vec() } else { strs.to_vec() };
        if strs.is_empty() {
            // (C to B as the instrument reads them)
            notes.sort_by_key(|m| (m + inst.chart()).rem_euclid(12));
        }
        let held = self.tn.tone.as_ref().map(|t| t.0);
        let shown = self.tuner_shown(now).filter(|s| s.fresh);
        let playing = shown.as_ref().and_then(|s| {
            if strs.is_empty() {
                notes.iter().position(|&n| (n - s.note).rem_euclid(12) == 0)
            } else {
                tn::string_of(strs, s.note)
            }
        });
        let ok = shown.as_ref().is_some_and(|s| s.cents.abs() <= IN_TUNE);
        // (six to a row at most)
        let per = notes.len().min(6);
        let gap = 6.0;
        let bw = ((w - gap * (per - 1) as f32) / per as f32).min(64.0);
        // (the button scales what it's given)
        let sc = crate::font::ui_scale();
        let mut pick = None;
        for row in notes.chunks(per).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let total = bw * per as f32 + gap * (per - 1) as f32;
                ui.add_space(((w - total) / 2.0).max(0.0));
                for (k, &m) in row.1.iter().enumerate() {
                    let i = row.0 * per + k;
                    let on = held == Some(m);
                    let name = Self::tuner_name(m);
                    let tip = format!("{} {}{}", if on { "Stop" } else { "Play" }, name, (m + inst.chart()).div_euclid(12) - 1);
                    let r = retro_btn_w(ui, name, bw / sc, on).tip(&tip);
                    if playing == Some(i) {
                        let y = r.rect.max.y + 4.0;
                        let col = if ok { green() } else { pal().ink2 };
                        ui.painter().line_segment([Pos2::new(r.rect.min.x + 8.0, y), Pos2::new(r.rect.max.x - 8.0, y)], (2.0_f32, col));
                    }
                    if r.clicked() {
                        pick = Some(m);
                    }
                }
            });
        }
        if let Some(m) = pick {
            self.tuner_tone(Some(m));
        }
    }
}
