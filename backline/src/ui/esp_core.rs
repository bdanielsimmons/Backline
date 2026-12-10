//! EAR > EAR AND VOICE's theory, shared by its three parts: interval names, scale degrees and solfege, the level lists,
//! the chords, scales and drone harmonies, notes spelled for the staff, the drone's voicings and guitar shapes, and
//! the ranks a level earns.

/// The note names (the black keys as most tunes spell them).
pub const NOTE: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

pub fn pc_name(m: i32) -> &'static str {
    NOTE[m.rem_euclid(12) as usize]
}

/// A note with its octave (60 is C4).
pub fn note_name(m: i32) -> String {
    format!("{}{}", pc_name(m), m.div_euclid(12) - 1)
}

/// Each interval up to two octaves: its short name and its long one.
pub const IV: [(&str, &str); 25] = [
    ("Root", "root (same note)"),
    ("m2", "minor 2nd"),
    ("M2", "major 2nd"),
    ("m3", "minor 3rd"),
    ("M3", "major 3rd"),
    ("P4", "perfect 4th"),
    ("TT", "tritone"),
    ("P5", "perfect 5th"),
    ("m6", "minor 6th"),
    ("M6", "major 6th"),
    ("m7", "minor 7th"),
    ("M7", "major 7th"),
    ("P8", "octave"),
    ("m9", "minor 9th"),
    ("M9", "major 9th"),
    ("m10", "minor 10th"),
    ("M10", "major 10th"),
    ("P11", "perfect 11th"),
    ("#11", "aug 11th"),
    ("P12", "perfect 12th"),
    ("m13", "minor 13th"),
    ("M13", "major 13th"),
    ("m14", "minor 14th"),
    ("M14", "major 14th"),
    ("P15", "two octaves"),
];

pub fn iv_short(i: i32) -> String {
    IV.get(i.unsigned_abs() as usize).map_or_else(|| format!("{}", i), |v| v.0.to_string())
}

pub fn iv_long(i: i32) -> String {
    IV.get(i.unsigned_abs() as usize).map_or_else(|| format!("{} half steps", i), |v| v.1.to_string())
}

const DEG: [&str; 25] =
    ["1", "b2", "2", "b3", "3", "4", "#4/b5", "5", "#5/b6", "6", "b7", "7", "8", "b9", "9", "#9", "10", "11", "#11", "12", "b13", "13", "b14", "14", "15"];

/// An interval as a scale degree, read against the chord's other intervals (`set`): a tritone is a b5 beside a
/// minor 3rd or a 5th... and the #4 of a 7b5 is its b5.
pub fn deg(i: i32, set: &[i32]) -> String {
    let has = |k: i32| set.contains(&k);
    match i {
        6 => {
            // (a b5 beside a 4th, or over a minor 3rd, or in a dominant with no 5th: the 7b5's flat 5)
            if has(5) || (has(3) && !has(4)) || (has(4) && has(10) && !has(7) && !has(2)) {
                "b5".into()
            } else if !set.is_empty() {
                "#4".into()
            } else {
                "#4/b5".into()
            }
        }
        18 => "#11".into(),
        8 => {
            if set.is_empty() {
                "#5/b6".into()
            } else if has(4) && !has(7) {
                "#5".into()
            } else {
                "b6".into()
            }
        }
        15 => {
            if has(16) || has(4) || set.is_empty() {
                "#9".into()
            } else {
                "b10".into()
            }
        }
        _ => DEG.get(i.unsigned_abs() as usize).map_or_else(|| i.to_string(), |d| d.to_string()),
    }
}

fn sol_one(d: &str) -> String {
    let (acc, num) = match d.chars().next() {
        Some(c @ ('b' | '#')) => (Some(c), &d[1..]),
        _ => (None, d),
    };
    let Ok(n) = num.parse::<usize>() else { return d.to_string() };
    if n == 0 {
        return d.to_string();
    }
    let base = (n - 1) % 7;
    let up = (n - 1) / 7;
    let name = match acc {
        None => ["Do", "Re", "Mi", "Fa", "Sol", "La", "Ti"][base],
        Some('b') => ["Ti", "Ra", "Me", "Mi", "Se", "Le", "Te"][base],
        _ => ["Di", "Ri", "Fa", "Fi", "Si", "Li", "Do"][base],
    };
    format!("{}{}", name, "'".repeat(up))
}

/// An interval in movable-do solfege (the root is Do; a ' for each octave up).
pub fn solf(i: i32, set: &[i32]) -> String {
    if i < 0 {
        let a = (-i) % 12;
        let pc = if a == 0 { 0 } else { 12 - a };
        let neg: Vec<i32> = set.iter().map(|x| -x).collect();
        return format!("\u{2193}{}", solf(pc, &neg).replace('\'', ""));
    }
    if i == 0 {
        return "Do".into();
    }
    deg(i, set).split('/').map(sol_one).collect::<Vec<_>>().join("/")
}

// ------------------------------------------------------------------ the levels

/// A level: the highest interval above the root, how far below it goes (a fixed key), the root itself in play,
/// above only; its name.
#[derive(Clone)]
pub struct Level {
    pub max: i32,
    pub down: i32,
    pub zero: bool,
    pub up: bool,
    pub name: String,
}

/// Scales (and chords): how far up the scale.
pub fn levels() -> Vec<Level> {
    [(2, "Within a 2nd"), (4, "Within a 3rd"), (5, "Within a 4th"), (7, "Within a 5th"), (9, "Within a 6th"), (12, "Within an octave"), (19, "Octave + 5th"), (24, "Two octaves")]
        .iter()
        .map(|(m, n)| Level { max: *m, down: 0, zero: false, up: true, name: n.to_string() })
        .collect()
}

