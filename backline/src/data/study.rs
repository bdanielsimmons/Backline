//! STUDY, a tab on a tune's page shown only with THE CHORD BOOK's file: the tune's chords as its chart spells them
//! (`changes`), each read as one of the book's chord types (`type_of`), every grip the book has for that type on
//! every string set and every fret (`grips_for`, from `Set::type_family`), the frets you look in (a window, `fits`)
//! and the way through the tune in it that moves the fewest frets (`path`).

use crate::chart::{self, Chart};
use crate::chord_book::{self as cb, Book, CHORD_TYPES};
use crate::theory::STANDARD;

/// One chord of the chart, in order; the same chord in the bars after it is one change, its bars added up.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// as the chart writes it ("Fmaj7#11")
    pub text: String,
    pub root: i32,
    /// the root as written ("F#", "Bb"), for spelling its scale
    pub root_name: String,
    /// its type in CHORD_TYPES (None: one the book doesn't have, a triad say)
    pub ty: Option<usize>,
    pub bars: f32,
}

/// A chord symbol's quality as a CHORD_TYPES name: "maj7", "^9" and "Δ" are maj7; "-7", "m9" m7; "ø", "h7" m7b5;
/// "13" a 7; "7#9" altered. None for triads and anything the book has no type for.
pub fn type_of(quality: &str) -> Option<&'static str> {
    let mut q: String = quality.chars().filter(|c| !matches!(c, '(' | ')' | ' ' | ',')).collect();
    for (a, b) in
        [("Δ", "^"), ("Maj", "^"), ("maj", "^"), ("ma", "^"), ("M", "^"), ("min", "m"), ("mi", "m"), ("ø", "h"), ("°", "o")]
    {
        q = q.replace(a, b);
    }
    if let Some(r) = q.strip_prefix('-') {
        q = format!("m{r}");
    }
    let t = match q.as_str() {
        "^" | "^7" | "^9" | "^13" => "maj7",
        "^#11" | "^7#11" | "^9#11" | "^13#11" => "maj7#11",
        "^7#5" | "^7+5" | "^7+" | "+^7" | "^#5" => "maj7#5",
        "6" | "69" | "6/9" => "6",
        "m7" | "m9" | "m11" | "m13" => "m7",
        "h" | "h7" | "h9" | "m7b5" | "m9b5" | "m11b5" => "m7b5",
        "m^7" | "m^9" | "m^" => "m(maj7)",
        "m6" | "m69" => "m6",
        "o" | "o7" | "dim" | "dim7" => "dim7",
        "7" | "9" | "13" => "7",
        "sus" | "7sus" | "7sus4" | "9sus" | "9sus4" | "13sus" | "13sus4" => "7sus4",
        "7#11" | "9#11" | "13#11" | "7b5" => "7#11",
        "7b9" | "13b9" => "7b9",
        "alt" | "7alt" | "7#9" | "7b9#9" | "7#9b13" | "7b13" | "7b9b13" | "7#5#9" | "7#9#5" | "7b9#5" | "7#9b5" => "7alt",
        "7#5" | "7+" | "+7" | "+" | "aug7" | "9#5" | "9+" | "7+5" => "7#5",
        _ => return None,
    };
    Some(t)
}

/// A chord symbol read: its root, as written and as a pitch class, and its type (bass notes after a slash left out;
/// "C6/9" is a 6/9 chord, not C6 over 9). None when it isn't a chord ("N.C.", "x").
pub fn read_chord(text: &str) -> Option<(String, i32, Option<usize>)> {
    let t = text.replace("6/9", "69");
    let head = t.split('/').next()?;
    let (root, quality) = chart::split_root(head);
    let pc = chart::note_index(root)?;
    let ty = type_of(quality).and_then(|n| CHORD_TYPES.iter().position(|c| c.name == n));
    Some((root.to_string(), pc, ty))
}

