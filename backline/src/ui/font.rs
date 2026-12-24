//! Pixel font engine: a hand-made 5x7 bitmap font (upper + lower case, proportional spacing),
//! packed into a small texture so every character is a single crisp textured quad.

use eframe::egui::{self, Align, Color32, Pos2, Rect, Vec2};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

// ------------------------------------------------------------ modern (smooth) text
static MODERN: AtomicBool = AtomicBool::new(false);
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Modern skins draw text with a smooth proportional font instead of the pixel font.
pub fn set_modern(on: bool) {
    MODERN.store(on, Ordering::Relaxed);
}

fn modern() -> bool {
    MODERN.load(Ordering::Relaxed) && has_ctx()
}

// ------------------------------------------------------------ a window on a thread of its own
thread_local! {
    /// A window drawn on a thread of its own (the visuals' window): its context and its copy of the glyphs, used on
    /// that thread in place of the main window's; and its pixels a point (0: the main window's).
    static OWN: std::cell::RefCell<Option<(egui::Context, egui::TextureId)>> = const { std::cell::RefCell::new(None) };
    static OWN_PPP: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Text on this thread is for `ctx`, a window drawn on a thread of its own: its own copy of the glyphs (keep the
/// handle while the window is open).
pub fn own(ctx: &egui::Context) -> egui::TextureHandle {
    let h = ctx.load_texture("backline-font", atlas(), egui::TextureOptions::NEAREST);
    OWN.with(|o| *o.borrow_mut() = Some((ctx.clone(), h.id())));
    h
}

/// That window's pixels a point, as it draws a frame.
pub fn set_own_ppp(v: f32) {
    OWN_PPP.with(|p| p.set(v.max(0.5)));
}

fn has_ctx() -> bool {
    OWN.with(|o| o.borrow().is_some()) || CTX.get().is_some()
}

/// `f` with the context text is measured in: this thread's own window's, else the main window's.
fn with_ctx<R>(f: impl FnOnce(&egui::Context) -> R) -> Option<R> {
    OWN.with(|o| match &*o.borrow() {
        Some((c, _)) => Some(f(c)),
        None => CTX.get().map(f),
    })
}

/// The glyphs' texture: this thread's own window's, else the main window's.
fn tex() -> Option<egui::TextureId> {
    OWN.with(|o| o.borrow().as_ref().map(|(_, t)| *t)).or_else(|| TEX.get().copied())
}

fn mfont(px: f32) -> egui::FontId {
    // (never so small it can't be read: the little notes under things)
    // (a skin's font - Arial and friends - reads small beside the stack at the same size: a step up)
    let k = if crate::winamp_ui::chrome_on() { 10.0 } else { 7.4 };
    let size = (px * k * ui_scale()).max(11.0);
    // what you click (a button's words, a tab's, a picker's: `as_title` wraps them) in the look's Medium, and the big
    // titles too, firmer (style sheet 13)
    if crate::winamp_ui::titled() || px * k >= 26.0 {
        egui::FontId::new(size, egui::FontFamily::Name("ctl".into()))
    } else {
        egui::FontId::proportional(size)
    }
}

// ------------------------------------------------------------ panel scale
thread_local! {
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// How much bigger (or smaller) text and controls are drawn right now: 1 normally; a panel that scales its
/// contents with its size (the practice panel) sets it while it draws (see `with_scale`).
/// A name as a label shows it: as written while a skin is worn (mixed case reads), in capitals otherwise.
pub fn as_label(name: &str) -> String {
    if crate::winamp_ui::chrome_on() {
        name.to_string()
    } else {
        name.to_uppercase()
    }
}

/// How tall text of size `px` is drawn, in points.
pub fn text_px(px: f32) -> f32 {
    mfont(px).size
}

pub fn ui_scale() -> f32 {
    SCALE.with(|s| s.get())
}

/// Draw `f` with everything (text, buttons, icons) `s` times its usual size.
pub fn with_scale<R>(s: f32, f: impl FnOnce() -> R) -> R {
    let was = SCALE.with(|c| c.replace(s));
    let r = f();
    SCALE.with(|c| c.set(was));
    r
}

/// Can the pixel font draw all of this (accented letters fold to plain ones)? Text it can't - Japanese, Chinese,
/// Korean, Greek, symbols - is drawn in the smooth font, which falls back to the system's own fonts.
fn pixel_ok(text: &str) -> bool {
    text.chars().all(|c| c == '?' || norm(c) != '?')
}

/// Draw this in the smooth font: the modern looks, or text the pixel font has no letters for.
fn smooth(text: &str) -> bool {
    modern() || (has_ctx() && !pixel_ok(text))
}

/// Width of text in the smooth font at `size` points (for text a skin's own font can't draw).
pub fn smooth_w(text: &str, size: f32) -> f32 {
    with_ctx(|c| c.fonts(|f| f.layout_no_wrap(text.to_string(), egui::FontId::proportional(size), Color32::WHITE).size().x))
        .unwrap_or(text.chars().count() as f32 * size * 0.5)
}

fn mw(text: &str, px: f32) -> f32 {
    with_ctx(|c| c.fonts(|f| f.layout_no_wrap(text.to_string(), mfont(px), Color32::WHITE).size().x))
        .unwrap_or(text.chars().count() as f32 * px * 4.0)
}

// ------------------------------------------------------------ screen scale
static PPP_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0f32

pub fn set_ppp(v: f32) {
    PPP_BITS.store(v.max(0.5).to_bits(), Ordering::Relaxed);
}

pub fn ppp() -> f32 {
    match OWN_PPP.with(|p| p.get()) {
        v if v > 0.0 => v,
        _ => f32::from_bits(PPP_BITS.load(Ordering::Relaxed)),
    }
}

/// Snap a coordinate to a whole physical pixel.
pub fn snap(v: f32) -> f32 {
    let p = ppp();
    (v * p).round() / p
}

/// A length of about `k` points, but never thinner than one physical pixel and always whole pixels.
pub fn thick(k: f32) -> f32 {
    let p = ppp();
    (k * p).round().max(1.0) / p
}

/// Pixel size of one font dot: always a whole number of physical pixels (and as scaled as the panel drawing it).
pub fn spx(px: f32) -> f32 {
    thick(px * ui_scale())
}

/// Width of pixel-font text whose dots are already `d` wide.
fn pw(text: &str, d: f32) -> f32 {
    let n: f32 = text.chars().map(adv).sum();
    if n == 0.0 {
        0.0
    } else {
        n * d - d
    }
}

// ------------------------------------------------------------------ glyphs
fn g7(a: [u8; 7]) -> [u8; 9] {
    [a[0], a[1], a[2], a[3], a[4], a[5], a[6], 0, 0]
}

/// 5 columns (bit 4 = leftmost) x 9 rows. Caps/digits use rows 0-6, lowercase x-height is rows 2-6,
/// descenders go down to row 8.
pub fn glyph(c: char) -> [u8; 9] {
    match c {
        'A' => g7([0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
        'B' => g7([0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110]),
        'C' => g7([0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110]),
        'D' => g7([0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
        'E' => g7([0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111]),
        'F' => g7([0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000]),
        'G' => g7([0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111]),
        'H' => g7([0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
        'I' => g7([0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
        'J' => g7([0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100]),
        'K' => g7([0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001]),
        'L' => g7([0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111]),
        'M' => g7([0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001]),
        'N' => g7([0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001]),
        'O' => g7([0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        'P' => g7([0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000]),
        'Q' => g7([0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101]),
        'R' => g7([0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001]),
        'S' => g7([0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110]),
        'T' => g7([0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
        'U' => g7([0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
        'V' => g7([0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100]),
        'W' => g7([0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b10101, 0b01010]),
        'X' => g7([0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001]),
        'Y' => g7([0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100]),
        'Z' => g7([0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111]),
        '0' => g7([0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110]),
        '1' => g7([0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
        '2' => g7([0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111]),
        '3' => g7([0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110]),
        '4' => g7([0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010]),
        '5' => g7([0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110]),
        '6' => g7([0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110]),
        '7' => g7([0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000]),
        '8' => g7([0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110]),
        '9' => g7([0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100]),
        ' ' => g7([0, 0, 0, 0, 0, 0, 0]),
        '.' => g7([0, 0, 0, 0, 0, 0b01100, 0b01100]),
        ',' => g7([0, 0, 0, 0, 0b01100, 0b00100, 0b01000]),
        ':' => g7([0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0]),
        ';' => g7([0, 0b01100, 0b01100, 0, 0b01100, 0b00100, 0b01000]),
        '-' => g7([0, 0, 0, 0b11111, 0, 0, 0]),
        '_' => g7([0, 0, 0, 0, 0, 0, 0b11111]),
        '(' => g7([0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010]),
        ')' => g7([0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000]),
        '[' => g7([0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110]),
        ']' => g7([0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110]),
        '/' => g7([0b00001, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b10000]),
        '%' => g7([0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011]),
        '+' => g7([0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0]),
        '=' => g7([0, 0, 0b11111, 0, 0b11111, 0, 0]),
        '\'' => g7([0b00100, 0b00100, 0b01000, 0, 0, 0, 0]),
        '"' => g7([0b01010, 0b01010, 0b01010, 0, 0, 0, 0]),
        '!' => g7([0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100]),
        '<' => g7([0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010]),
        '>' => g7([0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000]),
        '#' => g7([0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010]),
        '&' => g7([0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101]),
        '*' => g7([0, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0]),
        '|' => g7([0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
        '@' => g7([0b01110, 0b10001, 0b10111, 0b10101, 0b10111, 0b10000, 0b01110]),
        '$' => g7([0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100]),
        'a' => [0, 0, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111, 0, 0],
        'b' => [0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b11110, 0, 0],
        'c' => [0, 0, 0b01110, 0b10001, 0b10000, 0b10001, 0b01110, 0, 0],
        'd' => [0b00001, 0b00001, 0b01111, 0b10001, 0b10001, 0b10001, 0b01111, 0, 0],
        'e' => [0, 0, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110, 0, 0],
        'f' => [0b00110, 0b01000, 0b01000, 0b11110, 0b01000, 0b01000, 0b01000, 0, 0],
        'g' => [0, 0, 0b01111, 0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'h' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001, 0, 0],
        'i' => [0b00100, 0, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110, 0, 0],
        'j' => [0b00010, 0, 0b00110, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'k' => [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0, 0],
        'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110, 0, 0],
        'm' => [0, 0, 0b11010, 0b10101, 0b10101, 0b10101, 0b10101, 0, 0],
        'n' => [0, 0, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001, 0, 0],
        'o' => [0, 0, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110, 0, 0],
        'p' => [0, 0, 0b11110, 0b10001, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000],
        'q' => [0, 0, 0b01111, 0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001],
        'r' => [0, 0, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000, 0, 0],
        's' => [0, 0, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110, 0, 0],
        't' => [0, 0b01000, 0b11110, 0b01000, 0b01000, 0b01001, 0b00110, 0, 0],
        'u' => [0, 0, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101, 0, 0],
        'v' => [0, 0, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100, 0, 0],
        'w' => [0, 0, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010, 0, 0],
        'x' => [0, 0, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0, 0],
        'y' => [0, 0, 0b10001, 0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'z' => [0, 0, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111, 0, 0],
        '~' => g7([0, 0, 0b01000, 0b10101, 0b00010, 0, 0]),
        '^' => g7([0b00100, 0b01010, 0b10001, 0, 0, 0, 0]),
        '`' => g7([0b01000, 0b00100, 0, 0, 0, 0, 0]),
        '\\' => g7([0b10000, 0b10000, 0b01000, 0b00100, 0b00010, 0b00001, 0b00001]),
        '{' => g7([0b00110, 0b00100, 0b00100, 0b01000, 0b00100, 0b00100, 0b00110]),
        '}' => g7([0b01100, 0b00100, 0b00100, 0b00010, 0b00100, 0b00100, 0b01100]),
        _ => g7([0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100]), // '?'
    }
}

/// Map any character to something the font has (accents folded, the rest becomes '?').
/// Accented letters beyond Latin-1, each set with the plain letter it is read as.
const EXTENDED: [(&str, char); 38] = [
    ("ĀĂĄǍ", 'A'),
    ("āăąǎ", 'a'),
    ("ĆĈĊČ", 'C'),
    ("ćĉċč", 'c'),
    ("ĎĐ", 'D'),
    ("ďđ", 'd'),
    ("ĒĔĖĘĚ", 'E'),
    ("ēĕėęě", 'e'),
    ("ĜĞĠĢ", 'G'),
    ("ĝğġģ", 'g'),
    ("ĤĦ", 'H'),
    ("ĥħ", 'h'),
    ("ĨĪĬĮİǏ", 'I'),
    ("ĩīĭįıǐ", 'i'),
    ("Ĵ", 'J'),
    ("ĵ", 'j'),
    ("Ķ", 'K'),
    ("ķ", 'k'),
    ("ĹĻĽĿŁ", 'L'),
    ("ĺļľŀł", 'l'),
    ("ŃŅŇ", 'N'),
    ("ńņňŉ", 'n'),
    ("ŌŎŐǑ", 'O'),
    ("ōŏőǒ", 'o'),
    ("ŔŖŘ", 'R'),
    ("ŕŗř", 'r'),
    ("ŚŜŞŠȘ", 'S'),
    ("śŝşšș", 's'),
    ("ŢŤŦȚ", 'T'),
    ("ţťŧț", 't'),
    ("ŨŪŬŮŰŲǓ", 'U'),
    ("ũūŭůűųǔ", 'u'),
    ("Ŵ", 'W'),
    ("ŵ", 'w'),
    ("ŶŸ", 'Y'),
    ("ŷ", 'y'),
    ("ŹŻŽ", 'Z'),
    ("źżž", 'z'),
];

/// A letter as plain ASCII for a font that has nothing else (a Winamp skin's own letters): every accented Latin
/// letter folded, Shōga as Shoga, Dvořák as Dvorak; anything else as `norm` reads it.
pub fn plain(c: char) -> char {
    norm(EXTENDED.iter().find(|(set, _)| set.contains(c)).map_or(c, |(_, p)| *p))
}

pub fn norm(c: char) -> char {
    let c = match c {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
        'Ç' => 'C',
        'È' | 'É' | 'Ê' | 'Ë' => 'E',
        'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
        'Ñ' => 'N',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'O',
        'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
        'Ý' => 'Y',
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'ß' => 's',
        '’' | '‘' | '´' => '\'',
        '“' | '”' => '"',
        '–' | '—' => '-',
        '…' | '·' | '•' => '.',
        '\u{a0}' => ' ',
        _ => c,
    };
    if (' '..='~').contains(&c) {
        c
    } else {
        '?'
    }
}

const FIRST: u32 = 32;
const COUNT: usize = 95;

/// (left column, width) of the inked part of each glyph; digits are tabular (full width).
fn metrics() -> &'static [(u8, u8); COUNT] {
    static M: OnceLock<[(u8, u8); COUNT]> = OnceLock::new();
    M.get_or_init(|| {
        let mut m = [(0u8, 3u8); COUNT];
        for i in 0..COUNT {
            let c = char::from_u32(FIRST + i as u32).unwrap_or('?');
            let g = glyph(c);
            let all = g.iter().fold(0u8, |a, r| a | r);
            if all == 0 {
                m[i] = (0, 3);
            } else if c.is_ascii_digit() {
                m[i] = (0, 5);
            } else {
                let mut l = 0u8;
                while all & (0x10u8 >> l) == 0 {
                    l += 1;
                }
                let mut r = 4u8;
                while all & (0x10u8 >> r) == 0 {
                    r -= 1;
                }
                m[i] = (l, r - l + 1);
            }
        }
        m
    })
}

fn met(c: char) -> (u8, u8) {
    metrics()[(norm(c) as u32 - FIRST) as usize]
}

/// Advance of one character in font dots (ink width + 1 dot gap).
fn adv(c: char) -> f32 {
    met(c).1 as f32 + 1.0
}

/// With a Winamp skin on, all text takes the skin's playlist font (drawn the Winamp way); Backline's own pixel
/// size `px` maps to about this many points.
fn skin_size(px: f32) -> f32 {
    // never below 12 points, so small labels stay readable
    (px * 8.0).max(12.0) * ui_scale()
}

/// (Text in a skin's font, drawn the skin's crisp way, is the Winamp stack's own business - see `pl_text`;
/// everything else is smooth.)
fn skinned() -> bool {
    false
}

thread_local! {
    static KEEP_CAPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Headings (a page's title, a section's) keep their capitals while `f` draws them.
pub fn keep_caps<R>(f: impl FnOnce() -> R) -> R {
    let before = KEEP_CAPS.with(|c| c.replace(true));
    let r = f();
    KEEP_CAPS.with(|c| c.set(before));
    r
}

/// Inside `keep_caps`, what `f` draws reads as labels do again (a text box's hint, under the typing kept as typed).
pub fn usual_caps<R>(f: impl FnOnce() -> R) -> R {
    let before = KEEP_CAPS.with(|c| c.replace(false));
    let r = f();
    KEEP_CAPS.with(|c| c.set(before));
    r
}

/// With a skin's frames on, a label written in capitals reads in normal case ("PICK ONE..." as "Pick One...").
fn case(text: &str) -> std::borrow::Cow<'_, str> {
    let t = if crate::winamp_ui::chrome_on() && !KEEP_CAPS.with(|c| c.get()) {
        crate::winamp_ui::display_case(text)
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    // (Studio: a sharp in a note or chord name drawn as the music sign; the typewriter face's own # is a number sign)
    if crate::studio::on() && t.contains('#') {
        std::borrow::Cow::Owned(music_sharps(&t))
    } else {
        t
    }
}

/// Whether a line is about chords: at least two words in it are degrees ("#9", "b5", "R"), note names with a sharp or
/// flat ("Eb", "F#"), chord names ("G7b9", "Bmaj7#5") or chord words ("grip", "voicing"). A title like "Symphony #5"
/// isn't.
fn about_chords(text: &str) -> bool {
    const WORDS: [&str; 14] =
        ["grip", "grips", "voicing", "voicings", "chord", "chords", "inversion", "voice", "voices", "degree", "degrees", "tritone", "altered", "root"];
    let hint = |w: &str| {
        let cs: Vec<char> = w.chars().collect();
        let acc = |c: char| matches!(c, '#' | 'b' | '\u{266F}' | '\u{266D}');
        let num: String = cs.iter().skip(1).collect();
        match cs.as_slice() {
            ['R'] => true,
            [a, rest @ ..] if acc(*a) && !rest.is_empty() => matches!(num.as_str(), "2" | "3" | "4" | "5" | "6" | "7" | "9" | "11" | "13"),
            ['A'..='G', b] => acc(*b),
            ['A'..='G', b, ..] => b.is_ascii_digit() || acc(*b) || w[1..].starts_with('m') || w[1..].starts_with("dim") || w[1..].starts_with("sus"),
            _ => WORDS.contains(&w.to_lowercase().as_str()),
        }
    };
    text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '#' | '\u{266F}' | '\u{266D}'))).filter(|w| hint(w)).take(2).count() == 2
}

/// The '#'s in note and chord names as music sharps: after a note's letter ("C#", "F#m7"), before a number in a
/// chord ("#11", "7#9", "(#5)"), or a degree on its own ("3 R #9 b5": #2, #4, #5, #9, #11, #13) when the line is
/// about chords or is just that degree (a dot on a chord box); any other '#' ("#1 hit", "Symphony #5") stays as it
/// is.
pub(crate) fn music_sharps(text: &str) -> String {
    let cs: Vec<char> = text.chars().collect();
    let chords = about_chords(text) || cs.len() <= 3;
    cs.iter()
        .enumerate()
        .map(|(i, &c)| {
            if c != '#' {
                return c;
            }
            let prev = if i > 0 { cs[i - 1] } else { ' ' };
            let next = cs.get(i + 1).copied().unwrap_or(' ');
            let note = matches!(prev, 'A'..='G');
            let ext = next.is_ascii_digit() && (prev.is_ascii_alphanumeric() || prev == '(' || prev == '/' || prev == ',');
            let num: String = cs[i + 1..].iter().take_while(|d| d.is_ascii_digit()).collect();
            let degree = chords && !prev.is_alphanumeric() && matches!(num.as_str(), "2" | "4" | "5" | "9" | "11" | "13");
            if note || ext || degree {
                '\u{266F}'
            } else {
                c
            }
        })
        .collect()
}

/// Text width for the smooth-font looks (the modern skins, or a Winamp skin's playlist font).
fn sw(text: &str, px: f32) -> f32 {
    if skinned() {
        crate::winamp_ui::sans_width(text, skin_size(px))
    } else {
        mw(text, px)
    }
}

pub fn text_w(text: &str, px: f32) -> f32 {
    let text = &*case(text);
    if text.contains(DRAWN) {
        return drawn_split(text).iter().map(|s| s.map_or_else(|c| drawn_w(c, px), |s| text_w(s, px))).sum();
    }
    if skinned() || smooth(text) {
        return sw(text, px);
    }
    pw(text, spx(px))
}

// ------------------------------------------------------------------ atlas
const CW: usize = 8;
const CH: usize = 10;
const COLS: usize = 16;
const ROWS: usize = 6;
const TW: usize = COLS * CW;
const TH: usize = ROWS * CH;

static TEX: OnceLock<egui::TextureId> = OnceLock::new();

/// Build the glyph atlas. Keep the returned handle alive for as long as the app runs.
pub fn init(ctx: &egui::Context) -> egui::TextureHandle {
    let h = ctx.load_texture("backline-font", atlas(), egui::TextureOptions::NEAREST);
    let _ = TEX.set(h.id());
    let _ = CTX.set(ctx.clone());
    h
}

/// The glyphs, packed into one picture.
fn atlas() -> egui::ColorImage {
    let mut img = egui::ColorImage::new([TW, TH], Color32::TRANSPARENT);
    for i in 0..COUNT {
        let c = char::from_u32(FIRST + i as u32).unwrap_or('?');
        let g = glyph(c);
        let (ox, oy) = ((i % COLS) * CW, (i / COLS) * CH);
        for (ry, row) in g.iter().enumerate() {
            for cx in 0..5usize {
                if row & (0x10u8 >> cx) != 0 {
                    img.pixels[(oy + ry) * TW + ox + cx] = Color32::WHITE;
                }
            }
        }
    }
    img
}

// ------------------------------------------------------------------ drawing
fn draw_char(p: &egui::Painter, tex: egui::TextureId, c: char, x: f32, y: f32, px: f32, col: Color32) {
    let c = norm(c);
    let i = (c as u32 - FIRST) as usize;
    let (l, w) = metrics()[i];
    if w == 0 || c == ' ' {
        return;
    }
    let (ox, oy) = ((i % COLS) * CW + l as usize, (i / COLS) * CH);
    let uv = Rect::from_min_max(
        Pos2::new(ox as f32 / TW as f32, oy as f32 / TH as f32),
        Pos2::new((ox + w as usize) as f32 / TW as f32, (oy + 9) as f32 / TH as f32),
    );
    let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w as f32 * px, 9.0 * px));
    p.image(tex, r, uv, col);
}

/// Draw bitmap text. `anchor` is the left/center/right edge at the vertical center of the capitals.
/// Returns the text width.
pub fn ptext(p: &egui::Painter, anchor: Pos2, h: Align, text: &str, px: f32, color: Color32) -> f32 {
    let text = &*case(text);
    if text.contains(DRAWN) {
        return ptext_drawn(p, anchor, h, text, px, color);
    }
    if skinned() {
        return crate::winamp_ui::sans_text(p, anchor, h, text, skin_size(px), f32::INFINITY, color);
    }
    if smooth(text) {
        let w = mw(text, px);
        let al = match h {
            Align::Min => egui::Align2::LEFT_CENTER,
            Align::Center => egui::Align2::CENTER_CENTER,
            Align::Max => egui::Align2::RIGHT_CENTER,
        };
        // egui's default face is thin; a second pass half a pixel over gives it the weight small text needs
        // (not over a skin's own font: Arial and friends are drawn weighty enough, a second pass smears them)
        // (dark words on a light skin read thin too: they get it, at a lighter touch)
        let dark = (color.r() as u32 + color.g() as u32 + color.b() as u32) < 300;
        if !crate::winamp_ui::chrome_on() {
            p.text(Pos2::new(anchor.x + 0.45, anchor.y + 0.5), al, text, mfont(px), color);
        } else if dark {
            p.text(Pos2::new(anchor.x + 0.3, anchor.y + 0.5), al, text, mfont(px), color);
        }
        p.text(Pos2::new(anchor.x, anchor.y + 0.5), al, text, mfont(px), color);
        return w;
    }
    draw_dots(p, anchor, h, text, spx(px), color)
}

/// Pixel-font text whose dots are already `px` wide.
fn draw_dots(p: &egui::Painter, anchor: Pos2, h: Align, text: &str, px: f32, color: Color32) -> f32 {
    let w = pw(text, px);
    let Some(tex) = tex() else { return w };
    let mut x = snap(match h {
        Align::Min => anchor.x,
        Align::Center => anchor.x - w / 2.0,
        Align::Max => anchor.x - w,
    });
    let y = snap(anchor.y - 3.5 * px);
    crate::test_hooks::note_text(p, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 7.0 * px)), text);
    let clip = p.clip_rect();
    for c in text.chars() {
        let a = adv(c) * px;
        // skip what is entirely outside the clip rectangle (long lists, scrolling text)
        if x + a >= clip.min.x && x <= clip.max.x {
            draw_char(p, tex, c, x, y, px, color);
        }
        x += a;
    }
    w
}

// ------------------------------------------------------------------ drawn symbols
// The chord symbols no font draws well (a triangle for major 7, a small circle for diminished) are drawn as shapes,
// sized to the capitals of whatever font is on.
const DRAWN: [char; 6] = ['\u{0394}', '\u{00b0}', '\u{266D}', '\u{266F}', '\u{2191}', '\u{2193}'];

/// Text cut into runs of plain text (Ok) and drawn symbols (Err).
fn drawn_split(text: &str) -> Vec<Result<&str, char>> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if DRAWN.contains(&c) {
            if i > start {
                out.push(Ok(&text[start..i]));
            }
            out.push(Err(c));
            start = i + c.len_utf8();
        }
    }
    if start < text.len() {
        out.push(Ok(&text[start..]));
    }
    out
}

/// The height of the capitals, as drawn.
fn cap_h(px: f32) -> f32 {
    if skinned() || modern() {
        text_w("H", px) * 1.15
    } else {
        7.0 * spx(px)
    }
}

fn drawn_w(c: char, px: f32) -> f32 {
    let h = cap_h(px);
    if c == '\u{00b0}' {
        h * 0.6
    } else if c == '\u{266D}' {
        h * 0.62
    } else if c == '\u{266F}' {
        h * 0.86
    } else if c == '\u{2191}' || c == '\u{2193}' {
        h * 0.8
    } else {
        h * 1.05 + h * 0.2
    }
}

fn ptext_drawn(p: &egui::Painter, anchor: Pos2, h: Align, text: &str, px: f32, color: Color32) -> f32 {
    let w = text_w(text, px);
    let mut x = match h {
        Align::Min => anchor.x,
        Align::Center => anchor.x - w / 2.0,
        Align::Max => anchor.x - w,
    };
    let ch = cap_h(px);
    let line = (ch * 0.14).max(1.2);
    for run in drawn_split(text) {
        match run {
            Ok(s) => x += ptext(p, Pos2::new(x, anchor.y), Align::Min, s, px, color),
            Err('\u{00b0}') => {
                // a small ring at the top of the capitals
                let r = ch * 0.2;
                p.circle_stroke(Pos2::new(x + ch * 0.3, anchor.y - ch * 0.5 + r), r, egui::Stroke::new(line * 0.8, color));
                x += drawn_w('\u{00b0}', px);
            }
            Err('\u{266D}') => {
                // a flat: a stem the height of the capitals with a small rounded bowl at its foot
                let sx = x + ch * 0.14;
                let (top, bot) = (anchor.y - ch * 0.6, anchor.y + ch * 0.5);
                let s = egui::Stroke::new(line, color);
                p.line_segment([Pos2::new(sx, top), Pos2::new(sx, bot)], s);
                let mid = anchor.y + ch * 0.02;
                let bowl = vec![
                    Pos2::new(sx, mid),
                    Pos2::new(sx + ch * 0.22, mid - ch * 0.12),
                    Pos2::new(sx + ch * 0.38, mid + ch * 0.02),
                    Pos2::new(sx + ch * 0.3, mid + ch * 0.28),
                    Pos2::new(sx, bot),
                ];
                p.add(egui::Shape::line(bowl, s));
                x += drawn_w('\u{266D}', px);
            }
            Err('\u{266F}') => {
                // a sharp: two thin upright strokes well apart (the right one a touch higher), crossed by two bars
                // rising gently to the right, with room on both sides so it never runs into the next letter. The
                // strokes sit on whole pixels, so they stay crisp at small sizes.
                let ppp = p.ctx().pixels_per_point();
                let snap = |v: f32| ((v * ppp).floor() + 0.5) / ppp;
                let s = egui::Stroke::new(line.min(1.6), color);
                let (l, r) = (snap(x + ch * 0.26), snap(x + ch * 0.58));
                p.line_segment([Pos2::new(l, anchor.y - ch * 0.5), Pos2::new(l, anchor.y + ch * 0.64)], s);
                p.line_segment([Pos2::new(r, anchor.y - ch * 0.64), Pos2::new(r, anchor.y + ch * 0.5)], s);
                let bar = egui::Stroke::new(line * 1.25, color);
                for dy in [-0.24f32, 0.2] {
                    p.line_segment([Pos2::new(x + ch * 0.1, anchor.y + ch * (dy + 0.06)), Pos2::new(x + ch * 0.74, anchor.y + ch * (dy - 0.06))], bar);
                }
                x += drawn_w('\u{266F}', px);
            }
            Err(c @ ('\u{2191}' | '\u{2193}')) => {
                // an arrow up or down: a stem the height of the capitals, its head at the end it points to
                let s = egui::Stroke::new(line, color);
                let cx = x + ch * 0.4;
                let (top, bot) = (anchor.y - ch * 0.5, anchor.y + ch * 0.5);
                p.line_segment([Pos2::new(cx, top), Pos2::new(cx, bot)], s);
                let (tip, back) = if c == '\u{2191}' { (top, top + ch * 0.32) } else { (bot, bot - ch * 0.32) };
                p.line_segment([Pos2::new(cx - ch * 0.28, back), Pos2::new(cx, tip)], s);
                p.line_segment([Pos2::new(cx + ch * 0.28, back), Pos2::new(cx, tip)], s);
                x += drawn_w(c, px);
            }
            Err(c) => {
                // an upright triangle, as tall as the capitals
                let (l, r, top, bot) = (x + ch * 0.1, x + ch * 1.15, anchor.y - ch * 0.5, anchor.y + ch * 0.5);
                let pts = vec![Pos2::new((l + r) / 2.0, top), Pos2::new(r, bot), Pos2::new(l, bot)];
                p.add(egui::Shape::closed_line(pts, egui::Stroke::new(line, color)));
                x += drawn_w(c, px);
            }
        }
    }
    w
}

/// Like `ptext`, but shrinks the dot size until the text fits `max_w`.
pub fn ptext_fit(p: &egui::Painter, anchor: Pos2, h: Align, text: &str, px: f32, max_w: f32, color: Color32) {
    let text = &*case(text);
    if text.contains(DRAWN) {
        let mut k = px;
        while k > px * 0.5 && text_w(text, k) > max_w {
            k -= 0.05;
        }
        // still too long at half size: cut with "..."
        let mut t: Vec<char> = text.chars().collect();
        if text_w(text, k) > max_w {
            while !t.is_empty() && text_w(&format!("{}...", t.iter().collect::<String>()), k) > max_w {
                t.pop();
            }
            let cut: String = t.iter().collect::<String>().trim_end().to_string() + "...";
            ptext(p, anchor, h, &cut, k, color);
            return;
        }
        ptext(p, anchor, h, text, k, color);
        return;
    }
    if skinned() {
        // smaller first, so a chord name reads whole (cut with "..." only past half its size)
        let mut s = skin_size(px);
        let least = s * 0.5;
        while s > least && crate::winamp_ui::sans_width(text, s) > max_w {
            s -= 0.25;
        }
        crate::winamp_ui::sans_text(p, anchor, h, text, s, max_w, color);
        return;
    }
    if smooth(text) {
        // (smaller, but not past seven tenths of its size: then cut with "...", never past its room)
        let mut k = px;
        while k > px * 0.7 && mw(text, k) > max_w {
            k -= 0.05;
        }
        if mw(text, k) > max_w {
            let mut t: Vec<char> = text.chars().collect();
            while !t.is_empty() && mw(&format!("{}...", t.iter().collect::<String>()), k) > max_w {
                t.pop();
            }
            ptext(p, anchor, h, &(t.iter().collect::<String>().trim_end().to_string() + "..."), k, color);
        } else {
            ptext(p, anchor, h, text, k, color);
        }
        return;
    }
    let mut k = spx(px);
    let step = thick(1.0);
    while k > thick(1.0) && pw(text, k) > max_w {
        k -= step;
    }
    // (still too long at the smallest dots: cut with "...")
    if pw(text, k) > max_w {
        let mut t: Vec<char> = text.chars().collect();
        while !t.is_empty() && pw(&format!("{}...", t.iter().collect::<String>()), k) > max_w {
            t.pop();
        }
        draw_dots(p, anchor, h, &(t.iter().collect::<String>().trim_end().to_string() + "..."), k, color);
        return;
    }
    draw_dots(p, anchor, h, text, k, color);
}

/// `ptext_fit` that never cuts: smaller until the whole text fits (down to a quarter of its size). For chord
/// names: "Ab..." could be any Ab chord, a small Abmaj7 still says which (owner 2026-12-21).
pub fn ptext_whole(p: &egui::Painter, anchor: Pos2, h: Align, text: &str, px: f32, max_w: f32, color: Color32) {
    let k = whole_px(text, px, max_w);
    let t = &*case(text);
    // (the look's font has a smallest size; past it, a narrower one, small as it takes, before any "...")
    if !skinned() && !t.contains(DRAWN) && smooth(t) && mw(t, k) > max_w {
        let mut size = 11.0 * ui_scale();
        while size > 6.0 && smooth_w(t, size) > max_w {
            size -= 0.25;
        }
        let align = egui::Align2([h, Align::Center]);
        p.text(anchor, align, t, egui::FontId::proportional(size), color);
        return;
    }
    ptext_fit(p, anchor, h, text, k, max_w, color);
}

/// The size `text` fits `max_w` at, from `px` down to a quarter of it (`ptext_whole`'s).
pub fn whole_px(text: &str, px: f32, max_w: f32) -> f32 {
    let mut k = px;
    while k > px * 0.25 && text_w(text, k) > max_w {
        k *= 0.96;
    }
    k
}

/// Shorten with "..." so the text fits `max_w`.
pub fn fit(text: &str, px: f32, max_w: f32) -> String {
    if text_w(text, px) <= max_w {
        return text.to_string();
    }
    if skinned() || modern() {
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let t: String = chars[..mid].iter().collect::<String>().trim_end().to_string() + "...";
            if sw(&t, px) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let t: String = chars[..lo].iter().collect();
        return format!("{}...", t.trim_end());
    }
    let px = spx(px);
    let limit = max_w - pw("...", px) - px;
    let mut acc = 0.0f32;
    let mut end = 0usize;
    for (i, c) in text.char_indices() {
        let a = adv(c) * px;
        if acc + a - px > limit {
            break;
        }
        acc += a;
        end = i + c.len_utf8();
    }
    format!("{}...", text[..end].trim_end())
}

/// Greedy word wrap.
pub fn wrap(text: &str, px: f32, max_w: f32) -> Vec<String> {
    // (Studio's music sharps worked out on the whole text: a line cut from it can't tell "The standard #9" is about
    // a chord once "grip." went on to the next line)
    let text = &*if crate::studio::on() && text.contains('#') {
        std::borrow::Cow::Owned(music_sharps(text))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    if skinned() || modern() {
        let mut out: Vec<String> = Vec::new();
        for raw in text.split('\n') {
            let mut line = String::new();
            for word in raw.split(' ') {
                let t = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
                if sw(&t, px) > max_w && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    line = word.to_string();
                } else {
                    line = t;
                }
                // (a word wider than the line itself - a folder's path - broken where it reaches the edge)
                while sw(&line, px) > max_w && line.chars().count() > 1 {
                    let mut cut = String::new();
                    for c in line.chars() {
                        let next = format!("{}{}", cut, c);
                        if sw(&next, px) > max_w && !cut.is_empty() {
                            break;
                        }
                        cut = next;
                    }
                    let rest = line[cut.len()..].to_string();
                    out.push(cut);
                    line = rest;
                }
            }
            out.push(line);
        }
        return out;
    }
    let px = spx(px);
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let mut line = String::new();
        let mut w = 0.0f32;
        for c in raw.chars() {
            let a = adv(c) * px;
            if w + a - px > max_w && !line.is_empty() {
                match line.rfind(' ') {
                    Some(i) if i > 0 => {
                        let rest = line[i + 1..].to_string();
                        line.truncate(i);
                        out.push(line);
                        line = rest;
                    }
                    _ => out.push(std::mem::take(&mut line)),
                }
                w = line.chars().map(adv).sum::<f32>() * px;
            }
            line.push(c);
            w += a;
        }
        out.push(line);
    }
    out
}

/// A font file mapped from disk for the life of the app: its pages belong to the file, so tens of megabytes of
/// Japanese, Chinese and Korean letters cost almost no memory until (and unless) they are drawn. Kept as borrowed
/// bytes, egui uses them where they are instead of copying them for every screen scale.
fn map_font(path: &str) -> Option<&'static [u8]> {
    let f = std::fs::File::open(path).ok()?;
    // safety: system font files are not rewritten while they are installed and in use
    let m = unsafe { memmap2::Mmap::map(&f) }.ok()?;
    let m: &'static memmap2::Mmap = Box::leak(Box::new(m));
    Some(&m[..])
}

/// The system fonts that cover other scripts, from where the system keeps them (the first of each group that
/// is there): (name, file contents).
pub fn system_fallbacks() -> Vec<(String, &'static [u8])> {
    let groups: Vec<Vec<String>> = if cfg!(windows) {
        let w = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
        let f = |n: &str| format!(r"{}\Fonts\{}", w, n);
        vec![
            vec![f("segoeui.ttf")],
            vec![f("YuGothM.ttc"), f("msgothic.ttc"), f("meiryo.ttc")],
            vec![f("msyh.ttc"), f("simsun.ttc")],
            vec![f("malgun.ttf")],
            vec![f("seguisym.ttf")],
        ]
    } else {
        [
            vec!["/System/Library/Fonts/Hiragino Sans GB.ttc", "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"],
            vec!["/System/Library/Fonts/AppleSDGothicNeo.ttc"],
            vec!["/System/Library/Fonts/Supplemental/Arial Unicode.ttf", "/Library/Fonts/Arial Unicode.ttf"],
            vec!["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"],
        ]
        .into_iter()
        .map(|g| g.into_iter().map(String::from).collect())
        .collect()
    };
    let mut out = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        if let Some(bytes) = group.iter().find_map(|f| map_font(f)) {
            out.push((format!("system{}", i), bytes));
        }
    }
    out
}

#[cfg(test)]
mod script_tests {
    #[test]
    fn the_pixel_font_hands_on_what_it_cannot_draw() {
        // accented letters fold to plain ones; Japanese, Greek and the like go to the smooth font
        assert!(super::pixel_ok("Café Brasil - Ação"));
        assert!(super::pixel_ok("What? Yes."));
        // the rest of Latin goes to the smooth font (it has the letters); a skin's own font gets them folded
        assert!(!super::pixel_ok("Shōga"));
        assert_eq!(super::plain('ō'), 'o');
        assert_eq!(super::plain('ř'), 'r');
        assert!(!super::pixel_ok("坂本龍一"));
        assert!(!super::pixel_ok("Σαββατο"));
        if cfg!(windows) {
            assert!(!super::system_fallbacks().is_empty(), "Windows has fonts for other scripts");
        }
    }

    #[test]
    fn sharps_in_music_become_music_signs() {
        let s = '\u{266F}';
        assert_eq!(super::music_sharps("F#m7 G7(b9,#5)/B"), format!("F{s}m7 G7(b9,{s}5)/B"));
        assert_eq!(super::music_sharps("B G Ab Eb   (3 R #9 b5)"), format!("B G Ab Eb   (3 R {s}9 b5)"));
        assert_eq!(super::music_sharps("#5 and #9: a"), format!("{s}5 and {s}9: a"));
        assert_eq!(super::music_sharps("The standard #9 grip."), format!("The standard {s}9 grip."));
        assert_eq!(super::music_sharps("#9"), format!("{s}9"));
        assert_eq!(super::music_sharps("#1 hit, #10 of 12, #3"), "#1 hit, #10 of 12, #3");
        assert_eq!(super::music_sharps("Symphony #5 in C minor"), "Symphony #5 in C minor");
        assert_eq!(super::music_sharps("Nocturne #2"), "Nocturne #2");
    }
}

/// A fallback font's letters sit where egui puts them by that font's own height, so ones with tall line spacing
/// (Japanese, Chinese) ride high next to the main font. This moves them onto the main font's baseline.
pub fn baseline_tweak(main: &[u8], other: &[u8]) -> egui::FontTweak {
    use ab_glyph::{Font, FontRef, ScaleFont};
    let m = |b: &[u8]| {
        FontRef::try_from_slice(b).ok().map(|f| {
            let s = f.as_scaled(1.0);
            (s.ascent(), s.line_gap())
        })
    };
    match (m(main), m(other)) {
        // egui: baseline = ascent + (main height - this height) / 2; heights are 1 + line gap at this scale
        (Some((am, gm)), Some((ao, go))) => egui::FontTweak { y_offset_factor: am - ao - 0.5 * (gm - go), ..Default::default() },
        _ => egui::FontTweak::default(),
    }
}
