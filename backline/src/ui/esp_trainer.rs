//! EAR AND VOICE > EAR TRAINER: notes stacked over a root (or a chord, or a scale's start) play; name them, sing
//! them from the root (the mic checks every note), or sing them back. Its menus, settings, the pad, the mic box, the
//! levels and progress. Declared in esperanto.rs and shares its helpers.

use super::*;

impl App {
    /// The level list in play: (its levels, which list: 0 scales, 1 intervals, 2 intervals in a fixed key).
    pub(crate) fn t_list(s: &EspState) -> (Vec<Level>, u8) {
        if Self::fixed_iv(s) {
            (flevels(), 2)
        } else if s.kind == 0 || s.mode == 2 {
            (ilevels(), 1)
        } else {
            (levels(), 0)
        }
    }

    /// The level picked (from 0) in the list in play.
    pub(crate) fn t_level(s: &EspState) -> (Level, usize) {
        let (l, which) = Self::t_list(s);
        let k = match which {
            2 => s.flevel,
            1 => s.ilevel,
            _ => s.level,
        } as usize;
        let k = k.min(l.len() - 1);
        (l[k].clone(), k)
    }

    pub(crate) fn t_lab(&mut self) -> Lab {
        let (fixed, key) = (self.es().fixed, self.es().key);
        let root = match &self.esp.q {
            Some(q) => q.root,
            None if fixed => key_root(key),
            None => 60,
        };
        Lab { how: self.es().labels, root }
    }

    pub(crate) fn t_menus(&mut self, ui: &mut egui::Ui) {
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

    pub(crate) fn t_settings(&mut self, ui: &mut egui::Ui, now: f64) {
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

    /// No question: the prompt says what's coming, the mic stops listening.
    pub(crate) fn t_reset_q(&mut self) {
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
    pub(crate) fn t_new(&mut self, now: f64) {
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
    pub(crate) fn t_play(&mut self, now: f64) {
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
    pub(crate) fn t_seq(q: &TQ) -> Vec<i32> {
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
    pub(crate) fn t_seq_labels(&mut self, q: &TQ) -> Vec<String> {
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
    pub(crate) fn t_start_note(&mut self, now: f64) {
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
    pub(crate) fn t_root_btn(&mut self, now: f64) {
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
    pub(crate) fn t_check(&mut self, now: f64) {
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
    pub(crate) fn t_play_answer(&mut self, now: f64) {
        let Some(q) = self.esp.q.clone() else { return };
        let s = self.es().clone();
        let style = if s.style == 0 { 2 } else { s.style };
        let all: Vec<i32> = std::iter::once(q.root).chain(q.ivs.iter().map(|i| q.root + i)).collect();
        let sch = schedule(&all, style, q.up, q.scale.is_some(), 0.0, if q.iv_q() { Some(q.root) } else { None });
        let sound = self.esp_sound();
        self.esp_play(sch, sound, now);
    }

    /// An answer kept: the score, the day, the level's rank, each interval's (or chord's, or scale's) record.
    pub(crate) fn t_record(&mut self, right: bool, now: f64) {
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
    pub(crate) fn t_toggle(&mut self, i: i32, now: f64) {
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
    pub(crate) fn t_pick(&mut self, k: usize, now: f64) {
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

    pub(crate) fn t_listen(&mut self, now: f64) {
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
    pub(crate) fn t_tick(&mut self, now: f64) {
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

    pub(crate) fn t_prompt(&mut self) -> String {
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

    pub(crate) fn t_view(&mut self, ui: &mut egui::Ui, now: f64, keys: bool) {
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

    pub(crate) fn t_pad_items(&mut self) -> Vec<PadItem> {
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
    pub(crate) fn t_pad(&mut self, ui: &mut egui::Ui, now: f64) {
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
    pub(crate) fn t_mic_box(&mut self, ui: &mut egui::Ui, now: f64) {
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
    pub(crate) fn t_views(&mut self, ui: &mut egui::Ui, reveal: bool) {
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
    pub(crate) fn t_progress(&mut self, ui: &mut egui::Ui, now: f64) {
        section_header(ui, "PROGRESS");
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
        dr::ring(ui, &s.last20, shown, "Your last 20");
        let avg = if s.rts.is_empty() { "-".to_string() } else { format!("{:.1}s", s.rts.iter().sum::<f32>() / s.rts.len() as f32) };
        dr::tiles(ui, &[("CORRECT", format!("{} / {}", s.correct, s.total)), ("STREAK", s.streak.to_string()), ("AVG RESPONSE", avg)]);
        // the last two weeks
        let today = crate::store::today_days();
        let bars: Vec<(u32, u32)> = (0..14).rev().map(|back| s.days.get(&crate::store::date_str(today - back)).copied().unwrap_or((0, 0))).collect();
        dr::day_bars(ui, &bars);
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
        for line in Self::t_history(&s) {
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

    /// Your record beyond this level: the best rank, the ranks earned and what needs work.
    pub(crate) fn t_history(s: &EspState) -> Vec<String> {
        let mut out = Vec::new();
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
        out.push(format!("Best rank: {}", best_txt));
        let e: Vec<String> = (1..5).rev().filter(|t| earned[*t] > 0).map(|t| format!("{} {}", earned[t], RANKS[4 - t].1)).collect();
        if !e.is_empty() {
            out.push(format!("Ranks earned: {}", e.join(", ")));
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
            out.push(format!("Needs work: {}", weak.iter().take(3).map(|w| w.1.clone()).collect::<Vec<_>>().join(", ")));
        }
        out
    }

    pub(crate) fn fixed_iv(s: &EspState) -> bool {
        s.fixed && s.kind == 0
    }
}