/// The chart's chords in order (as written: repeats and endings once), each held chord once with its bars added up.
pub fn changes(c: &Chart) -> Vec<Change> {
    let mut out: Vec<Change> = Vec::new();
    for bar in &c.bars {
        if bar.chords.is_empty() {
            if let Some(last) = out.last_mut() {
                last.bars += 1.0;
            }
            continue;
        }
        let each = 1.0 / bar.chords.len() as f32;
        for text in &bar.chords {
            // (one that can't be read, "N.C.": its time stays with the chord before, so a play-through keeps time)
            let Some((root_name, root, ty)) = read_chord(text) else {
                if let Some(last) = out.last_mut() {
                    last.bars += each;
                }
                continue;
            };
            match out.last_mut() {
                Some(last) if last.text == *text => last.bars += each,
                _ => out.push(Change { text: text.clone(), root, root_name, ty, bars: each }),
            }
        }
    }
    out
}

/// Where a grip comes from in the book, in the order they're listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// one of the type's stations
    Station,
    /// a voicing in the book, moved to this root
    Book,
    /// the same grip as one in the book, read as this chord
    Reread,
    /// a book chord over this root, the root left to the bass
    Bass,
    /// made from a book chord by one of its rules
    Rule,
}

impl Kind {
    fn of(note: &str, station: bool) -> Kind {
        let first = note.split(". ").next().unwrap_or(note);
        if station {
            Kind::Station
        } else if note.starts_with("In the book as") {
            Kind::Book
        } else if note.starts_with("Same grip") {
            Kind::Reread
        } else if first.contains("the root left to the bass") {
            Kind::Bass
        } else {
            Kind::Rule
        }
    }
}

/// A grip for one chord: the frets (low E first), the string set it's on, where it comes from.
#[derive(Clone, Debug)]
pub struct Grip {
    pub frets: [Option<u8>; 6],
    pub set: usize,
    pub kind: Kind,
    /// the book's group it's in ("Stations", "E in the bass (the 3rd)")
    pub group: String,
    /// where it comes from, in a sentence (the note's first)
    pub from: String,
    /// the notes it sounds, low to high (MIDI)
    pub pitches: Vec<i32>,
}

impl Grip {
    fn lowest(&self) -> u8 {
        self.frets.iter().flatten().filter(|f| **f > 0).copied().min().unwrap_or(0)
    }
    fn span(&self) -> u8 {
        let hi = self.frets.iter().flatten().copied().max().unwrap_or(0);
        hi.saturating_sub(self.lowest())
    }
}

/// Every grip of one chord type on one root, and its scale as the book spells it for that type.
#[derive(Clone, Debug, Default)]
pub struct Grips {
    pub scale: Vec<i32>,
    pub scale_text: String,
    /// its name, without the root ("Lydian", see `scale_name`)
    pub scale_name: &'static str,
    pub grips: Vec<Grip>,
}

/// The name of the scale the book plays over a chord type (its chord tones and the notes it may add): "Lydian";
/// "Mixolydian, no 4th" where the book leaves a note of the mode out (the 4th over a major 3rd).
pub fn scale_name(ty: usize) -> &'static str {
    match CHORD_TYPES[ty].name {
        "maj7" => "Ionian, no 4th",
        "maj7#11" => "Lydian",
        "maj7#5" => "Lydian Augmented, no 6th",
        "6" => "Major Pentatonic",
        "m7" => "Dorian",
        "m7b5" => "Locrian Nat 2",
        "m(maj7)" => "Melodic Minor",
        "m6" => "Dorian, no 7th",
        "dim7" => "Whole Half Diminished",
        "7" => "Mixolydian, no 4th",
        "7sus4" => "Mixolydian, no 3rd",
        "7#11" => "Lydian Dominant",
        "7b9" => "Half Whole Diminished",
        "7alt" => "Altered",
        "7#5" => "Whole Tone",
        _ => "",
    }
}

