//! 3D Spectrum Analyzer (Rose Garden, City Lights, their Points and Smooth versions) on the graphics card. The classic
//! port draws its million-vertex landscape in software (about 35 ms a frame on a fast desktop, far slower on a
//! laptop: owner, 2026-12-27), so Backline draws the same scene itself: the same spectrum (Windows Media Player's own
//! analyzer, `Wmp`), the same 1024 x 1024 height field marching forward a row a frame, the same grid (its leaning
//! triangles and all), camera and colours, as the port's wm3dspectrum/index.ts describes them. Not pixel for pixel
//! (the graphics card's own rasterizer and filtering), the same to the eye. Paused, it keeps marching, flat, a dim
//! line every 16th row, waiting for sound (`resting`; owner, 2026-12-28). And Backline's own designs on the same
//! field, in Rose Garden's colours and points (Rose Garden Orbit, Flyover, Tunnel, Bloom, Globe, Waterfall; owner,
//! 2026-12-28), the newest rows where they show best and brightest, so the music shows moving.
use crate::player::Viz;
use eframe::egui;
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// The classic list's kind these take over.
pub(crate) const KIND: &str = "wm3dspectrum";

/// The first of Backline's own (`retro::OWN`, in order): numbers after the classic eight.
pub(crate) const OWN_FROM: i32 = 8;

const N: usize = 1024;
const NV: usize = N * N;

/// Paused, every how many rows a line shows.
const LINE_EVERY: u64 = 16;

// ------------------------------------------------------------------------------------------------ the spectrum
/// Windows Media Player's spectrum analyzer (the port's audio/wmp.ts): 2048-sample windows a thirtieth of a second
/// apart, a 4-term Blackman-Harris window applied in place (so the part carried into the next window is windowed
/// again, as the DLL does), the power as bytes at 255/80 a dB, bin i + 3 at 44.1 and 48 kHz.
struct Wmp {
    rate: u32,
    hop: usize,
    /// bins skipped at the bottom (E + 1)
    skip: usize,
    hist: [Vec<f32>; 2],
    fill: usize,
    freq: [[u8; N]; 2],
    win: Vec<f32>,
    t1: Vec<i32>,
    t2: Vec<i32>,
}

impl Wmp {
    fn new(rate: u32) -> Wmp {
        let n = 2 * N;
        let step = 6.28318530717958 / (n - 1) as f64;
        let win = (0..n)
            .map(|i| {
                let x = i as f64;
                (0.35875 - (x * step).cos() * 0.48829 + (x * 2.0 * step).cos() * 0.14128 - (x * 3.0 * step).cos() * 0.01168) as f32
            })
            .collect();
        let k = (255.0 / 80.0) * 10.0 * 2f64.log10();
        let t1 = (0..2048).map(|m| (k * (1.0 + m as f64 / 2048.0).log2() + 0.5).trunc() as i32).collect();
        let t2 = (0..256).map(|e| (k * (e as f64 - 127.0) + 0.5).trunc() as i32).collect();
        let bw = rate as f32 * 0.000_488_281_25;
        let (mut e, mut x) = (1usize, 0f32);
        while x < 20.0 && e < N {
            e += 1;
            x += bw;
        }
        Wmp { rate, hop: (rate / 30).max(1) as usize, skip: e + 1, hist: [vec![0.0; n], vec![0.0; n]], fill: 0, freq: [[0; N]; 2], win, t1, t2 }
    }

    fn byte(&self, p: f32) -> u8 {
        let b = p.to_bits();
        (self.t1[((b >> 12) & 0x7ff) as usize] + self.t2[((b >> 23) & 0xff) as usize]).clamp(0, 255) as u8
    }

    /// Both channels' samples (-1..1); a snapshot each time the window is full.
    fn push(&mut self, l: &[f32], r: &[f32]) {
        let n = 2 * N;
        for i in 0..l.len().min(r.len()) {
            for (c, s) in [l[i], r[i]].into_iter().enumerate() {
                // (as 16-bit samples, the way a decoder hands them over)
                self.hist[c][self.fill] = (s * 32768.0).round().clamp(-32768.0, 32767.0);
            }
            self.fill += 1;
            if self.fill == n {
                self.snapshot();
                for c in 0..2 {
                    self.hist[c].copy_within(self.hop.., 0);
                }
                self.fill = n - self.hop.min(n);
            }
        }
    }

