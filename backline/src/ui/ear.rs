//! EAR (PRACTICE): ear training. One drill at a time, picked from one menu, most important first: chord
//! qualities, intervals, progressions in numerals, scale degrees in a key, guide-tone lines, scales and modes, the
//! bass note of a chord, and playing a short lick back; then the atonal ones, after Dennis Sandole's teaching: free
//! intervals out to a 10th, tetrachord and trichord cells, exotic scales sung in intervals (moveable Do, fixed Do or
//! La), scales stacked in 3rds, and sight-singing a generated atonal line. A question plays (as often as you like),
//! you pick the answer (or, sung, mark yourself); 20 questions make a session. Each drill starts with four answers
//! in play and adds more once you get 80% in a session; the answers you miss come up more often. Your record per drill is kept in `store.ear`, and each
//! finished session's minutes go in the practice diary.

pub(crate) use crate::music_data::*;
use super::*;
use crate::band;
use crate::lines;
use crate::store::EarStats;
use crate::theory;

#[path = "ear_drills.rs"]
mod drills;
pub(crate) use drills::*;
use drills::Rng;
#[path = "ear_home.rs"]
mod home;
pub(crate) use home::*;

/// A skin with light text on a dark ground.
fn dark_skin() -> bool {
    let i = pal().ink;
    (i.r() as u32 + i.g() as u32 + i.b() as u32) > 384
}

/// The green a right answer is shown in, readable on light and dark skins.
fn ok_col() -> Color32 {
    if dark_skin() {
        Color32::from_rgb(120, 214, 130)
    } else {
        Color32::from_rgb(28, 128, 58)
    }
}

/// The red a wrong answer is shown in (the skin's own red, unless the skin greys it out).
fn bad_col() -> Color32 {
    let r = pal().red;
    if r.r() as i32 - (r.g() as i32).max(r.b() as i32) > 60 {
        r
    } else if dark_skin() {
        Color32::from_rgb(240, 96, 96)
    } else {
        Color32::from_rgb(196, 36, 60)
    }
}

/// The accent for a run of right answers (and, in LINES > ATONAL, a note copied unsure).
pub(crate) fn acc_col() -> Color32 {
    if dark_skin() {
        Color32::from_rgb(255, 176, 64)
    } else {
        Color32::from_rgb(190, 104, 16)
    }
}

/// A chord tone's colour, as the necks and the triad map colour them: the root red, the 3rd (or the note in its
/// place) blue, the 5th green, the 6th and 7th orange, the tensions purple.
fn tone_col(t: i32) -> Color32 {
    match t {
        0 | 12 => Color32::from_rgb(235, 64, 64),
        2..=5 | 16 => Color32::from_rgb(64, 140, 255),
        6..=8 | 19 => Color32::from_rgb(56, 196, 90),
        9..=11 | 22 | 23 => Color32::from_rgb(255, 150, 40),
        _ => Color32::from_rgb(178, 96, 255),
    }
}

/// Each drill's colour, a dot beside the drill menu.
fn drill_col(d: usize) -> Color32 {
    if d > NECK {
        return crate::esp_draw::root_col();
    }
    if d == NECK {
        return tone_col(7);
    }
    if d >= ATONAL {
        // the atonal ones all purple
        return tone_col(14);
    }
    tone_col([0, 4, 7, 10, 14, 3, 19, 11][d % 8])
}

/// Answer `i` is right: the one asked, or (CHORD QUALITIES) a chord the notes heard spell just as well.
fn answer_right(drill: usize, q: &Question, pool: &[usize], i: usize) -> bool {
    if drill == 11 {
        return i == q.right;
    }
    i == q.answer || (drill == 0 && pool.get(i).is_some_and(|c| fits(&CHORDS[*c], &q.pcs)))
}

/// The answer pill that is right: the one asked, or for VERTICALS the right chord name among the four.
fn right_pill(drill: usize, q: &Question) -> usize {
    if drill == 11 {
        q.right
    } else {
        q.answer
    }
}

/// VERTICALS, what it was: the scale, where the stack starts, its notes spelt.
fn vertical_reveal(scale: usize, mode: usize, root: i32) -> String {
    let e = &EXOTICS[scale];
    let tonic = (root - exotic_steps(e)[mode]).rem_euclid(12) as usize;
    let names = exotic_names(e, tonic);
    let notes: Vec<String> = (0..7).map(|j| names[(mode + 2 * j) % 7].clone()).collect();
    // (the key just before the notes, so a key of A reads as the note)
    if mode == 0 {
        format!("{} IN 3RDS ON {}: {}", e.name, KEYS[tonic], notes.join(" "))
    } else {
        format!("{} FROM ITS {}, ON {}: {}", e.name, MODE_WORDS[mode], KEYS[tonic], notes.join(" "))
    }
}

/// How likely each answer in play is to come up: the ones you miss more often, the one just asked less.
fn weights(st: &EarStats, names: &[&str], last: Option<usize>) -> Vec<f32> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let asked = st.asked.get(*n).copied().unwrap_or(0) as f32;
            let right = st.right.get(*n).copied().unwrap_or(0) as f32;
            let miss = (asked - right).max(0.0) / (asked + 3.0);
            let w = 1.0 + 3.0 * miss;
            if last == Some(i) {
                w * 0.35
            } else {
                w
            }
        })
        .collect()
}

/// The answers in play for a drill with this record.
fn level_of(st: &EarStats, drill: usize) -> usize {
    let all = answers(drill).len();
    if st.level == 0 {
        START.min(all)
    } else {
        st.level.within(START.min(all), all)
    }
}

/// Right over asked in these sessions (from day `from`), as a share.
fn share_since(st: &EarStats, from: i64) -> Option<(u32, u32)> {
    let (r, n) = st.sessions.iter().filter(|s| s.0 >= from).fold((0, 0), |a, s| (a.0 + s.1, a.1 + s.2));
    (n > 0).then_some((r, n))
}

// ------------------------------------------------------------------ the page

/// Where you are on the EAR page.
#[derive(Default)]
pub(crate) struct Ear {
    pub drill: usize,
    /// a drill is open (else the landing page shows)
    pub open: bool,
    /// intervals: up, down, together, mixed
    pub dir: u8,
    pub q: Option<Question>,
    /// the answer you picked for the question (None: not yet)
    pub given: Option<usize>,
    /// PLAY IT BACK: the notes you clicked, and whether they have been checked
    pub played: Vec<i32>,
    pub checked: bool,
    /// this session: asked, right, seconds spent (gaps over two minutes not counted), the last thing you did
    pub n: u32,
    pub right: u32,
    pub secs: f32,
    pub last: Option<Instant>,
    /// the session just finished: right, asked, minutes
    pub done: Option<(u32, u32, u32)>,
    /// CHORD QUALITIES: the root kept for SAME ROOT, your answer to "what's on top?", this session's top notes
    /// (asked, right), MY SET's chooser open
    pub same_root: Option<i32>,
    pub top_given: Option<usize>,
    pub top_n: (u32, u32),
    pub choose: bool,
    /// answers right in a row (this drill, since you opened it)
    pub streak: u32,
    /// this session, each answer right or not (the bar under the question count)
    pub marks: Vec<bool>,
    /// the sung drills: the check heard (HEAR IT), and how you marked yourself (right or not)
    pub heard: bool,
    pub marked: Option<bool>,
}

impl App {
    /// A test copy opened on a drill (BACKLINE_EAR=drill number) with a question asked and answered wrong (a sung
    /// one sung and marked right).
    pub(crate) fn ear_demo(&mut self, drill: usize) {
        self.ear = Ear { drill: drill.min(DRILLS.len() - 1), open: true, ..Default::default() };
        if self.ear.drill > NECK {
            if let Ok(how) = std::env::var("BACKLINE_ESP") {
                self.esp_demo(&how);
            }
            return;
        }
        if self.ear.drill == NECK {
            if let Ok(how) = std::env::var("BACKLINE_NN") {
                self.nn_demo(&how);
            }
            return;
        }
        let kind = self.ear_kind();
        let (_, level, pool) = self.ear_in_play();
        let q = match kind {
            0 => ask_chord(&pool, &vec![1.0; level], self.ear_copts(), None, 11),
            10 => build_run(&self.store.ear_atonal),
            12 => self.ear_line(),
            _ => ask(kind, level, &vec![1.0; level], self.ear_opt(), 11),
        };
        let right = right_pill(kind, &q);
        let count = if kind == 11 { q.choices.len() } else { level };
        if self.ear.drill == 7 {
            self.ear.played = q.lick.iter().map(|m| m + 2).collect();
            self.ear.checked = true;
        } else if self.ear_sung() {
            self.ear.heard = true;
            self.ear.marked = Some(true);
            self.ear.streak = 3;
        } else if std::env::var("BACKLINE_EAR_OK").is_ok() {
            // (BACKLINE_EAR_OK: answered right, five in a row, waiting on "what's on top?")
            self.ear.given = Some(right);
            self.ear.streak = 5;
            self.store.ear_chords.top = true;
        } else {
            self.ear.given = Some((right + 1) % count.max(1));
        }
        self.ear.n = 6.min(self.ear_session() - 1);
        self.ear.right = 4.min(self.ear.n);
        self.ear.marks = [true, true, false, true, true, false][..self.ear.n as usize].to_vec();
        self.ear.q = Some(q);
    }

