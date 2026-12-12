//! EAR > EAR AND VOICE's drawings: the keyboard, the grand staff, the tab, the big tuner with its two ladders, the
//! pitch trace, the score ring, the answer pad's buttons, the level meter and the stat tiles.

use super::*;
use crate::esp_core::Spelt;
use eframe::egui::{Align, Color32, Pos2, Rect, Sense, Stroke, Vec2};

/// The root's colour and every other note's, in every view.
pub(crate) fn root_col() -> Color32 {
    Color32::from_rgb(139, 108, 255)
}
pub(crate) fn note_col() -> Color32 {
    Color32::from_rgb(91, 140, 255)
}
pub(crate) fn good() -> Color32 {
    Color32::from_rgb(56, 196, 90)
}
pub(crate) fn bad() -> Color32 {
    Color32::from_rgb(235, 84, 72)
}

/// Red to green as a share goes from none to all.
pub(crate) fn share_col(pct: f32) -> Color32 {
    let h = (2.0 + pct.clamp(0.0, 100.0) * 1.4) / 360.0;
    let c: Color32 = egui::ecolor::Hsva::new(h, 0.7, 0.85, 1.0).into();
    c
}

fn soft() -> Color32 {
    pal().display.lerp_to_gamma(pal().panel_lt, 0.4)
}

/// A rank's colour by tier: Learning, Bronze, Silver, Gold, Master.
pub(crate) fn tier_col(t: i32) -> Color32 {
    match t {
        4 => Color32::from_rgb(106, 79, 192),
        3 => Color32::from_rgb(210, 161, 42),
        2 => Color32::from_rgb(154, 164, 177),
        1 => Color32::from_rgb(184, 115, 58),
        _ => Color32::from_rgb(141, 143, 148),
    }
}

/// A rank's medal, centred on `c`, `r` across half: a coin in its tier's colour (Master: a star on it), a ring while
/// it's learning or under ten answers (-1), a dashed ring when it's not been tried (None).
pub(crate) fn medal(p: &egui::Painter, c: Pos2, r: f32, tier: Option<i32>) {
    match tier {
        None => {
            let pts: Vec<Pos2> = (0..=36).map(|k| c + Vec2::angled(k as f32 / 36.0 * std::f32::consts::TAU) * (r - 1.0)).collect();
            for k in (0..36).step_by(2) {
                p.line_segment([pts[k], pts[k + 1]], Stroke::new(1.3_f32, pal().dim));
            }
        }
        Some(t) if t < 1 => {
            p.circle_stroke(c, r - 1.0, Stroke::new(1.6_f32, pal().ink2));
        }
        Some(t) => {
            p.circle_filled(c, r, tier_col(t));
            if t >= 4 {
                crate::views::star(p, c, r * 0.62, true, Color32::WHITE);
            } else {
                p.circle_stroke(c, r * 0.55, Stroke::new(1.2_f32, Color32::from_white_alpha(140)));
            }
        }
    }
}

// ------------------------------------------------------------------ keyboard

/// A piano keyboard from `lo` to `hi` (widened to whole octaves, C to B), the marked keys filled.
pub(crate) fn keyboard(ui: &mut egui::Ui, lo: i32, hi: i32, marks: &[(i32, Color32)]) {
    let lo = lo - lo.rem_euclid(12);
    let hi = hi + (11 - hi.rem_euclid(12));
    let whites: Vec<i32> = (lo..=hi).filter(|m| ![1, 3, 6, 8, 10].contains(&m.rem_euclid(12))).collect();
    let ww = 22.0_f32;
    let w = (whites.len() as f32 * ww).max(300.0).min(ui.available_width());
    let ww = w / whites.len().max(1) as f32;
    let h = 74.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h + 2.0), Sense::hover());
    let p = ui.painter();
    let mark = |m: i32| marks.iter().find(|(x, _)| *x == m).map(|(_, c)| *c);
    for (k, m) in whites.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.min.x + k as f32 * ww, rect.min.y), Vec2::new(ww - 1.0, h));
        p.rect_filled(r, 3.0, mark(*m).unwrap_or(Color32::from_rgb(201, 204, 224)));
        if m.rem_euclid(12) == 0 {
            ptext(p, Pos2::new(r.center().x, r.max.y - 8.0), Align::Center, &format!("C{}", m.div_euclid(12) - 1), 1.0, Color32::from_gray(60));
        }
    }
    for (k, m) in whites.iter().enumerate() {
        let b = m + 1;
        if b <= hi && [1, 3, 6, 8, 10].contains(&b.rem_euclid(12)) {
            let x = rect.min.x + k as f32 * ww + ww * 0.66;
            let r = Rect::from_min_size(Pos2::new(x, rect.min.y), Vec2::new(ww * 0.68, h * 0.6));
            p.rect_filled(r, 2.0, mark(b).unwrap_or(Color32::from_rgb(5, 6, 12)));
        }
    }
}

// ------------------------------------------------------------------ the staff