    fn snapshot(&mut self) {
        let n = 2 * N;
        let mut re = vec![0f32; n];
        let mut im = vec![0f32; n];
        for c in 0..2 {
            for i in 0..n {
                self.hist[c][i] *= self.win[i];
            }
            re.copy_from_slice(&self.hist[c]);
            im.iter_mut().for_each(|v| *v = 0.0);
            crate::terrain::fft(&mut re, &mut im);
            let scale = 1.0 / (n as f32 * n as f32);
            for i in 0..N {
                let k = i + self.skip;
                self.freq[c][i] = if k < N { self.byte((re[k] * re[k] + im[k] * im[k]) * scale) } else { 0 };
            }
        }
    }
}

/// The port's spectrum(): bins paired ((a + b) wrapping at 8 bits, halved), Smooth a running mean of 20.
fn row_half(freq: &[u8; N], smooth: bool) -> [u8; 512] {
    let mut out = [0u8; 512];
    for k in 0..512 {
        out[k] = (freq[2 * k].wrapping_add(freq[2 * k + 1])) >> 1;
    }
    if smooth {
        for o in 0..512 {
            let mut s = 0u32;
            for i in o as i32 - 10..o as i32 + 10 {
                s += out[i.clamp(0, 511) as usize] as u32;
            }
            out[o] = (s / 20) as u8;
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ the field
/// The height field everything draws from (each window's graphics copy it in): row r of the picture's field at
/// ((r + head) & 1023), the newest row last.
struct Field {
    rows: Vec<u8>,
    head: usize,
    /// rows added in all (a window behind by more than the field reloads it whole)
    seq: u64,
    wmp: Option<Wmp>,
    /// the rows written while paused that show as lines (a bit a row)
    rest: [u32; N / 32],
    seen_total: u64,
    heard_at: Instant,
    started: Instant,
    done: u64,
}

fn field() -> &'static Mutex<Field> {
    static F: OnceLock<Mutex<Field>> = OnceLock::new();
    F.get_or_init(|| {
        Mutex::new(Field {
            rows: vec![0; NV],
            head: 0,
            seq: 0,
            wmp: None,
            rest: [0; N / 32],
            seen_total: 0,
            heard_at: Instant::now(),
            started: Instant::now(),
            done: 0,
        })
    })
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sound since last time into the analyzer, and the rows due since then: one a frame at the classic visuals'
/// Refresh Rate (as WMP drew one a frame). Paused (nothing heard for a moment), the rows go on flat, a line every
/// `LINE_EVERY` (`resting`), till there's sound again.
fn tick(viz: &Mutex<Viz>, preset: i32) {
    let mut guard = lock(field());
    let f = &mut *guard;
    {
        let v = lock(viz);
        if v.rate > 0 && f.wmp.as_ref().is_none_or(|w| w.rate != v.rate) {
            f.wmp = Some(Wmp::new(v.rate));
        }
        let n = (v.total.saturating_sub(f.seen_total) as usize).min(v.samples.len()).min(v.first.len());
        f.seen_total = v.total;
        if n > 0 {
            let (l, r) = (&v.first[v.first.len() - n..], &v.samples[v.samples.len() - n..]);
            if let Some(w) = f.wmp.as_mut() {
                w.push(l, r);
            }
            f.heard_at = Instant::now();
        }
    }
    let fps = match crate::retro::FPS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => 30.0,
        n => n as f64,
    };
    let due = (f.started.elapsed().as_secs_f64() * fps) as u64;
    let paused = f.heard_at.elapsed().as_millis() > 300;
    let add = due.saturating_sub(f.done).min(4);
    f.done = due;
    let smooth = (4..OWN_FROM).contains(&preset);
    for _ in 0..add {
        let (l, r) = match f.wmp.as_ref() {
            Some(w) if !paused => (row_half(&w.freq[0], smooth), row_half(&w.freq[1], smooth)),
            _ => ([0; 512], [0; 512]),
        };
        f.head = (f.head + 1) & (N - 1);
        let at = (N - 1 + f.head) & (N - 1);
        let row = &mut f.rows[at * N..at * N + N];
        row.fill(0);
        row[4..508].copy_from_slice(&l[4..508]);
        row[516..1020].copy_from_slice(&r[4..508]);
        resting(&mut f.rest, at, paused && (at as u64).is_multiple_of(LINE_EVERY));
        f.seq += 1;
    }
}

/// Whether row `at` shows as a paused line (flat, dim), in the bits the shaders read.
fn resting(rest: &mut [u32; N / 32], at: usize, line: bool) {
    let bit = 1u32 << (at & 31);
    if line {
        rest[at >> 5] |= bit;
    } else {
        rest[at >> 5] &= !bit;
    }
}

// ------------------------------------------------------------------------------------------------ the camera
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// Direct3D's view * projection (row vectors, rows of 4) for a w / h picture: D3DXMatrixLookAtLH from
/// (-cos 1.85 * 530, 250, sin 1.85 * 530) to the middle, y up, and D3DXMatrixPerspectiveFovLH(pi / 4, w / h, 0.1, 5000).
fn wvp(aspect: f32) -> [f32; 16] {
    look(aspect, [-(1.85f32).cos() * 530.0, 250.0, (1.85f32).sin() * 530.0], [0.0; 3])
}

/// The same from `eye` to `at` (y up).
fn look(aspect: f32, eye: [f32; 3], at: [f32; 3]) -> [f32; 16] {
    let z = unit(sub(at, eye));
    let x = unit(cross([0.0, 1.0, 0.0], z));
    let y = cross(z, x);
    let view = [x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0];
    let (zn, zf) = (0.1f32, 5000.0f32);
    let ys = 1.0 / (std::f32::consts::FRAC_PI_4 / 2.0).tan();
    let q = zf / (zf - zn);
    let proj = [ys / aspect, 0.0, 0.0, 0.0, 0.0, ys, 0.0, 0.0, 0.0, 0.0, q, 1.0, 0.0, 0.0, -q * zn, 0.0];
    let mut m = [0f32; 16];
    for r in 0..4 {
        for c in 0..4 {
            m[r * 4 + c] = (0..4).map(|k| view[r * 4 + k] * proj[k * 4 + c]).sum();
        }
    }
    m
}

/// Backline's own design `k` (`retro::OWN`'s order) at `t` seconds: where the camera is, where it looks, and how far
/// the shape has turned (radians).
fn own_view(k: i32, t: f64) -> ([f32; 3], [f32; 3], f32) {
    let s = |w: f64| (w * t).sin() as f32;
    let c = |w: f64| (w * t).cos() as f32;
    let turn = |w: f64| (w * t % std::f64::consts::TAU) as f32;
    match k {
        // Orbit: swinging round the classic field's front (where the newest rows are), rising and falling
        0 => {
            let a = 1.85 + 0.7 * (0.05 * t).sin();
            ([-(a.cos() as f32) * 470.0, 200.0 + 60.0 * s(0.045), a.sin() as f32 * 470.0], [0.0; 3], 0.0)
        }
        // Flyover: low over the newest ridges, looking out along them as they go, drifting side to side
        1 => {
            let x = 70.0 * s(0.05);
            ([x, 95.0, 430.0], [x * 0.5, 25.0, 0.0], 0.0)
        }
        // Tunnel: inside, looking down it, the tube turning slowly
        2 => ([0.0, 0.0, 40.0], [0.0, 0.0, -200.0], turn(0.07)),
        // Bloom: above the rings, going round
        3 => ([c(0.035) * 430.0, 330.0, s(0.035) * 430.0], [0.0, 25.0, 0.0], 0.0),
        // Globe: in front, a little above and below in turn
        4 => ([0.0, 120.0 * s(0.03), 480.0], [0.0; 3], 0.0),
        // Waterfall: before the wall and below it, to one side and the other
        _ => ([220.0 * s(0.04), -90.0, 400.0], [0.0, -20.0, 0.0], 0.0),
    }
}

// ------------------------------------------------------------------------------------------------ the drawing
/// The grid's vertex shader: vertex (i, j) at (0.5 i - 256, 100 x height, 256 - 0.5 j), the height read from the
/// field bilinearly (wrapping) at u = 1 - x / 512.5, v = 0.5 + z / 512.5, coloured by height (the effect's
/// ColorGridRoseGardenTech / ColorGridCityLights); Direct3D's clip depth (0..w) made OpenGL's.
const VS: &str = r#"
uniform sampler2D field;
uniform mat4 m;
uniform float head;
uniform int city;
uniform int strip;
uniform int rest[32];
out vec3 col;
void main(){
    // (the strip's vertices k, k + 1023, k + 1, k + 1024, ... make the effect's triangles: see Spec3d::paint)
    int n = strip == 1 ? (gl_VertexID >> 1) + (gl_VertexID & 1) * 1023 : gl_VertexID;
    int i = n % 1024;
    int j = n / 1024;
    float x = 0.5 * float(i) - 256.0;
    float z = 256.0 - 0.5 * float(j);
    float v = 0.5 + z / 512.5 + head;
    float h = texture(field, vec2(1.0 - x / 512.5, v)).r * (255.0 / 128.0);
    int row = int(floor(v * 1024.0)) & 1023;
    if (((rest[row >> 5] >> (row & 31)) & 1) == 1) {
        // (paused: a flat dim line)
        h = 0.0;
        col = city == 1 ? vec3(0.0, 0.0, 0.42) : vec3(0.0, 0.2, 0.0);
    } else if (city == 1) {
        float a = abs(h);
        col = a <= 0.001 ? vec3(0.0) : a <= 0.2 ? vec3(0.0, 0.0, 1.0) : a <= 0.5 ? vec3(0.0, 1.0, 0.0)
            : a <= 1.0 ? vec3(1.0, 0.0, 0.0) : vec3(1.0, 1.0, 0.0);
    } else {
        col = h < 0.001 ? vec3(0.0) : h < 0.501 ? vec3(0.0, h, 0.0) : h < 0.751 ? vec3(1.0, h, 0.0) : vec3(h, 0.5 - h, 0.0);
    }
    vec4 c = m * vec4(x, 100.0 * h, z, 1.0);
    gl_Position = vec4(c.x, c.y, 2.0 * c.z - c.w, c.w);
    gl_PointSize = 1.0;
}
"#;

/// Backline's own designs (`OWN_FROM` on), points in Rose Garden's colours: vertex n is the field's column n % 1024
/// (the left channel's lows to highs, then the right's) at row age n / 1024 (0 the newest), laid out by `mode`. The
/// newest rows brightest, the oldest dimmer, so what's playing now shows (owner, 2026-12-28: "hard to get an idea if
/// the music's moving"). Points with nothing to show are left out (so the far side shows through), but Orbit is the
/// classic field's own, black ground and all. Paused lines (`rest`) flat and dim.
const VS_OWN: &str = r#"
uniform sampler2D field;
uniform mat4 m;
uniform float head;
uniform int headi;
uniform int mode;
uniform float turn;
uniform int rest[32];
out vec3 col;
const float PI = 3.14159265;
vec3 rose(float h) {
    return h < 0.001 ? vec3(0.0) : h < 0.501 ? vec3(0.0, h, 0.0) : h < 0.751 ? vec3(1.0, h, 0.0) : vec3(h, 0.5 - h, 0.0);
}
// the level at f (0 the lows, 1 the highs) on one side of the row: the lows spread out (log spaced, as the ear hears
// them), smoothed over `taps` columns round it and `rows` rows back (one frame's bins alone jump about)
float level(int row, float side, float f, int taps, int rows) {
    float c = 4.0 + (pow(126.0, f) - 1.0) * 4.0;
    float wid = max(0.057 * pow(126.0, f), 1.0);
    int off = side < 0.0 ? 0 : 512;
    float s = 0.0;
    for (int k = 0; k < taps; k++) {
        int ci = off + int(clamp(c - wid + 2.0 * wid * (float(k) + 0.5) / float(taps), 4.0, 507.0));
        for (int q = 0; q < rows; q++) {
            s += texelFetch(field, ivec2(ci, (row - q) & 1023), 0).r;
        }
    }
    return s / float(taps * rows) * (255.0 / 128.0);
}
void main(){
    int i = gl_VertexID & 1023;
    int j = gl_VertexID >> 10;
    float age = float(j) / 1024.0;
    int row = (headi + 1023 - j) & 1023;
    float h = texelFetch(field, ivec2(i, row), 0).r * (255.0 / 128.0);
    // (rings and walls: the lows in the middle, the left channel one way and the right the other, the highs at the ends)
    float side = i < 512 ? -1.0 : 1.0;
    float f = float(i & 511) / 512.0;
    bool own = mode >= 1;
    if (!own) {
        // (Orbit: the classic field as VS reads it)
        float v = 0.5 + (256.0 - 0.5 * float(j)) / 512.5 + head;
        h = texture(field, vec2(1.0 - (0.5 * float(i) - 256.0) / 512.5, v)).r * (255.0 / 128.0);
        row = int(floor(v * 1024.0)) & 1023;
    }
    bool resting = ((rest[row >> 5] >> (row & 31)) & 1) == 1;
    if (mode == 1 && (row & 7) != 0 && !resting) {
        // (Flyover: only its ridges)
        col = vec3(0.0);
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        gl_PointSize = 1.0;
        return;
    }
    if (resting) {
        h = 0.0;
    } else if (mode == 1) {
        h = 1.25 * level(row, side, f, 8, 4);
    } else if (mode == 2 || mode == 4) {
        h = 1.15 * level(row, side, f, 4, 1);
    }
    vec3 p;
    float fade = 1.0;
    if (mode == 1) {
        // Flyover: every 8th row a ridge (the lows in the middle, the highs out to the sides), the newest under you,
        // going away
        p = vec3(side * 256.0 * f, 100.0 * h, 256.0 - 0.5 * float(j));
        fade = 1.6;
    } else if (mode == 2) {
        // Tunnel: down the tube, the newest ring before you (lows at the bottom, highs at the top, the peaks reaching
        // out), the older ones going away into the middle
        float a = -PI / 2.0 + side * PI * f + turn;
        float r = 55.0 + 60.0 * h;
        p = vec3(r * cos(a), r * sin(a), -210.0 - 1.2 * float(j));
        fade = 1.0 - smoothstep(0.75, 1.0, age);
    } else if (mode == 3) {
        // Bloom: the newest in the middle, in rings going out
        float a = side * PI * f + turn;
        float r = 10.0 + float(j) * 0.26;
        p = vec3(r * cos(a), 70.0 * h, r * sin(a));
        fade = 1.0 - smoothstep(0.82, 1.0, age);
    } else if (mode == 4) {
        // Globe: each row a ring round it (lows at the bottom, highs at the top, the peaks reaching out), the newest
        // facing you, the older ones turning away round the up-down line
        float a = -PI / 2.0 + side * PI * f;
        float turned = PI * 1.6 * age;
        float r = 150.0 + 75.0 * h;
        p = r * vec3(cos(turned) * cos(a), sin(a), sin(turned) * cos(a));
        fade = 1.0 - smoothstep(0.5, 0.6, age);
    } else if (mode == 5) {
        // Waterfall: a wall before you, the newest at the top falling, the peaks reaching out
        p = vec3(side * 256.0 * f, 205.0 - float(j) * 0.4, 70.0 * h);
        fade = 1.0 - smoothstep(0.8, 1.0, age);
    } else {
        p = vec3(0.5 * float(i) - 256.0, 100.0 * h, 256.0 - 0.5 * float(j));
    }
    // (the newest rows lit up, the oldest dimmer)
    float now = 1.0 - smoothstep(0.0, 0.015, age);
    fade *= 1.0 - 0.4 * smoothstep(0.05, 0.7, age);
    col = (resting ? vec3(0.0, 0.2, 0.0) : rose(h) * (1.0 + 0.9 * now)) * fade;
    vec4 c = m * vec4(p, 1.0);
    gl_Position = own && max(col.r, col.g) < 0.004 ? vec4(2.0, 2.0, 2.0, 1.0) : vec4(c.x, c.y, 2.0 * c.z - c.w, c.w);
    gl_PointSize = 1.0;
}
"#;

const FS: &str = r#"
in vec3 col;
void main(){ o = vec4(clamp(col, 0.0, 1.0), 1.0); }
"#;

const QUAD_VS: &str = r#"
out vec2 v;
void main(){ vec2 a = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2)); v = a; gl_Position = vec4(a * 2. - 1., 0., 1.); }
"#;

