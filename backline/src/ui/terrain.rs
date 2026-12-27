//! 3D Terrain: a sheet the music builds a row at a time as the camera glides over it (a row a unit): lows at the
//! edges, highs in the middle. Its sets, rows, camera and colours are worked out as its reference does
//! (terrain_exact.rs, the sets in terrain_sets.rs); here the sheet, the music's spectrum and the drawing: lit through a
//! colour ramp by how squarely each spot faces the camera, fogged, then softened by a depth-of-field blur stack, a leak
//! of the last frame and grain.

use eframe::egui;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};

#[path = "terrain_exact.rs"]
mod exact;
#[path = "terrain_sets.rs"]
#[allow(dead_code)]
mod sets;

/// Columns of land past the music on each side (shown for Wider Land and Walls), the columns across (the side ones,
/// the music's 128, the side ones) and slots in the ring of rows (one always empty: the next to fill).
const SIDE: usize = 128;
const COLS: usize = 2 * SIDE + 128;
const RING: usize = 129;
const ROWS: usize = 128;
/// Columns across a reference frame's file (BACKLINE_TERRAIN_FRAME): the music's, and the last again.
const DUMP_COLS: usize = 129;
/// Side columns drawn for Walls alone.
const WALL_SIDE: usize = 48;

/// The land's options, picked in the visuals' right-click menu: bits of `LAND`.
pub(crate) mod land {
    /// calm foothills out to both edges
    pub const WIDE: u8 = 1;
    /// cliffs on both sides that change along the way
    pub const WALLS: u8 = 2;
    /// far hills and a sun past the land's far edge
    pub const SKY: u8 = 4;
    // (8 was Closer, the camera lower: taken out, the owner didn't want it; an old setting with it on is ignored)
    /// light looks turned dark
    pub const NIGHT: u8 = 16;
}
pub(crate) static LAND: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Whether the land option `bit` (`land::*`) is on.
pub(crate) fn land_on(bit: u8) -> bool {
    LAND.load(std::sync::atomic::Ordering::Relaxed) & bit != 0
}

/// The Terrain's settings (right-click it: Visualizer Settings...): which scenes it goes round, and how it takes the
/// music. Shared by every copy of it (the pop-out window's too); saved as the setting `vis_tune`.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Tune {
    /// the scenes left out, a bit each (by number in the sets); never all of them
    pub off: u64,
    /// how tall the music makes the land, and how fast the camera travels over it (1: as made)
    pub height: f32,
    pub speed: f32,
    /// how long each scene stays (0 short, 1 as made, 2 long, 3 very long)
    pub stay: u8,
    /// how the land follows the music (0 snappy, 1 as made, 2 smooth)
    pub smooth: u8,
    /// the blur and the trails (0 as made, 1 less, 2 none)
    pub blur: u8,
    pub trails: u8,
}

impl Tune {
    pub(crate) const MADE: Tune = Tune { off: 0, height: 1.0, speed: 1.0, stay: 1, smooth: 1, blur: 0, trails: 0 };

    /// In range (as read from a settings file): never every scene left out.
    pub(crate) fn clean(self) -> Tune {
        let all = (1u64 << sets::SETS.len()) - 1;
        Tune {
            off: if self.off & all == all { 0 } else { self.off & all },
            height: if self.height.is_finite() { self.height.clamp(0.25, 3.0) } else { 1.0 },
            speed: if self.speed.is_finite() { self.speed.clamp(0.25, 2.0) } else { 1.0 },
            stay: self.stay.min(3),
            smooth: self.smooth.min(2),
            blur: self.blur.min(2),
            trails: self.trails.min(2),
        }
    }

    /// Whether scene `i` is in the round.
    pub(crate) fn on(&self, i: usize) -> bool {
        self.off & (1 << i) == 0
    }

    /// How long a scene stays, as made times this.
    fn stay_k(&self) -> f32 {
        [0.5, 1.0, 2.0, 4.0][self.stay.min(3) as usize]
    }
}

impl Default for Tune {
    fn default() -> Self {
        Tune::MADE
    }
}

static TUNE: std::sync::Mutex<Tune> = std::sync::Mutex::new(Tune::MADE);

/// The Terrain's settings now.
pub(crate) fn tune() -> Tune {
    *TUNE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn set_tune(t: Tune) {
    *TUNE.lock().unwrap_or_else(|e| e.into_inner()) = t.clean();
}

/// Asked from the settings: a scene to show now (`Some(number)`), or the next one (`None`), each copy of the Terrain
/// going to it once, over a few seconds; counted, so a copy sees each ask once.
static GO: std::sync::Mutex<(u32, Option<usize>)> = std::sync::Mutex::new((0, None));

pub(crate) fn go(to: Option<usize>) {
    let mut g = GO.lock().unwrap_or_else(|e| e.into_inner());
    *g = (g.0.wrapping_add(1), to);
}

fn went() -> (u32, Option<usize>) {
    *GO.lock().unwrap_or_else(|e| e.into_inner())
}

/// The scene showing and the seconds till the next (None: it stays on), as the settings' own preview last drew it.
static NOW: std::sync::Mutex<(usize, Option<f32>)> = std::sync::Mutex::new((0, None));

pub(crate) fn now_showing() -> (usize, Option<f32>) {
    *NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// The spot the settings draw their preview in (the others: 0 full screen, 1 Now Playing, 2 the deck, 3 the
/// playlist bar's, 4 the visuals' own window).
pub(crate) const PREVIEW_SLOT: u8 = 5;

/// The scenes in the settings: how many groups, and each scene's group and colours for a swatch (the sky, the glow,
/// and the land from facing you to edge-on).
pub(crate) const SCENE_GROUPS: usize = sets::GROUPS;

pub(crate) struct Scene {
    pub group: usize,
    pub sky: [f32; 3],
    pub glow: [f32; 3],
    pub land: [[f32; 3]; 6],
}

pub(crate) fn scenes() -> Vec<Scene> {
    sets::SETS
        .iter()
        .map(|s| {
            let ramp = exact::ramp(&s.v);
            let at = |ndv: f32| {
                let i = ((ndv * 511.0) as usize).min(511) * 3;
                [ramp[i].clamp(0.0, 1.0), ramp[i + 1].clamp(0.0, 1.0), ramp[i + 2].clamp(0.0, 1.0)]
            };
            Scene {
                group: s.group,
                sky: exact::fog(&s.v).map(|c| c.clamp(0.0, 1.0)),
                glow: exact::glow(&s.v).map(|c| c.clamp(0.0, 1.0)),
                land: [0.95, 0.8, 0.65, 0.5, 0.35, 0.2].map(at),
            }
        })
        .collect()
}

/// Colours kept of each look's ramp.
pub(crate) const RAMP_N: usize = 16;

/// A look: everything the shaders need for a frame, as numbers (so two can be blended).
pub(crate) mod lk {
    /// eye x, eye y, and how far the eye sits behind the front
    pub const EYE: usize = 0;
    /// where the camera looks (a unit vector) and its vertical field of view in degrees
    pub const FWD: usize = 3;
    pub const FOV: usize = 6;
    /// the sheet's sideways stretch and height scale
    pub const XS: usize = 7;
    pub const HS: usize = 8;
    /// fog: how far it takes to close in, and where it starts
    pub const FOG_RANGE: usize = 9;
    pub const FOG_START: usize = 10;
    /// how many times the fine bumps repeat across the sheet
    pub const TILE: usize = 11;
    /// where new rows start settling in, and the leading edge, both from the front
    pub const LIFT: usize = 12;
    pub const CLIP: usize = 13;
    /// the swell around the front: half width, height, ripple frequency, bias
    pub const SWELL: usize = 14;
    pub const BUMP: usize = 18;
    pub const GLOW: usize = 19;
    pub const FOG: usize = 22;
    pub const SIDE: usize = 25;
    /// depth of field: the distance in focus, how fast it blurs away from it, the sky's blur
    pub const FOCUS: usize = 28;
    pub const COC: usize = 29;
    pub const SKY: usize = 30;
    /// the blur everywhere, and the last frame leaking back in: how much, turned how far, stretched how much
    pub const BLUR: usize = 31;
    pub const LEAK: usize = 32;
    pub const ROT: usize = 33;
    pub const LSCALE: usize = 34;
    /// rows (units) a second
    pub const SPEED: usize = 36;
    /// the colour ramp, edge-on to face-on
    pub const RAMP: usize = 37;
    pub const N: usize = RAMP + 3 * super::RAMP_N;
}
pub(crate) type Look = [f32; lk::N];

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-5);
    [v[0] / l, v[1] / l, v[2] / l]
}

// ------------------------------------------------------------------------------------------------ the music
pub(crate) fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let a = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (a.cos(), a.sin());
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (p, q) = (s + k, s + k + len / 2);
                let (tr, ti) = (re[q] * cr - im[q] * ci, re[q] * ci + im[q] * cr);
                re[q] = re[p] - tr;
                im[q] = im[p] - ti;
                re[p] += tr;
                im[p] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
}