    /// The drill the questions are built for: the one picked, or CELLS as three-note sets.
    fn ear_kind(&self) -> usize {
        let d = self.ear.drill.min(DRILLS.len() - 1);
        if d == 9 && self.store.ear_atonal.trichords {
            TRICHORD
        } else {
            d
        }
    }

    /// The drill is sung: you mark yourself right or not.
    fn ear_sung(&self) -> bool {
        let k = self.ear_kind();
        k == 10 || k == 12 || (k == 8 && self.store.ear_atonal.sing_first)
    }

    /// Questions in a session: fewer for the sung scales and lines.
    fn ear_session(&self) -> u32 {
        match self.ear_kind() {
            10 => 4,
            12 if !self.store.ear_atonal.next_note => 5,
            12 => 10,
            _ => SESSION,
        }
    }

    /// How a question is asked (its `opt`): the direction; FREE INTERVALS sung first (+4), in the high voice (+8);
    /// VERTICALS from any mode (1).
    fn ear_opt(&self) -> u8 {
        let a = &self.store.ear_atonal;
        match self.ear_kind() {
            8 => self.ear.dir + if a.sing_first { 4 } else { 0 } + if a.range == 1 { 8 } else { 0 },
            11 => a.modes as u8,
            _ => self.ear.dir,
        }
    }

    /// SIGHT-SING's line: the day's (the same all day, until you ask for a new one), or for NEXT NOTE a new one.
    fn ear_line(&mut self) -> Question {
        let today = crate::store::today_days();
        if self.store.ear_atonal.line_day != today {
            self.store.ear_atonal.line_day = today;
            self.store.ear_atonal.line_n = 0;
            self.store_dirty = true;
        }
        let a = self.store.ear_atonal.clone();
        // (seeds two apart: the number maker takes a seed and the one after it for the same)
        let seed = if a.next_note { clock_seed() } else { (a.line_day as u64 * 7919 + a.line_n as u64) << 1 };
        build_sight(seed, a.next_note, a.range, a.syllables, a.speed)
    }

    fn ear_stats(&mut self) -> &mut EarStats {
        let key = if self.ear_kind() == TRICHORD { TRICHORD_KEY } else { DRILLS[self.ear.drill.min(DRILLS.len() - 1)].key };
        self.store.ear.entry(key.to_string()).or_default()
    }

    /// The answers in play: their names, how many, and for CHORD QUALITIES the chords (places in CHORDS).
    fn ear_in_play(&mut self) -> (Vec<&'static str>, usize, Vec<usize>) {
        let drill = self.ear_kind();
        let st = self.ear_stats().clone();
        if drill == 0 {
            let pool = chord_pool(&self.store.ear_chords, &st);
            let names: Vec<&'static str> = pool.iter().map(|i| CHORDS[*i].label).collect();
            (names, pool.len(), pool)
        } else {
            (answers(drill), level_of(&st, drill), Vec::new())
        }
    }

    /// How CHORD QUALITIES plays its chords, from your choices.
    fn ear_copts(&self) -> ChordOpts {
        let o = &self.store.ear_chords;
        ChordOpts { voicing: o.voicing.min(VOICINGS.len() as u8 - 1), no_bass: o.no_bass, context: o.context }
    }

    /// Time on the page: what passed since you last did something, unless you walked away.
    fn ear_mark(&mut self) {
        let now = Instant::now();
        if let Some(l) = self.ear.last {
            let gap = now.duration_since(l).as_secs_f32();
            if gap <= 120.0 {
                self.ear.secs += gap;
            }
        }
        self.ear.last = Some(now);
    }

    /// Play these parts (a question, its arpeggio, an answer to compare).
    fn ear_play(&mut self, parts: &[Part]) {
        self.ear_play_after(parts, 0.0);
    }

    /// Play these parts after a soft wash of `wash` seconds (none: straight away).
    fn ear_play_after(&mut self, parts: &[Part], wash: f32) {
        if parts.is_empty() {
            return;
        }
        let lead = if wash > 0.0 { wash + 0.35 } else { 0.0 };
        let mut pcm = if wash > 0.0 { wash_sound(wash, clock_seed()) } else { Vec::new() };
        let off = (lead * band::RATE) as usize;
        let tune = render(parts);
        pcm.resize(pcm.len().max(off + tune.len()), 0);
        for (i, x) in tune.iter().enumerate() {
            pcm[off + i] = pcm[off + i].saturating_add(*x);
        }
        self.player.send(Cmd::StopOnce);
        self.player.send(Cmd::Once(pcm, 0.9));
        self.seq_play = Some((Instant::now(), lead + length(parts), "ear".to_string(), 1));
    }

    /// A soft two notes up for a right answer, one low quiet note for a wrong one, after what is still ringing.
    fn ear_chime(&mut self, ok: bool) {
        if self.store.ear_quiet {
            return;
        }
        let left = match &self.seq_play {
            Some((at, len, tag, _)) if tag == "ear" => (len - at.elapsed().as_secs_f32()).max(0.0),
            _ => 0.0,
        };
        let pcm = chime_sound(ok, (left + 0.15).min(3.0));
        self.player.send(Cmd::Once(pcm, 0.5));
    }

    /// The next question, played straight away (after a soft wash, where the drill clears your ear between them).
    fn ear_next(&mut self) {
        if self.ear.done.is_some() {
            self.ear.done = None;
            self.ear.n = 0;
            self.ear.right = 0;
            self.ear.secs = 0.0;
            self.ear.same_root = None;
            self.ear.top_n = (0, 0);
            self.ear.marks.clear();
        }
        let kind = self.ear_kind();
        let (names, level, pool) = self.ear_in_play();
        let last = self.ear.q.as_ref().map(|q| q.answer);
        let st = self.ear_stats().clone();
        let w = if matches!(kind, 7 | 10 | 12) { vec![1.0] } else { weights(&st, &names[..level], last) };
        let q = match kind {
            0 => {
                let root = if self.store.ear_chords.same_root {
                    Some(*self.ear.same_root.get_or_insert(Rng::new(clock_seed()).below(12) as i32))
                } else {
                    None
                };
                ask_chord(&pool, &w, self.ear_copts(), root, clock_seed())
            }
            10 => build_run(&self.store.ear_atonal),
            12 => self.ear_line(),
            _ => ask(kind, level, &w, self.ear_opt(), clock_seed()),
        };
        let wash = matches!(kind, 8 | 9 | 11 | TRICHORD) && self.store.ear_atonal.reset && self.ear.q.is_some();
        self.ear_play_after(&q.parts.clone(), if wash { 1.2 } else { 0.0 });
        self.ear.q = Some(q);
        self.ear.given = None;
        self.ear.top_given = None;
        self.ear.played.clear();
        self.ear.checked = false;
        self.ear.heard = false;
        self.ear.marked = None;
        if kind == 10 {
            self.ear.heard = true;
        }
        self.ear_mark();
    }

    /// A new question wanted, not played: the answers or the way of asking changed (a scale to sing, or the day's
    /// line, is built again to look at).
    fn ear_fresh(&mut self) {
        self.ear.q = None;
        self.ear.given = None;
        self.ear.top_given = None;
        self.ear.played.clear();
        self.ear.checked = false;
        self.ear.heard = false;
        self.ear.marked = None;
    }

    /// SCALE IN INTERVALS, on to the next: the next interval, the next scale after 10ths, the next key (up a 4th)
    /// after the last scale; played straight away.
    fn ear_run_next(&mut self) {
        let a = &mut self.store.ear_atonal;
        a.interval += 1;
        if a.interval >= RUN_INTERVALS.len() {
            a.interval = 0;
            a.scale += 1;
            if a.scale >= EXOTICS.len() {
                a.scale = 0;
                a.key = (a.key + 5) % 12;
            }
        }
        self.store_dirty = true;
        self.ear_next();
    }

    /// A sung question marked: right or not, noted against what was sung (the scale in its interval, the line, the
    /// interval).
    fn ear_self(&mut self, ok: bool) {
        let Some(q) = self.ear.q.clone() else { return };
        self.ear.marked = Some(ok);
        let kind = self.ear_kind();
        let asked = match kind {
            10 => format!("{} IN {}", EXOTICS[q.answer.min(EXOTICS.len() - 1)].name, RUN_INTERVALS[(q.opt as usize).min(7)]),
            12 => SIGHT_MODES[q.answer.min(1)].to_string(),
            _ => answers(kind).get(q.answer).copied().unwrap_or("?").to_string(),
        };
        let st = self.ear_stats();
        *st.asked.entry(asked.clone()).or_insert(0) += 1;
        if ok {
            *st.right.entry(asked).or_insert(0) += 1;
        }
        self.ear_scored(ok);
    }