/// A note to write: how it's spelled, its pitch, and its colour.
#[derive(Clone)]
pub(crate) struct StaffNote {
    pub sp: Spelt,
    pub m: i32,
    pub col: Color32,
}

/// A bass clef in dots.
const BASS_CLEF: [&str; 9] = [".###....", "#...#..#", "#....#..", ".....#.#", "....#...", "...#....", "..#.....", ".#......", "#......."];

/// The grand staff (treble over bass, middle C between): a column of notes for each chord or note, a label under
/// each column. The staff grows to fit notes far above or below it.
pub(crate) fn grand_staff(ui: &mut egui::Ui, cols: &[Vec<StaffNote>], labels: &[String], col_w: f32, empty: &str) {
    let sp = 10.0_f32;
    let pos_of = |n: &StaffNote| if n.m >= 60 { n.sp.dia - 30 } else { n.sp.dia - 18 };
    let hi_pos = cols.iter().flatten().filter(|n| n.m >= 60).map(pos_of).max().unwrap_or(10).max(10);
    let lo_pos = cols.iter().flatten().filter(|n| n.m < 60).map(pos_of).min().unwrap_or(0).min(0);
    let tb = 30.0 + (hi_pos - 8).max(0) as f32 * 5.0 + 40.0;
    let bb = tb + 80.0;
    let h = bb + 22.0 + (-lo_pos).max(0) as f32 * 5.0 + if labels.is_empty() { 0.0 } else { 18.0 };
    let x0 = 74.0_f32;
    let w = (x0 + cols.len().max(1) as f32 * col_w + 18.0).max(220.0).min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, soft());
    let line = Stroke::new(1.0_f32, pal().ink2);
    for base in [tb, bb] {
        for k in 0..5 {
            let y = rect.min.y + base - k as f32 * sp;
            p.line_segment([Pos2::new(rect.min.x + 8.0, y), Pos2::new(rect.max.x - 8.0, y)], line);
        }
    }
    let top = rect.min.y + tb - 4.0 * sp;
    for x in [rect.min.x + 8.0, rect.max.x - 8.0] {
        p.line_segment([Pos2::new(x, top), Pos2::new(x, rect.min.y + bb)], line);
    }
    crate::icons::pixmap(p, Pos2::new(rect.min.x + 16.0, top - 12.0), 3.4, &crate::staff::CLEF, pal().ink);
    crate::icons::pixmap(p, Pos2::new(rect.min.x + 16.0, rect.min.y + bb - 4.0 * sp + 1.0), 3.2, &BASS_CLEF, pal().ink);
    if cols.iter().all(|c| c.is_empty()) {
        if !empty.is_empty() {
            crate::views::dim_line(ui, empty, 1.0, pal().dim);
        }
        return;
    }
    for (c, col) in cols.iter().enumerate() {
        let cx = rect.min.x + x0 + c as f32 * col_w + col_w / 2.0;
        let mut ns = col.clone();
        ns.sort_by_key(|n| (if n.m >= 60 { 1 } else { 0 }, pos_of(n)));
        let mut last: Option<(bool, i32, bool)> = None;
        let mut accs = 0;
        for n in &ns {
            let treble = n.m >= 60;
            let pos = pos_of(n);
            let base = if treble { tb } else { bb };
            let y = rect.min.y + base - pos as f32 * 5.0;
            // a step above the note under it: nudged right
            let beside = last.is_some_and(|(t, lp, b)| t == treble && pos - lp == 1 && !b);
            last = Some((treble, pos, beside));
            let hx = cx + if beside { 13.0 } else { 0.0 };
            let mut lp = -2;
            while lp >= pos {
                let ly = rect.min.y + base - lp as f32 * 5.0;
                p.line_segment([Pos2::new(hx - 11.0, ly), Pos2::new(hx + 11.0, ly)], line);
                lp -= 2;
            }
            let mut lp = 10;
            while lp <= pos {
                let ly = rect.min.y + base - lp as f32 * 5.0;
                p.line_segment([Pos2::new(hx - 11.0, ly), Pos2::new(hx + 11.0, ly)], line);
                lp += 2;
            }
            head(p, Pos2::new(hx, y), n.col);
            if n.sp.acc != 0 {
                let ax = cx - 20.0 - if ns.len() > 1 && accs % 2 == 1 { 9.0 } else { 0.0 };
                accs += 1;
                let sign = n.sp.acc.signum();
                for k in 0..n.sp.acc.abs() {
                    crate::staff::accidental(p, Pos2::new(ax - k as f32 * 7.0, y), sign, 6.0, n.col);
                }
            }
        }
        if let Some(l) = labels.get(c) {
            crate::font::keep_caps(|| crate::font::ptext_fit(p, Pos2::new(cx, rect.max.y - 10.0), Align::Center, l, 1.3, col_w * if cols.len() == 1 { 3.0 } else { 0.98 }, pal().ink2));
        }
    }
}