// ------------------------------------------------------------------------------------------------ the sheet
/// The sheet's ring of rows, as the vertex program reads it: per point the smoothed height (py), the raw one
/// (pw), the random lift of the tile starting there (tw) and its row's place (z); and the normal of the smoothed
/// heights with the row's sideways offset.
struct Sheet {
    a: Vec<[f32; 4]>,
    b: Vec<[f32; 4]>,
    /// the next row's number (its slot is the number mod RING)
    next: i64,
    /// slots changed since the last upload
    dirty: Vec<usize>,
    seed: u64,
}

impl Sheet {
    fn new() -> Sheet {
        
        Sheet {
            a: vec![[0.0; 4]; COLS * RING],
            b: vec![[0.0, 1.0, 0.0, 0.0]; COLS * RING],
            next: -(ROWS as i64),
            dirty: Vec::new(),
            seed: 0x2545f4914f6cdd1d,
        }
    }

    fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / 16777216.0
    }

    /// A new row of heights `py` as drawn and `pw` (what the swell pulls them toward), shifted `xoff` across.
    fn push_row(&mut self, py: &[f32; COLS], pw: &[f32; COLS], xoff: f32) {
        let n = self.next;
        let slot = n.rem_euclid(RING as i64) as usize;
        let prev = (n - 1).rem_euclid(RING as i64) as usize;
        let older = (n - 2).rem_euclid(RING as i64) as usize;
        for c in 0..COLS {
            let tw = (self.rnd() * 2.0 - 1.0) * 500.0;
            self.a[slot * COLS + c] = [py[c], pw[c], tw, n as f32];
        }
        // normals: across from the neighbours; along, the step from the row before (the row before gets the full
        // difference now that it has a row on each side)
        for (s, back, fwd) in [(slot, prev, None), (prev, older, Some(slot))] {
            for c in 0..COLS {
                let h = |sl: usize, cc: usize| self.a[sl * COLS + cc.min(COLS - 1)][0];
                let dx = (h(s, c + 1) - h(s, c.saturating_sub(1))) / if c == 0 || c >= COLS - 1 { 1.0 } else { 2.0 };
                let dz = match fwd {
                    Some(f) => h(f, c) - h(back, c),
                    None => (h(s, c) - h(back, c)) * 2.0,
                };
                let l = (dx * dx + 1.0 + dz * dz).sqrt();
                let x = if s == slot { xoff } else { self.b[s * COLS + c][3] };
                self.b[s * COLS + c] = [-dx / l, 1.0 / l, -dz / l, x];
            }
        }
        self.dirty.push(slot);
        self.dirty.push(prev);
        self.next += 1;
    }
}

// ------------------------------------------------------------------------------------------------ the GPU side
// the row the sheet's places are counted from (shared by the sheet and its depth of field)
// and which columns are drawn: the first and how many tiles across; and the side fade's span (its first column and
// 1 / its width)
const PLACE: &str = r#"
uniform float zbase;
uniform ivec2 cols;
uniform vec2 fade;
const float SIDE = 128.;
// (the land past the music's edges - Wider Land, Walls - comes down to nothing over the last rows before the far end
// `far`, so a wall's cut end never stands against the sky)
float tail(float cx, float pz, float far){
  float outer = clamp((abs(cx) - 64.) / 10., 0., 1.);
  return 1. - outer * (1. - clamp((far - pz) / 28., 0., 1.));
}
"#;

const SHEET_VS: &str = r#"
uniform sampler2D rowA, rowB;
uniform int oldest;
uniform mat4 mvp;
uniform vec3 eye;
uniform vec2 c8;
uniform vec3 fogp;
uniform vec3 c12;
uniform vec4 c13;
out vec2 tc0; out vec2 tc1; out vec2 tc2; out vec3 tc3; out vec3 tc4; out vec3 tc5; out vec3 tc6; out float tc7;
out float tc8;
// the tangent: across the sheet, or along it when the normal points down the sheet
vec3 side(vec3 n){ return n.z < .99 ? normalize(vec3(n.y, -n.x, 0.)) : normalize(vec3(-n.z, 0., n.x)); }
float near(float z){ float a = clamp(abs(c12.x - z) / c13.x, 0., 1.); return 1. - a * a * (3. - 2. * a); }
void main(){
  // the sheet is separate tiles, four corners each, so tiles can settle in one by one
  int q = gl_VertexID / 4, corner = gl_VertexID % 4;
  int qc = cols.x + q % cols.y, qk = q / cols.y;
  int c = qc + int(corner == 1 || corner == 2), k = qk + int(corner >= 2);
  int slot = (oldest + k) % 129, qslot = (oldest + qk) % 129;
  vec4 A = texelFetch(rowA, ivec2(c, slot), 0);
  vec4 B = texelFetch(rowB, ivec2(c, slot), 0);
  vec4 Q = texelFetch(rowA, ivec2(qc, qslot), 0);
  float cx = float(c) - SIDE - 64., qx = clamp(float(qc) - SIDE - 64., -64., 64.);
  float px = cx + B.w, pz = A.w - zbase;
  vec3 n = normalize(B.xyz);
  tc0 = vec2((float(c) - fade.x) * fade.y, float(slot) / 127.);
  tc8 = clamp((abs(cx) - 64.) / 10., 0., 1.);
  tc1 = vec2(float(c) - SIDE, float(slot)) / 127. * fogp.z;
  // tiles past the lift line settle in from a random height (one per tile), the middle of the sheet first
  float tz = Q.w - zbase + 1. - 50. * (qx / 64.) * (qx / 64.);
  float lift = max((tz - c12.y) * .01, 0.);
  float h0 = (A.x + Q.z * lift * lift) * tail(cx, pz, c12.z);
  vec3 P0 = vec3(px * c8.x, h0, pz);
  vec3 a = side(n), b = cross(n, a);
  vec3 P1 = P0 + a, P2 = P0 + b;
  float e0 = near(pz), e1 = near(P1.z), e2 = near(P2.z);
  float k1 = cos(abs(c12.x - P1.z) * c13.z), k2 = cos(abs(c12.x - P2.z) * c13.z);
  float Hs = h0 * (c8.y + c13.y * k1 * (c13.w + e0));
  float H1 = P1.y * (c8.y + c13.y * k1 * (c13.w + e1));
  float H2 = P2.y * (c8.y + c13.y * k2 * (c13.w + e2));
  float Hf = Hs + .2 * e0 * (A.y * c8.y - Hs);
  vec3 P = vec3(P0.x, Hf, pz);
  gl_Position = mvp * vec4(P, 1.);
  vec3 S0 = vec3(P0.x, Hs, pz);
  vec3 N = normalize(cross(vec3(P2.x, H2, P2.z) - S0, vec3(P1.x, H1, P1.z) - S0));
  vec3 V = eye - P;
  float dist = length(V);
  tc6 = V / dist;
  tc2 = vec2(1. - clamp((dist - fogp.y) * fogp.x, 0., 1.), .2 * e0 * abs(Hf));
  vec3 T = side(N);
  tc3 = T; tc4 = cross(N, T); tc5 = N;
  tc7 = pz - c12.z;
}
"#;

const SHEET_FS: &str = r#"
uniform sampler2D bump, ramp;
uniform float bumpk;
uniform vec2 rampfix;
uniform vec3 glow, fogc, sidec;
uniform float veil; // 1: a backdrop goes in behind afterwards, so fade into it (how much shows, premultiplied)
uniform float walls; // 1: Walls stand past the music's edges
uniform float wide; // 1: land past the music's edges is drawn (Wider Land, Walls): it fades only at the very ends
uniform float dark; // how far Night has made the look dark: the near glow then goes no further than its own colour
in vec2 tc0; in vec2 tc1; in vec2 tc2; in vec3 tc3; in vec3 tc4; in vec3 tc5; in vec3 tc6; in float tc7;
in float tc8;
void main(){
  if (tc7 > 0.) discard;
  vec3 b = texture(bump, tc1).xyz - .5;
  vec3 n = tc3 * (b.x * bumpk) + tc4 * (b.y * bumpk) + tc5 * b.z;
  float ndv = abs(dot(tc6, n) / length(n));
  // (the land past the music's edges lit more as facing you: walls run along the view, and lit edge-on - a look's
  // brightest - they'd glare)
  ndv = mix(ndv, max(ndv, .45), walls * tc8);
  vec3 col = texture(ramp, vec2(ndv * rampfix.x + rampfix.y, .5)).rgb;
  // (the glow grows with the land's height: past the music's edges, where Walls stand tall, only a touch of it; and
  // at Night it never overshoots its colour, a blend in or out of Night going between the two smoothly)
  float g = mix(tc2.y, min(tc2.y, .3), tc8);
  col = mix(mix(col, glow, g), mix(col, glow, min(g, 1.)), dark);
  // (the sheet's sides fade into the side colour: the music's own edges, as made; with land past them, only its last
  // strip, out where it is seldom seen - fading all of it, as before, left the side land a see-through ghost)
  float e = abs(tc0.x - .5);
  float s = mix(clamp(8. * e * e * e, 0., 1.), smoothstep(.44, .5, e), wide);
  if (veil > .5) {
    // (and over its last stretch before the far end, so where the land stops isn't a straight line across the hills)
    float v = tc2.x * (1. - s) * clamp(-tc7 / 18., 0., 1.);
    o = vec4(col * v, v);
    return;
  }
  col = mix(fogc, col, tc2.x);
  col = mix(col, sidec, s);
  o = vec4(col, 1.);
}
"#;

