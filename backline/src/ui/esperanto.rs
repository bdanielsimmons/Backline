//! EAR > EAR AND VOICE: three drills of their own in the EAR page's menu, after an ear trainer app the owner uses.
//! EAR TRAINER: notes stacked over a root (or a chord, or the start of a scale) play; name them, sing them from
//! the root (the mic checks every note), or sing them back. HARMONY DRONE: a harmony rings like a drone; name it
//! (and its inversion), then see it on the staff, the neck, as an arpeggio and in piano hands. SING A PITCH: a
//! note shows; sing it and hold it, the tuner showing the way. Levels earn ranks over their last ten answers.
//! Each student (a name, for a teacher with several) keeps their own choices and records, in `store.esp`.
//! Each part is a file declared here: esp_trainer.rs, esp_drone.rs, esp_pitch.rs. The theory is in esp_core.rs, the drawings in esp_draw.rs, the sounds in audio/esp_sound.rs and the mic's
//! pitch in audio/pitch.rs.

use super::*;
use crate::esp_core::*;
use crate::esp_core::Rng;
use crate::esp_draw::{self as dr, PadState, StaffNote};
use crate::esp_sound::{self as snd, DroneCtl, Mix, Sound};
use crate::pitch::{self, Mic, Steady};
use crate::player::Cmd;
use crate::store::{EspState, EspStudent};
use std::sync::Arc;

#[path = "esp_trainer.rs"]
mod esp_trainer;
#[path = "esp_drone.rs"]
mod esp_drone;
#[path = "esp_pitch.rs"]
mod esp_pitch;

/// A button's tip with its key: its words in sentence case, then the key ("Replay  (Space)").
fn key_tip(label: &str, key: &str) -> String {
    let low = label.to_lowercase();
    let mut c = low.chars();
    let first: String = c.next().map(|f| f.to_uppercase().collect()).unwrap_or_default();
    format!("{}{}  ({})", first, c.as_str(), key)
}

/// What the practice diary calls this time (the EAR page's own).
const DIARY_LABEL: &str = "Ear training";
/// How close counts, by sensitivity 1 to 5: cents either side, and how long the trainer wants it held.
const SENS: [(f32, f32); 5] = [(50.0, 0.2), (35.0, 0.3), (25.0, 0.4), (15.0, 0.6), (8.0, 0.8)];
const SENS_NAMES: [&str; 5] = ["1 VERY EASY", "2 EASY", "3 MEDIUM", "4 STRICT", "5 PRO"];
const GATE_NAMES: [&str; 3] = ["SOFT", "MEDIUM", "LOUD"];
/// Voices: the lowest and highest note each sings (G2-E4, C3-A4, F3-D5, C4-A5).
const RANGES: [(&str, i32, i32); 4] = [("LOW (BASS / BARITONE)", 43, 64), ("TENOR", 48, 69), ("ALTO", 53, 74), ("HIGH (SOPRANO)", 60, 81)];
const INV_NAMES: [&str; 4] = ["Root position", "1st inversion", "2nd inversion", "3rd inversion"];

// ------------------------------------------------------------------ the state as it runs (not kept)

/// Something to do a moment from now (for the question it was set for).
#[derive(Clone)]
enum Ev {
    /// SING IT: the starting note, then listening
    StartNote,
    /// SING BACK: the melody's done, your turn
    YourTurn,
    /// SING A PITCH: the note's played, start listening
    PitchListen,
    /// SING A PITCH: the next note on its own
    PitchNext,
    Toast(String),
}

/// A trainer question: the root, the intervals over it, how many notes, up or down, the chord or scale it is.
#[derive(Clone)]
pub(crate) struct TQ {
    root: i32,
    ivs: Vec<i32>,
    count: usize,
    up: bool,
    chord: Option<usize>,
    scale: Option<usize>,
    answered: bool,
    revealed: bool,
    t0: f64,
    sang_all: bool,
}

impl TQ {
    /// An interval question (not a chord or a scale).
    fn iv_q(&self) -> bool {
        self.chord.is_none() && self.scale.is_none()
    }
}

