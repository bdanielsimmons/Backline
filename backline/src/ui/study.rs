//! STUDY, a tab on a tune's page shown only with THE CHORD BOOK's file (the working out is in data/study.rs): the
//! frets you look in (arrows, or the whole neck to click or drag along), the tune's chords as its chart spells them,
//! the one you're on big on the neck (its scale, your grip, the notes that changed from the chord before), and your
//! path through the tune as chord boxes: the nearest way through, each chord's other grips a click away (up / down).
//! Each chord's scale by name, the book's or another you pick (SCALE); a grip strummed when clicked (STRUM, the boxes),
//! the scale played up and down the window (PLAY SCALE), and the whole path strummed a bar at a time over the band's
//! bass and drums, round and round, the neck following (PLAY THROUGH, its own tempo). All you set is kept with the tune.

use super::*;
use crate::store::StudyChord;
use crate::study::{self as st, Grip, Grips, Rule};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A tune's chords with every book grip for each (as charted, and with the #11 where it has that colour), worked out
/// once per chart on a thread of its own.
pub(crate) struct Study {
    pub changes: Vec<st::Change>,
    /// beats in a bar (for playing it through)
    pub beats: u32,
    pub grips: Vec<Option<Grips>>,
    /// a maj7 as maj7#11, a 7 as 7#11
    pub colour: Vec<Option<Grips>>,
}

type Key = (usize, String);
static WORK: Mutex<Option<(Key, Option<Arc<Study>>)>> = Mutex::new(None);

/// The study of a chart (None while it's being worked out: a thread does it and repaints when done).
fn study_of(ctx: &egui::Context, book: &Arc<crate::chord_book::Book>, chart_text: &str) -> Option<Arc<Study>> {
    let key: Key = (Arc::as_ptr(book) as usize, chart_text.to_string());
    let mut w = WORK.lock().unwrap();
    if let Some((k, done)) = w.as_ref() {
        if *k == key {
            return done.clone();
        }
    }
    *w = Some((key.clone(), None));
    let (book, ctx, text) = (book.clone(), ctx.clone(), chart_text.to_string());
    std::thread::spawn(move || {
        let chart = crate::chart::parse_friendly(&text);
        let (changes, beats) = (st::changes(&chart), chart.beats.max(1));
        // the four-string sets' shapes (the path's grips), side by side, kept for the next tune and for TYPES
        let mut found: Vec<Option<Arc<Vec<crate::chord_book::Shape>>>> = vec![None; book.sets.len()];
        std::thread::scope(|sc| {
            let jobs: Vec<_> = (0..book.sets.len())
                .filter(|&si| book.sets[si].strings.len() == 4)
                .map(|si| {
                    (
                        si,
                        sc.spawn({
                            let book = &book;
                            move || crate::chord_book_ui::cb_shapes_now(book, si)
                        }),
                    )
                })
                .collect();
            for (si, j) in jobs {
                found[si] = j.join().ok();
            }
        });
        let shapes: Vec<Option<&[crate::chord_book::Shape]>> = found.iter().map(|f| f.as_ref().map(|v| v.as_slice())).collect();
        let mut made: std::collections::HashMap<(String, usize), Grips> = Default::default();
        let mut get = |root: i32, name: &str, t: usize| -> Grips {
            made.entry((name.to_string(), t)).or_insert_with(|| st::grips_for(&book, &shapes, root, name, t)).clone()
        };
        let grips = changes.iter().map(|c| c.ty.map(|t| get(c.root, &c.root_name, t))).collect();
        let colour = changes.iter().map(|c| c.ty.and_then(colour_of).map(|t| get(c.root, &c.root_name, t))).collect();
        let done = Arc::new(Study { changes, beats, grips, colour });
        if let Some((k, slot)) = WORK.lock().unwrap().as_mut() {
            if k.1 == text {
                *slot = Some(done);
            }
        }
        ctx.request_repaint();
    });
    None
}

/// How wide the window can be (frets): 4, a comping range (one finger a fret, the default), or 6.
const WIDES: [u8; 2] = [4, 6];
/// The highest fret the window starts on.
const LAST: u8 = 12;
const AMBER: Color32 = Color32::from_rgb(200, 140, 30);

/// A degree's name over a root, for a chord type (minor ones have b3 and b5; the others #9 and #11).
fn degree(iv: i32, minor: bool) -> &'static str {
    match iv.rem_euclid(12) {
        0 => "R",
        1 => "b9",
        2 => "9",
        3 if minor => "b3",
        3 => "#9",
        4 => "3",
        5 => "11",
        6 if minor => "b5",
        6 => "#11",
        7 => "5",
        8 => "b13",
        9 => "13",
        10 => "b7",
        _ => "7",
    }
}

