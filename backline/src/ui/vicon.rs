//! Smooth vector versions of the pixel icons, drawn by the modern (aero / sleek) skins.
//! `draw` recognises an icon by its pixel rows, so every pixel icon in the app is swapped at one place.
use super::*;
use egui::Shape;

const DROP: [&str; 4] = ["#######", ".#####.", "..###..", "...#..."];

struct Pen<'a> {
    p: &'a egui::Painter,
    o: Pos2,
    s: f32,
    col: Color32,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.o + Vec2::new(x * self.s, y * self.s)
    }
    fn sw(&self) -> f32 {
        (self.s * 0.11).max(1.3)
    }
    fn poly(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::convex_polygon(v, self.col, Stroke::new(self.s * 0.06, self.col)));
    }
    fn line(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::line(v, Stroke::new(self.sw(), self.col)));
    }
    fn ring(&self, pts: &[(f32, f32)]) {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::closed_line(v, Stroke::new(self.sw(), self.col)));
    }
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, rad: f32) {
        rfill(self.p, Rect::from_min_max(self.pt(x0, y0), self.pt(x1, y1)), rad * self.s, self.col);
    }
    fn frame(&self, x0: f32, y0: f32, x1: f32, y1: f32, rad: f32) {
        self.p.rect_stroke(
            Rect::from_min_max(self.pt(x0, y0), self.pt(x1, y1)),
            Rounding::same(rad * self.s),
            Stroke::new(self.sw(), self.col),
        );
    }
    fn dot(&self, x: f32, y: f32, r: f32) {
        self.p.circle_filled(self.pt(x, y), r * self.s, self.col);
    }
    fn circle(&self, x: f32, y: f32, r: f32) {
        self.p.circle_stroke(self.pt(x, y), r * self.s, Stroke::new(self.sw(), self.col));
    }
    /// Points along an arc (angles in degrees, 0 = right, 90 = down).
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
        (0..=12)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / 12.0).to_radians();
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }
}

