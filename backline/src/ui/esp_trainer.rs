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

    /// The level list's choices for a menu: number, name and the rank earned on it.
    fn t_level_items(s: &EspState) -> Vec<String> {
        let (list, _) = Self::t_list(s);
        list.iter()
            .enumerate()
            .map(|(k, l)| {
                let b = badge(rank_from(s.ranks.get(&Self::rank_key(s, k + 1)).map(|v| v.as_slice()).unwrap_or(&[])));
                let name = l.name.to_uppercase();
                if b.is_empty() {
                    format!("{}  {}", k + 1, name)
                } else {
                    format!("{}  {}  \u{00b7} {}", k + 1, name, b)
                }
            })
            .collect()
    }

    /// Level `k` (from 0) in the list in play.
    fn t_set_level(&mut self, k: usize) {
        let s = self.es().clone();
        let (list, which) = Self::t_list(&s);
        let (_, cur) = Self::t_level(&s);
        let k = k.min(list.len() - 1);
        if k == cur {
            return;
        }
        let st = self.es();
        match which {
            2 => st.flevel = k as u8,
            1 => st.ilevel = k as u8,
            _ => st.level = k as u8,
        }
        self.store_dirty = true;
        self.t_reset_q();
    }

    /// The trainer has levels (chords named or sung have none).
    fn t_leveled(s: &EspState) -> bool {
        !(s.kind == 1 && s.mode != 2)
    }

    /// The rank on a level (from 1) of the list in play: its tier for a medal (None: not tried).
    fn t_tier(s: &EspState, n: usize) -> Option<i32> {
        rank_from(s.ranks.get(&Self::rank_key(s, n)).map(|v| v.as_slice()).unwrap_or(&[])).map(|r| r.tier)
    }

    /// The level said in words, as the sentence has it: "up to a perfect 5th", "within an octave".
    fn level_phrase(l: &Level, which: u8) -> String {
        let a = |n: i32| -> String {
            let w = match n {
                1 => "half step".to_string(),
                2 => "whole step".to_string(),
                _ => iv_long(n),
            };
            let an = w.starts_with('o') || w.starts_with('a') || w.starts_with("11") || w.starts_with('8');
            if w == "two octaves" {
                w
            } else {
                format!("{} {}", if an { "an" } else { "a" }, w)
            }
        };
        match which {
            1 => format!("up to {}", a(l.max)),
            2 if l.max > 12 => l.name.to_lowercase(),
            2 if l.down == 0 => format!("up to {} above", a(l.max)),
            2 => format!("up to {} above, {} below", a(l.max), a(l.down)),
            _ => l.name.to_lowercase(),
        }
    }

    /// The trainer's choices as one sentence ("Name 2 notes up to a perfect 5th, played together over a new root each
    /// time, on piano."): each underlined part opens its choices; the level's medal after the level.
    pub(crate) fn t_sentence(&mut self, ui: &mut egui::Ui) {
        let s = self.es().clone();
        let mode = (s.mode as usize).min(2);
        let mut bits: Vec<Bit> = Vec::new();
        let pick = |id: &'static str, face: &str, items: &[&str], sel: usize, tip: &'static str| Bit::Pick {
            id,
            face: face.to_string(),
            items: items.iter().map(|x| x.to_string()).collect(),
            sel,
            tip,
        };
        bits.push(pick("esp_s_mode", ["Name", "Sing", "Sing back"][mode], &["NAME IT", "SING IT", "SING BACK"], mode, "Name it, sing it from the root, or sing it back"));
        bits.push(Bit::Words(" ".into()));
        if mode == 2 {
            let e = (s.echo as usize).min(3);
            bits.push(pick("esp_s_echo", ["one note", "an interval", "a triad", "a 7th chord"][e], &["ONE NOTE", "AN INTERVAL", "A TRIAD", "A 7TH CHORD"], e, "What you sing back"));
        } else {
            let kind = (s.kind as usize).min(2);
            let notes = (s.notes as usize).min(5);
            let face = match kind {
                1 => "chords".to_string(),
                2 => "scales".to_string(),
                _ if notes == 5 => "2 to 6 notes".to_string(),
                _ => format!("{} notes", notes + 2),
            };
            let sel = match kind {
                1 => 6,
                2 => 7,
                _ => notes,
            };
            bits.push(pick("esp_s_what", &face, &["2 NOTES", "3 NOTES", "4 NOTES", "5 NOTES", "6 NOTES", "2 TO 6 NOTES", "CHORDS", "SCALES"], sel, "Intervals (how many notes), chords or scales"));
        }
        if Self::t_leveled(&s) {
            let (lv, k) = Self::t_level(&s);
            let (_, which) = Self::t_list(&s);
            bits.push(Bit::Words(" ".into()));
            let items = Self::t_level_items(&s);
            let refs: Vec<&str> = items.iter().map(|x| x.as_str()).collect();
            bits.push(pick("esp_s_level", &Self::level_phrase(&lv, which), &refs, k, "The level: or click a key below"));
            bits.push(Bit::Medal(Self::t_tier(&s, k + 1)));
        }
        if mode != 2 {
            let st = (s.style as usize).min(2);
            bits.push(Bit::Words(", played ".into()));
            bits.push(pick("esp_s_style", ["together", "in a fast arpeggio", "in a slow arpeggio"][st], &["TOGETHER", "FAST ARPEGGIO", "SLOW ARPEGGIO"], st, ""));
            bits.push(Bit::Words(" over ".into()));
        } else {
            bits.push(Bit::Words(", over ".into()));
        }
        let keys = Self::key_items();
        let refs: Vec<&str> = keys.iter().map(|x| x.as_str()).collect();
        let root_sel = if s.fixed { s.key as usize + 1 } else { 0 };
        let root_face = if s.fixed { NOTE[s.key as usize % 12].to_string() } else { "a new root each time".to_string() };
        bits.push(pick("esp_s_root", &root_face, &refs, root_sel, "A new root each question, or one key"));
        bits.push(Bit::Words(", on ".into()));
        let snd = (s.sound as usize).min(2);
        bits.push(pick("esp_s_sound", ["piano", "guitar", "a sine wave"][snd], &["PIANO", "GUITAR", "SINE WAVE"], snd, ""));
        bits.push(Bit::Words(".".into()));
        let Some((b, i)) = crate::sentence(ui, &bits, 2.6) else { return };
        let Bit::Pick { id, .. } = &bits[b] else { return };
        let st = self.es();
        let reset = match *id {
            "esp_s_mode" => {
                st.mode = i as u8;
                true
            }
            "esp_s_echo" => {
                st.echo = i as u8;
                true
            }
            "esp_s_what" => {
                match i {
                    6 => st.kind = 1,
                    7 => st.kind = 2,
                    n => {
                        st.kind = 0;
                        st.notes = n as u8;
                    }
                }
                true
            }
            "esp_s_level" => {
                self.t_set_level(i);
                false
            }
            "esp_s_style" => {
                st.style = i as u8;
                false
            }
            "esp_s_root" => {
                st.fixed = i > 0;
                if i > 0 {
                    st.key = i as u8 - 1;
                }
                true
            }
            _ => {
                st.sound = i as u8;
                false
            }
        };
        self.store_dirty = true;
        if reset {
            self.t_reset_q();
        }
    }

    /// Under the sentence: which views show the answer, as switches, and SETTINGS for the rest.
    pub(crate) fn t_switches(&mut self, ui: &mut egui::Ui) {
        let s = self.es().clone();
        ui.horizontal_wrapped(|ui| {
            label(ui, "SHOW IT ON", 0.0);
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
            ui.add_space(12.0);
            if retro_btn(ui, "SETTINGS", self.esp.settings).tip("More choices").clicked() {
                self.esp.settings = !self.esp.settings;
            }
        });
    }

    /// The level as a keyboard (intervals and scales): the keys from the root up to the level lit, the level's own top
    /// key darker, each key's interval under it and the medal you earned on the level it ends; a click on a key sets
    /// the level up to there. Then your rank on the level and what earns the next.
    pub(crate) fn t_level_keys(&mut self, ui: &mut egui::Ui) {
        let s = self.es().clone();
        if !Self::t_leveled(&s) {
            return;
        }
        let (list, which) = Self::t_list(&s);
        let (lv, cur) = Self::t_level(&s);
        let fixed = which == 2;
        let (lo, hi) = if fixed { (-12, 12) } else { (0, 24) };
        // the level a key's interval ends (from 0), and the level a click on it sets
        let ends = |k: i32| -> Option<usize> {
            match which {
                1 => (k >= 1).then(|| k as usize - 1),
                2 if k > 0 => list.iter().position(|l| l.max == k && l.down == (k - 1).max(0) && l.max <= 12).or_else(|| list.iter().position(|l| l.max == k)),
                2 if k < 0 => list.iter().position(|l| l.down == -k && l.max <= 12),
                2 => None,
                _ => list.iter().position(|l| l.max == k),
            }
        };
        let sets = |k: i32| -> usize {
            match which {
                1 => (k.max(1) - 1) as usize,
                2 if k > 0 => list.iter().position(|l| l.max >= k).unwrap_or(0),
                2 if k < 0 => list.iter().position(|l| l.down >= -k).unwrap_or(0),
                2 => 0,
                _ => list.iter().position(|l| l.max >= k).unwrap_or(list.len() - 1),
            }
        };
        let lit = |k: i32| k <= lv.max && k >= -lv.down;
        let top = |k: i32| k == lv.max || (fixed && lv.down > 0 && k == -lv.down);
        let black = |k: i32| [1, 3, 6, 8, 10].contains(&k.rem_euclid(12));
        let whites: Vec<i32> = (lo..=hi).filter(|k| !black(*k)).collect();
        let sc = crate::font::ui_scale();
        let ww = ((ui.available_width() - 8.0) / whites.len() as f32).clamp(16.0, 44.0 * sc);
        let w = ww * whites.len() as f32;
        let (wh, bk) = (84.0 * sc, 52.0 * sc);
        let lab_h = 34.0 * sc;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, wh + lab_h), Sense::hover());
        let keys_r = Rect::from_min_size(rect.min, Vec2::new(w, wh));
        let p = ui.painter().clone();
        let base = dr::root_col();
        let lite = base.lerp_to_gamma(Color32::WHITE, 0.62);
        let deep = base.lerp_to_gamma(Color32::BLACK, 0.3);
        let mut hit: Vec<(Rect, i32, bool)> = Vec::new();
        for (n, k) in whites.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(keys_r.min.x + n as f32 * ww, keys_r.min.y), Vec2::new(ww - 1.0, wh));
            hit.push((r, *k, false));
        }
        for (n, k) in whites.iter().enumerate() {
            let b = k + 1;
            if b <= hi && black(b) {
                let x = keys_r.min.x + n as f32 * ww + ww * 0.66;
                hit.push((Rect::from_min_size(Pos2::new(x, keys_r.min.y), Vec2::new(ww * 0.68, bk)), b, true));
            }
        }
        // (the pointer over a key: the black ones are on top)
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|h| keys_r.contains(*h));
        let over = hover.and_then(|h| hit.iter().rev().find(|(r, _, _)| r.contains(h)).map(|x| x.1));
        for (r, k, is_black) in &hit {
            let fill = if top(*k) {
                deep
            } else if lit(*k) {
                if *is_black {
                    base
                } else {
                    lite
                }
            } else if *is_black {
                Color32::from_rgb(5, 6, 12)
            } else {
                Color32::from_rgb(214, 216, 230)
            };
            p.rect_filled(*r, 3.0, fill);
            if over == Some(*k) {
                p.rect_stroke(*r, 3.0, Stroke::new(2.0_f32, pal().ink));
            }
            if *k == 0 {
                // the root
                p.circle_filled(Pos2::new(r.center().x, r.max.y - 10.0), 4.0, deep);
            }
        }
        // under each white key its interval, and the medal of the level it ends; over each black key the same
        for (r, k, is_black) in &hit {
            let name = if *k == 0 { "R".to_string() } else { format!("{}{}", if *k < 0 { "\u{2193}" } else { "" }, iv_short(k.abs())) };
            let (ty, my) = if *is_black { (r.max.y - 12.0, r.max.y - 26.0) } else { (rect.max.y - lab_h + 10.0, rect.max.y - lab_h + 25.0) };
            let col = if *is_black { Color32::WHITE } else { pal().ink2 };
            crate::font::keep_caps(|| crate::font::ptext_fit(&p, Pos2::new(r.center().x, ty), Align::Center, &name, 1.0, r.width() + 6.0, col));
            if let Some(l) = ends(*k) {
                let t = Self::t_tier(&s, l + 1);
                if t.is_some() {
                    dr::medal(&p, Pos2::new(r.center().x, my), (5.5 * sc).min(r.width() * 0.3), t);
                }
            }
        }
        // a click sets the level
        let resp = ui.interact(keys_r, ui.id().with("esp_level_keys"), Sense::click());
        if let Some(k) = over {
            let to = sets(k);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Level {}: {}", to + 1, list[to].name));
            if resp.clicked() {
                self.t_set_level(to);
            }
        }
        // your rank here, and what earns the next
        let arr = s.ranks.get(&Self::rank_key(&s, cur + 1)).cloned().unwrap_or_default();
        let last: Vec<u8> = arr[arr.len().saturating_sub(10)..].to_vec();
        let hits = last.iter().filter(|x| **x == 1).count();
        let r = rank_from(&arr);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let (mr, _) = ui.allocate_exact_size(Vec2::new(20.0, bh()), Sense::hover());
            dr::medal(ui.painter(), mr.center(), 8.0, r.as_ref().map(|r| r.tier));
            let (now, next) = match &r {
                None => ("Not tried yet".to_string(), "10 answers earn a rank".to_string()),
                Some(r) if r.tier < 0 => (format!("{} of 10 answered", r.n), format!("{} more for a rank", 10 - r.n)),
                Some(r) => {
                    let up = crate::esp_core::RANKS.iter().rev().find(|x| x.2 > r.tier);
                    let more = up.map(|x| (x.0 as usize * 10).div_ceil(100).saturating_sub(hits));
                    (
                        format!("{} \u{00b7} {} of your last 10 right", r.name, hits),
                        match (up, more) {
                            (Some(x), Some(m)) if m > 0 => format!("{} more right for {}", m, x.1),
                            (Some(x), _) => format!("Keep it up for {}", x.1),
                            _ => "The top rank".to_string(),
                        },
                    )
                }
            };
            say_inline(ui, &now, pal().ink);
            ui.add_space(10.0);
            say_inline(ui, &next, dr::good());
        });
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
        // (how many notes and how they're played are in the sentence)
        crate::views::centered_row(ui, "esp_t3", |ui| {
            if s.mode == 0 {
                self.esp_menu(ui, "esp_rootref", "ROOT", &["IN THE SOUND", "ROOT FIRST", "ROOT FIRST, THEN WITHOUT IT"], |s| s.root_ref, |s, v| s.root_ref = v);
            }
            // (played together and named, there's no direction)
            if !(s.style == 0 && s.mode == 0) {
                self.esp_menu(ui, "esp_dir", "DIRECTION", &["UP", "DOWN", "MIXED"], |s| s.dir, |s, v| s.dir = v);
            }
            self.esp_menu(ui, "esp_labels", "SHOW AS", &["INTERVALS", "SCALE DEGREES", "LETTERS", "SOLFEGE"], |s| s.labels, |s, v| s.labels = v);
        });
        crate::views::centered_row(ui, "esp_t5", |ui| {
            if s.mode != 0 {
                self.esp_sing_menus(ui);
            }
            self.esp_check(ui, "SOUND EFFECTS", "A chime after each answer", |s| !s.quiet, |s, v| s.quiet = !v);
            let armed = self.esp.reset_tap.is_some_and(|t| now - t < 4.0);
            if retro_btn(ui, if armed { "TAP AGAIN TO ERASE" } else { "RESET PROGRESS" }, armed)
                .tip("Clear ranks, scores and stats · Level and choices stay")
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
        self.esp_day(right, now, 0);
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
            if retro_btn(ui, play, false).tip(key_tip(play, "Space")).clicked() {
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
            if (s.mode != 1 || q.is_none()) && retro_btn(ui, root, false).tip(key_tip(root, "R")).clicked() {
                self.t_root_btn(now);
            }
            if let Some(q) = &q {
                if q.answered {
                    if retro_btn(ui, "NEXT", false).tip("Next  (Enter)").clicked() {
                        self.t_new(now);
                    }
                    if retro_btn(ui, "HEAR IT AGAIN", false).clicked() {
                        self.t_play(now);
                    }
                } else if s.mode != 0 {
                    if !q.revealed {
                        if retro_btn(ui, if s.mode == 1 { "PLAY ANSWER" } else { "SHOW ANSWER" }, false).tip(if s.mode == 1 { "Play answer  (Enter)" } else { "Show answer  (Enter)" }).clicked() {
                            self.t_check(now);
                        }
                    } else {
                        crate::strip(ui, |ui| {
                            if retro_btn(ui, "I GOT IT", false).tip("I got it  (Y)").clicked() {
                                self.t_record(true, now);
                            }
                            if retro_btn(ui, "I MISSED IT", false).tip("I missed it  (N)").clicked() {
                                self.t_record(false, now);
                            }
                        });
                        if retro_btn(ui, "HEAR IT AGAIN", false).clicked() {
                            self.t_play_answer(now);
                        }
                    }
                } else {
                    let ready = if q.iv_q() { self.esp.picked.len() == q.count - 1 } else { self.esp.pick.is_some() };
                    let r = retro_btn(ui, "CHECK", false).tip("Check  (Enter)");
                    if ready && r.clicked() {
                        self.t_check(now);
                    }
                }
            }
        });
        // (named, the answer shows as chips over the keys)
        if let Some((t, ok)) = self.esp.result.clone().filter(|_| s.mode != 0) {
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
        let items = self.t_pad_items();
        let answered = q.as_ref().is_some_and(|q| q.answered);
        // your last answers as dots
        ui.horizontal(|ui| {
            say_inline(ui, "LAST 20", pal().ink2);
            dots(ui, &s.last20);
        });
        // the answer as big chips: what it was, and what you picked when it wasn't that
        if let Some(q) = q.as_ref().filter(|q| q.answered) {
            ui.add_space(4.0);
            let name = |it: PadItem| -> String {
                match it {
                    PadItem::Iv(i) => {
                        if fixed {
                            format!("{}{}", if i < 0 { "\u{2193}" } else { "" }, iv_short(i.abs()))
                        } else {
                            iv_short(i)
                        }
                    }
                    PadItem::Chord(c) => CHORDS[c].short.to_string(),
                    PadItem::Scale(k) => SCALES[k].short.to_string(),
                }
            };
            let (was, wrong): (Vec<PadItem>, Vec<PadItem>) = if q.iv_q() {
                (
                    q.ivs.iter().copied().map(PadItem::Iv).collect(),
                    self.esp.picked.iter().copied().filter(|i| !q.ivs.contains(i)).map(PadItem::Iv).collect(),
                )
            } else if let Some(c) = q.chord {
                (vec![PadItem::Chord(c)], self.esp.pick.filter(|p| *p != c).map(PadItem::Chord).into_iter().collect())
            } else if let Some(sc) = q.scale {
                let fr = fragment(&SCALES[sc], lv.max);
                (vec![PadItem::Scale(sc)], self.esp.pick.filter(|p| fragment(&SCALES[*p], lv.max) != fr).map(PadItem::Scale).into_iter().collect())
            } else {
                (Vec::new(), Vec::new())
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                say_inline_h(ui, "IT WAS", pal().ink2, 34.0);
                for it in was {
                    dr::answer_chip(ui, &name(it), true);
                }
                if !wrong.is_empty() {
                    ui.add_space(10.0);
                    say_inline_h(ui, "YOU PICKED", pal().ink2, 34.0);
                    for it in wrong {
                        dr::answer_chip(ui, &name(it), false);
                    }
                }
            });
        }
        ui.add_space(6.0);
        say(ui, &head, 1.5, pal().dim);
        let sc = crate::font::ui_scale();
        // (the keys as wide as lets them all sit on one row, within reason)
        let fams = {
            let mut v: Vec<usize> = items.iter().map(|it| match it {
                PadItem::Iv(i) => dr::iv_family(*i),
                PadItem::Chord(c) => CHORDS[*c].group + 1,
                PadItem::Scale(k) => SCALES[*k].group + 1,
            }).collect();
            v.dedup();
            v.len()
        };
        // (when they can't, even rows of them: 4 and 4, not 7 and 1)
        let avail = ui.available_width() - 8.0;
        let gaps = |per: usize| 6.0 * per.saturating_sub(1) as f32 + 12.0 * fams.saturating_sub(1) as f32;
        let (lo, hi, h) = if s.kind == 0 { (62.0, 96.0 * sc, 70.0 * sc) } else { (110.0, 150.0 * sc, 64.0 * sc) };
        let n_items = items.len().max(1);
        let mut rows = 1;
        while rows < n_items && (avail - gaps(n_items.div_ceil(rows))) / (n_items.div_ceil(rows) as f32) < lo {
            rows += 1;
        }
        let per = n_items.div_ceil(rows);
        let size = Vec2::new(((avail - gaps(per)) / per as f32).clamp(lo, hi), h);
        let kr = key_root(s.key);
        // (a family's keys together, a wider gap before the next family)
        let fam = |it: &PadItem| -> usize {
            match it {
                PadItem::Iv(i) => dr::iv_family(*i),
                PadItem::Chord(c) => CHORDS[*c].group + 1,
                PadItem::Scale(k) => SCALES[*k].group + 1,
            }
        };
        let mut prev: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
            for (n, it) in items.into_iter().enumerate() {
                let f = fam(&it);
                if n > 0 && n % per == 0 {
                    ui.end_row();
                    prev = None;
                }
                if prev.is_some_and(|p| p != f) {
                    ui.add_space(12.0);
                }
                prev = Some(f);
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
                let num = (n < 9 && s.mode == 0).then_some(n + 1);
                if dr::pad_key(ui, &big, &small, st, size, dr::family_col(f), num, !answered).clicked() {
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