/// A note head: a tilted oval.
fn head(p: &egui::Painter, c: Pos2, col: Color32) {
    let (rx, ry) = (6.4_f32, 4.6_f32);
    let a = -20.0_f32.to_radians();
    let pts: Vec<Pos2> = (0..20)
        .map(|k| {
            let t = k as f32 / 20.0 * std::f32::consts::TAU;
            let (x, y) = (rx * t.cos(), ry * t.sin());
            Pos2::new(c.x + x * a.cos() - y * a.sin(), c.y + x * a.sin() + y * a.cos())
        })
        .collect();
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

// ------------------------------------------------------------------ tab

/// The notes as guitar tab: every column's notes on strings of their own in one hand's reach (the same window for
/// all), or failing that each column's lowest frets. Notes under the low E go up an octave (`low` says so).
pub(crate) fn tab(ui: &mut egui::Ui, cols: &[Vec<(i32, Color32)>], col_w: f32, foot: &str) {
    let high_first = [64, 59, 55, 50, 45, 40];
    let mut low = false;
    let cols: Vec<Vec<(i32, Color32)>> = cols
        .iter()
        .map(|c| {
            c.iter()
                .map(|(m, col)| {
                    let mut m = *m;
                    if m < 40 {
                        low = true;
                    }
                    while m < 40 {
                        m += 12;
                    }
                    (m, *col)
                })
                .collect()
        })
        .collect();
    // fit every column into frets base..base+4 (open strings too)
    let fit = |base: i32| -> Option<Vec<Vec<(usize, i32, Color32)>>> {
        let mut out = Vec::new();
        for c in &cols {
            let mut ns = c.clone();
            ns.sort_by_key(|n| std::cmp::Reverse(n.0));
            let mut used = [false; 6];
            let mut placed = Vec::new();
            for (m, col) in ns {
                let mut pick: Option<(usize, i32)> = None;
                for s in 0..6 {
                    if used[s] {
                        continue;
                    }
                    let f = m - high_first[s];
                    if (0..=22).contains(&f) && (f == 0 || (base..=base + 4).contains(&f)) {
                        match pick {
                            None => pick = Some((s, f)),
                            Some((_, 0)) if f > 0 => pick = Some((s, f)),
                            _ => {}
                        }
                        if f > 0 {
                            break;
                        }
                    }
                }
                let (s, f) = pick?;
                used[s] = true;
                placed.push((s, f, col));
            }
            out.push(placed);
        }
        Some(out)
    };
    let placed = (1..=18).find_map(fit).unwrap_or_else(|| {
        cols.iter()
            .map(|c| {
                let mut ns = c.clone();
                ns.sort_by_key(|n| std::cmp::Reverse(n.0));
                let mut used = [false; 6];
                ns.iter()
                    .filter_map(|(m, col)| {
                        let best = (0..6).filter(|s| !used[*s] && (0..=22).contains(&(m - high_first[*s]))).min_by_key(|s| m - high_first[*s])?;
                        used[best] = true;
                        Some((best, m - high_first[best], *col))
                    })
                    .collect()
            })
            .collect()
    });
    let sy = 13.0_f32;
    let w = (40.0 + cols.len().max(1) as f32 * col_w + 20.0).max(260.0).min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 22.0 + 5.0 * sy + 34.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, soft());
    let top = rect.min.y + 18.0;
    for s in 0..6 {
        let y = top + s as f32 * sy;
        p.line_segment([Pos2::new(rect.min.x + 10.0, y), Pos2::new(rect.max.x - 10.0, y)], Stroke::new(1.0_f32, pal().ink2));
    }
    for (k, ch) in ["T", "A", "B"].iter().enumerate() {
        ptext(p, Pos2::new(rect.min.x + 18.0, top + sy * (1.5 + k as f32)), Align::Center, ch, 1.5, pal().ink2);
    }
    for (c, col) in placed.iter().enumerate() {
        let x = rect.min.x + 44.0 + c as f32 * col_w + col_w / 2.0;
        for (s, f, color) in col {
            let y = top + *s as f32 * sy;
            let t = f.to_string();
            let tw = crate::text_w(&t, 1.8) + 6.0;
            p.rect_filled(Rect::from_center_size(Pos2::new(x, y), Vec2::new(tw, sy - 1.0)), 2.0, soft());
            ptext(p, Pos2::new(x, y), Align::Center, &t, 1.8, *color);
        }
    }
    let foot = if low { "notes below low E are shown an octave up" } else { foot };
    if !foot.is_empty() {
        ptext(p, Pos2::new(rect.min.x + 12.0, rect.max.y - 9.0), Align::Min, foot, 1.3, pal().dim);
    }
}

/// A guitar grip as a chord box (low E on the left), each note named by `label` (its pitch in).
pub(crate) fn chord_box(ui: &mut egui::Ui, frets: &[i32; 6], label: &dyn Fn(i32) -> (String, Color32)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 190.0), Sense::hover());
    let shape: [Option<u8>; 6] = std::array::from_fn(|s| if frets[s] < 0 { None } else { Some(frets[s] as u8) });
    crate::fretboard::chord_box_coloured(ui.painter(), rect, &shape, label);
}