/// Intervals: each level adds the next interval up.
pub fn ilevels() -> Vec<Level> {
    (1..=24)
        .map(|n| {
            let name = match n {
                1 => "Root or half step".to_string(),
                2 => "Adds the whole step".to_string(),
                24 => "Adds two octaves".to_string(),
                _ => format!("Adds the {}", iv_long(n)),
            };
            Level { max: n, down: 0, zero: true, up: true, name }
        })
        .collect()
}

/// Intervals in a fixed key: above and below the key's note, a step at a time.
pub fn flevels() -> Vec<Level> {
    let t: [(i32, i32, &str); 27] = [
        (1, 0, "Root or half step above"),
        (2, 0, "Adds the whole step above"),
        (2, 1, "Adds the half step below"),
        (2, 2, "Adds the whole step below"),
        (3, 2, "Adds the minor 3rd above"),
        (3, 3, "Adds the minor 3rd below"),
        (4, 3, "Adds the major 3rd above"),
        (4, 4, "Adds the major 3rd below"),
        (5, 4, "Adds the perfect 4th above"),
        (5, 5, "Adds the perfect 4th below"),
        (6, 5, "Adds the tritone above"),
        (6, 6, "Adds the tritone below"),
        (7, 6, "Adds the perfect 5th above"),
        (7, 7, "Adds the perfect 5th below"),
        (8, 7, "Adds the minor 6th above"),
        (8, 8, "Adds the minor 6th below"),
        (9, 8, "Adds the major 6th above"),
        (9, 9, "Adds the major 6th below"),
        (10, 9, "Adds the minor 7th above"),
        (10, 10, "Adds the minor 7th below"),
        (11, 10, "Adds the major 7th above"),
        (11, 11, "Adds the major 7th below"),
        (12, 11, "Adds the octave above"),
        (12, 12, "Adds the octave below"),
        (16, 16, "Within a 10th"),
        (19, 19, "Within a 12th"),
        (24, 24, "Within a 15th"),
    ];
    t.iter().map(|(m, d, n)| Level { max: *m, down: *d, zero: true, up: *d == 0, name: n.to_string() }).collect()
}

/// The answer choices a level gives: below the root first (a fixed key), then the root and up.
pub fn level_ivs(l: &Level, fixed: bool) -> Vec<i32> {
    let mut v = Vec::new();
    if fixed && !l.up {
        let d = if l.down > 0 { l.down } else { l.max };
        v.extend(-d..=-1);
    }
    v.extend((if l.zero { 0 } else { 1 })..=l.max);
    v
}

/// The note a fixed key's questions start on: C to F# from middle C up, G to B below it.
pub fn key_root(key: u8) -> i32 {
    let pc = key as i32 % 12;
    if pc <= 6 {
        60 + pc
    } else {
        48 + pc
    }
}

// ------------------------------------------------------------------ chords, scales, harmonies

pub struct TChord {
    pub id: &'static str,
    pub group: usize,
    pub name: &'static str,
    pub short: &'static str,
    pub iv: &'static [i32],
}

/// The chord sets: triads, inversions, sus, 7th chords, 9ths and up.
pub const CHORD_GROUPS: [&str; 5] = ["Triads", "Inversions", "Sus", "7th chords", "9th, 11th, 13th"];

const fn tc(id: &'static str, group: usize, name: &'static str, short: &'static str, iv: &'static [i32]) -> TChord {
    TChord { id, group, name, short, iv }
}

pub const CHORDS: [TChord; 25] = [
    tc("maj", 0, "Major triad", "Major", &[4, 7]),
    tc("min", 0, "Minor triad", "Minor", &[3, 7]),
    tc("dim", 0, "Diminished triad", "Dim", &[3, 6]),
    tc("aug", 0, "Augmented triad", "Aug", &[4, 8]),
    tc("maj1", 1, "Major triad, 1st inversion", "Major 1st inv", &[3, 8]),
    tc("maj2", 1, "Major triad, 2nd inversion", "Major 2nd inv", &[5, 9]),
    tc("min1", 1, "Minor triad, 1st inversion", "Minor 1st inv", &[4, 9]),
    tc("min2", 1, "Minor triad, 2nd inversion", "Minor 2nd inv", &[5, 8]),
    tc("dim1", 1, "Diminished triad, 1st inversion", "Dim 1st inv", &[3, 9]),
    tc("dim2", 1, "Diminished triad, 2nd inversion", "Dim 2nd inv", &[6, 9]),
    tc("sus2", 2, "Sus2 chord", "Sus2", &[2, 7]),
    tc("sus4", 2, "Sus4 chord", "Sus4", &[5, 7]),
    tc("maj7", 3, "Major 7th chord", "Maj7", &[4, 7, 11]),
    tc("dom7", 3, "Dominant 7th chord", "Dom7", &[4, 7, 10]),
    tc("min7", 3, "Minor 7th chord", "Min7", &[3, 7, 10]),
    tc("hdim7", 3, "Half-diminished 7th chord", "m7b5", &[3, 6, 10]),
    tc("dim7", 3, "Diminished 7th chord", "Dim7", &[3, 6, 9]),
    tc("maj9", 4, "Major 9th chord", "Maj9", &[4, 7, 11, 14]),
    tc("dom9", 4, "Dominant 9th chord", "Dom9", &[4, 7, 10, 14]),
    tc("min9", 4, "Minor 9th chord", "Min9", &[3, 7, 10, 14]),
    tc("min11", 4, "Minor 11th chord", "Min11", &[3, 7, 10, 14, 17]),
    tc("maj7s11", 4, "Major 7th #11 (Lydian) chord", "Maj7#11", &[4, 7, 11, 14, 18]),
    tc("dom13", 4, "Dominant 13th chord", "Dom13", &[4, 7, 10, 14, 21]),
    tc("maj13", 4, "Major 13th chord", "Maj13", &[4, 7, 11, 14, 18, 21]),
    tc("min13", 4, "Minor 13th chord", "Min13", &[3, 7, 10, 14, 17, 21]),
];