// the depth-of-field pass: the same sheet, writing how far out of focus each point is
const COC_VS: &str = r#"
uniform sampler2D rowA, rowB;
uniform int oldest;
uniform mat4 mvp;
uniform vec3 eye;
uniform vec2 c8;
uniform vec3 c12;
uniform vec4 c13;
uniform vec2 focus;
out float coc; out float tc7;
void main(){
  int q = gl_VertexID / 4, corner = gl_VertexID % 4;
  int qc = cols.x + q % cols.y, qk = q / cols.y;
  int c = qc + int(corner == 1 || corner == 2), k = qk + int(corner >= 2);
  int slot = (oldest + k) % 129, qslot = (oldest + qk) % 129;
  vec4 A = texelFetch(rowA, ivec2(c, slot), 0);
  vec4 B = texelFetch(rowB, ivec2(c, slot), 0);
  vec4 Q = texelFetch(rowA, ivec2(qc, qslot), 0);
  float cx = float(c) - SIDE - 64., qx = clamp(float(qc) - SIDE - 64., -64., 64.);
  float px = cx + B.w, pz = A.w - zbase;
  vec3 n = normalize(B.xyz);
  float tz = Q.w - zbase + 1. - 50. * (qx / 64.) * (qx / 64.);
  float lift = max((tz - c12.y) * .01, 0.);
  float h0 = (A.x + Q.z * lift * lift) * tail(cx, pz, c12.z);
  float a0 = clamp(abs(pz - c12.x) / c13.x, 0., 1.), e0 = 1. - a0 * a0 * (3. - 2. * a0);
  float az = n.z < .99 ? 0. : normalize(vec3(-n.z, 0., n.x)).z;
  float Hs = h0 * (c8.y + c13.y * cos(abs(c12.x - (pz + az)) * c13.z) * (c13.w + e0));
  float Hf = Hs + .2 * e0 * (A.y * c8.y - Hs);
  vec3 P = vec3(px * c8.x, Hf, pz);
  gl_Position = mvp * vec4(P, 1.);
  coc = clamp(abs(length(eye - P) - focus.x) * focus.y, 0., 1.);
  tc7 = pz - c12.z;
}
"#;

const COC_FS: &str = r#"
in float coc; in float tc7;
void main(){ if (tc7 > 0.) discard; o = vec4(coc, 0., 0., 0.); }
"#;

// a quad over the whole target; `v` runs 0..1
const QUAD_VS: &str = r#"
out vec2 v;
void main(){ vec2 a = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2)); v = a; gl_Position = vec4(a * 2. - 1., 0., 1.); }
"#;

const FILL_FS: &str = r#"
uniform vec4 val;
void main(){ o = val; }
"#;

// Horizon: a backdrop past the land's far edge, laid out on the picture (in half-heights from its middle, across as
// well as up, so it is never stretched): two ranges of hills standing on the land's far edge (the far one paler), each
// hiding what is behind it, and a striped sun over them; drawn in the colour the land's ridges take, on the sky's.
// Sized by the picture, not by how much sky the camera sees, they keep their shape as the camera moves (they used to
// squash and grow, and the hills to cover the sun)
const SKY_FS: &str = r#"
in vec2 v;
uniform vec3 fogc, inkc, landc;
uniform float aspect;
uniform vec3 hill; // the land's far edge on the picture, and the hills' lowest and highest tops above it
uniform vec3 sun; // centre (across, up) and radius
uniform vec2 show; // how much the hills and the sun show (they fade out where there's no room for them)
uniform vec2 pan; // how far the hills have turned with the camera, and drifted on their own (seconds)
float hash(float n){ return fract(sin(n) * 43758.5453); }
float wave(float x){ float i = floor(x), f = fract(x); return mix(hash(i), hash(i + 1.), f * f * (3. - 2. * f)); }
float edge(float d, float aa){ return 1. - smoothstep(aa * .5, aa * 1.5, abs(d)); }
void main(){
  vec2 ndc = v * 2. - 1.;
  float xs = ndc.x * aspect, y = ndc.y;
  float aa = max(fwidth(y), 1e-4);
  vec3 col = fogc;
  // the sun in the set's own colours, its stripes closer at the top, its rim soft
  vec2 q = vec2(xs, y) - sun.xy;
  float r = length(q);
  vec3 sunc = mix(fogc, inkc, .55);
  if (r < sun.z) {
    float k = (q.y + sun.z) / (2. * sun.z);
    col = mix(col, sunc, .75 * show.y * step(fract(k * 9.), .2 + .55 * (1. - k)));
  }
  col = mix(col, sunc, .5 * show.y * edge(r - sun.z, aa));
  // two ranges of hills as soft shapes in the land's colour, the far one paler (no outline: a thin line read as
  // lightning, not hills); turning with the camera as far-off hills do
  // (only down to about where the land ends: below that the land fades into the backdrop, and should fade to fog as
  // it always does, not into the hills)
  float foot = smoothstep(hill.x - .03, hill.x + hill.y, y);
  for (int i = 0; i < 2; i++) {
    float fi = float(i);
    float u = xs - pan.x + pan.y * (.012 + .012 * fi);
    float top = hill.x + mix(hill.y, hill.z, wave(u * (1.6 + 1.1 * fi) + 7. * fi) * .75 + wave(u * (4. + 1.5 * fi) + 3. * fi) * .25);
    top -= fi * (hill.z - hill.y) * .3;
    col = mix(col, mix(fogc, landc, .3 + .25 * fi), smoothstep(-aa, aa, top - y) * foot * show.x);
  }
  o = vec4(col, 1.);
}
"#;

// the depth-of-field map softened: four taps half a texel off on the diagonals
const BLUR4_FS: &str = r#"
in vec2 v;
uniform sampler2D src;
uniform vec2 off;
void main(){
  o = (texture(src, v + vec2(off.x, -off.y)) + texture(src, v - off) + texture(src, v + off) + texture(src, v + vec2(-off.x, off.y))) * .25;
}
"#;

// shrinking the picture for the blur stack: the average over each target texel's footprint
const SHRINK_FS: &str = r#"
in vec2 v;
uniform sampler2D src;
uniform vec2 step;
uniform int taps;
void main(){
  vec4 s = vec4(0.);
  for (int i = 0; i < taps; i++) s += texture(src, v + step * (float(i) - float(taps - 1) * .5));
  o = s / float(taps);
}
"#;

// one level of the blur stack: four diagonal taps, weighted by how much of each is sheet
const STACK_FS: &str = r#"
in vec2 v;
uniform sampler2D src;
uniform vec2 off;
void main(){
  vec4 a = texture(src, v + off), b = texture(src, v - off), c = texture(src, v + vec2(off.x, -off.y)), d = texture(src, v - vec2(off.x, -off.y));
  float w = a.a + b.a + c.a + d.a;
  o = w > 0. ? vec4((a.rgb * a.a + b.rgb * b.a + c.rgb * c.a + d.rgb * d.a) / w, w * .25) : vec4(0.);
}
"#;

// the last pass, laid over the sharp picture: the blur stack by how far out of focus each spot is (never less
// than the look's blur), the last frame leaking back in turned and stretched, and grain
const COMP_FS: &str = r#"
in vec2 v;
uniform sampler2D coc, prev, grain, s0, s1, s2, s3;
uniform float blur0, leak, gscale;
uniform vec2 rot, lscale, goff;
void main(){
  float b = clamp(texture(coc, v).x * .75 + blur0, 0., 1.);
  float B6 = b * 6.;
  float lev = clamp((B6 - 2.) * .25, 0., 1.);
  float w = clamp(B6 * .5, 0., 1.);
  vec2 uv = v - B6 * .5 * vec2(.0004, .000225);
  float L = clamp((lev + .1) * 4. - .5, 0., 3.);
  vec3 c0 = texture(s0, uv).rgb, c1 = texture(s1, uv).rgb, c2 = texture(s2, uv).rgb, c3 = texture(s3, uv).rgb;
  vec3 bl = L < 1. ? mix(c0, c1, L) : L < 2. ? mix(c1, c2, L - 1.) : mix(c2, c3, L - 2.);
  float lw = w * leak;
  vec3 acc = (bl - .5 / 128.) * (w - lw);
  float aw = w + leak - lw;
  vec2 q = (v - .5) * lscale;
  vec2 r = vec2(q.x * rot.y + q.y * rot.x, -q.x * rot.x + q.y * rot.y) + .5;
  acc += texture(prev, r).rgb * leak;
  vec4 g = texture(grain, gl_FragCoord.xy * gscale + goff);
  o = vec4(acc / max(aw, 1e-4), aw) + g / 64.;
}
"#;

