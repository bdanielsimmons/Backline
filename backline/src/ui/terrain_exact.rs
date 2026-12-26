//! The Terrain as its reference works it out, step by step: a ring of 128 rows, a new one each unit the camera
//! travels, made from the music's spectrum (lows at both edges and highs in the middle, the left channel on the left
//! half, the right on the right) on a valley, each column following on a spring and the row smoothed across; the
//! camera at a set offset from the travel point, its view turning a tenth of the way each frame; and seven groups of
//! settings sets (`super::sets`), a group's sets played in turn, each blending in from the last; once round, on to a
//! group not seen lately, on the clock whatever is playing (the reference waited for the next song, so a long one
//! showed the same few over and over). Only the scenes picked in the settings (`Tune`) go round; one picked alone
//! stays on.
//! The shading, focus and trail passes are the Terrain's own (they already match).

use super::sets::{k, BASE, GROUPS, SETS};
use super::{land, land_on, lk, tune, went, Look, Sheet, Tune, COLS, ROWS, SIDE};

/// The far edge the sheet is cut at, past the travel point.
const CLIP: f32 = 126.9;
/// How long a scene asked for in the settings takes to come in (seconds): quick enough to see what was asked,
/// slow enough not to jolt.
const QUICK: f32 = 3.0;

pub(super) struct Exact {
    /// the settings blending from (`from`, since `t_from`, over `blend` seconds) toward the set showing (`set`, in
    /// since `t_set`)
    from: [f32; k::N],
    t_from: f64,
    blend: f32,
    set: usize,
    t_set: f64,
    /// how many of this group's sets have shown since it came in, and the groups seen lately (bits)
    shown: usize,
    seen: u32,
    /// how far the camera has travelled, and where the next row is due
    z: f64,
    threshold: f64,
    /// the newest row's heights and each column's spring
    prev: [f32; 128],
    vel: [f32; 128],
    /// where the camera looks (it turns toward its target a tenth of the way a frame)
    fwd: [f32; 3],
    seed: u64,
    /// when it started (a test copy's BACKLINE_3D_FILL and BACKLINE_3D_NEXT count from it)
    t0: f64,
    /// the settings' last ask taken up (`super::go`)
    went: u32,
}

impl Exact {
    /// Starting afresh at `t`: everything dark and a set of a random group coming in over two seconds, on a flat sheet
    /// ten units before its first row.
    pub(super) fn new(t: f64, song: u64, sheet: &mut Sheet) -> Exact {
        let mut e = Exact {
            from: BASE,
            t_from: t,
            blend: 2.0,
            set: 0,
            t_set: t,
            shown: 1,
            seen: 0,
            z: -10.0,
            threshold: 0.0,
            prev: [0.0; 128],
            vel: [0.0; 128],
            fwd: [0.0, 0.0, 1.0],
            seed: 0x9e3779b97f4a7c15 ^ song.wrapping_mul(0x2545f4914f6cdd1d),
            t0: t,
            went: went().0,
        };
        // (a group with scenes picked in the settings)
        let tu = tune();
        let groups = groups_on(&tu);
        let g = groups[(e.rnd01() * groups.len() as f32) as usize % groups.len()];
        e.set = pinned().unwrap_or_else(|| e.random_in(g, &tu));
        e.seen = 1 << SETS[e.set].group;
        sheet.next = 2;
        let flat = [0.0; COLS];
        for _ in 0..ROWS {
            sheet.push_row(&flat, &flat, 0.0);
        }
        let v = e.values(t);
        e.fwd = unit(sub(target(&v, 0.0), eye(&v, 0.0)));
        e
    }

    /// 0..1
    fn rnd01(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / 16777216.0
    }

    /// A scene of group `g` picked in the settings, at random.
    fn random_in(&mut self, g: usize, tu: &Tune) -> usize {
        let members = members(g, tu);
        if members.is_empty() {
            return self.set;
        }
        members[(self.rnd01() * members.len() as f32) as usize % members.len()]
    }

    /// How far along the blend to the set showing is at `t` (0 to 1, eased).
    fn weight(&self, t: f64) -> f32 {
        let a = (((t - self.t_from) / self.blend.max(0.01) as f64) as f32).clamp(0.0, 1.0);
        a * a * (3.0 - 2.0 * a)
    }