pub struct Scale {
    pub id: &'static str,
    pub group: usize,
    pub name: &'static str,
    pub short: &'static str,
    pub deg: &'static [i32],
}

pub const SCALE_GROUPS: [&str; 6] = ["Major & minor", "Modes", "Pentatonic & blues", "Whole tone & diminished", "Jazz", "Exotic"];

const fn sc(id: &'static str, group: usize, name: &'static str, short: &'static str, deg: &'static [i32]) -> Scale {
    Scale { id, group, name, short, deg }
}

pub const SCALES: [Scale; 40] = [
    sc("major", 0, "Major (Ionian)", "Major", &[0, 2, 4, 5, 7, 9, 11]),
    sc("natmin", 0, "Natural minor (Aeolian)", "Natural minor", &[0, 2, 3, 5, 7, 8, 10]),
    sc("harmin", 0, "Harmonic minor", "Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    sc("melmin", 0, "Melodic minor", "Melodic minor", &[0, 2, 3, 5, 7, 9, 11]),
    sc("dorian", 1, "Dorian", "Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    sc("phryg", 1, "Phrygian", "Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    sc("lydian", 1, "Lydian", "Lydian", &[0, 2, 4, 6, 7, 9, 11]),
    sc("mixo", 1, "Mixolydian", "Mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    sc("locr", 1, "Locrian", "Locrian", &[0, 1, 3, 5, 6, 8, 10]),
    sc("majpen", 2, "Major pentatonic", "Major pent", &[0, 2, 4, 7, 9]),
    sc("minpen", 2, "Minor pentatonic", "Minor pent", &[0, 3, 5, 7, 10]),
    sc("blues", 2, "Blues", "Blues", &[0, 3, 5, 6, 7, 10]),
    sc("whole", 3, "Whole tone", "Whole tone", &[0, 2, 4, 6, 8, 10]),
    sc("dimhw", 3, "Diminished (half-whole)", "Dim half-whole", &[0, 1, 3, 4, 6, 7, 9, 10]),
    sc("dimwh", 3, "Diminished (whole-half)", "Dim whole-half", &[0, 2, 3, 5, 6, 8, 9, 11]),
    sc("lyddom", 4, "Lydian dominant", "Lydian dom", &[0, 2, 4, 6, 7, 9, 10]),
    sc("altered", 4, "Altered (Super Locrian)", "Altered", &[0, 1, 3, 4, 6, 8, 10]),
    sc("lydaug", 4, "Lydian augmented", "Lydian aug", &[0, 2, 4, 6, 8, 9, 11]),
    sc("phrdom", 4, "Phrygian dominant", "Phrygian dom", &[0, 1, 4, 5, 7, 8, 10]),
    sc("harmaj", 4, "Harmonic major", "Harmonic major", &[0, 2, 4, 5, 7, 8, 11]),
    sc("bebdom", 4, "Bebop dominant", "Bebop dom", &[0, 2, 4, 5, 7, 9, 10, 11]),
    sc("bebmaj", 4, "Bebop major", "Bebop major", &[0, 2, 4, 5, 7, 8, 9, 11]),
    sc("bebdor", 4, "Bebop dorian", "Bebop dorian", &[0, 2, 3, 4, 5, 7, 9, 10]),
    sc("augsc", 4, "Augmented (hexatonic)", "Augmented", &[0, 3, 4, 7, 8, 11]),
    sc("hungmin", 5, "Hungarian minor", "Hungarian minor", &[0, 2, 3, 6, 7, 8, 11]),
    sc("hungmaj", 5, "Hungarian major", "Hungarian major", &[0, 3, 4, 6, 7, 9, 10]),
    sc("dblharm", 5, "Double harmonic (Byzantine)", "Double harmonic", &[0, 1, 4, 5, 7, 8, 11]),
    sc("neomaj", 5, "Neapolitan major", "Neapolitan major", &[0, 1, 3, 5, 7, 9, 11]),
    sc("neomin", 5, "Neapolitan minor", "Neapolitan minor", &[0, 1, 3, 5, 7, 8, 11]),
    sc("enigma", 5, "Enigmatic", "Enigmatic", &[0, 1, 4, 6, 8, 10, 11]),
    sc("persian", 5, "Persian", "Persian", &[0, 1, 4, 5, 6, 8, 11]),
    sc("romanian", 5, "Romanian minor (Ukrainian Dorian)", "Romanian minor", &[0, 2, 3, 6, 7, 9, 10]),
    sc("arabian", 5, "Arabian (major Locrian)", "Arabian", &[0, 2, 4, 5, 6, 8, 10]),
    sc("oriental", 5, "Oriental", "Oriental", &[0, 1, 4, 5, 6, 9, 10]),
    sc("spanish8", 5, "Spanish 8-tone", "Spanish 8-tone", &[0, 1, 3, 4, 5, 6, 8, 10]),
    sc("prometh", 5, "Prometheus", "Prometheus", &[0, 2, 4, 6, 9, 10]),
    sc("hirajo", 5, "Hirajoshi", "Hirajoshi", &[0, 2, 3, 7, 8]),
    sc("insen", 5, "In-sen", "In-sen", &[0, 1, 5, 7, 10]),
    sc("kumoi", 5, "Kumoi", "Kumoi", &[0, 2, 3, 7, 9]),
    sc("pelog", 5, "Pelog (12-tone approximation)", "Pelog", &[0, 1, 3, 7, 8]),
];

/// The first notes of a scale, up to `max` half steps over its root (an octave up and its top note too).
pub fn fragment(s: &Scale, max: i32) -> Vec<i32> {
    s.deg.iter().copied().chain(s.deg.iter().map(|d| d + 12)).chain(std::iter::once(24)).filter(|d| *d > 0 && *d <= max).collect()
}

pub struct Harm {
    pub id: &'static str,
    pub group: usize,
    pub name: &'static str,
    pub sym: &'static str,
    pub iv: &'static [i32],
}

/// The drone's sets: triads, sus, 6th chords, 7th chords, altered 7ths, 9ths and up.
pub const HARM_GROUPS: [&str; 6] = ["Triads", "Sus", "6th chords", "7th chords", "Altered 7ths", "9ths & up"];

const fn hm(id: &'static str, group: usize, name: &'static str, sym: &'static str, iv: &'static [i32]) -> Harm {
    Harm { id, group, name, sym, iv }
}

pub const HARM: [Harm; 31] = [
    hm("maj", 0, "Major", "", &[4, 7]),
    hm("min", 0, "Minor", "m", &[3, 7]),
    hm("dim", 0, "Diminished", "\u{00b0}", &[3, 6]),
    hm("aug", 0, "Augmented", "+", &[4, 8]),
    hm("sus2", 1, "Sus2", "sus2", &[2, 7]),
    hm("sus4", 1, "Sus4", "sus4", &[5, 7]),
    hm("7sus4", 1, "Dominant 7 sus4", "7sus4", &[5, 7, 10]),
    hm("6", 2, "Major 6", "6", &[4, 7, 9]),
    hm("m6", 2, "Minor 6", "m6", &[3, 7, 9]),
    hm("69", 2, "6/9", "6/9", &[4, 7, 9, 14]),
    hm("maj7", 3, "Major 7", "maj7", &[4, 7, 11]),
    hm("dom7", 3, "Dominant 7", "7", &[4, 7, 10]),
    hm("min7", 3, "Minor 7", "m7", &[3, 7, 10]),
    hm("m7b5", 3, "Half-diminished", "m7\u{266D}5", &[3, 6, 10]),
    hm("dim7", 3, "Diminished 7", "\u{00b0}7", &[3, 6, 9]),
    hm("mmaj7", 3, "Minor-major 7", "m(maj7)", &[3, 7, 11]),
    hm("maj7s5", 3, "Augmented major 7", "maj7\u{266F}5", &[4, 8, 11]),
    hm("7b9", 4, "Dominant 7 \u{266D}9", "7\u{266D}9", &[4, 7, 10, 13]),
    hm("7s9", 4, "Dominant 7 \u{266F}9", "7\u{266F}9", &[4, 7, 10, 15]),
    hm("7s5", 4, "Dominant 7 \u{266F}5", "7\u{266F}5", &[4, 8, 10]),
    hm("7b5", 4, "Dominant 7 \u{266D}5", "7\u{266D}5", &[4, 6, 10]),
    hm("7s11", 4, "Dominant 7 \u{266F}11", "7\u{266F}11", &[4, 7, 10, 18]),
    hm("add9", 5, "Add 9", "add9", &[4, 7, 14]),
    hm("madd9", 5, "Minor add 9", "m(add9)", &[3, 7, 14]),
    hm("maj9", 5, "Major 9", "maj9", &[4, 7, 11, 14]),
    hm("dom9", 5, "Dominant 9", "9", &[4, 7, 10, 14]),
    hm("min9", 5, "Minor 9", "m9", &[3, 7, 10, 14]),
    hm("min11", 5, "Minor 11", "m11", &[3, 7, 10, 14, 17]),
    hm("maj7s11", 5, "Major 7 \u{266F}11 (Lydian)", "maj7\u{266F}11", &[4, 7, 11, 14, 18]),
    hm("dom13", 5, "Dominant 13", "13", &[4, 7, 10, 14, 21]),
    hm("maj13", 5, "Major 13", "maj13", &[4, 7, 11, 14, 21]),
];

pub fn harm_real() -> &'static [Harm] {
    &HARM
}

/// The drone's levels: each one's name and the harmonies it adds.
pub const DR_LEVELS: [(&str, &[&str]); 10] = [
    ("Major & minor", &["maj", "min"]),
    ("+ Sus2 & sus4", &["sus2", "sus4"]),
    ("+ Dim & aug", &["dim", "aug"]),
    ("+ Maj7, m7, m(maj7), 7", &["maj7", "min7", "mmaj7", "dom7"]),
    ("+ m7\u{266D}5, \u{00b0}7, maj7\u{266F}5, 7sus4", &["m7b5", "dim7", "maj7s5", "7sus4"]),
    ("+ 6, m6, 6/9", &["6", "m6", "69"]),
    ("+ Add9 & m(add9)", &["add9", "madd9"]),
    ("+ Maj9, 9, m9", &["maj9", "dom9", "min9"]),
    ("+ Altered 7ths", &["7b9", "7s9", "7s5", "7b5", "7s11"]),
    ("+ 11ths & 13ths", &["min11", "maj7s11", "dom13", "maj13"]),
];

/// The harmonies in play: a level's (every one added up to it, in HARM's order), or your own sets.
pub fn dr_pool(level: u8, groups: &[bool; 6]) -> Vec<usize> {
    if (level as usize) < DR_LEVELS.len() {
        let ids: Vec<&str> = DR_LEVELS[..=level as usize].iter().flat_map(|l| l.1.iter().copied()).collect();
        return (0..31).filter(|&k| ids.contains(&HARM[k].id)).collect();
    }
    let v: Vec<usize> = (0..31).filter(|&k| groups[HARM[k].group]).collect();
    if v.is_empty() {
        (0..31).filter(|&k| HARM[k].group == 0).collect()
    } else {
        v
    }
}

// ------------------------------------------------------------------ spelling

/// Each root's spelling: a letter (C = 0) and its sharp or flat.
const ROOT_SPELL: [(i32, i32); 12] = [(0, 0), (0, 1), (1, 0), (2, -1), (2, 0), (3, 0), (3, 1), (4, 0), (5, -1), (5, 0), (6, -1), (6, 0)];
const NAT: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
pub const LET: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];

/// A note spelled: its staff step (C4 = 28: octave * 7 + letter) and its sharps (+) or flats (-).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spelt {
    pub dia: i32,
    pub acc: i32,
}