// ------------------------------------------------------------------ the tuner

/// What the big tuner shows: how far off you are (half steps, None for nothing heard), the note you're singing, how
/// wide the in-tune zone is (half steps across), how full the hold bar is, whether "go higher" counts half steps.
pub(crate) struct TunerIn<'a> {
    pub diff: Option<f32>,
    pub sung: &'a str,
    pub tol: f32,
    pub hold: Option<f32>,
    pub exact: bool,
    /// the pitch heard (MIDI), the note sung for, every octave of it counts, the fine ladder's zone (cents)
    pub m: Option<f32>,
    pub target: i32,
    pub any: bool,
    pub fine_tol: f32,
}

/// The big tuner: on the left the note you're singing, a pill saying which way to go, the meter (a needle over a
/// half step either side, the green zone in the middle) and the hold bar; on the right the fine ladder (cents from
/// the nearest note) and the note ladder (seven half steps either way, the target row green).
pub(crate) fn tuner(ui: &mut egui::Ui, t: &TunerIn, centre: &mut i32) {
    let w = ui.available_width().min(620.0);
    let h = 255.0_f32;
    // (narrow: the ladders go under the meter instead of beside it)
    let narrow = w < 470.0;
    let top_h = 200.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, if narrow { top_h + h + 8.0 } else { h }), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, soft());
    let (left, lad) = if narrow {
        (
            Rect::from_min_max(rect.min + Vec2::new(14.0, 12.0), Pos2::new(rect.max.x - 14.0, rect.min.y + top_h - 4.0)),
            Rect::from_min_size(Pos2::new((rect.center().x - 87.0).max(rect.min.x), rect.min.y + top_h), Vec2::new(174.0, h)),
        )
    } else {
        (
            Rect::from_min_max(rect.min + Vec2::new(14.0, 12.0), Pos2::new(rect.max.x - 190.0, rect.max.y - 12.0)),
            Rect::from_min_size(Pos2::new(rect.max.x - 182.0, rect.min.y), Vec2::new(174.0, h)),
        )
    };
    ptext(p, Pos2::new(left.min.x, left.min.y + 6.0), Align::Min, "You're singing", 1.4, pal().ink2);
    ptext(p, Pos2::new(left.min.x, left.min.y + 42.0), Align::Min, t.sung, 5.0, pal().ink);
    // the pill
    let ok = t.diff.is_some_and(|d| d.abs() <= t.tol / 2.0);
    let (pill, pcol) = match t.diff {
        None => ("Sing when ready".to_string(), pal().ink2),
        Some(_) if ok => ("In tune, hold it".to_string(), good()),
        Some(d) if d.abs() > 1.0 => {
            let n = d.abs().round() as i32;
            let more = if t.exact && n >= 2 { format!(" ({} half steps)", n) } else { String::new() };
            (format!("{} Go {}{}", if d < 0.0 { "\u{2191}" } else { "\u{2193}" }, if d < 0.0 { "higher" } else { "lower" }, more), bad())
        }
        Some(d) => {
            let c = (d * 100.0).round() as i32;
            (
                format!("{} A little {} ({:+} cents)", if d < 0.0 { "\u{2191}" } else { "\u{2193}" }, if d < 0.0 { "higher" } else { "lower" }, c),
                note_col(),
            )
        }
    };
    let py = left.min.y + 84.0;
    let pw = (crate::text_w(&pill, 1.6) + 20.0).min(left.width());
    let pr = Rect::from_min_size(Pos2::new(left.min.x, py - 11.0), Vec2::new(pw, 22.0));
    p.rect_filled(pr, 11.0, pcol.gamma_multiply(0.22));
    crate::font::ptext_fit(p, pr.center(), Align::Center, &pill, 1.6, pw - 12.0, pcol);
    // the meter: a half step either side
    let mr = Rect::from_min_size(Pos2::new(left.min.x, py + 26.0), Vec2::new(left.width(), 16.0));
    p.rect_filled(mr, 8.0, pal().display);
    let zone = (t.tol * 50.0).min(100.0) / 100.0 * mr.width();
    p.rect_filled(Rect::from_center_size(mr.center(), Vec2::new(zone, mr.height())), 8.0, good().gamma_multiply(0.35));
    for k in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let x = mr.min.x + mr.width() * k;
        p.line_segment([Pos2::new(x, mr.max.y + 2.0), Pos2::new(x, mr.max.y + 6.0)], Stroke::new(1.0_f32, if k == 0.5 { good() } else { pal().ink2 }));
    }
    if let Some(d) = t.diff {
        let x = mr.min.x + (0.5 + d.clamp(-1.0, 1.0) * 0.5) * mr.width();
        p.rect_filled(Rect::from_center_size(Pos2::new(x, mr.center().y), Vec2::new(5.0, mr.height() + 8.0)), 2.0, if ok { good() } else { pal().ink });
        // way off: the arrow at the end blinks
        let blink = (ui.input(|i| i.time) * 2.0 / 0.7) as i64 % 2 == 0;
        if blink && d.abs() > 1.0 {
            let (x, s) = if d < 0.0 { (mr.min.x - 10.0, "<") } else { (mr.max.x + 10.0, ">") };
            ptext(p, Pos2::new(x, mr.center().y), Align::Center, s, 2.0, bad());
        }
    }
    ptext(p, Pos2::new(mr.min.x, mr.max.y + 16.0), Align::Min, "too low", 1.2, pal().dim);
    ptext(p, Pos2::new(mr.center().x, mr.max.y + 16.0), Align::Center, "in tune", 1.2, pal().dim);
    ptext(p, Pos2::new(mr.max.x, mr.max.y + 16.0), Align::Max, "too high", 1.2, pal().dim);
    if let Some(hf) = t.hold {
        let hr = Rect::from_min_size(Pos2::new(left.min.x, mr.max.y + 34.0), Vec2::new(left.width(), 8.0));
        p.rect_filled(hr, 4.0, pal().display);
        p.rect_filled(Rect::from_min_size(hr.min, Vec2::new(hr.width() * hf.clamp(0.0, 1.0), hr.height())), 4.0, good());
        ptext(p, Pos2::new(hr.min.x, hr.max.y + 10.0), Align::Min, "hold", 1.2, pal().dim);
    }
    // the fine ladder: cents from the nearest note
    let fr = Rect::from_min_size(lad.min, Vec2::new(54.0, h));
    p.rect_filled(fr, 3.0, pal().display);
    let fz = t.fine_tol / 100.0 * fr.height();
    p.rect_filled(Rect::from_center_size(fr.center(), Vec2::new(fr.width(), fz * 2.0)), 0.0, good().gamma_multiply(0.3));
    for k in (-50..=50).step_by(10) {
        let y = fr.center().y - k as f32 / 100.0 * fr.height();
        p.line_segment([Pos2::new(fr.max.x - if k == 0 { 20.0 } else { 8.0 }, y), Pos2::new(fr.max.x, y)], Stroke::new(1.0_f32, pal().ink2));
        if k % 50 == 0 {
            ptext(p, Pos2::new(fr.min.x + 4.0, y), Align::Min, &format!("{:+}", k), 1.0, pal().dim);
        }
    }
    if let Some(m) = t.m {
        let c = ((m - m.round()) * 100.0).round();
        let y = fr.center().y - c / 100.0 * fr.height();
        p.circle_filled(Pos2::new(fr.center().x + 6.0, y), 6.0, if c.abs() <= t.fine_tol { good() } else { note_col() });
    }
    // the note ladder
    let nr = Rect::from_min_size(Pos2::new(lad.min.x + 62.0, lad.min.y), Vec2::new(112.0, h));
    if let Some(m) = t.m {
        if (m - *centre as f32).abs() > 3.5 {
            *centre = m.round() as i32;
        }
    }
    let row = h / 15.0;
    for k in 0..15 {
        let n = *centre + 7 - k;
        let r = Rect::from_min_size(Pos2::new(nr.min.x, nr.min.y + k as f32 * row), Vec2::new(nr.width(), row));
        let target = if t.any { (n - t.target).rem_euclid(12) == 0 } else { n == t.target };
        let fill = if target {
            good().gamma_multiply(0.35)
        } else if [1, 3, 6, 8, 10].contains(&n.rem_euclid(12)) {
            pal().display
        } else {
            pal().display.lerp_to_gamma(pal().panel_lt, 0.25)
        };
        p.rect_filled(r.shrink2(Vec2::new(0.0, 0.5)), 0.0, fill);
        ptext(p, Pos2::new(r.min.x + 6.0, r.center().y), Align::Min, &crate::esp_core::note_name(n), 1.1, if target { good() } else { pal().ink2 });
        if target {
            ptext(p, Pos2::new(r.max.x - 6.0, r.center().y), Align::Max, "sing", 1.1, good());
        }
    }
    if let Some(m) = t.m {
        let y = (nr.min.y + (7.0 - (m - *centre as f32)) * row + row / 2.0).clamp(nr.min.y, nr.max.y);
        let off = if t.any { ((m - t.target as f32) % 12.0 + 18.0) % 12.0 - 6.0 } else { m - t.target as f32 };
        let col = if off.abs() <= 0.5 { good() } else { root_col() };
        p.line_segment([Pos2::new(nr.min.x, y), Pos2::new(nr.max.x, y)], Stroke::new(2.5_f32, col));
        let c = ((m - m.round()) * 100.0).round() as i32;
        let txt = format!("{} {:+}", crate::esp_core::note_name(m.round() as i32), c);
        let tw = crate::text_w(&txt, 1.1) + 8.0;
        let lr = Rect::from_min_size(Pos2::new(nr.max.x - tw, y - 16.0), Vec2::new(tw, 13.0));
        p.rect_filled(lr, 2.0, col);
        ptext(p, lr.center(), Align::Center, &txt, 1.1, Color32::WHITE);
    }
}

