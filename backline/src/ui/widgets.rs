//! Backline's drawing kit: the raised buttons, LCD boxes, tabs, check boxes, dropdowns, window decorations,
//! seven-segment digits, the logo and the text helpers every screen is built from. Shared by the desktop app and
//! the phone app (android/), so both look like Backline.

use crate::font::{self, fit, ptext, ptext_fit, snap, spx, text_w, thick, wrap};
use crate::icons::*;
use crate::skin::*;
use crate::{tour, update, winamp_ui};
use crate::{practice_tools, version, HEAD_H, ROW_H};
use eframe::egui::{self, Align, Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};

pub(crate) const BTN_H: f32 = 32.0;

/// Button height (it scales with a panel that scales its contents).
pub(crate) fn bh() -> f32 {
    BTN_H * font::ui_scale()
}

// --------------------------------------------------------------- marquee
/// Scrolling bitmap text inside `rect` (static if it fits).
pub(crate) fn marquee(ui: &egui::Ui, rect: Rect, text: &str, px: f32, color: Color32) {
    marquee_at(ui, rect, text, px, color, 9.0 * spx(px));
}

/// Scrolling bitmap text inside `rect`, moving `speed` points a second (static if it fits).
pub(crate) fn marquee_at(ui: &egui::Ui, rect: Rect, text: &str, px: f32, color: Color32, speed: f32) {
    let px = spx(px);
    let w = text_w(text, px);
    let clip = ui.painter().with_clip_rect(rect.shrink2(Vec2::new(2.0, 0.0)));
    crate::test_hooks::clip_ok(clip.clip_rect());
    let cy = rect.center().y;
    if w <= rect.width() - 8.0 {
        ptext(&clip, Pos2::new(rect.min.x + 5.0, cy), Align::Min, text, px, color);
    } else {
        let period = w + 8.0 * px;
        let t = ui.input(|i| i.time) as f32;
        let off = (t * speed) % period;
        let x = rect.min.x + 5.0 - off;
        ptext(&clip, Pos2::new(x, cy), Align::Min, text, px, color);
        ptext(&clip, Pos2::new(x + period, cy), Align::Min, text, px, color);
    }
}

/// A button showing a pixel icon, `w` wide. `col` tints it; `on` draws it pressed.
pub(crate) fn icon_btn_w(ui: &mut egui::Ui, icon: &[&str], on: bool, col: Color32, w: f32) -> egui::Response {
    let sc = font::ui_scale();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w * sc, bh()), Sense::click());
    let down = resp.is_pointer_button_down_on() || on;
    if winamp_ui::chrome_on() {
        quiet_h(ui.painter(), rect, down, resp.hovered());
    } else {
        raised_h(ui.painter(), rect, down, resp.hovered());
    }
    let px = 2.0 * sc;
    let (iw, ih) = (icon[0].len() as f32 * px, icon.len() as f32 * px);
    let dy = if down { 1.0 } else { 0.0 };
    let o = Pos2::new((rect.center().x - iw / 2.0).round(), (rect.center().y - ih / 2.0 + dy).round());
    pixmap(ui.painter(), o, px, icon, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Icon on the left, a short label on the right.
pub(crate) fn ibtn(ui: &mut egui::Ui, icon: &[&str], text: &str, on: bool) -> egui::Response {
    let sc = font::ui_scale();
    let ip = 2.0 * sc;
    let px = ctl_px();
    // (an icon alone: no room for words beside it)
    let words = if text.is_empty() { 0.0 } else { 8.0 * sc + winamp_ui::as_title(|| text_w(text, px)) };
    let w = (14.0 + 14.0) * sc + icon[0].len() as f32 * ip + words;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::click());
    let down = resp.is_pointer_button_down_on() || on;
    let ink = if winamp_ui::chrome_on() {
        key_face(ui.painter(), rect, on, resp.is_pointer_button_down_on(), resp.hovered());
        if in_track() {
            track_text(on, resp.hovered())
        } else {
            key_text(on)
        }
    } else {
        raised_h(ui.painter(), rect, down, resp.hovered());
        pal().ink
    };
    let dy = if down && !winamp_ui::chrome_on() { 1.0 } else { 0.0 };
    let o = Pos2::new((rect.min.x + 14.0 * sc).round(), (rect.center().y - icon.len() as f32 * ip / 2.0 + dy).round());
    pixmap(ui.painter(), o, ip, icon, ink);
    let tx = o.x + icon[0].len() as f32 * ip + 8.0 * sc;
    winamp_ui::as_title(|| ui_text(ui.painter(), Pos2::new(tx, rect.center().y + dy), Align::Min, text, px, rect.max.x - tx - 4.0, ink));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Interface text (buttons, tabs, headers, titles): in the worn Winamp skin's own font when there is one,
/// otherwise Backline's.
pub(crate) fn ui_text(p: &egui::Painter, pos: Pos2, align: Align, text: &str, px: f32, max_w: f32, col: Color32) {
    ptext_fit(p, pos, align, text, px, max_w, col);
}

/// Fit a pixel icon into `r` as large as whole dots allow.
pub(crate) fn icon_in(p: &egui::Painter, r: Rect, icon: &[&str], col: Color32) {
    // the dot size is a whole number of real screen pixels: crisp, and as fine as the button allows
    // with a margin all round: as big as fits in both directions, not just the height
    let ppp = font::ppp();
    let fit = ((r.height() - 5.0) / icon.len() as f32).min((r.width() - 8.0) / icon[0].len() as f32);
    let k = ((fit * ppp).floor().max(1.0)) / ppp;
    let (w, h) = (icon[0].len() as f32 * k, icon.len() as f32 * k);
    pixmap(p, Pos2::new((r.center().x - w / 2.0).round(), (r.center().y - h / 2.0).round()), k, icon, col);
}

// ------------------------------------------------------------ skin drawing
/// Filled rectangle, snapped to whole physical pixels (crisp edges, never thinner than 1 px).
pub(crate) fn fill_rect(p: &egui::Painter, r: Rect, c: Color32) {
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return;
    }
    let e = thick(1.0);
    let min = Pos2::new(snap(r.min.x), snap(r.min.y));
    let mut max = Pos2::new(snap(r.max.x), snap(r.max.y));
    if max.x - min.x < e {
        max.x = min.x + e;
    }
    if max.y - min.y < e {
        max.y = min.y + e;
    }
    p.rect_filled(Rect::from_min_max(min, max), Rounding::same(0.0), c);
}

/// One-pixel-style outline drawn inside `r`.
pub(crate) fn outline(p: &egui::Painter, r: Rect, t: f32, c: Color32) {
    fill_rect(p, Rect::from_min_size(r.min, Vec2::new(r.width(), t)), c);
    fill_rect(p, Rect::from_min_size(Pos2::new(r.min.x, r.max.y - t), Vec2::new(r.width(), t)), c);
    fill_rect(p, Rect::from_min_size(r.min, Vec2::new(t, r.height())), c);
    fill_rect(p, Rect::from_min_size(Pos2::new(r.max.x - t, r.min.y), Vec2::new(t, r.height())), c);
}

/// Sunken panel (LCD windows, groove).
pub(crate) fn inset(p: &egui::Painter, r: Rect, fill: Color32) {
    let t1 = thick(1.5);
    let t2 = thick(1.0);
    fill_rect(p, r, fill);
    fill_rect(p, Rect::from_min_size(r.min, Vec2::new(r.width(), t1)), pal().edge);
    fill_rect(p, Rect::from_min_size(r.min, Vec2::new(t1, r.height())), pal().edge);
    fill_rect(p, Rect::from_min_size(Pos2::new(r.min.x, r.max.y - t2), Vec2::new(r.width(), t2)), pal().panel_lt);
    fill_rect(p, Rect::from_min_size(Pos2::new(r.max.x - t2, r.min.y), Vec2::new(t2, r.height())), pal().panel_lt);
}

/// The corner of buttons, chips, fields and tags with a skin worn: small, so they read as squared-off boxes rather
/// than round pills.
pub(crate) fn corner() -> f32 {
    (4.0 * font::ui_scale()).clamp(3.0, 7.0)
}

/// Raised bevelled button face.
pub(crate) fn raised_h(p: &egui::Painter, r: Rect, down: bool, hover: bool) {
    // with a skin worn: flat, small corners, a fine edge
    if winamp_ui::chrome_on() {
        let rad = corner();
        let fill = if down {
            pal().panel_dk
        } else if hover {
            pal().panel
        } else {
            pal().panel.lerp_to_gamma(pal().display, 0.35)
        };
        p.rect_filled(r, rad, fill);
        p.rect_stroke(r, rad, Stroke::new(1.0_f32, if hover { pal().panel_lt } else { pal().panel_hover }));
        return;
    }
    let (hi, lo) = if down { (pal().panel_dk, pal().panel_lt) } else { (pal().panel_lt, pal().panel_dk) };
    let face = if down {
        pal().sel
    } else if hover {
        pal().panel_hover
    } else {
        pal().panel
    };
    let t = thick(1.0);
    fill_rect(p, r, face);
    let i = r.shrink(t);
    fill_rect(p, Rect::from_min_size(i.min, Vec2::new(i.width(), t)), hi);
    fill_rect(p, Rect::from_min_size(i.min, Vec2::new(t, i.height())), hi);
    fill_rect(p, Rect::from_min_size(Pos2::new(i.min.x, i.max.y - t), Vec2::new(i.width(), t)), lo);
    fill_rect(p, Rect::from_min_size(Pos2::new(i.max.x - t, i.min.y), Vec2::new(t, i.height())), lo);
    outline(p, r, t, pal().edge);
}

pub(crate) fn raised(p: &egui::Painter, r: Rect, down: bool) {
    raised_h(p, r, down, false);
}

/// A button's face in the calm look (the owner's pick, 2026-11-24: plain words, no boxes): nothing at rest, a soft
/// shade under the pointer, a little deeper while held or switched on. Slider knobs and the like keep `raised`.
pub(crate) fn quiet_h(p: &egui::Painter, r: Rect, down: bool, hover: bool) {
    let a = if down {
        0.13
    } else if hover {
        0.07
    } else {
        return;
    };
    p.rect_filled(r, corner(), pal().ink.gamma_multiply(a));
}

/// Whether the Hardware style is worn: buttons are rubber keys, what's on has a light, the page's name sits on a lit
/// screen and the pickers have their names printed above them.
pub(crate) fn hardware() -> bool {
    // (Studio is Hardware's relative: everything Hardware has, it has, drawn its own way)
    matches!(crate::skin::style(), crate::skin::STYLE_HARDWARE | crate::skin::STYLE_STUDIO)
}

/// A Hardware key (the owner's pick on style sheet 10, Tone Bevel): its depth from the face's own tone, a shade lighter
/// at the top with a dark edge along its foot, no light line on it; held, it drops a little; on, the whole key warms
/// (and what's written on it goes amber, `key_ink`), no separate light.
pub(crate) fn key_face_on(p: &egui::Painter, r: Rect, down: bool, hover: bool, on: bool) {
    if crate::studio::on() {
        crate::studio::key(p, r, on, down, hover);
        return;
    }
    let rad = corner();
    let panel = pal().panel;
    let amber = crate::styles::amber();
    let k = if down { r.translate(Vec2::new(0.0, 1.0)) } else { r };
    // (the dark edge along its foot, and a soft shadow under it while it stands up)
    if !down {
        p.rect_filled(r.translate(Vec2::new(0.0, 2.0)), rad, Color32::from_black_alpha(115));
    }
    p.rect_filled(k.translate(Vec2::new(0.0, 1.0)), rad, Color32::from_rgb(11, 12, 13));
    let (top, bot) = if on {
        let warm = panel.lerp_to_gamma(amber, 0.16);
        (warm.lerp_to_gamma(Color32::WHITE, if hover { 0.07 } else { 0.03 }), panel.lerp_to_gamma(amber, 0.1))
    } else if down {
        let d = panel.lerp_to_gamma(Color32::BLACK, 0.08);
        (d, d)
    } else if hover {
        (panel.lerp_to_gamma(Color32::WHITE, 0.17), panel.lerp_to_gamma(Color32::WHITE, 0.09))
    } else {
        (panel.lerp_to_gamma(Color32::WHITE, 0.12), panel.lerp_to_gamma(Color32::WHITE, 0.05))
    };
    p.rect_filled(k, rad, bot);
    grad_rect(p, k.shrink(0.5), rad, top, bot);
}

// --------------------------------------------------------------- keys and strips
/// The size every control's words are written at (buttons, tabs, pickers, check boxes): one size, a step under the
/// reading text (the owner's pick on style sheet 13). Backline's pixel font keeps its whole dots.
pub(crate) fn ctl_px() -> f32 {
    if winamp_ui::chrome_on() {
        1.6
    } else {
        2.0
    }
}

/// What a key's words are written in while it's on: dark on a light accent, light on a dark one (Studio: its glass).
pub(crate) fn on_ink() -> Color32 {
    if crate::studio::on() {
        return crate::studio::scr();
    }
    let a = pal().accent;
    let lum = 0.299 * a.r() as f32 + 0.587 * a.g() as f32 + 0.114 * a.b() as f32;
    if lum > 150.0 {
        Color32::from_gray(18)
    } else {
        Color32::WHITE
    }
}

/// A key's words: the ink, `on_ink` while it's on (Hardware: amber).
pub(crate) fn key_text(on: bool) -> Color32 {
    if crate::studio::on() {
        crate::studio::key_fg(on)
    } else if hardware() {
        if on {
            crate::styles::amber()
        } else {
            pal().ink
        }
    } else if on {
        on_ink()
    } else {
        pal().ink
    }
}

/// The fine line under a picker.
pub(crate) fn key_line() -> Color32 {
    if crate::studio::on() {
        crate::studio::ink()
    } else {
        pal().ink2.gamma_multiply(0.4)
    }
}

/// A key's corners (style sheet 14: 6, still squared, never pills; Studio square).
pub(crate) fn key_rad() -> f32 {
    if crate::studio::on() {
        0.0
    } else {
        (6.0 * font::ui_scale()).clamp(4.0, 8.0)
    }
}