    /// Note one answer in the drill's record (asked, given).
    fn ear_note(&mut self, asked: &str, given: &str) {
        let st = self.ear_stats();
        *st.asked.entry(asked.to_string()).or_insert(0) += 1;
        if asked == given {
            *st.right.entry(asked.to_string()).or_insert(0) += 1;
        } else {
            *st.mixups.entry(format!("{}>{}", asked, given)).or_insert(0) += 1;
        }
    }

    /// A question answered: right or not; the 20th ends the session.
    fn ear_scored(&mut self, ok: bool) {
        self.ear_mark();
        self.ear.n += 1;
        self.ear.right += ok as u32;
        self.ear.streak = if ok { self.ear.streak + 1 } else { 0 };
        self.ear.marks.push(ok);
        let streak = self.ear.streak;
        let st = self.ear_stats();
        st.best = st.best.max(streak);
        self.ear_chime(ok);
        if self.ear.n >= self.ear_session() {
            let (right, n) = (self.ear.right, self.ear.n);
            let secs = self.ear.secs.round() as u32;
            let today = crate::store::today_days();
            let st = self.ear_stats();
            st.sessions.push((today, right, n));
            if st.sessions.len() > 400 {
                st.sessions.remove(0);
            }
            if secs > 0 {
                let date = crate::store::today_str();
                *self.store.day_mut(&date).secs.entry(DIARY_LABEL.to_string()).or_insert(0) += secs;
            }
            self.ear.done = Some((right, n, (secs + 30) / 60));
        }
        self.store_dirty = true;
    }