// ------------------------------------------------------------------ the trace

/// A point of the trace: when, how far off the target (half steps; None for nothing heard), in tune or not.
pub(crate) type TracePt = (f64, Option<f32>, bool);

/// The pitch trace: the last 8 seconds scrolling right to left, the target the middle line, a half step a line, the
/// in-tune band shaded; green where you were in tune.
pub(crate) fn trace(ui: &mut egui::Ui, pts: &[TracePt], tol: f32, centre_label: &str, now: f64) {
    let w = ui.available_width().min(620.0);
    let h = 170.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, soft());
    let pad = 50.0;
    let y = |d: f32| rect.center().y - d / 3.0 * (h / 2.0 - 10.0);
    let band = Rect::from_min_max(Pos2::new(rect.min.x + pad, y(tol)), Pos2::new(rect.max.x - 6.0, y(-tol)));
    p.rect_filled(band, 0.0, good().gamma_multiply(0.15));
    for k in -3..=3 {
        let yy = y(k as f32);
        let (wd, col) = if k == 0 { (2.0_f32, good()) } else { (1.0_f32, pal().groove) };
        p.line_segment([Pos2::new(rect.min.x + pad, yy), Pos2::new(rect.max.x - 6.0, yy)], Stroke::new(wd, col));
        if k != 0 {
            ptext(p, Pos2::new(rect.min.x + 10.0, yy), Align::Min, &format!("{:+}", k), 1.2, pal().dim);
        }
    }
    if !centre_label.is_empty() {
        crate::font::ptext_fit(p, Pos2::new(rect.min.x + 6.0, y(0.0)), Align::Min, centre_label, 1.2, pad - 8.0, good());
    }
    let x = |t: f64| rect.min.x + pad + (1.0 - ((now - t) / 8.0) as f32) * (w - pad - 6.0);
    let mut prev: Option<(Pos2, bool)> = None;
    for (t, d, ok) in pts {
        match d {
            Some(d) if now - t <= 8.0 => {
                let pt = Pos2::new(x(*t), y(d.clamp(-3.4, 3.4)));
                if let Some((q, _)) = prev {
                    p.line_segment([q, pt], Stroke::new(4.0_f32, if *ok { good() } else { note_col() }));
                }
                prev = Some((pt, *ok));
            }
            _ => prev = None,
        }
    }
    if let Some((q, ok)) = prev {
        p.circle_filled(q, 7.0, if ok { good() } else { root_col() });
    }
}