/// The page keys sit on (each look's pages are its display colour).
fn ground() -> Color32 {
    pal().display
}

/// The ink keys are tinted with.
fn key_ink_col() -> Color32 {
    if crate::studio::on() {
        crate::studio::ink()
    } else {
        pal().ink
    }
}

/// A key's face (style sheet 14, filled, no outlines): the page tinted with the ink, deeper under the pointer and
/// deeper again while held; the accent while it's on (Studio: its ink).
fn key_fill(on: bool, down: bool, hover: bool) -> Color32 {
    if on {
        return if crate::studio::on() { crate::studio::ink() } else { pal().accent };
    }
    let t = if down {
        0.24
    } else if hover {
        0.17
    } else {
        0.10
    };
    ground().lerp_to_gamma(key_ink_col(), t)
}

/// The shadow under a key (style sheet 14, a little depth): soft, a bigger one under the pointer, none while held;
/// Studio a hard offset in its ink.
fn key_shadow(r: Rect, rad: Rounding, hover: bool, down: bool) -> Option<egui::Shape> {
    if down {
        return None;
    }
    if crate::studio::on() {
        let o = if hover { 3.0 } else { 2.0 };
        return Some(egui::Shape::rect_filled(r.translate(Vec2::splat(o)), 0.0, crate::studio::ink()));
    }
    let dark = {
        let g = ground();
        (g.r() as u32 + g.g() as u32 + g.b() as u32) < 300
    };
    let a = if dark { 1.6 } else { 1.0 };
    let s = if hover {
        egui::epaint::Shadow { offset: Vec2::new(0.0, 3.0), blur: 10.0, spread: 0.0, color: Color32::from_black_alpha((56.0 * a) as u8) }
    } else {
        egui::epaint::Shadow { offset: Vec2::new(0.0, 1.5), blur: 5.0, spread: 0.0, color: Color32::from_black_alpha((40.0 * a) as u8) }
    };
    Some(egui::Shape::Rect(s.as_shape(r, rad)))
}

/// A key's shadow and face as shapes, `rad` its corners.
fn key_shapes(r: Rect, rad: Rounding, on: bool, down: bool, hover: bool) -> Vec<egui::Shape> {
    let mut v: Vec<egui::Shape> = key_shadow(r, rad, hover, down).into_iter().collect();
    v.push(egui::Shape::rect_filled(r, rad, key_fill(on, down, hover)));
    v
}

/// What kind of strip is being drawn: keys side by side for actions that go together, or a pick-one row.
#[derive(Clone, Copy, PartialEq)]
enum StripKind {
    /// tinted pieces with a hairline gap between (A − time +, a drill's Hear keys)
    Pieces,
    /// a tinted track with the one picked raised inside it (roots, tabs: one of several)
    Track,
}

/// A piece of a strip as it's drawn: where, whether it's the one picked, under the pointer, held, and its place among
/// what's painted (filled in when the strip is done, once it's known which end it's at); no place for a value.
struct StripPart {
    r: Rect,
    on: bool,
    hover: bool,
    down: bool,
    /// a value between keys, not a key
    value: bool,
    slot: Option<egui::layers::ShapeIdx>,
}

thread_local! {
    static STRIP: std::cell::RefCell<Option<(StripKind, Vec<StripPart>)>> = const { std::cell::RefCell::new(None) };
}

/// A key (the owner's picks on style sheets 13 and 14): filled with a tint of the ink, no outline, a little shadow
/// under it, corners 6 (Studio square, its shadow a hard offset in ink); the accent filling it while on; Hardware its
/// rubber key (`key_face_on`) with a soft shadow. Inside a `strip` its place is kept and the strip paints it.
pub(crate) fn key_face(p: &egui::Painter, r: Rect, on: bool, down: bool, hover: bool) {
    let hw = hardware() && !crate::studio::on();
    if in_strip() {
        let kind = STRIP.with(|s| s.borrow().as_ref().map(|s| s.0)).unwrap_or(StripKind::Pieces);
        // (Hardware's pieces: its own keys side by side, drawn now)
        if hw && kind == StripKind::Pieces {
            hw_key(p, r, on, down, hover);
            strip_note(StripPart { r, on, hover, down, value: false, slot: None });
            return;
        }
        strip_note(StripPart { r, on, hover, down, value: false, slot: Some(p.add(egui::Shape::Noop)) });
        return;
    }
    if hw {
        hw_key(p, r, on, down, hover);
        return;
    }
    let rad = Rounding::same(key_rad());
    p.extend(key_shapes(r, rad, on, down, hover));
}

/// Hardware's key with a soft shadow under it (style sheet 14).
fn hw_key(p: &egui::Painter, r: Rect, on: bool, down: bool, hover: bool) {
    if !down {
        let s = egui::epaint::Shadow { offset: Vec2::new(0.0, 3.0), blur: 7.0, spread: 0.0, color: Color32::from_black_alpha(90) };
        p.add(s.as_shape(r, corner()));
    }
    key_face_on(p, r, down, hover, on);
}

fn strip_note(part: StripPart) {
    STRIP.with(|s| {
        if let Some((_, v)) = s.borrow_mut().as_mut() {
            v.push(part);
        }
    });
}

/// Whether keys drawn now are part of a `strip`.
pub(crate) fn in_strip() -> bool {
    STRIP.with(|s| s.borrow().is_some())
}

/// Keys for actions that belong together as one strip (style sheets 13 and 14: A − time +, the speed, a drill's Hear
/// keys): tinted pieces a hairline apart, the strip's ends rounded. (Hardware: its keys side by side.) A strip inside
/// a strip just adds to it.
pub(crate) fn strip<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    strip_of(ui, StripKind::Pieces, f)
}

/// Keys of which one is picked (a root, a tab), as a pick-one row (style sheet 14): a tinted track with the picked one
/// raised inside it (Studio: in its ink; Hardware: its warm key).
pub(crate) fn choice_strip<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    strip_of(ui, StripKind::Track, f)
}

fn strip_of<R>(ui: &mut egui::Ui, kind: StripKind, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if in_strip() {
        return f(ui);
    }
    // (laid out as one key-high piece, so it sits level with the keys beside it)
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), bh()), egui::Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = if kind == StripKind::Pieces { 2.0 } else { 0.0 };
        let was = STRIP.with(|s| s.replace(Some((kind, Vec::new()))));
        let out = f(ui);
        let parts = STRIP.with(|s| s.replace(was)).map(|s| s.1).unwrap_or_default();
        match kind {
            StripKind::Pieces => paint_pieces(ui.painter(), &parts),
            StripKind::Track => paint_track(ui.painter(), &parts),
        }
        out
    })
    .inner
}

/// A piece of a strip that isn't a key (the value between − and +), `r`: a lighter piece of the strip under it
/// (Hardware: a dark window). Call it before what's written in it.
pub(crate) fn strip_well(p: &egui::Painter, r: Rect) {
    if !in_strip() {
        return;
    }
    if hardware() && !crate::studio::on() {
        p.rect_filled(r.shrink2(Vec2::new(1.0, 2.0)), 2.0, Color32::from_rgb(18, 14, 8));
        strip_note(StripPart { r, on: false, hover: false, down: false, value: true, slot: None });
        return;
    }
    strip_note(StripPart { r, on: false, hover: false, down: false, value: true, slot: Some(p.add(egui::Shape::Noop)) });
}

/// The corners of the `i`th of `n` pieces in a row: rounded only at the row's ends.
fn end_rounding(i: usize, n: usize, rad: f32) -> Rounding {
    let (l, rt) = (if i == 0 { rad } else { 0.0 }, if i + 1 == n { rad } else { 0.0 });
    Rounding { nw: l, sw: l, ne: rt, se: rt }
}

/// Action strips: each piece its shadow and tinted face, rounded at the strip's ends; a value's piece fainter.
fn paint_pieces(p: &egui::Painter, parts: &[StripPart]) {
    let rad = key_rad();
    let n = parts.len();
    for (i, part) in parts.iter().enumerate() {
        let Some(idx) = part.slot else { continue };
        let ro = end_rounding(i, n, rad);
        let shapes = if part.value {
            vec![egui::Shape::rect_filled(part.r, ro, ground().lerp_to_gamma(key_ink_col(), 0.05))]
        } else {
            key_shapes(part.r, ro, part.on, part.down, part.hover)
        };
        p.set(idx, egui::Shape::Vec(shapes));
    }
}

/// A pick-one row: the tinted track round them all, the picked one raised inside it (a lighter face with a small
/// shadow; Studio its ink; Hardware its warm key), the one under the pointer shaded.
fn paint_track(p: &egui::Painter, parts: &[StripPart]) {
    let Some(first) = parts.first() else { return };
    let all = parts.iter().fold(first.r, |a, part| a.union(part.r));
    let rad = key_rad();
    let studio = crate::studio::on();
    let hw = hardware() && !studio;
    // (the track: painted in the first piece's place, so it's under them all)
    if let Some(idx) = first.slot {
        let mut v = vec![egui::Shape::rect_filled(all, rad + if studio { 0.0 } else { 2.0 }, ground().lerp_to_gamma(key_ink_col(), 0.09))];
        if let Some(s) = piece_in_track(first, rad, studio, hw) {
            v.extend(s);
        }
        p.set(idx, egui::Shape::Vec(v));
    }
    for part in parts.iter().skip(1) {
        if let (Some(idx), Some(s)) = (part.slot, piece_in_track(part, rad, studio, hw)) {
            p.set(idx, egui::Shape::Vec(s));
        }
    }
}

fn piece_in_track(part: &StripPart, rad: f32, studio: bool, hw: bool) -> Option<Vec<egui::Shape>> {
    let k = part.r.shrink(2.0);
    if part.on {
        if studio {
            return Some(vec![egui::Shape::rect_filled(k, 0.0, crate::studio::ink())]);
        }
        if hw {
            // (Hardware: its warm key, drawn into a painter of shapes)
            return Some(hw_on_shapes(k));
        }
        let g = ground();
        let dark = (g.r() as u32 + g.g() as u32 + g.b() as u32) < 300;
        let face = g.lerp_to_gamma(Color32::WHITE, if dark { 0.13 } else { 0.3 });
        let s = egui::epaint::Shadow { offset: Vec2::new(0.0, 1.0), blur: 3.0, spread: 0.0, color: Color32::from_black_alpha(if dark { 110 } else { 70 }) };
        return Some(vec![egui::Shape::Rect(s.as_shape(k, rad)), egui::Shape::rect_filled(k, rad, face)]);
    }
    if part.hover || part.down {
        let t = if part.down { 0.16 } else { 0.09 };
        return Some(vec![egui::Shape::rect_filled(k, rad, ground().lerp_to_gamma(key_ink_col(), t))]);
    }
    None
}

/// Hardware's warm key (the one that's on) as shapes, for a track.
fn hw_on_shapes(r: Rect) -> Vec<egui::Shape> {
    let panel = pal().panel;
    let amber = crate::styles::amber();
    let warm = panel.lerp_to_gamma(amber, 0.16);
    let rad = corner();
    vec![
        egui::Shape::rect_filled(r.translate(Vec2::new(0.0, 1.0)), rad, Color32::from_rgb(11, 12, 13)),
        egui::Shape::rect_filled(r, rad, panel.lerp_to_gamma(amber, 0.1)),
        egui::Shape::rect_filled(Rect::from_min_max(r.min, Pos2::new(r.max.x, r.center().y)), Rounding { nw: rad, ne: rad, sw: 0.0, se: 0.0 }, warm.lerp_to_gamma(Color32::WHITE, 0.03)),
    ]
}

/// A key's words in a pick-one row: the ink on the picked one (Studio: its glass; Hardware: amber), quieter on the rest.
pub(crate) fn track_text(on: bool, hover: bool) -> Color32 {
    if crate::studio::on() {
        if on {
            crate::studio::scr()
        } else {
            pal().ink
        }
    } else if hardware() && on {
        crate::styles::amber()
    } else if on || hover {
        pal().ink
    } else {
        pal().ink2
    }
}

/// Whether the strip being drawn is a pick-one row (its keys' words are `track_text`).
pub(crate) fn in_track() -> bool {
    STRIP.with(|s| s.borrow().as_ref().is_some_and(|s| s.0 == StripKind::Track))
}

/// A line icon for a common action's key (style sheet 14: only on common actions), by its words.
fn action_icon(text: &str) -> Option<&'static str> {
    Some(match text.trim().to_uppercase().as_str() {
        "NEXT" => "next",
        "START" | "PLAY" => "play",
        "HEAR IT AGAIN" | "REPLAY" => "refresh",
        "STOP" => "stop",
        "SETTINGS" => "gear",
        "SEARCH" => "search",
        _ => return None,
    })
}

/// How much wider a key is for its action's icon.
fn icon_room(text: &str) -> f32 {
    if winamp_ui::chrome_on() && action_icon(text).is_some() {
        20.0
    } else {
        0.0
    }
}

/// What's written on a Hardware key: amber on one that's on, else light grey.
pub(crate) fn key_ink(on: bool) -> Color32 {
    if on {
        crate::styles::amber()
    } else {
        Color32::from_gray(214)
    }
}

/// A rounded rectangle filled from `top` at its top to `bot` at its foot.
pub(crate) fn grad_rect(p: &egui::Painter, r: Rect, rad: f32, top: Color32, bot: Color32) {
    let rad = rad.min(r.height() / 2.0).min(r.width() / 2.0).max(0.0);
    let col = |y: f32| top.lerp_to_gamma(bot, ((y - r.min.y) / r.height().max(1.0)).clamp(0.0, 1.0));
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.center(), col(r.center().y));
    let corners = [
        (Pos2::new(r.max.x - rad, r.min.y + rad), -90.0f32),
        (Pos2::new(r.max.x - rad, r.max.y - rad), 0.0),
        (Pos2::new(r.min.x + rad, r.max.y - rad), 90.0),
        (Pos2::new(r.min.x + rad, r.min.y + rad), 180.0),
    ];
    const K: usize = 4;
    for (c, a0) in corners {
        for j in 0..=K {
            let a = (a0 + 90.0 * j as f32 / K as f32).to_radians();
            let q = c + Vec2::new(a.cos(), a.sin()) * rad;
            m.colored_vertex(q, col(q.y));
        }
    }
    let n = (m.vertices.len() - 1) as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(m);
}

