//! EAR's landing page and the drill list beside a drill. EAR opens on its drills as tiles: the big ones (Ear and
//! Voice's three, or the ones you pin, up to four) with your rank and this week, the rest small under their groups,
//! and CONTINUE back to the drill you were last on. In a drill, every drill is in a list down the left, one click
//! from any to any. (INTERVALS and FREE INTERVALS live on in the Ear Trainer, NOTES ON THE NECK under CHORDS: none
//! of the three is listed.) Declared in ear.rs and shares its helpers.

use super::*;
use crate::esp_core::rank_from;
use crate::esp_draw as dr;

/// The drills as the page groups them, Ear and Voice first.
pub(crate) const EAR_GROUPS: [(&str, &[usize]); 3] = [
    ("EAR AND VOICE", &[NECK + 1, NECK + 2, NECK + 3]),
    ("DIATONIC", &[0, 2, 3, 4, 5, 6, 7]),
    ("ATONAL", &[9, 10, 11, 12]),
];

/// How many drills can be big on the landing page.
const BIG_MAX: usize = 4;

/// The drill is listed (on the landing page and in the list beside a drill).
pub(crate) fn listed(d: usize) -> bool {
    EAR_GROUPS.iter().any(|g| g.1.contains(&d))
}

/// A drill in a line, under its name on a tile.
fn blurb(d: usize) -> &'static str {
    match DRILLS[d].key {
        "esp-trainer" => "Intervals, chords and scales over a root: name them or sing them",
        "esp-drone" => "A harmony rings: name it, then see it on the neck and the staff",
        "esp-pitch" => "A note shows: sing it and hold it, the tuner guides you",
        "quality" => "Name the chord's quality",
        "prog" => "Name the changes in numerals",
        "degree" => "Name the note's degree in the key",
        "guide" => "Follow the line's chord tones",
        "scale" => "Name the scale or mode",
        "bass" => "Name the chord tone in the bass",
        "back" => "Play a short lick back",
        "cell" => "Name the tetrachord or the set",
        "sung" => "Sing exotic scales in intervals",
        "vertical" => "Name the chord a scale stacks to",
        "sight" => "Sing a new atonal line",
        _ => "",
    }
}

/// A drill's name as the look writes names ("Ear Trainer" when skinned, else in capitals).
pub(crate) fn drill_name(d: usize) -> String {
    let n = DRILLS[d].name;
    if crate::winamp_ui::chrome_on() {
        crate::winamp_ui::display_case(n).into_owned()
    } else {
        n.to_string()
    }
}

/// A card's ground: a little off the page, a fine edge (brighter under the pointer).
fn card(p: &egui::Painter, r: Rect, hot: bool) {
    p.rect_filled(r, crate::corner(), pal().display.lerp_to_gamma(pal().panel_lt, 0.4));
    p.rect_stroke(r, crate::corner(), Stroke::new(1.0_f32, if hot { pal().ink2 } else { pal().groove }));
}

impl App {
    /// The drills shown big: the ones you pinned (Ear and Voice's three until you change them).
    pub(crate) fn ear_bigs(&self) -> Vec<usize> {
        match &self.store.ear_big {
            Some(keys) => keys.iter().filter_map(|k| DRILLS.iter().position(|d| d.key == k)).filter(|d| listed(*d)).take(BIG_MAX).collect(),
            None => EAR_GROUPS[0].1.to_vec(),
        }
    }

    /// Big on the landing page, or back to small.
    fn ear_pin(&mut self, d: usize) {
        let mut bigs = self.ear_bigs();
        if let Some(k) = bigs.iter().position(|x| *x == d) {
            bigs.remove(k);
        } else if bigs.len() >= BIG_MAX {
            self.toast("Four pinned at most: unpin one first");
            return;
        } else {
            bigs.push(d);
        }
        self.store.ear_big = Some(bigs.iter().map(|d| DRILLS[*d].key.to_string()).collect());
        self.store_dirty = true;
    }