// ------------------------------------------------------------------ the score

/// The score ring: the share right of the last 20, its number in the middle counting up to it, and the 20 answers as
/// dots under it (newest last).
pub(crate) fn ring(ui: &mut egui::Ui, last20: &[u8], shown: f32, title: &str) {
    let w = ui.available_width().min(420.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 150.0), Sense::hover());
    let p = ui.painter();
    let c = Pos2::new(rect.min.x + 64.0, rect.min.y + 62.0);
    let r = 50.0;
    p.circle_stroke(c, r, Stroke::new(11.0_f32, pal().groove));
    if !last20.is_empty() {
        let col = share_col(shown);
        let n = (shown / 100.0 * 72.0).round() as usize;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + k as f32 / 72.0 * std::f32::consts::TAU;
                Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
            })
            .collect();
        if pts.len() > 1 {
            p.add(egui::Shape::line(pts, Stroke::new(11.0_f32, col)));
        }
    }
    ptext(p, c, Align::Center, &format!("{}%", shown.round() as i32), 3.2, pal().ink);
    let hits = last20.iter().filter(|x| **x == 1).count();
    let n = last20.len();
    let tx = rect.min.x + 134.0;
    // (cut to the room right of the ring)
    let room = (rect.max.x - tx - 4.0).max(40.0);
    crate::font::ptext_fit(p, Pos2::new(tx, rect.min.y + 24.0), Align::Min, title, 1.5, room, pal().ink2);
    let line = if n == 0 {
        "No answers yet".to_string()
    } else if n < 20 {
        format!("{} of {} correct ({} to go)", hits, n, 20 - n)
    } else {
        format!("{} of {} correct", hits, n)
    };
    crate::font::ptext_fit(p, Pos2::new(tx, rect.min.y + 48.0), Align::Min, &line, 1.8, room, pal().ink);
    // the dots
    for k in 0..20 {
        let x = tx + (k % 10) as f32 * 16.0 + 6.0;
        let y = rect.min.y + 78.0 + (k / 10) as f32 * 16.0;
        let col = match last20.get(k) {
            Some(1) => good(),
            Some(_) => bad(),
            None => pal().groove,
        };
        p.circle_filled(Pos2::new(x, y), 5.5, col);
    }
}