const COPY_FS: &str = r#"
in vec2 v;
uniform sampler2D src;
void main(){ o = vec4(texture(src, v).rgb, 1.); }
"#;

/// One spot's pictures (full screen, Now Playing, ...), sized to it.
struct Targets {
    w: i32,
    h: i32,
    /// the picture (with depth) and the last one, for the leak
    main: (glow::Framebuffer, glow::Texture, glow::Renderbuffer),
    prev: (glow::Framebuffer, glow::Texture),
    /// depth of field (with its own depth) and its blur partner
    coc: (glow::Framebuffer, glow::Texture, glow::Renderbuffer),
    coc2: (glow::Framebuffer, glow::Texture),
    /// the picture shrunk across, then down, and the four blur levels
    wide: (glow::Framebuffer, glow::Texture),
    small: (glow::Framebuffer, glow::Texture),
    stack: [(glow::Framebuffer, glow::Texture); 4],
    sizes: [(i32, i32); 3],
}

pub(crate) unsafe fn tex(gl: &glow::Context, w: i32, h: i32, fmt: u32, linear: bool) -> glow::Texture {
    let t = gl.create_texture().unwrap();
    gl.bind_texture(glow::TEXTURE_2D, Some(t));
    let (ifmt, ty) = if fmt == glow::RGBA16F { (glow::RGBA16F, glow::HALF_FLOAT) } else if fmt == glow::RGBA32F { (glow::RGBA32F, glow::FLOAT) } else { (glow::RGBA8, glow::UNSIGNED_BYTE) };
    gl.tex_image_2d(glow::TEXTURE_2D, 0, ifmt as i32, w, h, 0, glow::RGBA, ty, None);
    let f = if linear { glow::LINEAR } else { glow::NEAREST } as i32;
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, f);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, f);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    t
}

pub(crate) unsafe fn fbo(gl: &glow::Context, t: glow::Texture, depth: Option<glow::Renderbuffer>) -> glow::Framebuffer {
    let f = gl.create_framebuffer().unwrap();
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
    if let Some(d) = depth {
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(d));
    }
    f
}

unsafe fn depth(gl: &glow::Context, w: i32, h: i32) -> glow::Renderbuffer {
    let r = gl.create_renderbuffer().unwrap();
    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(r));
    gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);
    r
}

impl Targets {
    unsafe fn new(gl: &glow::Context, w: i32, h: i32) -> Targets {
        // sizes for 1920 x 1080, kept in proportion: depth of field 512 x 288, the stack 256 x 144
        let cw = (w * 512 / 1920).max(8);
        let ch = (h * 288 / 1080).max(8);
        let sw = (w * 256 / 1920).max(4);
        let sh = (h * 144 / 1080).max(4);
        let md = depth(gl, w, h);
        let mt = tex(gl, w, h, glow::RGBA8, true);
        let pt = tex(gl, w, h, glow::RGBA8, true);
        let cd = depth(gl, cw, ch);
        let ct = tex(gl, cw, ch, glow::RGBA16F, true);
        let c2 = tex(gl, cw, ch, glow::RGBA16F, true);
        let wt = tex(gl, sw, h, glow::RGBA16F, true);
        let st = tex(gl, sw, sh, glow::RGBA16F, true);
        let stack = [0, 1, 2, 3].map(|_| {
            let t = tex(gl, sw, sh, glow::RGBA16F, true);
            (fbo(gl, t, None), t)
        });
        Targets {
            w,
            h,
            main: (fbo(gl, mt, Some(md)), mt, md),
            prev: (fbo(gl, pt, None), pt),
            coc: (fbo(gl, ct, Some(cd)), ct, cd),
            coc2: (fbo(gl, c2, None), c2),
            wide: (fbo(gl, wt, None), wt),
            small: (fbo(gl, st, None), st),
            stack,
            sizes: [(cw, ch), (sw, h), (sw, sh)],
        }
    }

    unsafe fn free(&self, gl: &glow::Context) {
        for (f, t) in [(self.main.0, self.main.1), self.prev, (self.coc.0, self.coc.1), self.coc2, self.wide, self.small]
            .into_iter()
            .chain(self.stack.iter().copied())
        {
            gl.delete_framebuffer(f);
            gl.delete_texture(t);
        }
        gl.delete_renderbuffer(self.main.2);
        gl.delete_renderbuffer(self.coc.2);
    }
}

#[derive(Default)]
struct Progs {
    sheet: Option<glow::Program>,
    coc: Option<glow::Program>,
    fill: Option<glow::Program>,
    blur4: Option<glow::Program>,
    shrink: Option<glow::Program>,
    stack: Option<glow::Program>,
    comp: Option<glow::Program>,
    copy: Option<glow::Program>,
    sky: Option<glow::Program>,
}

pub(crate) unsafe fn program(gl: &glow::Context, version: &str, vs: &str, fs: &str) -> Option<glow::Program> {
    let head = "#ifdef GL_ES\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\n#endif\n";
    let p = gl.create_program().ok()?;
    let mut shaders = Vec::new();
    for (kind, src) in [
        (glow::VERTEX_SHADER, format!("{}{}{}", version, head, vs)),
        (glow::FRAGMENT_SHADER, format!("{}{}out vec4 o;\n{}", version, head, fs)),
    ] {
        let s = gl.create_shader(kind).ok()?;
        gl.shader_source(s, &src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            crate::api::log(&format!("3D: shader didn't compile: {}", gl.get_shader_info_log(s)));
            return None;
        }
        gl.attach_shader(p, s);
        shaders.push(s);
    }
    gl.link_program(p);
    for s in shaders {
        gl.detach_shader(p, s);
        gl.delete_shader(s);
    }
    if !gl.get_program_link_status(p) {
        crate::api::log(&format!("3D: shader didn't link: {}", gl.get_program_info_log(p)));
        return None;
    }
    Some(p)
}

/// What the terrain needs each frame besides the GL context.
pub(crate) struct Input {
    /// seconds, steadily rising
    pub t: f64,
    /// the latest samples (-1..1): the last channel (the only one in mono) and the first; and their rate
    pub samples: Vec<f32>,
    pub first: Vec<f32>,
    pub rate: f32,
    /// changes when the song does (a new group of sets comes in)
    pub song: u64,
    /// the song playing, for reading it ahead of what is heard (None: nothing playing)
    pub music: Option<Music>,
}

/// A song playing: its file (with a number that changes with it), where it is (song seconds), how fast it plays and
/// its A-B loop (seconds) while one is on.
pub(crate) struct Music {
    pub file: (u64, std::sync::Arc<Vec<u8>>),
    pub at: f64,
    pub speed: f32,
    pub ab: Option<(f32, f32)>,
}

impl Music {
    /// The song's place `secs` seconds from now as heard (around the loop while one is on).
    fn ahead(&self, secs: f32) -> f64 {
        let to = self.at + (secs * self.speed) as f64;
        match self.ab {
            Some((a, b)) if self.at < b as f64 && to > b as f64 => a as f64 + (to - b as f64) % (b - a).max(0.05) as f64,
            _ => to,
        }
    }
}

/// The 3D Terrain's state: the sheet, the music, the look, and the GL objects (one set of pictures per spot).
pub(crate) struct Terrain {
    sheet: Sheet,
    /// the reference's own way, its colour table this frame (512 colours), and the song as it reads it (ahead of what
    /// is heard)
    exact: Option<Box<exact::Exact>>,
    exact_ramp: Vec<f32>,
    /// how far Night has turned the look dark (0 off or a dark look, 1 a light one made dark)
    dark: f32,
    ahead: crate::player::Ahead,
    /// how far the front has moved (rows), the last frame's time and the look now
    front: f64,
    t_last: f64,
    look: Look,
    /// a reference frame from a file, drawn as it was (the test switch BACKLINE_TERRAIN_FRAME)
    dump: Option<(Look, Vec<f32>, f64, i64)>,
    failed: bool,
    head: String,
    progs: Progs,
    vao: Option<glow::VertexArray>,
    ibuf: Option<glow::Buffer>,
    rows: Option<(glow::Texture, glow::Texture)>,
    bump: Option<glow::Texture>,
    grain: Option<glow::Texture>,
    ramp: Option<glow::Texture>,
    slots: std::collections::HashMap<u8, Targets>,
    seed: u64,
    frame: u64,
}