    /// The two ends of the blend at `t` (the settings it started from, the set showing) and how far along it is: Night
    /// turns each end's colours on their own and blends those, so a blend between a light set and a dark one doesn't
    /// pass through a grey that's neither.
    pub(super) fn ends(&self, t: f64) -> ([f32; k::N], [f32; k::N], f32) {
        (self.from, SETS[self.set].v, self.weight(t))
    }

    /// The settings at `t`: partway from where the last change started to the set showing.
    fn values(&self, t: f64) -> [f32; k::N] {
        let a = self.weight(t);
        let to = &SETS[self.set].v;
        let mut v = [0.0; k::N];
        for i in 0..k::N {
            v[i] = self.from[i] + (to[i] - self.from[i]) * a;
        }
        v
    }

    /// Over to another set at `t`, blending from where things are now: the next set of this group, or once all of it
    /// has shown a random group not seen lately, every group coming round before any again; only scenes picked in the
    /// settings. Whether it changed (one picked alone stays on).
    fn change(&mut self, t: f64) -> bool {
        if pinned().is_some() {
            return false;
        }
        self.change_with(t, &tune())
    }

    fn change_with(&mut self, t: f64, tu: &Tune) -> bool {
        let g = SETS[self.set].group;
        let members = members(g, tu);
        let others: Vec<usize> = groups_on(tu).into_iter().filter(|&i| i != g).collect();
        let next = if !members.is_empty() && (self.shown < members.len() || others.is_empty()) {
            // the next of this group after this one (round again if it's the only group picked)
            let n = members.iter().copied().find(|&i| i > self.set).unwrap_or(members[0]);
            if n == self.set {
                return false;
            }
            self.shown = if self.shown >= members.len() { 1 } else { self.shown + 1 };
            n
        } else {
            // (a new round once all have shown, this one coming back somewhere later in it, never right away)
            let all = others.iter().fold(0u32, |m, &i| m | 1 << i);
            if self.seen & all == all {
                self.seen = 0;
            }
            let left: Vec<usize> = others.iter().copied().filter(|&i| self.seen & (1 << i) == 0).collect();
            let r = left[(self.rnd01() * left.len() as f32) as usize % left.len()];
            self.seen |= 1 << r;
            self.shown = 1;
            self.random_in(r, tu)
        };
        self.from = self.values(t);
        self.t_from = t;
        self.set = next;
        self.blend = SETS[self.set].blend * tu.stay_k().min(1.0);
        self.t_set = t;
        true
    }

    /// Over to set `i` at `t`, as asked in the settings, coming in over a few seconds; this group then goes round
    /// from it.
    fn show(&mut self, t: f64, i: usize) {
        if pinned().is_some() || i >= SETS.len() {
            return;
        }
        self.from = self.values(t);
        self.t_from = t;
        self.set = i;
        self.blend = QUICK;
        self.t_set = t;
        self.shown = 1;
        self.seen |= 1 << SETS[i].group;
    }

    /// The set showing and the seconds till the next comes in (None: it stays on, the only one picked).
    pub(super) fn showing(&self, t: f64) -> (usize, Option<f32>) {
        let tu = tune();
        let alone = (0..SETS.len()).filter(|&i| tu.on(i)).count() <= 1 || pinned().is_some();
        let left = SETS[self.set].hold * tu.stay_k() - (t - self.t_set) as f32;
        (self.set, if alone { None } else { Some(left.max(0.0)) })
    }