/// A row of stat tiles: a name over its value.
pub(crate) fn tiles(ui: &mut egui::Ui, items: &[(&str, String)]) {
    ui.horizontal_wrapped(|ui| {
        for (name, val) in items {
            let w = (crate::text_w(val, 2.6).max(crate::text_w(name, 1.3)) + 24.0).max(96.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 4.0, soft());
            ptext(p, Pos2::new(r.min.x + 10.0, r.min.y + 14.0), Align::Min, name, 1.3, pal().ink2);
            ptext(p, Pos2::new(r.min.x + 10.0, r.min.y + 36.0), Align::Min, val, 2.6, pal().ink);
        }
    });
}

/// The answer pad's button: a big name over a small one; picked, right, wrong, the answer missed, or dimmed.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PadState {
    Plain,
    Picked,
    Right,
    Wrong,
    Missed,
    Dim,
}

pub(crate) fn pad_btn(ui: &mut egui::Ui, big: &str, small: &str, st: PadState, w: f32, enabled: bool) -> egui::Response {
    let h = if small.is_empty() { 40.0 } else { 52.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hover = enabled && resp.hovered();
    let (fill, edge, ink) = match st {
        PadState::Plain => (if hover { pal().panel_hover } else { soft() }, pal().groove, pal().ink),
        PadState::Picked => (root_col().gamma_multiply(0.3), root_col(), pal().ink),
        PadState::Right => (good().gamma_multiply(0.3), good(), pal().ink),
        PadState::Wrong => (bad().gamma_multiply(0.3), bad(), pal().ink),
        PadState::Missed => (soft(), good(), pal().ink),
        PadState::Dim => (soft(), pal().groove, pal().dim),
    };
    p.rect_filled(r, 4.0, fill);
    if st == PadState::Missed {
        // dashed green: the answer you didn't pick
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for k in 0..4 {
            p.extend(egui::Shape::dashed_line(&[pts[k], pts[k + 1]], Stroke::new(2.0_f32, edge), 5.0, 4.0));
        }
    } else {
        p.rect_stroke(r, 4.0, Stroke::new(if st == PadState::Plain { 1.0_f32 } else { 2.0_f32 }, edge));
    }
    let big_y = if small.is_empty() { r.center().y } else { r.min.y + 18.0 };
    // (as written: "TT", "M3", "R 3 5")
    crate::font::keep_caps(|| {
        crate::font::ptext_fit(p, Pos2::new(r.center().x, big_y), Align::Center, big, 2.2, w - 10.0, ink);
        if !small.is_empty() {
            crate::font::ptext_fit(p, Pos2::new(r.center().x, r.min.y + 38.0), Align::Center, small, 1.2, w - 8.0, pal().ink2);
        }
    });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A family's colour on the answer keys: the root, 2nds, 3rds, 4th to 5th, 6ths, 7ths, the octave (and, for chords and
/// scales, their groups in the same order).
pub(crate) fn family_col(f: usize) -> Color32 {
    match f {
        0 => Color32::from_rgb(141, 143, 148),
        1 => Color32::from_rgb(47, 143, 138),
        2 => Color32::from_rgb(58, 118, 196),
        3 => Color32::from_rgb(123, 110, 224),
        4 => Color32::from_rgb(201, 152, 31),
        5 => Color32::from_rgb(196, 74, 122),
        _ => Color32::from_rgb(110, 120, 140),
    }
}

/// An interval's family (`family_col`): 2nds, 3rds, 4th to 5th, 6ths, 7ths, octaves; compound ones as their simple.
pub(crate) fn iv_family(i: i32) -> usize {
    let a = i.abs();
    if a == 0 {
        return 0;
    }
    if a % 12 == 0 {
        return 6;
    }
    match a % 12 {
        1 | 2 => 1,
        3 | 4 => 2,
        5..=7 => 3,
        8 | 9 => 4,
        _ => 5,
    }
}

/// A big answer key: a band of its family's colour along the top, its number key in the corner, a big name over a
/// small one; picked, right, wrong, the answer missed, or dimmed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pad_key(ui: &mut egui::Ui, big: &str, small: &str, st: PadState, size: Vec2, band: Color32, num: Option<usize>, enabled: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hover = enabled && resp.hovered();
    let (fill, edge, ink) = match st {
        PadState::Plain => (if hover { pal().panel_hover } else { soft() }, pal().groove, pal().ink),
        PadState::Picked => (root_col().gamma_multiply(0.3), root_col(), pal().ink),
        PadState::Right => (good().gamma_multiply(0.3), good(), pal().ink),
        PadState::Wrong => (bad().gamma_multiply(0.3), bad(), pal().ink),
        PadState::Missed => (soft(), good(), pal().ink),
        PadState::Dim => (soft(), pal().groove, pal().dim),
    };
    p.rect_filled(r, 4.0, fill);
    // the family's band
    let band_r = Rect::from_min_size(r.min, Vec2::new(r.width(), 6.0));
    p.rect_filled(band_r, egui::Rounding { nw: 4.0, ne: 4.0, sw: 0.0, se: 0.0 }, if st == PadState::Dim { band.gamma_multiply(0.4) } else { band });
    if st == PadState::Missed {
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        for k in 0..4 {
            p.extend(egui::Shape::dashed_line(&[pts[k], pts[k + 1]], Stroke::new(2.0_f32, edge), 5.0, 4.0));
        }
    } else {
        p.rect_stroke(r, 4.0, Stroke::new(if st == PadState::Plain { 1.0_f32 } else { 2.0_f32 }, edge));
    }
    if let Some(n) = num {
        crate::font::keep_caps(|| ptext(p, Pos2::new(r.min.x + 7.0, r.min.y + 15.0), Align::Min, &n.to_string(), 1.0, pal().dim));
    }
    let big_px = if big.chars().count() <= 4 { 3.2 } else { 2.4 };
    let big_y = if small.is_empty() { r.center().y + 3.0 } else { r.center().y - 2.0 };
    crate::font::keep_caps(|| {
        crate::font::ptext_fit(p, Pos2::new(r.center().x, big_y), Align::Center, big, big_px, r.width() - 12.0, ink);
        if !small.is_empty() {
            // (a narrow key says it shorter before it cuts it: "perf. 4th", "root")
            let room = r.width() - 8.0;
            let short;
            let small = if crate::font::text_w(small, 1.2) > room {
                short = small.split(" (").next().unwrap_or(small).replace("perfect ", "perf. ").replace("augmented ", "aug. ").replace("diminished ", "dim. ");
                short.as_str()
            } else {
                small
            };
            crate::font::ptext_fit(p, Pos2::new(r.center().x, r.max.y - 12.0), Align::Center, small, 1.2, room, pal().ink2);
        }
    });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// A big chip of an answer: green for right, red (struck through) for a wrong pick.
pub(crate) fn answer_chip(ui: &mut egui::Ui, text: &str, right: bool) {
    let px = 2.4;
    let w = crate::font::text_w(text, px) + 22.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let p = ui.painter();
    let c = if right { good() } else { bad() };
    p.rect_filled(r, 4.0, c.gamma_multiply(0.22));
    p.rect_stroke(r, 4.0, Stroke::new(1.5_f32, c));
    crate::font::keep_caps(|| ptext(p, r.center(), Align::Center, text, px, pal().ink));
    if !right {
        p.hline(r.min.x + 8.0..=r.max.x - 8.0, r.center().y, Stroke::new(1.6_f32, c));
    }
}

/// The level meter: a bar with the good zone marked, and a word for it.
pub(crate) fn meter(ui: &mut egui::Ui, rms: Option<f32>, listening: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(190.0, crate::bh()), Sense::hover());
    let p = ui.painter();
    let bar = Rect::from_min_size(Pos2::new(r.min.x, r.center().y - 4.0), Vec2::new(90.0, 8.0));
    p.rect_filled(bar, 4.0, pal().display);
    p.rect_filled(Rect::from_min_max(Pos2::new(bar.min.x + 27.0, bar.min.y), Pos2::new(bar.min.x + 67.5, bar.max.y)), 0.0, good().gamma_multiply(0.25));
    let (word, col) = match rms {
        Some(v) => {
            let pct = crate::pitch::meter_pct(v);
            let (word, col) = if v < 0.0005 {
                ("Silent", note_col())
            } else if pct < 30.0 {
                ("Too soft", note_col())
            } else if pct > 75.0 {
                ("Too loud", root_col())
            } else {
                ("Good level", good())
            };
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * pct / 100.0, bar.height())), 4.0, col);
            (word, col)
        }
        None => (if listening { "Listening" } else { "Mic off" }, pal().ink2),
    };
    ptext(p, Pos2::new(bar.max.x + 8.0, r.center().y), Align::Min, word, 1.5, col);
}