impl Default for Terrain {
    fn default() -> Self {
        Terrain {
            sheet: Sheet::new(),
            exact: None,
            exact_ramp: Vec::new(),
            dark: 0.0,
            ahead: Default::default(),
            front: 0.0,
            t_last: -1.0,
            look: [0.0; lk::N],
            dump: None,
            failed: false,
            head: String::new(),
            progs: Progs::default(),
            vao: None,
            ibuf: None,
            rows: None,
            bump: None,
            grain: None,
            ramp: None,
            slots: Default::default(),
            seed: 0x9e3779b97f4a7c15,
            frame: 0,
        }
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Night: a light look made dark. The sky goes nearly black, its tint kept, and every colour is as bright as it stood
/// out from the sky (paper and ink become ink and paper; grey land with white ridges, dark land with grey ones), but
/// never past a soft grey, and its tint kept without spilling into white: a pale, bright look turns to dim land, not a
/// white glare. A dark look stays as it is.
fn night(l: &mut Look, ramp: &mut [f32]) -> f32 {
    let lum = |c: &[f32]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let sky = lum(&l[lk::FOG..lk::FOG + 3]);
    let f = smooth((sky - 0.3) / 0.15);
    if f <= 0.0 {
        return 0.0;
    }
    // (the brightness set, the tint around it kept as it was at most: brightening a deep colour never washes it out)
    let to = |c: &mut [f32], want: f32| {
        let was = lum(c);
        let want = was + f * (want - was);
        let k = (want / was.max(1e-3)).min(1.0);
        for v in c.iter_mut() {
            *v = (want + (*v - was) * k).clamp(0.0, 1.0);
        }
    };
    for o in [lk::FOG, lk::SIDE] {
        to(&mut l[o..o + 3], 0.035);
    }
    // (the music's glow stays lit, but soft: over land this dark a bright one blew out to white)
    to(&mut l[lk::GLOW..lk::GLOW + 3], 0.4);
    for c in ramp.chunks_mut(3) {
        let was = lum(c);
        let want = 0.04 + if was < sky { ((sky - was) * 1.25).min(0.55) } else { ((was - sky) * 1.25).min(0.45) };
        to(c, want);
    }
    f
}

/// The shape the looks are made for. A narrower spot (a window made thin or tall) keeps all of this width in view and
/// sees more above and below, instead of losing the sides and looking zoomed in; a wider one sees more at the sides.
pub(crate) const WIDE: f32 = 16.0 / 9.0;

/// A column-major perspective times a look-at, leaning `roll` radians (the terrain's camera keeps level). `fov_deg`
/// is up and down at WIDE or wider.
fn camera(eye: [f32; 3], fwd: [f32; 3], fov_deg: f32, aspect: f32, roll: f32) -> [f32; 16] {
    let f = fwd;
    let up = [0.0f32, 1.0, 0.0];
    let mut r = [f[1] * up[2] - f[2] * up[1], f[2] * up[0] - f[0] * up[2], f[0] * up[1] - f[1] * up[0]];
    let rl = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt().max(1e-5);
    r = [r[0] / rl, r[1] / rl, r[2] / rl];
    let u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
    let (sr, cr) = roll.sin_cos();
    let (r, u) = ([0, 1, 2].map(|i| r[i] * cr + u[i] * sr), [0, 1, 2].map(|i| u[i] * cr - r[i] * sr));
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sy = 1.0 / (fov_deg.to_radians() * 0.5).tan() * (aspect / WIDE).min(1.0);
    let sx = sy / aspect;
    let (near, far) = (0.2f32, 2000.0f32);
    let (za, zb) = ((far + near) / (near - far), 2.0 * far * near / (near - far));
    // rows of the clip transform: x = sx (r . (P - eye)), y = sy (u . (P - eye)), w = f . (P - eye)
    let rows = [
        [sx * r[0], sx * r[1], sx * r[2], -sx * dot(r, eye)],
        [sy * u[0], sy * u[1], sy * u[2], -sy * dot(u, eye)],
        [-za * f[0], -za * f[1], -za * f[2], za * dot(f, eye) + zb],
        [f[0], f[1], f[2], -dot(f, eye)],
    ];
    let mut m = [0f32; 16];
    for (i, row) in rows.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            m[j * 4 + i] = *v;
        }
    }
    m
}

