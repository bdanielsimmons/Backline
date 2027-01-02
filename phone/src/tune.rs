//! The TUNER, the desktop's (ui/tuner_ui.rs) on a phone: the mic hears you (audio/pitch.rs), the note and a needle
//! over a quarter tone either side, your A, and the strings: tap one to hear its note held, again to stop it. Its sums
//! and held note are the desktop's own (audio/tuner.rs). Along the top of Practice, as on the desktop's practice
//! window, the METRONOME's and the TUNER's keys (`tool_row`): they work with no song.

use crate::pitch::{self, Gate, Mic, Steady};
use crate::studio::{key, key_fg, light};
use crate::tuner as tn;
use crate::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// How close (cents) counts as in tune.
const IN_TUNE: f32 = 3.0;
/// How loud a note must be for the tuner to read it, and how sure the reading must be (the desktop's).
const GATE: Gate = Gate { gain: 2.0, rms: 0.003, yin: 0.2 };
/// How long the last note heard stays on show (dimmed) once it fades (seconds).
const LINGER: f64 = 1.5;
/// The instruments it has strings for (the desktop's list; the last, any of the twelve notes).
pub(crate) const INSTS: [&str; 6] = ["GUITAR", "BASS", "VIOLIN", "VIOLA", "CELLO", "ALL 12"];
/// The notes' names (the desktop's).
const NOTE: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
/// The mic's red while it listens (the RECORD tab's).
const RED: Color32 = Color32::from_rgb(230, 80, 70);

// The mic and the held note let go if the screens stop being drawn (the app behind the others: a phone stops drawing
// it at once, so the screens can't let go themselves): the last frame drawn while either is on (ms), the mic
// listening, the watch having let go of it, and the held note's off switch.
static FRAME_MS: AtomicU64 = AtomicU64::new(0);
static MIC_ON: AtomicBool = AtomicBool::new(false);
static CUT: AtomicBool = AtomicBool::new(false);
static HELD: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// How long without a frame before the watch lets go (ms).
const UNSEEN_MS: u64 = 3000;

fn now_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// A frame drawn with the mic or a note on; the first time, the watch starts (one, for good): no frame for a while,
/// and it lets go of both.
fn still_here() {
    FRAME_MS.store(now_ms(), Ordering::SeqCst);
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_millis(500));
            if now_ms().saturating_sub(FRAME_MS.load(Ordering::SeqCst)) <= UNSEEN_MS {
                continue;
            }
            if MIC_ON.swap(false, Ordering::SeqCst) {
                CUT.store(true, Ordering::SeqCst);
                crate::record::stop();
            }
            if let Some(stop) = HELD.lock().unwrap_or_else(|e| e.into_inner()).take() {
                stop.store(true, Ordering::Relaxed);
            }
        });
    });
}

/// The tuner as it runs.
#[derive(Default)]
pub(crate) struct Tuner {
    /// the mic, while listening
    mic: Option<Mic>,
    /// the phone asked whether Backline may use the mic: listening once it says yes
    waiting: bool,
    asked_at: f64,
    steady: Option<Steady>,
    /// when the mic was last looked at
    last_look: f64,
    /// the note heard now (MIDI at your A, steadied), and the last one heard and when
    heard: Option<f32>,
    last: Option<(f32, f64)>,
    /// the note held for you to tune to, and its off switch
    tone: Option<(i32, Arc<AtomicBool>)>,
    /// the frame Practice was last drawn in (out of sight, the mic and the held note are let go)
    pub seen: u64,
}

/// What the tuner shows: the nearest note, how far off (cents), and whether it's being heard now.
struct Shown {
    note: i32,
    cents: f32,
    fresh: bool,
}

fn name(m: i32) -> &'static str {
    NOTE[m.rem_euclid(12) as usize]
}