/// The scales to play over a chord type, the book's first (`scale_name`), then every other that holds the chord's
/// notes, the nearest to the book's first: the modes of the major, melodic minor, harmonic major and harmonic minor
/// scales, the diminished, whole tone and augmented scales, the pentatonics and the blues scale. (Each its name and
/// its notes up from the root; no two the same notes.)
pub fn scale_options(ty: usize) -> Vec<(String, Vec<i32>)> {
    let t = &CHORD_TYPES[ty];
    let book = t.scale_steps();
    let tones = t.chord_tones();
    let mut all: Vec<(String, Vec<i32>)> = Vec::new();
    for (_, steps, names) in crate::theory::PARENT_MODES.iter() {
        for (m, name) in names.iter().enumerate() {
            all.push((name.to_string(), crate::theory::mode_steps(steps, m)));
        }
    }
    for (name, steps) in crate::theory::OTHER_SCALES {
        all.push((name.to_string(), steps.to_vec()));
    }
    for (name, steps) in [
        ("Whole Tone", &[0, 2, 4, 6, 8, 10][..]),
        ("Major Pentatonic", &[0, 2, 4, 7, 9]),
        ("Minor Pentatonic", &[0, 3, 5, 7, 10]),
        ("Blues", &[0, 3, 5, 6, 7, 10]),
    ] {
        all.push((name.to_string(), steps.to_vec()));
    }
    let apart = |s: &[i32]| s.iter().filter(|x| !book.contains(x)).count() + book.iter().filter(|x| !s.contains(x)).count();
    let mut out: Vec<(String, Vec<i32>)> = vec![(scale_name(ty).to_string(), book.clone())];
    let mut rest: Vec<(String, Vec<i32>)> = all.into_iter().filter(|(_, s)| tones.iter().all(|x| s.contains(x))).collect();
    // (the nearest first; a tie, the fuller scale first, then in the list's order)
    rest.sort_by_key(|(_, s)| (apart(s), std::cmp::Reverse(s.len())));
    for (name, mut steps) in rest {
        steps.sort();
        if !out.iter().any(|o| o.1 == steps) {
            out.push((name, steps));
        }
    }
    out
}

/// Every grip the book has for the type on this root, on every string set and every fret: the stations first, then
/// the book's own voicings, the ones read again, the ones over a bass, the ones its rules make; fuller and smaller
/// grips first. `shapes` are each set's `Set::shapes` (a set left out: None).
pub fn grips_for(book: &Book, shapes: &[Option<&[cb::Shape]>], root: i32, root_name: &str, ty: usize) -> Grips {
    let mut out = Grips::default();
    let mut seen = std::collections::HashSet::new();
    for (si, set) in book.sets.iter().enumerate() {
        let Some(sh) = shapes.get(si).copied().flatten() else { continue };
        let fam = set.type_family(ty, root, root_name, sh);
        if out.scale.is_empty() {
            out.scale = fam.scale.clone();
            out.scale_text = fam.scale_text.clone();
            out.scale_name = scale_name(ty);
        }
        for (gi, g) in fam.groups.iter().enumerate() {
            let station = gi == 0 && g.title == "Stations";
            for v in &g.voicings {
                for frets in cb::all_grips(&v.pcs, &set.strings) {
                    if !seen.insert(frets) {
                        continue;
                    }
                    let mut pitches: Vec<i32> =
                        frets.iter().enumerate().filter_map(|(s, f)| f.map(|f| STANDARD[s] + f as i32)).collect();
                    pitches.sort();
                    let from = v.note.split(". ").next().unwrap_or("").trim_end_matches('.').to_string() + ".";
                    out.grips.push(Grip {
                        frets,
                        set: si,
                        kind: Kind::of(&v.note, station),
                        group: g.title.clone(),
                        from,
                        pitches,
                    });
                }
            }
        }
    }
    out.grips.sort_by_key(|g| (g.kind, std::cmp::Reverse(g.pitches.len()), g.span()));
    out
}

/// Whether a grip sits in frets lo..=hi (open strings only when the window starts at the nut).
pub fn fits(g: &Grip, lo: u8, hi: u8) -> bool {
    g.frets.iter().flatten().all(|&f| if f == 0 { lo <= 1 } else { f >= lo && f <= hi })
}

/// How far a hand moves from one grip to another: each voice to its partner (lowest to lowest...), in frets. None
/// between grips of different sizes.
pub fn cost(a: &Grip, b: &Grip) -> Option<i32> {
    (a.pitches.len() == b.pitches.len()).then(|| a.pitches.iter().zip(&b.pitches).map(|(x, y)| (x - y).abs()).sum())
}

/// How a path may use the string sets: any, any but a change of set counts as two frets more, or one set only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    Any,
    Mix,
    Stay(usize),
}