/// The last 14 days as bars (oldest first): how many answered (taller) and how many right (greener); "2 weeks ago"
/// and "today" under the ends.
pub(crate) fn day_bars(ui: &mut egui::Ui, days: &[(u32, u32)]) {
    let (all, _) = ui.allocate_exact_size(Vec2::new(14.0 * 14.0, 62.0), Sense::hover());
    let r = Rect::from_min_size(all.min, Vec2::new(all.width(), 44.0));
    let p = ui.painter();
    ptext(p, Pos2::new(r.min.x, all.max.y - 8.0), Align::Min, "2 WEEKS AGO", 1.1, pal().ink2);
    ptext(p, Pos2::new(r.max.x, all.max.y - 8.0), Align::Max, "TODAY", 1.1, pal().ink2);
    for (k, (right, n)) in days.iter().enumerate() {
        let x = r.min.x + k as f32 * 14.0;
        let hh = if *n > 0 { (*n as f32 / 40.0 * 100.0).clamp(8.0, 100.0) / 100.0 * (r.height() - 4.0) } else { 2.0 };
        let col = if *n > 0 { share_col(*right as f32 / *n as f32 * 100.0) } else { pal().groove };
        p.rect_filled(Rect::from_min_max(Pos2::new(x + 1.0, r.max.y - hh), Pos2::new(x + 11.0, r.max.y)), 1.0, col);
    }
}