/// Singing a question through: the notes to sing, the one you're on, how long it's been held.
struct Listen {
    seq: Vec<i32>,
    idx: usize,
    stable: usize,
    start: f64,
}

/// A drone question: the harmony, its root and inversion, the notes ringing (and how they were voiced: close,
/// spread or a guitar grip, and whether the grip's at the position asked); what was picked.
#[derive(Clone)]
pub(crate) struct DQ {
    id: usize,
    root: i32,
    inv: usize,
    notes: Vec<i32>,
    kind: u8,
    frets: Option<[i32; 6]>,
    in_pos: bool,
    answered: bool,
    right: bool,
    picked: Option<usize>,
    picked_inv: Option<usize>,
    stage_inv: bool,
}

/// A SING A PITCH note: which, when it started, how long it's been held in tune.
pub(crate) struct PQ {
    m: i32,
    t0: f64,
    done: bool,
    held: f32,
}

/// The big tuner's readings.
#[derive(Default, Clone)]
struct TunerNow {
    diff: Option<f32>,
    m: Option<f32>,
    sung: String,
    hold: Option<f32>,
}

#[derive(Default)]
pub(crate) struct Esp {
    rng: Option<Rng>,
    events: Vec<(f64, u64, Ev)>,
    qn: u64,
    // the trainer
    q: Option<TQ>,
    picked: Vec<i32>,
    pick: Option<usize>,
    result: Option<(String, bool)>,
    status: String,
    listen: Option<Listen>,
    mic_on: bool,
    mic: Option<Mic>,
    steady: Option<Steady>,
    trail: Vec<dr::TracePt>,
    words: Option<(String, Color32)>,
    words_at: f64,
    readout: String,
    tuner: TunerNow,
    centre: i32,
    rms: Option<f32>,
    quiet_until: f64,
    last_tick: f64,
    shown: f32,
    anim: Option<(f64, f32, f32)>,
    settings: bool,
    details: bool,
    reset_tap: Option<f64>,
    last_answer: Option<f64>,
    // the drone
    dq: Option<DQ>,
    drone: Option<Arc<DroneCtl>>,
    drone_end: Option<f64>,
    d_result: Option<(String, bool)>,
    d_prompt: String,
    // sing a pitch
    pq: Option<PQ>,
    last_m: Option<i32>,
    p_status: String,
    p_result: Option<(String, bool)>,
    p_trail: Vec<dr::TracePt>,
    p_set_at: f64,
}

/// Words as written (note names and degrees keep their case), wrapped to the width; `px` their size.
fn say(ui: &mut egui::Ui, text: &str, px: f32, col: Color32) {
    if text.is_empty() {
        return;
    }
    let w = ui.available_width() - 12.0;
    let lh = (crate::font::text_px(px) * 1.4).max(px * 8.0);
    crate::font::keep_caps(|| {
        for line in crate::font::wrap(text, px, w) {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), lh), Sense::hover());
            ptext(ui.painter(), Pos2::new(rect.min.x + 6.0, rect.center().y), Align::Min, &line, px, col);
        }
    });
}

/// A few words in a row, as wide as they are.
fn say_inline(ui: &mut egui::Ui, text: &str, col: Color32) {
    say_inline_h(ui, text, col, bh());
}

/// The same, as tall as the row's other things (`h`), so it sits on their middle.
fn say_inline_h(ui: &mut egui::Ui, text: &str, col: Color32, h: f32) {
    let px = 1.5;
    let (r, _) = ui.allocate_exact_size(Vec2::new(crate::font::text_w(text, px) + 4.0, h), Sense::hover());
    crate::font::keep_caps(|| ptext(ui.painter(), Pos2::new(r.min.x, r.center().y), Align::Min, text, px, col));
}

fn round1(x: f64) -> f32 {
    ((x * 10.0).round() / 10.0) as f32
}