    /// Open drill `d` (the list, the tiles, CONTINUE).
    pub(crate) fn ear_open(&mut self, d: usize, acts: &mut Vec<Action>) {
        if d != self.ear.drill || !self.ear.open {
            self.ear = Ear { drill: d, dir: self.ear.dir, open: true, ..Default::default() };
            acts.push(Action::StopSequence);
        }
        if self.store.ear_last != DRILLS[d].key {
            self.store.ear_last = DRILLS[d].key.to_string();
            self.store_dirty = true;
        }
    }

    /// This week's share right in drill `d`, as a percentage (None: not played this week).
    pub(crate) fn ear_week(&self, d: usize) -> Option<u32> {
        let from = crate::store::today_days() - 6;
        let (r, n) = if d > NECK {
            let s = self.store.esp.students.get(self.store.esp.cur.min(self.store.esp.students.len().saturating_sub(1)))?;
            let part = d - NECK - 1;
            let mut t = (0, 0);
            for back in 0..7 {
                let date = crate::store::date_str(crate::store::today_days() - back);
                if let Some(day) = s.s.part_days.get(&date) {
                    t.0 += day[part].0;
                    t.1 += day[part].1;
                }
            }
            // (the trainer's answers from before each part kept its own)
            if t.1 == 0 && part == 0 && s.s.part_days.is_empty() {
                for back in 0..7 {
                    if let Some(day) = s.s.days.get(&crate::store::date_str(crate::store::today_days() - back)) {
                        t.0 += day.0;
                        t.1 += day.1;
                    }
                }
            }
            t
        } else {
            self.store.ear.get(DRILLS[d].key).and_then(|st| share_since(st, from)).unwrap_or((0, 0))
        };
        (n > 0).then(|| ((r as f32 / n as f32) * 100.0).round() as u32)
    }

    /// A big tile's rank: the tier for its medal (None: not tried) and its words ("Level 7 · Silver").
    fn ear_rank_line(&self, d: usize) -> (Option<i32>, String) {
        let tier_name = |t: i32| crate::esp_core::RANKS.iter().find(|r| r.2 == t).map(|r| r.1).unwrap_or("Learning");
        let said = |r: Option<crate::esp_core::Rank>| match r {
            Some(r) if r.tier >= 0 => (Some(r.tier), tier_name(r.tier).to_string()),
            Some(r) => (Some(-1), format!("{} of 10 answered", r.n)),
            None => (None, "Not tried".to_string()),
        };
        if d > NECK {
            let Some(st) = self.store.esp.students.get(self.store.esp.cur.min(self.store.esp.students.len().saturating_sub(1))) else {
                return (None, "Not tried".to_string());
            };
            let s = &st.s;
            return match d - NECK - 1 {
                0 if s.kind == 1 && s.mode != 2 => {
                    let (t, w) = said(rank_from(&s.last20));
                    (t, format!("Chords \u{00b7} {}", w))
                }
                0 => {
                    let (_, k) = Self::t_level(s);
                    let (t, w) = said(rank_from(s.ranks.get(&Self::rank_key(s, k + 1)).map(|v| v.as_slice()).unwrap_or(&[])));
                    (t, format!("Level {} \u{00b7} {}", k + 1, w))
                }
                1 => {
                    let (t, w) = said(rank_from(&s.drone.last20));
                    let lv = if s.drone.level >= 10 { "Your sets".to_string() } else { format!("Level {}", s.drone.level + 1) };
                    (t, format!("{} \u{00b7} {}", lv, w))
                }
                _ => {
                    let (t, w) = said(rank_from(&s.pitch.last20));
                    (t, format!("{} \u{00b7} {}", if s.pitch.all12 { "All 12 notes" } else { "Natural notes" }, w))
                }
            };
        }
        // the others: how many answers are in play
        let all = answers(d).len();
        match self.store.ear.get(DRILLS[d].key) {
            Some(st) if !st.sessions.is_empty() => (None, format!("{} of {} in play", level_of(st, d), all)),
            _ => (None, "Not tried".to_string()),
        }
    }