    /// EAR: the drill menu, the question (A), your scores (B).
    pub(crate) fn ear_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        crate::tour::mark("EARVIEW", ui.clip_rect());
        self.seq_tick(ui.ctx());
        // the landing page until a drill is opened
        if !self.ear.open {
            return self.ear_home(ui, acts);
        }
        // the drills in a list down the left when there's room for it beside the drill; else in a menu
        let sc = crate::font::ui_scale();
        let list_w = 176.0 * sc;
        if ui.available_width() >= 720.0 * sc {
            let top = ui.cursor().min.y;
            let r = ui
                .horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(list_w);
                        ui.add_space(10.0);
                        self.ear_list(ui, acts, list_w);
                    });
                    ui.add_space(18.0);
                    ui.vertical(|ui| self.ear_drill(ui, acts, false));
                })
                .response
                .rect;
            // (a fine rule between)
            ui.painter().vline(r.min.x + list_w + 9.0, top + 10.0..=r.max.y - 8.0, Stroke::new(1.0_f32, pal().groove));
        } else {
            self.ear_drill(ui, acts, true);
        }
    }

    /// The drill open: its name (or, in a narrow window, the drills in a menu), its choices, then the drill.
    fn ear_drill(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, menu: bool) {
        ui.add_space(6.0);
        let drill = self.ear.drill.min(DRILLS.len() - 1);
        // (beside the list, a drill whose only choice is the chime has it on its title line, not a row of its own)
        let chime_up = !menu && drill != 1 && drill < ATONAL;
        if !menu {
            let top = ui.cursor().min.y;
            let right = ui.max_rect().max.x;
            title_line(ui, &drill_name(drill), 3.0, pal().ink);
            if chime_up {
                let r = egui::Rect::from_min_max(egui::pos2(right - 160.0, top), egui::pos2(right - 4.0, ui.cursor().min.y));
                let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
                if check_box(&mut cu, "CHIME", !self.store.ear_quiet).tip("Chime after each answer").clicked() {
                    self.store.ear_quiet = !self.store.ear_quiet;
                    self.store_dirty = true;
                }
            }
        } else if !self.path_on {
            // (the page's path over it names the page)
            title_line(ui, "EAR TRAINING", 3.0, pal().ink);
        }
        ui.add_space(4.0);
        // (the trainer's choices are its sentence: no row for them beside the list)
        if menu || !(drill == NECK + 1 || chime_up) {
            crate::views::centered_row(ui, "ear_0", |ui| {
                if menu {
                    if retro_btn(ui, "ALL DRILLS", false).tip("Ear training's drills, as tiles").clicked() {
                        self.ear.open = false;
                        acts.push(Action::StopSequence);
                    }
                    // the drill's colour
                    let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, bh()), Sense::hover());
                    ui.painter().circle_filled(r.center(), 5.0, drill_col(drill));
                    // the menu in its groups, each drill with its colour (one opened from elsewhere that isn't listed at the end)
                    let mut order: Vec<usize> = Vec::new();
                    let mut heads: Vec<(usize, &str)> = Vec::new();
                    for (head, list) in EAR_GROUPS.iter() {
                        heads.push((order.len(), *head));
                        order.extend(list.iter().copied());
                    }
                    if !order.contains(&drill) {
                        heads.push((order.len(), "MORE"));
                        order.push(drill);
                    }
                    let names: Vec<&str> = order.iter().map(|d| DRILLS[*d].name).collect();
                    let dots: Vec<Color32> = order.iter().map(|d| drill_col(*d)).collect();
                    let at = order.iter().position(|d| *d == drill).unwrap_or(0);
                    if let Some(i) = crate::dropdown_grouped(ui, "ear_drill", "DRILL", &names, at, &heads, &dots) {
                        if order[i] != drill {
                            self.ear_open(order[i], acts);
                        }
                    }
                }
                if drill == 1 || drill == 8 || drill == 9 {
                    let sung = drill == 8 && self.store.ear_atonal.sing_first;
                    if !sung {
                        if let Some(i) = crate::dropdown(ui, "ear_dir", "PLAYED", &DIRECTIONS, self.ear.dir as usize, 0.0) {
                            if i as u8 != self.ear.dir {
                                self.ear.dir = i as u8;
                                if drill != 1 {
                                    self.ear_fresh();
                                }
                            }
                        }
                    }
                }
                if drill == NECK {
                    self.nn_options(ui);
                    return;
                }
                if drill > NECK {
                    self.esp_options(ui, drill - NECK - 1);
                    return;
                }
                if drill >= ATONAL {
                    self.ear_atonal_options(ui, acts, drill);
                }
                if check_box(ui, "CHIME", !self.store.ear_quiet).tip("Chime after each answer").clicked() {
                    self.store.ear_quiet = !self.store.ear_quiet;
                    self.store_dirty = true;
                }
            });
        }
        // (the trainer says what it does in its sentence)
        if drill != NECK + 1 {
            para(ui, DRILLS[drill].about, pal().ink2);
        }
        if drill > NECK {
            self.esp_view(ui, drill - NECK - 1);
            ui.add_space(16.0);
            return;
        }
        if drill == NECK {
            self.nn_view(ui, acts, false);
            ui.add_space(16.0);
            return;
        }
        if drill == 0 {
            ui.add_space(6.0);
            self.ear_chord_controls(ui, acts);
        }
        ui.add_space(18.0);
        self.ear_question(ui, acts);
        ui.add_space(22.0);
        self.ear_scores(ui);
        ui.add_space(16.0);
    }

    /// CHORD QUALITIES: what's in play (levels, look-alikes or your own set, its choices beside it), then how the
    /// chords are played, one row each. A change starts a fresh question.
    fn ear_chord_controls(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let mut o = self.store.ear_chords.clone();
        crate::views::centered_row(ui, "ear_1", |ui| {
            if let Some(i) = crate::dropdown(ui, "ear_mode", "IN PLAY", &MODES, (o.mode as usize).min(2), 0.0) {
                o.mode = i as u8;
            }
            ui.add_space(6.0);
            match o.mode {
                1 => {
                    let mut sets: Vec<String> = ALIKES.iter().map(|s| s.join("  ")).collect();
                    sets.push(MIXUPS_SET.to_string());
                    let refs: Vec<&str> = sets.iter().map(|s| s.as_str()).collect();
                    if let Some(i) = crate::dropdown(ui, "ear_alike", "", &refs, o.alike.min(ALIKES.len()), 0.0) {
                        o.alike = i;
                    }
                }
                2 => {
                    let text = format!("CHOOSE CHORDS ({})", o.mine.len());
                    if retro_btn(ui, &text, self.ear.choose).tip("Choose chords from any level").clicked() {
                        self.ear.choose = !self.ear.choose;
                    }
                }
                // (the levels are the chips under this row)
                _ => {}
            }
        });
        if o.mode == 0 {
            ui.add_space(4.0);
            self.ear_level_chips(ui, &mut o);
        }
        if o.mode != self.store.ear_chords.mode {
            self.ear.choose = false;
        }
        if o.mode == 1 && o.alike >= ALIKES.len() && mixup_set(&self.ear_stats().clone()).len() < 2 {
            crate::views::dim_line(ui, "NO MIX-UPS YET: THE FIRST SET PLAYS UNTIL YOU HAVE SOME", 1.0, pal().dim);
        }
        if o.mode == 2 && self.ear.choose {
            // every chord, a row of ticks per level
            for (l, name) in LEVELS.iter().enumerate() {
                ui.add_space(4.0);
                mini_header(ui, name);
                crate::views::centered_row(ui, "ear_3", |ui| {
                    for i in level_chords(l) {
                        let label = CHORDS[i].label;
                        let on = o.mine.iter().any(|m| m == label);
                        if check_box(ui, label, on).clicked() {
                            if on {
                                o.mine.retain(|m| m != label);
                            } else {
                                o.mine.push(label.to_string());
                            }
                        }
                    }
                });
            }
            if o.mine.len() < 2 {
                crate::views::dim_line(ui, "SELECT TWO OR MORE", 1.0, pal().dim);
            }
        }
        ui.add_space(2.0);
        crate::views::centered_row(ui, "ear_4", |ui| {
            if let Some(i) = crate::dropdown(ui, "ear_voicing", "VOICING", &VOICINGS, (o.voicing as usize).min(5), 0.0) {
                o.voicing = i as u8;
            }
            if let Some(i) = crate::dropdown(ui, "ear_bass", "", &BASSES, o.no_bass as usize, 0.0) {
                o.no_bass = i == 1;
            }
        });
        // (two short rows, so each fits and sits centred)
        crate::views::centered_row(ui, "ear_bass_row", |ui| {
            if let Some(i) = crate::dropdown(ui, "ear_root", "", &ROOTS, o.same_root as usize, 0.0) {
                o.same_root = i == 1;
            }
            if check_box(ui, "TOP NOTE", o.top).on_hover_text("Also name the top note").clicked() {
                o.top = !o.top;
            }
            if check_box(ui, "IN CONTEXT", o.context).on_hover_text("Play after a ii-V (dominant as the V)").clicked() {
                o.context = !o.context;
            }
        });
        if o != self.store.ear_chords {
            let played = (o.voicing, o.no_bass, o.context) != {
                let s = &self.store.ear_chords;
                (s.voicing, s.no_bass, s.context)
            };
            let st = self.ear_stats().clone();
            let pool_moved = chord_pool(&o, &st) != chord_pool(&self.store.ear_chords, &st);
            if o.same_root != self.store.ear_chords.same_root {
                self.ear.same_root = None;
            }
            self.store.ear_chords = o;
            self.store_dirty = true;
            // a new set of answers (or a new sound) wants a new question
            if pool_moved || played {
                self.ear.q = None;
                self.ear.given = None;
                self.ear.top_given = None;
                acts.push(Action::StopSequence);
            }
        }
    }

    /// Layout A: the big PLAY, where you are in the session, the answers (or, sung, what to sing), then hear again /
    /// arpeggio / next.
    fn ear_question(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let drill = self.ear.drill.min(DRILLS.len() - 1);
        let kind = self.ear_kind();
        let sung = self.ear_sung();
        let session = self.ear_session();
        let next_note = self.store.ear_atonal.next_note;
        // a scale to sing, or the day's line to read, is there to look at before anything plays
        if self.ear.q.is_none() && (kind == 10 || (kind == 12 && !next_note)) {
            let q = if kind == 10 { build_run(&self.store.ear_atonal) } else { self.ear_line() };
            self.ear.q = Some(q);
        }
        let (names, level, pool) = self.ear_in_play();
        let top_on = drill == 0 && self.store.ear_chords.top;
        let mut top_pick: Option<usize> = None;
        let playing = self.seq_on("ear");
        let answered = self.ear.given.is_some() || self.ear.checked || self.ear.marked.is_some();
        let mut play = false;
        let mut next = false;
        let mut arp = false;
        let mut pick: Option<usize> = None;
        let mut mark: Option<bool> = None;
        let mut again = false;
        let mut new_line = false;
        let mut place = self.store.ear_atonal.clone();
        // the pair whose turn it is, while a scale in intervals plays
        let lit = match (&self.ear.q, &self.seq_play) {
            (Some(q), Some((t0, _, tag, _))) if kind == 10 && tag == "ear" => {
                let el = t0.elapsed().as_secs_f32();
                q.cues.iter().rposition(|c| *c <= el)
            }
            _ => None,
        };
        ui.vertical_centered(|ui| {
            // the big round PLAY (STOP while it sounds)
            let d = 96.0;
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(d), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let p = ui.painter();
            let c = r.center();
            let face = if resp.hovered() { pal().ink } else { pal().ink.gamma_multiply(0.88) };
            p.circle_filled(c, d / 2.0 - 3.0, face);
            p.circle_stroke(c, d / 2.0 - 1.0, Stroke::new(2.0_f32, pal().bar_txt));
            if playing {
                p.rect_filled(Rect::from_center_size(c, Vec2::splat(d * 0.26)), 3.0, pal().display);
            } else {
                let s = d * 0.2;
                let pts =
                    vec![Pos2::new(c.x - s * 0.7, c.y - s), Pos2::new(c.x + s * 1.1, c.y), Pos2::new(c.x - s * 0.7, c.y + s)];
                p.add(egui::Shape::convex_polygon(pts, pal().display, Stroke::NONE));
            }
            if resp.clicked() {
                if playing {
                    acts.push(Action::StopSequence);
                } else {
                    play = true;
                }
            }
            ui.add_space(10.0);
            // a centred line, wrapped to the room there is (a "\n" starts a new one)
            let line = |ui: &mut egui::Ui, text: &str, px: f32, col: Color32| {
                let room = (ui.available_width() - 24.0).max(60.0);
                for row in wrap(text, px, room) {
                    let h = 7.0 * spx(px) + 8.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
                    ptext_fit(ui.painter(), r.center(), Align::Center, &row, px, r.width() - 12.0, col);
                }
            };
            line(ui, DRILLS[drill].name, 2.2, pal().ink);
            let shown = (self.ear.n + (!answered && self.ear.q.is_some() && self.ear.done.is_none()) as u32).within(1, session);
            // (a scale is a run, the day's line a try)
            let word = match kind {
                10 => "RUN",
                12 if !next_note => "TRY",
                _ => "QUESTION",
            };
            let at = if self.ear.q.is_none() {
                "PRESS PLAY TO START".to_string()
            } else {
                format!("{} {} OF {}", word, shown, session)
            };
            line(ui, &at, 1.0, pal().ink2);
            if self.ear.q.is_some() {
                // the session so far: a block per question, green right, red wrong
                ui.add_space(4.0);
                let w = ui.available_width().min(280.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                let x0 = r.center().x - w / 2.0;
                let seg = w / session as f32;
                for k in 0..session as usize {
                    let cell = Rect::from_min_size(Pos2::new(x0 + k as f32 * seg + 1.0, r.min.y), Vec2::new(seg - 2.0, 6.0));
                    let col = match self.ear.marks.get(k) {
                        Some(true) => ok_col(),
                        Some(false) => bad_col(),
                        None => pal().panel_dk.gamma_multiply(0.6),
                    };
                    ui.painter().rect_filled(cell, 2.0, col);
                }
            }
            ui.add_space(14.0);

            if let Some(q) = self.ear.q.clone() {
                if drill == 7 {
                    self.ear_neck(ui, acts, &q);
                } else if kind == 10 {
                    // where you are, then the pairs to sing, each over its syllables
                    place_row(ui, &mut place);
                    ui.add_space(10.0);
                    cols_row(ui, &q.cols, lit, false);
                } else if sung {
                    // what to sing (and the line, names over syllables)
                    line(ui, &q.prompt, 1.5, pal().ink);
                    if kind == 12 {
                        ui.add_space(8.0);
                        // (NEXT NOTE keeps its last note to itself until you have heard it)
                        cols_row(ui, &q.cols, None, next_note && !self.ear.heard && !answered);
                    }
                } else {
                    // the answers in play: after answering, the right one lit, a wrong pick marked; a click on any of
                    // them then plays it on the same root, to compare
                    let labels: Vec<&str> =
                        if kind == 11 { q.choices.iter().map(|c| c.as_str()).collect() } else { names[..level].to_vec() };
                    let given = self.ear.given;
                    let right = |i: usize| answer_right(kind, &q, &pool, i);
                    let rp = right_pill(kind, &q);
                    if let Some(i) = centred_pills(ui, "ear_ans", &labels, |i| {
                        let lit = answered && (i == rp || (given == Some(i) && right(i)));
                        (lit, answered && given == Some(i) && !right(i))
                    }) {
                        pick = Some(i);
                    }
                }
                ui.add_space(12.0);
                // what it was
                if answered {
                    // (what was asked: the chord itself, for CHORD QUALITIES)
                    let asked = if drill == 0 {
                        CHORDS[q.chord.min(CHORDS.len() - 1)].label
                    } else if kind == 11 {
                        q.choices.get(q.right).map_or("?", |c| c.as_str())
                    } else {
                        names.get(q.answer).copied().unwrap_or("?")
                    };
                    // (a cell's name as a word: "it was Harmonic")
                    let worded = title_words(asked);
                    let asked = if kind == 9 { worded.as_str() } else { asked };
                    let ok = if drill == 7 {
                        self.ear.played.len() == q.lick.len()
                            && self.ear.played.iter().zip(q.lick.iter()).all(|(a, b)| (a - b).rem_euclid(12) == 0)
                    } else if sung {
                        self.ear.marked == Some(true)
                    } else {
                        self.ear.given.is_some_and(|g| answer_right(kind, &q, &pool, g))
                    };
                    let head = if ok && !sung && self.ear.given.is_some_and(|g| g != right_pill(kind, &q)) {
                        format!("Correct: the same notes as {}", asked)
                    } else if ok {
                        "CORRECT!".to_string()
                    } else if drill == 7 || sung {
                        "NOT QUITE".to_string()
                    } else {
                        // (numerals keep their case, so the words after the colon are written in normal case:
                        // "NOT QUITE: it was -7b5", never title-cased as a label)
                        format!("NOT QUITE: it was {}", asked)
                    };
                    line(ui, &head, if ok { 2.6 } else { 2.0 }, if ok { ok_col() } else { bad_col() });
                    // what sets the one you picked apart
                    if !ok && !sung {
                        if let Some(h) = self.ear.given.and_then(|g| wrong_hint(kind, &q, &pool, g)) {
                            line(ui, &h, 1.0, pal().ink);
                        }
                    }
                    // the run of right answers
                    let s = self.ear.streak;
                    if s >= 2 {
                        line(ui, &format!("{} IN A ROW", s), 1.5, acc_col());
                        let word = streak_word(s);
                        if !word.is_empty() {
                            let hi = if dark_skin() { Color32::from_rgb(255, 206, 120) } else { Color32::from_rgb(160, 80, 0) };
                            line(ui, word, 1.8, hi);
                        }
                    }
                    // (a sung line is already there, names over syllables)
                    if kind != 12 {
                        line(ui, &q.reveal, 1.0, pal().ink2);
                    }
                    if drill == 0 && top_on && !q.tops.is_empty() {
                        // the second question: the note on top
                        ui.add_space(8.0);
                        let tg = self.ear.top_given;
                        let head = match tg {
                            None => "WHAT'S ON TOP?".to_string(),
                            Some(t) if t == q.top => format!("ON TOP: {}. CORRECT", q.tops[q.top]),
                            Some(_) => format!("ON TOP: {}", q.tops[q.top]),
                        };
                        let col = match tg {
                            Some(t) if t == q.top => ok_col(),
                            Some(_) => bad_col(),
                            None => pal().ink,
                        };
                        line(ui, &head, 1.5, col);
                        if let Some(i) =
                            centred_pills(ui, "ear_top", &q.tops, |i| (tg.is_some() && i == q.top, tg == Some(i) && i != q.top))
                        {
                            top_pick = Some(i);
                        }
                        ui.add_space(4.0);
                    }
                    if drill == 0 && (!top_on || self.ear.top_given.is_some()) {
                        named_row(ui, &q.named);
                    }
                    if drill != 7 && !sung {
                        line(ui, "CLICK ANY ANSWER TO HEAR IT ON THE SAME ROOT", 1.0, pal().dim);
                    }
                    ui.add_space(8.0);
                }
                // hear again, as an arpeggio, next; sung: hear it, then mark yourself
                let mut row: Vec<&str> = Vec::new();
                if kind == 10 {
                    if answered {
                        row.extend(["SAME AGAIN", "NEXT"]);
                    } else if self.ear.heard {
                        row.extend(["GOT IT", "MISSED IT"]);
                    }
                } else if sung {
                    row.push(if kind == 12 && !next_note { "FIRST NOTE" } else { "HEAR AGAIN" });
                    row.push("HEAR IT");
                    if answered && kind == 12 && !next_note {
                        row.extend(["TRY AGAIN", "NEW LINE"]);
                    } else if answered {
                        row.push("NEXT");
                    } else if self.ear.heard {
                        row.extend(["GOT IT", "MISSED IT"]);
                    }
                } else {
                    row.push("HEAR AGAIN");
                    if !q.arp.is_empty() {
                        row.push(if kind == 11 { "HEAR AS A CHORD" } else { "HEAR AS ARPEGGIO" });
                    }
                    if answered {
                        row.push(if self.ear.done.is_some() { "NEW SESSION" } else { "NEXT" });
                    }
                }
                if let Some(i) = centred_pills(ui, "ear_row", &row, |_| (false, false)) {
                    match row[i] {
                        "HEAR AGAIN" | "FIRST NOTE" => play = true,
                        "HEAR AS ARPEGGIO" | "HEAR AS A CHORD" | "HEAR IT" => arp = true,
                        "GOT IT" => mark = Some(true),
                        "MISSED IT" => mark = Some(false),
                        "SAME AGAIN" | "TRY AGAIN" => again = true,
                        "NEW LINE" => new_line = true,
                        _ => next = true,
                    }
                }
                if let Some((right, n, mins)) = self.ear.done {
                    ui.add_space(10.0);
                    let pct = right * 100 / n.max(1);
                    line(ui, &format!("SESSION DONE: {} OF {} RIGHT ({}%)", right, n, pct), 2.0, pal().ink);
                    let more = if pct >= 80 && level < names.len() && !sung { "  -  READY FOR MORE ANSWERS" } else { "" };
                    line(ui, &format!("{} MIN IN YOUR PRACTICE DIARY{}", mins.max(1), more), 1.0, pal().ink2);
                }
            }
        });
        if play {
            match self.ear.q.clone() {
                Some(q) => {
                    self.ear_play(&q.parts);
                    self.ear_mark();
                    if kind == 10 {
                        self.ear.heard = true;
                    }
                }
                None => self.ear_next(),
            }
        }
        if arp {
            if let Some(q) = self.ear.q.clone() {
                self.ear_play(&q.arp);
                self.ear_mark();
                if sung {
                    self.ear.heard = true;
                }
            }
        }
        if let Some(ok) = mark {
            self.ear_self(ok);
        }
        if again {
            self.ear_next();
        }
        if new_line {
            self.store.ear_atonal.line_n += 1;
            self.store_dirty = true;
            self.ear_next();
        }
        if next {
            if kind == 10 {
                self.ear_run_next();
            } else {
                self.ear_next();
            }
        }
        if place != self.store.ear_atonal {
            // somewhere else in the scales: the new place to look at, nothing playing
            self.store.ear_atonal = place;
            self.store_dirty = true;
            self.ear_fresh();
            acts.push(Action::StopSequence);
        }
        if let (Some(i), Some(q)) = (pick, self.ear.q.clone()) {
            if self.ear.given.is_none() {
                self.ear.given = Some(i);
                let ok = answer_right(kind, &q, &pool, i);
                // (VERTICALS: what you took it for is the scale the chord you picked comes from)
                let given = if kind == 11 { q.choice_src.get(i).and_then(|c| answers(11).get(c.0).copied()) } else { None };
                let given = given.or_else(|| names.get(i).copied()).unwrap_or("?");
                let asked = names.get(q.answer).copied().unwrap_or("?");
                self.ear_note(asked, if ok { asked } else { given });
                self.ear_scored(ok);
            } else {
                // the answer picked, built the same way on the same root
                let other = match kind {
                    0 => build_chord(pool.get(i).copied().unwrap_or(0), q.root, q.seed, q.copts).parts,
                    11 => {
                        let (s, m) = q.choice_src.get(i).copied().unwrap_or((0, 0));
                        let notes = stack_notes(s, m, q.root);
                        vec![Part {
                            at: 0.0,
                            steps: notes.iter().map(|m| vec![*m]).collect(),
                            gap: 0.38,
                            clean: false,
                            tick: false,
                        }]
                    }
                    _ => build(kind, i, q.root, q.seed, q.opt, level).parts,
                };
                self.ear_play(&other);
            }
        }
        if let (Some(i), Some(q)) = (top_pick, self.ear.q.clone()) {
            if self.ear.top_given.is_none() {
                self.ear.top_given = Some(i);
                self.ear.top_n.0 += 1;
                self.ear.top_n.1 += (i == q.top) as u32;
                let (asked, given) = (q.tops[q.top], q.tops[i]);
                let st = self.store.ear.entry(TOP_KEY.to_string()).or_default();
                *st.asked.entry(asked.to_string()).or_insert(0) += 1;
                if i == q.top {
                    *st.right.entry(asked.to_string()).or_insert(0) += 1;
                } else {
                    *st.mixups.entry(format!("{}>{}", asked, given)).or_insert(0) += 1;
                }
                self.store_dirty = true;
            }
        }
    }

    /// PLAY IT BACK: click the notes you played on the neck, in order; they are checked once there are as many as
    /// in the lick.
    fn ear_neck(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, q: &Question) {
        let sharps = lines::key_sharps(q.root);
        let w = ui.available_width().min(760.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 132.0), Sense::hover());
        let rect = Rect::from_min_max(r.min + Vec2::new(4.0, 4.0), r.max - Vec2::new(4.0, 18.0));
        let mut shape: [Option<u8>; 6] = [None; 6];
        if let Some(&m) = self.ear.played.last() {
            // the last note clicked, where it is
            if let Some(s) = (0..6).rev().find(|&s| m >= theory::STANDARD[s] && m - theory::STANDARD[s] <= 15) {
                shape[s] = Some((m - theory::STANDARD[s]) as u8);
            }
        }
        if let Some((s, f)) = crate::fretboard::neck(ui, rect, &shape, 15, !self.ear.checked, "ear_neck", None, &[], true) {
            let fret = f.or(shape[s]).unwrap_or(0) as i32;
            let m = theory::STANDARD[s] + fret;
            acts.push(Action::PlayNotes(vec![m]));
            if self.ear.played.len() < q.lick.len() {
                self.ear.played.push(m);
            }
            if self.ear.played.len() == q.lick.len() {
                self.ear_check(q);
            }
        }
        ui.add_space(6.0);
        let mut said: Vec<String> = self.ear.played.iter().map(|m| nm(*m, sharps)).collect();
        while said.len() < q.lick.len() {
            said.push("_".to_string());
        }
        let text = format!("KEY OF {}     YOUR NOTES:  {}", nm(q.root, sharps), said.join("  "));
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0 * spx(1.5) + 8.0), Sense::hover());
        ptext_fit(ui.painter(), r.center(), Align::Center, &text, 1.5, r.width() - 12.0, pal().ink);
        if !self.ear.checked && !self.ear.played.is_empty() {
            ui.add_space(6.0);
            if let Some(i) = centred_pills(ui, "ear_undo", &["UNDO", "CLEAR"], |_| (false, false)) {
                if i == 0 {
                    self.ear.played.pop();
                } else {
                    self.ear.played.clear();
                }
            }
        }
    }

    /// PLAY IT BACK: each note you clicked against the lick's (any octave counts).
    fn ear_check(&mut self, q: &Question) {
        self.ear.checked = true;
        let mut all = true;
        for (k, d) in q.lick_deg.iter().enumerate() {
            let asked = DEGREES[*d].0;
            let given = self.ear.played.get(k).map_or("?", |p| degree_label(p - q.root));
            all &= asked == given;
            self.ear_note(asked, given);
        }
        self.ear_scored(all);
    }

    /// Layout B: this session and this week, the answers in play (and MORE ANSWERS), what you mix up most.
    fn ear_scores(&mut self, ui: &mut egui::Ui) {
        let drill = self.ear_kind();
        let (_, level, pool) = self.ear_in_play();
        let names = answers(drill);
        // (the sung scales and lines have no answers to grow or mix up)
        let sung = drill == 10 || drill == 12;
        let st = self.ear_stats().clone();
        section_header(ui, "YOUR SCORE");
        ui.add_space(6.0);
        let today = crate::store::today_days();
        let pct = |r: u32, n: u32| if n == 0 { "-".to_string() } else { format!("{}%", r * 100 / n) };
        let session = if self.ear.done.is_some() { (0, 0) } else { (self.ear.right, self.ear.n) };
        let week = share_since(&st, today - 6).unwrap_or((0, 0));
        let week = (week.0 + session.0, week.1 + session.1);
        let (sr, sn) = match self.ear.done {
            Some((r, n, _)) => (r, n),
            None => session,
        };
        let play_tile = match drill {
            0 => (level.to_string(), "CHORDS IN PLAY"),
            7 => (format!("{} OF {}", level, names.len()), "NOTES IN PLAY"),
            10 => (format!("{} OF {}", self.store.ear_atonal.scale.min(EXOTICS.len() - 1) + 1, EXOTICS.len()), "SCALE"),
            11 => (format!("{} OF {}", level, names.len()), "SCALES IN PLAY"),
            12 => (st.asked.values().sum::<u32>().to_string(), "SUNG"),
            _ => (format!("{} OF {}", level, names.len()), "ANSWERS IN PLAY"),
        };
        let tiles = [
            (pct(sr, sn), "THIS SESSION".to_string()),
            (pct(week.0, week.1), "THIS WEEK".to_string()),
            (play_tile.0, play_tile.1.to_string()),
            (st.best.max(self.ear.streak).to_string(), "BEST RUN".to_string()),
        ];
        let tw = ((ui.available_width() - 28.0) / 4.0).clamp(80.0, 150.0);
        ui.horizontal_wrapped(|ui| {
            for (big, small) in tiles.iter() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(tw, 62.0), Sense::hover());
                let p = ui.painter();
                p.rect_stroke(r.shrink(2.0), 6.0, Stroke::new(1.0_f32, pal().panel_dk));
                ptext_fit(p, Pos2::new(r.center().x, r.min.y + 24.0), Align::Center, big, 3.0, r.width() - 12.0, pal().ink);
                ptext_fit(p, Pos2::new(r.center().x, r.max.y - 13.0), Align::Center, small, 1.0, r.width() - 12.0, pal().dim);
            }
        });
        ui.add_space(6.0);
        // more answers once a session goes 80% or better (this one, ten questions in, or the last one finished)
        let now_ok = sn >= 10 && sr * 100 >= sn * 80;
        let last_ok = st.sessions.last().is_some_and(|s| s.2 > 0 && s.1 * 100 >= s.2 * 80);
        if drill == 0 {
            self.ear_chord_growth(ui, now_ok || last_ok);
        } else if !sung {
            if level < names.len() {
                ui.horizontal_wrapped(|ui| {
                    if now_ok || last_ok {
                        let next: Vec<&str> = names[level..(level + 2).min(names.len())].to_vec();
                        if retro_btn(ui, "MORE ANSWERS", false).tip(format!("Add {}", next.join(" and "))).clicked() {
                            let all = names.len();
                            let st = self.ear_stats();
                            st.level = (level + 2).min(all);
                            self.store_dirty = true;
                        }
                    } else {
                        crate::views::dim_line(ui, "SCORE 80% IN A SESSION TO UNLOCK MORE ANSWERS", 1.0, pal().dim);
                    }
                });
            }
            if level > START.min(names.len()) {
                ui.horizontal_wrapped(|ui| {
                    if retro_btn(ui, "FEWER ANSWERS", false).tip("Fewer answers").clicked() {
                        let st = self.ear_stats();
                        st.level = level.saturating_sub(2).max(START);
                        self.store_dirty = true;
                    }
                });
            }
        }
        if drill == 0 {
            // each chord in play, the weakest first
            let mut how: Vec<(u32, String)> = pool
                .iter()
                .filter_map(|c| {
                    let l = CHORDS[*c].label;
                    let n = st.asked.get(l).copied().unwrap_or(0);
                    let r = st.right.get(l).copied().unwrap_or(0).min(n);
                    (n > 0).then(|| (r * 100 / n, format!("{}  {}%", l, r * 100 / n)))
                })
                .collect();
            how.sort_by_key(|h| h.0);
            if !how.is_empty() {
                ui.add_space(10.0);
                section_header(ui, "CHORD BY CHORD");
                chips(ui, &how.into_iter().take(10).map(|h| h.1).collect::<Vec<_>>());
            }
            if self.store.ear_chords.top && self.ear.top_n.0 > 0 {
                let (n, r) = self.ear.top_n;
                crate::views::dim_line(ui, &format!("WHAT'S ON TOP: {} OF {} RIGHT THIS SESSION", r, n), 1.0, pal().ink2);
            }
        }
        if sung {
            // what you miss most, the weakest first
            ui.add_space(10.0);
            section_header(ui, "MISSED MOST");
            let mut how: Vec<(u32, String)> = st
                .asked
                .iter()
                .filter(|(_, n)| **n > 0)
                .map(|(k, n)| {
                    let r = st.right.get(k).copied().unwrap_or(0).min(*n);
                    (r * 100 / n, format!("{}  {}%", k, r * 100 / n))
                })
                .filter(|h| h.0 < 100)
                .collect();
            how.sort();
            if how.is_empty() {
                crate::views::dim_line(ui, "NOTHING YET. MARK YOURSELF AFTER EACH RUN.", 1.0, pal().dim);
            } else {
                chips(ui, &how.into_iter().take(4).map(|h| h.1).collect::<Vec<_>>());
            }
            return;
        }
        // what you take for what, most often first
        ui.add_space(10.0);
        section_header(ui, "MIXED UP MOST");
        let mut mix: Vec<(&String, &u32)> = st.mixups.iter().filter(|m| *m.1 > 0).collect();
        mix.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        if mix.is_empty() {
            crate::views::dim_line(ui, "NOTHING YET. THE ANSWERS YOU MISS COME UP MORE OFTEN.", 1.0, pal().dim);
        } else {
            let texts: Vec<String> = mix
                .iter()
                .take(4)
                .map(|(k, n)| {
                    let (a, b) = k.split_once('>').unwrap_or((k.as_str(), ""));
                    format!("{} HEARD AS {}  x{}", a, b, n)
                })
                .collect();
            chips(ui, &texts);
            let drilled = drill == 0 && self.store.ear_chords.mode == 1 && self.store.ear_chords.alike >= ALIKES.len();
            let hint = if drill == 0 && !drilled {
                "THESE COME UP MORE OFTEN. DRILL THEM HEAD TO HEAD: IN PLAY - LOOK-ALIKES - YOUR MIX-UPS."
            } else {
                "THESE COME UP MORE OFTEN UNTIL YOU GET THEM."
            };
            crate::views::dim_line(ui, hint, 1.0, pal().dim);
        }
    }

    /// The atonal drills' choices, in the row with the drill menu. A change asks afresh.
    fn ear_atonal_options(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, drill: usize) {
        let mut a = self.store.ear_atonal.clone();
        let syllables = |ui: &mut egui::Ui, a: &mut crate::store::EarAtonal| {
            if let Some(i) = crate::dropdown(ui, "ear_syl", "SYLLABLES", &SYLLABLES, (a.syllables as usize).min(2), 0.0) {
                a.syllables = i as u8;
            }
        };
        let voice = |ui: &mut egui::Ui, a: &mut crate::store::EarAtonal| {
            if let Some(i) = crate::dropdown(ui, "ear_speed", "SPEED", &SPEEDS, (a.speed as usize).min(2), 0.0) {
                a.speed = i as u8;
            }
            if let Some(i) = crate::dropdown(ui, "ear_range", "", &RANGES, (a.range as usize).min(1), 0.0) {
                a.range = i as u8;
            }
        };
        match drill {
            8 => {
                if check_box(ui, "SING FIRST", a.sing_first)
                    .tip("Sing the interval from the first note, then hear it")
                    .clicked()
                {
                    a.sing_first = !a.sing_first;
                }
                if a.sing_first {
                    if let Some(i) = crate::dropdown(ui, "ear_range", "", &RANGES, (a.range as usize).min(1), 0.0) {
                        a.range = i as u8;
                    }
                }
            }
            9 => {
                if let Some(i) = crate::dropdown(ui, "ear_cells", "", &["TETRACHORDS", "TRICHORDS"], a.trichords as usize, 0.0) {
                    a.trichords = i == 1;
                }
            }
            10 => {
                syllables(ui, &mut a);
                if let Some(i) = crate::dropdown(ui, "ear_how", "", &SING_HOW, a.ahead as usize, 0.0) {
                    a.ahead = i == 1;
                }
                voice(ui, &mut a);
            }
            11 => {
                if let Some(i) = crate::dropdown(ui, "ear_modes", "", &["FROM THE ROOT", "FROM ANY MODE"], a.modes as usize, 0.0)
                {
                    a.modes = i == 1;
                }
            }
            _ => {
                if let Some(i) = crate::dropdown(ui, "ear_sight", "", &SIGHT_MODES, a.next_note as usize, 0.0) {
                    a.next_note = i == 1;
                }
                syllables(ui, &mut a);
                voice(ui, &mut a);
            }
        }
        if matches!(drill, 8 | 9 | 11)
            && check_box(ui, "RESET", a.reset).tip("Soft wash between questions to clear the ear").clicked()
        {
            a.reset = !a.reset;
        }
        if a != self.store.ear_atonal {
            // (the wash alone changes nothing about the question)
            let only_wash = crate::store::EarAtonal { reset: a.reset, ..self.store.ear_atonal.clone() } == a;
            self.store.ear_atonal = a;
            self.store_dirty = true;
            if !only_wash {
                self.ear_fresh();
                acts.push(Action::StopSequence);
            }
        }
    }

    /// CHORD QUALITIES' levels as chips you switch on: a dot for each of a level's chords, filled when it's in play,
    /// and how many are; the level still growing stands out; one that's off says how many chords it holds. Under them
    /// the chords in play, and this session's score against the 80% that brings in the next ones.
    fn ear_level_chips(&mut self, ui: &mut egui::Ui, o: &mut crate::store::EarChords) {
        let sc = crate::font::ui_scale();
        let st = self.ear_stats().clone();
        let pool = chord_pool(o, &st);
        let mut lv: Vec<usize> = o.levels.iter().copied().filter(|l| *l < LEVELS.len()).collect();
        lv.sort();
        let grow = lv.iter().copied().find(|l| level_in_play(o, *l) < level_chords(*l).len());
        // (every chip the same height, so switching one moves nothing)
        let w = ((ui.available_width() - 8.0 * (LEVELS.len() as f32 - 1.0) - 4.0) / LEVELS.len() as f32).clamp(128.0, 172.0 * sc);
        let per_row = ((w - 20.0) / 11.0).floor().max(1.0) as usize;
        let rows = (0..LEVELS.len()).map(|l| level_chords(l).len().div_ceil(per_row)).max().unwrap_or(1);
        let h = 30.0 + rows as f32 * 11.0 + 16.0;
        let mut flip: Option<usize> = None;
        crate::views::centered_row(ui, "ear_chips", |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (l, name) in LEVELS.iter().enumerate() {
                let on = lv.contains(&l);
                let chords = level_chords(l);
                let have = if on { level_in_play(o, l) } else { 0 };
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(if !on { "Bring it in" } else if lv.len() > 1 { "In play · Leave it out" } else { "In play" });
                let p = ui.painter();
                let lead = grow == Some(l);
                let (fill, ink) = if lead {
                    (pal().display, pal().bar_txt)
                } else if on {
                    (pal().display.lerp_to_gamma(pal().panel_lt, 0.4), pal().ink)
                } else {
                    (Color32::TRANSPARENT, pal().ink2)
                };
                p.rect_filled(r, crate::corner(), fill);
                p.rect_stroke(r, crate::corner(), Stroke::new(1.0_f32, if resp.hovered() { pal().ink } else if on { pal().ink2 } else { pal().groove }));
                let inn = r.shrink2(Vec2::new(10.0, 8.0));
                let title = if crate::winamp_ui::chrome_on() { crate::winamp_ui::display_case(name).into_owned() } else { name.to_string() };
                // (a "+" on a chip to bring in; how many are in play on its bottom line, so the name has the width)
                let sw = if on { 0.0 } else { text_w("+", 1.4) + 8.0 };
                crate::winamp_ui::as_title(|| crate::ui_text(p, Pos2::new(inn.min.x, inn.min.y + 6.0), Align::Min, &title, 1.8, inn.width() - sw, ink));
                if !on {
                    ptext(p, Pos2::new(inn.max.x, inn.min.y + 6.0), Align::Max, "+", 1.4, ink);
                }
                for (k, c) in chords.iter().enumerate() {
                    let at = Pos2::new(inn.min.x + 4.0 + (k % per_row) as f32 * 11.0, inn.min.y + 24.0 + (k / per_row) as f32 * 11.0);
                    if on && pool.contains(c) {
                        p.circle_filled(at, 3.6, ink);
                    } else {
                        p.circle_stroke(at, 3.2, Stroke::new(1.2_f32, ink.gamma_multiply(if on { 1.0 } else { 0.7 })));
                    }
                }
                let foot = if !on {
                    format!("{} CHORDS", chords.len())
                } else if have >= chords.len() {
                    format!("ALL {} IN PLAY", chords.len())
                } else {
                    format!("{} OF {} IN PLAY", have, chords.len())
                };
                ptext(p, Pos2::new(inn.min.x, inn.max.y - 4.0), Align::Min, &foot, 1.1, if on { ink } else { pal().dim });
                if resp.clicked() {
                    flip = Some(l);
                }
            }
        });
        if let Some(l) = flip {
            if o.levels.contains(&l) {
                if o.levels.len() > 1 {
                    o.levels.retain(|x| *x != l);
                }
            } else {
                o.levels.push(l);
                o.levels.sort();
            }
        }
        // the chords in play, as their symbols
        ui.add_space(6.0);
        crate::views::centered_row(ui, "ear_inplay", |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
            crate::views::label(ui, "IN PLAY", 0.0);
            for c in &pool {
                let t = CHORDS[*c].label;
                let (r, _) = ui.allocate_exact_size(Vec2::new(text_w(t, 1.8).max(14.0) + 14.0, bh() - 2.0), Sense::hover());
                let p = ui.painter();
                p.rect_stroke(r, crate::corner(), Stroke::new(1.0_f32, pal().groove));
                crate::font::keep_caps(|| ptext(p, r.center(), Align::Center, t, 1.8, pal().ink));
            }
        });
        // this session against the 80% that brings in the next chords
        let next: Vec<&str> = grow
            .map(|l| {
                let have = level_in_play(o, l);
                let all = level_chords(l);
                all[have..(have + 2).min(all.len())].iter().map(|c| CHORDS[*c].label).collect()
            })
            .unwrap_or_default();
        let (n, right) = (self.ear.n, self.ear.right);
        ui.add_space(4.0);
        crate::views::centered_row(ui, "ear_unlock", |ui| {
            let pct = if n > 0 { right as f32 / n as f32 } else { 0.0 };
            let words = if n > 0 { format!("THIS SESSION {}%", (pct * 100.0).round()) } else { "THIS SESSION".to_string() };
            crate::views::label(ui, &words, 0.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(260.0 * sc, bh()), Sense::hover());
            let bar = Rect::from_center_size(r.center(), Vec2::new(r.width(), 9.0));
            let p = ui.painter();
            p.rect_filled(bar, 4.5, pal().groove.gamma_multiply(0.6));
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * pct, bar.height())), 4.5, pal().ink2);
            let x = bar.min.x + bar.width() * 0.8;
            p.vline(x, bar.min.y - 5.0..=bar.max.y + 5.0, Stroke::new(2.0_f32, ok_col()));
            let tail = if next.is_empty() { "ALL OF THESE LEVELS IN PLAY".to_string() } else { format!("80% BRINGS IN {}", next.join(" AND ")) };
            crate::views::label(ui, &tail, 0.0);
        });
    }

    /// CHORD QUALITIES, by levels: two more chords of the first level ticked that has more, once you get 80%; and
    /// back to fewer.
    fn ear_chord_growth(&mut self, ui: &mut egui::Ui, ready: bool) {
        let o = self.store.ear_chords.clone();
        if o.mode != 0 {
            return;
        }
        let mut lv: Vec<usize> = o.levels.iter().copied().filter(|l| *l < LEVELS.len()).collect();
        lv.sort();
        lv.dedup();
        let grow = lv.iter().copied().find(|l| level_in_play(&o, *l) < level_chords(*l).len());
        let shrink = lv.iter().rev().copied().find(|l| level_in_play(&o, *l) > START.min(level_chords(*l).len()));
        let mut set: Option<(usize, usize)> = None;
        let mut hint = false;
        // the buttons centred under the score; what earns more chords on a centred line of its own
        crate::views::centered_row(ui, "ear_growth", |ui| {
            if let Some(l) = grow {
                let have = level_in_play(&o, l);
                let all = level_chords(l);
                if ready {
                    let next: Vec<&str> = all[have..(have + 2).min(all.len())].iter().map(|c| CHORDS[*c].label).collect();
                    if retro_btn(ui, "MORE CHORDS", false).tip(format!("Add {}", next.join(" and "))).clicked() {
                        set = Some((l, (have + 2).min(all.len())));
                    }
                } else {
                    hint = true;
                }
            }
            if let Some(l) = shrink {
                if retro_btn(ui, "FEWER CHORDS", false).tip(format!("Fewer {}", LEVELS[l].to_lowercase())).clicked() {
                    set = Some((l, level_in_play(&o, l).saturating_sub(2).max(START)));
                }
            }
        });
        if hint {
            crate::views::dim_centered(ui, "SCORE 80% IN A SESSION TO UNLOCK MORE CHORDS");
        }
        if let Some((l, n)) = set {
            let g = &mut self.store.ear_chords.grown;
            if g.len() <= l {
                g.resize(l + 1, 0);
            }
            g[l] = n;
            self.store_dirty = true;
        }
    }
}