impl App {
    /// Listening on or off. Not while a take is being recorded (the one mic); the first time, the phone asks.
    pub(crate) fn tuner_listen(&mut self, on: bool) {
        if !on {
            MIC_ON.store(false, Ordering::SeqCst);
            self.tn.mic = None;
            self.tn.waiting = false;
            self.tn.heard = None;
            self.tn.last = None;
            return;
        }
        if self.tn.mic.is_some() {
            return;
        }
        if self.rec_buf.is_some() {
            self.set_note("The mic is recording a take");
            return;
        }
        if !crate::takes::mic_allowed() {
            self.tn.waiting = true;
            self.tn.asked_at = self.ctx.input(|i| i.time);
            crate::takes::ask_mic();
            return;
        }
        self.tn.waiting = false;
        still_here();
        CUT.store(false, Ordering::SeqCst);
        MIC_ON.store(true, Ordering::SeqCst);
        self.tn.mic = Some(Mic::open(None));
        self.tn.steady = Some(Steady::new(0.25));
    }

    /// The note `m` (as it sounds) held for you, or let go if it's the one held; None lets go of any.
    fn tuner_tone(&mut self, m: Option<i32>) {
        let was = self.tn.tone.take();
        if let Some((_, stop)) = &was {
            stop.store(true, Ordering::Relaxed);
        }
        *HELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(m) = m.filter(|m| was.as_ref().map_or(true, |(w, _)| w != m)) {
            let (src, stop) = tn::Tone::new(tn::hz(m as f32, self.my_a));
            still_here();
            *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(stop.clone());
            self.player.send(Cmd::Drone(Box::new(src), 0.9));
            self.tn.tone = Some((m, stop));
        }
    }

    /// Your A, moved (a note held moves with it).
    fn tuner_a(&mut self, a: f32) {
        self.my_a = a.clamp(380.0, 500.0);
        self.save_settings();
        if let Some(m) = self.tn.tone.as_ref().map(|t| t.0) {
            self.tuner_tone(None);
            self.tuner_tone(Some(m));
        }
    }