impl Terrain {
    fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / 16777216.0
    }

    /// Move the sheet and the look on to `inp.t`.
    fn step(&mut self, inp: &Input) {
        let dt = if self.t_last < 0.0 { 0.0 } else { (inp.t - self.t_last).clamp(0.0, 0.25) };
        self.t_last = inp.t;
        let e = self.exact.get_or_insert_with(|| Box::new(exact::Exact::new(inp.t, inp.song, &mut self.sheet)));
        // the music as far ahead of what is heard as the set reads it (else what has just played); the last channel
        // (the right in stereo) on the sheet's left half, which the camera sees on the right
        let read = inp.music.as_ref().and_then(|m| self.ahead.read(&m.file, m.ahead(e.ahead()), exact::SPAN));
        let (last, first, rate) = match &read {
            Some((l, f, r)) => (l, f, *r as f32),
            None => (&inp.samples, &inp.first, inp.rate),
        };
        let (a, _) = exact::spectra(last, rate);
        let (b, _) = if first.len() == last.len() { exact::spectra(first, rate) } else { (a, a) };
        let spec = exact::columns(&a, &b, e.tilt(inp.t));
        let (look, front, ramp) = e.step(inp.t, dt, &spec, &mut self.sheet);
        self.look = look;
        self.front = front;
        self.exact_ramp = ramp;
        self.dark = 0.0;
        if land_on(land::NIGHT) {
            // (each end of a blend turned on its own, then blended: see `Exact::ends`)
            let (from, to, a) = e.ends(inp.t);
            let [(l0, r0, d0), (l1, r1, d1)] = [from, to].map(|v| {
                let mut l = self.look;
                let f = exact::fog(&v);
                l[lk::FOG..lk::FOG + 3].copy_from_slice(&f);
                l[lk::SIDE..lk::SIDE + 3].copy_from_slice(&f);
                l[lk::GLOW..lk::GLOW + 3].copy_from_slice(&exact::glow(&v));
                let mut r = exact::ramp(&v);
                let d = night(&mut l, &mut r);
                (l, r, d)
            });
            self.dark = d0 + (d1 - d0) * a;
            for o in [lk::FOG, lk::SIDE, lk::GLOW] {
                for c in o..o + 3 {
                    self.look[c] = l0[c] + (l1[c] - l0[c]) * a;
                }
            }
            for (i, v) in self.exact_ramp.iter_mut().enumerate() {
                *v = r0[i] + (r1[i] - r0[i]) * a;
            }
        }
    }

    unsafe fn init(&mut self, gl: &glow::Context) -> bool {
        if self.failed {
            return false;
        }
        if self.vao.is_some() {
            return true;
        }
        self.head = egui_glow::ShaderVersion::get(gl).version_declaration().to_string();
        let h = self.head.clone();
        self.progs = Progs {
            sheet: program(gl, &h, &format!("{}{}", PLACE, SHEET_VS), SHEET_FS),
            coc: program(gl, &h, &format!("{}{}", PLACE, COC_VS), COC_FS),
            fill: program(gl, &h, QUAD_VS, FILL_FS),
            blur4: program(gl, &h, QUAD_VS, BLUR4_FS),
            shrink: program(gl, &h, QUAD_VS, SHRINK_FS),
            stack: program(gl, &h, QUAD_VS, STACK_FS),
            comp: program(gl, &h, QUAD_VS, COMP_FS),
            copy: program(gl, &h, QUAD_VS, COPY_FS),
            sky: program(gl, &h, QUAD_VS, SKY_FS),
        };
        let p = &self.progs;
        if [p.sheet, p.coc, p.fill, p.blur4, p.shrink, p.stack, p.comp, p.copy, p.sky].iter().any(|x| x.is_none()) {
            self.failed = true;
            return false;
        }
        // the sheet's triangles: two per tile, each tile between neighbouring rows with four corners of its own
        let mut idx: Vec<u32> = Vec::with_capacity((ROWS - 1) * (COLS - 1) * 6);
        for q in 0..(ROWS - 1) * (COLS - 1) {
            let a = (q * 4) as u32;
            idx.extend_from_slice(&[a, a + 1, a + 2, a, a + 2, a + 3]);
        }
        let vao = gl.create_vertex_array().unwrap();
        gl.bind_vertex_array(Some(vao));
        let ib = gl.create_buffer().unwrap();
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ib));
        let bytes: Vec<u8> = idx.iter().flat_map(|v| v.to_le_bytes()).collect();
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
        gl.bind_vertex_array(None);
        self.vao = Some(vao);
        self.ibuf = Some(ib);
        self.rows = Some((tex(gl, COLS as i32, RING as i32, glow::RGBA32F, false), tex(gl, COLS as i32, RING as i32, glow::RGBA32F, false)));
        self.sheet.dirty = (0..RING).collect();
        // the fine bumps: a soft random normal map (128 x 128, wrapping), and the grain: even noise in every channel
        let bump = make_bump(&mut self.seed);
        let t = tex(gl, 128, 128, glow::RGBA8, true);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 128, 128, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(&bump));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
        self.bump = Some(t);
        let mut g = Vec::with_capacity(128 * 128 * 4 * 4);
        for _ in 0..128 * 128 * 4 {
            g.extend_from_slice(&(self.rnd() * 2.0 - 1.0).to_le_bytes());
        }
        let t = tex(gl, 128, 128, glow::RGBA32F, false);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA32F as i32, 128, 128, 0, glow::RGBA, glow::FLOAT, Some(&g));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
        self.grain = Some(t);
        self.ramp = Some(tex(gl, 512, 1, glow::RGBA16F, true));
        gl.bind_texture(glow::TEXTURE_2D, None);
        if let Ok(path) = std::env::var("BACKLINE_TERRAIN_FRAME") {
            self.dump = load_dump(&path);
            if let Some((_, _, _, _)) = &self.dump {
                // (its 128 columns into the middle of ours)
                let (a, b) = read_dump_rows(&path).unwrap_or_default();
                if a.len() == DUMP_COLS * RING {
                    for slot in 0..RING {
                        for c in 0..128 {
                            self.sheet.a[slot * COLS + SIDE + c] = a[slot * DUMP_COLS + c];
                            self.sheet.b[slot * COLS + SIDE + c] = b[slot * DUMP_COLS + c];
                        }
                    }
                }
            }
        }
        true
    }

    /// Draw the terrain into the spot `info` gives (its own pictures, made again when its size changes); false when
    /// the graphics can't (too old for its shaders).
    pub(crate) unsafe fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, slot: u8, inp: &Input) -> bool {
        if !self.init(gl) {
            return false;
        }
        if inp.t != self.t_last && self.dump.is_none() {
            self.step(inp);
        }
        if slot == PREVIEW_SLOT {
            if let Some(e) = &self.exact {
                *NOW.lock().unwrap_or_else(|e| e.into_inner()) = e.showing(inp.t);
            }
        }
        self.frame += 1;
        let vp = info.viewport_in_pixels();
        let (w, h) = (vp.width_px.max(16), vp.height_px.max(16));
        if self.slots.get(&slot).is_none_or(|s| s.w != w || s.h != h) {
            if let Some(old) = self.slots.remove(&slot) {
                old.free(gl);
            }
            let t = Targets::new(gl, w, h);
            for f in [t.main.0, t.prev.0] {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
                gl.disable(glow::SCISSOR_TEST);
                gl.viewport(0, 0, w, h);
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            self.slots.insert(slot, t);
        }
        // the look (or the dumped frame's), its ramp, and the rows that changed
        let (look, zfront, oldest, rn) = match &self.dump {
            None if self.exact.is_some() && self.exact_ramp.len() == 512 * 3 => {
                gl.bind_texture(glow::TEXTURE_2D, self.ramp);
                let bytes: Vec<u8> = self.exact_ramp.chunks(3).flat_map(|c| [c[0], c[1], c[2], 1.0]).flat_map(|v| v.to_le_bytes()).collect();
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16F as i32, 512, 1, 0, glow::RGBA, glow::FLOAT, Some(&bytes));
                (self.look, self.front, self.sheet.next - ROWS as i64, 0.0)
            }
            Some((l, ramp, front, oldest)) => {
                gl.bind_texture(glow::TEXTURE_2D, self.ramp);
                let bytes: Vec<u8> = ramp.chunks(3).flat_map(|c| [c[0], c[1], c[2], 1.0]).flat_map(|v| v.to_le_bytes()).collect();
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16F as i32, 512, 1, 0, glow::RGBA, glow::FLOAT, Some(&bytes));
                (*l, *front, *oldest, 0.0)
            }
            None => {
                let l = self.look;
                let mut bytes = Vec::with_capacity(RAMP_N * 16);
                for i in 0..RAMP_N {
                    let c = &l[lk::RAMP + 3 * i..lk::RAMP + 3 * i + 3];
                    for v in [c[0], c[1], c[2], 1.0] {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                }
                gl.bind_texture(glow::TEXTURE_2D, self.ramp);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16F as i32, RAMP_N as i32, 1, 0, glow::RGBA, glow::FLOAT, Some(&bytes));
                (l, self.front, self.sheet.next - ROWS as i64, RAMP_N as f32)
            }
        };
        if let Some((ta, tb)) = self.rows {
            let mut d = std::mem::take(&mut self.sheet.dirty);
            d.sort_unstable();
            d.dedup();
            for s in d {
                for (t, src) in [(ta, &self.sheet.a), (tb, &self.sheet.b)] {
                    let row = &src[s * COLS..(s + 1) * COLS];
                    let bytes: Vec<u8> = row.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect();
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, s as i32, COLS as i32, 1, glow::RGBA, glow::FLOAT, glow::PixelUnpackData::Slice(&bytes));
                }
            }
        }
        gl.bind_texture(glow::TEXTURE_2D, None);
        let (gx, gy) = (self.rnd(), self.rnd());
        let t = &self.slots[&slot];
        let zbase = zfront.floor();
        let front = (zfront - zbase) as f32;
        let eye = [look[lk::EYE], look[lk::EYE + 1], front - look[lk::EYE + 2]];
        let fwd = unit([look[lk::FWD], look[lk::FWD + 1], look[lk::FWD + 2]]);
        let aspect = w as f32 / h as f32;
        let mvp = camera(eye, fwd, look[lk::FOV], aspect, 0.0);
        let c12 = [front, front + look[lk::LIFT], front + look[lk::CLIP]];
        // the columns drawn: the music's, and the side ones for Wider Land (all) or Walls
        let side = if land_on(land::WIDE) {
            SIDE
        } else if land_on(land::WALLS) {
            WALL_SIDE
        } else {
            0
        };
        let tiles = 127 + 2 * side;
        let span = (((SIDE - side) as i32, tiles as i32), ((SIDE - side) as f32, 1.0 / tiles as f32));
        let count = ((ROWS - 1) * tiles * 6) as i32;
        let p = &self.progs;
        let (ta, tb) = self.rows.unwrap();
        let oldest_slot = oldest.rem_euclid(RING as i64) as i32;
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.disable(glow::CULL_FACE);
        gl.color_mask(true, true, true, true);
        gl.depth_mask(true);

        // 1. the sheet, over the fog colour
        let sp = p.sheet.unwrap();
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.main.0));
        gl.viewport(0, 0, t.w, t.h);
        let fog = &look[lk::FOG..lk::FOG + 3];
        let sky = land_on(land::SKY);
        // (with Horizon, nothing yet: the land says how much of it shows and the backdrop goes in behind it)
        if sky {
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
        } else {
            gl.clear_color(fog[0], fog[1], fog[2], 1.0);
        }
        gl.clear_depth_f32(1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        gl.use_program(Some(sp));
        let u = |n: &str| gl.get_uniform_location(sp, n);
        sheet_uniforms(gl, sp, ta, tb, oldest_slot, zbase as f32, &mvp, eye, &look, c12, span);
        gl.uniform_3_f32(u("fogp").as_ref(), 1.0 / look[lk::FOG_RANGE].max(0.01), look[lk::FOG_START], look[lk::TILE]);
        gl.uniform_1_f32(u("bumpk").as_ref(), look[lk::BUMP]);
        // a reference frame's ramp has 512 colours; ours keeps a few, each at its texel's centre
        if rn > 0.0 {
            gl.uniform_2_f32(u("rampfix").as_ref(), (rn - 1.0) / rn, 0.5 / rn);
        } else {
            gl.uniform_2_f32(u("rampfix").as_ref(), 1.0, 0.0);
        }
        gl.uniform_3_f32_slice(u("glow").as_ref(), &look[lk::GLOW..lk::GLOW + 3]);
        gl.uniform_3_f32_slice(u("fogc").as_ref(), fog);
        gl.uniform_3_f32_slice(u("sidec").as_ref(), &look[lk::SIDE..lk::SIDE + 3]);
        gl.uniform_1_f32(u("veil").as_ref(), if sky { 1.0 } else { 0.0 });
        gl.uniform_1_f32(u("walls").as_ref(), if land_on(land::WALLS) { 1.0 } else { 0.0 });
        gl.uniform_1_f32(u("wide").as_ref(), if side > 0 { 1.0 } else { 0.0 });
        gl.uniform_1_f32(u("dark").as_ref(), self.dark);
        gl.uniform_1_i32(u("bump").as_ref(), 2);
        gl.uniform_1_i32(u("ramp").as_ref(), 3);
        gl.active_texture(glow::TEXTURE2);
        gl.bind_texture(glow::TEXTURE_2D, self.bump);
        gl.active_texture(glow::TEXTURE3);
        gl.bind_texture(glow::TEXTURE_2D, self.ramp);
        gl.bind_vertex_array(self.vao);
        gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_INT, 0);
        if sky {
            // the backdrop behind what shows of the land, the land's fog fading into it (the ridges' colour: the
            // ramp's edge-on end)
            let ink = if self.exact_ramp.len() >= 3 { [self.exact_ramp[0], self.exact_ramp[1], self.exact_ramp[2]] } else { [look[lk::RAMP], look[lk::RAMP + 1], look[lk::RAMP + 2]] };
            // (the hills in the land's own colour: the ramp's middle, averaged)
            let land = if self.exact_ramp.len() == 512 * 3 {
                let mut s = [0.0f32; 3];
                for c in self.exact_ramp[64 * 3..448 * 3].chunks(3) {
                    for i in 0..3 {
                        s[i] += c[i] / 384.0;
                    }
                }
                s
            } else {
                ink
            };
            // (never the sky's own shade: a little darker under a light sky, lighter under a dark one)
            let lum = |c: &[f32]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let (lf, ll) = (lum(fog), lum(&land));
            let want = if lf > 0.5 { ll.min(lf - 0.22) } else { ll.max(lf + 0.12) };
            let k = want / ll.max(1e-3);
            let land = land.map(|v| (v * k).clamp(0.0, 1.0));
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::ONE_MINUS_DST_ALPHA, glow::ONE, glow::ONE, glow::ONE);
            self.backdrop(gl, eye, fwd, look[lk::FOV], aspect, c12[2], fog, ink, land, inp.t);
            gl.disable(glow::BLEND);
        }

        // 2. depth of field: the sky's blur, then the sheet's
        let (cw, ch) = t.sizes[0];
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.coc.0));
        gl.viewport(0, 0, cw, ch);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.disable(glow::DEPTH_TEST);
        let fp = p.fill.unwrap();
        gl.use_program(Some(fp));
        // (the backdrop's hills stay readable however blurred the look's sky)
        let sky_blur = look[lk::SKY];
        gl.uniform_4_f32(gl.get_uniform_location(fp, "val").as_ref(), sky_blur, 1.0, 1.0, 1.0);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.enable(glow::DEPTH_TEST);
        let cp = p.coc.unwrap();
        gl.use_program(Some(cp));
        sheet_uniforms(gl, cp, ta, tb, oldest_slot, zbase as f32, &mvp, eye, &look, c12, span);
        gl.uniform_2_f32(gl.get_uniform_location(cp, "focus").as_ref(), look[lk::FOCUS], look[lk::COC]);
        gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_INT, 0);
        gl.disable(glow::DEPTH_TEST);
        gl.bind_vertex_array(self.vao);
        // softened five times
        let bp = p.blur4.unwrap();
        gl.use_program(Some(bp));
        gl.uniform_1_i32(gl.get_uniform_location(bp, "src").as_ref(), 0);
        gl.uniform_2_f32(gl.get_uniform_location(bp, "off").as_ref(), 0.5 / cw as f32, 0.5 / ch as f32);
        gl.active_texture(glow::TEXTURE0);
        for i in 0..5 {
            let (src, dst) = if i % 2 == 0 { (t.coc.1, t.coc2.0) } else { (t.coc2.1, t.coc.0) };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(dst));
            gl.bind_texture(glow::TEXTURE_2D, Some(src));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        // (five passes end in coc2)

        // 3. the picture shrunk, across then down
        let shp = p.shrink.unwrap();
        gl.use_program(Some(shp));
        let su = |n: &str| gl.get_uniform_location(shp, n);
        gl.uniform_1_i32(su("src").as_ref(), 0);
        let (sw, sh) = t.sizes[2];
        let kx = ((t.w as f32 / sw as f32).round() as i32).clamp(1, 16);
        gl.uniform_2_f32(su("step").as_ref(), 1.0 / t.w as f32, 0.0);
        gl.uniform_1_i32(su("taps").as_ref(), kx);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.wide.0));
        gl.viewport(0, 0, sw, t.h);
        gl.bind_texture(glow::TEXTURE_2D, Some(t.main.1));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        let ky = ((t.h as f32 / sh as f32).round() as i32).clamp(1, 16);
        gl.uniform_2_f32(su("step").as_ref(), 0.0, 1.0 / t.h as f32);
        gl.uniform_1_i32(su("taps").as_ref(), ky);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.small.0));
        gl.viewport(0, 0, sw, sh);
        gl.bind_texture(glow::TEXTURE_2D, Some(t.wide.1));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);

        // 4. the blur stack: each level blurs the one before, wider each time
        let stp = p.stack.unwrap();
        gl.use_program(Some(stp));
        gl.uniform_1_i32(gl.get_uniform_location(stp, "src").as_ref(), 0);
        let mut src = t.small.1;
        for (i, o) in [0.5f32, 1.0, 2.0, 4.0].iter().enumerate() {
            gl.uniform_2_f32(gl.get_uniform_location(stp, "off").as_ref(), o / sw as f32, o / sh as f32);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.stack[i].0));
            gl.bind_texture(glow::TEXTURE_2D, Some(src));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            src = t.stack[i].1;
        }

        // 5. the last pass, over the sharp picture
        let cmp = p.comp.unwrap();
        gl.use_program(Some(cmp));
        let cu = |n: &str| gl.get_uniform_location(cmp, n);
        for (i, (name, tx)) in [("coc", t.coc2.1), ("prev", t.prev.1), ("grain", self.grain.unwrap()), ("s0", t.stack[0].1), ("s1", t.stack[1].1), ("s2", t.stack[2].1), ("s3", t.stack[3].1)]
            .into_iter()
            .enumerate()
        {
            gl.active_texture(glow::TEXTURE0 + i as u32);
            gl.bind_texture(glow::TEXTURE_2D, Some(tx));
            gl.uniform_1_i32(cu(name).as_ref(), i as i32);
        }
        gl.uniform_1_f32(cu("blur0").as_ref(), look[lk::BLUR]);
        // a trail stretched far out of shape smears the middle of the last frame over the picture (streaks, a ghost of
        // the hills): it fades out as the stretch grows (a reference frame keeps it)
        let warp = |s: f32| s.max(1e-3).ln().abs();
        let stretch = warp(look[lk::LSCALE]).max(warp(look[lk::LSCALE + 1]));
        let fade = if self.dump.is_some() { 1.0 } else { 1.0 - smooth((stretch - 0.3) / 0.3) };
        gl.uniform_1_f32(cu("leak").as_ref(), look[lk::LEAK] * fade);
        // (the textures here run upward, so the turn goes the other way round)
        gl.uniform_2_f32(cu("rot").as_ref(), -look[lk::ROT].sin(), look[lk::ROT].cos());
        gl.uniform_2_f32(cu("lscale").as_ref(), look[lk::LSCALE], look[lk::LSCALE + 1]);
        // the grain as coarse as at 1080 lines, at a new place each frame
        gl.uniform_1_f32(cu("gscale").as_ref(), 1080.0 / t.h as f32 / 128.0);
        gl.uniform_2_f32(cu("goff").as_ref(), gx, gy);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.main.0));
        gl.viewport(0, 0, t.w, t.h);
        gl.enable(glow::BLEND);
        gl.blend_equation(glow::FUNC_ADD);
        gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.disable(glow::BLEND);

        // 6. kept for the next frame's leak, and onto the screen inside egui's clip
        let cpy = p.copy.unwrap();
        gl.use_program(Some(cpy));
        gl.uniform_1_i32(gl.get_uniform_location(cpy, "src").as_ref(), 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(t.main.1));
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.prev.0));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
        let clip = info.clip_rect_in_pixels();
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        for i in 0..7 {
            gl.active_texture(glow::TEXTURE0 + i);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
        gl.active_texture(glow::TEXTURE0);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.enable(glow::BLEND);
        true
    }
}