/// A chord's notes low to high, each over its degree, both in the degree's colour, centred (more rows if narrow).
fn named_row(ui: &mut egui::Ui, named: &[(String, &'static str, i32)]) {
    if named.is_empty() {
        return;
    }
    let gap = 12.0;
    let cols: Vec<f32> = named.iter().map(|(n, d, _)| text_w(n, 1.5).max(text_w(d, 1.0)) + gap).collect();
    let room = (ui.available_width() - 24.0).max(60.0);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut w = 0.0;
    for (i, cw) in cols.iter().enumerate() {
        if w + cw > room && !rows.last().unwrap().is_empty() {
            rows.push(Vec::new());
            w = 0.0;
        }
        rows.last_mut().unwrap().push(i);
        w += cw;
    }
    let (hn, hd) = (7.0 * spx(1.5) + 4.0, 7.0 * spx(1.0) + 6.0);
    for row in rows {
        let total: f32 = row.iter().map(|i| cols[*i]).sum();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), hn + hd), Sense::hover());
        let mut x = r.center().x - total / 2.0;
        let p = ui.painter();
        for i in row {
            let (n, d, t) = &named[i];
            let cx = x + cols[i] / 2.0;
            let col = tone_col(*t);
            ptext(p, Pos2::new(cx, r.min.y + hn / 2.0), Align::Center, n, 1.5, col);
            ptext(p, Pos2::new(cx, r.min.y + hn + hd / 2.0 - 2.0), Align::Center, d, 1.0, col);
            x += cols[i];
        }
    }
}