    /// One frame: `dt` seconds on, `spec` the music now (128 columns, edge to edge, see `columns`). New rows go into
    /// `sheet`; returns the look to draw, the line's place (the sheet's front) and the colour table (512 colours).
    pub(super) fn step(&mut self, t: f64, dt: f64, spec: &[f32; 128], sheet: &mut Sheet) -> (Look, f64, Vec<f32>) {
        let tu = tune();
        let (asked, to) = went();
        if asked != self.went {
            // (asked in the settings: a scene now, or the next)
            self.went = asked;
            match to {
                Some(i) => self.show(t, i),
                None => {
                    if self.change(t) {
                        self.blend = QUICK;
                    }
                }
            }
        } else if !tu.on(self.set) && pinned().is_none() {
            // (the scene showing was just left out in the settings: on to one picked)
            if self.change(t) {
                self.blend = QUICK;
            }
        } else if let Some((b, _)) = test_next().filter(|&(b, at)| self.set != b && t - self.t0 > at) {
            // (a test copy's one blend, from the pinned set to another at a set time)
            self.from = self.values(t);
            self.t_from = t;
            self.set = b;
            self.blend = SETS[b].blend;
            self.t_set = t;
        } else if t - self.t_set > (SETS[self.set].hold * tu.stay_k()) as f64 && !self.change(t) {
            // (the only one picked: it stays, its time starting again)
            self.t_set = t;
        }
        let v = self.values(t);
        // (a test copy's land filled in its first seconds: BACKLINE_3D_FILL)
        let boost = if test_fill() && t - self.t0 < 4.0 { 40.0 } else { 1.0 };
        self.z += dt * (v[k::POS_SPEED].max(0.0) * tu.speed) as f64 * boost;
        // a row each unit travelled, as many as sixty frames a second would make (more when set faster)
        let cap = ((dt * 60.0 * tu.speed.max(1.0) as f64).ceil() as usize).max(1);
        let mut made = 0;
        while self.threshold < self.z && made < cap {
            self.threshold += 1.0;
            self.row(&v, spec, sheet, &tu);
            made += 1;
        }
        if self.threshold < self.z - ROWS as f64 {
            self.threshold = self.z.floor();
        }
        // the camera turns toward its target a tenth of the way a frame
        let want = unit(sub(target(&v, self.z), eye(&v, self.z)));
        let a = 1.0 - 0.9f32.powf((dt * 60.0) as f32);
        self.fwd = unit([0, 1, 2].map(|i| self.fwd[i] + (want[i] - self.fwd[i]) * a));
        (self.look(&v, &tu), self.z + v[k::LINE_AHEAD] as f64, ramp(&v))
    }

    /// A new row: the valley plus the music plus a little noise, each column following on a spring (quick in the
    /// middle, slow at the edges), then smoothed across five times; drawn one unit past the newest. The settings make
    /// the music taller or lower, and the springs and smoothing quicker (fewer passes) or softer (more).
    fn row(&mut self, v: &[f32; k::N], spec: &[f32; 128], sheet: &mut Sheet, tu: &Tune) {
        let (vh, vc, vw, vs) = (v[k::VALLEY_HEIGHT], v[k::VALLEY_CENTRE], v[k::VALLEY_WIDTH], v[k::VALLEY_SHARP]);
        let valley = |xn: f32| {
            let s = (((xn - vc).abs() - vw) * vs).clamp(0.0, 1.0);
            vh * s * s * (3.0 - 2.0 * s)
        };
        let mut y = [0.0f32; 128];
        let mut w = [0.0f32; 128];
        let (passes, soft) = match tu.smooth {
            0 => (2, -0.25),
            2 => (9, 0.5),
            _ => (5, 0.0),
        };
        for i in 0..128 {
            let xn = i as f32 / 64.0 - 1.0;
            let h = valley(xn) + spec[i] * tu.height + 0.02 * self.rnd01();
            let kk = 0.7 + 0.295 * xn.abs();
            // (softer: partway to the slowest spring; snappier: a quarter quicker)
            let kk = if soft > 0.0 { kk + (0.995 - kk) * soft } else { kk * (1.0 + soft) };
            self.vel[i] += (h - self.prev[i]) * (1.0 - kk);
            y[i] = self.prev[i] + self.vel[i];
            w[i] = h;
            self.vel[i] *= 0.5 * kk;
        }
        for _ in 0..passes {
            for i in 0..128 {
                y[i] += 0.25 * (y[i.saturating_sub(1)] + y[(i + 1).min(127)] - 2.0 * y[i]);
            }
        }
        self.prev.copy_from_slice(&y);
        // (the Walls about twice the camera's height above the land, whatever the set's scale: a set with tall land
        // would make them mountains, one with low land a kerb)
        let tall = (2.2 * v[k::POS_Y] / (0.3 * v[k::TERRAIN_HEIGHT]).max(0.1)).clamp(1.2, 4.0);
        let (y, w) = self.across(&y, &w, valley, tall);
        sheet.next = self.threshold as i64 + 129;
        sheet.push_row(&y, &w, -0.25 * v[k::TERRAIN_SLIDE]);
    }