    // ------------------------------------------------------------------ the landing page

    /// EAR's landing page: CONTINUE, the big tiles, then each group's small ones.
    pub(crate) fn ear_home(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let sc = crate::font::ui_scale();
        let bigs = self.ear_bigs();
        let custom = self.store.ear_big.is_some() && bigs != EAR_GROUPS[0].1;
        ui.add_space(6.0);
        // the heading for the big ones, CONTINUE at the end of its row
        let last = DRILLS.iter().position(|d| d.key == self.store.ear_last).filter(|d| listed(*d) || *d == 1 || *d == 8);
        let go = last.unwrap_or(NECK + 1);
        ui.horizontal(|ui| {
            let (hr, _) = ui.allocate_exact_size(Vec2::new(200.0 * sc, bh()), Sense::hover());
            mini_heading(ui.painter(), hr, if custom || bigs.is_empty() { "YOUR DRILLS" } else { "EAR AND VOICE" });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let words = match last {
                    Some(d) => format!("CONTINUE: {}", DRILLS[d].name),
                    None => format!("START: {}", DRILLS[go].name),
                };
                if retro_btn(ui, &words, true).tip(if last.is_some() { "Back to the last drill" } else { "Open the first drill" }).clicked() {
                    self.ear_open(go, acts);
                }
            });
        });
        ui.add_space(6.0);
        if !bigs.is_empty() {
            let w = ui.available_width();
            let gap = 12.0;
            let cols = bigs.len().min((((w + gap) / (220.0 * sc + gap)).floor() as usize).max(1));
            let tw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            for row in bigs.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for d in row {
                        self.ear_big_tile(ui, acts, *d, tw);
                    }
                });
                ui.add_space(gap);
            }
        }
        // each group's other drills, small
        let w = ui.available_width();
        let gap = 8.0;
        let cols = (((w + gap) / (210.0 * sc + gap)).floor() as usize).max(1);
        let tw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for (head, list) in EAR_GROUPS.iter() {
            let small: Vec<usize> = list.iter().copied().filter(|d| !bigs.contains(d)).collect();
            if small.is_empty() {
                continue;
            }
            ui.add_space(8.0);
            let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::hover());
            mini_heading(ui.painter(), hr, head);
            ui.add_space(4.0);
            for row in small.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for d in row {
                        self.ear_small_tile(ui, acts, *d, tw);
                    }
                });
                ui.add_space(gap);
            }
        }
        ui.add_space(4.0);
        crate::views::dim_line(ui, "Pin a drill to make its tile big (four at most)", 1.0, pal().dim);
        ui.add_space(16.0);
    }

    /// A pin in a tile's corner: big, or back to small.
    fn ear_pin_btn(&mut self, ui: &mut egui::Ui, d: usize, at: Rect, big: bool, show: bool) {
        let resp = ui.interact(at, ui.id().with(("ear_pin", d)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = resp.hovered();
        if show || hot || big {
            let col = if hot { pal().ink } else if big { pal().ink2 } else { pal().dim };
            crate::vicon::named(ui.painter(), at.shrink(at.width() * 0.2), "pin", col);
        }
        if resp.tip(if big { "Unpin" } else { "Pin" }).clicked() {
            self.ear_pin(d);
        }
    }

    /// A big tile: a picture, the name and a line about it, then your rank and this week.
    fn ear_big_tile(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, d: usize, w: f32) {
        let sc = crate::font::ui_scale();
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 156.0 * sc), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = resp.hovered();
        let p = ui.painter().clone();
        card(&p, r, hot);
        let inn = r.shrink2(Vec2::new(14.0, 12.0));
        // the picture
        let pic = Rect::from_min_size(inn.min, Vec2::new(120.0 * sc, 38.0 * sc));
        tile_picture(&p, pic, d);
        // the name and its line
        let name_y = pic.max.y + 14.0 * sc;
        crate::winamp_ui::as_title(|| crate::ui_text(&p, Pos2::new(inn.min.x, name_y), Align::Min, &drill_name(d), 2.6, inn.width(), pal().ink));
        // (its line on two at most)
        for (k, line) in crate::font::wrap(blurb(d), 1.4, inn.width()).iter().take(2).enumerate() {
            ptext(&p, Pos2::new(inn.min.x, name_y + (20.0 + k as f32 * 15.0) * sc), Align::Min, line, 1.4, pal().ink2);
        }
        // the foot: the medal and rank, this week on the right
        let foot = inn.max.y - 8.0 * sc;
        let (tier, words) = self.ear_rank_line(d);
        let week = match self.ear_week(d) {
            Some(n) => format!("{}% this week", n),
            None => "Not this week".to_string(),
        };
        let ww = crate::font::text_w(&week, 1.3);
        let has_medal = d > NECK;
        let tx = if has_medal {
            dr::medal(&p, Pos2::new(inn.min.x + 8.0 * sc, foot), 8.0 * sc, tier);
            inn.min.x + 22.0 * sc
        } else {
            inn.min.x
        };
        crate::font::ptext_fit(&p, Pos2::new(tx, foot), Align::Min, &words, 1.4, (inn.max.x - ww - 12.0 - tx).max(20.0), pal().ink);
        ptext(&p, Pos2::new(inn.max.x, foot), Align::Max, &week, 1.3, pal().dim);
        let pin = Rect::from_min_size(Pos2::new(r.max.x - 30.0, r.min.y + 6.0), Vec2::splat(24.0));
        self.ear_pin_btn(ui, d, pin, true, hot);
        if resp.clicked() && !pin.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default())) {
            self.ear_open(d, acts);
        }
    }

    /// A small tile: the drill's dot and name, a bar for this week and its share.
    fn ear_small_tile(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, d: usize, w: f32) {
        let sc = crate::font::ui_scale();
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 54.0 * sc), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(blurb(d));
        let hot = resp.hovered();
        let p = ui.painter().clone();
        card(&p, r, hot);
        let inn = r.shrink2(Vec2::new(10.0, 8.0));
        let top = inn.min.y + 8.0 * sc;
        p.circle_filled(Pos2::new(inn.min.x + 5.0, top), 4.5, drill_col(d));
        // (one size for every name, a long one cut short)
        crate::winamp_ui::as_title(|| {
            let t = crate::font::fit(&drill_name(d), 1.7, inn.width() - 40.0);
            ptext(&p, Pos2::new(inn.min.x + 15.0, top), Align::Min, &t, 1.7, pal().ink)
        });
        let week = self.ear_week(d);
        let bar = Rect::from_min_size(Pos2::new(inn.min.x, inn.max.y - 15.0 * sc), Vec2::new(inn.width(), 4.0));
        p.rect_filled(bar, 2.0, pal().groove.gamma_multiply(0.6));
        if let Some(n) = week {
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * n as f32 / 100.0, bar.height())), 2.0, pal().ink2);
        }
        let words = match week {
            Some(n) => format!("{}% this week", n),
            None => "Not this week".to_string(),
        };
        ptext(&p, Pos2::new(inn.min.x, inn.max.y - 3.0 * sc), Align::Min, &words, 1.1, pal().dim);
        let pin = Rect::from_min_size(Pos2::new(r.max.x - 26.0, r.min.y + 4.0), Vec2::splat(22.0));
        self.ear_pin_btn(ui, d, pin, false, hot);
        if resp.clicked() && !pin.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default())) {
            self.ear_open(d, acts);
        }
    }

    // ------------------------------------------------------------------ the list beside a drill

    /// Every drill down the left of the page, under its group (no scores: a way to the next drill, nothing more),
    /// ALL DRILLS (the landing page) on top.
    pub(crate) fn ear_list(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, w: f32) {
        let sc = crate::font::ui_scale();
        let row_h = 24.0 * sc;
        let row = |ui: &mut egui::Ui, text: &str, on: bool, dot: Option<Color32>| -> egui::Response {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let p = ui.painter();
            if on {
                p.rect_filled(r, crate::corner(), pal().sel);
            } else if resp.hovered() {
                p.rect_filled(r, crate::corner(), pal().panel_hover);
            }
            let mut x = r.min.x + 8.0;
            if let Some(c) = dot {
                p.circle_filled(Pos2::new(x + 4.0, r.center().y), 4.0, c);
                x += 14.0;
            }
            crate::winamp_ui::as_title(|| crate::ui_text(p, Pos2::new(x, r.center().y), Align::Min, text, 1.7, r.max.x - x - 4.0, pal().ink));
            resp
        };
        ui.spacing_mut().item_spacing.y = 2.0;
        if row(ui, "< ALL DRILLS", false, None).tip("Ear training's drills, as tiles").clicked() {
            self.ear.open = false;
            acts.push(Action::StopSequence);
        }
        let cur = self.ear.drill;
        for (head, list) in EAR_GROUPS.iter() {
            ui.add_space(8.0);
            let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
            mini_heading(ui.painter(), hr, head);
            for d in list.iter() {
                if row(ui, &drill_name(*d), *d == cur, Some(drill_col(*d))).clicked() && *d != cur {
                    self.ear_open(*d, acts);
                }
            }
        }
    }
}