/// SCALE IN INTERVALS: where you are (the scale, the interval, the key), three dropdowns centred in a row.
fn place_row(ui: &mut egui::Ui, a: &mut crate::store::EarAtonal) {
    let scales: Vec<&str> = EXOTICS.iter().map(|e| e.name).collect();
    let (si, ii, ki) = (a.scale.min(scales.len() - 1), a.interval.min(RUN_INTERVALS.len() - 1), a.key % 12);
    let texts = [format!("SCALE: {}", scales[si]), format!("IN: {}", RUN_INTERVALS[ii]), format!("KEY: {}", KEYS[ki])];
    let w: f32 = texts.iter().map(|t| text_w(t, 2.0) + 38.0).sum::<f32>() + 16.0;
    let avail = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(((avail - w) / 2.0).max(0.0));
        if let Some(i) = crate::dropdown(ui, "ear_scale", "SCALE", &scales, si, 0.0) {
            a.scale = i;
        }
        if let Some(i) = crate::dropdown(ui, "ear_iv", "IN", &RUN_INTERVALS, ii, 0.0) {
            a.interval = i;
        }
        if let Some(i) = crate::dropdown(ui, "ear_key", "KEY", &KEYS, ki, 0.0) {
            a.key = i;
        }
    });
}

/// Columns of names over the syllables to sing them on, centred, as many rows as they need: `lit` the one whose turn
/// it is (in the accent), `hide_last` keeps the last one a question mark.
fn cols_row(ui: &mut egui::Ui, cols: &[(String, String)], lit: Option<usize>, hide_last: bool) {
    if cols.is_empty() {
        return;
    }
    let shown: Vec<(String, String)> = cols
        .iter()
        .enumerate()
        .map(|(i, c)| if hide_last && i + 1 == cols.len() { ("?".to_string(), "?".to_string()) } else { c.clone() })
        .collect();
    let gap = 20.0;
    let widths: Vec<f32> = shown.iter().map(|(a, b)| text_w(a, 1.5).max(text_w(b, 1.5)) + gap).collect();
    let room = (ui.available_width() - 24.0).max(60.0);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut w = 0.0;
    for (i, cw) in widths.iter().enumerate() {
        if w + cw > room && !rows.last().unwrap().is_empty() {
            rows.push(Vec::new());
            w = 0.0;
        }
        rows.last_mut().unwrap().push(i);
        w += cw;
    }
    let h = 7.0 * spx(1.5) + 6.0;
    for row in rows {
        let total: f32 = row.iter().map(|i| widths[*i]).sum();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0 * h + 6.0), Sense::hover());
        let mut x = r.center().x - total / 2.0;
        let p = ui.painter();
        for i in row {
            let (top, low) = &shown[i];
            let cx = x + widths[i] / 2.0;
            let on = lit == Some(i);
            let (c1, c2) = if on { (acc_col(), acc_col()) } else { (pal().ink, pal().ink2) };
            ptext(p, Pos2::new(cx, r.min.y + h / 2.0), Align::Center, top, 1.5, c1);
            ptext(p, Pos2::new(cx, r.min.y + h + h / 2.0), Align::Center, low, 1.5, c2);
            x += widths[i];
        }
    }
}