/// Draw a smooth version of `rows` inside `r`. False when the icon has no vector form.
pub fn draw(p: &egui::Painter, r: Rect, rows: &[&str], col: Color32) -> bool {
    // the drawing's square fits inside the icon's box (a wide icon such as the speaker would spill out otherwise)
    let s = r.width().max(r.height()).min(r.width().min(r.height()) * 1.15);
    let pen = Pen { p, o: r.center() - Vec2::splat(s / 2.0), s, col };
    let is = |a: &[&str]| rows == a;
    if is(&IC_PLAY) || is(&PLAY_S) {
        pen.poly(&[(0.22, 0.1), (0.9, 0.5), (0.22, 0.9)]);
    } else if is(&IC_PAUSE) || is(&PAUSE_S) {
        pen.rect(0.18, 0.12, 0.42, 0.88, 0.08);
        pen.rect(0.58, 0.12, 0.82, 0.88, 0.08);
    } else if is(&STOP) || is(&STOP_S) {
        pen.rect(0.16, 0.16, 0.84, 0.84, 0.12);
    } else if is(&IC_PREV) {
        pen.rect(0.16, 0.16, 0.28, 0.84, 0.05);
        pen.poly(&[(0.86, 0.16), (0.86, 0.84), (0.36, 0.5)]);
    } else if is(&IC_NEXT) {
        pen.rect(0.72, 0.16, 0.84, 0.84, 0.05);
        pen.poly(&[(0.14, 0.16), (0.14, 0.84), (0.64, 0.5)]);
    } else if is(&IC_REW) {
        pen.poly(&[(0.5, 0.18), (0.5, 0.82), (0.06, 0.5)]);
        pen.poly(&[(0.94, 0.18), (0.94, 0.82), (0.5, 0.5)]);
    } else if is(&IC_HEART) || is(&HEART) {
        pen.dot(0.3, 0.33, 0.23);
        pen.dot(0.7, 0.33, 0.23);
        pen.poly(&[(0.09, 0.42), (0.91, 0.42), (0.5, 0.92)]);
    } else if is(&CHECK) {
        pen.line(&[(0.12, 0.55), (0.4, 0.84), (0.9, 0.18)]);
    } else if is(&IC_X) {
        pen.line(&[(0.2, 0.2), (0.8, 0.8)]);
        pen.line(&[(0.8, 0.2), (0.2, 0.8)]);
    } else if is(&IC_FULL) {
        for (sx, sy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let (x, y) = (0.14 + sx * 0.72, 0.14 + sy * 0.72);
            let (dx, dy) = (if sx == 0.0 { 0.24 } else { -0.24 }, if sy == 0.0 { 0.24 } else { -0.24 });
            pen.line(&[(x + dx, y), (x, y), (x, y + dy)]);
        }
    } else if is(&IC_WIN) {
        for (sx, sy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let (x, y) = (0.3 + sx * 0.4, 0.3 + sy * 0.4);
            let (dx, dy) = (if sx == 0.0 { -0.2 } else { 0.2 }, if sy == 0.0 { -0.2 } else { 0.2 });
            pen.line(&[(x + dx, y), (x, y), (x, y + dy)]);
        }
    } else if is(&IC_MIC) {
        pen.rect(0.36, 0.06, 0.64, 0.56, 0.14);
        pen.line(&pen.arc(0.5, 0.45, 0.28, 0.0, 180.0));
        pen.line(&[(0.5, 0.74), (0.5, 0.9)]);
        pen.line(&[(0.34, 0.92), (0.66, 0.92)]);
    } else if is(&IC_SPEC) {
        for (i, h) in [0.4, 0.7, 0.95, 0.55, 0.8].iter().enumerate() {
            let x = 0.08 + i as f32 * 0.19;
            pen.rect(x, 0.92 - h * 0.84, x + 0.13, 0.92, 0.05);
        }
    } else if is(&IC_SHUF) {
        pen.line(&[(0.06, 0.3), (0.34, 0.3), (0.64, 0.7), (0.82, 0.7)]);
        pen.line(&[(0.06, 0.7), (0.34, 0.7), (0.64, 0.3), (0.82, 0.3)]);
        pen.poly(&[(0.8, 0.18), (0.96, 0.3), (0.8, 0.42)]);
        pen.poly(&[(0.8, 0.58), (0.96, 0.7), (0.8, 0.82)]);
    } else if is(&IC_REP) || is(&IC_REP1) {
        pen.frame(0.1, 0.3, 0.9, 0.72, 0.2);
        pen.poly(&[(0.6, 0.14), (0.6, 0.46), (0.84, 0.3)]);
        if is(&IC_REP1) {
            pen.line(&[(0.44, 0.44), (0.5, 0.4), (0.5, 0.62)]);
        }
    } else if is(&IC_HOME) {
        pen.poly(&[(0.5, 0.08), (0.94, 0.5), (0.06, 0.5)]);
        pen.rect(0.2, 0.5, 0.8, 0.9, 0.05);
    } else if is(&IC_BACK) {
        pen.line(&[(0.86, 0.5), (0.16, 0.5)]);
        pen.line(&[(0.42, 0.24), (0.16, 0.5), (0.42, 0.76)]);
    } else if is(&IC_FWD) {
        pen.line(&[(0.14, 0.5), (0.84, 0.5)]);
        pen.line(&[(0.58, 0.24), (0.84, 0.5), (0.58, 0.76)]);
    } else if is(&IC_SEARCH) {
        pen.circle(0.42, 0.42, 0.28);
        pen.line(&[(0.63, 0.63), (0.9, 0.9)]);
    } else if is(&IC_CLOCK) {
        pen.circle(0.5, 0.5, 0.4);
        pen.line(&[(0.5, 0.5), (0.5, 0.24)]);
        pen.line(&[(0.5, 0.5), (0.7, 0.62)]);
    } else if is(&IC_METRO) {
        pen.ring(&[(0.2, 0.92), (0.38, 0.1), (0.62, 0.1), (0.8, 0.92)]);
        pen.line(&[(0.5, 0.78), (0.66, 0.28)]);
    } else if is(&IC_EQ) {
        for (x, k) in [(0.2, 0.68), (0.5, 0.3), (0.8, 0.54)] {
            pen.line(&[(x, 0.08), (x, 0.92)]);
            pen.dot(x, k, 0.12);
        }
    } else if is(&IC_HELP) {
        pen.circle(0.5, 0.5, 0.4);
        p.text(pen.pt(0.5, 0.52), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(s * 0.62), col);
    } else if is(&IC_SKIN) {
        pen.rect(0.1, 0.1, 0.46, 0.46, 0.1);
        pen.rect(0.54, 0.1, 0.9, 0.46, 0.1);
        pen.rect(0.1, 0.54, 0.46, 0.9, 0.1);
        pen.rect(0.54, 0.54, 0.9, 0.9, 0.1);
    } else if is(&IC_SPK0) || is(&IC_SPK1) || is(&IC_SPK2) {
        pen.rect(0.06, 0.38, 0.28, 0.62, 0.04);
        pen.poly(&[(0.28, 0.38), (0.52, 0.14), (0.52, 0.86), (0.28, 0.62)]);
        if is(&IC_SPK0) {
            pen.line(&[(0.66, 0.38), (0.9, 0.62)]);
            pen.line(&[(0.9, 0.38), (0.66, 0.62)]);
        } else {
            pen.line(&pen.arc(0.52, 0.5, 0.2, -50.0, 50.0));
            if is(&IC_SPK2) {
                pen.line(&pen.arc(0.52, 0.5, 0.38, -50.0, 50.0));
            }
        }
    } else if is(&IC_TOMATO) {
        pen.dot(0.5, 0.58, 0.36);
        pen.line(&[(0.5, 0.2), (0.5, 0.08)]);
        pen.line(&[(0.5, 0.2), (0.7, 0.1)]);
    } else if is(&IC_DISK) {
        pen.rect(0.1, 0.1, 0.9, 0.9, 0.1);
        pen.rect(0.28, 0.1, 0.72, 0.38, 0.03);
    } else if is(&IC_BOOK) {
        pen.rect(0.2, 0.08, 0.84, 0.92, 0.08);
    } else if is(&IC_MOON) {
        pen.dot(0.5, 0.5, 0.4);
        // bite out of the disc, using the panel behind it
        p.circle_filled(pen.pt(0.68, 0.36), 0.33 * s, pal().panel);
    } else if is(&WIN_LIBRARY) {
        pen.rect(0.1, 0.12, 0.3, 0.86, 0.05);
        pen.rect(0.4, 0.28, 0.6, 0.86, 0.05);
        pen.rect(0.7, 0.18, 0.9, 0.86, 0.05);
    } else if is(&WIN_QUEUE) {
        for y in [0.2, 0.5, 0.8] {
            pen.dot(0.14, y, 0.08);
            pen.rect(0.32, y - 0.07, 0.92, y + 0.07, 0.07);
        }
    } else if is(&WIN_SHEET) {
        pen.ring(&[(0.2, 0.08), (0.6, 0.08), (0.82, 0.3), (0.82, 0.92), (0.2, 0.92)]);
        pen.line(&[(0.34, 0.5), (0.68, 0.5)]);
        pen.line(&[(0.34, 0.7), (0.68, 0.7)]);
    } else if is(&WIN_PRACTICE) {
        pen.circle(0.5, 0.5, 0.4);
        pen.dot(0.5, 0.5, 0.14);
    } else if is(&MARK) {
        gem(p, r, col, pal().ink2);
    } else if is(&IC_OUT) {
        // (the size of the other symbols, not the whole button's height)
        pen.frame(0.32, 0.16, 0.68, 0.84, 0.08);
        pen.dot(0.5, 0.31, 0.045);
        pen.circle(0.5, 0.6, 0.12);
        pen.dot(0.5, 0.6, 0.04);
    } else if is(&IC_MENU) {
        for y in [0.18, 0.44, 0.7] {
            pen.rect(0.1, y, 0.9, y + 0.12, 0.06);
        }
    } else if is(&DROP) {
        pen.poly(&[(0.08, 0.3), (0.92, 0.3), (0.5, 0.78)]);
    } else if let Some(k) = crate::views::STEM_ICONS.iter().position(|a| is(&a[..])) {
        stem(&pen, k);
    } else {
        return false;
    }
    true
}