fn push_cap<T>(v: &mut Vec<T>, x: T, cap: usize) {
    v.push(x);
    while v.len() > cap {
        v.remove(0);
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// How a level's answers so far read: its rank and share, how many of ten answered, or nothing yet.
fn badge(r: Option<Rank>) -> String {
    match r {
        Some(r) if r.tier >= 0 => format!("{} {}%", r.name.to_uppercase(), r.pct),
        Some(r) => format!("{} OF 10 ANSWERED", r.n),
        None => String::new(),
    }
}

/// The labels for intervals, as "show as" asks: intervals, scale degrees, letters or solfege, from this root.
#[derive(Clone, Copy)]
pub(crate) struct Lab {
    how: u8,
    root: i32,
}

impl Lab {
    fn lab(&self, i: i32, set: &[i32]) -> String {
        match self.how {
            3 => solf(i, set),
            2 => pc_name(self.root + i).to_string(),
            _ if i < 0 => format!("\u{2193}{}", self.lab(-i, &set.iter().map(|x| -x).collect::<Vec<_>>())),
            1 => deg(i, set),
            _ => iv_short(i),
        }
    }
    fn lab_set(&self, ivs: &[i32]) -> String {
        match self.how {
            3 => std::iter::once("Do".to_string()).chain(ivs.iter().map(|i| solf(*i, ivs))).collect::<Vec<_>>().join(" "),
            2 => std::iter::once(0).chain(ivs.iter().copied()).map(|i| pc_name(self.root + i).to_string()).collect::<Vec<_>>().join(" "),
            1 => std::iter::once("1".to_string())
                .chain(ivs.iter().map(|i| if *i < 0 { format!("\u{2193}{}", deg(-i, ivs)) } else { deg(*i, ivs) }))
                .collect::<Vec<_>>()
                .join(" "),
            _ => ivs.iter().map(|i| self.lab(*i, &[])).collect::<Vec<_>>().join(" "),
        }
    }
    /// For level names, stats and the weak list.
    fn lab_iv(&self, i: i32) -> String {
        if i < 0 {
            return format!("\u{2193}{}", self.lab_iv(-i));
        }
        if self.how == 1 {
            deg(i, &[])
        } else {
            iv_short(i)
        }
    }
}

impl App {
    // ------------------------------------------------------------------ where it is, students, settings

    /// The first of the three drills in EAR's menu (EAR TRAINER, then HARMONY DRONE, then SING A PITCH).
    pub(crate) fn esp_first() -> usize {
        crate::ear::DRILLS.iter().position(|d| d.key == "esp-trainer").unwrap_or(usize::MAX)
    }

    /// Which part is on screen (0 trainer, 1 drone, 2 sing a pitch), if one is.
    pub(crate) fn esp_part(&self) -> Option<usize> {
        if self.mode() != 0 || self.sec != Sec::Ear {
            return None;
        }
        let f = Self::esp_first();
        (self.ear.drill >= f && self.ear.drill < f + 3).then(|| self.ear.drill - f)
    }

    /// A player command the drills keep their key from while they're on screen (Space, Enter, the letters and
    /// numbers they answer with).
    pub(crate) fn esp_owns(&self, cmd: crate::prefs::Cmd) -> bool {
        if self.esp_part().is_none() {
            return false;
        }
        let key = crate::prefs::CMDS.iter().position(|c| c.cmd == cmd).and_then(|k| self.binds.get(k).copied().flatten());
        use egui::Key::*;
        matches!(key, Some(Space | Enter | R | Y | N | S | A | H | K | Num1 | Num2 | Num3 | Num4 | Num5 | Num6 | Num7 | Num8 | Num9))
    }

    /// Every frame: off the drills, the mic lets go and the drone fades.
    pub(crate) fn esp_watch(&mut self) {
        let here = self.esp_part();
        if here != Some(0) && here != Some(2) && self.esp.mic.is_some() {
            self.esp.listen = None;
            self.esp.mic = None;
        }
        if here != Some(1) {
            if let Some(c) = self.esp.drone.take() {
                c.stop(0.4);
            }
        }
        if here != Some(2) {
            if let Some(pq) = &mut self.esp.pq {
                pq.done = true;
            }
        }
    }

    fn esp_rng(&mut self) -> &mut Rng {
        self.esp.rng.get_or_insert_with(Rng::seeded)
    }

    /// Your choices and record (made, as "Me", the first time).
    fn esp_student(&mut self) -> &mut EspStudent {
        if self.store.esp.students.is_empty() {
            self.store.esp.students.push(EspStudent { id: format!("p{}", now_secs()), name: "Me".into(), created: now_secs(), s: EspState::default() });
            self.store.esp.cur = 0;
            self.store_dirty = true;
        }
        let cur = self.store.esp.cur.min(self.store.esp.students.len() - 1);
        &mut self.store.esp.students[cur]
    }

    fn es(&mut self) -> &mut EspState {
        &mut self.esp_student().s
    }

    /// The sound the trainer plays.
    fn esp_sound(&mut self) -> Sound {
        match self.es().sound {
            1 => Sound::Guitar,
            2 => Sound::Sine,
            _ => Sound::Piano,
        }
    }

    /// Notes to play, put together on a thread of their own: (note, start, length) in seconds. What's playing stops
    /// first. Returns when the last one ends.
    fn esp_play(&mut self, notes: Vec<(i32, f32, f32)>, sound: Sound, now: f64) -> f32 {
        let end = notes.iter().map(|n| n.1 + n.2).fold(0.0f32, f32::max);
        self.player.send(Cmd::StopOnce);
        let tx = self.player.sender();
        std::thread::spawn(move || {
            let mut m = Mix::new();
            for (n, t, d) in notes {
                m.tone(sound, n, t, d);
            }
            let _ = tx.send(Cmd::Once(m.done(), 0.9));
        });
        // (the mic doesn't count what it plays: it waits till it's done)
        self.esp.quiet_until = now + end as f64 + 0.1;
        end
    }

    /// The chime for an answer (unless they're off).
    fn esp_sfx(&mut self, right: bool) {
        if self.es().quiet {
            return;
        }
        let tx = self.player.sender();
        std::thread::spawn(move || {
            let _ = tx.send(Cmd::Once(snd::sfx(right), 0.8));
        });
    }

    /// An answer in any of the three (`part`): today's count, when, and the time since the last one to the practice
    /// diary.
    fn esp_day(&mut self, right: bool, now: f64, part: usize) {
        let date = crate::store::today_str();
        let s = self.es();
        let d = s.days.entry(date.clone()).or_insert((0, 0));
        d.1 += 1;
        if right {
            d.0 += 1;
        }
        let pd = &mut s.part_days.entry(date.clone()).or_insert([(0, 0); 3])[part.min(2)];
        pd.1 += 1;
        if right {
            pd.0 += 1;
        }
        s.last_at = now_secs();
        if let Some(t) = self.esp.last_answer {
            let gap = now - t;
            if gap > 0.0 && gap < 120.0 {
                *self.store.day_mut(&date).secs.entry(DIARY_LABEL.to_string()).or_insert(0) += gap.round() as u32;
            }
        }
        self.esp.last_answer = Some(now);
        self.store_dirty = true;
    }

    fn esp_later(&mut self, at: f64, ev: Ev) {
        let n = self.esp.qn;
        self.esp.events.push((at, n, ev));
    }

    /// The events whose time has come (for the question still on).
    fn esp_events(&mut self, now: f64, part: usize) {
        let due: Vec<(f64, u64, Ev)> = self.esp.events.iter().filter(|e| e.0 <= now).cloned().collect();
        self.esp.events.retain(|e| e.0 > now);
        for (_, n, ev) in due {
            if let Ev::Toast(t) = &ev {
                self.toast(t);
                continue;
            }
            if n != self.esp.qn {
                continue;
            }
            match (ev, part) {
                (Ev::StartNote, 0) => {
                    self.t_start_note(now);
                    if self.esp.mic_on {
                        self.t_listen(now);
                    }
                }
                (Ev::YourTurn, 0) => {
                    if self.esp.q.as_ref().is_some_and(|q| !q.answered && !q.revealed) && self.esp.mic_on {
                        self.t_listen(now);
                    }
                }
                (Ev::PitchListen, 2) => {
                    self.esp.steady = Some(Steady::new(0.2));
                }
                (Ev::PitchNext, 2) => self.p_next(now),
                _ => {}
            }
        }
    }

    /// The mic opened (not while a take is being recorded).
    fn esp_open_mic(&mut self) -> bool {
        if self.esp.mic.is_some() {
            return true;
        }
        if self.rec_buf.is_some() {
            return false;
        }
        self.esp.mic = Some(Mic::open(self.rec_dev.clone()));
        true
    }

    /// One look at the mic: the pitch heard (MIDI), or None. The level meter follows along.
    fn esp_hear(&mut self, now: f64) -> Option<f32> {
        let gate = pitch::GATES[(self.es().gate as usize).min(2)];
        let (frame, sr) = self.esp.mic.as_ref()?.frame(gate.gain)?;
        let r = pitch::rms(&frame);
        self.esp.rms = Some(r);
        if now < self.esp.quiet_until {
            return None;
        }
        pitch::yin(&frame, sr, gate).map(pitch::midi_of)
    }

    /// How close counts (half steps either side) and how many looks in tune hold a note in the trainer.
    fn esp_sens(&mut self) -> (f32, usize) {
        let k = (self.es().sens.clamp(1, 5) - 1) as usize;
        let (c, hold) = SENS[k];
        (c / 100.0, ((hold * 1000.0 / 35.0).round() as usize).max(3))
    }

    // ------------------------------------------------------------------ the menus in the drill's row

    /// The drill's own choices, in the EAR page's top row: the student, then the part's main menus, then SETTINGS.
    pub(crate) fn esp_options(&mut self, ui: &mut egui::Ui, part: usize) {
        self.esp_student();
        match part {
            // (the trainer's choices are its sentence)
            0 => return,
            1 => self.d_menus(ui),
            _ => self.p_menus(ui),
        }
        if retro_btn(ui, "SETTINGS", self.esp.settings).tip("More choices").clicked() {
            self.esp.settings = !self.esp.settings;
        }
    }

    /// A menu of a student's setting (an index); true when it changed.
    fn esp_menu(&mut self, ui: &mut egui::Ui, id: &str, title: &str, items: &[&str], get: fn(&EspState) -> u8, set: fn(&mut EspState, u8)) -> bool {
        let cur = (get(self.es()) as usize).min(items.len().saturating_sub(1));
        if let Some(k) = crate::dropdown(ui, id, title, items, cur, 0.0) {
            if k != cur {
                set(self.es(), k as u8);
                self.store_dirty = true;
                return true;
            }
        }
        false
    }

    /// A check box for a student's setting; true when it changed.
    fn esp_check(&mut self, ui: &mut egui::Ui, text: &str, tip: &str, get: fn(&EspState) -> bool, set: fn(&mut EspState, bool)) -> bool {
        let on = get(self.es());
        let r = check_box(ui, text, on);
        let r = if tip.is_empty() { r } else { r.tip(tip) };
        if r.clicked() {
            set(self.es(), !on);
            self.store_dirty = true;
            return true;
        }
        false
    }

    /// The KEY menu's choices: a new root each time, or a key.
    fn key_items() -> Vec<String> {
        std::iter::once("CHANGES EACH TIME".to_string()).chain(NOTE.iter().map(|n| format!("KEY OF {}", n.to_uppercase()))).collect()
    }

    // ------------------------------------------------------------------ the page

    /// The drill on screen: the settings if open, then the part.
    pub(crate) fn esp_view(&mut self, ui: &mut egui::Ui, part: usize) {
        let now = ui.input(|i| i.time);
        self.esp_student();
        self.esp_events(now, part);
        // the trainer: its choices as a sentence, the views as switches under it
        if part == 0 {
            ui.add_space(4.0);
            self.t_sentence(ui);
            ui.add_space(4.0);
            self.t_switches(ui);
            ui.add_space(6.0);
        }
        if self.esp.settings {
            match part {
                0 => self.t_settings(ui, now),
                1 => self.d_settings(ui, now),
                _ => self.p_settings(ui, now),
            }
            ui.add_space(8.0);
        }
        let keys = self.ed.id == 0 && !self.panel_open() && !ui.ctx().wants_keyboard_input();
        // (the trainer's level, as a keyboard)
        if part == 0 {
            self.t_level_keys(ui);
            ui.add_space(8.0);
        }
        match part {
            0 => self.t_view(ui, now, keys),
            1 => self.d_view(ui, now, keys),
            _ => self.p_view(ui, now, keys),
        }
        if !self.esp.events.is_empty() {
            let next = self.esp.events.iter().map(|e| e.0).fold(f64::MAX, f64::min);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((next - now).clamp(0.01, 5.0)));
        }
    }

    /// Two taps to do it: the first arms it for four seconds.
    fn esp_two_taps(tap: &mut Option<f64>, now: f64) -> bool {
        if tap.is_some_and(|t| now - t < 4.0) {
            *tap = None;
            true
        } else {
            *tap = Some(now);
            false
        }
    }

    // ================================================================== EAR TRAINER

    pub(crate) fn rank_key(s: &EspState, n: usize) -> String {
        let kind = if s.mode == 2 {
            format!("echo-{}", ["note", "interval", "triad", "seventh"][(s.echo as usize).min(3)])
        } else {
            ["intervals", "chords", "scales"][(s.kind as usize).min(2)].to_string()
        };
        let k = if Self::fixed_iv(s) { format!("f{}", s.key) } else { "m".into() };
        format!("{}:{}:{}", kind, k, n)
    }

    fn chord_pool(s: &EspState) -> Vec<usize> {
        let v: Vec<usize> = (0..CHORDS.len()).filter(|&k| s.groups[CHORDS[k].group]).collect();
        if v.is_empty() {
            (0..CHORDS.len()).filter(|&k| CHORDS[k].group == 0).collect()
        } else {
            v
        }
    }

    fn scale_pool(s: &EspState) -> Vec<usize> {
        let v: Vec<usize> = (0..SCALES.len()).filter(|&k| s.sgroups[SCALES[k].group]).collect();
        if v.is_empty() {
            (0..SCALES.len()).filter(|&k| SCALES[k].group == 0).collect()
        } else {
            v
        }
    }

    /// The singing menus shared by the trainer and SING A PITCH: how close counts, how loud you sing.
    fn esp_sing_menus(&mut self, ui: &mut egui::Ui) {
        self.esp_menu(ui, "esp_sens", "SENSITIVITY", &SENS_NAMES, |s| s.sens.clamp(1, 5) - 1, |s, v| s.sens = v + 1);
        self.esp_menu(ui, "esp_gate", "SINGING VOLUME", &GATE_NAMES, |s| s.gate, |s, v| s.gate = v);
    }

    // ---- singing it through

    // ================================================================== HARMONY DRONE

    // ================================================================== SING A PITCH

    /// A test copy on a drill (BACKLINE_ESP): "trainer" a question answered (one wrong pick), "drone" a harmony
    /// answered wrong with its views, "pitch" a note being sung, "record" a record to show in PROGRESS.
    pub(crate) fn esp_demo(&mut self, how: &str) {
        self.esp_student();
        let now = self.ctx.input(|i| i.time);
        self.esp.rng = Some(Rng(12345));
        match how {
            "trainer" | "trainer-sing" => {
                {
                    let s = self.es();
                    s.views = [true, true, true];
                    s.ilevel = 6;
                    s.notes = 1;
                    s.mode = if how == "trainer-sing" { 1 } else { 0 };
                    s.last20 = vec![1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1];
                    s.total = 12;
                    s.correct = 10;
                    s.rts = vec![2.1, 3.4, 1.9];
                    s.ranks.insert("intervals:m:7".into(), vec![1, 1, 1, 1, 0, 1, 1, 1, 1, 1]);
                }
                self.esp.qn += 1;
                self.esp.q = Some(TQ { root: 55, ivs: vec![4, 7], count: 3, up: true, chord: None, scale: None, answered: false, revealed: false, t0: now, sang_all: false });
                if how == "trainer" {
                    self.esp.picked = vec![3, 7];
                    self.t_record(false, now + 2.0);
                } else {
                    self.esp.mic_on = true;
                    self.esp.listen = Some(Listen { seq: vec![55, 59, 62], idx: 1, stable: 4, start: now });
                    self.esp.trail = (0..120).map(|k| (now - 4.0 + k as f64 * 0.035, Some(((k as f32) * 0.08).sin() * 0.6 - 0.2), k > 80)).collect();
                    self.esp.tuner = TunerNow { diff: Some(-0.2), m: Some(58.8), sung: "B3".into(), hold: Some(0.4) };
                    self.esp.readout = "B3".into();
                    self.esp.words = Some(("\u{2191} a little higher".into(), dr::note_col()));
                }
            }
            "drone" => {
                let id = HARM.iter().position(|h| h.id == "maj7").unwrap_or(0);
                {
                    let d = &mut self.es().drone;
                    d.level = 3;
                    d.inv = true;
                }
                let (notes, kind, frets, in_pos) = dr_build(&HARM[id], 50, 1, 0, 0, -1);
                self.esp.qn += 1;
                self.esp.dq = Some(DQ { id, root: 50, inv: 1, notes, kind, frets, in_pos, answered: false, right: false, picked: None, picked_inv: None, stage_inv: false });
                let wrong = HARM.iter().position(|h| h.id == "dom7").unwrap_or(0);
                self.d_finish(wrong, 1, now);
                self.player.send(Cmd::StopOnce);
            }
            "pitch" => {
                self.esp.pq = Some(PQ { m: 57, t0: now, done: false, held: 0.5 });
                self.esp.p_status = "Sing the note and hold it. The bar fills while you're in tune.".into();
                self.esp.tuner = TunerNow { diff: Some(0.12), m: Some(57.12), sung: "A3".into(), hold: Some(0.5) };
                self.esp.p_trail = (0..150).map(|k| (now - 5.0 + k as f64 * 0.035, Some(1.6 - k as f32 * 0.011), k > 120)).collect();
                self.es().pitch.per.insert("A3".into(), (3, 4));
                self.es().pitch.per.insert("C4".into(), (2, 2));
                self.es().pitch.last20 = vec![1, 1, 0, 1, 1, 1];
            }
            "record" => {
                let s = self.es();
                s.total = 40;
                s.correct = 31;
                s.last20 = vec![1; 16];
                s.last_at = now_secs();
                s.ranks.insert("intervals:m:5".into(), vec![1; 10]);
                s.per.insert("6".into(), (3, 7));
                let d = crate::store::today_str();
                s.days.insert(d, (18, 22));
            }
            _ => {}
        }
    }
}

/// A choice on the trainer's pad.
#[derive(Clone, Copy)]
pub(crate) enum PadItem {
    Iv(i32),
    Chord(usize),
    Scale(usize),
}

/// The notes in the order they play, each with its start and length (seconds): together (they all end at once),
/// or a fast or slow arpeggio up or down (a scale's notes played apart); the root first if asked.
fn schedule(midis: &[i32], style: u8, up: bool, detached: bool, delay: f32, root_first: Option<i32>) -> Vec<(i32, f32, f32)> {
    let t0 = 0.05 + delay;
    let sort = |v: &mut Vec<i32>| {
        v.sort();
        if !up {
            v.reverse();
        }
    };
    let order: Vec<i32> = match root_first.filter(|r| style != 0 && midis.contains(r)) {
        Some(r) => {
            let mut rest = midis.to_vec();
            if let Some(k) = rest.iter().position(|x| *x == r) {
                rest.remove(k);
            }
            sort(&mut rest);
            std::iter::once(r).chain(rest).collect()
        }
        None => {
            let mut v = midis.to_vec();
            sort(&mut v);
            v
        }
    };
    let gap = match style {
        1 => {
            if detached {
                0.24
            } else {
                0.17
            }
        }
        2 => 0.65,
        _ => 0.0,
    };
    let n = order.len();
    let total = gap * (n as f32 - 1.0).max(0.0) + 1.9;
    order
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let st = t0 + i as f32 * gap;
            let dur = if detached {
                if i + 1 == n {
                    1.4
                } else {
                    gap + 0.35
                }
            } else {
                total - i as f32 * gap
            };
            (*m, st, dur)
        })
        .collect()
}