impl Spelt {
    /// Its name: the letter and its sharps or flats as signs.
    pub fn name(&self) -> String {
        format!("{}{}", LET[self.dia.rem_euclid(7) as usize], acc_str(self.acc))
    }
    pub fn name_oct(&self) -> String {
        format!("{}{}", self.name(), self.dia.div_euclid(7))
    }
}

pub fn acc_str(acc: i32) -> &'static str {
    match acc {
        -2 => "\u{266D}\u{266D}",
        -1 => "\u{266D}",
        1 => "\u{266F}",
        2 => "\u{266F}\u{266F}",
        _ => "",
    }
}

/// A note spelled on its own (as the roots are).
pub fn spell_pc(m: i32) -> Spelt {
    let (l, a) = ROOT_SPELL[m.rem_euclid(12) as usize];
    let oct = (m - a).div_euclid(12) - 1;
    Spelt { dia: oct * 7 + l, acc: a }
}

/// The root spelled as the roots are, and the note `i` half steps from it spelled as that degree of it (read against
/// the other intervals, `set`).
pub fn spell(root: i32, i: i32, set: &[i32]) -> Spelt {
    let (rl, _) = ROOT_SPELL[root.rem_euclid(12) as usize];
    let abs_set: Vec<i32> = set.iter().map(|x| x.abs()).collect();
    let d = deg(i.abs(), &abs_set);
    let first = d.split('/').next().unwrap_or("1");
    let n: i32 = first.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(1);
    let num = if i < 0 { -(n - 1) } else { n - 1 };
    let r_oct = root.div_euclid(12) - 1;
    let dia = r_oct * 7 + rl + num;
    let m = root + i;
    let mut best: Option<Spelt> = None;
    for dd in [dia - 7, dia, dia + 7] {
        let nat = (dd.div_euclid(7) + 1) * 12 + NAT[dd.rem_euclid(7) as usize];
        let acc = m - nat;
        if acc.abs() <= 2 && best.is_none_or(|b| acc.abs() < b.acc.abs()) {
            best = Some(Spelt { dia: dd, acc });
        }
    }
    best.unwrap_or_else(|| spell_pc(m))
}

