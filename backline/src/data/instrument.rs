//! The instrument you play (SETTINGS > INSTRUMENT): how its music is written - the clef, how far above the sound
//! it's written (a Bb trumpet a whole step, an Eb alto sax a major 6th, guitar and bass an octave) - the range it
//! sounds in, and whether the guitar's neck and tab mean anything to it. Every staff writes its lines for it, a
//! line out of its range moved by octaves into it, and the chart opens in its key.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Where a clef puts the staff: treble (bottom line E4), bass (G2), alto (F3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clef {
    Treble,
    Bass,
    Alto,
}

impl Clef {
    /// The bottom line as a step (octave * 7 + letter, C = 0).
    pub fn bottom(self) -> i32 {
        match self {
            Clef::Treble => 4 * 7 + 2,
            Clef::Bass => 2 * 7 + 4,
            Clef::Alto => 3 * 7 + 3,
        }
    }

    /// Where a key signature sits, against the treble clef's places (counted from the bottom line): the bass clef's
    /// a step lower (its F# on the 4th line), the alto clef's one.
    pub fn sig_shift(self) -> i32 {
        match self {
            Clef::Treble => 0,
            Clef::Bass => -2,
            Clef::Alto => -1,
        }
    }
}

pub struct Instrument {
    /// as the menu shows it
    pub name: &'static str,
    /// the key it's in: "C" for a concert-pitch one
    pub key: &'static str,
    /// written = sounding + `up` (half steps)
    pub up: i32,
    pub clef: Clef,
    /// the range it sounds in (MIDI), for moving a line into it
    pub lo: i32,
    pub hi: i32,
    /// the guitar's neck and tab
    pub fretted: bool,
}

impl Instrument {
    /// What the chart is transposed by for it: a horn part (Bb +2, Eb +9), else concert.
    pub fn chart(&self) -> i32 {
        self.up.rem_euclid(12)
    }

    /// Whether it reads in another key from the sound (Bb and Eb horns).
    pub fn transposes(&self) -> bool {
        self.chart() != 0
    }
}

const fn inst(name: &'static str, key: &'static str, up: i32, clef: Clef, lo: i32, hi: i32, fretted: bool) -> Instrument {
    Instrument { name, key, up, clef, lo, hi, fretted }
}

/// Every instrument offered, the guitar first (as before there was a choice).
pub const ALL: [Instrument; 16] = [
    inst("GUITAR", "C", 12, Clef::Treble, 40, 88, true),
    inst("PIANO", "C", 0, Clef::Treble, 48, 84, false),
    inst("BASS", "C", 12, Clef::Bass, 28, 55, false),
    inst("ALTO SAX", "Eb", 9, Clef::Treble, 49, 80, false),
    inst("TENOR SAX", "Bb", 14, Clef::Treble, 44, 75, false),
    inst("TRUMPET", "Bb", 2, Clef::Treble, 52, 82, false),
    inst("TROMBONE", "C", 0, Clef::Bass, 40, 72, false),
    inst("SOPRANO SAX", "Bb", 2, Clef::Treble, 56, 87, false),
    inst("BARITONE SAX", "Eb", 21, Clef::Treble, 37, 68, false),
    inst("CLARINET", "Bb", 2, Clef::Treble, 50, 89, false),
    inst("FLUTE", "C", 0, Clef::Treble, 60, 93, false),
    inst("VIBES", "C", 0, Clef::Treble, 53, 89, false),
    inst("VIOLIN", "C", 0, Clef::Treble, 55, 91, false),
    inst("VIOLA", "C", 0, Clef::Alto, 48, 81, false),
    inst("CELLO", "C", 0, Clef::Bass, 36, 76, false),
    inst("VOICE", "C", 0, Clef::Treble, 50, 76, false),
];

static CUR: AtomicUsize = AtomicUsize::new(0);

/// The instrument picked (an index into `ALL`; one past the end is the guitar).
pub fn set(i: usize) {
    CUR.store(if i < ALL.len() { i } else { 0 }, Ordering::Relaxed);
}

pub fn index() -> usize {
    CUR.load(Ordering::Relaxed).min(ALL.len() - 1)
}

pub fn cur() -> &'static Instrument {
    &ALL[index()]
}