/// A small light that's on (the Hardware style), with a soft glow round it.
pub(crate) fn led(p: &egui::Painter, c: Pos2) {
    if crate::studio::on() {
        crate::studio::light(p, c, true, crate::studio::ink());
        return;
    }
    let a = pal().accent;
    p.circle_filled(c, 5.0, a.gamma_multiply(0.18));
    p.circle_filled(c, 2.4, a);
}

/// A small chevron pointing down (a dropdown's mark), centred on `c`.
pub(crate) fn chevron(p: &egui::Painter, c: Pos2, s: f32, col: Color32) {
    let pts = vec![c + Vec2::new(-s, -s * 0.5), c + Vec2::new(0.0, s * 0.5), c + Vec2::new(s, -s * 0.5)];
    p.add(egui::Shape::line(pts, Stroke::new(1.5_f32, col)));
}

/// Rectangle with its four corners cut off by `n` (a pixel-art "rounded" box).
pub(crate) fn notch_fill(p: &egui::Painter, r: Rect, n: f32, c: Color32) {
    fill_rect(p, Rect::from_min_max(Pos2::new(r.min.x + n, r.min.y), Pos2::new(r.max.x - n, r.max.y)), c);
    fill_rect(p, Rect::from_min_max(Pos2::new(r.min.x, r.min.y + n), Pos2::new(r.max.x, r.max.y - n)), c);
}

// ------------------------------------------------------- window frames
// Every window is a panel (main.rs's panel_frame) whose margins hold its frame: FRAME_SIDE on the sides and foot,
// FRAME_TOP over it for the title strip. `inner` below is always the panel's own rect, inside those margins.

/// The frame's width at a window's sides and foot.
pub(crate) const FRAME_SIDE: f32 = 14.0;
/// The panel's top margin, where the title strip goes.
pub(crate) const FRAME_TOP: f32 = 30.0;
/// The title strip under a worn skin: taller, so its title bar keeps a band free for the window's controls.
pub(crate) const SKIN_TITLE_H: f32 = 42.0;
/// The room every window keeps between its frame and anything on its page (lists, waveforms, boxes), all round.
pub(crate) const PAGE_PAD: f32 = 12.0;

/// The title strip's height.
pub(crate) fn title_h() -> f32 {
    if winamp_ui::chrome_on() {
        SKIN_TITLE_H
    } else {
        FRAME_TOP
    }
}

/// The whole window drawn round the panel `inner`, frame and all.
pub(crate) fn frame_outer(inner: Rect) -> Rect {
    Rect::from_min_max(inner.min - Vec2::new(FRAME_SIDE, FRAME_TOP), inner.max + Vec2::splat(FRAME_SIDE))
}

/// The window's body inside its frame: the panel, less what a taller title strip takes from its top.
pub(crate) fn frame_body(inner: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(inner.min.x, inner.min.y + title_h() - FRAME_TOP), inner.max)
}

/// Where a window's page goes: its body, PAGE_PAD in from the frame on every side.
pub(crate) fn page_rect(inner: Rect) -> Rect {
    frame_body(inner).shrink(PAGE_PAD)
}

/// A Ui for a window's page (top down, in page_rect). The panel's Ui still holds the title strip's controls.
pub(crate) fn page_ui(ui: &mut egui::Ui, inner: Rect) -> egui::Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(page_rect(inner)).layout(egui::Layout::top_down(Align::Min)))
}

/// The title strip's band for controls: (its centre, the tallest control it takes). Under a skin, the free band of
/// the skin's title bar less an equal gap above and below; Backline's own frames centre them on the window's name.
pub(crate) fn title_band(inner: Rect) -> (f32, f32) {
    let outer = frame_outer(inner);
    if winamp_ui::chrome_on() {
        let strip = Rect::from_min_max(outer.min, Pos2::new(outer.max.x, outer.min.y + title_h()));
        // (Backline's looks: the bar's own middle line, as the window's name has)
        if winamp_ui::flat_frame().is_some() {
            return (winamp_ui::bar_mid(strip), winamp_ui::bar_room(strip));
        }
        let band = winamp_ui::title_band_rect(strip, FRAME_SIDE);
        (band.center().y, band.height() - 2.0 * winamp_ui::TITLE_GAP)
    } else {
        (outer.min.y + 12.0, 24.0)
    }
}

/// Where title-strip controls end on the right: in line with the page's right edge, clear of the frame.
pub(crate) fn title_right(inner: Rect) -> f32 {
    inner.max.x - PAGE_PAD
}

/// The rect for a control `w` wide and `h` tall (less, if the strip's band is lower) in a window's title strip,
/// its right end at `right` (title_right for the first): vertically centred in the band, an equal gap above and
/// below. Every control in a title strip is placed with this.
pub(crate) fn title_slot(inner: Rect, right: f32, w: f32, h: f32) -> Rect {
    let (cy, room) = title_band(inner);
    let h = h.min(room);
    let r = Rect::from_min_size(Pos2::new(right - w, cy - h / 2.0), Vec2::new(w, h));
    // (the window's name keeps clear of the strip's controls)
    winamp_ui::note_strip_control(frame_outer(inner), r.min.x);
    r
}

/// Black window frame with beige trim, title tab and beige body at `inner`; square, with stepped corners.
pub(crate) fn window_deco(ui: &egui::Ui, inner: Rect, title: &str) {
    let p = ui.painter();
    let u = thick(2.0);
    let outer = frame_outer(inner);
    tour::note(title, outer);
    // (the title strip moves the window when it's the app's title bar; the strip's own controls, drawn after, win)
    crate::app_bar_strip(
        ui,
        Rect::from_min_max(outer.min, Pos2::new(outer.max.x, frame_body(inner).min.y)),
        ui.id().with(("app_bar", title)),
    );
    // a worn Winamp skin dresses every window in its own frame
    if winamp_ui::draw_frame(p, outer, frame_body(inner), title) {
        return;
    }
    notch_fill(p, outer, u * 3.0, Color32::BLACK);
    notch_fill(p, outer.shrink(u * 1.5), u * 2.0, pal().accent);
    notch_fill(p, outer.shrink(u * 2.5), u * 2.0, Color32::BLACK);
    notch_fill(p, outer.shrink(u * 3.5), u, pal().groove);
    notch_fill(p, outer.shrink(u * 4.0), u, Color32::BLACK);
    // title tab (with a little pixel icon for the section)
    let label = title.to_string();
    let cy = outer.min.y + 12.0;
    let icon: Option<&[&str]> = match title.split(' ').next().unwrap_or("") {
        "LIBRARY" => Some(&WIN_LIBRARY),
        "QUEUE" => Some(&WIN_QUEUE),
        "LEAD" => Some(&WIN_SHEET),
        "PRACTICE" => Some(&WIN_PRACTICE),
        "PLAYER" => Some(&MARK),
        _ => None,
    };
    let iw = if icon.is_some() { 26.0 } else { 0.0 };
    let tw = (text_w(&label, 2.0) + 28.0 + iw).min(outer.width() - 80.0).max(60.0);
    // left-aligned tab with chamfered top corners, sitting on the frame edge
    let tab = Rect::from_min_size(Pos2::new(outer.min.x + 22.0, cy - 11.0), Vec2::new(tw, 22.0));
    notch_fill(p, tab.expand(3.0), u * 2.0, Color32::BLACK);
    notch_fill(p, tab, u * 1.5, pal().edge);
    ptext_fit(p, tab.center() + Vec2::new(iw / 2.0, 0.0), Align::Center, &label, 2.0, tw - 12.0 - iw, pal().accent);
    if let Some(rows) = icon {
        let o = Pos2::new((tab.min.x + 9.0).round(), (cy - rows.len() as f32).round());
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                // 'o' pixels get a mid tone between tab text and tab fill so they never vanish on any skin
                let col = match ch {
                    '#' => pal().accent,
                    'o' => pal().accent.lerp_to_gamma(pal().edge, 0.4),
                    _ => continue,
                };
                fill_rect(p, Rect::from_min_size(o + Vec2::new(x as f32 * 2.0, y as f32 * 2.0), Vec2::splat(2.0)), col);
            }
        }
    }
    // body
    fill_rect(p, inner.expand(2.0), pal().edge);
    fill_rect(p, inner, pal().panel);
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))] // (the phone app's)
pub(crate) const SEGS: [(f32, f32, f32, f32); 7] = [
    (1.0, 0.0, 6.0, 2.0),  // a
    (6.0, 1.0, 2.0, 6.0),  // b
    (6.0, 7.0, 2.0, 6.0),  // c
    (1.0, 12.0, 6.0, 2.0), // d
    (0.0, 7.0, 2.0, 6.0),  // e
    (0.0, 1.0, 2.0, 6.0),  // f
    (1.0, 6.0, 6.0, 2.0),  // g
];

#[cfg_attr(not(target_os = "android"), allow(dead_code))] // (the phone app's)
pub(crate) fn seg_mask(d: u32) -> [u8; 7] {
    match d {
        0 => [1, 1, 1, 1, 1, 1, 0],
        1 => [0, 1, 1, 0, 0, 0, 0],
        2 => [1, 1, 0, 1, 1, 0, 1],
        3 => [1, 1, 1, 1, 0, 0, 1],
        4 => [0, 1, 1, 0, 0, 1, 1],
        5 => [1, 0, 1, 1, 0, 1, 1],
        6 => [1, 0, 1, 1, 1, 1, 1],
        7 => [1, 1, 1, 0, 0, 0, 0],
        8 => [1, 1, 1, 1, 1, 1, 1],
        _ => [1, 1, 1, 1, 0, 1, 1],
    }
}

/// Seven-segment LCD digit with faint unlit segments.
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // (the phone app's)
pub(crate) fn seg_digit(p: &egui::Painter, o: Pos2, k: f32, d: u32, lit: bool) {
    let m = seg_mask(d);
    for (i, (x, y, w, h)) in SEGS.iter().enumerate() {
        let r = Rect::from_min_size(o + Vec2::new(x * k, y * k), Vec2::new(w * k, h * k));
        fill_rect(p, r, pal().display_ghost);
        if lit && m[i] == 1 {
            fill_rect(p, r, pal().ink);
        }
    }
}

/// Filled disc built from square pixels of size `u` (pixel-art circle).
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // (the phone app's)
pub(crate) fn pix_disc(p: &egui::Painter, c: Pos2, r: f32, u: f32, col: Color32) {
    let n = (r / u).round() as i32;
    for k in -n..n {
        let y = (k as f32 + 0.5) * u;
        let hw = ((r * r - y * y).max(0.0)).sqrt();
        let hw = (hw / u).round() * u;
        if hw > 0.0 {
            fill_rect(
                p,
                Rect::from_min_max(Pos2::new(c.x - hw, c.y + k as f32 * u), Pos2::new(c.x + hw, c.y + (k + 1) as f32 * u)),
                col,
            );
        }
    }
}

/// Round transport button drawn in big pixels, with a pixel icon and a pixel shine.
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // (the phone app's)
pub(crate) fn round_btn(ui: &egui::Ui, center: Pos2, radius: f32, icon: &[&str], px: f32, id: &str) -> egui::Response {
    let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    let resp = ui.interact(rect, ui.id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let down = resp.is_pointer_button_down_on();
    let u = thick((radius / 9.0).round().max(2.0));
    let off = if down { u } else { 0.0 };
    let p = ui.painter();
    let face = if resp.hovered() { pal().btn_hi } else { pal().btn_face };
    pix_disc(p, center, radius, u, Color32::BLACK);
    pix_disc(p, center + Vec2::new(0.0, off), radius - u, u, face);
    if !down {
        // lower edge shade, then the shine
        pix_disc(p, center + Vec2::new(0.0, u * 0.5), radius - u * 2.0, u, face);
        pix_disc(
            p,
            center + Vec2::new(-radius * 0.3, -radius * 0.34),
            radius * 0.3,
            u,
            Color32::from_rgba_unmultiplied(255, 255, 225, 70),
        );
    }
    let px = px.floor().max(1.0);
    let o = Pos2::new(snap(center.x - 3.5 * px), snap(center.y - 3.5 * px + off));
    pixmap(p, o, px, icon, Color32::from_rgb(34, 32, 16));
    resp
}

/// A little pixel gem with a tide line through it.
pub(crate) fn logo_mark(p: &egui::Painter, origin: Pos2, px: f32) {
    for (y, row) in MARK.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let col = match ch {
                '#' => pal().ink,
                'o' => pal().ink2,
                _ => continue,
            };
            fill_rect(p, Rect::from_min_size(origin + Vec2::new(x as f32 * px, y as f32 * px), Vec2::splat(px)), col);
        }
    }
}

/// Logo strip at the top of the library window (its words in the skin's font when a skin is worn).
pub(crate) fn logo(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    let p = ui.painter();
    inset(p, rect, pal().display);
    logo_mark(p, Pos2::new(rect.min.x + 12.0, rect.center().y - 13.5), 3.0);
    let (tsz, ty, gy) = (3.0, -8.0, 13.0);
    ptext(p, Pos2::new(rect.min.x + 50.0, rect.center().y + ty), Align::Min, "BACKLINE", tsz, pal().ink);
    let tag =
        if practice_tools() { "A RETRO PLAYER FOR TIDAL AND MORE - MADE FOR PRACTICE" } else { "A RETRO PLAYER FOR TIDAL AND MORE" };
    let version = if update::build() > 0 { format!("{} .{}", version(), update::build()) } else { version().to_string() };
    // the tagline stops short of the version number, whatever the font's width
    let vw = text_w(&version, 1.0);
    let tag_w = rect.width() - 51.0 - vw - 24.0;
    ptext_fit(p, Pos2::new(rect.min.x + 51.0, rect.center().y + gy), Align::Min, tag, 1.0, tag_w, pal().ink2);
    ptext(p, Pos2::new(rect.max.x - 10.0, rect.center().y + gy), Align::Max, &version, 1.0, pal().dim);
}