    /// Each frame: the mic looked at every 35 ms while listening. On another screen the mic stops, and the held
    /// note lets go once the tuner's panel shuts (the app behind the others: the watch, `still_here`).
    pub(crate) fn tuner_tick(&mut self, ctx: &egui::Context) {
        let in_sight = self.tn.seen + 2 >= ctx.cumulative_pass_nr();
        if self.tn.tone.is_some() && !(in_sight && self.tn_open) {
            self.tuner_tone(None);
        }
        if !in_sight && (self.tn.mic.is_some() || self.tn.waiting) {
            self.tuner_listen(false);
        }
        if self.tn.tone.is_some() {
            still_here();
            // (frames keep coming while a note is held, so the watch knows the app is still in front)
            ctx.request_repaint_after(Duration::from_millis(1000));
            // (the watch let go of it while the app was behind the others)
            if self.tn.tone.as_ref().is_some_and(|(_, stop)| stop.load(Ordering::Relaxed)) {
                self.tn.tone = None;
            }
        }
        let now = ctx.input(|i| i.time);
        if self.tn.waiting {
            if now - self.tn.asked_at > 0.5 {
                self.tn.asked_at = now;
                if crate::takes::mic_allowed() {
                    self.tuner_listen(true);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if self.tn.mic.is_some() {
            still_here();
            // (back from behind the others: the watch let go of the mic meanwhile)
            if CUT.swap(false, Ordering::SeqCst) {
                self.tuner_listen(false);
            }
        }
        let Some(mic) = &self.tn.mic else { return };
        ctx.request_repaint_after(Duration::from_millis(35));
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

    /// Along the top of Practice, as the desktop's pills: the METRONOME (its picture starts or stops it; beside it,
    /// its tempo and meter with a light on the beat, which opens it) and the TUNER (the mic listens or stops; beside
    /// it, the note heard with a light when it's in tune, which opens it).
    pub(crate) fn tool_row(&mut self, ui: &mut egui::Ui) {
        let (h, gap, mid, sq) = (40.0, 5.0, 10.0, 44.0);
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().clone();
        let gw = ((w - mid) / 2.0).floor();
        let font = egui::FontId::new(11.0 * studio::sc(), egui::FontFamily::Name("studio_mono".into()));
        let tw = |t: &str| p.ctx().fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x);
        let now = ui.input(|i| i.time);
        let (_, frac, muted) = self.metro_pos();
        let shown = self.tuner_shown(now);
        let listening = self.tn.mic.is_some() || self.tn.waiting;
        if self.mt.on {
            ui.ctx().request_repaint();
        }
        let mut hit = None;
        for k in 0..4 {
            let gx = r.min.x + if k < 2 { 0.0 } else { gw + mid };
            let kr = if k % 2 == 0 {
                Rect::from_min_size(Pos2::new(gx, r.min.y), Vec2::new(sq, h))
            } else {
                Rect::from_min_max(Pos2::new(gx + sq + gap, r.min.y), Pos2::new(gx + gw, r.max.y))
            };
            let resp = ui.interact(kr, ui.id().with(("tool_row", k)), Sense::click());
            let lit = match k {
                0 => self.mt.on,
                1 => self.mt_open,
                2 => listening,
                _ => self.tn_open,
            };
            key(&p, kr, lit, resp.is_pointer_button_down_on(), false);
            let fg = key_fg(lit);
            // (the words beside a light, shorter when the key is narrow, as with a bigger TEXT SIZE)
            let words = |long: String, short: String| if tw(&long) + 26.0 > kr.width() { short } else { long };
            match k {
                0 => {
                    let (iw, ih) = (IC_METRO[0].len() as f32 * 2.0, IC_METRO.len() as f32 * 2.0);
                    pixmap(&p, Pos2::new((kr.center().x - iw / 2.0).round(), (kr.center().y - ih / 2.0).round()), 2.0, &IC_METRO, fg);
                }
                1 => {
                    light(&p, Pos2::new(kr.min.x + 10.0, kr.center().y), self.mt.on && !muted && frac < 0.3, fg);
                    let t = words(format!("METRO {} {}/{}", self.mt_bpm, self.mt.beats, self.mt.unit), format!("{} {}/{}", self.mt_bpm, self.mt.beats, self.mt.unit));
                    p.text(Pos2::new(kr.min.x + 19.0, kr.center().y), egui::Align2::LEFT_CENTER, t, font.clone(), fg);
                }
                2 => {
                    crate::vicon::named(&p, Rect::from_center_size(kr.center(), Vec2::splat(20.0)), "mic", if listening { RED } else { fg });
                }
                _ => {
                    let ok = shown.as_ref().is_some_and(|s| s.fresh && s.cents.abs() <= IN_TUNE);
                    light(&p, Pos2::new(kr.min.x + 10.0, kr.center().y), ok, fg);
                    let t = match &shown {
                        Some(s) => words(format!("TUNER {} {:+.0}", name(s.note), s.cents), format!("{} {:+.0}", name(s.note), s.cents)),
                        None => "TUNER".to_string(),
                    };
                    let col = if shown.as_ref().is_some_and(|s| !s.fresh) { fg.gamma_multiply(0.5) } else { fg };
                    p.text(Pos2::new(kr.min.x + 19.0, kr.center().y), egui::Align2::LEFT_CENTER, t, font.clone(), col);
                }
            }
            if resp.clicked() {
                hit = Some(k);
            }
        }
        match hit {
            Some(0) => self.metro_toggle(),
            Some(1) => {
                self.mt_open = !self.mt_open;
                self.tn_open = false;
            }
            Some(2) => self.tuner_listen(!listening),
            Some(_) => {
                self.tn_open = !self.tn_open;
                self.mt_open = false;
                // (opened: it listens, as the desktop's panel does)
                if self.tn_open && !listening {
                    self.tuner_listen(true);
                }
            }
            None => {}
        }
    }

    /// The panel (in Practice, in place of the wave and the practice tools): listen and your A, the note and its
    /// needle, the strings, the instrument.
    pub(crate) fn tuner_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if retro_btn(ui, "CLOSE", false).clicked() {
                    self.tn_open = false;
                }
                crate::songs::heading(ui, "TUNER", ui.available_width());
            })
        });
        let now = ui.input(|i| i.time);
        egui::ScrollArea::vertical().id_salt("tuner_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
            let w = ui.available_width();
            // ---- listen, your A
            centered_row(ui, "tn_top", |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let on = self.tn.mic.is_some();
                let word = if on {
                    "LISTENING"
                } else if self.tn.waiting {
                    "ALLOW MIC"
                } else {
                    "LISTEN"
                };
                if retro_btn_w(ui, word, 104.0, on).clicked() {
                    self.tuner_listen(!(on || self.tn.waiting));
                }
                label(ui, "A =", 0.0);
                if retro_btn_w(ui, "-", 28.0, false).clicked() {
                    self.tuner_a(self.my_a.round() - 1.0);
                }
                lcd_box(ui, &(self.my_a.round() as i32).to_string(), 52.0, pal().ink);
                if retro_btn_w(ui, "+", 28.0, false).clicked() {
                    self.tuner_a(self.my_a.round() + 1.0);
                }
            });
            self.tuner_needle(ui, w, now);
            // ---- the strings (or the twelve notes): tap one to hear it
            let all12 = self.tn_inst as usize >= INSTS.len() - 1;
            section_header(ui, if all12 { "NOTES" } else { "STRINGS" });
            self.tuner_strings(ui, w, now);
            dim_centered(ui, "Tap one to hear its note, again to stop");
            // ---- the instrument
            section_header(ui, "INSTRUMENT");
            for row in 0..2 {
                let items: Vec<(&str, bool)> = (0..3).map(|k| (INSTS[row * 3 + k], self.tn_inst as usize == row * 3 + k)).collect();
                if let Some(k) = word_keys(ui, &format!("tn_inst{}", row), &items) {
                    self.tn_inst = (row * 3 + k) as u8;
                    self.tuner_tone(None);
                    self.save_settings();
                }
            }
            ui.add_space(16.0);
        });
    }

    /// The note heard, big, how far off it is, and the needle over a quarter tone either side (the desktop's, in
    /// Studio: in tune, the note inverted on a block of ink).
    fn tuner_needle(&mut self, ui: &mut egui::Ui, w: f32, now: f64) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 124.0), Sense::hover());
        let p = ui.painter();
        let shown = self.tuner_shown(now);
        let ok = shown.as_ref().is_some_and(|s| s.cents.abs() <= IN_TUNE);
        let dim = shown.as_ref().is_some_and(|s| !s.fresh);
        let fade = |c: Color32| if dim { c.gamma_multiply(0.45) } else { c };
        let cx = rect.center().x;
        let ink = studio::ink();
        let err = self.tn.mic.as_ref().map(|m| m.err()).unwrap_or_default();
        let note_y = rect.min.y + 30.0;
        match &shown {
            Some(s) => {
                let mut col = fade(ink);
                if ok {
                    let nw = text_w(name(s.note), 6.0);
                    let block = Rect::from_center_size(Pos2::new(cx, note_y), Vec2::new(nw + 28.0, 52.0));
                    p.rect_filled(block, 0.0, col);
                    col = studio::scr();
                }
                ptext(p, Pos2::new(cx, note_y), Align::Center, name(s.note), 6.0, col);
                let c = s.cents.round() as i32;
                let words = if ok { "In tune".to_string() } else { format!("{:+} cents", c) };
                ptext(p, Pos2::new(cx, rect.min.y + 68.0), Align::Center, &words, 1.6, fade(if ok { ink } else { pal().ink2 }));
            }
            None => {
                ptext(p, Pos2::new(cx, note_y), Align::Center, "-", 6.0, pal().dim);
                let words = if !err.is_empty() {
                    let e = err.to_lowercase();
                    e[..1].to_uppercase() + &e[1..]
                } else if self.tn.mic.is_some() {
                    "Play a note".to_string()
                } else if self.tn.waiting {
                    "Allow the microphone to tune by ear".to_string()
                } else {
                    "Listen, or tap a string to hear it".to_string()
                };
                let col = if err.is_empty() { pal().ink2 } else { RED };
                font::ptext_fit(p, Pos2::new(cx, rect.min.y + 68.0), Align::Center, &words, 1.6, w - 20.0, col);
            }
        }
        // the scale: 50 cents either side, a tick every 10, the in-tune zone in the middle
        let sw = (w - 116.0).min(380.0);
        let sr = Rect::from_center_size(Pos2::new(cx, rect.min.y + 98.0), Vec2::new(sw, 12.0));
        let zone = IN_TUNE / 50.0 * sw;
        let zr = Rect::from_center_size(sr.center(), Vec2::new(zone, sr.height()));
        p.rect_filled(sr, 0.0, studio::ghost());
        p.rect_filled(zr, 0.0, studio::dim());
        p.rect_stroke(sr, 0.0, (1.0_f32, ink));
        for k in -5i32..=5 {
            let x = cx + k as f32 / 10.0 * sw;
            let long = k == 0 || k.abs() == 5;
            p.line_segment([Pos2::new(x, sr.max.y + 3.0), Pos2::new(x, sr.max.y + if long { 10.0 } else { 6.0 })], (1.0_f32, if k == 0 { ink } else { pal().ink2 }));
        }
        ptext(p, Pos2::new(sr.min.x - 8.0, sr.center().y), Align::Max, "flat", 1.3, pal().dim);
        ptext(p, Pos2::new(sr.max.x + 8.0, sr.center().y), Align::Min, "sharp", 1.3, pal().dim);
        if let Some(s) = &shown {
            let x = cx + s.cents.clamp(-50.0, 50.0) / 100.0 * sw;
            p.rect_filled(Rect::from_center_size(Pos2::new(x, sr.center().y), Vec2::new(5.0, sr.height() + 14.0)), 0.0, fade(ink));
        }
    }

    /// The strings of the instrument picked (or the twelve notes), six to a row: tap one to hear its note held, again
    /// to stop it; the one you're playing is marked under it.
    fn tuner_strings(&mut self, ui: &mut egui::Ui, w: f32, now: f64) {
        let inst = INSTS[(self.tn_inst as usize).min(INSTS.len() - 1)];
        let strs = tn::strings(inst);
        let mut notes: Vec<i32> = if strs.is_empty() { tn::twelve(52, 82).to_vec() } else { strs.to_vec() };
        if strs.is_empty() {
            notes.sort_by_key(|m| m.rem_euclid(12));
        }
        let held = self.tn.tone.as_ref().map(|t| t.0);
        let shown = self.tuner_shown(now).filter(|s| s.fresh);
        let playing = shown.as_ref().and_then(|s| if strs.is_empty() { notes.iter().position(|&n| (n - s.note).rem_euclid(12) == 0) } else { tn::string_of(strs, s.note) });
        let ok = shown.as_ref().is_some_and(|s| s.cents.abs() <= IN_TUNE);
        let per = notes.len().min(6);
        let gap = 6.0;
        let bw = ((w - gap * (per - 1) as f32) / per as f32).min(64.0);
        // (the key scales what it's given)
        let sc = font::ui_scale();
        let mut pick = None;
        for (ri, row) in notes.chunks(per).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let total = bw * per as f32 + gap * (per - 1) as f32;
                ui.add_space(((w - total) / 2.0).max(0.0));
                for (k, &m) in row.iter().enumerate() {
                    let i = ri * per + k;
                    let r = retro_btn_w(ui, name(m), bw / sc, held == Some(m));
                    if playing == Some(i) {
                        let y = r.rect.max.y + 4.0;
                        let col = if ok { studio::ink() } else { pal().ink2 };
                        ui.painter().line_segment([Pos2::new(r.rect.min.x + 8.0, y), Pos2::new(r.rect.max.x - 8.0, y)], (3.0_f32, col));
                    }
                    if r.clicked() {
                        pick = Some(m);
                    }
                }
            });
            ui.add_space(4.0);
        }
        if let Some(m) = pick {
            self.tuner_tone(Some(m));
        }
    }
}
