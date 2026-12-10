//! EAR > ESPERANTO: three drills of their own in the EAR page's menu, after an ear trainer app the owner uses.
//! EAR TRAINER: notes stacked over a root (or a chord, or the start of a scale) play; name them, sing them from
//! the root (the mic checks every note), or sing them back. HARMONY DRONE: a harmony rings like a drone; name it
//! (and its inversion), then see it on the staff, the neck, as an arpeggio and in piano hands. SING A PITCH: a
//! note shows; sing it and hold it, the tuner showing the way. Levels earn ranks over their last ten answers.
//! Each student (a name, for a teacher with several) keeps their own choices and records, in `store.esp`.
//! The theory is in esp_core.rs, the drawings in esp_draw.rs, the sounds in audio/esp_sound.rs and the mic's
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
    // the students
    students: bool,
    new_name: String,
    rename: Option<(usize, String)>,
    del_tap: Option<(usize, f64)>,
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
struct Lab {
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

    /// The student practicing (one is made, "Me", the first time).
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

    /// An answer in any of the three: today's count, when, and the time since the last one to the practice diary.
    fn esp_day(&mut self, right: bool, now: f64) {
        let date = crate::store::today_str();
        let s = self.es();
        let d = s.days.entry(date.clone()).or_insert((0, 0));
        d.1 += 1;
        if right {
            d.0 += 1;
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
        let names: Vec<String> = self.store.esp.students.iter().map(|s| s.name.to_uppercase()).chain(std::iter::once("STUDENTS...".to_string())).collect();
        let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let cur = self.store.esp.cur.min(self.store.esp.students.len() - 1);
        if let Some(k) = crate::dropdown(ui, "esp_student", "STUDENT", &refs, cur, 0.0) {
            if k >= self.store.esp.students.len() {
                self.esp.students = !self.esp.students;
            } else if k != cur {
                self.esp_switch(k);
            }
        }
        match part {
            0 => self.t_menus(ui),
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

    /// The drill on screen: the students panel or settings if open, then the part.
    pub(crate) fn esp_view(&mut self, ui: &mut egui::Ui, part: usize) {
        let now = ui.input(|i| i.time);
        self.esp_student();
        self.esp_events(now, part);
        if self.esp.students {
            self.esp_students(ui, now);
            ui.add_space(10.0);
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

    fn fixed_iv(s: &EspState) -> bool {
        s.fixed && s.kind == 0
    }

    /// The level list in play: (its levels, which list: 0 scales, 1 intervals, 2 intervals in a fixed key).
    fn t_list(s: &EspState) -> (Vec<Level>, u8) {
        if Self::fixed_iv(s) {
            (flevels(), 2)
        } else if s.kind == 0 || s.mode == 2 {
            (ilevels(), 1)
        } else {
            (levels(), 0)
        }
    }

    /// The level picked (from 0) in the list in play.
    fn t_level(s: &EspState) -> (Level, usize) {
        let (l, which) = Self::t_list(s);
        let k = match which {
            2 => s.flevel,
            1 => s.ilevel,
            _ => s.level,
        } as usize;
        let k = k.min(l.len() - 1);
        (l[k].clone(), k)
    }

    fn rank_key(s: &EspState, n: usize) -> String {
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

    fn t_lab(&mut self) -> Lab {
        let (fixed, key) = (self.es().fixed, self.es().key);
        let root = match &self.esp.q {
            Some(q) => q.root,
            None if fixed => key_root(key),
            None => 60,
        };
        Lab { how: self.es().labels, root }
    }

    fn t_menus(&mut self, ui: &mut egui::Ui) {
        if self.esp_menu(ui, "esp_mode", "TEST", &["NAME IT", "SING IT", "SING BACK"], |s| s.mode, |s, v| s.mode = v) {
            self.t_reset_q();
        }
        if self.es().mode == 2 {
            if self.esp_menu(ui, "esp_echo", "SING BACK", &["ONE NOTE", "INTERVAL", "TRIAD", "7TH CHORD"], |s| s.echo, |s, v| s.echo = v) {
                self.t_reset_q();
            }
        } else if self.esp_menu(ui, "esp_kind", "PRACTICE", &["INTERVALS", "CHORDS", "SCALES"], |s| s.kind, |s, v| s.kind = v) {
            self.t_reset_q();
        }
        // the level (chords in NAME IT and SING IT have none)
        let s = self.es().clone();
        if !(s.kind == 1 && s.mode != 2) {
            let (list, which) = Self::t_list(&s);
            let (_, cur) = Self::t_level(&s);
            let items: Vec<String> = list
                .iter()
                .enumerate()
                .map(|(k, l)| {
                    let b = badge(rank_from(s.ranks.get(&Self::rank_key(&s, k + 1)).map(|v| v.as_slice()).unwrap_or(&[])));
                    let name = l.name.to_uppercase();
                    if b.is_empty() {
                        format!("{}  {}", k + 1, name)
                    } else {
                        format!("{}  {}  \u{00b7} {}", k + 1, name, b)
                    }
                })
                .collect();
            let refs: Vec<&str> = items.iter().map(|x| x.as_str()).collect();
            let face = format!("{}  {}", cur + 1, list[cur].name.to_uppercase());
            if let Some(k) = crate::dropdown_face(ui, "esp_level", "LEVEL", &refs, cur, &face) {
                if k != cur {
                    let st = self.es();
                    match which {
                        2 => st.flevel = k as u8,
                        1 => st.ilevel = k as u8,
                        _ => st.level = k as u8,
                    }
                    self.store_dirty = true;
                    self.t_reset_q();
                }
            }
        }
        let keys = Self::key_items();
        let refs: Vec<&str> = keys.iter().map(|x| x.as_str()).collect();
        if self.esp_menu(ui, "esp_root", "ROOT", &refs, |s| if s.fixed { s.key + 1 } else { 0 }, |s, v| {
            s.fixed = v > 0;
            if v > 0 {
                s.key = v - 1;
            }
        }) {
            self.t_reset_q();
        }
        self.esp_menu(ui, "esp_sound", "SOUND", &["PIANO", "GUITAR", "SINE"], |s| s.sound, |s, v| s.sound = v);
    }

    fn t_settings(&mut self, ui: &mut egui::Ui, now: f64) {
        let s = self.es().clone();
        if s.mode != 2 && s.kind == 2 {
            crate::views::centered_row(ui, "esp_t1", |ui| {
                label(ui, "SCALE TYPES", 0.0);
                for (k, g) in SCALE_GROUPS.iter().enumerate() {
                    if check_box(ui, &g.to_uppercase(), s.sgroups[k]).clicked() {
                        let st = self.es();
                        st.sgroups[k] = !st.sgroups[k];
                        if !st.sgroups.iter().any(|x| *x) {
                            st.sgroups[0] = true;
                        }
                        self.store_dirty = true;
                        self.t_reset_q();
                    }
                }
            });
        }
        if s.mode != 2 && s.kind == 1 {
            crate::views::centered_row(ui, "esp_t2", |ui| {
                label(ui, "CHORD TYPES", 0.0);
                for (k, g) in CHORD_GROUPS.iter().enumerate() {
                    if check_box(ui, &g.to_uppercase(), s.groups[k]).clicked() {
                        let st = self.es();
                        st.groups[k] = !st.groups[k];
                        if !st.groups.iter().any(|x| *x) {
                            st.groups[0] = true;
                        }
                        self.store_dirty = true;
                        self.t_reset_q();
                    }
                }
            });
        }
        crate::views::centered_row(ui, "esp_t3", |ui| {
            if s.mode != 2 && s.kind == 0 && self.esp_menu(ui, "esp_notes", "NOTES", &["2", "3", "4", "5", "6", "MIXED"], |s| s.notes, |s, v| s.notes = v) {
                self.t_reset_q();
            }
            if s.mode != 2 {
                self.esp_menu(ui, "esp_style", "PLAYBACK", &["TOGETHER", "FAST ARPEGGIO", "SLOW ARPEGGIO"], |s| s.style, |s, v| s.style = v);
            }
            if s.mode == 0 {
                self.esp_menu(ui, "esp_rootref", "ROOT", &["IN THE SOUND", "ROOT FIRST", "ROOT FIRST, THEN WITHOUT IT"], |s| s.root_ref, |s, v| s.root_ref = v);
            }
            // (played together and named, there's no direction)
            if !(s.style == 0 && s.mode == 0) {
                self.esp_menu(ui, "esp_dir", "DIRECTION", &["UP", "DOWN", "MIXED"], |s| s.dir, |s, v| s.dir = v);
            }
            self.esp_menu(ui, "esp_labels", "SHOW AS", &["INTERVALS", "SCALE DEGREES", "LETTERS", "SOLFEGE"], |s| s.labels, |s, v| s.labels = v);
        });
        crate::views::centered_row(ui, "esp_t4", |ui| {
            label(ui, "SHOW THE ANSWER ON", 0.0);
            for (k, name) in ["KEYBOARD", "SHEET MUSIC", "GUITAR TAB"].iter().enumerate() {
                if check_box(ui, name, s.views[k]).clicked() {
                    let st = self.es();
                    st.views[k] = !st.views[k];
                    if !st.views.iter().any(|x| *x) {
                        st.views[0] = true;
                    }
                    self.store_dirty = true;
                }
            }
        });
        crate::views::centered_row(ui, "esp_t5", |ui| {
            if s.mode != 0 {
                self.esp_sing_menus(ui);
            }
            self.esp_check(ui, "SOUND EFFECTS", "A chime after each answer", |s| !s.quiet, |s, v| s.quiet = !v);
            let armed = self.esp.reset_tap.is_some_and(|t| now - t < 4.0);
            if retro_btn(ui, if armed { "TAP AGAIN TO ERASE" } else { "RESET PROGRESS" }, armed)
                .tip("Clears this student's ear trainer levels, scores and stats (choices stay)")
                .clicked()
                && Self::esp_two_taps(&mut self.esp.reset_tap, now)
            {
                let st = self.es();
                st.total = 0;
                st.correct = 0;
                st.streak = 0;
                st.last20.clear();
                st.rts.clear();
                st.ranks.clear();
                st.per.clear();
                st.per_chord.clear();
                st.per_scale.clear();
                self.store_dirty = true;
                self.esp.shown = 0.0;
                self.toast("Ear trainer progress reset");
            }
        });
    }

    /// The singing menus shared by the trainer and SING A PITCH: how close counts, how loud you sing.
    fn esp_sing_menus(&mut self, ui: &mut egui::Ui) {
        self.esp_menu(ui, "esp_sens", "SENSITIVITY", &SENS_NAMES, |s| s.sens.clamp(1, 5) - 1, |s, v| s.sens = v + 1);
        self.esp_menu(ui, "esp_gate", "SINGING VOLUME", &GATE_NAMES, |s| s.gate, |s, v| s.gate = v);
    }

    /// No question: the prompt says what's coming, the mic stops listening.
    fn t_reset_q(&mut self) {
        self.esp.q = None;
        self.esp.picked.clear();
        self.esp.pick = None;
        self.esp.result = None;
        self.esp.listen = None;
        self.esp.qn += 1;
        self.esp.status.clear();
        self.esp.trail.clear();
        self.esp.tuner = TunerNow::default();
    }

    /// A new question, played (or, singing, its starting note), as the test asks.
    fn t_new(&mut self, now: f64) {
        let s = self.es().clone();
        let (lv, _) = Self::t_level(&s);
        let fixed = Self::fixed_iv(&s);
        let mut chord = None;
        let mut scale = None;
        let mut ivs: Vec<i32>;
        let rng = self.esp_rng();
        match s.kind {
            2 => {
                let pool = Self::scale_pool(&s);
                let k = pool[rng.int(0, pool.len() as i32 - 1) as usize];
                scale = Some(k);
                ivs = fragment(&SCALES[k], lv.max);
            }
            1 => {
                let pool = Self::chord_pool(&s);
                let k = pool[rng.int(0, pool.len() as i32 - 1) as usize];
                chord = Some(k);
                ivs = CHORDS[k].iv.to_vec();
            }
            _ => {
                let mut pool = level_ivs(&lv, fixed);
                let most = 6.min(pool.len() + 1);
                let want = if s.notes >= 5 { rng.int(2, most as i32) as usize } else { s.notes as usize + 2 };
                let count = most.min(want);
                ivs = Vec::new();
                for _ in 0..count.saturating_sub(1) {
                    let k = rng.int(0, pool.len() as i32 - 1) as usize;
                    ivs.push(pool.remove(k));
                }
                ivs.sort();
            }
        }
        if s.mode == 2 {
            chord = None;
            scale = None;
            match s.echo {
                0 => ivs = Vec::new(),
                1 => {
                    let pool = level_ivs(&lv, fixed);
                    ivs = vec![pool[rng.int(0, pool.len() as i32 - 1) as usize]];
                }
                _ => {
                    let g = if s.echo == 2 { 0 } else { 3 };
                    let pool: Vec<usize> = (0..CHORDS.len()).filter(|&k| CHORDS[k].group == g).collect();
                    let k = pool[rng.int(0, pool.len() as i32 - 1) as usize];
                    chord = Some(k);
                    ivs = CHORDS[k].iv.to_vec();
                }
            }
        }
        let top = ivs.iter().copied().max().unwrap_or(0).max(0);
        let root = if s.fixed {
            key_root(s.key)
        } else {
            rng.int(48, 48.max(60.min(79 - top)))
        };
        let up = match s.dir {
            2 => rng.int(0, 1) == 0,
            d => d == 0,
        };
        self.esp.qn += 1;
        let count = ivs.len() + 1;
        self.esp.q = Some(TQ { root, ivs, count, up, chord, scale, answered: false, revealed: false, t0: now, sang_all: false });
        self.esp.picked.clear();
        self.esp.pick = None;
        self.esp.result = None;
        self.esp.listen = None;
        self.esp.trail.clear();
        self.esp.status.clear();
        match s.mode {
            1 => {
                // SING IT: (heard once first, if asked) then the starting note
                let mut wait = 0.0;
                if s.preview {
                    let q = self.esp.q.clone().unwrap();
                    let style = if s.style == 0 { 2 } else { s.style };
                    let all: Vec<i32> = std::iter::once(q.root).chain(q.ivs.iter().map(|i| q.root + i)).collect();
                    let sch = schedule(&all, style, q.up, q.scale.is_some(), 0.0, if q.iv_q() { Some(q.root) } else { None });
                    let sound = self.esp_sound();
                    self.esp_play(sch, sound, now);
                    let gap = if style == 1 {
                        if q.scale.is_some() {
                            0.24
                        } else {
                            0.17
                        }
                    } else {
                        0.65
                    };
                    wait = gap * (q.count as f64 - 1.0) + 1.3;
                }
                if let Some(q) = &mut self.esp.q {
                    q.t0 = now + wait;
                }
                if wait > 0.0 {
                    self.esp_later(now + wait, Ev::StartNote);
                } else {
                    self.t_start_note(now);
                    if self.esp.mic_on {
                        self.t_listen(now);
                    }
                }
            }
            2 => {
                // SING BACK: the melody, slowly, then your turn
                let q = self.esp.q.clone().unwrap();
                let all: Vec<i32> = std::iter::once(q.root).chain(q.ivs.iter().map(|i| q.root + i)).collect();
                let sch = schedule(&all, 2, q.up, false, 0.0, if q.chord.is_some() { None } else { Some(q.root) });
                let sound = self.esp_sound();
                self.esp_play(sch, sound, now);
                let wait = 0.65 * (q.count as f64 - 1.0) + 1.4;
                if let Some(q) = &mut self.esp.q {
                    q.t0 = now + wait;
                }
                self.esp_later(now + wait, Ev::YourTurn);
            }
            _ => self.t_play(now),
        }
    }

    /// The question played again (or for the first time).
    fn t_play(&mut self, now: f64) {
        let Some(q) = self.esp.q.clone() else { return };
        let s = self.es().clone();
        let sound = self.esp_sound();
        let style = if q.scale.is_some() && s.style == 0 { 2 } else { s.style };
        let detached = q.scale.is_some();
        let rest: Vec<i32> = q.ivs.iter().map(|i| q.root + i).collect();
        let all: Vec<i32> = std::iter::once(q.root).chain(rest.iter().copied()).collect();
        if s.mode == 2 && !q.answered && !q.revealed {
            let sch = schedule(&all, 2, q.up, false, 0.0, if q.chord.is_some() { None } else { Some(q.root) });
            self.esp_play(sch, sound, now);
            return;
        }
        if s.root_ref > 0 {
            let mut sch = vec![(q.root, 0.05, 1.3)];
            sch.extend(schedule(if s.root_ref == 2 { &rest } else { &all }, style, q.up, detached, 1.55, None));
            self.esp_play(sch, sound, now);
        } else {
            let sch = schedule(&all, style, q.up, detached, 0.0, if q.iv_q() { Some(q.root) } else { None });
            self.esp_play(sch, sound, now);
        }
    }

    /// The notes to sing, in order.
    fn t_seq(q: &TQ) -> Vec<i32> {
        if q.iv_q() {
            let mut rest: Vec<i32> = q.ivs.iter().map(|i| q.root + i).collect();
            rest.sort();
            if !q.up {
                rest.reverse();
            }
            std::iter::once(q.root).chain(rest).collect()
        } else {
            let mut v: Vec<i32> = std::iter::once(q.root).chain(q.ivs.iter().map(|i| q.root + i)).collect();
            if !q.up {
                v.reverse();
            }
            v
        }
    }

    /// The labels of the notes to sing, in order.
    fn t_seq_labels(&mut self, q: &TQ) -> Vec<String> {
        let lab = self.t_lab();
        let s = self.es().clone();
        let root_name = match s.labels {
            3 => "Do".to_string(),
            1 => "1".to_string(),
            2 => note_name(q.root),
            _ if q.chord.is_some() => "bass".to_string(),
            _ => "root".to_string(),
        };
        let name = |m: i32| -> String {
            if m == q.root {
                return root_name.clone();
            }
            let i = m - q.root;
            if s.labels == 2 {
                note_name(m)
            } else {
                lab.lab(i, &q.ivs)
            }
        };
        let seq = Self::t_seq(q);
        // (a unison sung twice: the second named as itself)
        let mut out: Vec<String> = Vec::new();
        let mut root_seen = false;
        for m in seq {
            if m == q.root && !root_seen {
                root_seen = true;
                out.push(root_name.clone());
            } else if m == q.root {
                out.push(lab.lab(0, &q.ivs));
            } else {
                out.push(name(m));
            }
        }
        out
    }

    /// The starting note (SING IT: the root, or the top note sung down; SING BACK: the first note).
    fn t_start_note(&mut self, now: f64) {
        let Some(q) = self.esp.q.clone() else { return };
        let m = if self.es().mode == 2 {
            Self::t_seq(&q)[0]
        } else if q.up || q.iv_q() {
            q.root
        } else {
            q.root + q.ivs.last().copied().unwrap_or(0)
        };
        let sound = self.esp_sound();
        self.esp_play(vec![(m, 0.05, 1.9)], sound, now);
    }

    /// The root (or bass) alone; singing, the starting note.
    fn t_root_btn(&mut self, now: f64) {
        if self.es().mode != 0 {
            self.t_start_note(now);
            return;
        }
        let (fixed, key) = (self.es().fixed, self.es().key);
        let root = match &self.esp.q {
            Some(q) => q.root,
            None if fixed => key_root(key),
            None => 60,
        };
        let sound = self.esp_sound();
        self.esp_play(vec![(root, 0.05, 1.3)], sound, now);
    }

    /// CHECK (naming), PLAY ANSWER / SHOW ANSWER (singing), NEXT after an answer.
    fn t_check(&mut self, now: f64) {
        let Some(q) = self.esp.q.clone() else {
            self.t_new(now);
            return;
        };
        if q.answered {
            self.t_new(now);
            return;
        }
        let s = self.es().clone();
        if s.mode != 0 {
            if q.revealed {
                return;
            }
            self.esp.listen = None;
            if let Some(q) = &mut self.esp.q {
                q.revealed = true;
            }
            self.t_play_answer(now);
            return;
        }
        let right = if let Some(sc) = q.scale {
            let Some(p) = self.esp.pick else { return };
            let (lv, _) = Self::t_level(&s);
            fragment(&SCALES[p], lv.max) == fragment(&SCALES[sc], lv.max)
        } else if let Some(c) = q.chord {
            let Some(p) = self.esp.pick else { return };
            p == c
        } else {
            if self.esp.picked.len() != q.count - 1 {
                return;
            }
            q.ivs.len() == self.esp.picked.len() && q.ivs.iter().all(|i| self.esp.picked.contains(i))
        };
        self.t_record(right, now);
    }

    /// The answer played (singing: so you can hear if you matched it).
    fn t_play_answer(&mut self, now: f64) {
        let Some(q) = self.esp.q.clone() else { return };
        let s = self.es().clone();
        let style = if s.style == 0 { 2 } else { s.style };
        let all: Vec<i32> = std::iter::once(q.root).chain(q.ivs.iter().map(|i| q.root + i)).collect();
        let sch = schedule(&all, style, q.up, q.scale.is_some(), 0.0, if q.iv_q() { Some(q.root) } else { None });
        let sound = self.esp_sound();
        self.esp_play(sch, sound, now);
    }

    /// An answer kept: the score, the day, the level's rank, each interval's (or chord's, or scale's) record.
    fn t_record(&mut self, right: bool, now: f64) {
        let Some(mut q) = self.esp.q.clone() else { return };
        if q.answered {
            return;
        }
        q.answered = true;
        self.esp.q = Some(q.clone());
        self.esp.listen = None;
        let s0 = self.es().clone();
        let (_, lvk) = Self::t_level(&s0);
        let key = Self::rank_key(&s0, lvk + 1);
        let lab = self.t_lab();
        let fixed = Self::fixed_iv(&s0);
        let picked = self.esp.picked.clone();
        let old_pct = self.esp.shown;
        {
            let st = self.es();
            push_cap(&mut st.rts, round1(now - q.t0), 20);
            push_cap(&mut st.last20, right as u8, 20);
            st.total += 1;
            if right {
                st.correct += 1;
                st.streak += 1;
            } else {
                st.streak = 0;
            }
        }
        self.esp_sfx(right);
        self.esp_day(right, now);
        // the level's rank
        let before = rank_from(self.es().ranks.get(&key).map(|v| v.as_slice()).unwrap_or(&[]));
        let arr = self.es().ranks.entry(key).or_default();
        push_cap(arr, right as u8, 20);
        let after = rank_from(arr);
        if let Some(a) = after {
            if a.tier > 0 && before.is_none_or(|b| a.tier > b.tier) {
                self.esp_later(now + 0.6, Ev::Toast(format!("New rank on level {}: {} ({}% of your last 10)", lvk + 1, a.name, a.pct)));
            }
        }
        // each item's record
        let sing = s0.mode != 0;
        {
            let st = self.es();
            if let Some(sc) = q.scale {
                let e = st.per_scale.entry(SCALES[sc].id.to_string()).or_default();
                e.1 += 1;
                e.0 += right as u32;
            } else if let Some(c) = q.chord {
                let e = st.per_chord.entry(CHORDS[c].id.to_string()).or_default();
                e.1 += 1;
                e.0 += right as u32;
            } else {
                for i in &q.ivs {
                    let e = st.per.entry(i.to_string()).or_default();
                    e.1 += 1;
                    e.0 += if sing { right as u32 } else { picked.contains(i) as u32 };
                }
            }
        }
        // what it was
        let (lv, _) = Self::t_level(&s0);
        let names = if let Some(sc) = q.scale {
            let same: Vec<&str> =
                Self::scale_pool(&s0).iter().filter(|&&k| k != sc && fragment(&SCALES[k], lv.max) == fragment(&SCALES[sc], lv.max)).map(|&k| SCALES[k].short).collect();
            if same.is_empty() {
                SCALES[sc].name.to_string()
            } else {
                format!("{} (sounds the same so far: {})", SCALES[sc].name, same.join(", "))
            }
        } else if let Some(c) = q.chord {
            CHORDS[c].name.to_string()
        } else if q.ivs.is_empty() {
            format!("the note {}", note_name(q.root))
        } else {
            q.ivs
                .iter()
                .map(|&i| if i < 0 { format!("{} below", iv_long(-i)) } else { format!("{}{}", iv_long(i), if fixed { " above" } else { "" }) })
                .collect::<Vec<_>>()
                .join(" + ")
        };
        let names = if s0.labels != 0 { format!("{} [{}]", names, lab.lab_set(&q.ivs)) } else { names };
        let text = match (sing, right) {
            (false, true) => format!("Correct: {}", names),
            (false, false) => format!("It was {}", names),
            (true, true) => format!("Nice singing: {}", names),
            (true, false) => format!("Keep at it: {}", names),
        };
        self.esp.result = Some((text, right));
        // the ring counts up to the new share
        let l = &self.es().last20;
        let pct = if l.is_empty() { 0.0 } else { l.iter().filter(|x| **x == 1).count() as f32 / l.len() as f32 * 100.0 };
        self.esp.anim = Some((now, old_pct, pct.round()));
        self.store_dirty = true;
    }

    /// A pad interval clicked: picked or let go (one more than asked lets the oldest go); before a question, heard.
    fn t_toggle(&mut self, i: i32, now: f64) {
        let Some(q) = self.esp.q.clone() else {
            let s = self.es().clone();
            let r = if s.fixed { key_root(s.key) } else { 60 - if i > 12 { 12 } else { 0 } };
            let sound = self.esp_sound();
            let sch = schedule(&[r, r + i], s.style, s.dir != 1, false, 0.0, Some(r));
            self.esp_play(sch, sound, now);
            return;
        };
        if q.answered {
            return;
        }
        let need = q.count - 1;
        if let Some(k) = self.esp.picked.iter().position(|x| *x == i) {
            self.esp.picked.remove(k);
        } else if need == 1 {
            self.esp.picked = vec![i];
        } else {
            if self.esp.picked.len() >= need {
                self.esp.picked.remove(0);
            }
            self.esp.picked.push(i);
        }
    }

    /// A pad chord or scale clicked: picked; before a question, heard.
    fn t_pick(&mut self, k: usize, now: f64) {
        if self.esp.q.is_none() {
            let s = self.es().clone();
            let sound = self.esp_sound();
            let (lv, _) = Self::t_level(&s);
            let (notes, style, det): (Vec<i32>, u8, bool) = if s.kind == 2 {
                (std::iter::once(55).chain(fragment(&SCALES[k], lv.max).iter().map(|i| 55 + i)).collect(), if s.style == 0 { 2 } else { s.style }, true)
            } else {
                (std::iter::once(55).chain(CHORDS[k].iv.iter().map(|i| 55 + i)).collect(), s.style, false)
            };
            let sch = schedule(&notes, style, s.dir != 1, det, 0.0, None);
            self.esp_play(sch, sound, now);
            return;
        }
        if self.esp.q.as_ref().is_some_and(|q| !q.answered) {
            self.esp.pick = Some(k);
        }
    }

    // ---- singing it through

    fn t_listen(&mut self, now: f64) {
        let Some(q) = self.esp.q.clone() else { return };
        if self.es().mode == 0 || q.answered || q.revealed {
            return;
        }
        if !self.esp_open_mic() {
            self.esp.status = "The mic is busy recording a take. Grade yourself for now.".into();
            return;
        }
        self.esp.listen = Some(Listen { seq: Self::t_seq(&q), idx: 0, stable: 0, start: now });
        self.esp.steady = Some(Steady::new(0.15));
        self.esp.status = "Sing each note and hold it until it turns green. Any octave counts.".into();
    }

    /// Every 35 ms while singing: how close you are to the note you're on; held long enough, the next one.
    fn t_tick(&mut self, now: f64) {
        let raw = self.esp_hear(now);
        if self.esp.listen.is_none() {
            return;
        }
        let smooth = self.esp.steady.get_or_insert_with(|| Steady::new(0.15)).push(raw);
        let (tol, frames) = self.esp_sens();
        let mut done = false;
        let mut timeout = None;
        {
            let l = self.esp.listen.as_mut().unwrap();
            let target = l.seq[l.idx.min(l.seq.len() - 1)];
            match smooth {
                Some(m) => {
                    let diff = (m - target as f32 + 18.0).rem_euclid(12.0) - 6.0;
                    let ok = diff.abs() <= tol;
                    self.esp.readout = note_name(m.round() as i32);
                    if now - self.esp.words_at >= 0.18 {
                        self.esp.words_at = now;
                        self.esp.words = Some(if ok {
                            ("In tune".into(), dr::good())
                        } else {
                            let a = if diff.abs() < 1.5 { "a little " } else { "" };
                            (format!("{} {}{}", if diff < 0.0 { "\u{2191}" } else { "\u{2193}" }, a, if diff < 0.0 { "higher" } else { "lower" }), dr::note_col())
                        });
                    }
                    self.esp.trail.push((now, Some(diff), ok));
                    self.esp.tuner = TunerNow { diff: Some(diff), m: Some(m), sung: note_name(m.round() as i32), hold: Some((l.stable as f32 / frames as f32).min(1.0)) };
                    if ok {
                        l.stable += 1;
                        if l.stable >= frames {
                            l.idx += 1;
                            l.stable = 0;
                            if l.idx >= l.seq.len() {
                                done = true;
                            }
                        }
                    } else {
                        l.stable = l.stable.saturating_sub(1);
                    }
                }
                None => {
                    self.esp.readout = "-".into();
                    self.esp.tuner = TunerNow { sung: "-".into(), hold: self.esp.tuner.hold, ..Default::default() };
                    self.esp.trail.push((now, None, false));
                    l.stable = l.stable.saturating_sub(1);
                }
            }
            if !done && now - l.start > 30.0 {
                timeout = Some((l.idx, l.seq.len()));
            }
        }
        self.esp.trail.retain(|p| now - p.0 <= 8.0);
        if done {
            self.esp.listen = None;
            self.esp.status = "All notes matched.".into();
            if let Some(q) = &mut self.esp.q {
                q.sang_all = true;
                q.revealed = true;
            }
            self.t_play_answer(now);
            self.t_record(true, now);
        } else if let Some((got, n)) = timeout {
            self.esp.status = format!("Time's up: you got {} of {} notes. Hear the answer and grade yourself.", got, n);
            self.esp.listen = None;
            self.t_check(now);
        }
    }

    fn t_prompt(&mut self) -> String {
        let s = self.es().clone();
        let (lv, _) = Self::t_level(&s);
        let fixed = Self::fixed_iv(&s);
        let Some(q) = self.esp.q.clone() else {
            return match (s.mode, s.kind) {
                (2, _) => format!(
                    "Press START. You'll hear {}, then sing it back. Turn on the mic to have every note checked.",
                    ["a note", "an interval", "a triad", "a 7th chord"][(s.echo as usize).min(3)]
                ),
                (1, _) => "Press START. You'll see what to sing and hear your starting note, then check yourself against the answer.".into(),
                (_, 1) => "Press START for a chord. Click a chord to hear it first.".into(),
                (_, 2) => "Press START for a scale fragment. The level sets how far up the scale it goes. Click a scale to hear it first.".into(),
                _ => "Press START for a question. Click an interval to hear it first.".into(),
            };
        };
        let bass = if q.chord.is_some() { "bass" } else { "root" };
        if s.mode == 2 {
            let what = match s.echo {
                0 => "a note",
                2 => "a triad, one note at a time",
                3 => "a 7th chord, one note at a time",
                _ => "an interval",
            };
            let mut t = format!(
                "Listen to {}, then sing it back{}. Any octave counts.",
                what,
                if q.ivs.is_empty() { String::new() } else { format!(", {} notes, starting on the first one you hear", q.count) }
            );
            if !q.answered && !q.revealed && self.esp.events.iter().all(|e| !matches!(e.2, Ev::YourTurn) || e.1 != self.esp.qn) {
                t.push_str(" Your turn.");
            }
            return t;
        }
        if s.mode == 1 {
            let labels = self.t_seq_labels(&q);
            let what = if let Some(c) = q.chord {
                format!("a {}: ", CHORDS[c].name)
            } else if let Some(sc) = q.scale {
                format!("{}: ", SCALES[sc].name)
            } else {
                String::new()
            };
            let mut t = format!(
                "Sing {}{}, {}",
                what,
                labels.join(" \u{2192} ").replace('\u{2192}', ">"),
                if q.up || q.iv_q() { "starting on the root you hear." } else { "starting on the top note you hear." }
            );
            if s.preview {
                t.push_str(" Listen once, then your starting note plays.");
            }
            if q.revealed && !q.answered {
                t.push_str(" Did your singing match?");
            }
            return t;
        }
        let words = ["", "one interval", "two intervals", "three intervals", "four intervals", "five intervals"];
        let mut t = if q.scale.is_some() {
            format!("Which scale starts like this? You'll hear its first {} notes.", q.count)
        } else if q.chord.is_some() {
            "Which chord is it? The lowest note is the bass.".to_string()
        } else if fixed {
            format!(
                "The root is always {}. Pick the {}{}",
                NOTE[s.key as usize % 12],
                words[(q.count - 1).min(5)],
                if lv.up { " above it." } else { ", above or below it (\u{2193} = below)." }
            )
        } else {
            format!("Pick the {} above the root.", words[(q.count - 1).min(5)])
        };
        if q.iv_q() && s.notes < 5 && s.notes as usize + 2 > q.count {
            t.push_str(&format!(" (This level only fits {} notes.)", q.count));
        }
        if s.labels == 2 && !fixed {
            t.push_str(&format!(" The {} is {}.", bass, note_name(q.root)));
        }
        match s.root_ref {
            1 => t.push_str(&format!(" You'll hear the {} on its own first.", bass)),
            2 => t.push_str(&format!(" You'll hear the {} first, then the other notes without it.", bass)),
            _ => {}
        }
        if s.style != 0 || q.scale.is_some() {
            t.push_str(if q.up { " Playing ascending." } else { " Playing descending." });
        }
        t
    }

    fn t_view(&mut self, ui: &mut egui::Ui, now: f64, keys: bool) {
        let s = self.es().clone();
        // the mic, every 35 ms
        if self.esp.mic.is_some() {
            if now - self.esp.last_tick >= 0.035 {
                self.esp.last_tick = now;
                self.t_tick(now);
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(35));
        }
        let q = self.esp.q.clone();
        let answered = q.as_ref().is_some_and(|q| q.answered);
        let revealed = q.as_ref().is_some_and(|q| q.revealed || q.answered);
        // the keys
        if keys {
            let k = |key: egui::Key| ui.input(|i| i.key_pressed(key));
            if k(egui::Key::Space) {
                if q.is_none() || answered {
                    self.t_new(now);
                } else if s.mode == 1 {
                    self.t_start_note(now);
                } else {
                    self.t_play(now);
                }
            }
            if k(egui::Key::Enter) && q.is_some() {
                self.t_check(now);
            }
            if k(egui::Key::R) {
                self.t_root_btn(now);
            }
            if s.mode != 0 && q.as_ref().is_some_and(|q| q.revealed && !q.answered) {
                if k(egui::Key::Y) {
                    self.t_record(true, now);
                }
                if k(egui::Key::N) {
                    self.t_record(false, now);
                }
            }
            if s.mode == 0 && q.as_ref().is_some_and(|q| !q.answered) {
                let nums = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9];
                for (n, key) in nums.iter().enumerate() {
                    if k(*key) {
                        // (the Nth choice on the pad)
                        let items = self.t_pad_items();
                        if let Some(it) = items.get(n) {
                            match it {
                                PadItem::Iv(i) => self.t_toggle(*i, now),
                                PadItem::Chord(c) | PadItem::Scale(c) => self.t_pick(*c, now),
                            }
                        }
                    }
                }
            }
        }
        let prompt = self.t_prompt();
        ui.add_space(4.0);
        say(ui, &prompt, 2.0, pal().ink);
        ui.add_space(6.0);
        // the buttons
        let q = self.esp.q.clone();
        crate::views::centered_row(ui, "esp_tb", |ui| {
            let play = if q.is_none() || answered { "START" } else if s.mode == 1 { "STARTING NOTE" } else { "REPLAY" };
            if retro_btn(ui, play, false).tip("Space").clicked() {
                if q.is_none() || answered {
                    self.t_new(now);
                } else if s.mode == 1 {
                    self.t_start_note(now);
                } else {
                    self.t_play(now);
                }
            }
            let root = match s.mode {
                1 => "STARTING NOTE",
                2 => "FIRST NOTE",
                _ if s.kind == 1 => "BASS ONLY",
                _ => "ROOT ONLY",
            };
            if (s.mode != 1 || q.is_none()) && retro_btn(ui, root, false).tip("R").clicked() {
                self.t_root_btn(now);
            }
            if let Some(q) = &q {
                if q.answered {
                    if retro_btn(ui, "NEXT", false).tip("Enter").clicked() {
                        self.t_new(now);
                    }
                    if retro_btn(ui, "HEAR IT AGAIN", false).clicked() {
                        self.t_play(now);
                    }
                } else if s.mode != 0 {
                    if !q.revealed {
                        if retro_btn(ui, if s.mode == 1 { "PLAY ANSWER" } else { "SHOW ANSWER" }, false).tip("Enter").clicked() {
                            self.t_check(now);
                        }
                    } else {
                        if retro_btn(ui, "I GOT IT", false).tip("Y").clicked() {
                            self.t_record(true, now);
                        }
                        if retro_btn(ui, "I MISSED IT", false).tip("N").clicked() {
                            self.t_record(false, now);
                        }
                        if retro_btn(ui, "HEAR IT AGAIN", false).clicked() {
                            self.t_play_answer(now);
                        }
                    }
                } else {
                    let ready = if q.iv_q() { self.esp.picked.len() == q.count - 1 } else { self.esp.pick.is_some() };
                    let r = retro_btn(ui, "CHECK", false).tip("Enter");
                    if ready && r.clicked() {
                        self.t_check(now);
                    }
                }
            }
        });
        if let Some((t, ok)) = self.esp.result.clone() {
            ui.add_space(4.0);
            say(ui, &t, 2.0, if ok { dr::good() } else { dr::bad() });
        }
        ui.add_space(8.0);
        if s.mode == 0 {
            self.t_pad(ui, now);
        } else {
            self.t_mic_box(ui, now);
        }
        ui.add_space(10.0);
        self.t_views(ui, revealed);
        ui.add_space(14.0);
        self.t_progress(ui, now);
    }

    fn t_pad_items(&mut self) -> Vec<PadItem> {
        let s = self.es().clone();
        if s.kind == 2 {
            Self::scale_pool(&s).into_iter().map(PadItem::Scale).collect()
        } else if s.kind == 1 {
            Self::chord_pool(&s).into_iter().map(PadItem::Chord).collect()
        } else {
            let (lv, _) = Self::t_level(&s);
            level_ivs(&lv, Self::fixed_iv(&s)).into_iter().map(PadItem::Iv).collect()
        }
    }

    /// NAME IT's pad: a button for each choice.
    fn t_pad(&mut self, ui: &mut egui::Ui, now: f64) {
        let s = self.es().clone();
        let q = self.esp.q.clone();
        let lab = self.t_lab();
        let fixed = Self::fixed_iv(&s);
        let (lv, _) = Self::t_level(&s);
        let head = if s.kind == 2 {
            "Scale".to_string()
        } else if s.kind == 1 {
            "Chord (counted up from the bass)".to_string()
        } else if fixed {
            format!("Notes from {}{}", NOTE[s.key as usize % 12], if lv.up { " (above)" } else { " (\u{2193} below, \u{2191} above)" })
        } else {
            match s.labels {
                3 => "Solfege (the root is Do)".to_string(),
                2 => format!("Notes above the root ({})", note_name(lab.root)),
                1 => "Scale degrees above 1".to_string(),
                _ => "Intervals above the root".to_string(),
            }
        };
        say(ui, &head, 1.5, pal().dim);
        let items = self.t_pad_items();
        let answered = q.as_ref().is_some_and(|q| q.answered);
        let w = if s.kind == 0 { 92.0 } else { 150.0 };
        let kr = key_root(s.key);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for it in items {
                let (big, small, st) = match it {
                    PadItem::Iv(i) => {
                        let a = i.abs();
                        let arrow = if fixed {
                            if i < 0 {
                                "\u{2193}"
                            } else if i > 0 {
                                "\u{2191}"
                            } else {
                                ""
                            }
                        } else {
                            ""
                        };
                        let (big, small) = match s.labels {
                            3 => (
                                format!("{}{}", if fixed && i > 0 { "\u{2191}" } else { "" }, solf(i, &[])),
                                format!("{}{}{}", if fixed { format!("{} \u{00b7} ", pc_name(kr + i)) } else { String::new() }, if i < 0 { "\u{2193}" } else { "" }, iv_short(a)),
                            ),
                            2 => (format!("{}{}", arrow, pc_name(lab.root + i)), format!("{} \u{00b7} {}", note_name(lab.root + i), iv_short(a))),
                            _ if fixed => (
                                format!("{}{}", arrow, if s.labels == 1 { deg(a, &[]) } else { iv_short(a) }),
                                format!("{} \u{00b7} {}", pc_name(kr + i), iv_long(a)),
                            ),
                            1 => (deg(i, &[]), format!("{} \u{00b7} {}", iv_short(i), iv_long(i))),
                            _ => (iv_short(i), iv_long(i)),
                        };
                        let picked = self.esp.picked.contains(&i);
                        let st = match &q {
                            Some(q) if q.answered => {
                                let inq = q.ivs.contains(&i);
                                if picked && inq {
                                    PadState::Right
                                } else if picked {
                                    PadState::Wrong
                                } else if inq {
                                    PadState::Missed
                                } else {
                                    PadState::Dim
                                }
                            }
                            _ if picked => PadState::Picked,
                            _ => PadState::Plain,
                        };
                        (big, small, st)
                    }
                    PadItem::Chord(c) => {
                        let st = match &q {
                            Some(q) if q.answered => {
                                if q.chord == Some(c) {
                                    PadState::Right
                                } else if self.esp.pick == Some(c) {
                                    PadState::Wrong
                                } else {
                                    PadState::Dim
                                }
                            }
                            _ if self.esp.pick == Some(c) => PadState::Picked,
                            _ => PadState::Plain,
                        };
                        (CHORDS[c].short.to_string(), lab.lab_set(CHORDS[c].iv), st)
                    }
                    PadItem::Scale(k) => {
                        let fr = fragment(&SCALES[k], lv.max);
                        let st = match &q {
                            Some(q) if q.answered => {
                                let same = q.scale.is_some_and(|sc| fragment(&SCALES[sc], lv.max) == fr);
                                if same {
                                    PadState::Right
                                } else if self.esp.pick == Some(k) {
                                    PadState::Wrong
                                } else {
                                    PadState::Dim
                                }
                            }
                            _ if self.esp.pick == Some(k) => PadState::Picked,
                            _ => PadState::Plain,
                        };
                        (SCALES[k].short.to_string(), lab.lab_set(&fr[..fr.len().min(7)]), st)
                    }
                };
                if dr::pad_btn(ui, &big, &small, st, w, !answered).clicked() {
                    match it {
                        PadItem::Iv(i) => self.t_toggle(i, now),
                        PadItem::Chord(c) | PadItem::Scale(c) => self.t_pick(c, now),
                    }
                }
            }
        });
    }

    /// SING IT and SING BACK's mic box: its switches and the level, what it says, the notes to sing as chips, then
    /// the readout, the trace and the tuner.
    fn t_mic_box(&mut self, ui: &mut egui::Ui, now: f64) {
        let s = self.es().clone();
        crate::views::centered_row(ui, "esp_mic", |ui| {
            if s.mode == 1 {
                self.esp_check(ui, "HEAR IT ONCE FIRST", "Play the whole answer before your starting note", |s| s.preview, |s, v| s.preview = v);
            }
            if check_box(ui, if self.esp.mic_on { "MIC IS LISTENING" } else { "USE THE MIC" }, self.esp.mic_on).tip("Check every note as you sing it").clicked() {
                self.esp.mic_on = !self.esp.mic_on;
                if self.esp.mic_on {
                    if self.esp.q.as_ref().is_some_and(|q| !q.answered && !q.revealed) {
                        self.t_listen(now);
                    } else if !self.esp_open_mic() {
                        self.esp.status = "The mic is busy recording a take.".into();
                    }
                } else {
                    self.esp.listen = None;
                    self.esp.mic = None;
                    self.esp.rms = None;
                }
            }
            if s.mode == 1 {
                self.esp_check(ui, "PITCH TRACE", "", |s| s.trace, |s, v| s.trace = v);
                self.esp_check(ui, "HIGHER / LOWER HINTS", "", |s| s.hint, |s, v| s.hint = v);
            } else {
                self.esp_check(ui, "TUNER ASSIST", "The tuner and trace while you sing", |s| s.tuner, |s, v| s.tuner = v);
            }
            if self.esp.mic_on {
                dr::meter(ui, self.esp.rms, self.esp.mic.is_some());
            }
        });
        if let Some(m) = &self.esp.mic {
            let e = m.err();
            if !e.is_empty() {
                say(ui, &format!("The mic isn't working: {}", e.to_lowercase()), 1.5, dr::bad());
            }
        }
        if !self.esp.status.is_empty() {
            say(ui, &self.esp.status.clone(), 1.5, pal().ink2);
        }
        // the notes to sing
        if let Some(q) = self.esp.q.clone() {
            let labels = self.t_seq_labels(&q);
            let shown = q.revealed || q.answered || s.mode != 2;
            let idx = self.esp.listen.as_ref().map_or(if q.sang_all { labels.len() } else { 0 }, |l| l.idx);
            ui.horizontal_wrapped(|ui| {
                for (k, l) in labels.iter().enumerate() {
                    let text = if shown { l.clone() } else { format!("note {}", k + 1) };
                    let st = if q.sang_all || k < idx {
                        PadState::Right
                    } else if self.esp.listen.is_some() && k == idx {
                        PadState::Picked
                    } else {
                        PadState::Plain
                    };
                    dr::pad_btn(ui, &text, "", st, (crate::text_w(&text, 2.2) + 24.0).max(64.0), false);
                }
            });
        }
        let assist = s.mode != 2 || s.tuner;
        let trace_on = s.trace && assist;
        let hint_on = s.hint && assist;
        if !self.esp.mic_on || !(trace_on || hint_on) {
            return;
        }
        ui.add_space(6.0);
        crate::views::centered_row(ui, "esp_read", |ui| {
            label(ui, &format!("YOU'RE SINGING  {}", if self.esp.readout.is_empty() { "-" } else { &self.esp.readout }), 0.0);
            if hint_on {
                if let Some((w, c)) = &self.esp.words {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(crate::text_w(w, 2.0) + 12.0, crate::bh()), Sense::hover());
                    ptext(ui.painter(), Pos2::new(r.min.x + 6.0, r.center().y), Align::Min, w, 2.0, *c);
                }
            }
        });
        let (tol, _) = self.esp_sens();
        if trace_on {
            let idx = self.esp.listen.as_ref().map(|l| l.idx);
            let label = match (idx, self.esp.q.clone()) {
                (Some(i), Some(q)) if s.mode == 2 && !(q.revealed || q.answered) => format!("note {}", i + 1),
                (Some(i), Some(q)) => self.t_seq_labels(&q).get(i).cloned().unwrap_or_default(),
                _ => "target".into(),
            };
            dr::trace(ui, &self.esp.trail, tol, &label, now);
            ui.add_space(6.0);
        }
        if hint_on {
            let target = self.esp.listen.as_ref().map_or(60, |l| l.seq[l.idx.min(l.seq.len() - 1)]);
            let t = self.esp.tuner.clone();
            let mut centre = if self.esp.centre == 0 { target } else { self.esp.centre };
            dr::tuner(
                ui,
                &dr::TunerIn { diff: t.diff, sung: if t.sung.is_empty() { "-" } else { &t.sung }, tol: tol * 2.0, hold: t.hold, exact: false, m: t.m, target, any: true, fine_tol: (tol * 100.0).round() },
                &mut centre,
            );
            self.esp.centre = centre;
        }
    }

    /// The answer on the keyboard, the staff and the tab (the root only until it's answered).
    fn t_views(&mut self, ui: &mut egui::Ui, reveal: bool) {
        let s = self.es().clone();
        let q = self.esp.q.clone();
        let lab = self.t_lab();
        let (lv, _) = Self::t_level(&s);
        let root = q.as_ref().map_or(lab.root, |q| q.root);
        let ivs: Vec<i32> = q.as_ref().map_or(Vec::new(), |q| q.ivs.clone());
        let fixed = Self::fixed_iv(&s);
        if s.views[0] {
            let mut lo = root;
            if fixed && !lv.up {
                lo = root - lv.down.max(lv.max);
            }
            lo = lo.min(root + ivs.iter().copied().min().unwrap_or(0));
            let top = ivs.iter().copied().max().unwrap_or(0).max(if s.kind == 1 && q.is_none() { 11 } else if s.kind == 1 { 0 } else { lv.max });
            let mut marks = vec![(root, dr::root_col())];
            if reveal {
                for i in &ivs {
                    if *i != 0 {
                        marks.push((root + i, dr::note_col()));
                    }
                }
            }
            dr::keyboard(ui, lo, root + top, &marks);
            ui.add_space(8.0);
        }
        if !s.views[1] && !s.views[2] {
            return;
        }
        // the columns: the root alone before the answer; together, one chord; else a note each in the order played
        let Some(q) = q else {
            if s.views[1] {
                dr::grand_staff(ui, &[], &[], 48.0, "Press START: the answer shows here");
            }
            return;
        };
        let together = q.scale.is_none() && s.style == 0 && s.mode == 0;
        let mut order: Vec<i32> = std::iter::once(0).chain(if reveal { q.ivs.clone() } else { Vec::new() }).collect();
        if reveal && !together {
            if q.iv_q() {
                let mut rest: Vec<i32> = order[1..].to_vec();
                rest.sort();
                if !q.up {
                    rest.reverse();
                }
                order = std::iter::once(0).chain(rest).collect();
            } else {
                order.sort();
                if !q.up {
                    order.reverse();
                }
            }
        }
        let root_lab = match s.labels {
            3 => "Do".to_string(),
            1 => "1".to_string(),
            2 => note_name(q.root),
            _ if q.chord.is_some() => "bass".to_string(),
            _ => "root".to_string(),
        };
        let lab_of = |i: i32, first_root: bool| -> String {
            if i == 0 && first_root {
                root_lab.clone()
            } else if s.labels == 2 {
                note_name(q.root + i)
            } else {
                lab.lab(i, &q.ivs)
            }
        };
        let note = |i: i32| StaffNote { sp: spell(q.root, i, &q.ivs), m: q.root + i, col: if i == 0 { dr::root_col() } else { dr::note_col() } };
        let (cols, labels): (Vec<Vec<StaffNote>>, Vec<String>) = if reveal && together {
            (vec![order.iter().map(|i| note(*i)).collect()], vec![order.iter().enumerate().map(|(k, i)| lab_of(*i, k == 0)).collect::<Vec<_>>().join(" ")])
        } else {
            (order.iter().map(|i| vec![note(*i)]).collect(), order.iter().enumerate().map(|(k, i)| lab_of(*i, k == 0)).collect())
        };
        let msg = if reveal { "" } else { "the rest shows after you answer" };
        if s.views[1] {
            dr::grand_staff(ui, &cols, &labels, 48.0, "");
            if !msg.is_empty() {
                say(ui, msg, 1.5, pal().dim);
            }
            ui.add_space(8.0);
        }
        if s.views[2] {
            let tcols: Vec<Vec<(i32, Color32)>> = cols.iter().map(|c| c.iter().map(|n| (n.m, n.col)).collect()).collect();
            dr::tab(ui, &tcols, 40.0, msg);
        }
    }

    /// The score: the ring and dots, the tiles, the level's rank, the record by interval, chord and scale.
    fn t_progress(&mut self, ui: &mut egui::Ui, now: f64) {
        section_header(ui, "PROGRESS");
        let name = self.esp_student().name.clone();
        let s = self.es().clone();
        // the ring's number counts to the new share
        let target = if s.last20.is_empty() { 0.0 } else { (s.last20.iter().filter(|x| **x == 1).count() as f32 / s.last20.len() as f32 * 100.0).round() };
        let shown = match self.esp.anim {
            Some((t, from, to)) => {
                let k = ((now - t) / 0.7).clamp(0.0, 1.0) as f32;
                if k >= 1.0 {
                    self.esp.anim = None;
                } else {
                    ui.ctx().request_repaint();
                }
                from + (to - from) * (1.0 - (1.0 - k).powi(3))
            }
            None => target,
        };
        self.esp.shown = shown;
        dr::ring(ui, &s.last20, shown, &format!("{}'s last 20", name));
        let avg = if s.rts.is_empty() { "-".to_string() } else { format!("{:.1}s", s.rts.iter().sum::<f32>() / s.rts.len() as f32) };
        dr::tiles(ui, &[("CORRECT", format!("{} / {}", s.correct, s.total)), ("STREAK", s.streak.to_string()), ("AVG RESPONSE", avg)]);
        // the level's rank
        if !(s.kind == 1 && s.mode != 2) {
            let (_, k) = Self::t_level(&s);
            let r = rank_from(s.ranks.get(&Self::rank_key(&s, k + 1)).map(|v| v.as_slice()).unwrap_or(&[]));
            let key = if Self::fixed_iv(&s) { format!(" in {}", NOTE[s.key as usize % 12]) } else { String::new() };
            let line = match r {
                Some(r) if r.tier >= 0 => format!("Level {}{}: {} \u{00b7} {}% of your last 10", k + 1, key, r.name, r.pct),
                Some(r) => format!("Level {}{}: unranked \u{00b7} {} of 10 answered", k + 1, key, r.n),
                None => format!("Level {}{}: unranked, answer 10 to get a rank", k + 1, key),
            };
            say(ui, &line, 1.5, pal().ink2);
        }
        crate::views::centered_row(ui, "esp_tp", |ui| {
            if retro_btn(ui, "ACCURACY", self.esp.details).tip("By interval, chord and scale").clicked() {
                self.esp.details = !self.esp.details;
            }
        });
        if self.esp.details {
            let lab = self.t_lab();
            let mut rows: Vec<String> = Vec::new();
            for sc in SCALES.iter() {
                if let Some((h, t)) = s.per_scale.get(sc.id) {
                    rows.push(format!("{}: {}% ({})", sc.short, (*h as f32 / *t as f32 * 100.0).round(), t));
                }
            }
            for c in CHORDS.iter() {
                if let Some((h, t)) = s.per_chord.get(c.id) {
                    rows.push(format!("{}: {}% ({})", c.short, (*h as f32 / *t as f32 * 100.0).round(), t));
                }
            }
            for i in -24..=24 {
                if i == 0 {
                    continue;
                }
                if let Some((h, t)) = s.per.get(&i.to_string()) {
                    rows.push(format!("{}: {}% ({})", lab.lab_iv(i), (*h as f32 / *t as f32 * 100.0).round(), t));
                }
            }
            if rows.is_empty() {
                say(ui, "Answer a few questions to see which intervals you hear best.", 1.5, pal().dim);
            } else {
                ui.horizontal_wrapped(|ui| {
                    for r in rows {
                        label(ui, &r, 150.0);
                    }
                });
            }
        }
    }

    // ================================================================== HARMONY DRONE

    fn d_pool(&mut self) -> Vec<usize> {
        let d = &self.es().drone;
        dr_pool(d.level, &d.groups)
    }

    fn d_menus(&mut self, ui: &mut egui::Ui) {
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
    fn d_check_pool(&mut self) {
        let pool = self.d_pool();
        if self.esp.dq.as_ref().is_some_and(|q| !q.answered && !pool.contains(&q.id)) {
            self.esp.dq = None;
            self.esp.d_result = None;
            if let Some(c) = self.esp.drone.take() {
                c.stop(0.4);
            }
        }
    }

    fn d_settings(&mut self, ui: &mut egui::Ui, now: f64) {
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
            self.esp_check(ui, "LOW ROOT UNDERNEATH", "A pedal an octave under the lowest note", |s| s.drone.pedal, |s, v| s.drone.pedal = v);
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
    fn d_pick(&mut self) -> usize {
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

    fn d_new(&mut self, now: f64) {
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
    fn d_drone(&mut self, notes: &[i32], now: f64) {
        if let Some(c) = self.esp.drone.take() {
            c.stop(0.25);
        }
        let d = self.es().drone.clone();
        let mut notes = notes.to_vec();
        if d.pedal {
            let lo = notes.iter().copied().min().unwrap_or(48);
            notes.push(if lo - 12 >= 28 { lo - 12 } else { lo });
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

    fn d_stop(&mut self, fade: f32) {
        if let Some(c) = self.esp.drone.take() {
            c.stop(fade);
        }
    }

    /// Notes heard another way: "arp" up and back down in the trainer's sound, "strum" plucked, else a piano chord.
    fn d_play(&mut self, notes: &[i32], how: &str, fade: f32, now: f64) {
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
    fn d_answer(&mut self, k: usize, now: f64) {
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

    fn d_finish(&mut self, id: usize, inv: usize, now: f64) {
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
        self.esp_day(right, now);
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

    fn d_view(&mut self, ui: &mut egui::Ui, now: f64, keys: bool) {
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
            if dq.as_ref().is_none_or(|q| !q.answered) && retro_btn(ui, play, false).tip("Space").clicked() {
                match &dq {
                    Some(q) => {
                        let n = q.notes.clone();
                        self.d_drone(&n, now);
                    }
                    None => self.d_new(now),
                }
            }
            if let Some(q) = &dq {
                if q.answered {
                    if retro_btn(ui, "NEXT", false).tip("Enter").clicked() {
                        self.d_new(now);
                    }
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
                if retro_btn(ui, "STOP", false).tip("S").clicked() {
                    self.d_stop(0.8);
                }
                if retro_btn(ui, "HEAR IT AS AN ARPEGGIO", false).tip("A").clicked() {
                    let n = q.notes.clone();
                    self.d_play(&n, "arp", 0.3, now);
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
    fn d_answer_views(&mut self, ui: &mut egui::Ui, q: &DQ, now: f64) {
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
            dr::grand_staff(ui, &[notes.iter().map(|m| sn(*m)).collect()], &[name.clone()], 60.0, "");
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

    fn d_progress(&mut self, ui: &mut egui::Ui, _now: f64) {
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

    // ================================================================== SING A PITCH

    fn p_menus(&mut self, ui: &mut egui::Ui) {
        let names: Vec<&str> = RANGES.iter().map(|r| r.0).collect();
        if self.esp_menu(ui, "esp_voice", "YOUR VOICE", &names, |s| s.pitch.range, |s, v| s.pitch.range = v) {
            self.esp.pq = None;
        }
        if self.esp_menu(ui, "esp_pnotes", "NOTES", &["NATURAL NOTES ONLY", "ALL 12 NOTES"], |s| s.pitch.all12 as u8, |s, v| s.pitch.all12 = v == 1) {
            self.esp.pq = None;
        }
        self.esp_menu(ui, "esp_oct", "OCTAVE", &["MUST MATCH", "ANY OCTAVE COUNTS"], |s| s.pitch.any_oct as u8, |s, v| s.pitch.any_oct = v == 1);
    }

    fn p_settings(&mut self, ui: &mut egui::Ui, now: f64) {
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
    fn p_next(&mut self, now: f64) {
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

    fn p_hear(&mut self, now: f64) {
        if let Some(m) = self.esp.pq.as_ref().map(|p| p.m) {
            let sound = self.esp_sound();
            self.esp_play(vec![(m, 0.05, 1.4)], sound, now);
        }
    }

    /// Every 35 ms while a note is on: in tune adds to the hold, off takes away twice as fast.
    fn p_tick(&mut self, now: f64) {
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

    fn p_done(&mut self, right: bool, now: f64) {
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
        self.esp_day(right, now);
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

    fn p_skip(&mut self, now: f64) {
        if self.esp.pq.as_ref().is_some_and(|p| !p.done) {
            self.esp.p_status.clear();
            self.p_done(false, now);
        } else {
            self.p_next(now);
        }
    }

    fn p_view(&mut self, ui: &mut egui::Ui, now: f64, keys: bool) {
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
            if retro_btn(ui, if pq_m.is_none() { "START" } else { "NEXT NOTE" }, false).tip("Space").clicked() {
                self.p_next(now);
            }
            if pq_m.is_some() {
                if retro_btn(ui, "HEAR THE NOTE", false).tip("H").clicked() {
                    self.p_hear(now);
                }
                if retro_btn(ui, "SKIP", false).tip("K").clicked() {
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

    // ================================================================== students

    fn esp_switch(&mut self, k: usize) {
        self.esp.listen = None;
        self.d_stop(0.4);
        self.esp.dq = None;
        self.esp.pq = None;
        self.store.esp.cur = k;
        self.store_dirty = true;
        self.t_reset_q();
        self.esp.shown = 0.0;
        let name = self.store.esp.students[k].name.clone();
        self.toast(&format!("Now practicing: {}", name));
    }

    /// The students: a card for each (when they practiced, their numbers, two weeks of bars, their best rank and
    /// what needs work), switch, rename, delete; and a new one.
    fn esp_students(&mut self, ui: &mut egui::Ui, now: f64) {
        section_header(ui, "STUDENTS");
        let today = crate::store::today_days();
        let cur = self.store.esp.cur;
        let n = self.store.esp.students.len();
        let mut act: Option<(u8, usize)> = None;
        for k in 0..n {
            let st = self.store.esp.students[k].clone();
            let s = &st.s;
            ui.add_space(4.0);
            let last_day = s.days.keys().next_back().and_then(|d| crate::store::parse_date(d));
            let when = if let Some(ld) = last_day {
                match today - ld {
                    0 => "Practiced today".to_string(),
                    1 => "Practiced yesterday".to_string(),
                    d => format!("Last practiced {} days ago", d),
                }
            } else if s.total > 0 {
                "No date yet".into()
            } else {
                "Not started yet".into()
            };
            title_line(ui, &st.name, 2.0, pal().ink);
            say(ui, &if k == cur { format!("Practicing now \u{00b7} {}", when) } else { when.clone() }, 1.5, pal().ink2);
            let acc = if s.total > 0 { format!("{}%", (s.correct as f32 / s.total as f32 * 100.0).round()) } else { "-".into() };
            let l20 = if s.last20.is_empty() { "-".into() } else { format!("{}%", (s.last20.iter().filter(|x| **x == 1).count() as f32 / s.last20.len() as f32 * 100.0).round()) };
            dr::tiles(ui, &[("ANSWERED", s.total.to_string()), ("ACCURACY", acc), ("LAST 20", l20)]);
            let bars: Vec<(u32, u32)> = (0..14)
                .rev()
                .map(|back| {
                    let d = crate::store::date_str(today - back);
                    s.days.get(&d).copied().unwrap_or((0, 0))
                })
                .collect();
            dr::day_bars(ui, &bars);
            // the best rank, the ranks earned, what needs work
            let mut best: Option<(i32, usize, String)> = None;
            let mut earned = [0usize; 5];
            for (key, arr) in &s.ranks {
                if let Some(r) = rank_from(arr) {
                    if r.tier > 0 {
                        earned[r.tier as usize] += 1;
                    }
                    let parts: Vec<&str> = key.split(':').collect();
                    if r.tier >= 0 && parts.len() == 3 {
                        let lvl: usize = parts[2].parse().unwrap_or(0);
                        let kind = match parts[0] {
                            "intervals" => "Intervals",
                            "chords" => "Chords",
                            "scales" => "Scales",
                            "echo-note" => "Sing back notes",
                            "echo-interval" => "Sing back intervals",
                            "echo-triad" => "Sing back triads",
                            _ => "Sing back 7th chords",
                        };
                        let key_txt = parts[1].strip_prefix('f').and_then(|x| x.parse::<usize>().ok()).map_or(String::new(), |k| format!(" in {}", NOTE[k % 12]));
                        let txt = format!("{} on {} level {}{}", r.name, kind, lvl, key_txt);
                        if best.as_ref().is_none_or(|b| (r.tier, lvl) > (b.0, b.1)) {
                            best = Some((r.tier, lvl, txt));
                        }
                    }
                }
            }
            let best_txt = best.map_or("none yet (10 answers on a level gives a rank)".to_string(), |b| b.2);
            say(ui, &format!("Best rank: {}", best_txt), 1.5, pal().ink2);
            let e: Vec<String> = (1..5).rev().filter(|t| earned[*t] > 0).map(|t| format!("{} {}", earned[t], RANKS[4 - t].1)).collect();
            if !e.is_empty() {
                say(ui, &format!("Ranks earned: {}", e.join(", ")), 1.5, pal().ink2);
            }
            let lab = Lab { how: s.labels, root: 60 };
            let mut weak: Vec<(f32, String)> = s
                .per
                .iter()
                .filter_map(|(i, (h, t))| {
                    let i: i32 = i.parse().ok()?;
                    let r = *h as f32 / (*t).max(1) as f32;
                    (*t >= 5 && r < 0.8).then(|| (r, format!("{} {}%", lab.lab_iv(i), (r * 100.0).round())))
                })
                .collect();
            weak.sort_by(|a, b| a.0.total_cmp(&b.0));
            if !weak.is_empty() {
                say(ui, &format!("Needs work: {}", weak.iter().take(3).map(|w| w.1.clone()).collect::<Vec<_>>().join(", ")), 1.5, pal().ink2);
            }
            crate::views::centered_row(ui, &format!("esp_sa{}", k), |ui| {
                if k != cur && retro_btn(ui, "SWITCH", false).tip(format!("Practice as {}", st.name)).clicked() {
                    act = Some((0, k));
                }
                match &mut self.esp.rename {
                    Some((rk, text)) if *rk == k => {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(200.0, crate::bh()), Sense::hover());
                        let o = crate::views::field(ui, &mut self.ed, crate::tools::F_ESP_RENAME, text, r, "Name", false);
                        if text.chars().count() > 40 {
                            *text = text.chars().take(40).collect();
                        }
                        if (o.enter || retro_btn(ui, "SAVE", false).clicked()) && !text.trim().is_empty() {
                            act = Some((1, k));
                        }
                    }
                    _ => {
                        if retro_btn(ui, "RENAME", false).clicked() {
                            self.esp.rename = Some((k, st.name.clone()));
                            self.ed.id = crate::tools::F_ESP_RENAME;
                        }
                    }
                }
                if n > 1 {
                    let armed = self.esp.del_tap.is_some_and(|(dk, t)| dk == k && now - t < 4.0);
                    if retro_btn(ui, if armed { "TAP AGAIN TO DELETE" } else { "DELETE" }, armed).clicked() {
                        if armed {
                            act = Some((2, k));
                        } else {
                            self.esp.del_tap = Some((k, now));
                        }
                    }
                }
            });
        }
        ui.add_space(6.0);
        let mut add = false;
        crate::views::centered_row(ui, "esp_add", |ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(220.0, crate::bh()), Sense::hover());
            let o = crate::views::field(ui, &mut self.ed, crate::tools::F_ESP_NAME, &mut self.esp.new_name, r, "New student's name", false);
            if self.esp.new_name.chars().count() > 40 {
                self.esp.new_name = self.esp.new_name.chars().take(40).collect();
            }
            if (o.enter || retro_btn(ui, "ADD STUDENT", false).clicked()) && !self.esp.new_name.trim().is_empty() {
                add = true;
            }
            if retro_btn(ui, "CLOSE", false).clicked() {
                self.esp.students = false;
                self.esp.rename = None;
            }
        });
        if add {
            let name = self.esp.new_name.trim().to_string();
            let id = format!("p{}{}", now_secs(), self.esp_rng().int(1000, 9999));
            self.store.esp.students.push(EspStudent { id, name: name.clone(), created: now_secs(), s: EspState::default() });
            self.esp.new_name.clear();
            self.ed.id = 0;
            let k = self.store.esp.students.len() - 1;
            self.esp_switch(k);
            self.toast(&format!("Added {}, now practicing as them", name));
        }
        match act {
            Some((0, k)) => {
                self.esp_switch(k);
                self.esp.students = false;
            }
            Some((1, k)) => {
                if let Some((_, text)) = self.esp.rename.take() {
                    self.store.esp.students[k].name = text.trim().to_string();
                    self.store_dirty = true;
                }
                self.ed.id = 0;
            }
            Some((2, k)) => {
                let name = self.store.esp.students[k].name.clone();
                self.store.esp.students.remove(k);
                self.esp.del_tap = None;
                if self.store.esp.cur == k {
                    self.esp_switch(0);
                } else if self.store.esp.cur > k {
                    self.store.esp.cur -= 1;
                }
                self.store_dirty = true;
                self.toast(&format!("Deleted {}", name));
            }
            _ => {}
        }
    }

    /// A test copy on a drill (BACKLINE_ESP): "trainer" a question answered (one wrong pick), "drone" a harmony
    /// answered wrong with its views, "pitch" a note being sung, "students" the students' cards.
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
            "students" => {
                self.store.esp.students.push(EspStudent { id: "p2".into(), name: "Second student".into(), created: now_secs(), s: EspState::default() });
                let s = self.es();
                s.total = 40;
                s.correct = 31;
                s.last20 = vec![1; 16];
                s.last_at = now_secs();
                s.ranks.insert("intervals:m:5".into(), vec![1; 10]);
                s.per.insert("6".into(), (3, 7));
                let d = crate::store::today_str();
                s.days.insert(d, (18, 22));
                self.esp.students = true;
            }
            _ => {}
        }
    }
}

/// A choice on the trainer's pad.
#[derive(Clone, Copy)]
enum PadItem {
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