/// A note of a chord spelled as the chord's own degree for its pitch class (a #5 stays sharp), in its own octave.
pub fn spell_in(root: i32, m: i32, iv: &[i32]) -> Spelt {
    let pc = (m - root).rem_euclid(12);
    let i = if pc == 0 { 0 } else { iv.iter().copied().find(|x| x.rem_euclid(12) == pc).unwrap_or(pc) };
    let s = spell(root, i, iv);
    // moved by whole octaves to the note itself
    let nat = (s.dia.div_euclid(7) + 1) * 12 + NAT[s.dia.rem_euclid(7) as usize] + s.acc;
    let shift = (m - nat).div_euclid(12);
    Spelt { dia: s.dia + shift * 7, acc: s.acc }
}

// ------------------------------------------------------------------ the drone's voicings

pub fn dr_tones(h: &Harm) -> Vec<i32> {
    std::iter::once(0).chain(h.iv.iter().copied()).collect()
}

/// How many inversions a harmony has: its tones under an octave, four at most.
pub fn dr_inv_count(h: &Harm) -> usize {
    dr_tones(h).iter().filter(|t| **t < 12).count().min(4)
}

/// A drone tone's degree ("R" for the root; the 3 of a 10th still a 3).
pub fn dr_deg(i: i32, iv: &[i32]) -> String {
    if i == 0 {
        return "R".into();
    }
    deg(i, iv).split('/').next().unwrap_or("").to_string()
}

/// A note of the drone named by its degree in the harmony.
pub fn dr_lab_of(root: i32, m: i32, iv: &[i32]) -> String {
    let pc = (m - root).rem_euclid(12);
    if pc == 0 {
        return "R".into();
    }
    match iv.iter().copied().find(|x| x.rem_euclid(12) == pc) {
        Some(i) => dr_deg(i, iv),
        None => "?".into(),
    }
}

/// The ranges a close stack may grow to.
const RANGE_SPAN: [i32; 5] = [0, 12, 16, 19, 24];

/// The harmony stacked up from the inversion's bass, each tone once in turn, on round again while it fits the range;
/// moved down an octave while it's high and there's room.
pub fn dr_stack(h: &Harm, r: i32, b: usize, range: u8) -> Vec<i32> {
    let t = dr_tones(h);
    let n = t.len();
    let span = RANGE_SPAN[(range as usize).min(4)];
    let mut bass = r + t[b % n] % 12;
    if bass > 59 {
        bass -= 12;
    }
    let mut out = vec![bass];
    let mut prev = bass;
    for k in 1..64 {
        let pc = (r + t[(b + k) % n]).rem_euclid(12);
        let mut m = prev + 1;
        while m.rem_euclid(12) != pc {
            m += 1;
        }
        if k >= n && m - bass > span {
            break;
        }
        out.push(m);
        prev = m;
    }
    while out.last().is_some_and(|t| *t > 86) && out[0] - 12 >= 36 {
        for x in out.iter_mut() {
            *x -= 12;
        }
    }
    out
}

/// Where on the neck: anywhere, open position, or around a fret.
pub const POS: [(&str, i32); 7] = [("Any", -1), ("Open", 0), ("3rd fret", 3), ("5th fret", 5), ("7th fret", 7), ("9th fret", 9), ("12th fret", 12)];
/// Standard tuning, low E first.
pub const TUNE: [i32; 6] = [40, 45, 50, 55, 59, 64];