    /// The whole row across: the music's 128 columns in the middle and SIDE more each side (worked out whether shown or
    /// not: the drawing picks how many). Past the music the land echoes it, calmer the farther out, on the valley's rim
    /// (Wider Land); with Walls on it climbs into cliffs whose height wanders along the way.
    fn across(&self, y: &[f32; 128], w: &[f32; 128], valley: impl Fn(f32) -> f32, tall: f32) -> ([f32; COLS], [f32; COLS]) {
        let mut py = [0.0f32; COLS];
        let mut pw = [0.0f32; COLS];
        py[SIDE..SIDE + 128].copy_from_slice(y);
        pw[SIDE..SIDE + 128].copy_from_slice(w);
        let walls = land_on(land::WALLS);
        // (the walls rise just past the music, or past a strip of foothills when those are shown too: any further out
        // and the fog hides them)
        let (start, climb) = if land_on(land::WIDE) { (30.0, 34.0) } else { (2.0, 34.0) };
        let row = self.threshold as f32;
        for side in 0..2 {
            let rim = valley(if side == 0 { -1.0 } else { 1.0 });
            let tall = tall * (0.85 + 0.3 * wave(row * 0.045 + side as f32 * 17.0) + 0.08 * wave(row * 0.31 + side as f32 * 5.0));
            for j in 0..SIDE {
                // the music mirrored at its edge, minus its valley, fading toward a low rumble
                let m = if side == 0 { j.min(127) } else { 127 - j.min(127) };
                let fall = 0.15 + 0.85 * (-(j as f32) / 22.0).exp();
                let mut h = rim + (y[m] - valley(m as f32 / 64.0 - 1.0)) * fall;
                if walls {
                    let s = ((j as f32 - start) / climb).clamp(0.0, 1.0);
                    h += tall * s * s * (3.0 - 2.0 * s);
                }
                let c = if side == 0 { SIDE - 1 - j } else { SIDE + 128 + j };
                py[c] = h;
                pw[c] = h;
            }
        }
        (py, pw)
    }

    /// The settings as the Terrain's look: the eye and the swell's band measured from the line (the sheet's front);
    /// less blur or trail, or none, when the settings ask.
    fn look(&self, v: &[f32; k::N], tu: &Tune) -> Look {
        let mut l = [0f32; lk::N];
        let fade = v[k::FADE_COLOUR];
        l[lk::EYE] = v[k::POS_X];
        l[lk::EYE + 1] = v[k::POS_Y];
        l[lk::EYE + 2] = v[k::LINE_AHEAD] - v[k::POS_Z];
        l[lk::FWD..lk::FWD + 3].copy_from_slice(&self.fwd);
        l[lk::FOV] = v[k::ZOOM];
        l[lk::XS] = v[k::SCALE_X];
        l[lk::HS] = 0.3 * v[k::TERRAIN_HEIGHT];
        l[lk::FOG_RANGE] = (v[k::FOG_MAX] - v[k::FOG_MIN]).max(0.01);
        l[lk::FOG_START] = v[k::FOG_MIN];
        l[lk::TILE] = v[k::TEXTURE_SCALE];
        l[lk::LIFT] = v[k::TIME_AHEAD] - v[k::LINE_AHEAD];
        l[lk::CLIP] = CLIP - v[k::LINE_AHEAD];
        l[lk::SWELL..lk::SWELL + 4].copy_from_slice(&[v[k::LINE_WIDTH].max(0.01), v[k::LINE_HEIGHT], v[k::LINE_LENGTH], v[k::LINE_BIAS]]);
        l[lk::BUMP] = v[k::BUMP_SCALE];
        for c in 0..3 {
            l[lk::GLOW + c] = v[k::LINE_R + c] * fade;
            l[lk::FOG + c] = v[k::FOG_R + c] * fade;
            l[lk::SIDE + c] = v[k::FOG_R + c] * fade;
        }
        l[lk::FOCUS] = v[k::FOCAL_DEPTH];
        l[lk::COC] = 1.0 / v[k::FOCAL_VARIANCE].max(0.01);
        l[lk::SKY] = v[k::SKY_BLUR];
        l[lk::BLUR] = v[k::LOD];
        l[lk::LEAK] = v[k::FEEDBACK].max(0.0);
        l[lk::ROT] = v[k::FEEDBACK_ROT];
        l[lk::LSCALE] = v[k::FEEDBACK_X];
        l[lk::LSCALE + 1] = v[k::FEEDBACK_Y];
        l[lk::SPEED] = v[k::POS_SPEED] * tu.speed;
        // (less blur: the focus deeper and the whole picture's softening less; none: only a touch of focus left)
        let (soft, focus) = [(1.0, 1.0), (0.45, 0.45), (0.0, 0.08)][tu.blur.min(2) as usize];
        l[lk::BLUR] *= soft;
        l[lk::SKY] *= soft;
        l[lk::COC] *= focus;
        l[lk::LEAK] *= [1.0, 0.5, 0.0][tu.trails.min(2) as usize];
        l
    }
}