/// A stem's picture: drums, bass, other, vocals, guitar, piano (`stems::NAMES`' order).
fn stem(pen: &Pen, k: usize) {
    let thin = Stroke::new((pen.s * 0.07).max(1.0), pen.col);
    match k {
        // a drum: its head seen from the side, the shell under it
        0 => {
            let head: Vec<(f32, f32)> = (0..24).map(|i| {
                let a = (i as f32 / 24.0 * 360.0).to_radians();
                (0.5 + 0.4 * a.cos(), 0.3 + 0.14 * a.sin())
            }).collect();
            pen.ring(&head);
            let mut shell = vec![(0.1, 0.3)];
            shell.extend((0..=12).map(|i| {
                let a = (180.0 - i as f32 / 12.0 * 180.0_f32).to_radians();
                (0.5 + 0.4 * a.cos(), 0.72 + 0.14 * a.sin())
            }));
            shell.push((0.9, 0.3));
            pen.line(&shell);
        }
        // a speaker cone
        1 => {
            pen.circle(0.5, 0.5, 0.4);
            pen.dot(0.5, 0.5, 0.15);
        }
        // keys from above
        2 => {
            pen.frame(0.1, 0.14, 0.9, 0.86, 0.06);
            for x in [0.3, 0.5, 0.7] {
                pen.p.line_segment([pen.pt(x, 0.14), pen.pt(x, 0.86)], thin);
            }
        }
        // a microphone: the capsule, its holder, the stand and its foot
        3 => {
            pen.rect(0.35, 0.05, 0.65, 0.56, 0.15);
            pen.line(&pen.arc(0.5, 0.4, 0.27, 0.0, 180.0));
            pen.line(&[(0.5, 0.67), (0.5, 0.88)]);
            pen.line(&[(0.3, 0.9), (0.7, 0.9)]);
        }
        // guitar strings: the nut, four strings down from it, a fret across
        4 => {
            pen.rect(0.12, 0.08, 0.88, 0.22, 0.03);
            pen.p.line_segment([pen.pt(0.14, 0.58), pen.pt(0.86, 0.58)], thin);
            for x in [0.17, 0.39, 0.61, 0.83] {
                pen.line(&[(x, 0.22), (x, 0.94)]);
            }
        }
        // piano keys: four white, two black
        _ => {
            pen.frame(0.08, 0.14, 0.92, 0.86, 0.06);
            for x in [0.29, 0.5, 0.71] {
                pen.p.line_segment([pen.pt(x, 0.5), pen.pt(x, 0.86)], thin);
            }
            for x in [0.29, 0.5] {
                pen.rect(x - 0.07, 0.14, x + 0.07, 0.54, 0.02);
            }
        }
    }
}