fn in_position(frets: &[i32; 6], pos: i32) -> bool {
    if pos < 0 {
        return true;
    }
    let fr: Vec<i32> = frets.iter().copied().filter(|f| *f > 0).collect();
    let lo = fr.iter().min().copied().unwrap_or(0);
    let hi = fr.iter().max().copied().unwrap_or(0);
    if pos == 0 {
        hi <= 4 && frets.contains(&0)
    } else {
        lo >= pos - 1 && hi <= pos + 4
    }
}

/// The best grip for the harmony with the inversion's tone in the bass, in one hand's reach (four frets, four
/// fingers, notes on the lowest fret barred), every tone it needs in it (the 5th may go; the 9th of a 13th too),
/// at the position asked: the cheapest by low frets, few gaps, many strings, a small stretch.
fn guitar_shape_in(h: &Harm, r: i32, b: usize, pos: i32) -> Option<[i32; 6]> {
    let t = dr_tones(h);
    let bass_pc = (r + t[b % t.len()]).rem_euclid(12);
    let pcs: Vec<i32> = {
        let mut v: Vec<i32> = t.iter().map(|x| (r + x).rem_euclid(12)).collect();
        v.sort();
        v.dedup();
        v
    };
    let mut optional: Vec<i32> = Vec::new();
    if h.iv.len() >= 3 && h.iv.contains(&7) && t[b % t.len()] != 7 {
        optional.push((r + 7).rem_euclid(12));
    }
    if h.id == "dom13" || h.id == "maj13" {
        optional.push((r + 14).rem_euclid(12));
    }
    let need: Vec<i32> = pcs.iter().copied().filter(|p| !optional.contains(p)).collect();
    let starts: Vec<i32> = if pos < 0 {
        (0..=12).collect()
    } else if pos == 0 {
        vec![0, 1]
    } else {
        vec![pos - 1, pos, pos + 1]
    };
    let mut best: Option<(f32, [i32; 6])> = None;
    for base in starts {
        let opts: Vec<Vec<i32>> = (0..6)
            .map(|s| {
                let mut o = vec![-1];
                if base <= 3 && pcs.contains(&TUNE[s].rem_euclid(12)) {
                    o.push(0);
                }
                let lo = base.max(1);
                for f in lo..lo + 4 {
                    if pcs.contains(&(TUNE[s] + f).rem_euclid(12)) {
                        o.push(f);
                    }
                }
                o
            })
            .collect();
        let mut pick = [0usize; 6];
        loop {
            let frets: [i32; 6] = std::array::from_fn(|s| opts[s][pick[s]]);
            if let Some(c) = shape_cost(&frets, &pcs, &need, bass_pc, pos) {
                if best.is_none_or(|(bc, _)| c < bc) {
                    best = Some((c, frets));
                }
            }
            // next combination
            let mut s = 5;
            loop {
                pick[s] += 1;
                if pick[s] < opts[s].len() {
                    break;
                }
                pick[s] = 0;
                if s == 0 {
                    break;
                }
                s -= 1;
            }
            if pick.iter().all(|p| *p == 0) {
                break;
            }
        }
    }
    best.map(|b| b.1)
}

fn shape_cost(frets: &[i32; 6], pcs: &[i32], need: &[i32], bass_pc: i32, pos: i32) -> Option<f32> {
    let sounding: Vec<usize> = (0..6).filter(|&s| frets[s] >= 0).collect();
    let n = sounding.len();
    if n < 3 || n < (need.len() + 1).min(4) {
        return None;
    }
    if (TUNE[sounding[0]] + frets[sounding[0]]).rem_euclid(12) != bass_pc {
        return None;
    }
    let got: Vec<i32> = sounding.iter().map(|&s| (TUNE[s] + frets[s]).rem_euclid(12)).collect();
    if !need.iter().all(|p| got.contains(p)) {
        return None;
    }
    let fretted: Vec<i32> = sounding.iter().map(|&s| frets[s]).filter(|f| *f > 0).collect();
    let (min_f, max_f) = (fretted.iter().min().copied().unwrap_or(0), fretted.iter().max().copied().unwrap_or(0));
    if max_f - min_f > 3 {
        return None;
    }
    let at_min = fretted.iter().filter(|f| **f == min_f).count();
    let fingers = fretted.len() - if at_min > 1 { at_min - 1 } else { 0 };
    if fingers > 4 || !in_position(frets, pos) {
        return None;
    }
    let gaps = (sounding[0]..=sounding[n - 1]).filter(|s| frets[*s] < 0).count();
    let mut distinct = got.clone();
    distinct.sort();
    distinct.dedup();
    let has_open = sounding.iter().any(|&s| frets[s] == 0);
    let c = min_f as f32 * 0.9
        + gaps as f32 * 7.0
        + (6 - n) as f32 * 1.3
        + (max_f - min_f) as f32 * 0.6
        + if at_min > 1 && fretted.len() > 4 { 1.5 } else { 0.0 }
        + if distinct.len() < pcs.len() { 1.0 } else { 0.0 }
        + if has_open && max_f >= 4 { 3.5 } else { 0.0 }
        + if has_open && min_f >= 3 { 2.0 } else { 0.0 }
        + if frets[5] < 0 && n < 5 { 0.8 } else { 0.0 };
    Some(c)
}

/// A grip for the harmony: at the position asked if there's one there (and so in position), else anywhere.
pub fn guitar_shape(h: &Harm, r: i32, b: usize, pos: i32) -> Option<([i32; 6], bool)> {
    if let Some(f) = guitar_shape_in(h, r, b, pos) {
        return Some((f, true));
    }
    guitar_shape_in(h, r, b, -1).map(|f| (f, pos < 0))
}

/// A grip's notes, low to high (strings not played left out).
pub fn midi_of_frets(frets: &[i32; 6]) -> Vec<i32> {
    (0..6).filter(|&s| frets[s] >= 0).map(|s| TUNE[s] + frets[s]).collect()
}