/// The scenes of group `g` picked in the settings.
fn members(g: usize, tu: &Tune) -> Vec<usize> {
    (0..SETS.len()).filter(|&i| SETS[i].group == g && tu.on(i)).collect()
}

/// The groups with a scene picked in the settings (all of them, should none be).
fn groups_on(tu: &Tune) -> Vec<usize> {
    let g: Vec<usize> = (0..GROUPS).filter(|&g| !members(g, tu).is_empty()).collect();
    if g.is_empty() {
        (0..GROUPS).collect()
    } else {
        g
    }
}

fn eye(v: &[f32; k::N], z: f64) -> [f32; 3] {
    [v[k::POS_X], v[k::POS_Y], (z + v[k::POS_Z] as f64) as f32]
}

fn target(v: &[f32; k::N], z: f64) -> [f32; 3] {
    [v[k::TARGET_X], v[k::TARGET_Y], (z + v[k::TARGET_Z] as f64) as f32]
}

/// A test copy's one set, kept on (the test switch BACKLINE_3D_SET=<number in SETS>).
fn pinned() -> Option<usize> {
    static SET: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *SET.get_or_init(|| std::env::var("BACKLINE_3D_SET").ok().and_then(|v| v.parse::<usize>().ok()).filter(|&i| i < SETS.len()))
}

/// A test copy's blend to another set (BACKLINE_3D_NEXT=<set>@<seconds in>), with BACKLINE_3D_SET.
fn test_next() -> Option<(usize, f64)> {
    static NEXT: std::sync::OnceLock<Option<(usize, f64)>> = std::sync::OnceLock::new();
    *NEXT.get_or_init(|| {
        let v = std::env::var("BACKLINE_3D_NEXT").ok()?;
        let (s, at) = v.split_once('@')?;
        Some((s.parse::<usize>().ok().filter(|&i| i < SETS.len())?, at.parse().ok()?))
    })
}

/// A test copy's land filled in its first seconds, so a picture needn't wait for it to come in (BACKLINE_3D_FILL=1).
fn test_fill() -> bool {
    static FILL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FILL.get_or_init(|| std::env::var_os("BACKLINE_3D_FILL").is_some())
}