/// The Backline gem: a faceted diamond with a tide line through it.
pub fn gem(p: &egui::Painter, r: Rect, a: Color32, b: Color32) {
    let s = r.width().max(r.height());
    let o = r.center() - Vec2::splat(s / 2.0);
    let pt = |x: f32, y: f32| o + Vec2::new(x * s, y * s);
    let diamond = vec![pt(0.5, 0.02), pt(0.97, 0.5), pt(0.5, 0.98), pt(0.03, 0.5)];
    p.add(Shape::convex_polygon(diamond, a, Stroke::new(s * 0.05, a)));
    // lighter upper-left facet
    p.add(Shape::convex_polygon(vec![pt(0.5, 0.12), pt(0.5, 0.5), pt(0.14, 0.5)], b, Stroke::NONE));
    let wave: Vec<Pos2> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            pt(0.1 + 0.8 * t, 0.52 + 0.1 * (t * std::f32::consts::TAU * 1.5).sin())
        })
        .collect();
    p.add(Shape::line(wave, Stroke::new((s * 0.07).max(1.2), b)));
}

/// Line icons by name, for the side list and the list actions (a skin worn): thin strokes, Spotify-like.
pub fn named(p: &egui::Painter, r: Rect, name: &str, col: Color32) {
    let s = r.width().min(r.height());
    let pen = Pen { p, o: r.center() - Vec2::splat(s / 2.0), s, col };
    match name {
        "play" => pen.poly(&[(0.26, 0.12), (0.88, 0.5), (0.26, 0.88)]),
        "shuffle" => {
            pen.line(&[(0.08, 0.26), (0.3, 0.26), (0.7, 0.74), (0.9, 0.74)]);
            pen.line(&[(0.08, 0.74), (0.3, 0.74), (0.7, 0.26), (0.9, 0.26)]);
            pen.line(&[(0.78, 0.14), (0.9, 0.26), (0.78, 0.38)]);
            pen.line(&[(0.78, 0.62), (0.9, 0.74), (0.78, 0.86)]);
        }
        "queue" => {
            pen.line(&[(0.1, 0.24), (0.66, 0.24)]);
            pen.line(&[(0.1, 0.48), (0.66, 0.48)]);
            pen.line(&[(0.1, 0.72), (0.42, 0.72)]);
            pen.line(&[(0.74, 0.58), (0.74, 0.9)]);
            pen.line(&[(0.58, 0.74), (0.9, 0.74)]);
        }
        "next" => {
            pen.line(&[(0.1, 0.5), (0.66, 0.5)]);
            pen.line(&[(0.48, 0.3), (0.68, 0.5), (0.48, 0.7)]);
            pen.line(&[(0.86, 0.2), (0.86, 0.8)]);
        }
        "more" => {
            for x in [0.2, 0.5, 0.8] {
                pen.dot(x, 0.5, 0.07);
            }
        }
        "refresh" => {
            pen.line(&pen.arc(0.5, 0.52, 0.32, -40.0, 250.0));
            pen.line(&[(0.62, 0.22), (0.78, 0.3), (0.78, 0.1)]);
        }
        // an arrow down into a tray
        "download" => {
            pen.line(&[(0.5, 0.1), (0.5, 0.62)]);
            pen.line(&[(0.28, 0.42), (0.5, 0.64), (0.72, 0.42)]);
            pen.line(&[(0.12, 0.58), (0.12, 0.88), (0.88, 0.88), (0.88, 0.58)]);
        }
        "check" => pen.line(&[(0.14, 0.52), (0.4, 0.78), (0.88, 0.24)]),
        "home" => {
            pen.line(&[(0.08, 0.5), (0.5, 0.12), (0.92, 0.5)]);
            pen.line(&[(0.2, 0.4), (0.2, 0.88), (0.8, 0.88), (0.8, 0.4)]);
        }
        "heart" => {
            let mut pts = pen.arc(0.31, 0.36, 0.2, 135.0, 315.0);
            pts.extend(pen.arc(0.69, 0.36, 0.2, 225.0, 405.0));
            pts.push((0.5, 0.88));
            pen.ring(&pts);
        }
        "list" => {
            for y in [0.24, 0.5, 0.76] {
                pen.dot(0.12, y, 0.05);
                pen.line(&[(0.3, y), (0.9, y)]);
            }
        }
        "tidal" => {
            for (x, y) in [(0.26, 0.36), (0.5, 0.36), (0.74, 0.36), (0.5, 0.62)] {
                pen.ring(&[(x, y - 0.12), (x + 0.12, y), (x, y + 0.12), (x - 0.12, y)]);
            }
        }
        "folder" => pen.ring(&[(0.08, 0.2), (0.38, 0.2), (0.48, 0.32), (0.92, 0.32), (0.92, 0.84), (0.08, 0.84)]),
        "cloud" => {
            let mut pts = pen.arc(0.3, 0.58, 0.18, 90.0, 270.0);
            pts.extend(pen.arc(0.52, 0.42, 0.22, 200.0, 340.0));
            pts.extend(pen.arc(0.74, 0.58, 0.16, 270.0, 450.0));
            pen.ring(&pts);
        }
        "youtube" => {
            pen.frame(0.06, 0.2, 0.94, 0.8, 0.16);
            pen.poly(&[(0.42, 0.36), (0.66, 0.5), (0.42, 0.64)]);
        }
        // a camera: a rounded square, its lens, a dot
        "instagram" => {
            pen.frame(0.1, 0.1, 0.9, 0.9, 0.24);
            pen.ring(&pen.arc(0.5, 0.5, 0.19, 0.0, 360.0));
            pen.dot(0.72, 0.28, 0.05);
        }
        // posts passed round: a share sign, three dots joined
        "social" => {
            pen.line(&[(0.76, 0.18), (0.24, 0.5), (0.76, 0.82)]);
            for (x, y) in [(0.76, 0.18), (0.24, 0.5), (0.76, 0.82)] {
                pen.dot(x, y, 0.17);
            }
        }
        // a short video: a phone stood up, a play sign on it
        "tiktok" => {
            pen.frame(0.24, 0.06, 0.76, 0.94, 0.12);
            pen.poly(&[(0.42, 0.36), (0.64, 0.5), (0.42, 0.64)]);
        }
        "note" => {
            pen.line(&[(0.38, 0.76), (0.38, 0.14), (0.84, 0.06), (0.84, 0.66)]);
            pen.dot(0.27, 0.76, 0.12);
            pen.dot(0.73, 0.68, 0.12);
        }
        // a lead sheet: two lines of bars
        "chart" => {
            for y in [0.3, 0.7] {
                pen.line(&[(0.06, y + 0.14), (0.94, y + 0.14)]);
                for x in [0.06, 0.35, 0.65, 0.94] {
                    pen.line(&[(x, y - 0.16), (x, y + 0.14)]);
                }
            }
        }
        "diary" => {
            pen.frame(0.12, 0.18, 0.88, 0.9, 0.08);
            pen.line(&[(0.12, 0.38), (0.88, 0.38)]);
            pen.line(&[(0.32, 0.08), (0.32, 0.26)]);
            pen.line(&[(0.68, 0.08), (0.68, 0.26)]);
        }
        "loop" => {
            pen.line(&[(0.14, 0.5), (0.14, 0.34), (0.86, 0.34)]);
            pen.line(&[(0.72, 0.2), (0.86, 0.34), (0.72, 0.48)]);
            pen.line(&[(0.86, 0.5), (0.86, 0.66), (0.14, 0.66)]);
            pen.line(&[(0.28, 0.52), (0.14, 0.66), (0.28, 0.8)]);
        }
        "book" => {
            pen.ring(&[(0.5, 0.24), (0.5, 0.88), (0.08, 0.8), (0.08, 0.16)]);
            pen.ring(&[(0.5, 0.24), (0.92, 0.16), (0.92, 0.8), (0.5, 0.88)]);
        }
        "chords" => {
            pen.frame(0.18, 0.08, 0.82, 0.92, 0.04);
            for y in [0.3, 0.52, 0.74] {
                pen.line(&[(0.18, y), (0.82, y)]);
            }
            for x in [0.39, 0.61] {
                pen.line(&[(x, 0.08), (x, 0.92)]);
            }
            pen.dot(0.5, 0.41, 0.07);
        }
        "ear" => {
            // the outer rim down to the lobe, and the curl inside
            let mut rim = pen.arc(0.5, 0.4, 0.3, 180.0, 390.0);
            rim.extend([(0.64, 0.68), (0.6, 0.8)]);
            rim.extend(pen.arc(0.49, 0.8, 0.11, 0.0, 160.0));
            pen.line(&rim);
            let mut curl = pen.arc(0.5, 0.42, 0.13, 190.0, 380.0);
            curl.push((0.5, 0.6));
            pen.line(&curl);
        }
        "lines" => pen.line(&[(0.06, 0.7), (0.26, 0.3), (0.44, 0.62), (0.62, 0.22), (0.8, 0.56), (0.94, 0.4)]),
        "melody" => {
            pen.line(&[(0.3, 0.8), (0.3, 0.2), (0.6, 0.3)]);
            pen.dot(0.2, 0.8, 0.11);
            for y in [0.5, 0.64, 0.78] {
                pen.line(&[(0.56, y), (0.92, y)]);
            }
        }
        "gear" => {
            pen.circle(0.5, 0.5, 0.15);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                let (c, sn) = (a.cos(), a.sin());
                pen.line(&[(0.5 + 0.26 * c, 0.5 + 0.26 * sn), (0.5 + 0.4 * c, 0.5 + 0.4 * sn)]);
            }
            pen.circle(0.5, 0.5, 0.28);
        }
        "skins" => {
            pen.frame(0.1, 0.16, 0.9, 0.84, 0.08);
            pen.line(&[(0.1, 0.34), (0.9, 0.34)]);
            pen.dot(0.2, 0.25, 0.04);
            pen.dot(0.3, 0.25, 0.04);
        }
        "log" => {
            pen.ring(&[(0.2, 0.08), (0.64, 0.08), (0.82, 0.26), (0.82, 0.92), (0.2, 0.92)]);
            for y in [0.42, 0.58, 0.74] {
                pen.line(&[(0.34, y), (0.68, y)]);
            }
        }
        "search" => {
            pen.circle(0.44, 0.44, 0.28);
            pen.line(&[(0.65, 0.65), (0.9, 0.9)]);
        }
        "pause" => {
            pen.rect(0.2, 0.12, 0.4, 0.88, 0.06);
            pen.rect(0.6, 0.12, 0.8, 0.88, 0.06);
        }
        "prev" => {
            pen.rect(0.14, 0.16, 0.26, 0.84, 0.04);
            pen.poly(&[(0.86, 0.14), (0.86, 0.86), (0.32, 0.5)]);
        }
        "skip" => {
            pen.rect(0.74, 0.16, 0.86, 0.84, 0.04);
            pen.poly(&[(0.14, 0.14), (0.14, 0.86), (0.68, 0.5)]);
        }
        "globe" => {
            pen.circle(0.5, 0.5, 0.4);
            pen.line(&[(0.1, 0.5), (0.9, 0.5)]);
            pen.line(&pen.arc(0.82, 0.5, 0.48, 145.0, 215.0));
            pen.line(&pen.arc(0.18, 0.5, 0.48, -35.0, 35.0));
        }
        "focus" => {
            pen.circle(0.5, 0.5, 0.38);
            pen.dot(0.5, 0.5, 0.1);
        }
        "guitar" => {
            pen.line(&[(0.56, 0.44), (0.86, 0.14)]);
            pen.line(&[(0.78, 0.08), (0.92, 0.22)]);
            let mut body = pen.arc(0.34, 0.66, 0.24, 300.0, 510.0);
            body.extend(pen.arc(0.5, 0.5, 0.12, 150.0, 300.0));
            pen.ring(&body);
            pen.dot(0.36, 0.64, 0.05);
        }
        // a tuning fork: the instrument you play, whichever it is
        "mic" => {
            pen.frame(0.36, 0.06, 0.64, 0.58, 0.14);
            pen.line(&pen.arc(0.5, 0.42, 0.27, 0.0, 180.0));
            pen.line(&[(0.5, 0.69), (0.5, 0.9)]);
            pen.line(&[(0.32, 0.92), (0.68, 0.92)]);
        }
        "fork" => {
            pen.line(&[(0.34, 0.06), (0.34, 0.44), (0.42, 0.56), (0.58, 0.56), (0.66, 0.44), (0.66, 0.06)]);
            pen.line(&[(0.5, 0.56), (0.5, 0.94)]);
        }
        "mini" => {
            pen.frame(0.08, 0.16, 0.92, 0.84, 0.06);
            pen.rect(0.5, 0.5, 0.84, 0.76, 0.03);
        }
        "pin" => {
            pen.ring(&[
                (0.34, 0.1),
                (0.66, 0.1),
                (0.6, 0.18),
                (0.62, 0.46),
                (0.76, 0.58),
                (0.24, 0.58),
                (0.38, 0.46),
                (0.4, 0.18),
            ]);
            pen.line(&[(0.5, 0.58), (0.5, 0.92)]);
        }
        "guide" => {
            pen.ring(&[(0.08, 0.2), (0.36, 0.1), (0.64, 0.2), (0.92, 0.1), (0.92, 0.8), (0.64, 0.9), (0.36, 0.8), (0.08, 0.9)]);
            pen.line(&[(0.36, 0.1), (0.36, 0.8)]);
            pen.line(&[(0.64, 0.2), (0.64, 0.9)]);
        }
        "stop" => pen.rect(0.2, 0.2, 0.8, 0.8, 0.08),
        "close" => {
            pen.line(&[(0.2, 0.2), (0.8, 0.8)]);
            pen.line(&[(0.8, 0.2), (0.2, 0.8)]);
        }
        "pencil" => {
            pen.ring(&[(0.68, 0.1), (0.9, 0.32), (0.34, 0.88), (0.1, 0.9), (0.12, 0.66)]);
            pen.line(&[(0.58, 0.2), (0.8, 0.42)]);
        }
        "sliders" => {
            for (x, y) in [(0.22, 0.62), (0.5, 0.32), (0.78, 0.56)] {
                pen.line(&[(x, 0.1), (x, 0.9)]);
                pen.rect(x - 0.1, y - 0.06, x + 0.1, y + 0.06, 0.03);
            }
        }
        "headphones" => {
            pen.line(&pen.arc(0.5, 0.58, 0.4, 180.0, 360.0));
            pen.rect(0.04, 0.52, 0.3, 0.92, 0.1);
            pen.rect(0.7, 0.52, 0.96, 0.92, 0.1);
        }
        "wave" => {
            for (x, h) in [(0.12, 0.14), (0.26, 0.3), (0.4, 0.42), (0.54, 0.24), (0.68, 0.36), (0.82, 0.16)] {
                pen.line(&[(x, 0.5 - h), (x, 0.5 + h)]);
            }
        }
        "unlock" => {
            pen.frame(0.18, 0.44, 0.82, 0.9, 0.06);
            pen.line(&pen.arc(0.5, 0.3, 0.2, 180.0, 360.0));
            pen.line(&[(0.3, 0.3), (0.3, 0.44)]);
        }
        "lock" => {
            pen.frame(0.18, 0.44, 0.82, 0.9, 0.06);
            pen.line(&pen.arc(0.5, 0.42, 0.2, 180.0, 360.0));
            pen.line(&[(0.3, 0.42), (0.3, 0.46)]);
            pen.line(&[(0.7, 0.42), (0.7, 0.46)]);
        }
        "plus5" => {
            pen.line(&[(0.1, 0.5), (0.42, 0.5)]);
            pen.line(&[(0.26, 0.34), (0.26, 0.66)]);
            pen.line(&[
                (0.86, 0.2),
                (0.58, 0.2),
                (0.56, 0.46),
                (0.76, 0.46),
                (0.86, 0.58),
                (0.84, 0.74),
                (0.72, 0.82),
                (0.56, 0.8),
            ]);
        }
        // a window's own buttons, and a menu
        "min" => pen.line(&[(0.2, 0.7), (0.8, 0.7)]),
        "max" => pen.frame(0.2, 0.22, 0.8, 0.78, 0.04),
        "menu" => {
            for y in [0.28, 0.5, 0.72] {
                pen.line(&[(0.18, y), (0.82, y)]);
            }
        }
        // a neck seen from the side, strings across and two frets, a dot on it
        "map" => {
            pen.frame(0.06, 0.2, 0.94, 0.8, 0.06);
            for y in [0.4, 0.6] {
                pen.line(&[(0.06, y), (0.94, y)]);
            }
            for x in [0.36, 0.64] {
                pen.line(&[(x, 0.2), (x, 0.8)]);
            }
            pen.dot(0.5, 0.5, 0.08);
        }
        // four cards in a grid
        "cards" => {
            for (x, y) in [(0.08, 0.08), (0.56, 0.08), (0.08, 0.56), (0.56, 0.56)] {
                pen.frame(x, y, x + 0.36, y + 0.36, 0.06);
            }
        }
        // steps from one place to the next
        "walk" => {
            pen.line(&[(0.1, 0.82), (0.36, 0.56), (0.6, 0.66), (0.86, 0.3)]);
            pen.line(&[(0.62, 0.28), (0.86, 0.3), (0.86, 0.54)]);
            pen.dot(0.1, 0.82, 0.07);
            pen.dot(0.36, 0.56, 0.07);
            pen.dot(0.6, 0.66, 0.07);
        }
        // a film camera
        "video" => {
            pen.frame(0.06, 0.24, 0.68, 0.76, 0.08);
            pen.ring(&[(0.68, 0.44), (0.94, 0.28), (0.94, 0.72), (0.68, 0.56)]);
        }
        _ => pen.circle(0.5, 0.5, 0.3),
    }
}