/// The exact notes on the neck, each on a higher string than the one under it, in one hand (or an octave either
/// way): the grip, how far it moved, and whether it's at the position asked.
pub fn guitar_exact(notes: &[i32], pos: i32) -> Option<([i32; 6], i32, bool)> {
    let mut ns = notes.to_vec();
    ns.sort();
    if ns.len() < 2 || ns.len() > 6 {
        return None;
    }
    let mut found: Vec<(bool, i32, f32, [i32; 6])> = Vec::new();
    for shift in [0, -12, 12] {
        let target: Vec<i32> = ns.iter().map(|m| m + shift).collect();
        // every way of giving the notes strictly rising strings
        fn walk(target: &[i32], k: usize, from: usize, cur: &mut [i32; 6], out: &mut Vec<[i32; 6]>) {
            if k == target.len() {
                out.push(*cur);
                return;
            }
            for s in from..6 {
                let f = target[k] - TUNE[s];
                if (0..=17).contains(&f) {
                    cur[s] = f;
                    walk(target, k + 1, s + 1, cur, out);
                    cur[s] = -1;
                }
            }
        }
        let mut all = Vec::new();
        walk(&target, 0, 0, &mut [-1; 6], &mut all);
        for fr in all {
            let fretted: Vec<i32> = fr.iter().copied().filter(|f| *f > 0).collect();
            let (min_f, max_f) = (fretted.iter().min().copied().unwrap_or(0), fretted.iter().max().copied().unwrap_or(0));
            let span = max_f - min_f;
            let at_min = fretted.iter().filter(|f| **f == min_f).count();
            let fingers = fretted.len() - if at_min > 1 { at_min - 1 } else { 0 };
            if span > 4 || fingers > 4 {
                continue;
            }
            let sounding: Vec<usize> = (0..6).filter(|&s| fr[s] >= 0).collect();
            let gaps = (sounding[0]..=*sounding.last().unwrap_or(&0)).filter(|s| fr[*s] < 0).count();
            let has_open = fr.contains(&0);
            let ip = in_position(&fr, pos);
            let cost = if ip { 0.0 } else { 100.0 }
                + gaps as f32 * 4.0
                + span as f32 * 0.8
                + if span > 3 { 3.0 } else { 0.0 }
                + min_f as f32 * 0.25
                + if has_open && max_f >= 5 { 2.5 } else { 0.0 };
            found.push((ip, shift, cost, fr));
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.abs().cmp(&b.1.abs())).then(a.2.total_cmp(&b.2)));
    found.first().map(|f| (f.3, f.1, f.0))
}

/// A voicing: close (stacked), spread (root an octave down, the 3rd up to a 10th), or a guitar grip. The notes, the
/// kind it came out as (a grip that can't be found falls back to close), the grip and whether it's in position.
pub fn dr_build(h: &Harm, r: i32, b: usize, kind: u8, range: u8, pos: i32) -> (Vec<i32>, u8, Option<[i32; 6]>, bool) {
    if kind == 3 {
        if let Some((fr, ip)) = guitar_shape(h, r, b, pos) {
            return (midi_of_frets(&fr), 3, Some(fr), ip);
        }
        return (dr_stack(h, r, b, 0), 0, None, true);
    }
    if kind == 1 {
        if b == 0 && range == 0 {
            let mut v: Vec<i32> = std::iter::once(r - 12).chain(h.iv.iter().map(|&i| r + if i == 3 || i == 4 { i + 12 } else { i })).collect();
            v.sort();
            v.dedup();
            return (v, 1, None, true);
        }
        let st = dr_stack(h, r, b, range);
        let lo = if st[0] - 12 >= 33 { st[0] - 12 } else { st[0] };
        let v: Vec<i32> = std::iter::once(lo).chain(st[1..].iter().copied()).collect();
        return (v, 1, None, true);
    }
    (dr_stack(h, r, b, range), 0, None, true)
}

/// The chord's name: its root, its symbol, and the bass under a slash when it isn't the root.
pub fn chord_name(h: &Harm, r: i32, bass: i32) -> String {
    let root = spell_pc(r).name();
    let mut s = format!("{}{}", root, h.sym);
    if (bass - r).rem_euclid(12) != 0 {
        s.push('/');
        s.push_str(&spell_in(r, bass, h.iv).name());
    }
    s
}

// ------------------------------------------------------------------ ranks

/// The ranks: the share of the last ten right that earns each, and its tier.
pub const RANKS: [(u32, &str, i32); 5] = [(90, "Master", 4), (80, "Gold", 3), (70, "Silver", 2), (50, "Bronze", 1), (0, "Learning", 0)];

/// A level's rank: its name, tier (-1 unranked), the share right and how many answers it's from.
#[derive(Clone, Debug, PartialEq)]
pub struct Rank {
    pub name: &'static str,
    pub tier: i32,
    pub pct: u32,
    pub n: usize,
}

/// The rank the last ten answers earn (unranked under ten; None with none).
pub fn rank_from(arr: &[u8]) -> Option<Rank> {
    let h = &arr[arr.len().saturating_sub(10)..];
    if h.is_empty() {
        return None;
    }
    let hits = h.iter().filter(|x| **x == 1).count();
    let pct = ((hits as f32 / h.len() as f32) * 100.0).round() as u32;
    if h.len() < 10 {
        return Some(Rank { name: "Unranked", tier: -1, pct, n: h.len() });
    }
    let r = RANKS.iter().find(|r| pct >= r.0).unwrap_or(&RANKS[4]);
    Some(Rank { name: r.1, tier: r.2, pct, n: h.len() })
}

/// A small steady random source.
pub struct Rng(pub u64);