const COPY_FS: &str = r#"
in vec2 v;
uniform sampler2D src;
void main(){ o = vec4(texture(src, v).rgb, 1.); }
"#;

/// One spot's picture (its colour and depth), sized to it.
struct Target {
    w: i32,
    h: i32,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    depth: glow::Renderbuffer,
}

/// The scene in one window's graphics (each window has its own: the pop-out draws on a thread of its own).
#[derive(Default)]
pub(crate) struct Spec3d {
    failed: bool,
    prog: Option<glow::Program>,
    own: Option<glow::Program>,
    copy: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    field: Option<glow::Texture>,
    /// the field's rows this copy has (`Field::seq`)
    seq: u64,
    targets: std::collections::HashMap<u8, Target>,
    /// (test switch BACKLINE_RETRO_STATS: frames and their time, waited for, every 5 s in the log)
    stats: Option<(Instant, u32, f64)>,
}

impl Spec3d {
    unsafe fn init(&mut self, gl: &glow::Context) -> bool {
        if self.failed {
            return false;
        }
        if self.vao.is_some() {
            return true;
        }
        let head = egui_glow::ShaderVersion::get(gl).version_declaration().to_string();
        self.prog = crate::terrain::program(gl, &head, VS, FS);
        self.own = crate::terrain::program(gl, &head, VS_OWN, FS);
        self.copy = crate::terrain::program(gl, &head, QUAD_VS, COPY_FS);
        if self.prog.is_none() || self.own.is_none() || self.copy.is_none() {
            self.failed = true;
            return false;
        }
        // (no buffers: every vertex is worked out from its number)
        self.vao = Some(gl.create_vertex_array().unwrap());
        let t = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, N as i32, N as i32, 0, glow::RED, glow::UNSIGNED_BYTE, None);
        for (k, v) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::REPEAT),
            (glow::TEXTURE_WRAP_T, glow::REPEAT),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
        }
        gl.bind_texture(glow::TEXTURE_2D, None);
        self.field = Some(t);
        self.seq = u64::MAX;
        true
    }

    /// The field's new rows into this window's copy (all of it when far behind); where its newest row is, and which
    /// rows are paused lines.
    unsafe fn sync(&mut self, gl: &glow::Context) -> (usize, [i32; N / 32]) {
        let f = lock(field());
        gl.bind_texture(glow::TEXTURE_2D, self.field);
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        let behind = f.seq.wrapping_sub(self.seq);
        if self.seq == u64::MAX || behind >= N as u64 {
            gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, N as i32, N as i32, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(&f.rows));
        } else {
            for k in 0..behind as usize {
                // the rows written, newest last: the newest is at (1023 + head), the one before it a row up
                let r = (N - 1 + f.head + N - (behind as usize - 1 - k)) & (N - 1);
                let row = &f.rows[r * N..r * N + N];
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, r as i32, N as i32, 1, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(row));
            }
        }
        self.seq = f.seq;
        (f.head, f.rest.map(|b| b as i32))
    }

    /// The scene for `preset` (0..7 the classic ones, `OWN_FROM` on Backline's own) into the spot `info` gives; false
    /// when the graphics can't.
    pub(crate) unsafe fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, slot: u8, preset: i32) -> bool {
        if !self.init(gl) {
            return false;
        }
        let vp = info.viewport_in_pixels();
        let (w, h) = (vp.width_px.max(16), vp.height_px.max(16));
        if self.targets.get(&slot).is_none_or(|t| t.w != w || t.h != h) {
            if let Some(old) = self.targets.remove(&slot) {
                gl.delete_framebuffer(old.fbo);
                gl.delete_texture(old.tex);
                gl.delete_renderbuffer(old.depth);
            }
            let tex = crate::terrain::tex(gl, w, h, glow::RGBA8, false);
            let depth = gl.create_renderbuffer().unwrap();
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);
            let fbo = crate::terrain::fbo(gl, tex, Some(depth));
            self.targets.insert(slot, Target { w, h, fbo, tex, depth });
        }
        let t0 = Instant::now();
        let (headi, rest) = self.sync(gl);
        let head = headi as f32 / N as f32;
        let t = &self.targets[&slot];
        // the scene: black, depth LESSEQUAL and written, back faces (Direct3D's counter-clockwise on its screen, so
        // clockwise on OpenGL's) left out
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.fbo));
        gl.viewport(0, 0, t.w, t.h);
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear_depth_f32(1.0);
        gl.depth_mask(true);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        let own = preset >= OWN_FROM;
        let points = own || preset & 2 != 0;
        if !points {
            // (the strip turns each triangle the other way round: see below)
            gl.enable(glow::CULL_FACE);
            gl.front_face(glow::CW);
            gl.cull_face(glow::BACK);
        }
        let prog = if own { self.own.unwrap() } else { self.prog.unwrap() };
        gl.use_program(Some(prog));
        let u = |n: &str| gl.get_uniform_location(prog, n);
        let aspect = t.w as f32 / t.h as f32;
        if own {
            static T0: OnceLock<Instant> = OnceLock::new();
            let (eye, at, turn) = own_view(preset - OWN_FROM, T0.get_or_init(Instant::now).elapsed().as_secs_f64());
            gl.uniform_matrix_4_f32_slice(u("m").as_ref(), false, &look(aspect, eye, at));
            gl.uniform_1_i32(u("headi").as_ref(), headi as i32);
            gl.uniform_1_i32(u("mode").as_ref(), preset - OWN_FROM);
            gl.uniform_1_f32(u("turn").as_ref(), turn);
        } else {
            gl.uniform_matrix_4_f32_slice(u("m").as_ref(), false, &wvp(aspect));
            gl.uniform_1_i32(u("city").as_ref(), preset & 1);
            gl.uniform_1_i32(u("strip").as_ref(), !points as i32);
        }
        gl.uniform_1_f32(u("head").as_ref(), head);
        gl.uniform_1_i32_slice(u("rest[0]").as_ref(), &rest);
        gl.uniform_1_i32(u("field").as_ref(), 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, self.field);
        gl.bind_vertex_array(self.vao);
        if points {
            gl.draw_arrays(glow::POINTS, 0, NV as i32);
        } else {
            // the effect's index buffer has, for each b below 1023 x 1023, the triangles (b, b + 1, b + 1023) and
            // (b + 1023, b + 1, b + 1024): rows of 1024 stepped 1023 at a time, so each row's triangles lean and the
            // last of a row reaches back across the grid. One strip b, b + 1023, b + 1, b + 1024, ... is the same
            // triangles in the same order (each wound the other way), with no buffer at all.
            let b = (N - 1) * (N - 1);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, (2 * b + 2) as i32);
        }
        gl.disable(glow::CULL_FACE);
        gl.disable(glow::DEPTH_TEST);
        // (test switch BACKLINE_SPEC_SHOT=<file.png>: the scene as drawn, once, BACKLINE_SHOT_AT seconds in; read from
        // its own picture, so it works while the screen is locked, as BACKLINE_SHOT doesn't)
        static SHOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        static SHOT_T0: OnceLock<Instant> = OnceLock::new();
        if let Some(path) = std::env::var_os("BACKLINE_SPEC_SHOT") {
            let at: f64 = std::env::var("BACKLINE_SHOT_AT").ok().and_then(|s| s.parse().ok()).unwrap_or(8.0);
            if SHOT_T0.get_or_init(Instant::now).elapsed().as_secs_f64() > at && !SHOT.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let mut px = vec![0u8; (t.w * t.h * 4) as usize];
                gl.read_pixels(0, 0, t.w, t.h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(&mut px));
                if let Some(img) = image::RgbaImage::from_raw(t.w as u32, t.h as u32, px) {
                    let _ = image::imageops::flip_vertical(&img).save(path);
                }
            }
        }
        if std::env::var_os("BACKLINE_RETRO_STATS").is_some() {
            gl.finish();
            let st = self.stats.get_or_insert((Instant::now(), 0, 0.0));
            st.1 += 1;
            st.2 += t0.elapsed().as_secs_f64() * 1000.0;
            if st.0.elapsed().as_secs() >= 5 {
                let s = st.0.elapsed().as_secs_f64();
                let rows = lock(field()).seq;
                crate::api::log(&format!("3D spectrum stats: {}x{}: {:.1} frames/s, {:.2} ms each, {} rows", w, h, st.1 as f64 / s, st.2 / st.1 as f64, rows));
                *st = (Instant::now(), 0, 0.0);
            }
        }
        // onto the screen inside egui's clip
        let cpy = self.copy.unwrap();
        gl.use_program(Some(cpy));
        gl.uniform_1_i32(gl.get_uniform_location(cpy, "src").as_ref(), 0);
        gl.bind_texture(glow::TEXTURE_2D, Some(t.tex));
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
        let clip = info.clip_rect_in_pixels();
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(clip.left_px, clip.from_bottom_px, clip.width_px, clip.height_px);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.enable(glow::BLEND);
        true
    }
}