/// The voicing split between two hands: under middle C left, the rest right, then evened out so neither hand
/// stretches past an octave when the other can take a note.
fn hands(notes: &[i32]) -> (Vec<i32>, Vec<i32>) {
    let mut lh: Vec<i32> = notes.iter().copied().filter(|m| *m < 60).collect();
    let mut rh: Vec<i32> = notes.iter().copied().filter(|m| *m >= 60).collect();
    if lh.is_empty() && !rh.is_empty() {
        lh.push(rh.remove(0));
    }
    if rh.is_empty() && lh.len() > 1 {
        rh = lh.split_off(1);
    }
    while rh.len() > 1 && rh[rh.len() - 1] - rh[0] > 12 && rh[0] - lh[0] <= 12 {
        lh.push(rh.remove(0));
    }
    while lh.len() > 1 && lh[lh.len() - 1] - lh[0] > 12 && (rh.is_empty() || rh[rh.len() - 1] - lh[lh.len() - 1] <= 12) {
        let x = lh.pop().unwrap();
        rh.insert(0, x);
    }
    (lh, rh)
}

/// The last answers as a row of dots (green right, red wrong; 20 places).
fn dots(ui: &mut egui::Ui, last20: &[u8]) {
    // (16 apart, closer when the room is narrow)
    let gap = ((ui.available_width() - 12.0) / 20.0).clamp(10.0, 16.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(20.0 * gap + 8.0, 18.0), Sense::hover());
    for k in 0..20 {
        let col = match last20.get(k) {
            Some(1) => dr::good(),
            Some(_) => dr::bad(),
            None => pal().groove,
        };
        ui.painter().circle_filled(Pos2::new(r.min.x + 10.0 + k as f32 * gap, r.center().y), (gap * 0.34).min(5.5), col);
    }
}