fn is_minor(t: Option<usize>) -> bool {
    t.is_some_and(|t| {
        let n = crate::chord_book::CHORD_TYPES[t].name;
        (n.starts_with('m') && !n.starts_with("maj")) || n == "dim7"
    })
}

/// A scale's notes with their names, from the book's spelling of it ("F# G# A B C D E").
fn named(text: &str) -> Vec<(i32, &str)> {
    text.split_whitespace().filter_map(|n| Some((crate::chart::note_index(n)?.rem_euclid(12), n))).collect()
}

/// The scale notes that change from one chord to the next: a note a half step from one that goes as "G > G#", the
/// others as "adds C" or "drops B".
fn changed_notes(a: &[(i32, &str)], b: &[(i32, &str)]) -> Vec<String> {
    let has = |s: &[(i32, &str)], p: i32| s.iter().any(|x| x.0 == p);
    let mut gone: Vec<(i32, &str)> = a.iter().copied().filter(|x| !has(b, x.0)).collect();
    let mut out = Vec::new();
    for &(p, to) in b.iter().filter(|x| !has(a, x.0)) {
        match gone.iter().position(|q| matches!((p - q.0).rem_euclid(12), 1 | 11)) {
            Some(k) => out.push(format!("{} > {to}", gone.remove(k).1)),
            None => out.push(format!("adds {to}")),
        }
    }
    out.extend(gone.iter().map(|q| format!("drops {}", q.1)));
    out
}

/// What PLAY THROUGH is playing: since when (the count-in first, `lead` seconds), a strum every `gap` seconds, `steps`
/// of them a time through, looping on the band's player; `sig` what it was made from (when that changes, it plays
/// the new way from the same place).
pub(crate) struct StudyPlay {
    t0: Instant,
    lead: f32,
    gap: f32,
    steps: usize,
    sig: u64,
}

/// A maj7 or a 7 with the #11 colour (maj7#11, 7#11).
fn colour_of(t: usize) -> Option<usize> {
    let types = &crate::chord_book::CHORD_TYPES;
    match types[t].name {
        "maj7" => types.iter().position(|c| c.name == "maj7#11"),
        "7" => types.iter().position(|c| c.name == "7#11"),
        _ => None,
    }
}