/// Folder-style tabs with a baseline; the open tab joins the panel below. Returns the clicked tab.
/// Tabs as one joined strip of segments (a skin worn): the one you are on pressed in and lit. "|" in `items`
/// starts a new strip beside the last. Returns the clicked one.
pub(crate) fn segments(ui: &mut egui::Ui, items: &[&str], cur: usize) -> Option<usize> {
    segments_tips(ui, items, cur, &[])
}

/// `segments`, each with a hover hint from `tips` (by the same place in the list; empty for none).
pub(crate) fn segments_tips(ui: &mut egui::Ui, items: &[&str], cur: usize, tips: &[String]) -> Option<usize> {
    let h = bh();
    let px = ctl_px();
    let pad = 24.0;
    let gap = 10.0;
    let tw = |t: &str| winamp_ui::as_title(|| text_w(t, px));
    // (the brand's name, spelled as a word among the others)
    let items: Vec<&str> = items.iter().map(|s| if *s == "BACKLINE" { "Backline" } else { *s }).collect();
    let items = &items[..];
    let width = ui.available_width() - 4.0;
    // the tabs at full size, onto as many rows as they need (never squeezed to unreadable): each row its own strip
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0.0;
    for (i, name) in items.iter().enumerate() {
        if *name == "|" {
            used += gap;
            continue;
        }
        let w = tw(name) + pad;
        // (a strip may tighten a little before a tab goes onto the next row)
        if used + w > width / 0.86 && !rows.last().unwrap().is_empty() {
            rows.push(Vec::new());
            used = 0.0;
        }
        rows.last_mut().unwrap().push(i);
        used += w;
    }
    let n_rows = rows.len() as f32;
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (h + 4.0) * n_rows + 2.0), Sense::hover());
    let p = ui.painter().clone();
    let mut hit = None;
    // each run between bars in the list: its tabs, side by side
    let mut runs: Vec<Vec<(usize, Rect)>> = Vec::new();
    for (ri, list) in rows.iter().enumerate() {
        let y = area.min.y + 3.0 + ri as f32 * (h + 4.0);
        let mut x = area.min.x + 2.0;
        let row_w: f32 = list.iter().map(|i| tw(items[*i]) + pad).sum::<f32>()
            + gap * list.windows(2).filter(|p| items[p[0] + 1..p[1]].contains(&"|")).count() as f32;
        let k = (width / row_w).min(1.0);
        let mut prev: Option<usize> = None;
        runs.push(Vec::new());
        for &i in list {
            // a bar in the list between this one and the one before: a new strip
            if prev.is_some_and(|p| items[p + 1..i].contains(&"|")) {
                x += gap * k;
                runs.push(Vec::new());
            }
            let w = (tw(items[i]) + pad) * k;
            if let Some(run) = runs.last_mut() {
                run.push((i, Rect::from_min_max(Pos2::new(x, y), Pos2::new(x + w, y + h))));
            }
            x += w;
            prev = Some(i);
        }
    }
    // each run a pick-one track (style sheet 14): the tinted track, the one you're on raised inside it
    let studio = crate::studio::on();
    let hw = hardware() && !studio;
    let rad = key_rad();
    for run in runs.iter().filter(|r| !r.is_empty()) {
        let all = run.iter().fold(run[0].1, |a, (_, r)| a.union(*r));
        p.rect_filled(all, rad + if studio { 0.0 } else { 2.0 }, ground().lerp_to_gamma(key_ink_col(), 0.09));
        for (i, r) in run.iter() {
            let resp =
                ui.interact(*r, ui.id().with(("seg", *i, items[*i])), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = match tips.get(*i) {
                Some(t) if !t.is_empty() => resp.tip(t),
                _ => resp,
            };
            let on = *i == cur;
            let part = StripPart { r: *r, on, hover: resp.hovered(), down: resp.is_pointer_button_down_on(), value: false, slot: None };
            if let Some(sh) = piece_in_track(&part, rad, studio, hw) {
                p.extend(sh);
            }
            winamp_ui::as_title(|| ui_text(&p, r.center(), Align::Center, items[*i], px, r.width() - 8.0, track_text(on, resp.hovered())));
            if resp.clicked() {
                hit = Some(*i);
            }
        }
    }
    hit
}