/// A note's name with its octave ("F#3", or with the signs) back to its pitch.
fn name_pitch(k: &str) -> Option<i32> {
    let mut ch = k.chars();
    let l = ch.next()?;
    let letter = LET.iter().position(|x| x.starts_with(l))? as i32;
    let rest: String = ch.collect();
    let (acc, oct) = if let Some(r) = rest.strip_prefix('\u{266F}').or_else(|| rest.strip_prefix('#')) {
        (1, r)
    } else if let Some(r) = rest.strip_prefix('\u{266D}').or_else(|| rest.strip_prefix('b')) {
        (-1, r)
    } else {
        (0, rest.as_str())
    };
    let o: i32 = oct.parse().ok()?;
    Some((o + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][letter as usize] + acc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_together_end_at_once_and_arpeggios_spread() {
        let t = schedule(&[60, 64, 67], 0, true, false, 0.0, Some(60));
        assert!(t.iter().all(|n| (n.1 + n.2 - (0.05 + 1.9)).abs() < 1e-4));
        let a = schedule(&[67, 60, 64], 2, false, false, 0.0, Some(60));
        assert_eq!(a.iter().map(|n| n.0).collect::<Vec<_>>(), vec![60, 67, 64]);
        assert!((a[1].1 - a[0].1 - 0.65).abs() < 1e-4);
    }

    #[test]
    fn hands_share_the_voicing() {
        assert_eq!(hands(&[36, 55, 59, 64]), (vec![36], vec![55, 59, 64]));
        assert_eq!(hands(&[60, 64, 67]), (vec![60], vec![64, 67]));
        assert_eq!(hands(&[40, 47, 52]), (vec![40], vec![47, 52]));
    }

    #[test]
    fn note_names_read_back() {
        assert_eq!(name_pitch("A3"), Some(57));
        assert_eq!(name_pitch("F\u{266F}3"), Some(54));
        assert_eq!(name_pitch("E\u{266D}4"), Some(63));
    }
}