/// A group's heading: small spaced capitals.
fn mini_heading(p: &egui::Painter, r: Rect, text: &str) {
    crate::spaced_caps(p, Pos2::new(r.min.x + 2.0, r.center().y - 4.0), text, 1.2, pal().ink2);
}

/// A big tile's picture: the trainer's notes stacked over a root, the drone's ringing waves, the tuner's needle; the
/// others their dot.
fn tile_picture(p: &egui::Painter, r: Rect, d: usize) {
    let ink = pal().ink2;
    let s = Stroke::new(2.0_f32, ink);
    match DRILLS[d].key {
        "esp-trainer" => {
            for (k, f) in [1.0_f32, 0.72, 0.44].iter().enumerate() {
                let y = r.min.y + 6.0 + k as f32 * (r.height() - 12.0) / 2.0;
                let x1 = r.min.x + r.width() * 0.7 * f;
                p.line_segment([Pos2::new(r.min.x, y), Pos2::new(x1, y)], s);
                p.circle_filled(Pos2::new(x1 + 5.0, y), 5.5, dr::root_col());
            }
        }
        "esp-drone" => {
            for (amp, per, w, a) in [(0.36_f32, 0.5_f32, 2.0_f32, 1.0_f32), (0.22, 0.25, 1.4, 0.55)] {
                let pts: Vec<Pos2> = (0..=60)
                    .map(|k| {
                        let t = k as f32 / 60.0;
                        Pos2::new(r.min.x + t * r.width(), r.center().y - (t / per * std::f32::consts::PI).sin() * r.height() * amp)
                    })
                    .collect();
                p.add(egui::Shape::line(pts, Stroke::new(w, ink.gamma_multiply(a))));
            }
        }
        "esp-pitch" => {
            let c = Pos2::new(r.center().x, r.max.y - 2.0);
            let rad = r.height() - 6.0;
            let pts: Vec<Pos2> = (0..=30)
                .map(|k| {
                    let a = std::f32::consts::PI * (1.0 - k as f32 / 30.0);
                    c + Vec2::new(a.cos() * rad, -a.sin() * rad)
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, ink.gamma_multiply(0.5))));
            p.line_segment([c, c + Vec2::new(rad * 0.3, -rad * 0.92)], Stroke::new(2.4_f32, ink));
            p.circle_filled(c, 3.0, ink);
        }
        _ => {
            p.circle_filled(Pos2::new(r.min.x + 10.0, r.center().y), 9.0, drill_col(d));
        }
    }
}