fn hash_of(x: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// (BACKLINE_STUDY_PLAY=1: PLAY THROUGH starts by itself once, for pictures)
static AUTO_PLAYED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl App {
    /// The strum of PLAY THROUGH sounding now (None in the count-in, or when it isn't playing).
    fn study_step(&self) -> Option<usize> {
        let p = self.study_play.as_ref()?;
        let t = p.t0.elapsed().as_secs_f32() - p.lead;
        (t >= 0.0 && p.steps > 0).then(|| (t / p.gap) as usize % p.steps)
    }

    /// Stop PLAY THROUGH (the band's player with it).
    pub(crate) fn study_stop(&mut self) {
        if self.study_play.take().is_some() {
            self.player.send(crate::player::Cmd::Pcm(1, Vec::new(), Vec::new(), 0.0));
        }
    }

    /// PLAY THROUGH: `strums` one every `gap` seconds, the band's bass and drums under them (`band`), looping on the
    /// band's player; a bar's count-in first, or, playing already, carrying on from the same place.
    #[allow(clippy::too_many_arguments)]
    fn study_play_start(&mut self, chart_text: &str, strums: &[Vec<i32>], gap: f32, beats: u32, bpm: u32, band: bool, sig: u64) {
        let pass = strums.len() as f32 * gap;
        let len = (pass * crate::band::RATE) as usize;
        if len == 0 {
            return;
        }
        let mut mix = vec![0f32; len];
        if band {
            let lv = [self.band_lv[0], 0.0, self.band_lv[2]];
            let key = hash_of((chart_text, bpm, self.band_style, lv.map(f32::to_bits)));
            let pcm = match &self.study_band {
                Some((k, p)) if *k == key => p.clone(),
                _ => {
                    let chart = crate::chart::parse_friendly(chart_text);
                    let order: Vec<usize> = (0..chart.bars.len()).collect();
                    let p = Arc::new(crate::band::render(&chart, &order, bpm as f32, self.band_style, lv, false));
                    self.study_band = Some((key, p.clone()));
                    p
                }
            };
            // (round the loop: what rings past the end comes in at the start)
            for (k, x) in pcm.iter().enumerate() {
                mix[k % len] += *x as f32 * 0.55;
            }
        }
        for (k, x) in crate::band::sequence_sound(strums, gap).iter().enumerate() {
            mix[k % len] += *x as f32 * 0.9;
        }
        let mut body: Vec<i16> = mix.iter().map(|v| ((v / 30000.0).tanh() * 28000.0) as i16).collect();
        let (lead, t0) = match self.study_play.as_ref() {
            Some(p) => {
                let t = (p.t0.elapsed().as_secs_f32() - p.lead).max(0.0);
                let was = p.steps as f32 * p.gap;
                let frac = if was > 0.0 { (t / was).fract() } else { 0.0 };
                body.rotate_left(((frac * len as f32) as usize).min(len - 1));
                (Vec::new(), Instant::now() - Duration::from_secs_f32(frac * pass))
            }
            None => (crate::band::count_in(beats, bpm as f32), Instant::now()),
        };
        let lead_secs = if lead.is_empty() { 0.0 } else { beats as f32 * 60.0 / bpm as f32 };
        // (the band's player is PLAY THROUGH's now: the chart's band, if it played, has stopped)
        self.band_on = false;
        self.study_play = Some(StudyPlay { t0, lead: lead_secs, gap, steps: strums.len(), sig });
        self.player.send(crate::player::Cmd::Pcm(1, lead, body, 0.9));
    }

    /// The STUDY tab of tune `i` (only reached with the book loaded). What you set is kept with the tune.
    pub(crate) fn tune_study(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, i: usize) {
        let Some(book) = self.cb_book.clone() else { return };
        let (name, chart_text, tune_bpm) = {
            let t = &self.store.tunes[i];
            (t.name.clone(), t.chart.clone(), if t.bpm == 0 { 120 } else { t.bpm })
        };
        self.study_seen = Instant::now();
        self.seq_tick(ui.ctx());
        if chart_text.trim().is_empty() {
            ui.label(
                egui::RichText::new("This tune has no chart yet. Add one on its Chart page, and its chords show up here.")
                    .color(pal().ink2),
            );
            return;
        }
        let Some(s) = study_of(ui.ctx(), &book, &chart_text) else {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Finding every Chord Book grip for this tune's chords...").color(pal().ink2));
            return;
        };
        let n = s.changes.len();
        if n == 0 {
            ui.label(egui::RichText::new("No chords found in this tune's chart.").color(pal().ink2));
            return;
        }
        if self.study_for != name {
            self.study_for = name;
            self.study_sel = 0;
            self.study_stop();
        }
        self.study_sel = self.study_sel.min(n - 1);
        // as you left it, lined up with the chart's chords (one the chart has changed since starts afresh)
        let was = self.store.tunes[i].study.clone();
        let mut sv = was.clone();
        sv.chords = (0..n)
            .map(|c| match was.chords.get(c) {
                Some(x) if x.chord == s.changes[c].text => x.clone(),
                _ => StudyChord { chord: s.changes[c].text.clone(), ..Default::default() },
            })
            .collect();
        let sharp: Vec<bool> = sv.chords.iter().map(|x| x.sharp).collect();
        let picked: Vec<Option<[Option<u8>; 6]>> = sv.chords.iter().map(|x| x.grip).collect();
        let scale_pick: Vec<String> = sv.chords.iter().map(|x| x.scale.clone()).collect();
        let bpm = if sv.bpm > 0 { sv.bpm } else { tune_bpm };
        let lo = (if sv.lo == 0 { 7 } else { sv.lo }).clamp(1, LAST);
        let wide = if sv.wide == 6 { 6 } else { 4 };
        let hi = lo + wide - 1;
        let sets: Vec<String> = book.sets.iter().filter(|s| s.strings.len() == 4).map(|s| s.name.clone()).collect();
        let (rule, rule_k) = match sv.rule.as_str() {
            "" => (Rule::Any, 0),
            "mix" => (Rule::Mix, 1),
            r => match (sets.iter().position(|x| x == r), book.sets.iter().position(|x| x.name == r)) {
                (Some(k), Some(si)) => (Rule::Stay(si), k + 2),
                _ => (Rule::Any, 0),
            },
        };
        let allowed = |g: &Grip| !matches!(rule, Rule::Stay(x) if g.set != x);
        let fam = |c: usize| -> Option<&Grips> {
            if sharp[c] {
                s.colour[c].as_ref().or(s.grips[c].as_ref())
            } else {
                s.grips[c].as_ref()
            }
        };
        let ty_of = |c: usize| -> Option<usize> {
            let t = s.changes[c].ty?;
            Some(if sharp[c] { colour_of(t).unwrap_or(t) } else { t })
        };
        // each chord's scale: the one you picked, else the book's (its name with the root, its notes, spelled)
        let scale_of = |c: usize| -> Option<(String, Vec<i32>, String)> {
            let (g, t, ch) = (fam(c)?, ty_of(c)?, &s.changes[c]);
            let pick = scale_pick[c].as_str();
            match st::scale_options(t).into_iter().skip(1).find(|o| o.0 == pick) {
                Some((nm, steps)) => Some((
                    format!("{} {nm}", ch.root_name),
                    steps.iter().map(|x| (x + ch.root).rem_euclid(12)).collect(),
                    crate::theory::scale_names(&ch.root_name, ch.root, &steps).join(" "),
                )),
                None => Some((format!("{} {}", ch.root_name, g.scale_name), g.scale.clone(), g.scale_text.clone())),
            }
        };
        // each chord's 4-note grips in the window, the book's order
        let cands: Vec<Vec<&Grip>> = (0..n)
            .map(|c| {
                fam(c)
                    .map(|g| g.grips.iter().filter(|g| g.pitches.len() == 4 && st::fits(g, lo, hi)).collect())
                    .unwrap_or_default()
            })
            .collect();
        // the nearest path through the chords that have grips here (a chord the book has no type for is passed over),
        // then the grips you picked
        let with: Vec<usize> = (0..n).filter(|&c| !cands[c].is_empty()).collect();
        let found = st::path(&with.iter().map(|&c| cands[c].clone()).collect::<Vec<_>>(), rule);
        let mut on: Vec<Option<usize>> = vec![None; n];
        if let Some(p) = &found {
            for (k, &c) in with.iter().enumerate() {
                on[c] = Some(p[k]);
            }
        } else {
            for &c in &with {
                on[c] = cands[c].iter().position(|g| allowed(g)).or(Some(0));
            }
        }
        for c in 0..n {
            if let Some(k) = picked[c].and_then(|fr| cands[c].iter().position(|g| g.frets == fr && allowed(g))) {
                on[c] = Some(k);
            }
        }
        let grip_at = |c: usize| on[c].and_then(|k| cands[c].get(k).copied());
        let prev_of = |c: usize| (1..n).map(|d| (c + n - d) % n).find(|&p| s.changes[p].ty.is_some());

        // ---- PLAY THROUGH: a strum a bar (a half bar when a chord lasts half of one), the chord it's on followed;
        // played again the new way, from the same place, when the path, tempo or band change
        let unit = if s.changes.iter().all(|c| c.bars.fract() == 0.0) { 1.0 } else { 0.5 };
        let step_of: Vec<usize> =
            (0..n).flat_map(|c| std::iter::repeat_n(c, ((s.changes[c].bars / unit).round() as usize).max(1))).collect();
        let step_gap = unit * s.beats as f32 * 60.0 / bpm as f32;
        let strums: Vec<Vec<i32>> = step_of.iter().map(|&c| grip_at(c).map(|g| g.pitches.clone()).unwrap_or_default()).collect();
        let band = !sv.no_band;
        let sig = hash_of((&strums, step_gap.to_bits(), band, &chart_text, self.band_style));
        let auto =
            std::env::var_os("BACKLINE_STUDY_PLAY").is_some() && !AUTO_PLAYED.swap(true, std::sync::atomic::Ordering::Relaxed);
        if self.study_play.as_ref().is_some_and(|p| p.sig != sig) || auto {
            self.study_play_start(&chart_text, &strums, step_gap, s.beats, bpm, band, sig);
        }
        if let Some(&c) = self.study_step().and_then(|k| step_of.get(k)) {
            self.study_sel = c;
        }
        if self.study_play.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        }

        ui.add_space(6.0);
        // ---- the window: arrows, the whole neck, and the path's strings
        ui.horizontal_wrapped(|ui| {
            label(ui, "FRETS", 52.0);
            if retro_btn_w(ui, "<", 28.0, false).tip("Move down a fret").clicked() {
                sv.lo = lo.saturating_sub(1).max(1);
            }
            lcd_box(ui, &format!("{lo}-{hi}"), 64.0, pal().ink);
            if retro_btn_w(ui, ">", 28.0, false).tip("Move up a fret").clicked() {
                sv.lo = (lo + 1).min(LAST);
            }
            for w in WIDES {
                let tip = if w == 4 {
                    "A comping range: 4 frets, one finger a fret. Comp the whole tune without leaving it, then move it"
                } else {
                    "6 frets: more grips to pick from"
                };
                if retro_btn_w(ui, &format!("{w} FRETS"), 64.0, wide == w).tip(tip).clicked() {
                    sv.wide = w;
                }
            }
            ui.add_space(6.0);
            if let Some(f) = whole_neck(ui, lo, hi, grip_at(self.study_sel)) {
                sv.lo = f;
            }
            ui.add_space(6.0);
            let mut items: Vec<String> = vec!["ANY STRINGS".into(), "MIX".into()];
            items.extend(sets.iter().map(|n| format!("ON {n}")));
            let refs: Vec<&str> = items.iter().map(|s| s.as_str()).collect();
            if let Some(k) = dropdown(ui, "study_rule", "PATH", &refs, rule_k.min(refs.len() - 1), 130.0) {
                sv.rule = match k {
                    0 => String::new(),
                    1 => "mix".into(),
                    k => sets[k - 2].clone(),
                };
                sv.chords.iter_mut().for_each(|x| x.grip = None);
            }
            if picked.iter().any(|p| p.is_some())
                && retro_btn(ui, "NEAREST PATH", false).tip("Undo your picks: the nearest way through again").clicked()
            {
                sv.chords.iter_mut().for_each(|x| x.grip = None);
            }
        });
        ui.add_space(6.0);
        // ---- the chords, as the chart spells them
        ui.horizontal_wrapped(|ui| {
            for c in 0..n {
                let ch = &s.changes[c];
                let bars = if ch.bars == 1.0 { "1 bar".to_string() } else { format!("{} bars", ch.bars) };
                let tip = match scale_of(c) {
                    None => format!("{bars}. Not a chord type the Chord Book has"),
                    Some(sc) => format!("{bars}. {}", sc.0),
                };
                if retro_btn(ui, &ch.text, c == self.study_sel).tip(tip).clicked() {
                    self.study_sel = c;
                }
            }
        });
        ui.add_space(8.0);
        // ---- the chord you're on, big
        let c = self.study_sel;
        let ch = &s.changes[c];
        let minor = is_minor(ch.ty);
        match (fam(c), scale_of(c), ty_of(c)) {
            (Some(g), Some(sc), Some(t)) => {
                let prev = prev_of(c).and_then(|p| scale_of(p).map(|f| (p, f)));
                ui.horizontal_wrapped(|ui| {
                    let shown = if sharp[c] && s.colour[c].is_some() {
                        let t = ch.ty.map(|t| crate::chord_book::CHORD_TYPES[t].name).unwrap_or("");
                        format!("{}{}", ch.root_name, if t == "7" { "7#11" } else { "maj7#11" })
                    } else {
                        ch.text.clone()
                    };
                    ui.label(egui::RichText::new(shown).size(20.0).color(pal().ink).strong());
                    // the scale: the book's, or another that holds the chord's notes
                    let opts = st::scale_options(t);
                    let items: Vec<String> = opts
                        .iter()
                        .enumerate()
                        .map(|(k, o)| format!("{} {}{}", ch.root_name, o.0, if k == 0 { " (BOOK)" } else { "" }))
                        .collect();
                    let refs: Vec<&str> = items.iter().map(|x| x.as_str()).collect();
                    let k = opts.iter().skip(1).position(|o| o.0 == scale_pick[c]).map_or(0, |k| k + 1);
                    if let Some(k) = dropdown(ui, "study_scale", "SCALE", &refs, k, 150.0) {
                        sv.chords[c].scale = if k == 0 { String::new() } else { opts[k].0.clone() };
                    }
                    ui.add(egui::Label::new(egui::RichText::new(sc.2.clone()).color(pal().ink2)).extend());
                });
                ui.horizontal_wrapped(|ui| {
                    if s.colour[c].is_some()
                        && retro_btn(ui, "#11", sharp[c]).tip("Add the #11 colour: the book's #11 grips and scale").clicked()
                    {
                        sv.chords[c].sharp = !sharp[c];
                        sv.chords[c].grip = None;
                        sv.chords[c].scale.clear();
                    }
                    if let Some(g) = grip_at(c) {
                        if retro_btn(ui, "STRUM", false).tip("Hear this grip").clicked() {
                            acts.push(Action::PlayNotes(g.pitches.clone()));
                        }
                    }
                    // the scale's notes in the window, up and back down
                    let mut up: Vec<i32> = (0..6)
                        .flat_map(|st| (lo..=hi).map(move |f| crate::theory::STANDARD[st] + f as i32))
                        .filter(|m| sc.1.contains(&m.rem_euclid(12)))
                        .collect();
                    up.sort();
                    up.dedup();
                    let tip = format!("Hear {} in frets {lo}-{hi}, up and back down", sc.0);
                    self.seq_button(
                        ui,
                        acts,
                        "PLAY SCALE",
                        &tip,
                        "study scale",
                        || up.iter().chain(up.iter().rev().skip(1)).map(|m| vec![*m]).collect(),
                        0.22,
                    );
                    let fit = g.grips.iter().filter(|x| st::fits(x, lo, hi)).count();
                    ui.add(
                        egui::Label::new(egui::RichText::new(format!("{fit} grips in frets {lo}-{hi}")).color(pal().dim))
                            .extend(),
                    );
                });
                if let Some((p, pf)) = &prev {
                    let moves = changed_notes(&named(&pf.2), &named(&sc.2));
                    let text = if moves.is_empty() {
                        format!("Same notes as {}", s.changes[*p].text)
                    } else {
                        format!("From {}: {}", s.changes[*p].text, moves.join(", "))
                    };
                    ui.label(egui::RichText::new(text).color(AMBER));
                }
                let prev_scale = prev.map(|(_, f)| f.1);
                study_neck(ui, ch.root, minor, &sc.1, prev_scale.as_deref(), grip_at(c), lo, hi);
            }
            _ => {
                ui.label(
                    egui::RichText::new(format!("{} isn't one of the Chord Book's chord types.", ch.text)).color(pal().ink2),
                );
            }
        }
        ui.add_space(8.0);
        // ---- your path, as chord boxes
        if found.is_none() && !with.is_empty() {
            let missing: Vec<&str> =
                with.iter().filter(|&&c| !cands[c].iter().any(|g| allowed(g))).map(|&c| s.changes[c].text.as_str()).collect();
            if !missing.is_empty() {
                ui.label(
                    egui::RichText::new(format!(
                        "No 4-note grip on these strings in frets {lo}-{hi} for {}.",
                        missing.join(", ")
                    ))
                    .color(pal().red),
                );
            }
        }
        let total: i32 = with.windows(2).filter_map(|w| Some(st::cost(grip_at(w[0])?, grip_at(w[1])?)?)).sum();
        ui.horizontal_wrapped(|ui| {
            label(ui, "YOUR PATH", 92.0);
            ui.label(egui::RichText::new(format!("{total} frets moved in all")).color(pal().dim));
        });
        ui.horizontal_wrapped(|ui| {
            if self.study_play.is_some() {
                if retro_btn(ui, "STOP", true).clicked() {
                    self.study_stop();
                }
            } else if retro_btn(ui, "PLAY THROUGH", false)
                .tip("Strum your path through the tune, a strum a bar, round and round till you stop it; the neck follows along")
                .clicked()
            {
                self.study_play_start(&chart_text, &strums, step_gap, s.beats, bpm, band, sig);
            }
            if retro_btn(ui, "BAND", band).tip("Bass and drums under it (the band's style and levels from the Chart)").clicked() {
                sv.no_band = band;
            }
            if retro_btn_w(ui, "-", 24.0, false).tip("Slower (the tune's own tempo stays as it is)").clicked() {
                sv.bpm = bpm.saturating_sub(5).max(40);
            }
            lcd_box(ui, &format!("{bpm} BPM"), 84.0, pal().ink);
            if retro_btn_w(ui, "+", 24.0, false).tip("Faster (the tune's own tempo stays as it is)").clicked() {
                sv.bpm = (bpm + 5).min(320);
            }
        });
        // (rows by hand: egui doesn't wrap columns; boxes as big as the panel has room for)
        let shown: Vec<usize> = (0..n).filter(|&c| !cands[c].is_empty()).collect();
        let gap = 10.0;
        let avail = ui.available_width();
        let per = (((avail + gap) / (120.0 + gap)).floor() as usize).clamp(1, 8);
        let bw = ((avail - gap * (per - 1) as f32) / per as f32).min(140.0);
        for row in shown.chunks(per) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &c in row {
                    let g = grip_at(c);
                    let from = prev_of(c).and_then(grip_at);
                    let root = s.changes[c].root;
                    let minor = is_minor(s.changes[c].ty);
                    ui.vertical(|ui| {
                        ui.set_width(bw);
                        if retro_btn_w(ui, &s.changes[c].text, bw, c == self.study_sel).clicked() {
                            self.study_sel = c;
                        }
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(bw, bw * 1.15), Sense::click());
                        if let Some(g) = g {
                            let held: Vec<i32> = from.map(|f| f.pitches.clone()).unwrap_or_default();
                            crate::fretboard::chord_box_coloured(ui.painter(), rect, &g.frets, &|m| {
                                let fill = if m.rem_euclid(12) == root {
                                    Color32::from_rgb(240, 165, 150)
                                } else if from.is_some() && !held.contains(&m) {
                                    Color32::from_rgb(240, 196, 110)
                                } else {
                                    Color32::from_gray(245)
                                };
                                (degree(m - root, minor).to_string(), fill)
                            });
                        }
                        let k = on[c].unwrap_or(0);
                        // (up / down only through the grips the PATH allows: one string set when it's on one)
                        let ok: Vec<usize> = (0..cands[c].len()).filter(|&j| allowed(cands[c][j])).collect();
                        let len = ok.len();
                        let at = ok.iter().position(|&j| j == k);
                        let before = at.map_or(ok.last().copied(), |a| ok.get((a + len - 1) % len).copied());
                        let after = at.map_or(ok.first().copied(), |a| ok.get((a + 1) % len).copied());
                        let set = g.map(|g| book.sets[g.set].name.clone()).unwrap_or_default();
                        let tip = g
                            .map(|g| {
                                format!(
                                    "Click to hear it\n{}\n{}. Strings {set}. Grip {} of {len} here",
                                    g.from,
                                    g.group,
                                    at.map_or(0, |a| a + 1)
                                )
                            })
                            .unwrap_or_default();
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked() {
                            self.study_sel = c;
                            if let Some(g) = g {
                                acts.push(Action::PlayNotes(g.pitches.clone()));
                            }
                        }
                        ui.horizontal(|ui| {
                            if let Some(j) = before.filter(|_| {
                                retro_btn_w(ui, "^", 28.0, false)
                                    .tip("Another grip: the one before, in the book's order")
                                    .clicked()
                            }) {
                                sv.chords[c].grip = Some(cands[c][j].frets);
                                self.study_sel = c;
                                acts.push(Action::PlayNotes(cands[c][j].pitches.clone()));
                            }
                            ui.add_space((bw - 56.0 - 2.0 * ui.spacing().item_spacing.x).max(0.0));
                            if let Some(j) = after.filter(|_| {
                                retro_btn_w(ui, "v", 28.0, false).tip("Another grip: the next one, in the book's order").clicked()
                            }) {
                                sv.chords[c].grip = Some(cands[c][j].frets);
                                self.study_sel = c;
                                acts.push(Action::PlayNotes(cands[c][j].pitches.clone()));
                            }
                        });
                    });
                }
            });
            ui.add_space(6.0);
        }
        ui.add_space(16.0);
        // kept with the tune (chords left as the book has them aren't written down)
        if sv.chords.iter().all(|x| !x.sharp && x.scale.is_empty() && x.grip.is_none()) {
            sv.chords.clear();
        }
        if sv != was {
            self.store.tunes[i].study = sv;
            self.store_dirty = true;
        }
    }
}