/// Picks the instrument by its name (as saved; one not in the list: the guitar).
pub fn set_named(name: &str) {
    set(ALL.iter().position(|i| i.name == name).unwrap_or(0));
}

/// The instruments' names, in the list's order (for a menu of them).
pub fn names() -> Vec<&'static str> {
    ALL.iter().map(|i| i.name).collect()
}

/// Whether the instrument picked is the guitar: its neck, tab and positions mean something.
pub fn fretted() -> bool {
    cur().fretted
}

/// The octave move (a multiple of 12) that puts a line (as it sounds) most inside the instrument's range: nothing
/// under its lowest note if it can be helped (no going below the bottom, where going over the top is only hard), then
/// the most notes in, then the smallest move. None for the guitar, whose lines are made for it.
pub fn fit(inst: &Instrument, notes: &[i32]) -> i32 {
    if inst.fretted || notes.is_empty() {
        return 0;
    }
    let low = notes.iter().min().copied().unwrap_or(0);
    (-4..=4)
        .map(|k| k * 12)
        .max_by_key(|d| {
            let inside = notes.iter().filter(|m| (inst.lo..=inst.hi).contains(&(*m + d))).count() as i32;
            (low + d >= inst.lo, inside, -d.abs())
        })
        .unwrap_or(0)
}

/// Whether to spell the written notes with sharps. `sharps`: how the line is spelt as it sounds. Played in a
/// transposing instrument's key it is the key it's written in that counts: the major key nearest the line (one
/// spelt the same way) moved up to the written key.
pub fn written_sharps(inst: &Instrument, notes: &[i32], sharps: bool) -> bool {
    if !inst.transposes() {
        return sharps;
    }
    const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let key = (0..12)
        .filter(|k| crate::lines::key_sharps(*k) == sharps)
        .max_by_key(|k| notes.iter().filter(|m| MAJOR.contains(&(*m - k).rem_euclid(12))).count() as i32 * 12 - k)
        .unwrap_or(0);
    crate::lines::key_sharps(key + inst.up)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by(name: &str) -> &'static Instrument {
        ALL.iter().find(|i| i.name == name).unwrap()
    }

    #[test]
    fn horns_read_in_their_own_key() {
        // concert C major for a Bb trumpet is written in D (sharps), for an Eb alto in A (sharps)
        let c_major = [60, 62, 64, 65, 67, 69, 71];
        assert!(written_sharps(by("TRUMPET"), &c_major, false));
        assert!(written_sharps(by("ALTO SAX"), &c_major, false));
        // concert Bb is written C for the trumpet: no sharps
        let bb_major = [58, 60, 62, 63, 65, 67, 69];
        assert!(!written_sharps(by("TRUMPET"), &bb_major, false));
        // concert F for the alto is D: sharps
        assert!(written_sharps(by("ALTO SAX"), &[53, 55, 57, 58, 60, 62, 64], false));
        // the guitar and the concert-pitch ones keep the spelling given
        assert!(!written_sharps(by("GUITAR"), &c_major, false));
        assert!(written_sharps(by("FLUTE"), &c_major, true));
        assert_eq!(by("TENOR SAX").chart(), 2);
        assert_eq!(by("BARITONE SAX").chart(), 9);
        assert_eq!(by("BASS").chart(), 0);
    }

    #[test]
    fn a_line_moves_into_the_range() {
        // a guitar line low on the neck (E2 up) goes up an octave for the alto, stays for the bari, and the guitar
        // never moves
        let low = [40, 43, 45, 47, 50, 52];
        assert_eq!(fit(by("ALTO SAX"), &low), 12);
        assert_eq!(fit(by("BARITONE SAX"), &low), 0);
        assert_eq!(fit(by("GUITAR"), &low), 0);
        // and down for the bass, into the bass staff (a chord over middle C goes down two octaves, so it's written
        // on the staff, not over it)
        assert_eq!(fit(by("BASS"), &[64, 67, 69, 72]), -24);
        assert_eq!(fit(by("BASS"), &[50, 53, 57, 60]), -12);
        // two octaves of D from D2 on the bass stay there (the top runs over, but nothing goes under the low E)
        let d2: Vec<i32> = (38..=62).collect();
        assert_eq!(fit(by("BASS"), &d2), 0);
        assert!(by("BASS").clef == Clef::Bass && by("VIOLA").clef == Clef::Alto);
    }
}
