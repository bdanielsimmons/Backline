//! TRIAD PAIRS (under LINES > OVER CHORDS): two triads with six different notes between them, played in turn.
//! Over a chord - the pairs that fit it, best first, or any two you pick - or through changes (the open tune, or a
//! set progression in any key), a pair for each chord, with the band. In a position (the five SCALE FINGERINGS has,
//! numbered the same way, or every one in turn up the neck), on one string set, or anywhere, the exercises written
//! out in notation and tab. The working out is in tp_core.rs.

use super::*;
use crate::improv::{caged, chord_rel, look_piano, neck_view, root_place, NeckDot, Spot};
use crate::lines;
use crate::si_core::SI_SCALES;
use crate::theory;
use crate::tp_core::{self, Triad, Voicing, KINDS};
use std::collections::HashMap;

/// Where the voicings' lowest notes may be, anywhere on the neck (E on the 4th string's 2nd fret to the A above).
const LO: i32 = 52;
const HI: i32 = 69;
/// The highest fret used on a string set.
const TOP: u8 = 15;
/// The two triads' colours (as in PENTATONICS & MORE).
const COL_A: Color32 = Color32::from_rgb(95, 168, 211);
const COL_B: Color32 = Color32::from_rgb(217, 164, 65);

/// The set changes to play through: name, then each bar's chords as (root from the key, suffix).
type Prog = (&'static str, &'static [&'static [(i32, &'static str)]]);
const PROGS: [Prog; 6] = [
    ("II-V-I IN MAJOR", &[&[(2, "m7")], &[(7, "7")], &[(0, "maj7")], &[(0, "maj7")]]),
    ("II-V-I IN MINOR", &[&[(2, "m7b5")], &[(7, "7b9")], &[(0, "m6")], &[(0, "m6")]]),
    ("I-VI-II-V", &[&[(0, "maj7")], &[(9, "m7")], &[(2, "m7")], &[(7, "7")]]),
    ("III-VI-II-V-I", &[&[(4, "m7")], &[(9, "7")], &[(2, "m7")], &[(7, "7")], &[(0, "maj7")], &[(0, "maj7")]]),
    (
        "JAZZ BLUES",
        &[
            &[(0, "7")],
            &[(5, "7")],
            &[(0, "7")],
            &[(7, "m7"), (0, "7")],
            &[(5, "7")],
            &[(6, "dim7")],
            &[(0, "7")],
            &[(9, "7")],
            &[(2, "m7")],
            &[(7, "7")],
            &[(0, "7"), (9, "7")],
            &[(2, "m7"), (7, "7")],
        ],
    ),
    ("COLTRANE CYCLE", &[&[(0, "maj7"), (3, "7")], &[(8, "maj7"), (11, "7")], &[(4, "maj7"), (7, "7")], &[(0, "maj7")]]),
];

/// Where on the neck the lines go.
const WHERE: [&str; 3] = ["IN A POSITION", "ON THREE STRINGS", "ANYWHERE"];

/// The string sets: name, the lowest of the three (0 = low E).
const STRINGS: [(&str, usize); 4] = [("1ST 2ND 3RD", 3), ("2ND 3RD 4TH", 2), ("3RD 4TH 5TH", 1), ("4TH 5TH 6TH", 0)];

/// A position's notes, low to high, and where each is played in it.
fn pool_of(pos: &[Spot]) -> (Vec<i32>, HashMap<i32, Spot>) {
    let look: HashMap<i32, Spot> = pos.iter().map(|s| (theory::STANDARD[s.0] + s.1 as i32, *s)).collect();
    let mut pool: Vec<i32> = look.keys().copied().collect();
    pool.sort();
    (pool, look)
}

/// A triad's name, spelt in its own key: D, EM, F#+, BDIM.
fn triad_name(t: Triad) -> String {
    format!("{}{}", theory::note_name(t.root, lines::key_sharps(t.root)), KINDS[t.kind as usize].1)
}

/// A scale's name without what is in brackets: LYDIAN (#11) is LYDIAN.
fn scale_short(i: usize) -> &'static str {
    SI_SCALES[i].0.split(" (").next().unwrap_or(SI_SCALES[i].0)
}