/// Little rounded labels in a row (scores, mix-ups).
fn chips(ui: &mut egui::Ui, texts: &[String]) {
    ui.horizontal_wrapped(|ui| {
        for text in texts {
            let w = text_w(text, 1.5) + 24.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 6.0, pal().panel_dk.gamma_multiply(0.35));
            p.rect_stroke(r, 6.0, Stroke::new(1.0_f32, pal().panel_dk));
            ptext(p, r.center(), Align::Center, text, 1.5, pal().ink2);
        }
    });
}

/// Pills of one width, centred, as many rows as they need. `state(i)` says (lit, marked wrong). Returns the one
/// clicked.
fn centred_pills(ui: &mut egui::Ui, id: &str, labels: &[&str], state: impl Fn(usize) -> (bool, bool)) -> Option<usize> {
    let sc = crate::font::ui_scale();
    let w = labels.iter().map(|l| text_w(l, 2.0)).fold(0.0, f32::max) + 34.0;
    let gap = 10.0;
    let avail = ui.available_width();
    let per = (((avail + gap) / (w + gap)).floor() as usize).clamp(1, 6);
    let mut hit = None;
    let all: Vec<usize> = (0..labels.len()).collect();
    for (ri, row) in all.chunks(per).enumerate() {
        if ri > 0 {
            ui.add_space(8.0);
        }
        let roww = row.len() as f32 * w + (row.len() as f32 - 1.0) * gap;
        ui.push_id((id, ri), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space(((avail - roww) / 2.0).max(0.0));
                for &i in row {
                    let (lit, wrong) = state(i);
                    let resp = retro_btn_w(ui, labels[i], w / sc, lit);
                    let rad = crate::corner();
                    if wrong {
                        ui.painter().rect_stroke(resp.rect.expand(1.0), rad, Stroke::new(2.0_f32, bad_col()));
                    } else if lit {
                        // the right one: a green glow and edge
                        ui.painter().rect_filled(resp.rect.expand(1.0), rad, ok_col().gamma_multiply(0.25));
                        ui.painter().rect_stroke(resp.rect.expand(1.0), rad, Stroke::new(2.0_f32, ok_col()));
                    }
                    if resp.clicked() {
                        hit = Some(i);
                    }
                }
            });
        });
    }
    hit
}