/// A small switch of views, side by side in one fine outline: each a line icon by name (`vicon::named`), or its
/// words when the name starts with "=" ("=2-5-1"); the one showing filled in. Each says its name on hover (`tips`).
/// Returns the one clicked.
pub(crate) fn icon_switch(ui: &mut egui::Ui, items: &[&str], cur: usize, tips: &[&str]) -> Option<usize> {
    let h = bh() - 2.0;
    let ws: Vec<f32> = items.iter().map(|it| it.strip_prefix('=').map_or(h + 4.0, |t| text_w(t, 1.75) + 16.0)).collect();
    let (row, _) = ui.allocate_exact_size(Vec2::new(ws.iter().sum::<f32>(), h), Sense::hover());
    let p = ui.painter().clone();
    let studio = crate::studio::on();
    let hw = hardware() && !studio;
    let rad = key_rad();
    // a pick-one track (style sheet 14): the one showing raised inside it
    p.rect_filled(row, rad + if studio { 0.0 } else { 2.0 }, ground().lerp_to_gamma(key_ink_col(), 0.09));
    let mut x = row.min.x;
    let mut hit = None;
    for (i, it) in items.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, row.min.y), Vec2::new(ws[i], h));
        x += ws[i];
        let resp = ui.interact(r, ui.id().with(("iswitch", items.join("|"), i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = match tips.get(i) {
            Some(t) if !t.is_empty() => resp.tip(t),
            _ => resp,
        };
        let on = i == cur;
        let part = StripPart { r, on, hover: resp.hovered(), down: resp.is_pointer_button_down_on(), value: false, slot: None };
        if let Some(sh) = piece_in_track(&part, rad, studio, hw) {
            p.extend(sh);
        }
        let col = track_text(on, resp.hovered());
        match it.strip_prefix('=') {
            Some(t) => {
                font::keep_caps(|| ptext(&p, r.center(), Align::Center, t, 1.75, col));
            }
            None => crate::vicon::named(&p, Rect::from_center_size(r.center(), Vec2::splat(h * 0.52)), it, col),
        }
        if resp.clicked() {
            hit = Some(i);
        }
    }
    hit
}

/// A bare line icon (`vicon::named`) as a button: no box, a soft shade under the pointer; its name on hover.
pub(crate) fn line_icon_btn(ui: &mut egui::Ui, icon: &str, tip: &str) -> egui::Response {
    let h = bh();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(h + 2.0, h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    quiet_h(ui.painter(), r, resp.is_pointer_button_down_on(), resp.hovered());
    let col = if resp.hovered() { pal().ink } else { pal().ink2 };
    crate::vicon::named(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(h * 0.58)), icon, col);
    resp
}

pub(crate) fn tab_row(ui: &mut egui::Ui, items: &[&str], cur: usize) -> Option<usize> {
    tab_row_tips(ui, items, cur, &[])
}

/// `tab_row`, each tab with a hover hint from `tips` (by the same place in the list; empty for none).
pub(crate) fn tab_row_tips(ui: &mut egui::Ui, items: &[&str], cur: usize, tips: &[String]) -> Option<usize> {
    if winamp_ui::chrome_on() {
        return segments_tips(ui, items, cur, tips);
    }
    font::keep_caps(|| {
        let h = 26.0 * font::ui_scale();
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h + 6.0), Sense::hover());
        let t = thick(2.0);
        let base = row.max.y - 4.0;
        fill_rect(ui.painter(), Rect::from_min_max(Pos2::new(row.min.x, base), Pos2::new(row.max.x, base + t)), pal().edge);
        let (mut x, mut hit) = (row.min.x + 4.0, None);
        // too many tabs for the width: tighten the padding first, then squeeze them evenly (the text shrinks to fit)
        let avail = (row.width() - 8.0).max(60.0);
        let gaps = 3.0 * items.len().saturating_sub(1) as f32;
        let total = |pad: f32| items.iter().map(|n| text_w(n, 2.0) + pad).sum::<f32>() + gaps;
        let mut pad = 24.0;
        while pad > 10.0 && total(pad) > avail {
            pad -= 2.0;
        }
        let shrink = (avail / total(pad)).min(1.0);
        for (i, name) in items.iter().enumerate() {
            let w = (text_w(name, 2.0) + pad) * shrink;
            let on = i == cur;
            let r = Rect::from_min_max(
                Pos2::new(x, if on { row.min.y } else { row.min.y + 5.0 }),
                Pos2::new(x + w, base + if on { t } else { 0.0 }),
            );
            let resp = ui
                .interact(r, ui.id().with(("tab", items.join("|"), i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = match tips.get(i) {
                Some(t) if !t.is_empty() => resp.tip(t),
                _ => resp,
            };
            let p = ui.painter();
            // in the skin's colours (a piece of its title bar would bring its stripes through the words)
            {
                fill_rect(
                    p,
                    r,
                    if on {
                        pal().panel_lt
                    } else if resp.hovered() {
                        pal().panel_hover
                    } else {
                        pal().panel_dk
                    },
                );
                fill_rect(p, Rect::from_min_size(r.min, Vec2::new(r.width(), t)), pal().edge);
                fill_rect(p, Rect::from_min_size(r.min, Vec2::new(t, r.height())), pal().edge);
                fill_rect(p, Rect::from_min_size(Pos2::new(r.max.x - t, r.min.y), Vec2::new(t, r.height())), pal().edge);
                // chipped top corners
                fill_rect(p, Rect::from_min_size(r.min, Vec2::splat(t)), pal().panel);
                fill_rect(p, Rect::from_min_size(Pos2::new(r.max.x - t, r.min.y), Vec2::splat(t)), pal().panel);
            }
            ui_text(
                p,
                Pos2::new(r.center().x, r.min.y + (base - r.min.y) / 2.0 + 1.0),
                Align::Center,
                name,
                2.0,
                w - 8.0,
                if on { pal().ink } else { pal().ink2 },
            );
            if resp.clicked() {
                hit = Some(i);
            }
            x += w + 3.0;
        }
        hit
    })
}

/// Small pixel check box with a label. Returns the click.
pub(crate) fn check_box(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let px = ctl_px();
    let w = text_w(text, px) + 30.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::click());
    let b = Rect::from_center_size(Pos2::new(rect.min.x + 11.0, rect.center().y), Vec2::splat(16.0));
    inset(ui.painter(), b, pal().display);
    if on {
        pixmap(ui.painter(), Pos2::new(b.min.x + 3.0, b.min.y + 4.0), 2.0, &CHECK[..], pal().ink);
    }
    ptext(
        ui.painter(),
        Pos2::new(rect.min.x + 26.0, rect.center().y),
        Align::Min,
        text,
        px,
        if resp.hovered() { pal().ink } else { pal().ink2 },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn retro_btn_w(ui: &mut egui::Ui, text: &str, w: f32, active: bool) -> egui::Response {
    let px = ctl_px();
    // (its words measured as they're drawn: in the controls' face)
    let w = (w * font::ui_scale()).max(winamp_ui::as_title(|| text_w(text, px)) + 16.0 + icon_room(text));
    // (never wider than the row it's in: on a narrow page it shrinks and its words are fitted, never off the edge)
    let w = w.min(ui.max_rect().width().max(40.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::click());
    let down = resp.is_pointer_button_down_on() || active;
    if winamp_ui::chrome_on() {
        // each look's own key (style sheet 13), the accent filling it while it's the one picked
        let held = resp.is_pointer_button_down_on();
        key_face(ui.painter(), rect, active, held, resp.hovered());
        let dy = if held && hardware() && !crate::studio::on() { 1.0 } else { 0.0 };
        let col = if in_track() { track_text(active, resp.hovered()) } else { key_text(active) };
        let p = ui.painter();
        match action_icon(text) {
            // a common action: its line icon before the words (style sheet 14), the two centred together
            Some(ic) => {
                let tw = winamp_ui::as_title(|| text_w(text, px)).min(rect.width() - 30.0);
                let x0 = (rect.center().x - (20.0 + tw) / 2.0).max(rect.min.x + 6.0);
                let c = Pos2::new(x0 + 7.0, rect.center().y + dy);
                crate::vicon::named(p, Rect::from_center_size(c, Vec2::splat(14.0)), ic, col);
                winamp_ui::as_title(|| ui_text(p, Pos2::new(x0 + 20.0, rect.center().y + dy), Align::Min, text, px, rect.max.x - x0 - 24.0, col));
            }
            None => {
                winamp_ui::as_title(|| ui_text(p, rect.center() + Vec2::new(0.0, dy), Align::Center, text, px, rect.width() - 8.0, col));
            }
        }
        return resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    raised_h(ui.painter(), rect, down, resp.hovered());
    let dy = if down { 1.0 } else { 0.0 };
    winamp_ui::as_title(|| {
        ui_text(ui.painter(), rect.center() + Vec2::new(0.0, dy), Align::Center, text, 2.0, rect.width() - 8.0, pal().ink)
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Button sized to its label.
pub(crate) fn retro_btn(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let w = (winamp_ui::as_title(|| text_w(text, ctl_px())) + 32.0 + icon_room(text)).max(48.0);
    retro_btn_w(ui, text, w, active)
}

/// `retro_btn` as wide as the widest of the words it can show (`faces`), so switching between them moves nothing
/// beside it.
pub(crate) fn retro_btn_fit(ui: &mut egui::Ui, text: &str, faces: &[&str], active: bool) -> egui::Response {
    let w = faces.iter().chain(std::iter::once(&text)).map(|t| winamp_ui::as_title(|| text_w(t, ctl_px())) + 32.0 + icon_room(t)).fold(48.0, f32::max);
    retro_btn_w(ui, text, w, active)
}

/// A heading in small spaced capitals with an accent line under it (a skin worn): `px` the text size. Returns how
/// wide it came out.
/// How wide `spaced_caps` draws `text`.
fn spaced_caps_w(text: &str, px: f32) -> f32 {
    font::keep_caps(|| {
        let up = text.to_uppercase();
        let n = up.chars().count() as f32;
        up.chars().map(|c| text_w(&c.to_string(), px)).sum::<f32>() + 1.6 * px * (n - 1.0).max(0.0)
    })
}

/// `spaced_caps` in no more than `max_w`: smaller first (down to two thirds), then cut with "...".
pub(crate) fn spaced_caps_fit(p: &egui::Painter, at: Pos2, text: &str, px: f32, max_w: f32, col: Color32) -> f32 {
    let w = spaced_caps_w(text, px);
    if w <= max_w {
        return spaced_caps(p, at, text, px, col);
    }
    let k = (px * max_w / w).max(px * 0.66);
    if spaced_caps_w(text, k) <= max_w {
        return spaced_caps(p, at, text, k, col);
    }
    let mut t: Vec<char> = text.chars().collect();
    while t.len() > 1 && spaced_caps_w(&format!("{}...", t.iter().collect::<String>().trim_end()), k) > max_w {
        t.pop();
    }
    spaced_caps(p, at, &format!("{}...", t.iter().collect::<String>().trim_end()), k, col)
}

pub(crate) fn spaced_caps(p: &egui::Painter, at: Pos2, text: &str, px: f32, col: Color32) -> f32 {
    font::keep_caps(|| {
        let up = text.to_uppercase();
        let gap = 1.6 * px;
        let mut x = at.x;
        for ch in up.chars() {
            let s = ch.to_string();
            // drawn twice, a hair apart: a little weight, as a bold face would
            ptext(p, Pos2::new(x, at.y), Align::Min, &s, px, col);
            let w = ptext(p, Pos2::new(x + 0.6, at.y), Align::Min, &s, px, col);
            x += w + gap;
        }
        let w = (x - gap - at.x).max(0.0);
        p.rect_filled(Rect::from_min_size(Pos2::new(at.x, at.y + 5.0 * px + 4.0), Vec2::new(w, 2.0)), 0.0, pal().bar_txt);
        w
    })
}

pub(crate) fn section_header(ui: &mut egui::Ui, text: &str) {
    if winamp_ui::chrome_on() {
        ui.add_space(8.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        spaced_caps_fit(ui.painter(), Pos2::new(rect.min.x + 4.0, rect.min.y + 9.0), text, 1.4, rect.width() - 8.0, pal().ink);
        return;
    }
    font::keep_caps(|| {
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
        fill_rect(ui.painter(), rect, pal().edge);
        ui_text(
            ui.painter(),
            Pos2::new(rect.min.x + 8.0, rect.center().y),
            Align::Min,
            text,
            2.0,
            rect.width() - 16.0,
            pal().accent,
        );
    })
}

/// Thin sub-heading bar used inside the queue.
pub(crate) fn mini_header(ui: &mut egui::Ui, text: &str) {
    font::keep_caps(|| {
        let w = ui.available_width();
        let probe = Rect::from_min_size(ui.cursor().min, Vec2::new(w, HEAD_H));
        if !ui.is_rect_visible(probe) {
            ui.allocate_space(Vec2::new(w, HEAD_H));
            return;
        }
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, HEAD_H), Sense::hover());
        if winamp_ui::chrome_on() {
            spaced_caps(ui.painter(), Pos2::new(rect.min.x + 4.0, rect.min.y + 4.0), text, 1.1, pal().ink2);
            return;
        }
        fill_rect(ui.painter(), rect, pal().groove);
        ptext(ui.painter(), Pos2::new(rect.min.x + 8.0, rect.center().y), Align::Min, text, 1.0, pal().bar_txt);
    })
}

/// One piece of text in a list row: the skin's playlist font when a Winamp skin is on, Backline's pixel font
/// otherwise; cut to fit `max_w`. Returns how wide it came out.
/// How wide `row_text` writes `text`, before any cut.
pub(crate) fn row_text_w(p: &egui::Painter, text: &str) -> f32 {
    if winamp_ui::chrome_on() {
        p.layout_no_wrap(text.to_string(), egui::FontId::proportional((ROW_H * 0.62 * font::ui_scale()).max(11.0)), Color32::WHITE).size().x
    } else {
        text_w(text, 2.0)
    }
}

pub(crate) fn row_text(p: &egui::Painter, pos: Pos2, align: Align, text: &str, max_w: f32, col: Color32) -> f32 {
    if winamp_ui::chrome_on() {
        // smooth text (Inter), cut with "..." to fit
        let font = egui::FontId::proportional((ROW_H * 0.62 * font::ui_scale()).max(11.0));
        let fits = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), col).size().x <= max_w;
        let mut s = text.to_string();
        if !fits(&s) {
            while !s.is_empty() && !fits(&format!("{}...", s)) {
                s.pop();
            }
            s = format!("{}...", s.trim_end());
        }
        let g = p.layout_no_wrap(s, font, col);
        let w = g.size().x;
        let x = match align {
            Align::Min => pos.x,
            Align::Center => pos.x - w / 2.0,
            Align::Max => pos.x - w,
        };
        p.galley(Pos2::new(x, pos.y - g.size().y / 2.0), g, col);
        w
    } else {
        ptext(p, pos, align, &fit(text, 2.0, max_w), 2.0, col)
    }
}

/// Retro-styled entry for right-click menus. Returns true when clicked.
pub(crate) fn menu_item(ui: &mut egui::Ui, text: &str) -> bool {
    let sc = font::ui_scale();
    let w = (text_w(text, 2.0) + 28.0 * sc).max(150.0 * sc);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0 * sc), Sense::click());
    if resp.hovered() {
        fill_rect(ui.painter(), rect, pal().sel);
    }
    // (a control: Title Case, as buttons and tabs are)
    winamp_ui::as_title(|| ptext(ui.painter(), Pos2::new(rect.min.x + 10.0, rect.center().y), Align::Min, text, 2.0, pal().ink));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A choice in a menu, ticked when it's the one in use (`menu_item`'s look). True when clicked.
pub(crate) fn menu_pick(ui: &mut egui::Ui, text: &str, on: bool) -> bool {
    let sc = font::ui_scale();
    let w = (text_w(text, 2.0) + 44.0 * sc).max(150.0 * sc);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0 * sc), Sense::click());
    if resp.hovered() {
        fill_rect(ui.painter(), rect, pal().sel);
    }
    if on {
        let (x, y, s) = (rect.min.x + 10.0 * sc, rect.center().y, 4.0 * sc);
        let stroke = Stroke::new(1.6 * sc, pal().ink);
        ui.painter().line_segment([Pos2::new(x, y), Pos2::new(x + s * 0.8, y + s)], stroke);
        ui.painter().line_segment([Pos2::new(x + s * 0.8, y + s), Pos2::new(x + s * 2.2, y - s)], stroke);
    }
    ptext(ui.painter(), Pos2::new(rect.min.x + 26.0 * sc, rect.center().y), Align::Min, text, 2.0, pal().ink);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A row in a menu that folds its items open under it, for a long list where submenus popping out on hover would get
/// in the way of scrolling: `menu_item`'s look with an arrow, pointing right while shut and down while open. True when
/// clicked.
pub(crate) fn menu_fold(ui: &mut egui::Ui, text: &str, open: bool) -> bool {
    let sc = font::ui_scale();
    // (as wide as the list, so the arrows line up)
    let w = (text_w(text, 2.0) + 40.0 * sc).max(150.0 * sc).max(ui.available_width().min(600.0 * sc));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0 * sc), Sense::click());
    if resp.hovered() {
        fill_rect(ui.painter(), rect, pal().sel);
    }
    winamp_ui::as_title(|| ptext(ui.painter(), Pos2::new(rect.min.x + 10.0, rect.center().y), Align::Min, text, 2.0, pal().ink));
    let (c, s) = (Pos2::new(rect.max.x - 10.0 * sc, rect.center().y), 4.0 * sc);
    let pts = if open {
        vec![c + Vec2::new(-s, -s * 0.6), c + Vec2::new(s, -s * 0.6), c + Vec2::new(0.0, s * 0.6)]
    } else {
        vec![c + Vec2::new(-s * 0.6, -s), c + Vec2::new(s * 0.6, 0.0), c + Vec2::new(-s * 0.6, s)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, pal().ink, Stroke::NONE));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A row in a menu that opens a submenu, looking like `menu_item` (the same text and highlight) with an arrow.
/// egui's own submenu button does the opening; this draws over it.
pub(crate) fn sub_menu(ui: &mut egui::Ui, text: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    let sc = font::ui_scale();
    let w = (text_w(text, 2.0) + 40.0 * sc).max(150.0 * sc);
    ui.set_min_width(w);
    let r = ui.menu_button(egui::RichText::new(" ").size(16.0 * sc), add_contents).response;
    let rect = Rect::from_min_size(r.rect.min, Vec2::new(r.rect.width().max(w), r.rect.height()));
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if r.hovered() { pal().sel } else { ui.visuals().window_fill() });
    winamp_ui::as_title(|| ptext(p, Pos2::new(rect.min.x + 10.0, rect.center().y), Align::Min, text, 2.0, pal().ink));
    let (c, s) = (Pos2::new(rect.max.x - 10.0 * sc, rect.center().y), 4.0 * sc);
    p.add(egui::Shape::convex_polygon(
        vec![c + Vec2::new(-s * 0.6, -s), c + Vec2::new(s * 0.6, 0.0), c + Vec2::new(-s * 0.6, s)],
        pal().ink,
        Stroke::NONE,
    ));
}

/// Dropdown button: shows `name: current` with a small arrow; the list opens as an overlay
/// right under it (no layout change). Returns the index chosen this frame.
pub(crate) fn dropdown(ui: &mut egui::Ui, id: &str, title: &str, items: &[&str], sel: usize, min_w: f32) -> Option<usize> {
    dropdown_at(ui, id, title, items, sel, min_w, false)
}

/// One choice on a line of its own: its name, then a dropdown of the options. Returns the index chosen this frame.
pub(crate) fn choice_line(ui: &mut egui::Ui, id: &str, name: &str, items: &[&str], sel: usize, w: f32) -> Option<usize> {
    let mut out = None;
    ui.horizontal(|ui| {
        form_label(ui, name);
        // as wide as its longest option (so it doesn't jump about), never past the page; the text stays full size
        let widest = items.iter().map(|s| text_w(s, 2.0)).fold(0.0, f32::max) + 56.0;
        let room = (ui.available_width() - 4.0).max(120.0);
        out = dropdown_fixed(ui, id, items, sel, widest.max(w.min(widest)).min(room));
    });
    out
}

/// A choice stepped through, on a line of its own: its name, then < and > either side of a dropdown of the choices
/// (as wide as the longest, in what the line has left; the arrows go round). `tips`: the arrows' own. Returns the
/// one picked this frame.
pub(crate) fn step_line(ui: &mut egui::Ui, id: &str, name: &str, items: &[&str], sel: usize, tips: (&str, &str)) -> Option<usize> {
    let n = items.len().max(1);
    let sel = sel.min(n - 1);
    let mut out = None;
    ui.horizontal(|ui| {
        form_label(ui, name);
        if retro_btn_w(ui, "<", 34.0, false).tip(tips.0).clicked() {
            out = Some((sel + n - 1) % n);
        }
        let widest = items.iter().map(|s| text_w(s, 2.0)).fold(0.0, f32::max) + 56.0;
        let room = ui.available_width() - 34.0 - 2.0 * ui.spacing().item_spacing.x;
        if let Some(i) = dropdown_fixed(ui, id, items, sel, widest.min(room).max(100.0)) {
            out = Some(i);
        }
        if retro_btn_w(ui, ">", 34.0, false).tip(tips.1).clicked() {
            out = Some((sel + 1) % n);
        }
    });
    out
}

/// A dropdown of exactly `w` wide whatever it shows (a long choice is cut to fit), so what sits beside it stays put.
pub(crate) fn dropdown_fixed(ui: &mut egui::Ui, id: &str, items: &[&str], sel: usize, w: f32) -> Option<usize> {
    dropdown_at(ui, id, "", items, sel, w, true)
}

pub(crate) fn dropdown_at(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    items: &[&str],
    sel: usize,
    min_w: f32,
    fixed: bool,
) -> Option<usize> {
    dropdown_list(ui, id, title, items, sel, min_w, fixed, &[], &[], None)
}

/// A dropdown's list for a button drawn some other way (`resp`, over `rect`): a click opens or closes it, under the
/// button or above it, whichever has the room. Returns the item picked this frame.
pub(crate) fn list_popup(ui: &mut egui::Ui, id: &str, rect: Rect, resp: &egui::Response, items: &[&str], sel: usize) -> Option<usize> {
    dd_popup(ui, egui::Id::new(("dd", id)), rect, resp, rect.width(), items, sel, &[], &[])
}

/// Whether the list of the dropdown `id` is open.
pub(crate) fn list_open(ctx: &egui::Context, id: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new(("dd", id)))).unwrap_or(false)
}

/// `menu_list` at a set width `w`: a face too long for it is cut short with ...
pub(crate) fn menu_list_w(
    ui: &mut egui::Ui,
    id: &str,
    face: &str,
    items: &[&str],
    sel: usize,
    heads: &[(usize, &str)],
    w: f32,
) -> Option<usize> {
    dropdown_list(ui, id, "", items, sel, w, true, heads, &[], Some(face))
}