/// Whether classic preset `entry` is one drawn here, and as which (the classic eight, then Backline's own).
pub(crate) fn takes(entry: usize) -> Option<i32> {
    let e = crate::retro::list().get(entry)?;
    if e.kind == crate::retro::OWN_KIND {
        return Some(OWN_FROM + e.preset);
    }
    // (test switch BACKLINE_SPEC_CLASSIC: the classic engine's, to set beside this)
    if std::env::var_os("BACKLINE_SPEC_CLASSIC").is_some() {
        return None;
    }
    (e.kind == KIND).then_some(e.preset)
}

/// Preset `preset` (the classic eight, or Backline's own) into `rect`: the sound since last time taken in, then drawn by this
/// window's graphics. False when they can't (the classic engine draws it then).
pub(crate) fn paint(p: &egui::Painter, rect: egui::Rect, slot: u8, preset: i32, viz: &Mutex<Viz>, state: &Arc<Mutex<super::visuals::Gl>>) -> bool {
    if state.lock().is_ok_and(|g| g.spec_failed) {
        return false;
    }
    tick(viz, preset);
    let state = state.clone();
    let cb = egui_glow::CallbackFn::new(move |info, painter| {
        if let Ok(mut g) = state.lock() {
            let ok = unsafe { g.spec.get_or_insert_with(Default::default).paint(painter.gl(), &info, slot, preset) };
            if !ok {
                g.spec_failed = true;
            }
        }
    });
    p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paused lines are marked and unmarked row by row, each in its own bit.
    #[test]
    fn paused_lines_mark_their_rows() {
        let mut rest = [0u32; N / 32];
        for at in [0, 31, 32, 500, 1023] {
            resting(&mut rest, at, true);
            assert_eq!(rest[at >> 5] >> (at & 31) & 1, 1);
        }
        assert_eq!(rest.iter().map(|b| b.count_ones()).sum::<u32>(), 5);
        resting(&mut rest, 31, false);
        resting(&mut rest, 1023, false);
        assert_eq!((rest[0], rest[31]), (1, 0));
        assert_eq!(rest.iter().map(|b| b.count_ones()).sum::<u32>(), 3);
    }

    /// A full-scale tone lands loud in its own bin (and the bins beside it), the rest quiet.
    #[test]
    fn a_tone_shows_in_its_bin() {
        let mut w = Wmp::new(44100);
        // 1 kHz: FFT bin 1000 / 21.53 = 46.4, shown at 46 - 3
        let tone: Vec<f32> = (0..8192).map(|i| (i as f32 * 1000.0 * std::f32::consts::TAU / 44100.0).sin() * 0.9).collect();
        w.push(&tone, &tone);
        let peak = (0..N).max_by_key(|&i| w.freq[0][i]).unwrap();
        assert!((42..=45).contains(&peak), "peak at {}", peak);
        assert!(w.freq[0][peak] > 200, "peak {}", w.freq[0][peak]);
        assert!(w.freq[0][400] < 60, "far bin {}", w.freq[0][400]);
    }

    /// The strip (as the vertex shader numbers it, and OpenGL turns every other triangle) is the effect's index
    /// buffer, triangle for triangle, each wound the other way round.
    #[test]
    fn the_strip_is_the_effects_triangles() {
        let v = |id: usize| (id >> 1) + (id & 1) * 1023;
        let b = (N - 1) * (N - 1);
        for t in 0..2 * b {
            // OpenGL's strip: triangle t is (t, t + 1, t + 2), the odd ones as (t + 1, t, t + 2)
            let s = if t % 2 == 0 { [v(t), v(t + 1), v(t + 2)] } else { [v(t + 1), v(t), v(t + 2)] };
            let k = t / 2;
            let e = if t % 2 == 0 { [k, k + 1, k + 1023] } else { [k + 1023, k + 1, k + 1024] };
            // the same three corners, the other way round: (a, b, c) against (a, c, b) turned
            let back = [e[0], e[2], e[1]];
            let turned = (0..3).any(|r| (0..3).all(|q| s[q] == back[(q + r) % 3]));
            assert!(turned, "triangle {}: {:?} against {:?}", t, s, e);
        }
        assert!(v(2 * b + 1) < NV);
    }

    /// The camera looks at the middle: it lands in the picture's centre.
    #[test]
    fn the_middle_is_in_view() {
        let m = wvp(16.0 / 9.0);
        let c: Vec<f32> = (0..4).map(|k| m[12 + k]).collect();
        let (x, y, w) = (c[0] / c[3], c[1] / c[3], c[3]);
        assert!(w > 0.0 && x.abs() < 1e-3 && y.abs() < 1e-3, "{:?}", c);
    }
}