/// The way through the chords that moves the fewest frets in all, one grip each from its candidates (4-note grips
/// in the window, say), under the rule. Each is an index into its chord's list; None when a chord has no candidate.
pub fn path(cands: &[Vec<&Grip>], rule: Rule) -> Option<Vec<usize>> {
    let ok = |g: &Grip| match rule {
        Rule::Stay(s) => g.set == s,
        _ => true,
    };
    let lists: Vec<Vec<usize>> = cands.iter().map(|c| (0..c.len()).filter(|&j| ok(c[j])).collect()).collect();
    if lists.is_empty() || lists.iter().any(|l| l.is_empty()) {
        return None;
    }
    let pen = if rule == Rule::Mix { 2 } else { 0 };
    // (best total to each candidate, and the one before it)
    let mut best: Vec<Vec<(i32, usize)>> = vec![lists[0].iter().map(|_| (0, 0)).collect()];
    for i in 1..lists.len() {
        let row = lists[i]
            .iter()
            .map(|&b| {
                let g = cands[i][b];
                let mut top = (i32::MAX, 0);
                for (k, &a) in lists[i - 1].iter().enumerate() {
                    let (prev, _) = best[i - 1][k];
                    let Some(c) = cost(cands[i - 1][a], g) else { continue };
                    if prev == i32::MAX {
                        continue;
                    }
                    let v = prev + c + if cands[i - 1][a].set != g.set { pen } else { 0 };
                    if v < top.0 {
                        top = (v, k);
                    }
                }
                top
            })
            .collect();
        best.push(row);
    }
    let last = best.last()?;
    let (mut k, end) = last.iter().enumerate().min_by_key(|(_, x)| x.0)?;
    if end.0 == i32::MAX {
        return None;
    }
    let mut out = vec![0; lists.len()];
    for i in (0..lists.len()).rev() {
        out[i] = lists[i][k];
        k = best[i][k].1;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_symbols_read_as_the_books_types() {
        for (q, t) in [
            ("maj7", "maj7"),
            ("^7", "maj7"),
            ("maj7#11", "maj7#11"),
            ("^7#11", "maj7#11"),
            ("m7b5", "m7b5"),
            ("h7", "m7b5"),
            ("-7", "m7"),
            ("m9", "m7"),
            ("7", "7"),
            ("13", "7"),
            ("7#11", "7#11"),
            ("7(b9)", "7b9"),
            ("7alt", "7alt"),
            ("-^7", "m(maj7)"),
            ("o7", "dim7"),
            ("69", "6"),
        ] {
            assert_eq!(type_of(q), Some(t), "{q}");
        }
        assert_eq!(type_of(""), None);
        assert_eq!(type_of("m"), None);
        assert_eq!(read_chord("C6/9").map(|c| c.0), Some("C".to_string()));
        assert_eq!(read_chord("Bb7/D").map(|c| (c.1, c.2.map(|t| CHORD_TYPES[t].name))), Some((10, Some("7"))));
        assert_eq!(read_chord("N.C."), None);
    }

    #[test]
    fn held_chords_are_one_change() {
        let c = chart::parse_friendly("T44 F#m7b5 | F#m7b5 | Fmaj7#11 | Cmaj7 Bb7 | Gmaj7 |");
        let ch = changes(&c);
        let got: Vec<(&str, f32)> = ch.iter().map(|c| (c.text.as_str(), c.bars)).collect();
        assert_eq!(got, vec![("F#m7b5", 2.0), ("Fmaj7#11", 1.0), ("Cmaj7", 0.5), ("Bb7", 0.5), ("Gmaj7", 1.0)]);
        assert_eq!(ch[0].root_name, "F#");
    }

    fn grip(frets: [Option<u8>; 6], set: usize) -> Grip {
        let mut pitches: Vec<i32> = frets.iter().enumerate().filter_map(|(s, f)| f.map(|f| STANDARD[s] + f as i32)).collect();
        pitches.sort();
        Grip { frets, set, kind: Kind::Book, group: String::new(), from: String::new(), pitches }
    }

    #[test]
    fn the_path_moves_the_fewest_frets() {
        // F#m7b5 x 9 10 9 10 x, then two Fmaj7#11 grips: the near one (two voices down a fret) wins
        let a = grip([None, Some(9), Some(10), Some(9), Some(10), None], 0);
        let near = grip([None, Some(8), Some(9), Some(9), Some(10), None], 0);
        let far = grip([None, None, Some(15), Some(14), Some(17), Some(12)], 1);
        let c = vec![vec![&a], vec![&far, &near]];
        assert_eq!(path(&c, Rule::Any), Some(vec![0, 1]));
        assert_eq!(cost(&a, &near), Some(2));
        assert_eq!(near.pitches.iter().filter(|p| !a.pitches.contains(p)).count(), 2);
        // one string set only: the far one's set has no grip for the first chord
        assert_eq!(path(&c, Rule::Stay(1)), None);
        assert!(fits(&near, 7, 12) && !fits(&far, 7, 12));
    }

    #[test]
    fn every_chord_type_has_its_scale_named() {
        // (the named scale's notes, and the one the book leaves out)
        let table: [(&str, &[i32], Option<i32>); 15] = [
            ("maj7", &[0, 2, 4, 5, 7, 9, 11], Some(5)),
            ("maj7#11", &[0, 2, 4, 6, 7, 9, 11], None),
            ("maj7#5", &[0, 2, 4, 6, 8, 9, 11], Some(9)),
            ("6", &[0, 2, 4, 7, 9], None),
            ("m7", &[0, 2, 3, 5, 7, 9, 10], None),
            ("m7b5", &[0, 2, 3, 5, 6, 8, 10], None),
            ("m(maj7)", &[0, 2, 3, 5, 7, 9, 11], None),
            ("m6", &[0, 2, 3, 5, 7, 9, 10], Some(10)),
            ("dim7", &[0, 2, 3, 5, 6, 8, 9, 11], None),
            ("7", &[0, 2, 4, 5, 7, 9, 10], Some(5)),
            ("7sus4", &[0, 2, 4, 5, 7, 9, 10], Some(4)),
            ("7#11", &[0, 2, 4, 6, 7, 9, 10], None),
            ("7b9", &[0, 1, 3, 4, 6, 7, 9, 10], None),
            ("7alt", &[0, 1, 3, 4, 6, 8, 10], None),
            ("7#5", &[0, 2, 4, 6, 8, 10], None),
        ];
        for (t, ty) in CHORD_TYPES.iter().enumerate() {
            assert!(!scale_name(t).is_empty(), "{} has no scale name", ty.name);
            let (_, steps, out) = table.iter().find(|r| r.0 == ty.name).expect(ty.name);
            let book = ty.scale_steps();
            let want: Vec<i32> = steps.iter().copied().filter(|x| Some(*x) != *out).collect();
            assert_eq!(book, want, "{}: {}", ty.name, scale_name(t));
        }
    }

    #[test]
    fn a_chord_has_other_scales_to_pick() {
        let ty = |n: &str| CHORD_TYPES.iter().position(|c| c.name == n).unwrap();
        let names = |t: usize| scale_options(t).into_iter().map(|o| o.0).collect::<Vec<_>>();
        // F#m7b5: the book's locrian with its natural 2 first, plain Locrian right after
        let m7b5 = names(ty("m7b5"));
        assert_eq!(m7b5[0], "Locrian Nat 2");
        assert_eq!(m7b5[1], "Locrian");
        assert!(m7b5.contains(&"Half Whole Diminished".to_string()) && !m7b5.contains(&"Locrian Nat 9".to_string()));
        // a maj7: the book's Ionian without its 4th, then Ionian and Lydian; never a scale without its 7th
        let maj7 = names(ty("maj7"));
        assert_eq!(&maj7[..3], ["Ionian, no 4th", "Ionian", "Lydian"]);
        assert!(!maj7.contains(&"Mixolydian".to_string()));
        for (t, _) in CHORD_TYPES.iter().enumerate() {
            let tones = CHORD_TYPES[t].chord_tones();
            assert!(scale_options(t).iter().all(|(_, s)| tones.iter().all(|x| s.contains(x))));
        }
    }
}