/// A dropdown whose list is in headed groups (`heads`: the item each group starts at, and its heading), each item
/// with a coloured dot before it when `dots` has one for it. Returns the index chosen this frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dropdown_grouped(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    items: &[&str],
    sel: usize,
    heads: &[(usize, &str)],
    dots: &[Color32],
) -> Option<usize> {
    dropdown_list(ui, id, title, items, sel, 0.0, false, heads, dots, None)
}

/// The room `crumb` keeps free past a path's step (Hardware and Studio draw a box round the whole path, a little
/// past its last step).
pub(crate) fn crumb_pad() -> f32 {
    if hardware() || crate::studio::on() {
        7.0
    } else {
        0.0
    }
}

/// How wide `crumb` draws a step reading `face` (`menu`: with a list, so a chevron after it) when there's room for
/// it whole.
pub(crate) fn crumb_w(face: &str, menu: bool) -> f32 {
    let extra = if menu { 26.0 } else { 12.0 };
    let tw = if hardware() { font::keep_caps(|| text_w(&face.to_uppercase(), 2.0)) } else { text_w(face, 2.0) };
    tw + extra
}

/// How wide `crumb_sep` is.
pub(crate) const CRUMB_SEP_W: f32 = 10.0;

/// One step of a page's path ("Theory", "Chords", "Chord Book"): plain words, all one size; the last one (`last`,
/// the page you're on) brighter and a little heavier. With `items`, a small chevron after it, and a click lists them
/// (in headed groups, `heads`) to go to one. Returns the one picked this frame.
pub(crate) fn crumb(
    ui: &mut egui::Ui,
    id: &str,
    face: &str,
    items: &[&str],
    sel: usize,
    heads: &[(usize, &str)],
    last: bool,
) -> Option<usize> {
    let menu = !items.is_empty();
    // (Hardware writes the path in capitals; a step longer than the room left in the row is cut with "...", so the
    // path never runs past the page on a narrow one)
    let extra = if menu { 26.0 } else { 12.0 };
    let room = (ui.available_width() - extra - crumb_pad()).max(30.0);
    let face_fit = if hardware() {
        font::keep_caps(|| font::fit(&face.to_uppercase(), 2.0, room))
    } else {
        font::fit(face, 2.0, room)
    };
    let face = face_fit.as_str();
    let tw = if hardware() { font::keep_caps(|| text_w(&face.to_uppercase(), 2.0)) } else { text_w(face, 2.0) };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + extra, bh()), Sense::click());
    let key = egui::Id::new(("dd", id));
    let open = menu && ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let hot = menu && resp.hovered();
    let resp = if menu { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    quiet_h(ui.painter(), rect, open || (menu && resp.is_pointer_button_down_on()), hot);
    let col = if last || open || hot { pal().ink } else { pal().ink2 };
    let at = Pos2::new(rect.min.x + 6.0, rect.center().y);
    if hardware() {
        // (the Hardware style: the whole path on one lit screen, `page_path` lays it under; the page brightest)
        let (amber, _) = crate::skin::hw_screen();
        let a = if last || open || hot { amber } else { amber.gamma_multiply(0.62) };
        font::keep_caps(|| {
            let up = face.to_uppercase();
            ptext(ui.painter(), at, Align::Min, &up, 2.0, a.gamma_multiply(0.3));
            ptext(ui.painter(), at + Vec2::new(0.4, 0.0), Align::Min, &up, 2.0, a);
        });
        if menu {
            chevron(ui.painter(), Pos2::new(at.x + text_w(&face.to_uppercase(), 2.0) + 9.0, rect.center().y + 1.0), 3.0, amber.gamma_multiply(0.6));
            return dd_popup(ui, key, rect, &resp, 0.0, items, sel, heads, &[]);
        }
        return None;
    }
    ptext(ui.painter(), at, Align::Min, face, 2.0, col);
    if last {
        // (the page you're on: the same words again a hair over, a little weight)
        ptext(ui.painter(), at + Vec2::new(0.5, 0.0), Align::Min, face, 2.0, col);
    }
    if !menu {
        return None;
    }
    chevron(ui.painter(), Pos2::new(at.x + tw + 9.0, rect.center().y + 1.0), 3.0, pal().ink2.gamma_multiply(0.8));
    dd_popup(ui, key, rect, &resp, 0.0, items, sel, heads, &[])
}

/// The mark between two steps of a page's path: a small chevron pointing on.
pub(crate) fn crumb_sep(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(CRUMB_SEP_W, bh()), Sense::hover());
    let (c, s) = (r.center(), 3.5);
    let pts = vec![c + Vec2::new(-s * 0.5, -s), c + Vec2::new(s * 0.5, 0.0), c + Vec2::new(-s * 0.5, s)];
    let col = if hardware() { crate::skin::hw_screen().0.gamma_multiply(0.5) } else { pal().ink2.gamma_multiply(0.7) };
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5_f32, col)));
}

#[allow(clippy::too_many_arguments)]
fn dropdown_list(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    items: &[&str],
    sel: usize,
    min_w: f32,
    fixed: bool,
    heads: &[(usize, &str)],
    dots: &[Color32],
    face: Option<&str>,
) -> Option<usize> {
    // (a button that always reads the same shows that, not the choice)
    let cur = face.unwrap_or_else(|| items.get(sel).copied().unwrap_or(""));
    // (a title in capitals reads as a word beside a choice in mixed case: "Input: Microphone", not "INPUT: Microphone")
    // (each half cased on its own: a mixed-case title would leave a choice in capitals as it is)
    let (title, cur) = if winamp_ui::chrome_on() {
        (winamp_ui::display_case(title).into_owned(), winamp_ui::display_case(cur).into_owned())
    } else {
        (title.to_string(), cur.to_string())
    };
    let text = if title.is_empty() { cur.clone() } else { format!("{}: {}", title, cur) };
    let chrome = winamp_ui::chrome_on();
    // (the choice a size up from the keys' words: style sheet 14)
    let px = ctl_px() + 0.15;
    // (a picker's name above it, the choice under: the owner's pick on style sheet 13)
    let named = chrome && !title.is_empty();
    let vw = |t: &str| winamp_ui::as_title(|| text_w(t, px));
    // (as wide as its words: with no box round it, more would only read as a gap)
    let natural = if chrome {
        let v = vw(&cur) + 28.0;
        if named {
            v.max(pick_name(None, Pos2::ZERO, &title, pal().dim) + 4.0)
        } else {
            v
        }
    } else {
        text_w(&text, 2.0) + 38.0
    };
    let w = if fixed { min_w } else { natural.max(min_w) };
    // (never wider than its whole row: a long choice is cut short below instead of pushing the page wider)
    let w = w.min(ui.max_rect().width().max(120.0));
    let h = if named { bh() + PICK_NAME_H } else { bh() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let key = egui::Id::new(("dd", id));
    let open = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let down = resp.is_pointer_button_down_on() || open;
    if chrome {
        // (too long for its room: cut short with ..., never shrunk to unreadable)
        let cut = |text: &str, room: f32| -> String {
            if vw(text) <= room {
                return text.to_string();
            }
            let mut c: Vec<char> = text.chars().collect();
            while !c.is_empty() && vw(&(c.iter().collect::<String>() + "...")) > room {
                c.pop();
            }
            c.iter().collect::<String>().trim_end().to_string() + "..."
        };
        let p = ui.painter();
        let x0 = rect.min.x + 2.0;
        if named {
            pick_name(Some(p), Pos2::new(x0, rect.min.y + PICK_NAME_H / 2.0), &title, pal().dim);
        }
        // the choice in the controls' face, a chevron at the far end and a hairline under the whole picker; the line
        // goes to the ink under the pointer or while the list is open
        let vr = Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - bh()), rect.max);
        let hot = down || resp.hovered();
        let v = cut(&cur, (vr.max.x - 20.0 - x0).max(10.0));
        winamp_ui::as_title(|| ptext(p, Pos2::new(x0, vr.center().y - 1.0), Align::Min, &v, px, pal().ink));
        chevron(p, Pos2::new(vr.max.x - 8.0, vr.center().y), 3.5, if hot { pal().ink } else { pal().ink2 });
        let y = vr.max.y - 3.5;
        let col = if hot { pal().ink } else if crate::studio::on() { pal().ink2 } else { key_line() };
        p.line_segment([Pos2::new(x0, y), Pos2::new(vr.max.x - 1.0, y)], Stroke::new(if open { 2.0_f32 } else { 1.0 }, col));
    } else {
        let cut = |text: &str, room: f32| -> String {
            if text_w(text, 2.0) <= room {
                return text.to_string();
            }
            let mut c: Vec<char> = text.chars().collect();
            while !c.is_empty() && text_w(&(c.iter().collect::<String>() + "..."), 2.0) > room {
                c.pop();
            }
            c.iter().collect::<String>().trim_end().to_string() + "..."
        };
        raised_h(ui.painter(), rect, down, resp.hovered());
        let dy = if down { 1.0 } else { 0.0 };
        let shown = cut(&text, w - 38.0);
        ptext(ui.painter(), Pos2::new(rect.min.x + 10.0, rect.center().y + dy), Align::Min, &shown, 2.0, pal().ink);
        pixmap(
            ui.painter(),
            Pos2::new(rect.max.x - 20.0, rect.center().y - 3.0 + dy),
            2.0,
            &["#######", ".#####.", "..###..", "...#..."],
            pal().ink,
        );
    }
    dd_popup(ui, key, rect, &resp, w, items, sel, heads, dots)
}

/// How tall a picker's name over it is (`dropdown`).
pub(crate) const PICK_NAME_H: f32 = 14.0;

/// A picker's name over it (style sheet 13): small capitals in the controls' face, a little apart so they read, never
/// pixel-tiny; centred on `at.y`. With no painter, only measured. Returns how wide.
pub(crate) fn pick_name(p: Option<&egui::Painter>, at: Pos2, text: &str, col: Color32) -> f32 {
    font::keep_caps(|| {
        winamp_ui::as_title(|| {
            let up = text.to_uppercase();
            let track = 1.2;
            let mut x = at.x;
            for ch in up.chars() {
                let s = ch.to_string();
                let w = match p {
                    Some(p) => ptext(p, Pos2::new(x, at.y), Align::Min, &s, 1.1, col),
                    None => text_w(&s, 1.1),
                };
                x += w + track;
            }
            (x - track - at.x).max(0.0)
        })
    })
}

/// A piece of a sentence of choices (`sentence`).
pub(crate) enum Bit {
    /// words, wrapping where they need to (spaces as written: ", played " keeps its comma on the word before)
    Words(String),
    /// a choice: its words underlined; a click lists `items`, the one in force `sel`
    Pick { id: &'static str, face: String, items: Vec<String>, sel: usize, tip: &'static str },
    /// a rank's medal (`esp_draw::medal`'s tiers)
    Medal(Option<i32>),
}

/// Choices read as one sentence, `px` big: each choice underlined, a click on one lists its options under it. Wraps
/// at the row's edge. Returns (which bit, which option) when an option is picked.
pub(crate) fn sentence(ui: &mut egui::Ui, bits: &[Bit], px: f32) -> Option<(usize, usize)> {
    let mut out = None;
    let h = 7.0 * spx(px) + 12.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);
        for (k, b) in bits.iter().enumerate() {
            match b {
                Bit::Words(t) => {
                    for tok in t.split_inclusive(' ') {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(text_w(tok, px).max(1.0), h), Sense::hover());
                        ui_text(ui.painter(), Pos2::new(r.min.x, r.center().y), Align::Min, tok.trim_end(), px, r.width() + 4.0, pal().ink2);
                    }
                }
                Bit::Pick { id, face, items, sel, tip } => {
                    let tw = text_w(face, px);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(tw + 14.0, h), Sense::click());
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let resp = if tip.is_empty() { resp } else { resp.tip(tip) };
                    let hot = resp.hovered();
                    let p = ui.painter();
                    if hot {
                        p.rect_filled(r.expand2(Vec2::new(3.0, 0.0)), corner(), pal().panel_hover);
                    }
                    ui_text(p, Pos2::new(r.min.x, r.center().y), Align::Min, face, px, tw + 4.0, pal().ink);
                    let base = r.center().y + 3.5 * spx(px) + 3.0;
                    p.hline(r.min.x..=r.min.x + tw, base, Stroke::new(if hot { 2.5_f32 } else { 2.0 }, pal().ink));
                    chevron(p, Pos2::new(r.min.x + tw + 8.0, r.center().y + 1.0), 3.0, pal().ink2);
                    let refs: Vec<&str> = items.iter().map(|s| s.as_str()).collect();
                    let key = egui::Id::new(("sentence", *id));
                    if let Some(i) = dd_popup(ui, key, r, &resp, r.width(), &refs, *sel, &[], &[]) {
                        out = Some((k, i));
                    }
                }
                Bit::Medal(t) => {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(h * 0.62 + 8.0, h), Sense::hover());
                    crate::esp_draw::medal(ui.painter(), Pos2::new(r.min.x + 4.0 + h * 0.31, r.center().y), h * 0.26, *t);
                }
            }
        }
    });
    out
}