/// The whole neck small (frets 0 to 17), the window boxed on it with the grip in it; a click or a drag along it
/// moves the window there (the fret it starts on returned).
fn whole_neck(ui: &mut egui::Ui, lo: u8, hi: u8, grip: Option<&Grip>) -> Option<u8> {
    let w = (ui.available_width() - 300.0).clamp(220.0, 420.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::Grab).tip("Click or drag to move the window along the neck");
    let p = ui.painter_at(r);
    let frets = 18.0;
    let cw = r.width() / frets;
    let x = |f: f32| r.min.x + f * cw;
    let sh = (r.height() - 6.0) / 5.0;
    let y = |s: usize| r.min.y + 3.0 + (5 - s) as f32 * sh;
    inset(&p, r, pal().panel_dk);
    for f in 1..18 {
        p.line_segment(
            [Pos2::new(x(f as f32), r.min.y + 2.0), Pos2::new(x(f as f32), r.max.y - 2.0)],
            Stroke::new(1.0_f32, pal().ink2.gamma_multiply(0.35)),
        );
    }
    for s in 0..6 {
        p.line_segment(
            [Pos2::new(r.min.x, y(s)), Pos2::new(r.max.x, y(s))],
            Stroke::new(1.0_f32, pal().ink2.gamma_multiply(0.5)),
        );
    }
    for f in [3, 5, 7, 9, 12, 15, 17] {
        p.circle_filled(Pos2::new(x(f as f32 + 0.5), r.center().y), 1.6, pal().dim);
    }
    if let Some(g) = grip {
        for (s, f) in g.frets.iter().enumerate() {
            if let Some(f) = f {
                p.circle_filled(Pos2::new(x(*f as f32 + 0.5), y(s)), 2.4, pal().ink);
            }
        }
    }
    let bx = Rect::from_min_max(Pos2::new(x(lo as f32), r.min.y), Pos2::new(x(hi as f32 + 1.0), r.max.y));
    p.rect_stroke(bx, 0.0, Stroke::new(2.0_f32, pal().red));
    if resp.clicked() || resp.dragged() {
        let at = resp.interact_pointer_pos()?;
        let f = ((at.x - r.min.x) / cw).floor() as i32 - ((hi - lo + 1) as i32 / 2) + 1;
        return Some(f.clamp(1, LAST as i32) as u8);
    }
    None
}