impl Terrain {
    /// Horizon's backdrop (SKY_FS), blended in behind the land (see SHEET_FS's veil), laid out on the picture: the
    /// hills standing on the land's far edge (where it is seen straight ahead), up to a seventh of the picture over it,
    /// and the sun over them on the right, wholly in the picture; each fades out when there's no room for it (the camera
    /// looking down so steeply that the land fills the picture).
    #[allow(clippy::too_many_arguments)]
    unsafe fn backdrop(&self, gl: &glow::Context, eye: [f32; 3], f: [f32; 3], fov: f32, aspect: f32, clip: f32, fog: &[f32], ink: [f32; 3], land: [f32; 3], t: f64) {
        let Some(p) = self.progs.sky else { return };
        let (hx, hy, hs) = horizon(eye, f, fov, aspect, clip);
        gl.disable(glow::DEPTH_TEST);
        gl.use_program(Some(p));
        let u = |n: &str| gl.get_uniform_location(p, n);
        gl.uniform_3_f32_slice(u("fogc").as_ref(), fog);
        gl.uniform_3_f32_slice(u("inkc").as_ref(), &ink);
        gl.uniform_3_f32_slice(u("landc").as_ref(), &land);
        gl.uniform_1_f32(u("aspect").as_ref(), aspect);
        gl.uniform_3_f32_slice(u("hill").as_ref(), &hx);
        gl.uniform_3_f32_slice(u("sun").as_ref(), &hy);
        gl.uniform_2_f32(u("show").as_ref(), hs[0], hs[1]);
        // (the camera's heading, as far across the picture as far-off hills move when it turns)
        let sy = 1.0 / (fov.to_radians() * 0.5).tan() * (aspect / WIDE).min(1.0);
        gl.uniform_2_f32(u("pan").as_ref(), sy * f[0].atan2(f[2]), (t % 100_000.0) as f32);
        gl.bind_vertex_array(self.vao);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}

/// Horizon's hills: their lowest and highest tops over the land's far edge (half-heights of the picture).
const HILL_LOW: f32 = 0.08;
const HILL_HIGH: f32 = 0.3;
/// Horizon's sun: its radius, and how far over the land's far edge it would like to be (half-heights).
const SUN_R: f32 = 0.11;
const SUN_UP: f32 = 0.6;

/// Horizon's layout on the picture (half-heights from its middle, across as well as up): the land's far edge as seen
/// straight ahead (its foot, at height 0) with the hills' lowest and highest tops over it; the sun (across, up,
/// radius), over the hills and wholly in the picture; and how much the hills and the sun show (each fades out as the
/// room for it closes, rather than showing cut off).
fn horizon(eye: [f32; 3], f: [f32; 3], fov: f32, aspect: f32, clip: f32) -> ([f32; 3], [f32; 3], [f32; 2]) {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let r = unit(cross(f, [0.0, 1.0, 0.0]));
    let up = cross(r, f);
    let sy = 1.0 / (fov.to_radians() * 0.5).tan() * (aspect / WIDE).min(1.0);
    // where the camera's heading meets the land's far edge, on the ground
    let level = f[0].hypot(f[2]).max(0.01);
    let (hx, hz) = (f[0] / level, f[2] / level);
    let t = ((clip - eye[2]) / hz.max(0.2)).max(1.0);
    let rel = [hx * t, -eye[1], hz * t];
    let edge = (sy * dot(rel, up) / dot(rel, f).max(0.01)).clamp(-1.5, 1.5);
    let hills = 1.0 - smooth((edge + HILL_HIGH - 0.75) / 0.25);
    let lo = edge + HILL_HIGH + SUN_R + 0.03;
    let hi = 1.0 - SUN_R - 0.05;
    let y = (edge + SUN_UP).min(hi).max(lo.min(hi));
    // (gone by the time it would touch the hills)
    let sun = smooth((hi - lo) / 0.16) * hills;
    ([edge, HILL_LOW, HILL_HIGH], [0.55 * aspect, y, SUN_R], [hills, sun])
}

#[allow(clippy::too_many_arguments)]
unsafe fn sheet_uniforms(
    gl: &glow::Context,
    p: glow::Program,
    ta: glow::Texture,
    tb: glow::Texture,
    oldest: i32,
    zbase: f32,
    mvp: &[f32; 16],
    eye: [f32; 3],
    l: &Look,
    c12: [f32; 3],
    span: ((i32, i32), (f32, f32)),
) {
    let u = |n: &str| gl.get_uniform_location(p, n);
    gl.uniform_2_i32(u("cols").as_ref(), span.0 .0, span.0 .1);
    gl.uniform_2_f32(u("fade").as_ref(), span.1 .0, span.1 .1);
    gl.active_texture(glow::TEXTURE0);
    gl.bind_texture(glow::TEXTURE_2D, Some(ta));
    gl.active_texture(glow::TEXTURE1);
    gl.bind_texture(glow::TEXTURE_2D, Some(tb));
    gl.active_texture(glow::TEXTURE0);
    gl.uniform_1_i32(u("rowA").as_ref(), 0);
    gl.uniform_1_i32(u("rowB").as_ref(), 1);
    gl.uniform_1_i32(u("oldest").as_ref(), oldest);
    gl.uniform_1_f32(u("zbase").as_ref(), zbase);
    gl.uniform_matrix_4_f32_slice(u("mvp").as_ref(), false, mvp);
    gl.uniform_3_f32(u("eye").as_ref(), eye[0], eye[1], eye[2]);
    gl.uniform_2_f32(u("c8").as_ref(), l[lk::XS], l[lk::HS]);
    gl.uniform_3_f32(u("c12").as_ref(), c12[0], c12[1], c12[2]);
    gl.uniform_4_f32(u("c13").as_ref(), l[lk::SWELL], l[lk::SWELL + 1], l[lk::SWELL + 2], l[lk::SWELL + 3]);
}

/// The fine bumps: a normal map of soft random dents, 128 x 128 and wrapping (made here).
fn make_bump(seed: &mut u64) -> Vec<u8> {
    let n = 128usize;
    let mut rnd = || {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 40) as f32 / 16777216.0
    };
    // a height field: random values blurred a few times (wrapping), then its slopes as a normal map
    let mut hgt: Vec<f32> = (0..n * n).map(|_| rnd()).collect();
    for _ in 0..3 {
        let src = hgt.clone();
        for y in 0..n {
            for x in 0..n {
                let s = |dx: usize, dy: usize| src[((y + dy) % n) * n + (x + dx) % n];
                hgt[y * n + x] = (s(0, 0) * 4.0 + s(1, 0) + s(n - 1, 0) + s(0, 1) + s(0, n - 1)) / 8.0;
            }
        }
    }
    let mut out = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let h = |dx: usize, dy: usize| hgt[((y + dy) % n) * n + (x + dx) % n];
            let dx = (h(1, 0) - h(n - 1, 0)) * 6.0;
            let dy = (h(0, 1) - h(0, n - 1)) * 6.0;
            let l = (dx * dx + dy * dy + 1.0).sqrt();
            let (nx, ny, nz) = (-dx / l, -dy / l, 1.0 / l);
            out.extend_from_slice(&[((nx * 0.5 + 0.5) * 255.0) as u8, ((ny * 0.5 + 0.5) * 255.0) as u8, ((nz * 0.5 + 0.5) * 255.0) as u8, 255]);
        }
    }
    out
}