impl Rng {
    pub fn seeded() -> Rng {
        Rng(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A whole number from `a` to `b`, both in.
    pub fn int(&mut self, a: i32, b: i32) -> i32 {
        if b <= a {
            return a;
        }
        a + (self.next() % (b - a + 1) as u64) as i32
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(id: &str) -> &'static Harm {
        HARM.iter().find(|x| x.id == id).unwrap()
    }

    #[test]
    fn degrees_read_against_the_chord() {
        assert_eq!(deg(6, &[]), "#4/b5");
        assert_eq!(deg(6, &[3]), "b5");
        assert_eq!(deg(6, &[4, 7]), "#4");
        // the 7b5's flat 5 (the APK called it #4)
        assert_eq!(deg(6, &[4, 6, 10]), "b5");
        assert_eq!(deg(8, &[4]), "#5");
        assert_eq!(deg(8, &[3, 7]), "b6");
        assert_eq!(deg(15, &[4, 7, 10]), "#9");
        assert_eq!(deg(15, &[3, 7]), "b10");
        assert_eq!(solf(14, &[]), "Re'");
        assert_eq!(solf(20, &[]), "Le'");
        assert_eq!(solf(24, &[]), "Do''");
        assert_eq!(solf(6, &[]), "Fi/Se");
        assert_eq!(solf(-5, &[]), "\u{2193}Sol");
    }

    #[test]
    fn levels_give_their_choices() {
        let il = ilevels();
        assert_eq!(level_ivs(&il[4], false), vec![0, 1, 2, 3, 4, 5]);
        let fl = flevels();
        assert_eq!(level_ivs(&fl[3], true), vec![-2, -1, 0, 1, 2]);
        assert_eq!(level_ivs(&fl[0], true), vec![0, 1]);
        assert_eq!(fl.len(), 27);
        assert_eq!(il.len(), 24);
        assert_eq!(key_root(6), 66);
        assert_eq!(key_root(7), 55);
    }

    #[test]
    fn notes_are_spelled_as_their_degree() {
        // E over C is an E; Ab over C is a b6 (A flat); the #5 of C+ is G#
        assert_eq!(spell(60, 4, &[4, 7]).name(), "E");
        assert_eq!(spell(60, 8, &[3, 7]).name(), "A\u{266D}");
        assert_eq!(spell(60, 8, &[4]).name(), "G\u{266F}");
        // the 3rd of Eb is G; of F# is A#
        assert_eq!(spell(63, 4, &[4, 7]).name(), "G");
        assert_eq!(spell(66, 4, &[4, 7]).name(), "A\u{266F}");
        // octaves land on the right step: C4 is step 28
        assert_eq!(spell(60, 0, &[]).dia, 28);
        assert_eq!(spell(60, 12, &[]).dia, 35);
        assert_eq!(spell(60, -5, &[]).name_oct(), "G3");
        assert_eq!(spell_in(48, 68, &[4, 8]).name(), "G\u{266F}");
    }

    #[test]
    fn voicings_stack_and_spread() {
        assert_eq!(dr_stack(h("maj"), 48, 0, 0), vec![48, 52, 55]);
        assert_eq!(dr_stack(h("maj"), 48, 1, 0), vec![52, 55, 60]);
        assert_eq!(dr_stack(h("maj"), 48, 0, 1), vec![48, 52, 55, 60]);
        let (v, k, _, _) = dr_build(h("maj7"), 48, 0, 1, 0, -1);
        assert_eq!((v, k), (vec![36, 55, 59, 64], 1));
        assert_eq!(dr_inv_count(h("maj")), 3);
        assert_eq!(dr_inv_count(h("69")), 4);
        assert_eq!(dr_inv_count(h("add9")), 3);
    }

    #[test]
    fn guitar_grips_fit_one_hand_and_spell_the_chord() {
        for hh in harm_real() {
            for r in 48..60 {
                if let Some((fr, _)) = guitar_shape(hh, r, 0, -1) {
                    let notes = midi_of_frets(&fr);
                    assert!(notes.len() >= 3, "{} {:?}", hh.id, fr);
                    assert_eq!((notes[0] - r).rem_euclid(12), 0, "{} on {}: bass {:?}", hh.id, r, fr);
                    let fretted: Vec<i32> = fr.iter().copied().filter(|f| *f > 0).collect();
                    if let (Some(lo), Some(hi)) = (fretted.iter().min(), fretted.iter().max()) {
                        assert!(hi - lo <= 3);
                    }
                }
            }
        }
        // C major in open position is the open C chord
        let (fr, ip) = guitar_shape(h("maj"), 48, 0, 0).unwrap();
        assert!(ip);
        assert_eq!(fr, [-1, 3, 2, 0, 1, 0]);
        // the exact close voicing of C major fits
        assert!(guitar_exact(&[48, 52, 55], -1).is_some());
    }

    #[test]
    fn ranks_need_ten_answers() {
        assert_eq!(rank_from(&[]), None);
        assert_eq!(rank_from(&[1, 1, 1]).unwrap().tier, -1);
        assert_eq!(rank_from(&[1; 10]).unwrap().name, "Master");
        assert_eq!(rank_from(&[1, 1, 1, 1, 1, 1, 1, 1, 0, 0]).unwrap().name, "Gold");
        assert_eq!(rank_from(&[0, 0, 0, 0, 0, 1, 1, 1, 1, 1]).unwrap().name, "Bronze");
    }

    #[test]
    fn drone_pools_grow_with_the_level() {
        assert_eq!(dr_pool(0, &[false; 6]).len(), 2);
        assert_eq!(dr_pool(9, &[false; 6]).len(), 31);
        assert_eq!(dr_pool(10, &[false; 6]).len(), 4);
        let s = scale_frag("major", 7);
        assert_eq!(s, vec![2, 4, 5, 7]);
    }

    fn scale_frag(id: &str, max: i32) -> Vec<i32> {
        fragment(SCALES.iter().find(|s| s.id == id).unwrap(), max)
    }
}