/// The window of the neck, big (high string on top): the chord's scale on every string, your grip dark, the root
/// red, the notes that changed from the chord before amber; degrees on the dots, the frets' numbers under it.
#[allow(clippy::too_many_arguments)]
fn study_neck(
    ui: &mut egui::Ui,
    root: i32,
    minor: bool,
    scale: &[i32],
    prev: Option<&[i32]>,
    grip: Option<&Grip>,
    lo: u8,
    hi: u8,
) {
    let w = ui.available_width().min(900.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 206.0), Sense::hover());
    let p = ui.painter_at(r);
    let n = (hi - lo + 1) as f32;
    let board = Rect::from_min_max(Pos2::new(r.min.x + 8.0, r.min.y + 6.0), Pos2::new(r.max.x - 8.0, r.max.y - 22.0));
    let cw = board.width() / n;
    let sh = board.height() / 6.0;
    let x = |f: u8| board.min.x + (f - lo) as f32 * cw + cw / 2.0;
    let y = |s: usize| board.min.y + sh * 0.5 + (5 - s) as f32 * sh;
    inset(&p, board, pal().panel_dk);
    for k in 0..=(hi - lo + 1) {
        let xx = board.min.x + k as f32 * cw;
        let wd: f32 = if lo == 1 && k == 0 { 4.0 } else { 1.5 };
        p.line_segment([Pos2::new(xx, board.min.y), Pos2::new(xx, board.max.y)], Stroke::new(wd, pal().ink2.gamma_multiply(0.6)));
    }
    for s in 0..6 {
        p.line_segment(
            [Pos2::new(board.min.x, y(s)), Pos2::new(board.max.x, y(s))],
            Stroke::new(1.8 - s as f32 * 0.2, pal().ink2),
        );
    }
    for f in lo..=hi {
        ptext(&p, Pos2::new(x(f), r.max.y - 10.0), egui::Align::Center, &f.to_string(), 1.0, pal().dim);
    }
    let rad = (cw * 0.34).min(sh * 0.44);
    let held: Vec<(usize, u8)> =
        grip.map(|g| g.frets.iter().enumerate().filter_map(|(s, f)| f.map(|f| (s, f))).collect()).unwrap_or_default();
    for s in 0..6 {
        for f in lo..=hi {
            let m = crate::theory::STANDARD[s] + f as i32;
            let pc = m.rem_euclid(12);
            let mine = held.contains(&(s, f));
            if !mine && !scale.contains(&pc) {
                continue;
            }
            let c = Pos2::new(x(f), y(s));
            let is_root = pc == root;
            let changed = prev.is_some_and(|pv| !pv.contains(&pc));
            let txt = degree(pc - root, minor);
            if mine {
                let fill = if is_root {
                    pal().red
                } else if changed {
                    AMBER
                } else {
                    pal().ink
                };
                p.circle_filled(c, rad, fill);
                let ink = if is_root || changed { Color32::WHITE } else { pal().panel };
                ptext(&p, c, egui::Align::Center, txt, 1.0, ink);
            } else {
                let (fill, edge) = if changed {
                    (AMBER.gamma_multiply(0.35), AMBER)
                } else {
                    (pal().panel_lt, if is_root { pal().red } else { pal().dim })
                };
                p.circle_filled(c, rad * 0.82, fill);
                p.circle_stroke(c, rad * 0.82, Stroke::new(if is_root || changed { 2.0_f32 } else { 1.0 }, edge));
                ptext(&p, c, egui::Align::Center, txt, 1.0, if is_root { pal().red } else { pal().ink });
            }
        }
    }
}