impl App {
    /// The voicings of a triad where the page plays them: in the position (`pool`, its notes), on the string set
    /// picked, or anywhere (by pitch).
    fn tp_voicings(&self, t: Triad, second: bool, pool: &[i32]) -> Vec<Voicing> {
        match self.tp_where {
            0 => tp_core::in_pool(t, pool, second),
            1 => tp_core::on_strings(t, STRINGS[(self.tp_strings as usize).min(STRINGS.len() - 1)].1, &theory::STANDARD, TOP, second),
            _ => tp_core::by_pitch(t, LO, HI, second),
        }
    }

    /// IN A POSITION: the five positions around `root` (five frets each, where SCALE FINGERINGS has its positions,
    /// numbered the way you number those) and the one to play in - with every one in turn, up the neck, after them
    /// when `all`. Returns each position's spots (every fret of its five, a note on one string only) in their
    /// numbered order, and the pick (their count: every one in turn).
    fn tp_positions(&mut self, ui: &mut egui::Ui, root: i32, all: bool) -> (Vec<Vec<Spot>>, usize) {
        let chromatic: Vec<i32> = (0..12).collect();
        let by_neck = caged(root, &chromatic);
        let np = by_neck.len();
        let about: Vec<String> = by_neck.iter().map(|p| root_place(p, root)).collect();
        // position 1: the one SCALE FINGERINGS has as 1, else the root on the 5th string under the 2nd finger
        let def = ["ROOT ON 5TH STRING, 2ND", "ROOT ON 5TH"]
            .iter()
            .find_map(|u| about.iter().position(|a| a.starts_with(u)))
            .unwrap_or(0);
        let first = about.iter().position(|a| !self.pf_num.is_empty() && *a == self.pf_num).unwrap_or(def);
        let numbered: Vec<Vec<Spot>> = (0..np).map(|k| by_neck[(first + k) % np].clone()).collect();
        let mut shown: Vec<String> = numbered
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let lo = p.iter().map(|s| s.1).min().unwrap_or(0);
                format!("{}  \u{00B7}  FRETS {}-{}", k + 1, lo, lo + 4)
            })
            .collect();
        if all {
            shown.push("EVERY ONE IN TURN".to_string());
        }
        let n = shown.len();
        let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
        let mut pick = (self.tp_pos as usize).min(n - 1);
        ui.horizontal(|ui| {
            crate::views::form_label(ui, "POSITION");
            if retro_btn_w(ui, "<", 34.0, false).tip("Previous position").clicked() {
                pick = (pick + n - 1) % n;
            }
            let widest = shown.iter().map(|s| crate::font::text_w(s, 2.0)).fold(0.0, f32::max) + 56.0;
            if let Some(i) = crate::dropdown_fixed(ui, "tp_pos", &shown, pick, widest.min(ui.available_width() - 60.0).max(200.0)) {
                pick = i;
            }
            if retro_btn_w(ui, ">", 34.0, false).tip("Next position").clicked() {
                pick = (pick + 1) % n;
            }
        });
        self.tp_pos = pick as u8;
        // where the chord's root is in it (as SCALE FINGERINGS names its positions)
        let note = if pick < np {
            format!("{}, AS IN SCALE FINGERINGS", about[(first + pick) % np])
        } else {
            "ALL FIVE, FROM THE LOWEST UP THE NECK".to_string()
        };
        crate::views::dim_line(ui, &note, 1.0, pal().ink2);
        (numbered, pick)
    }

    /// Whether a spot on the neck is lit: in the position (`window`; none: every one), on the string set, anywhere.
    fn tp_lit_at(&self, window: Option<Vec<Spot>>) -> Box<dyn Fn(Spot) -> bool> {
        match (self.tp_where, window) {
            (0, Some(w)) => Box::new(move |sp: Spot| w.contains(&sp)),
            (1, _) => {
                let low = STRINGS[(self.tp_strings as usize).min(STRINGS.len() - 1)].1;
                Box::new(move |sp: Spot| (low..low + 3).contains(&sp.0))
            }
            _ => Box::new(|_| true),
        }
    }

    /// TRIAD PAIRS.
    pub(crate) fn triad_pairs(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        para(ui, "Two triads with no common notes, six notes in all. Pick a chord for pairs that fit, or run a pair through the changes.", pal().ink2);
        if let Some(i) =
            crate::choice_line(ui, "tp_mode", "OVER", &["A CHORD", "THE CHANGES"], (self.tp_mode as usize).min(1), 200.0)
        {
            self.tp_mode = i as u8;
        }
        if !crate::instrument::cur().fretted {
            // (positions and string sets are the guitar's: on anything else they're played anywhere)
            self.tp_where = 2;
        } else if let Some(i) = crate::choice_line(ui, "tp_where", "WHERE", &WHERE, (self.tp_where as usize).min(2), 220.0) {
            self.tp_where = i as u8;
        }
        if self.tp_where == 1 {
            if let Some(i) = crate::choice_line(
                ui,
                "tp_strings",
                "STRINGS",
                &STRINGS.map(|s| s.0),
                (self.tp_strings as usize).min(STRINGS.len() - 1),
                200.0,
            ) {
                self.tp_strings = i as u8;
            }
        }
        if self.tp_mode == 1 {
            self.tp_changes(ui, acts);
        } else {
            self.tp_chord(ui, acts);
        }
    }

    /// Over a chord: the pair (suggested, or any two), what it is over the chord, the neck, the exercise, the line.
    fn tp_chord(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let (root, suffix, chord_name, chord) = self.si_chord_pick(ui);
        let chord_abs: Vec<i32> = chord.iter().map(|x| (root + x).rem_euclid(12)).collect();
        if let Some(i) = crate::choice_line(
            ui,
            "tp_any",
            "CHOOSE FROM",
            &["PAIRS THAT FIT", "ANY TWO TRIADS"],
            self.tp_any as usize,
            260.0,
        ) {
            self.tp_any = i == 1;
        }
        let deg = |pc: i32| crate::fretboard::degree_in(pc, root, &chord_abs).0;
        let degs = |t: Triad| t.pcs().iter().map(|p| deg(*p)).collect::<Vec<_>>().join(" ");
        let (a, b, about): (Triad, Triad, Vec<String>) = if self.tp_any {
            let names: Vec<&str> = (0..12).map(|pc| theory::note_name(pc, lines::key_sharps(pc))).collect();
            let kinds: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
            for (label, id, which) in [("FIRST TRIAD", "tp_a", 0), ("SECOND TRIAD", "tp_b", 1)] {
                let cur = if which == 0 { self.tp_a } else { self.tp_b };
                let mut next = cur;
                ui.horizontal(|ui| {
                    crate::views::form_label(ui, label);
                    if let Some(i) = crate::dropdown_fixed(ui, &format!("{id}_root"), &names, cur.0.rem_euclid(12) as usize, 70.0) {
                        next.0 = i as i32;
                    }
                    if let Some(i) = crate::dropdown_fixed(ui, &format!("{id}_kind"), &kinds, (cur.1 as usize).min(3), 150.0) {
                        next.1 = i as u8;
                    }
                });
                if which == 0 {
                    self.tp_a = next;
                } else {
                    self.tp_b = next;
                }
            }
            let (a, b) = (Triad::new(self.tp_a.0, self.tp_a.1), Triad::new(self.tp_b.0, self.tp_b.1));
            let mut about = vec![format!("{} = {}     {} = {}", triad_name(a), degs(a), triad_name(b), degs(b))];
            // what to look out for: shared notes, notes that rub
            let shared: Vec<&str> = a.pcs().iter().filter(|p| b.pcs().contains(p)).map(|p| theory::note_name(*p, false)).collect();
            if !shared.is_empty() {
                about.push(format!("THEY SHARE {}: NOT A TRUE PAIR", shared.join(" AND ")));
            }
            let mut rub: Vec<i32> = a.pcs().iter().chain(b.pcs().iter()).copied().filter(|p| tp_core::avoid(&chord, p - root)).collect();
            rub.dedup();
            if !rub.is_empty() {
                let n: Vec<&str> = rub.iter().map(|p| theory::note_name(*p, lines::key_sharps(root))).collect();
                about.push(format!("{} RUBS OVER {}: DON'T LAND ON IT", n.join(" AND "), chord_name));
            }
            (a, b, about)
        } else {
            let fits = tp_core::pairs_for(&chord);
            let (a, b) = tp_core::best_pair(&chord);
            if fits.is_empty() {
                (a.moved(root), b.moved(root), vec!["NO PAIR FITS: ITS OWN TRIAD AND THE ONE A STEP UP".to_string()])
            } else {
                let labels: Vec<String> = fits
                    .iter()
                    .map(|f| {
                        format!(
                            "{} + {}  \u{00B7}  {} {}",
                            triad_name(f.a.moved(root)),
                            triad_name(f.b.moved(root)),
                            theory::note_name(root, lines::key_sharps(root)),
                            scale_short(f.scale)
                        )
                    })
                    .collect();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let pick = (self.tp_pick as usize).min(fits.len() - 1);
                if let Some(i) = crate::choice_line(ui, "tp_pick", "PAIR", &labels, pick, 320.0) {
                    self.tp_pick = i as u8;
                }
                let f = fits[(self.tp_pick as usize).min(fits.len() - 1)];
                let (a, b) = (f.a.moved(root), f.b.moved(root));
                // what it adds: the notes not in the chord
                let mut adds: Vec<i32> = a.pcs().iter().chain(b.pcs().iter()).copied().filter(|p| !chord_abs.contains(p)).collect();
                adds.sort_by_key(|p| (p - root).rem_euclid(12));
                let adds: Vec<&str> = adds.iter().map(|p| deg(*p)).collect();
                let mut about = vec![format!("{} = {}     {} = {}", triad_name(a), degs(a), triad_name(b), degs(b))];
                about.push(format!(
                    "BOTH FROM {} {}.{}",
                    theory::note_name(root, lines::key_sharps(root)),
                    SI_SCALES[f.scale].0,
                    if adds.is_empty() { String::new() } else { format!(" THEY ADD {}.", adds.join(" ")) }
                ));
                (a, b, about)
            }
        };
        section_header(ui, &format!("{} + {} OVER {}", triad_name(a), triad_name(b), chord_name));
        for line in &about {
            crate::views::dim_line(ui, line, 1.0, pal().ink2);
        }

        // the position (or every one in turn)
        let (positions, pick) = if self.tp_where == 0 { self.tp_positions(ui, root, true) } else { (Vec::new(), 0) };

        // the exercise
        let set = self.tp_where == 1;
        let offered: Vec<&(u8, &str, &str, bool)> = tp_core::EXERCISES.iter().filter(|e| e.3 || !set).collect();
        if !offered.iter().any(|e| e.0 == self.tp_ex) {
            self.tp_ex = offered[0].0;
        }
        let names: Vec<&str> = offered.iter().map(|e| e.1).collect();
        let cur = offered.iter().position(|e| e.0 == self.tp_ex).unwrap_or(0);
        if let Some(i) = crate::choice_line(ui, "tp_ex", "PLAY", &names, cur, 220.0) {
            self.tp_ex = offered[i].0;
        }
        let ex = offered.iter().find(|e| e.0 == self.tp_ex).map_or("", |e| e.2);
        crate::views::dim_line(ui, &crate::font::as_label(ex), 1.0, pal().ink2);
        let pcs: Vec<i32> = a.pcs().iter().chain(b.pcs().iter()).copied().collect();
        // the line, and (in a position) which position each note is in
        let mut line: Vec<(i32, Option<Spot>)> = Vec::new();
        let mut owner: Vec<usize> = Vec::new();
        if self.tp_where == 0 {
            let np = positions.len();
            let mut ks: Vec<usize> = if pick >= np { (0..np).collect() } else { vec![pick] };
            // every one in turn: from the lowest up the neck
            ks.sort_by_key(|k| positions[*k].iter().map(|s| s.1).min().unwrap_or(0));
            for k in ks {
                let (pool, look) = pool_of(&positions[k]);
                let (va, vb) = (tp_core::in_pool(a, &pool, false), tp_core::in_pool(b, &pool, true));
                let seg = tp_core::exercise(self.tp_ex, &va, &vb, &pcs, LO, Some(&pool));
                owner.extend(std::iter::repeat_n(k, seg.len()));
                line.extend(seg.into_iter().map(|(m, _)| (m, look.get(&m).copied())));
            }
        } else {
            let (va, vb) = (self.tp_voicings(a, false, &[]), self.tp_voicings(b, true, &[]));
            line = tp_core::exercise(self.tp_ex, &va, &vb, &pcs, LO, None);
        }
        if line.is_empty() {
            let why = if set { "THESE TWO DON'T FIT ON THESE STRINGS. TRY ANOTHER SET." } else { "THIS DOESN'T FIT IN THIS POSITION. TRY ANOTHER." };
            crate::views::dim_line(ui, why, 1.0, pal().ink2);
            return;
        }
        let notes: Vec<i32> = line.iter().map(|n| n.0).collect();
        let tab: Vec<Option<Spot>> =
            if self.tp_where < 2 { line.iter().map(|n| n.1).collect() } else { lines::finger_line(&notes, &theory::STANDARD) };
        let playing = self.seq_now("line");
        let lit = playing.and_then(|i| tab.get(i).copied().flatten());
        // the position lit: the one picked, or the one sounding (every one in turn; all of them till it plays)
        let window: Option<Vec<Spot>> = if pick < positions.len() {
            Some(positions[pick].clone())
        } else {
            playing.and_then(|i| owner.get(i)).map(|k| positions[*k].clone())
        };
        let on = self.tp_lit_at(window);
        self.tp_neck(ui, a, b, root, &chord_abs, lit, &*on);
        let keys: Vec<i32> = match self.seq_now("line").and_then(|i| notes.get(i)) {
            Some(m) => vec![*m],
            None => pcs.iter().map(|p| 60 + (p - root).rem_euclid(12) + root.rem_euclid(12)).collect(),
        };
        look_piano(ui, "tp_piano", &keys, Some(root));

        // played over the chord
        ui.add_space(6.0);
        let voiced: Vec<i32> = chord.iter().take(4).map(|x| 48 + root + x).collect();
        self.ln_backing = Some((self.ln_over, voiced));
        let key = format!(
            "tp:{}:{}:{}:{}:{}:{}:{}:{}",
            root,
            suffix,
            triad_name(a),
            triad_name(b),
            self.tp_ex,
            self.tp_where,
            self.tp_strings,
            pick
        );
        self.line_player(ui, acts, &notes, &key);
        let lit_i = self.seq_now("line");
        crate::lines_ui::line_score(ui, acts, &notes, self.ln_sub as usize, lines::key_sharps(root), lit_i, Some(tab));
    }

    /// The neck: the two triads in their colours, each note named over the chord; the chord's other notes ringed;
    /// outside the position or the string set (`on`), dimmed.
    #[allow(clippy::too_many_arguments)]
    fn tp_neck(&self, ui: &mut egui::Ui, a: Triad, b: Triad, root: i32, chord_abs: &[i32], lit: Option<Spot>, on: &dyn Fn(Spot) -> bool) {
        let mut dots: Vec<NeckDot> = Vec::new();
        for s in 0..6 {
            for f in 0..=TOP {
                let pc = (theory::STANDARD[s] + f as i32).rem_euclid(12);
                let text = crate::fretboard::degree_in(pc, root, chord_abs).0.to_string();
                let col = if a.pcs().contains(&pc) {
                    COL_A
                } else if b.pcs().contains(&pc) {
                    COL_B
                } else {
                    if chord_abs.contains(&pc) {
                        dots.push(NeckDot { spot: (s, f), text, col: pal().dim, strength: 0.6, ring: true, root: false });
                    }
                    continue;
                };
                let strength = if on((s, f)) { 1.0 } else { 0.22 };
                dots.push(NeckDot { spot: (s, f), text, col, strength, ring: false, root: pc == root.rem_euclid(12) });
            }
        }
        neck_view(ui, &dots, lit);
        crate::views::dim_line(ui, &format!("BLUE: {}     ORANGE: {}", triad_name(a), triad_name(b)), 1.0, pal().ink2);
    }

    /// The changes to run through: the title, each chord in turn with its beats, the chart the band plays (its
    /// text and its bars in play order), and the key (none for the open tune). The open tune's, or a set
    /// progression in the key picked.
    #[allow(clippy::type_complexity)]
    fn tp_progression(&mut self, ui: &mut egui::Ui) -> (String, Vec<(String, f32)>, String, Vec<usize>, Option<i32>) {
        let tune: Option<(String, String)> = self.chart_text().map(|text| {
            let name = self.chart_tune().map(|i| self.store.tunes[i].name.clone()).unwrap_or_else(|| "THIS SONG".to_string());
            (name, text)
        });
        // tp_prog: 0 the open tune, then the set ones
        let mut items: Vec<String> = Vec::new();
        if let Some((name, _)) = &tune {
            items.push(format!("THE OPEN TUNE: {}", name.to_uppercase()));
        }
        items.extend(PROGS.iter().map(|p| p.0.to_string()));
        let off = tune.is_none() as usize;
        let shown = (self.tp_prog as usize).max(off) - off;
        let shown = shown.min(items.len() - 1);
        let labels: Vec<&str> = items.iter().map(String::as_str).collect();
        if let Some(i) = crate::choice_line(ui, "tp_prog", "CHANGES", &labels, shown, 300.0) {
            self.tp_prog = (i + off) as u8;
        }
        let prog = (self.tp_prog as usize).max(off);
        if prog == 0 {
            if let Some((name, text)) = tune {
                let chart = crate::chart::parse_friendly(&text);
                let order = chart.play_order();
                let mut chords: Vec<(String, f32)> = Vec::new();
                let mut last: Vec<String> = Vec::new();
                for b in &order {
                    let bar = &chart.bars[*b];
                    let beats = if bar.len > 0.0 { bar.len } else { chart.beats.max(1) as f32 };
                    // (a bar with no chords of its own: the last ones go on)
                    if !bar.chords.is_empty() {
                        last = bar.chords.clone();
                    }
                    let n = last.len().max(1) as f32;
                    if last.is_empty() {
                        chords.push(("N.C.".to_string(), beats));
                    }
                    for c in &last {
                        chords.push((c.clone(), beats / n));
                    }
                }
                return (name, chords, text, order, None);
            }
        }
        let p = PROGS[(prog - 1).min(PROGS.len() - 1)];
        let sharps = lines::key_sharps(self.tp_key);
        if let Some(pc) = Self::note_row(ui, "KEY", self.tp_key, sharps) {
            self.tp_key = pc;
        }
        let key = self.tp_key;
        let name = |r: i32, s: &str| format!("{}{}", theory::note_name(key + r, sharps), s);
        let name = &name;
        let chords: Vec<(String, f32)> =
            p.1.iter().flat_map(|bar| bar.iter().map(move |(r, s)| (name(*r, s), 4.0 / bar.len() as f32))).collect();
        let text = format!(
            "T44 {}|",
            p.1.iter().map(|bar| format!("| {} ", bar.iter().map(|(r, s)| name(*r, s)).collect::<Vec<_>>().join(" "))).collect::<String>()
        );
        let order: Vec<usize> = (0..p.1.len()).collect();
        (p.0.to_string(), chords, text, order, Some(key))
    }

    /// Through the changes: a pair for each chord (the best that fits it), one line going on from chord to chord,
    /// played with the band.
    fn tp_changes(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let (title, chords, text, order, key) = self.tp_progression(ui);
        if chords.is_empty() {
            crate::views::dim_line(ui, "THESE CHANGES HAVE NO CHORDS.", 1.0, pal().ink2);
            return;
        }
        // the position the whole line stays in, counted from the key (the open tune's: its last chord's root)
        let home = key.or_else(|| chords.iter().rev().find_map(|(c, _)| theory::chord_notes(c)).map(|n| n.root)).unwrap_or(0);
        let (positions, pick) = if self.tp_where == 0 { self.tp_positions(ui, home, false) } else { (Vec::new(), 0) };
        let (pool, look) = match positions.get(pick) {
            Some(p) => pool_of(p),
            None => (Vec::new(), HashMap::new()),
        };
        // each chord: its root and notes, and its pair (worked out once a chord name)
        let mut memo: HashMap<String, Option<(i32, Vec<i32>, Triad, Triad)>> = HashMap::new();
        let mut info: Vec<Option<(i32, Vec<i32>, Triad, Triad)>> = Vec::new();
        for (name, _) in &chords {
            let got = memo
                .entry(name.clone())
                .or_insert_with(|| {
                    let n = theory::chord_notes(name)?;
                    let rel = chord_rel(name);
                    let (a, b) = tp_core::best_pair(&rel);
                    Some((n.root, rel, a.moved(n.root), b.moved(n.root)))
                })
                .clone();
            info.push(got);
        }
        let sub = self.ln_sub.max(1) as f32;
        let parts: Vec<(Vec<Voicing>, Vec<Voicing>, usize)> = chords
            .iter()
            .zip(&info)
            .map(|((_, beats), c)| {
                let len = (beats * sub).round().max(1.0) as usize;
                match c {
                    Some((_, _, a, b)) => (self.tp_voicings(*a, false, &pool), self.tp_voicings(*b, true, &pool), len),
                    None => (Vec::new(), Vec::new(), len),
                }
            })
            .collect();
        let line = tp_core::through(&parts);
        let notes: Vec<i32> = line.iter().map(|n| n.0).collect();
        let tab: Vec<Option<Spot>> = match self.tp_where {
            0 => notes.iter().map(|m| look.get(m).copied()).collect(),
            1 => line.iter().map(|n| n.1).collect(),
            _ => lines::finger_line(&notes, &theory::STANDARD),
        };

        // the pairs, each chord once
        section_header(ui, &format!("PAIRS THROUGH {}", title.to_uppercase()));
        let mut seen: Vec<&str> = Vec::new();
        let mut list: Vec<String> = Vec::new();
        for ((name, _), c) in chords.iter().zip(&info) {
            if seen.contains(&name.as_str()) {
                continue;
            }
            seen.push(name);
            if let Some((_, _, a, b)) = c {
                // (one chord's pair never broken over two lines)
                list.push(format!("{}: {} + {}", name, triad_name(*a), triad_name(*b)).replace(' ', "\u{00A0}"));
            }
        }
        para(ui, &list.join("     "), pal().ink);
        crate::views::dim_line(ui, "EACH CHORD'S BEST PAIR. THE LINE RUNS ON FROM CHORD TO CHORD.", 1.0, pal().ink2);

        // the neck: the pair of the chord sounding (the first, before it plays)
        let i = self.seq_now("line").unwrap_or(0);
        let mut at = 0;
        let mut now = 0;
        for (k, p) in parts.iter().enumerate() {
            if i < at + p.2 {
                now = k;
                break;
            }
            at += p.2;
        }
        let lit = self.seq_now("line").and_then(|i| tab.get(i).copied().flatten());
        let on = self.tp_lit_at(positions.get(pick).cloned());
        match &info[now] {
            Some((root, rel, a, b)) => {
                let chord_abs: Vec<i32> = rel.iter().map(|x| (root + x).rem_euclid(12)).collect();
                crate::views::dim_line(ui, &format!("NOW: {}  ({} + {})", chords[now].0, triad_name(*a), triad_name(*b)), 1.0, pal().ink);
                self.tp_neck(ui, *a, *b, *root, &chord_abs, lit, &*on);
            }
            None => crate::views::dim_line(ui, &format!("NOW: {}", chords[now].0), 1.0, pal().ink),
        }

        // the band on the changes
        ui.add_space(6.0);
        let mut voiced: Vec<(Vec<i32>, f32)> = Vec::new();
        for ((_, beats), c) in chords.iter().zip(&info) {
            let v = match c {
                Some((root, rel, ..)) => rel.iter().take(4).map(|x| 48 + root + x).collect(),
                None => voiced.last().map(|l| l.0.clone()).unwrap_or_else(|| vec![48, 52, 55]),
            };
            voiced.push((v, *beats));
        }
        self.ln_backing = Some((self.ln_over, voiced[0].0.clone()));
        self.ln_prog = Some((text, order, voiced));
        let key = format!("tpc:{}:{}:{}:{}:{}", title, self.tp_key, self.tp_where, self.tp_strings, pick);
        self.line_player(ui, acts, &notes, &key);
        let lit_i = self.seq_now("line");
        let sharps = info.iter().flatten().next().is_some_and(|c| lines::key_sharps(c.0));
        crate::lines_ui::line_score(ui, acts, &notes, self.ln_sub as usize, sharps, lit_i, Some(tab));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_set_progression_has_a_pair_for_each_chord() {
        for (name, bars) in PROGS {
            for bar in bars {
                for (r, s) in bar.iter() {
                    let chord = format!("{}{}", theory::note_name(5 + r, false), s);
                    assert!(theory::chord_notes(&chord).is_some(), "{name}: {chord}");
                    assert!(!tp_core::pairs_for(&chord_rel(&chord)).is_empty(), "{name}: {chord}");
                }
            }
        }
    }
}