/// The list a dropdown opens (under `rect`, or above it when there's more room there), toggled by a click on `resp`;
/// `w` the least width. Returns the item picked this frame.
#[allow(clippy::too_many_arguments)]
fn dd_popup(
    ui: &mut egui::Ui,
    key: egui::Id,
    rect: Rect,
    resp: &egui::Response,
    w: f32,
    items: &[&str],
    sel: usize,
    heads: &[(usize, &str)],
    dots: &[Color32],
) -> Option<usize> {
    let open = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    // the first frame the list shows, it scrolls to the item chosen now
    let fresh = key.with("fresh");
    if resp.clicked() {
        ui.ctx().data_mut(|d| {
            d.insert_temp(key, !open);
            d.insert_temp(fresh, !open);
        });
    }
    let just_opened = open && ui.ctx().data_mut(|d| d.remove_temp::<bool>(fresh)).unwrap_or(false);
    let mut pick = None;
    if open {
        // never taller than the room on screen: under the button, or above it when there is more room there;
        // a long list scrolls, opening on the item chosen now
        let screen = ui.ctx().screen_rect();
        let chrome = winamp_ui::chrome_on();
        let studio = crate::studio::on();
        let px = ctl_px();
        let row_h = if chrome { 28.0 } else { 24.0 };
        // (room for the tick on the one in force)
        let tick = if chrome { 18.0 } else { 0.0 };
        let full = items.len() as f32 * row_h + heads.len() as f32 * 22.0 + 8.0;
        let below = screen.max.y - rect.max.y - 10.0;
        let above = rect.min.y - screen.min.y - 10.0;
        let up = full > below && above > below;
        let room = if up { above } else { below }.max(120.0);
        let h = full.min(room);
        let at = if up { Pos2::new(rect.min.x, rect.min.y - 1.0 - h) } else { Pos2::new(rect.min.x, rect.max.y + 1.0) };
        // (room for the dots, when there are any)
        let indent = if dots.is_empty() { 0.0 } else { 16.0 };
        let iw = items.iter().map(|it| winamp_ui::as_title(|| text_w(it, px)) + 28.0 + indent + tick).fold(w - 4.0, f32::max)
            + if full > room { 12.0 } else { 0.0 };
        // (Studio: a line of ink round it and a hard shadow; the others a soft one)
        let shadow = if studio {
            egui::epaint::Shadow { offset: Vec2::new(5.0, 5.0), blur: 0.0, spread: 0.0, color: crate::studio::ink().gamma_multiply(0.85) }
        } else if chrome {
            egui::epaint::Shadow { offset: Vec2::new(0.0, 8.0), blur: 22.0, spread: 0.0, color: Color32::from_black_alpha(70) }
        } else {
            egui::epaint::Shadow::NONE
        };
        let edge = if studio { egui::Stroke::new(1.5_f32, crate::studio::ink()) } else { egui::Stroke::new(1.0_f32, pal().edge) };
        let area = egui::Area::new(key.with("area")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
            egui::Frame::none()
                .fill(pal().panel_lt)
                .stroke(edge)
                .rounding(key_rad())
                .shadow(shadow)
                .inner_margin(egui::Margin::same(if chrome { 4.0 } else { 3.0 }))
                .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                // (as tall as worked out, whatever egui's first guess at the list's size was: its 400 points would
                // cut a long list short, and it keeps the size it first found)
                egui::ScrollArea::vertical().max_height(h - 4.0).min_scrolled_height(h - 4.0).auto_shrink([true, true]).show(ui, |ui| {
                    for (i, it) in items.iter().enumerate() {
                        // a group's heading, small and quiet, above its first item
                        if let Some((_, h)) = heads.iter().find(|h| h.0 == i) {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(iw, 22.0), Sense::hover());
                            font::keep_caps(|| {
                                ptext(ui.painter(), Pos2::new(r.min.x + 10.0, r.center().y + 2.0), Align::Min, h, 1.0, pal().dim)
                            });
                        }
                        let (r, rr) = ui.allocate_exact_size(Vec2::new(iw, row_h), Sense::click());
                        let hot = rr.hovered();
                        let mut ink = pal().ink;
                        if chrome {
                            // the row under the pointer filled (Studio: inverted); a tick on the one in force
                            if hot {
                                ui.painter().rect_filled(r, key_rad() * 0.75, if studio { crate::studio::ink() } else { pal().sel });
                                if studio {
                                    ink = crate::studio::scr();
                                }
                            }
                            if i == sel {
                                let o = Pos2::new(r.min.x + 8.0, r.center().y - 6.0);
                                let pts = vec![o + Vec2::new(2.5, 6.4), o + Vec2::new(4.8, 8.7), o + Vec2::new(9.5, 3.7)];
                                let tc = if studio { ink } else { pal().accent };
                                ui.painter().add(egui::Shape::line(pts, Stroke::new(1.8_f32, tc)));
                            }
                        } else if i == sel || hot {
                            ui.painter().rect_filled(r, corner() * 0.75, pal().sel);
                        }
                        if let Some(c) = dots.get(i) {
                            ui.painter().circle_filled(Pos2::new(r.min.x + tick + 16.0, r.center().y), 4.0, *c);
                        }
                        // (two spaces before it: one of the item above's own pages, set in under it)
                        let (step, it) = match it.strip_prefix("  ") {
                            Some(s) => (20.0, s),
                            None => (0.0, *it),
                        };
                        let at = Pos2::new(r.min.x + 10.0 + tick + indent + step, r.center().y);
                        // (the one in force a little firmer)
                        if chrome && i == sel {
                            winamp_ui::as_title(|| ptext(ui.painter(), at, Align::Min, it, px, ink));
                        } else {
                            ptext(ui.painter(), at, Align::Min, it, px, ink);
                        }
                        if i == sel && just_opened {
                            rr.scroll_to_me(Some(Align::Center));
                        }
                        if rr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            pick = Some(i);
                        }
                    }
                });
            });
        });
        let outside = ui.ctx().input(|i| i.pointer.any_click()) && !resp.hovered() && !area.response.hovered();
        if pick.is_some() || outside || ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            ui.ctx().data_mut(|d| d.insert_temp(key, false));
        }
    }
    pick
}

/// Pixel-font hover hint (egui's own tooltip would use its default font).
pub(crate) trait Tip {
    fn tip(self, text: impl AsRef<str>) -> Self;
}

impl Tip for egui::Response {
    fn tip(self, text: impl AsRef<str>) -> Self {
        let on = self.hovered();
        if self.ctx.animate_bool_with_time(self.id.with("tip"), on, 0.45) < 1.0 || !on {
            return self;
        }
        let Some(m) = self.ctx.input(|i| i.pointer.hover_pos()) else { return self };
        let px = spx(1.0);
        // one line, wrapping only when it would not fit
        let lines = wrap(text.as_ref(), px, (self.ctx.screen_rect().width() - 24.0).clamp(120.0, 640.0));
        let h = lines.len() as f32 * (px * 9.0 + 5.0) + 12.0;
        let w = lines.iter().map(|l| text_w(l, px)).fold(0.0, f32::max) + 16.0;
        let screen = self.ctx.screen_rect();
        let x = (m.x + 12.0).min(screen.max.x - w - 4.0).max(4.0);
        // under the pointer, and clear of what it explains: a tall key's tip goes under the key, not over it (above it
        // at the screen's foot); a big area's (a cover, a list) stays by the pointer
        let small = self.rect.height() <= 96.0;
        let below = if small { (m.y + 20.0).max(self.rect.max.y + 4.0) } else { m.y + 20.0 };
        let above = if small { (m.y - 8.0).min(self.rect.min.y - 4.0) } else { m.y - 8.0 };
        let y = if below + h + 4.0 <= screen.max.y {
            below
        } else if above - h >= screen.min.y + 4.0 {
            above - h
        } else {
            m.y - h - 8.0
        };
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
        let p = self.ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("tip")));
        fill_rect(&p, r, pal().display);
        outline(&p, r, 1.0, pal().ink);
        for (i, l) in lines.iter().enumerate() {
            ptext(
                &p,
                Pos2::new(r.min.x + 8.0, r.min.y + 6.0 + px * 4.5 + i as f32 * (px * 9.0 + 5.0)),
                Align::Min,
                l,
                px,
                pal().ink,
            );
        }
        self
    }
}

/// Small raised chip button (used on window title lines).
pub(crate) fn chip(ui: &egui::Ui, rect: Rect, text: &str, active: bool, id: &str) -> egui::Response {
    let r = ui.interact(rect, ui.id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if winamp_ui::chrome_on() {
        quiet_h(ui.painter(), rect, active || r.is_pointer_button_down_on(), r.hovered() && !active);
    } else {
        raised_h(ui.painter(), rect, active || r.is_pointer_button_down_on(), r.hovered() && !active);
    }
    ui_text(ui.painter(), rect.center(), Align::Center, text, 1.0, rect.width() - 6.0, pal().ink);
    r
}

/// Sunken LCD readout box.
pub(crate) fn lcd_box(ui: &mut egui::Ui, text: &str, w: f32, col: Color32) {
    // never narrower than its text (a wide font or a bigger number would be cut off)
    let w = (w * font::ui_scale()).max(text_w(text, 2.0) + 16.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
    inset(ui.painter(), rect, pal().display);
    ptext_fit(ui.painter(), rect.center(), Align::Center, text, 2.0, w - 12.0, col);
}

/// Wrapped paragraph in the list well.
pub(crate) fn para(ui: &mut egui::Ui, text: &str, col: Color32) {
    if winamp_ui::chrome_on() {
        // a warning is shown whole; an explanation is one quiet line, the rest under the pointer
        if col == pal().ink2 {
            about_line(ui, text);
        } else {
            note_box(ui, text, col);
        }
        return;
    }
    let w = ui.available_width() - 20.0;
    for line in wrap(text, 2.0, w) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
        ptext(ui.painter(), Pos2::new(rect.min.x + 8.0, rect.center().y), Align::Min, &line, 2.0, col);
    }
    ui.add_space(6.0);
}

/// An explanation kept out of the way (a skin worn): an "i" and its first sentence on one dim line; the whole of it
/// shows when the pointer is over it.
fn about_line(ui: &mut egui::Ui, text: &str) {
    let text = winamp_ui::caps_words(text);
    let first = text
        .char_indices()
        .find(|(i, c)| matches!(c, '.' | '?' | '!') && text[i + 1..].starts_with(' ') && *i > 12)
        .map_or(text.as_str(), |(i, _)| &text[..i + 1]);
    let px = 1.5;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0 * spx(px) + 10.0), Sense::hover());
    // (up to what is in view: a page in a scroll area can be wider than its window; nothing drawn past it)
    let room = rect.width().min(ui.clip_rect().max.x - rect.min.x - 14.0) - 12.0;
    let p = ui
        .painter()
        .with_clip_rect(Rect::from_min_size(rect.min, Vec2::new(room + 12.0, rect.height())).intersect(ui.clip_rect()));
    let p = &p;
    let hot = resp.hovered();
    let col = if hot { pal().ink } else { pal().ink2 };
    ptext_fit(p, Pos2::new(rect.min.x + 6.0, rect.center().y), Align::Min, first, px, room, col);
    if first.len() < text.len() {
        resp.on_hover_ui(|ui| {
            ui.set_max_width(420.0);
            ui.label(text.as_str());
        });
    }
}

/// A paragraph as a note (a skin worn): a box with an accent edge; its first sentence, in white, is the title and the
/// rest follows dimmer.
fn note_box(ui: &mut egui::Ui, text: &str, col: Color32) {
    let text = winamp_ui::caps_words(text);
    let w = (ui.available_width() - 8.0).min(820.0 * font::ui_scale());
    let (px_x, px_y) = (14.0, 9.0);
    let tw = w - 2.0 * px_x - 3.0;
    let lh = (font::text_px(2.0) * 1.4).round();
    // the first sentence (a full stop, question or exclamation mark, then a space)
    let cut = text
        .char_indices()
        .find(|(i, c)| matches!(c, '.' | '?' | '!') && text[i + 1..].starts_with(' ') && *i > 12)
        .map(|(i, _)| i + 1);
    let (head, rest) = match cut {
        Some(i) => (text[..i].trim(), text[i..].trim()),
        None => ("", text.trim()),
    };
    let hl = if head.is_empty() { Vec::new() } else { wrap(head, 2.0, tw) };
    let bl = if rest.is_empty() { Vec::new() } else { wrap(rest, 2.0, tw) };
    let gap = if hl.is_empty() || bl.is_empty() { 0.0 } else { 4.0 };
    let h = 2.0 * px_y + (hl.len() + bl.len()) as f32 * lh + gap;
    ui.add_space(2.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let rect = Rect::from_min_max(Pos2::new(rect.min.x + 4.0, rect.min.y), rect.max);
    let p = ui.painter();
    p.rect_filled(rect, 4.0, pal().display.lerp_to_gamma(pal().panel, 0.3));
    p.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
        egui::Rounding { nw: 2.0, sw: 2.0, ne: 0.0, se: 0.0 },
        pal().bar_txt,
    );
    let x = rect.min.x + 3.0 + px_x;
    let mut y = rect.min.y + px_y + lh / 2.0;
    // (a warning keeps its own colour throughout)
    let (hc, bc) = if col == pal().ink2 { (pal().ink, pal().ink2) } else { (col, col) };
    for line in &hl {
        ptext(p, Pos2::new(x, y), Align::Min, line, 2.0, hc);
        ptext(p, Pos2::new(x + 0.5, y), Align::Min, line, 2.0, hc);
        y += lh;
    }
    y += gap;
    for line in &bl {
        ptext(p, Pos2::new(x, y), Align::Min, line, 2.0, if hl.is_empty() && col == pal().ink2 { pal().ink } else { bc });
        y += lh;
    }
    ui.add_space(8.0);
}

/// Every line of a paragraph, wrapped to the width (the notes of WHAT'S NEW: nothing tucked away under the pointer).
pub(crate) fn wrapped(ui: &mut egui::Ui, text: &str, col: Color32) {
    let text = if winamp_ui::chrome_on() { winamp_ui::caps_words(text) } else { text.to_string() };
    let w = ui.available_width() - 12.0;
    let lh = (font::text_px(2.0) * 1.35).max(18.0);
    for line in wrap(&text, 2.0, w) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), lh), Sense::hover());
        ptext(ui.painter(), Pos2::new(rect.min.x + 6.0, rect.center().y), Align::Min, &line, 2.0, col);
        // (lines of one paragraph sit together, whatever gap the page puts between things)
        let gap = ui.spacing().item_spacing.y;
        if gap > 0.0 {
            ui.add_space(-gap);
        }
    }
    ui.add_space(6.0);
}