/// A reference frame (a scratch file): its look, its full ramp, its front and oldest row.
fn load_dump(path: &str) -> Option<(Look, Vec<f32>, f64, i64)> {
    let b = std::fs::read(path).ok()?;
    if b.len() < 16 || &b[..4] != b"TRF1" {
        return None;
    }
    let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let f32_at = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let oldest = i32_at(4) as i64;
    let nl = i32_at(8) as usize;
    let front = f32_at(12) as f64;
    let mut o = 16 + 2 * DUMP_COLS * RING * 16;
    let mut l = [0f32; lk::N];
    for v in l.iter_mut().take(nl.min(lk::RAMP)) {
        *v = f32_at(o);
        o += 4;
    }
    let ramp: Vec<f32> = (0..1536).map(|i| f32_at(o + 4 * i)).collect();
    Some((l, ramp, front, oldest))
}

fn read_dump_rows(path: &str) -> Option<(Vec<[f32; 4]>, Vec<[f32; 4]>)> {
    let b = std::fs::read(path).ok()?;
    let f32_at = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let mut a = Vec::with_capacity(DUMP_COLS * RING);
    let mut bb = Vec::with_capacity(DUMP_COLS * RING);
    let mut o = 16;
    for _ in 0..DUMP_COLS * RING {
        a.push([f32_at(o), f32_at(o + 4), f32_at(o + 8), f32_at(o + 12)]);
        o += 16;
    }
    for _ in 0..DUMP_COLS * RING {
        bb.push([f32_at(o), f32_at(o + 4), f32_at(o + 8), f32_at(o + 12)]);
        o += 16;
    }
    Some((a, bb))
}

#[cfg(test)]
mod tests {
    use super::{horizon, HILL_HIGH, SUN_R};

    /// Horizon's sun is never cut: wholly in the picture and over the hills whenever it shows at all, and the layout
    /// glides as the camera tilts (no jumps, as when it was sized by how much sky the camera saw).
    #[test]
    fn horizon_sun_stays_whole() {
        for (eye_y, fov) in [(8.0f32, 50.0f32), (20.0, 55.0), (33.0, 68.0), (90.0, 137.0)] {
            type Layout = ([f32; 3], [f32; 3], [f32; 2]);
            let mut last: Option<Layout> = None;
            for step in 0..=160 {
                let tilt = (-60.0 + step as f32 * 0.5).to_radians();
                let f = [0.3 * tilt.cos(), tilt.sin(), tilt.cos()];
                let l = f.iter().map(|v| v * v).sum::<f32>().sqrt();
                let f = f.map(|v| v / l);
                let (hill, sun, show) = horizon([0.0, eye_y, -60.0], f, fov, 16.0 / 9.0, 70.0);
                if show[1] > 0.0 {
                    assert!(sun[1] + SUN_R <= 0.951, "sun off the top: {:?} at tilt {}", sun, tilt);
                }
                if show[1] > 0.99 {
                    assert!(sun[1] - SUN_R >= hill[0] + HILL_HIGH, "hills over the sun: {:?} {:?}", hill, sun);
                }
                if let Some((h0, s0, w0)) = last {
                    assert!((hill[0] - h0[0]).abs() < 0.08 && (sun[1] - s0[1]).abs() < 0.08, "a jump at tilt {}: {:?} -> {:?}", tilt, s0, sun);
                    assert!((show[0] - w0[0]).abs() < 0.2 && (show[1] - w0[1]).abs() < 0.2, "a pop at tilt {}", tilt);
                }
                last = Some((hill, sun, show));
            }
        }
    }
}