/// Smooth wandering between 0 and 1 (value noise, one bump about every unit).
fn wave(x: f32) -> f32 {
    let hash = |n: f32| {
        let s = (n * 127.1 + 311.7).sin() * 43758.547;
        s - s.floor()
    };
    let (i, f) = (x.floor(), x - x.floor());
    let u = f * f * (3.0 - 2.0 * f);
    hash(i) * (1.0 - u) + hash(i + 1.0) * u
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// The fog's colour (the sky's, and the sides' the land fades to).
pub(super) fn fog(v: &[f32; k::N]) -> [f32; 3] {
    [0, 1, 2].map(|c| v[k::FOG_R + c] * v[k::FADE_COLOUR])
}

/// The glow's colour (the music's line, near the front).
pub(super) fn glow(v: &[f32; k::N]) -> [f32; 3] {
    [0, 1, 2].map(|c| v[k::LINE_R + c] * v[k::FADE_COLOUR])
}

/// The colour by how squarely a spot faces the camera, 512 steps from edge-on to face-on:
/// ((1 - u) ^ (R, G, B) x scale + bias) x fade.
pub(super) fn ramp(v: &[f32; k::N]) -> Vec<f32> {
    let mut out = Vec::with_capacity(512 * 3);
    for i in 0..512 {
        let u = 1.0 - i as f32 / 511.0;
        for c in 0..3 {
            out.push((u.powf(v[k::COLOUR_R + c]) * v[k::COLOUR_SCALE] + v[k::COLOUR_BIAS]) * v[k::FADE_COLOUR]);
        }
    }
    out
}

/// The music as the 128 columns a row is made from: two spectra (256 values each) read at 64 places, `a` low to high
/// across the first half and `b` high to low across the second (so the lows are at both edges); tilted toward the
/// highs by the set's TERRAIN WIDTH and brought down to a peak of one when louder.
pub(super) fn columns(a: &[f32; 256], b: &[f32; 256], tilt: f32) -> [f32; 128] {
    let mut s = [0.0f32; 128];
    for i in 0..64 {
        s[i] = a[i * 255 / 64];
        s[64 + i] = b[255 - (i * 255).div_ceil(64)];
    }
    let mut peak = 1.0f32;
    for (i, v) in s.iter_mut().enumerate() {
        *v *= (tilt * (1.0 - (1.0 - i as f32 / 64.0).abs())).exp();
        peak = peak.max(*v);
    }
    s.map(|v| v / peak)
}

impl Exact {
    /// The set's tilt now (for `columns`).
    pub(super) fn tilt(&self, t: f64) -> f32 {
        self.values(t)[k::TERRAIN_WIDTH]
    }

    /// How far ahead of what is heard the set showing reads the music (seconds).
    pub(super) fn ahead(&self) -> f32 {
        SETS[self.set].ahead
    }
}

/// How much of the music one spectrum takes (seconds): 512 samples at 48 kHz.
pub(super) const SPAN: f64 = 512.0 / 48000.0;

/// The system's spectrum of the music, as it works it out: the latest 512 samples at 48 kHz (other rates held
/// sample by sample), a narrow bell window, a 512-point FFT (magnitudes over 512), blurred across 17 bins, then read at
/// 256 places spaced by pitch (about 18 Hz apart at the bottom, 64 to an octave above 1 kHz, up to 24 kHz), each as
/// 3 ln(1 + 512 m) / ln 513 (a full-scale sine reads about 1.8). The samples are the song's, each set's `ahead`
/// seconds past what is heard (`player::Ahead`), or the latest played when there is no file to read. One channel, so
/// left and right are the same.
pub(super) fn spectra(samples: &[f32], rate: f32) -> ([f32; 256], [f32; 256]) {
    const N: usize = 512;
    let mut out = [0f32; 256];
    if samples.is_empty() || rate <= 0.0 {
        return (out, out);
    }
    let (window, _) = bell(256);
    let (kern, ksum) = bell(8);
    let step = rate as f64 / 48000.0;
    let mut re = vec![0f32; N];
    let mut im = vec![0f32; N];
    let first = samples.len() as f64 - N as f64 * step;
    for (i, v) in re.iter_mut().enumerate() {
        let at = first + i as f64 * step;
        if at >= 0.0 {
            *v = samples[(at as usize).min(samples.len() - 1)] * window[i];
        }
    }
    super::fft(&mut re, &mut im);
    let mut sm = [0f32; 256];
    for k in 0..256 {
        let m = (re[k] * re[k] + im[k] * im[k]).sqrt() / N as f32;
        for (t, w) in kern.iter().enumerate() {
            let j = k as i32 - 8 + t as i32;
            if (0..256).contains(&j) {
                sm[j as usize] += m / ksum * w;
            }
        }
    }
    let top = 2f32.powf(3.98462) - 1.0;
    let ln513 = 513f32.ln();
    for (i, o) in out.iter_mut().enumerate() {
        let pos = (2f64.powf((i as f64 + 0.015625) * 0.015625) as f32 - 1.0) * 255.0 / top;
        let k = (pos.floor() as usize).min(255);
        let fr = pos - k as f32;
        let v = if fr <= 0.0 { sm[k] } else { (1.0 - fr) * sm[k] + fr * if k + 1 < 256 { sm[k + 1] } else { 0.0 } };
        *o = 3.0 * (1.0 + 512.0 * v).ln() / ln513;
    }
    (out, out)
}

/// The bell the analysis uses for its window (n = 256: 512 values) and its blur (n = 8: 17 taps): 2n + 1 values of
/// 2.7 ^ (-(2.355 (i - n) / n)^2 / 0.56) x 2.5 / sqrt(6.36159), the first set to zero; and their sum.
fn bell(n: usize) -> (Vec<f32>, f32) {
    let scale = 2.5 / 6.36159f32.sqrt();
    let mut p: Vec<f32> = (0..2 * n + 1)
        .map(|i| {
            let x = (i as f32 - n as f32) * 2.355 / n as f32;
            2.7f32.powf(-x * x / 0.56) * scale
        })
        .collect();
    p[0] = 0.0;
    let sum = p.iter().sum();
    (p, sum)
}

#[cfg(test)]
mod tests {
    use super::spectra;

    /// A long song goes round every group, each one's sets all shown in turn before moving on, and no group comes
    /// back until all have shown.
    #[test]
    fn every_group_comes_round() {
        use super::super::sets::{GROUPS, SETS};
        let mut sheet = super::Sheet::new();
        let mut e = super::Exact::new(0.0, 7, &mut sheet);
        let size = |g: usize| SETS.iter().filter(|s| s.group == g).count();
        let mut order = vec![SETS[e.set].group];
        let mut run = 1;
        for i in 1..400 {
            let g0 = SETS[e.set].group;
            e.change(i as f64);
            let g = SETS[e.set].group;
            if g == g0 {
                run += 1;
            } else {
                assert_eq!(run, size(g0), "group {} left after {} of its {} sets", g0, run, size(g0));
                order.push(g);
                run = 1;
            }
        }
        for lap in order.chunks(GROUPS).filter(|c| c.len() == GROUPS) {
            let mut l = lap.to_vec();
            l.sort();
            l.dedup();
            assert_eq!(l.len(), GROUPS, "a group came back before all had shown: {:?}", order);
        }
    }

    /// Only the scenes picked in the settings come round, all of them; one picked alone stays on.
    #[test]
    fn picked_scenes_only() {
        use super::super::sets::SETS;
        use super::super::Tune;
        let picked = [3usize, 13, 14, 30];
        let all = (1u64 << SETS.len()) - 1;
        let tu = Tune { off: all & !picked.iter().fold(0u64, |m, &i| m | 1 << i), ..Tune::MADE };
        let mut sheet = super::Sheet::new();
        let mut e = super::Exact::new(0.0, 3, &mut sheet);
        e.set = 3;
        let mut seen = std::collections::BTreeSet::new();
        for i in 1..200 {
            assert!(e.change_with(i as f64, &tu));
            assert!(picked.contains(&e.set), "scene {} wasn't picked", e.set);
            seen.insert(e.set);
        }
        assert_eq!(seen.len(), picked.len(), "not all came round: {:?}", seen);
        let alone = Tune { off: all & !(1 << 13), ..Tune::MADE };
        e.set = 13;
        assert!(!e.change_with(500.0, &alone));
        assert_eq!(e.set, 13);
        // (the showing one left out: on to the one picked)
        e.set = 2;
        assert!(e.change_with(600.0, &alone));
        assert_eq!(e.set, 13);
    }

    /// Test tones read as the reference analysis reads them (a full-scale 1 kHz sine peaks at 1.824 in place 45).
    #[test]
    fn spectrum_matches_the_reference() {
        let tone = |f: f32, a: f32| (0..512).map(|i| a * (std::f32::consts::TAU * f * i as f32 / 48000.0).sin()).collect::<Vec<f32>>();
        let (l, r) = spectra(&tone(1000.0, 1.0), 48000.0);
        for (i, want) in [(45, 1.824), (32, 1.287), (64, 0.289), (0, 0.001), (128, 0.0)] {
            assert!((l[i] - want).abs() < 0.01, "1 kHz, place {}: {} not {}", i, l[i], want);
        }
        assert_eq!(l, r);
        let (l, _) = spectra(&tone(100.0, 0.5), 48000.0);
        for (i, want) in [(10, 1.329), (0, 1.201), (32, 0.246)] {
            assert!((l[i] - want).abs() < 0.01, "100 Hz, place {}: {} not {}", i, l[i], want);
        }
        let (l, _) = spectra(&tone(5000.0, 0.5), 48000.0);
        assert!((l[128] - 1.374).abs() < 0.01, "5 kHz: {}", l[128]);
    }
}