/// Single heading line, shortened with "..." if it doesn't fit.
pub(crate) fn title_line(ui: &mut egui::Ui, text: &str, px: f32, col: Color32) {
    if winamp_ui::chrome_on() && px >= 2.5 && text.chars().any(|c| c.is_alphabetic()) && !text.chars().any(|c| c.is_lowercase()) {
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
        spaced_caps_fit(ui.painter(), Pos2::new(rect.min.x + 4.0, rect.min.y + 12.0), text, 1.9, rect.width() - 8.0, col);
        return;
    }
    // a line of words under a heading (a skin worn): it starts with a capital, and a button named in capitals reads
    // as a name
    let fixed;
    let text = if winamp_ui::chrome_on() && text.chars().any(|c| c.is_lowercase()) {
        let t = winamp_ui::caps_words(text);
        let mut c = t.chars();
        fixed = match c.next() {
            Some(f) if f.is_lowercase() => f.to_uppercase().chain(c).collect::<String>(),
            _ => t.clone(),
        };
        fixed.as_str()
    } else {
        text
    };
    font::keep_caps(|| {
        let h = 7.0 * spx(px) + 10.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
        let t = fit(text, px, rect.width() - 4.0);
        ui_text(ui.painter(), Pos2::new(rect.min.x + 2.0, rect.center().y), Align::Min, &t, px, rect.width() - 4.0, col);
    })
}

// -------------------------------------------------------------------- misc
pub(crate) fn fmt_time(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Time with tenths, for loop points: 1:23.4
pub(crate) fn fmt_t(s: f32) -> String {
    // round to tenths first, so 59.96 shows as 1:00.0 and not 0:60.0
    let tenths = (s.max(0.0) * 10.0).round() as u32;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

pub(crate) fn fmt_long(s: f32) -> String {
    let s = s.max(0.0) as u32;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub(crate) fn goertzel(x: &[f32], f: f32, rate: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * f / rate;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for &v in x {
        let s0 = v + c * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let p = s1 * s1 + s2 * s2 - c * s1 * s2;
    p.max(0.0).sqrt() * 2.0 / x.len() as f32
}

/// A label at the start of a form's row. The rows of a page share one column, as wide as the longest label shown
/// (measured last frame), so the dropdowns after them line up.
pub(crate) fn form_label(ui: &mut egui::Ui, text: &str) {
    let key = egui::Id::new("form_label_col");
    let nr = ui.ctx().cumulative_pass_nr();
    let need = (100.0 * crate::font::ui_scale()).max(crate::text_w(text, 2.0) + 14.0);
    // (this frame, the widest so far this frame, the widest last frame)
    let (f, mut cur, mut prev): (u64, f32, f32) = ui.ctx().data(|d| d.get_temp(key)).unwrap_or((0, 0.0, 0.0));
    if f != nr {
        if (cur - prev).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        prev = cur;
        cur = 0.0;
    }
    cur = cur.max(need);
    ui.ctx().data_mut(|d| d.insert_temp(key, (nr, cur, prev)));
    let w = prev.max(need);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
    ptext(ui.painter(), Pos2::new(rect.min.x + 2.0, rect.center().y), Align::Min, text, 2.0, pal().ink2);
}

pub(crate) fn label(ui: &mut egui::Ui, text: &str, w: f32) {
    // (never wider than its row, as buttons: on a narrow page the words are fitted)
    let w = (w * crate::font::ui_scale()).max(crate::text_w(text, 2.0) + 6.0).min(ui.max_rect().width().max(40.0));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
    ptext_fit(ui.painter(), Pos2::new(rect.min.x + 2.0, rect.center().y), Align::Min, text, 2.0, rect.width() - 4.0, pal().ink2);
}

pub(crate) fn dim_line(ui: &mut egui::Ui, text: &str, px: f32, col: egui::Color32) {
    if winamp_ui::chrome_on() && px <= 1.0 {
        let px = 1.5;
        let hint = col == pal().dim;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0 * spx(px) + 8.0), Sense::hover());
        let x = rect.min.x + 6.0;
        let cy = rect.center().y;
        let col = if hint { pal().ink2 } else { col };
        ptext_fit(ui.painter(), Pos2::new(x, cy), Align::Min, &winamp_ui::caps_words(text), px, rect.max.x - x - 6.0, col);
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0 * spx(px) + 6.0), Sense::hover());
    ptext_fit(ui.painter(), Pos2::new(rect.min.x + 6.0, rect.center().y), Align::Min, text, px, rect.width() - 12.0, col);
}

/// A floating window's frame (the practice tools' panels, dialogs, preferences, help). In Studio, one of its screens:
/// the glass in a black frame with a fine rim, `name` in brackets on the frame's top edge (none: no name), and the hard
/// shadow its menus have. The other looks keep `other`, the window's own frame. Studio's glass keeps `other`'s margins
/// (more over the content when there's a name) and leaves room round itself for the rim and the shadow.
pub(crate) fn float_frame<R>(
    ui: &mut egui::Ui,
    name: &str,
    other: egui::Frame,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    if !crate::studio::on() {
        return other.show(ui, add);
    }
    let m = other.inner_margin;
    let top = if name.is_empty() { m.top } else { m.top.max(12.0) + 6.0 };
    let (rim, drop) = (3.0, 5.0);
    // (the name's plate stands a little above the rim: room for it, so a window pushed to the top keeps its name)
    let above = if name.is_empty() { rim } else { 8.0 * crate::studio::sc() };
    egui::Frame::none().inner_margin(egui::Margin { left: rim, top: above, right: rim + drop, bottom: rim + drop }).show(ui, |ui| {
        let back = ui.painter().add(egui::Shape::Noop);
        let glass = egui::Frame::none().inner_margin(egui::Margin { top, ..m }).show(ui, add);
        let r = glass.response.rect;
        let mut shapes = vec![egui::Shape::rect_filled(
            r.expand(rim).translate(Vec2::splat(drop)),
            0.0,
            crate::studio::ink().gamma_multiply(0.85),
        )];
        shapes.extend(crate::studio::frame_back(r));
        ui.painter().set(back, egui::Shape::Vec(shapes));
        crate::studio::frame_name(ui.painter(), r, name);
        glass.inner
    })
}

pub(crate) fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::light();
    v.panel_fill = pal().app_bg;
    v.window_fill = pal().panel;
    v.window_stroke = Stroke::new(1.0_f32, pal().edge);
    let rad = 0.0;
    v.window_rounding = Rounding::same(rad);
    v.menu_rounding = Rounding::same(rad);
    v.extreme_bg_color = pal().display;
    v.faint_bg_color = pal().panel_dk;
    v.hyperlink_color = pal().ink;
    v.selection.bg_fill = pal().sel;
    v.selection.stroke = Stroke::new(1.0_f32, pal().edge);
    v.widgets.noninteractive.bg_stroke = Stroke::NONE;
    v.widgets.noninteractive.bg_fill = pal().panel;
    v.widgets.noninteractive.weak_bg_fill = pal().panel;
    v.widgets.inactive.bg_fill = pal().panel_dk;
    v.widgets.inactive.weak_bg_fill = pal().panel_dk;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal().edge);
    v.widgets.hovered.bg_fill = pal().groove;
    v.widgets.hovered.weak_bg_fill = pal().groove;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal().edge);
    v.widgets.active.bg_fill = pal().ink2;
    v.widgets.active.weak_bg_fill = pal().ink2;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal().edge);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.fg_stroke = Stroke::new(1.0_f32, pal().ink);
        w.rounding = Rounding::same(rad * 0.7);
    }
    if crate::studio::on() {
        // (Studio: menus and tips are little screens, a line of ink round them and a hard shadow under)
        v.window_stroke = Stroke::new(1.0_f32, pal().ink);
        let hard = egui::epaint::Shadow { offset: Vec2::new(3.0, 3.0), blur: 0.0, spread: 0.0, color: Color32::from_black_alpha(110) };
        v.popup_shadow = hard;
        v.window_shadow = hard;
        v.selection.bg_fill = pal().ink;
        v.selection.stroke = Stroke::new(1.0_f32, pal().display);
    }
    ctx.set_visuals(v);

    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = Vec2::new(6.0, 4.0);
    s.spacing.button_padding = Vec2::new(8.0, 3.0);
    // (a Style: thin bars floating over the page, no track, so no dark strip down its edge)
    if crate::skin::style() != 0 {
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.scroll.bar_width = 8.0;
        // (but a strip of its own at the list's edge: nothing under the bar, a column's last words never under it)
        s.spacing.scroll.floating_allocated_width = 10.0;
    } else {
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.scroll.bar_width = 12.0;
    }
    ctx.set_style(s);
}

/// A page drawn wider than its room (a row of buttons that doesn't wrap, pushing past the page's edge and widening
/// everything under it): said in the log, once a page and width, so it can be found and fixed. Rows of controls
/// should wrap (`horizontal_wrapped`, or a left-to-right layout `with_main_wrap(true)`), never run off the page.
pub(crate) fn overflow_check(ui: &egui::Ui, room: Rect, page: &str) {
    let over = ui.min_rect().max.x - room.max.x;
    // (once the window has its size: the first frames can still be laid out for the one before)
    if over <= 2.0 || ui.input(|i| i.time) < 2.5 {
        return;
    }
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let key = format!("{} {:.0}", page, room.width());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&key) {
        seen.push(key);
        crate::api::log(&format!("layout: {} is {:.0} px wider than its room ({:.0} px)", page, over, room.width()));
    }
}

thread_local! {
    // (the frame a seek bar was pointed at, the time it would go to, the song's length)
    static SEEK_SAY: std::cell::Cell<(u64, f32, f32)> = const { std::cell::Cell::new((0, 0.0, 0.0)) };
}

/// While a seek bar is pointed at or dragged: "SEEK TO: 0:58/2:50 (34%)", for a look's song display to show in place
/// of the song, as Winamp's does. (Said by the bar this frame or the last - a display drawn before the bar reads the
/// last frame's - and one more frame asked for, so it goes once the pointer leaves.)
pub(crate) fn seek_said(ctx: &egui::Context) -> Option<String> {
    seek_said_fit(ctx, |_| true)
}

/// Repeat one: a small "1" at the top right of the repeat icon (`icon`, the rect it's drawn in), in its colour, as
/// Classic's bar has it - so every look tells repeat one from repeat all (the icon is lit for both).
pub(crate) fn rep_one_mark(p: &egui::Painter, icon: Rect, col: Color32) {
    // (just past the arrow at the loop's top right: the loop is drawn in the middle of its square)
    rep_one_at(p, Pos2::new(icon.max.x + icon.width() * 0.06, icon.min.y + icon.height() * 0.14), col);
}

/// The repeat-one "1" centred on `at` (inside a key's corner, where the key has its own frame).
pub(crate) fn rep_one_at(p: &egui::Painter, at: Pos2, col: Color32) {
    font::keep_caps(|| ptext(p, at, Align::Center, "1", 1.0, col));
}

/// The repeat button's tip, saying which repeat is on.
pub(crate) fn rep_tip(r: crate::Repeat) -> &'static str {
    match r {
        crate::Repeat::Off => "Repeat: off",
        crate::Repeat::All => "Repeat: all",
        crate::Repeat::One => "Repeat: one",
    }
}

/// `seek_said` for a narrow display: the longest of "SEEK TO: 0:58/2:50 (34%)", "SEEK TO: 0:58/2:50" and
/// "SEEK TO: 0:58" that `fits` (the shortest when none does).
pub(crate) fn seek_said_fit(ctx: &egui::Context, fits: impl Fn(&str) -> bool) -> Option<String> {
    let (said, at, dur) = SEEK_SAY.with(|s| s.get());
    if dur <= 0.0 || said + 1 < ctx.cumulative_pass_nr() {
        return None;
    }
    ctx.request_repaint();
    let short = format!("SEEK TO: {}", fmt_time(at));
    let forms = [format!("SEEK TO: {}/{} ({}%)", fmt_time(at), fmt_time(dur), (at / dur * 100.0).round()), format!("{}/{}", short, fmt_time(dur))];
    Some(forms.into_iter().find(|f| fits(f)).unwrap_or(short))
}

/// Where a click on a seek bar would go: while the pointer is over the bar (or drags along it), the time there in a
/// small label above the pointer and a fine line at it, so you can pick a spot before you click. The same on every
/// bar in every look (`t_at`: the time at a point across the bar). With the song's length (`dur`; 0: not said), the
/// song's display says it too, in place of the song, as Winamp's does (`seek_said`).
pub(crate) fn seek_label(ui: &egui::Ui, resp: &egui::Response, bar: Rect, dur: f32, t_at: impl Fn(f32) -> f32) {
    let Some(pp) = resp.hover_pos().or_else(|| resp.interact_pointer_pos().filter(|_| resp.dragged())) else {
        return;
    };
    let at = t_at(pp.x).max(0.0);
    if dur > 0.0 {
        SEEK_SAY.with(|s| s.set((ui.ctx().cumulative_pass_nr(), at, dur)));
    }
    let text = fmt_time(at);
    let studio = crate::studio::on();
    let (fill, edge, ink) = if studio { (crate::studio::scr(), crate::studio::ink(), crate::studio::ink()) } else { (pal().display, pal().edge, pal().ink) };
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, resp.id.with("seek_label")));
    let sc = font::ui_scale();
    let (w, h) = (font::keep_caps(|| text_w(&text, 1.4)) + 14.0 * sc, 20.0 * sc);
    let screen = ui.ctx().screen_rect();
    let cx = pp.x.clamp(screen.min.x + w / 2.0 + 2.0, screen.max.x - w / 2.0 - 2.0);
    let cy = (bar.min.y - h / 2.0 - 6.0).max(screen.min.y + h / 2.0 + 2.0);
    let r = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(w, h));
    p.rect_filled(r, if studio { 0.0 } else { crate::corner() }, fill);
    p.rect_stroke(r, if studio { 0.0 } else { crate::corner() }, Stroke::new(1.0_f32, edge));
    font::keep_caps(|| ptext(&p, r.center(), Align::Center, &text, 1.4, ink));
    p.line_segment([Pos2::new(pp.x, bar.min.y - 2.0), Pos2::new(pp.x, bar.max.y + 2.0)], Stroke::new(1.0_f32, ink.gamma_multiply(0.8)));
}
