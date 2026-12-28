//! The classic Windows Media Player visualizers, as Ryan Circelli's wmp-legacy-visualizers (MIT) ports them. Their
//! engine runs in retro.dll (the repo's retro/ folder: V8 and the bundled script), which is downloaded from
//! Backline's site the first time one is picked, as the stem tool's runtime is. A thread of its own feeds it the
//! player's samples and draws at the chosen frame rate; the visuals' slots show its newest frame. Windows only for now.

use crate::player::Viz;
use eframe::egui::{self, Color32, Pos2, Rect};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The library this build wants (its retro_version): a new one is a new file on the site and on disk.
const VERSION: u32 = 1;

/// A preset: its family's key (the engine's name for it), its number in the family, the family and its own name.
pub(crate) struct Entry {
    pub kind: &'static str,
    pub preset: i32,
    pub group: &'static str,
    pub name: &'static str,
}

/// Backline's own designs on the 3D Spectrum Analyzer's field (owner, 2026-12-28: "I love rose garden and would like
/// other variations"): drawn by ui/spec3d.rs alone, never by the classic engine; their family and names.
pub(crate) const OWN_KIND: &str = "rosegarden";
const OWN_FAMILY: &str = "Rose Garden";
pub(crate) const OWN: [&str; 6] = ["Orbit", "Flyover", "Tunnel", "Bloom", "Globe", "Waterfall"];

/// Every preset (the library's own list, made with it: retro/presets.txt, and Backline's own `OWN`), the families A to
/// Z, each one's presets in WMP's order. Picture Viz (I, II and 3D: slideshows of the cover) left out (owner,
/// 2026-12-28). None off Windows.
pub(crate) fn list() -> &'static [Entry] {
    static L: OnceLock<Vec<Entry>> = OnceLock::new();
    L.get_or_init(|| {
        if !cfg!(windows) {
            return Vec::new();
        }
        let mut l: Vec<Entry> = include_str!("../../../retro/presets.txt")
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some(Entry { kind: f.next()?, preset: f.next()?.parse().ok()?, group: f.next()?, name: f.next()? })
            })
            .filter(|e| !e.kind.starts_with("pictureviz"))
            .collect();
        l.extend(OWN.iter().enumerate().map(|(k, name)| Entry { kind: OWN_KIND, preset: k as i32, group: OWN_FAMILY, name }));
        l.sort_by_key(|e| e.group.to_lowercase());
        l
    })
}

/// The families, in order.
pub(crate) fn families() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for e in list() {
        if v.last() != Some(&e.group) {
            v.push(e.group);
        }
    }
    v
}

/// Frames drawn a second: 0 is WMP's own pace (up to 30, slower when a frame takes long).
pub(crate) static FPS: AtomicU8 = AtomicU8::new(60);
pub(crate) const RATES: [(u8, &str); 7] =
    [(0, "As WMP (up to 30)"), (30, "30 fps"), (45, "45 fps"), (60, "60 fps"), (75, "75 fps"), (90, "90 fps"), (120, "120 fps")];

#[derive(Default)]
struct Frame {
    size: [usize; 2],
    px: Vec<Color32>,
    seq: u64,
    smooth: bool,
}

#[derive(Default)]
struct Shared {
    /// the preset asked for, the view's size in pixels, and when it was last asked for (no one looking: no frames)
    want: Mutex<Option<(usize, [u32; 2], Instant)>>,
    frame: Mutex<Frame>,
    /// what to say over the picture ("DOWNLOADING VISUALS 40%"); empty while it draws
    status: Mutex<String>,
    running: AtomicBool,
    failed_at: Mutex<Option<Instant>>,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(Shared::default)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What's said over the picture while it can't draw yet ("DOWNLOADING VISUALS 40%"); empty once it does.
pub(crate) fn status() -> String {
    lock(&shared().status).clone()
}


/// The visuals thread, started the first time one of these is shown (and again a while after it gave up).
pub(crate) fn start(viz: &Arc<Mutex<Viz>>) {
    let sh = shared();
    if !cfg!(windows) || sh.running.load(Ordering::Relaxed) || lock(&sh.failed_at).is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
        return;
    }
    sh.running.store(true, Ordering::Relaxed);
    let viz = viz.clone();
    let ok = std::thread::Builder::new().name("retro visuals".into()).spawn(move || {
        #[cfg(windows)]
        win::run(sh, &viz);
        let _ = viz;
        *lock(&sh.failed_at) = Some(Instant::now());
        sh.running.store(false, Ordering::Relaxed);
    });
    if ok.is_err() {
        sh.running.store(false, Ordering::Relaxed);
    }
}

/// Preset `entry` in `r`: the newest frame, stretched as WMP stretched it (sharp or smooth, by the preset).
pub(crate) fn paint(p: &egui::Painter, r: Rect, entry: usize) {
    let sh = shared();
    let ppp = p.ctx().pixels_per_point();
    let mut size = [(r.width() * ppp).round().max(16.0) as u32, (r.height() * ppp).round().max(16.0) as u32];
    {
        // (shown in two places at once, the pop-out and the deck say: drawn for the bigger, not resized to and fro)
        let mut w = lock(&sh.want);
        if let Some((e, s, at)) = *w {
            if e == entry && at.elapsed() < Duration::from_millis(100) && s[0] * s[1] > size[0] * size[1] {
                size = s;
            }
        }
        *w = Some((entry, size, Instant::now()));
    }
    p.rect_filled(r, 0.0, Color32::BLACK);
    // each window its own texture (the pop-out window draws on a thread of its own)
    thread_local! {
        static TEX: std::cell::RefCell<Option<(egui::TextureHandle, u64)>> = const { std::cell::RefCell::new(None) };
    }
    let id = TEX.with(|t| {
        let mut t = t.borrow_mut();
        let f = lock(&sh.frame);
        if f.seq == 0 {
            return None;
        }
        let opts = if f.smooth { egui::TextureOptions::LINEAR } else { egui::TextureOptions::NEAREST };
        match t.as_mut() {
            Some((tex, seq)) if *seq == f.seq => Some(tex.id()),
            _ => {
                let img = egui::ColorImage { size: f.size, pixels: f.px.clone() };
                let seq = f.seq;
                drop(f);
                match t.as_mut() {
                    Some((tex, s)) => {
                        tex.set(img, opts);
                        *s = seq;
                    }
                    None => *t = Some((p.ctx().load_texture("retro visuals", img, opts), seq)),
                }
                t.as_ref().map(|(tex, _)| tex.id())
            }
        }
    });
    if let Some(id) = id {
        p.image(id, r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }
    let status = lock(&sh.status).clone();
    if !status.is_empty() {
        crate::ptext(p, r.center(), egui::Align::Center, &status, 1.4, Color32::from_white_alpha(200));
    }
}

/// WMP's pacing (the same in every version, as Ryan's player has it): 30 ms between frames until 8 frame times are
/// known, then clamp(max(avg / 0.6, 33.3) - avg, 10, 500) ms after each frame, avg the last 8 frames' time.
fn wmp_delay(hist: &mut Vec<f64>, ms: f64) -> f64 {
    let had = hist.len();
    hist.push(ms);
    if hist.len() > 8 {
        hist.remove(0);
    }
    if had < 8 {
        return 30.0;
    }
    let avg = hist.iter().sum::<f64>() / 8.0;
    ((avg / 0.6).max(100.0 / 3.0) - avg).clamp(10.0, 500.0).trunc()
}

// ------------------------------------------------------------------------------------------ paused, still going
/// The last seconds heard, played again to the visuals alone (never out loud) while the music is paused, over and over,
/// so they keep going (owner, 2026-12-28): both channels interleaved, the newest last.
#[derive(Default)]
pub(crate) struct Replay {
    ring: std::collections::VecDeque<f32>,
    /// what's played again (the ring as the music stopped) and where it's at
    held: Vec<f32>,
    at: usize,
    /// sample frames owed since the last were handed over, and when that was
    owed: f64,
    fed: Option<Instant>,
}

impl Replay {
    /// How much is kept.
    const SECS: usize = 12;

    /// Samples heard at `rate` (both channels, interleaved): kept, and any playing again stops.
    pub(crate) fn heard(&mut self, rate: u32, pcm: &[f32]) {
        self.ring.extend(pcm.iter().copied());
        let over = self.ring.len().saturating_sub(rate as usize * 2 * Self::SECS) & !1;
        self.ring.drain(..over);
        self.held.clear();
        self.fed = None;
    }

    /// Nothing heard: the next of what's played again into `out` (as much as the time since last asked, a tenth of a
    /// second at most); false when there's too little to play (under two seconds heard).
    pub(crate) fn more(&mut self, rate: u32, out: &mut Vec<f32>) -> bool {
        out.clear();
        if self.held.is_empty() {
            if rate == 0 || self.ring.len() < rate as usize * 2 * 2 {
                return false;
            }
            self.held = self.ring.iter().copied().collect();
            self.held.truncate(self.held.len() & !1);
            (self.at, self.owed) = (0, 0.0);
        }
        let now = Instant::now();
        let dt = self.fed.map_or(0.0, |t| now.duration_since(t).as_secs_f64()).min(0.1);
        self.fed = Some(now);
        self.owed += dt * rate as f64;
        let n = self.owed as usize;
        self.owed -= n as f64;
        out.reserve(n * 2);
        for _ in 0..n {
            out.extend_from_slice(&self.held[self.at..self.at + 2]);
            self.at = (self.at + 2) % self.held.len();
        }
        true
    }
}

// ------------------------------------------------------------------------------------------ the browser's pictures
/// The visualizer browser's pictures: a still of each preset, kept as small JPEGs in tools/retro-thumbs-<VERSION>/.
/// They come ready-made from Backline's site (`THUMB_SET`, made once to a real song: retro/README.md), in over any
/// made here before. Only when that can't be had are they made on this computer while the browser is open (an engine
/// of their own, on a thread of their own, playing a made-up band so none comes out black), the family looked at first.
pub(crate) const THUMB: [u32; 2] = [240, 135];

/// Which ready-made set the site has (tools/retro-<VERSION>/thumbs-<THUMB_SET>.zip): a new set, a new number, and
/// every computer takes it once more.
const THUMB_SET: u32 = 2;

#[derive(Default)]
struct Thumbs {
    /// the family the browser shows (made first), and when it last asked: closed a few seconds, the thread stops
    want: Mutex<Option<(String, Instant)>>,
    running: AtomicBool,
    /// when the thread last stopped short (the library not downloaded yet, the browser closed): a while before again
    stopped_at: Mutex<Option<Instant>>,
    /// counts up as each is made, so the browser looks again
    made: AtomicU64,
    /// how many are there now, of how many
    have: AtomicUsize,
    total: AtomicUsize,
    /// every one made (or passed over)
    done: AtomicBool,
    /// the ready-made set asked for from the site (once a run)
    fetched: AtomicBool,
    /// counts up when the ready-made set came in, so the browser loads every picture again
    swapped: AtomicU64,
}

fn thumbs() -> &'static Thumbs {
    static T: OnceLock<Thumbs> = OnceLock::new();
    T.get_or_init(Thumbs::default)
}

fn thumb_dir() -> std::path::PathBuf {
    crate::api::config_dir().join("tools").join(format!("retro-thumbs-{}", VERSION))
}

fn thumb_key(e: &Entry) -> String {
    format!("{}-{}", e.kind, e.preset)
}

/// Preset `k`'s picture (made or not yet).
pub(crate) fn thumb_path(k: usize) -> Option<std::path::PathBuf> {
    list().get(k).map(|e| thumb_dir().join(format!("{}.jpg", thumb_key(e))))
}

/// Goes up each time a picture is made.
pub(crate) fn thumbs_made() -> u64 {
    thumbs().made.load(Ordering::Relaxed)
}

/// Goes up when the ready-made pictures came in (over ones made here, maybe).
pub(crate) fn thumbs_swapped() -> u64 {
    thumbs().swapped.load(Ordering::Relaxed)
}

/// While pictures are being made: how many are there, of how many.
pub(crate) fn thumbs_making() -> Option<(usize, usize)> {
    let t = thumbs();
    let total = t.total.load(Ordering::Relaxed);
    (t.running.load(Ordering::Relaxed) && total > 0).then(|| (t.have.load(Ordering::Relaxed), total))
}

/// The browser is open on `family` ("" for none in particular): its presets' pictures made first, the thread
/// started while some are missing.
pub(crate) fn want_thumbs(family: &str) {
    let t = thumbs();
    {
        let mut w = lock(&t.want);
        match w.as_mut() {
            Some((f, at)) if f == family => *at = Instant::now(),
            _ => *w = Some((family.to_string(), Instant::now())),
        }
    }
    let wait = lock(&t.stopped_at).is_some_and(|at| at.elapsed() < Duration::from_secs(5));
    if !cfg!(windows) || wait || t.done.load(Ordering::Relaxed) || t.running.swap(true, Ordering::Relaxed) {
        return;
    }
    let ok = std::thread::Builder::new().name("retro pictures".into()).spawn(|| {
        let t = thumbs();
        #[cfg(windows)]
        win::thumbs_run(t);
        if !t.done.load(Ordering::Relaxed) {
            *lock(&t.stopped_at) = Some(Instant::now());
        }
        t.running.store(false, Ordering::Relaxed);
    });
    if ok.is_err() {
        t.running.store(false, Ordering::Relaxed);
    }
}

/// A made-up band for the pictures (drums, bass, chords and a tune at 120 bpm), so every preset has music to show.
#[derive(Default)]
struct Band {
    n: u64,
    seed: u32,
}

impl Band {
    const RATE: u32 = 44100;

    fn noise(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    /// The next `out.len() / 2` samples, both channels interleaved.
    fn fill(&mut self, out: &mut [f32]) {
        use std::f32::consts::TAU;
        const ROOTS: [f32; 4] = [110.0, 146.83, 98.0, 130.81];
        const TUNE: [f32; 6] = [1.0, 1.122, 1.26, 1.498, 1.682, 2.0];
        for s in out.as_chunks_mut::<2>().0 {
            let t = self.n as f32 / Self::RATE as f32;
            self.n += 1;
            let beat = t * 2.0;
            let bt = beat.fract() * 0.5;
            let kick = (TAU * (50.0 * bt + 3.0 * (1.0 - (-bt * 30.0).exp()))).sin() * (-bt * 7.0).exp();
            let snare = if beat as u32 % 2 == 1 { self.noise() * (-bt * 16.0).exp() * 0.5 } else { 0.0 };
            let et = (t * 4.0).fract() * 0.25;
            let hat = self.noise() * (-et * 70.0).exp() * 0.25;
            let root = ROOTS[(beat as usize / 4) % 4];
            let bass = (2.0 * (t * root * 0.5).fract() - 1.0) * 0.22;
            let pad = [1.0f32, 1.26, 1.5, 1.89].iter().map(|m| (TAU * root * 2.0 * m * t).sin()).sum::<f32>() * 0.07;
            let note = TUNE[((t * 4.0) as usize * 7 + beat as usize) % TUNE.len()];
            let lead = (TAU * root * 4.0 * note * t).sin() * (-et * 6.0).exp() * 0.18;
            let mid = kick * 0.7 + snare + bass + pad;
            s[0] = (mid + hat * 0.8 + lead * 1.2).clamp(-1.0, 1.0);
            s[1] = (mid + hat * 1.2 + lead * 0.8).clamp(-1.0, 1.0);
        }
    }
}

#[cfg(windows)]
mod win {
    use super::{list, lock, wmp_delay, Shared, FPS, VERSION};
    use crate::player::Viz;
    use eframe::egui::Color32;
    use std::io::Read;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::core::{PCSTR, PCWSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type H = *mut std::ffi::c_void;

    /// retro.dll's interface (retro/src/lib.rs).
    struct Lib {
        version: unsafe extern "C" fn() -> u32,
        new: unsafe extern "C" fn() -> H,
        free: unsafe extern "C" fn(H),
        open: unsafe extern "C" fn(H, *const u8, usize, i32, i32, i32) -> i32,
        preset: unsafe extern "C" fn(H, i32) -> i32,
        size: unsafe extern "C" fn(H, i32, i32) -> i32,
        rate: unsafe extern "C" fn(H, i32) -> i32,
        push: unsafe extern "C" fn(H, *const f32, usize) -> i32,
        render: unsafe extern "C" fn(H, i32) -> u32,
        pixels: unsafe extern "C" fn(H) -> *const u32,
        smooth: unsafe extern "C" fn(H) -> i32,
        error: unsafe extern "C" fn(H, *mut u8, usize) -> usize,
    }

    impl Lib {
        /// The library at `path` (it stays loaded: its engine can't be started twice in one run).
        fn load(path: &std::path::Path) -> Result<Lib, String> {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            unsafe {
                let m = LoadLibraryW(PCWSTR(wide.as_ptr())).map_err(|e| format!("{} ({})", e.message(), path.display()))?;
                macro_rules! f {
                    ($n:literal) => {
                        std::mem::transmute(GetProcAddress(m, PCSTR(concat!($n, "\0").as_ptr())).ok_or(concat!("it has no ", $n))?)
                    };
                }
                Ok(Lib {
                    version: f!("retro_version"),
                    new: f!("retro_new"),
                    free: f!("retro_free"),
                    open: f!("retro_open"),
                    preset: f!("retro_preset"),
                    size: f!("retro_size"),
                    rate: f!("retro_rate"),
                    push: f!("retro_push"),
                    render: f!("retro_render"),
                    pixels: f!("retro_pixels"),
                    smooth: f!("retro_smooth"),
                    error: f!("retro_error"),
                })
            }
        }

        fn error(&self, h: H) -> String {
            let mut buf = vec![0u8; 2048];
            let n = unsafe { (self.error)(h, buf.as_mut_ptr(), buf.len()) };
            buf.truncate(n.min(buf.len()));
            String::from_utf8_lossy(&buf).into_owned()
        }
    }

    fn dir() -> PathBuf {
        crate::api::config_dir().join("tools")
    }

    /// Where the library is: BACKLINE_RETRO_DLL (a test copy's own build), else the downloaded one.
    fn dll_path() -> PathBuf {
        match std::env::var_os("BACKLINE_RETRO_DLL") {
            Some(p) => PathBuf::from(p),
            None => dir().join(format!("retro-{}.dll", VERSION)),
        }
    }

    /// The library from Backline's site (zipped, with its license), once; older versions are thrown away.
    fn download(say: &dyn Fn(String)) -> Result<(), String> {
        // (test switch BACKLINE_RETRO_URL: from there instead)
        let url = std::env::var("BACKLINE_RETRO_URL")
            .unwrap_or_else(|_| format!("{}/tools/retro-{}/retro.zip", crate::update::SITE, VERSION));
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(900)).build().map_err(|e| e.to_string())?;
        let mut resp = client.get(&url).send().map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
        let total = resp.content_length().unwrap_or(0);
        let mut data = Vec::with_capacity(total as usize);
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            if total > 0 {
                say(format!("DOWNLOADING VISUALS {}%", data.len() as u64 * 100 / total));
            }
        }
        say("UNPACKING VISUALS".to_string());
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|e| e.to_string())?;
        let mut dll = Vec::new();
        zip.by_name("retro.dll").map_err(|e| e.to_string())?.read_to_end(&mut dll).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
        let mut lic = Vec::new();
        if let Ok(mut f) = zip.by_name("LICENSE-wmp-legacy-visualizers.txt") {
            if f.read_to_end(&mut lic).is_ok() {
                let _ = std::fs::write(dir().join("LICENSE-wmp-legacy-visualizers.txt"), lic);
            }
        }
        let part = dll_path().with_extension("part");
        std::fs::write(&part, dll).map_err(|e| e.to_string())?;
        std::fs::rename(&part, dll_path()).map_err(|e| e.to_string())?;
        if let Ok(rd) = std::fs::read_dir(dir()) {
            let keep = dll_path();
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("retro-") && n.ends_with(".dll") && e.path() != keep {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(())
    }

    pub(super) fn run(sh: &'static Shared, viz: &Mutex<Viz>) {
        let say = |s: String| *lock(&sh.status) = s;
        if !dll_path().exists() {
            say("DOWNLOADING VISUALS".to_string());
            if let Err(e) = download(&say) {
                crate::api::log(&format!("retro visuals: download failed: {}", e));
                say("COULDN'T DOWNLOAD THE VISUALS (TRY AGAIN LATER)".to_string());
                return;
            }
        }
        say("STARTING VISUALS".to_string());
        let lib = match Lib::load(&dll_path()) {
            Ok(l) if unsafe { (l.version)() } == VERSION => l,
            Ok(_) => {
                say("THE VISUALS NEED AN UPDATE".to_string());
                return;
            }
            Err(e) => {
                crate::api::log(&format!("retro visuals: couldn't load the library: {}", e));
                say("THE VISUALS COULDN'T START".to_string());
                return;
            }
        };
        let mut h: H = std::ptr::null_mut();
        let mut cur: Option<usize> = None;
        let mut cur_kind = "";
        let mut cur_size = [0u32; 2];
        let mut rate = 0u32;
        let mut seen_total = 0u64;
        let mut heard_at = Instant::now();
        let mut pcm: Vec<f32> = Vec::new();
        let mut replay = super::Replay::default();
        let mut again: Vec<f32> = Vec::new();
        let mut due = Instant::now();
        let mut hist: Vec<f64> = Vec::new();
        let mut idle_since = Instant::now();
        let mut px: Vec<Color32> = Vec::new();
        // (test switch BACKLINE_RETRO_STATS: frames, their time and the loop's turns every 5 s, in the log)
        let stats = std::env::var_os("BACKLINE_RETRO_STATS").is_some();
        let (mut st_at, mut st_n, mut st_ms, mut st_turns) = (Instant::now(), 0u32, 0f64, 0u32);
        loop {
            st_turns += 1;
            if stats && st_at.elapsed() > Duration::from_secs(5) {
                let s = st_at.elapsed().as_secs_f64();
                crate::api::log(&format!(
                    "retro stats: {} {}x{}: {:.1} frames/s, {:.2} ms each, {:.0} turns/s",
                    cur_kind, cur_size[0], cur_size[1], st_n as f64 / s, st_ms / st_n.max(1) as f64, st_turns as f64 / s
                ));
                (st_at, st_n, st_ms, st_turns) = (Instant::now(), 0, 0.0, 0);
            }
            let want = *lock(&sh.want);
            let looked = want.filter(|w| w.2.elapsed() < Duration::from_millis(1500));
            let Some((entry, size, _)) = looked else {
                // no one has looked for a while: nothing drawn, and after two minutes the engine is let go
                if !h.is_null() && idle_since.elapsed() > Duration::from_secs(120) {
                    unsafe { (lib.free)(h) };
                    h = std::ptr::null_mut();
                    cur = None;
                }
                std::thread::sleep(Duration::from_millis(60));
                continue;
            };
            idle_since = Instant::now();
            let Some(e) = list().get(entry) else {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            };
            if h.is_null() {
                h = unsafe { (lib.new)() };
                if h.is_null() {
                    crate::api::log(&format!("retro visuals: the engine didn't start: {}", lib.error(h)));
                    say("THE VISUALS COULDN'T START".to_string());
                    return;
                }
                say(String::new());
                cur = None;
            }
            // another preset: the same family keeps its state (as WMP's), another starts afresh
            if cur != Some(entry) {
                let ok = if cur.is_some() && cur_kind == e.kind {
                    unsafe { (lib.preset)(h, e.preset) }
                } else {
                    cur_size = size;
                    unsafe { (lib.open)(h, e.kind.as_ptr(), e.kind.len(), e.preset, size[0] as i32, size[1] as i32) }
                };
                if ok == 0 {
                    crate::api::log(&format!("retro visuals: {} {} didn't start: {}", e.kind, e.preset, lib.error(h)));
                }
                cur = Some(entry);
                cur_kind = e.kind;
                lock(&sh.frame).smooth = unsafe { (lib.smooth)(h) } != 0;
                hist.clear();
                due = Instant::now();
            }
            if size != cur_size {
                cur_size = size;
                unsafe { (lib.size)(h, size[0] as i32, size[1] as i32) };
            }
            // the sound since last time: both channels, interleaved
            {
                let v = lock(viz);
                if v.rate != rate && v.rate > 0 {
                    rate = v.rate;
                    unsafe { (lib.rate)(h, rate as i32) };
                }
                let n = (v.total.saturating_sub(seen_total) as usize).min(v.samples.len()).min(v.first.len());
                seen_total = v.total;
                pcm.clear();
                let (l, r) = (&v.first[v.first.len() - n..], &v.samples[v.samples.len() - n..]);
                for i in 0..n {
                    pcm.push(l[i]);
                    pcm.push(r[i]);
                }
            }
            if !pcm.is_empty() {
                heard_at = Instant::now();
                replay.heard(rate, &pcm);
                unsafe { (lib.push)(h, pcm.as_ptr(), pcm.len()) };
            }
            let now = Instant::now();
            if now < due {
                std::thread::sleep((due - now).min(Duration::from_millis(4)));
                continue;
            }
            // nothing heard for a moment: paused. The last seconds heard play again to it, so it keeps going (owner,
            // 2026-12-28); with too little heard for that, WMP's paused (state 1), and the picture holds (Particle's
            // spin goes on)
            let paused = heard_at.elapsed() > Duration::from_millis(300);
            let replaying = paused && replay.more(rate, &mut again);
            if replaying && !again.is_empty() {
                unsafe { (lib.push)(h, again.as_ptr(), again.len()) };
            }
            let held = paused && !replaying;
            let fps = FPS.load(Ordering::Relaxed);
            if held && cur_kind != "particle" && lock(&sh.frame).seq > 0 {
                due = now + Duration::from_millis(30);
                continue;
            }
            let t0 = Instant::now();
            let wh = unsafe { (lib.render)(h, if held { 1 } else { 2 }) };
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            st_n += 1;
            st_ms += ms;
            let (w, hh) = ((wh & 0xffff) as usize, (wh >> 16) as usize);
            let src = unsafe { (lib.pixels)(h) };
            if w > 0 && hh > 0 && !src.is_null() {
                let s = unsafe { std::slice::from_raw_parts(src, w * hh) };
                px.clear();
                px.extend(s.iter().map(|&p| Color32::from_rgb((p >> 16) as u8, (p >> 8) as u8, p as u8)));
                let mut f = lock(&sh.frame);
                std::mem::swap(&mut f.px, &mut px);
                f.size = [w, hh];
                f.seq += 1;
            }
            // the next frame: at WMP's pace, or the rate picked (a late one starts afresh rather than catching up)
            due = if fps == 0 {
                let base = if now.duration_since(due) < Duration::from_millis(33) { due } else { now };
                base + Duration::from_secs_f64((ms + wmp_delay(&mut hist, ms)) / 1000.0)
            } else {
                let next = due + Duration::from_secs_f64(1.0 / fps as f64);
                if next < now {
                    now
                } else {
                    next
                }
            };
        }
    }

    /// Makes the browser's pictures (see `want_thumbs`), one preset at a time, the family it shows first; stops when
    /// they're all there, or a few seconds after the browser closes.
    pub(super) fn thumbs_run(t: &'static super::Thumbs) {
        let dir = super::thumb_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        // the ready-made set from the site, once (over any made here before it was there); if it can't be had, they're
        // made here as before
        let mark = dir.join(format!("site-{}.txt", super::THUMB_SET));
        if !mark.exists() && !t.fetched.swap(true, Ordering::Relaxed) {
            match fetch_thumbs(&dir) {
                Ok(n) => {
                    let _ = std::fs::write(&mark, format!("{}\n", n));
                    crate::api::log(&format!("retro pictures: {} ready-made from the site", n));
                    t.swapped.fetch_add(1, Ordering::Relaxed);
                    t.made.fetch_add(1, Ordering::Relaxed);
                }
                Err(e) => crate::api::log(&format!("retro pictures: none from the site ({}), so they're made here", e)),
            }
        }
        // (Backline's own aren't the classic engine's to make: their pictures come with the set or not at all)
        let engine = |k: &usize| list()[*k].kind != super::OWN_KIND;
        let missing = (0..list().len()).filter(engine).any(|k| !super::thumb_path(k).unwrap_or_default().exists());
        if !missing {
            t.done.store(true, Ordering::Relaxed);
            return;
        }
        if !dll_path().exists() {
            // (the browser's preview downloads it: asked again a while later)
            return;
        }
        let lib = match Lib::load(&dll_path()) {
            Ok(l) if unsafe { (l.version)() } == VERSION => l,
            _ => return,
        };
        // one being made when Backline stopped is a strike against it; with two it's passed over from then on
        let making = dir.join("making.txt");
        let strikes = dir.join("strikes.txt");
        let strike = |key: &str| {
            let mut s = std::fs::read_to_string(&strikes).unwrap_or_default();
            s.push_str(key.trim());
            s.push('\n');
            let _ = std::fs::write(&strikes, s);
        };
        if let Ok(k) = std::fs::read_to_string(&making) {
            strike(&k);
            let _ = std::fs::remove_file(&making);
        }
        let struck = std::fs::read_to_string(&strikes).unwrap_or_default();
        let out = |k: usize| super::thumb_path(k).unwrap_or_default();
        let mut todo: Vec<usize> = (0..list().len())
            .filter(engine)
            .filter(|&k| {
                let key = super::thumb_key(&list()[k]);
                struck.lines().filter(|l| *l == key).count() < 2 && !out(k).exists()
            })
            .collect();
        t.total.store(list().len(), Ordering::Relaxed);
        t.have.store(list().len() - todo.len(), Ordering::Relaxed);
        let mut h: H = std::ptr::null_mut();
        while !todo.is_empty() {
            let Some((fam, at)) = lock(&t.want).clone() else { break };
            if at.elapsed() > Duration::from_secs(3) {
                break;
            }
            let k = todo.remove(todo.iter().position(|&k| list()[k].group == fam).unwrap_or(0));
            let e = &list()[k];
            if h.is_null() {
                h = unsafe { (lib.new)() };
                if h.is_null() {
                    crate::api::log(&format!("retro pictures: the engine didn't start: {}", lib.error(h)));
                    return;
                }
            }
            let key = super::thumb_key(e);
            let _ = std::fs::write(&making, &key);
            let made = shoot(&lib, h, e).is_some_and(|img| save_jpeg(&img, &out(k)));
            if !made {
                strike(&key);
                strike(&key);
            }
            let _ = std::fs::remove_file(&making);
            t.have.fetch_add(1, Ordering::Relaxed);
            t.made.fetch_add(1, Ordering::Relaxed);
        }
        if todo.is_empty() {
            t.done.store(true, Ordering::Relaxed);
        }
        if !h.is_null() {
            unsafe { (lib.free)(h) };
        }
    }

    /// (a test's) what each preset costs: `frames` frames at `size` to the made-up band (or BACKLINE_THUMB_PCM's song),
    /// the mean and the slowest frame in milliseconds, a line each (tab-separated) written to `out` as it goes;
    /// BACKLINE_TIME_ONLY=<words> times only the presets whose family and name hold them. How many were timed.
    #[cfg(test)]
    pub(super) fn time_presets(out: &std::path::Path, size: [i32; 2], frames: usize) -> Result<usize, String> {
        let lib = Lib::load(&dll_path())?;
        let h = unsafe { (lib.new)() };
        if h.is_null() {
            return Err(lib.error(h));
        }
        let only = std::env::var("BACKLINE_TIME_ONLY").ok().map(|o| o.to_lowercase());
        let mut lines = vec!["kind\tpreset\tfamily\tname\tmean ms\tworst ms".to_string()];
        let mut band = super::Band::default();
        let mut pcm = vec![0f32; (super::Band::RATE / 30) as usize * 2];
        for e in list() {
            if only.as_ref().is_some_and(|o| !format!("{} {}", e.group, e.name).to_lowercase().contains(o.as_str())) {
                continue;
            }
            let head = format!("{}\t{}\t{}\t{}", e.kind, e.preset, e.group, e.name);
            if unsafe { (lib.open)(h, e.kind.as_ptr(), e.kind.len(), e.preset, size[0], size[1]) } == 0 {
                lines.push(format!("{}\tdidn't start: {}", head, lib.error(h)));
                continue;
            }
            unsafe { (lib.rate)(h, super::Band::RATE as i32) };
            let mut ms = Vec::with_capacity(frames);
            for k in 0..frames + 10 {
                if !song_fill(&mut pcm) {
                    band.fill(&mut pcm);
                }
                unsafe { (lib.push)(h, pcm.as_ptr(), pcm.len()) };
                let t0 = Instant::now();
                unsafe { (lib.render)(h, 2) };
                // (the first few left out: some build their tables then)
                if k >= 10 {
                    ms.push(t0.elapsed().as_secs_f64() * 1000.0);
                }
            }
            let mean = ms.iter().sum::<f64>() / ms.len().max(1) as f64;
            let worst = ms.iter().cloned().fold(0.0, f64::max);
            lines.push(format!("{}\t{:.2}\t{:.2}", head, mean, worst));
            let _ = std::fs::write(out, lines.join("\n") + "\n");
        }
        unsafe { (lib.free)(h) };
        Ok(lines.len() - 1)
    }

    /// (making the site's set) a real song in place of the made-up band: BACKLINE_THUMB_PCM names it as raw 32-bit
    /// float samples, stereo, 44.1 kHz (ffmpeg -i <song> -f f32le -ac 2 -ar 44100 <file>). It plays on from preset to
    /// preset, from 30 s in, round again before the last 20 s. False without one.
    fn song_fill(out: &mut [f32]) -> bool {
        static SONG: std::sync::OnceLock<Option<Vec<f32>>> = std::sync::OnceLock::new();
        static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let rate = super::Band::RATE as usize * 2;
        let Some(song) = SONG
            .get_or_init(|| {
                let bytes = std::fs::read(std::env::var_os("BACKLINE_THUMB_PCM")?).ok()?;
                let v: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                (v.len() > rate * 60).then_some(v)
            })
            .as_ref()
        else {
            return false;
        };
        let (from, to) = (rate * 30, song.len() - rate * 20);
        let mut at = AT.load(Ordering::Relaxed).max(from);
        for s in out.iter_mut() {
            if at >= to {
                at = from;
            }
            *s = song[at];
            at += 1;
        }
        AT.store(at, Ordering::Relaxed);
        true
    }

    /// The ready-made pictures from the site (BACKLINE_RETRO_THUMBS_URL: from there instead) into `dir`, each written
    /// beside its place first; only names of presets in the list are taken. How many came.
    fn fetch_thumbs(dir: &std::path::Path) -> Result<usize, String> {
        let url = std::env::var("BACKLINE_RETRO_THUMBS_URL")
            .unwrap_or_else(|_| format!("{}/tools/retro-{}/thumbs-{}.zip", crate::update::SITE, VERSION, super::THUMB_SET));
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        client
            .get(&url)
            .send()
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|e| e.to_string())?;
        let known: std::collections::HashSet<String> = list().iter().map(|e| format!("{}.jpg", super::thumb_key(e))).collect();
        let mut n = 0;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
            let Some(name) = std::path::Path::new(f.name()).file_name().map(|s| s.to_string_lossy().to_string()) else { continue };
            if !known.contains(&name) {
                continue;
            }
            let mut jpg = Vec::new();
            if f.read_to_end(&mut jpg).is_err() || !jpg.starts_with(&[0xff, 0xd8]) {
                continue;
            }
            let path = dir.join(&name);
            let part = path.with_extension("part");
            if std::fs::write(&part, &jpg).is_ok() && std::fs::rename(&part, &path).is_ok() {
                n += 1;
            }
        }
        if n == 0 {
            return Err("nothing in it".into());
        }
        Ok(n)
    }

    /// Preset `e` playing the made-up band for three seconds at 30 frames a second: its last frame, at `THUMB`'s size.
    /// One still dark by then (some fade in over time, and these frames come faster than that) plays on at the real
    /// pace for up to five seconds more, the brightest frame kept.
    fn shoot(lib: &Lib, h: H, e: &super::Entry) -> Option<image::RgbImage> {
        const SIZE: [i32; 2] = [480, 270];
        const FRAMES: usize = 92;
        const DARK: f32 = 20.0;
        if unsafe { (lib.open)(h, e.kind.as_ptr(), e.kind.len(), e.preset, SIZE[0], SIZE[1]) } == 0 {
            crate::api::log(&format!("retro pictures: {} {} didn't start: {}", e.kind, e.preset, lib.error(h)));
            return None;
        }
        unsafe { (lib.rate)(h, super::Band::RATE as i32) };
        let mut band = super::Band::default();
        let mut pcm = vec![0f32; (super::Band::RATE / 30) as usize * 2];
        let mut frame = || {
            if !song_fill(&mut pcm) {
                band.fill(&mut pcm);
            }
            unsafe { (lib.push)(h, pcm.as_ptr(), pcm.len()) };
            unsafe { (lib.render)(h, 2) }
        };
        // the frame drawn: its pixels and size, and how bright it is (0 to 255)
        let grab = |wh: u32| -> Option<(Vec<u32>, u32, u32, f32)> {
            let (w, hh) = (wh & 0xffff, wh >> 16);
            let src = unsafe { (lib.pixels)(h) };
            if w == 0 || hh == 0 || src.is_null() {
                return None;
            }
            let px = unsafe { std::slice::from_raw_parts(src, (w * hh) as usize) };
            let some: Vec<f32> = px
                .iter()
                .step_by(7)
                .map(|&p| (((p >> 16) & 255) * 299 + ((p >> 8) & 255) * 587 + (p & 255) * 114) as f32 / 1000.0)
                .collect();
            let lum = some.iter().sum::<f32>() / some.len().max(1) as f32;
            Some((px.to_vec(), w, hh, lum))
        };
        let mut wh = 0;
        for _ in 0..FRAMES {
            let t0 = Instant::now();
            wh = frame();
            // (half a core at most: a rest as long as the frame took)
            std::thread::sleep(t0.elapsed().min(Duration::from_millis(60)));
        }
        let mut best = grab(wh)?;
        if best.3 < DARK {
            for _ in 0..150 {
                let t0 = Instant::now();
                if let Some(g) = grab(frame()).filter(|g| g.3 > best.3) {
                    best = g;
                }
                if best.3 > DARK * 2.0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(33).saturating_sub(t0.elapsed()).max(t0.elapsed()));
            }
        }
        let (px, w, hh, _) = best;
        let rgb: Vec<u8> = px.iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect();
        let img = image::RgbImage::from_raw(w, hh, rgb)?;
        Some(image::imageops::resize(&img, super::THUMB[0], super::THUMB[1], image::imageops::FilterType::Triangle))
    }

    /// `img` as a JPEG at `path` (written beside it first, so a half-written one is never read).
    fn save_jpeg(img: &image::RgbImage, path: &std::path::Path) -> bool {
        use std::io::Write;
        let part = path.with_extension("part");
        let Ok(f) = std::fs::File::create(&part) else { return false };
        let mut w = std::io::BufWriter::new(f);
        let ok = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, 85).encode_image(img).is_ok() && w.flush().is_ok();
        drop(w);
        ok && std::fs::rename(&part, path).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Picture Viz is gone from the list, and Backline's own Rose Garden designs are in it, a family of their own, in
    /// order, the graphics card's to draw.
    #[test]
    fn picture_viz_out_rose_garden_in() {
        let l = list();
        if !cfg!(windows) {
            return;
        }
        assert!(l.iter().all(|e| !e.kind.starts_with("pictureviz") && !e.group.starts_with("Picture Viz")));
        let own: Vec<(usize, &Entry)> = l.iter().enumerate().filter(|(_, e)| e.kind == OWN_KIND).collect();
        assert_eq!(own.len(), OWN.len());
        for (n, (k, e)) in own.iter().enumerate() {
            assert_eq!((e.group, e.name, e.preset), (OWN_FAMILY, OWN[n], n as i32));
            assert_eq!(crate::spec3d::takes(*k), Some(crate::spec3d::OWN_FROM + n as i32));
        }
        // (the classic eight still the graphics card's, as before)
        let rose = l.iter().position(|e| e.kind == crate::spec3d::KIND && e.name == "Rose Garden Points").unwrap();
        assert_eq!(crate::spec3d::takes(rose), Some(2));
    }

    /// Paused, what was heard plays again at its own pace, round and round; hearing anything stops it. Too little
    /// heard, nothing plays.
    #[test]
    fn paused_plays_the_last_seconds_again() {
        let rate = 1000;
        let mut r = Replay::default();
        let mut out = Vec::new();
        r.heard(rate, &[0.5; 2 * 1500]);
        assert!(!r.more(rate, &mut out), "a second and a half is too little");
        // three seconds: 0, 1, 2 ... as the left channel, so where it's at shows
        let pcm: Vec<f32> = (0..3000).flat_map(|i| [i as f32, -(i as f32)]).collect();
        let mut r = Replay::default();
        r.heard(rate, &pcm);
        assert!(r.more(rate, &mut out));
        std::thread::sleep(Duration::from_millis(60));
        assert!(r.more(rate, &mut out));
        let n = out.len() / 2;
        assert!((40..=110).contains(&n), "{} frames for 60 ms", n);
        assert_eq!((out[0], out[1]), (0.0, 0.0));
        assert_eq!((out[2], out[3]), (1.0, -1.0));
        // (round again at the end)
        r.at = r.held.len() - 2;
        r.fed = Some(Instant::now() - Duration::from_millis(5));
        assert!(r.more(rate, &mut out));
        assert_eq!(out[0], 2999.0);
        assert_eq!(out[2], 0.0);
        // heard again: it stops, and keeps no more than its seconds
        r.heard(rate, &vec![0.25; 2 * 20_000]);
        assert!(r.held.is_empty());
        assert_eq!(r.ring.len(), 2 * rate as usize * Replay::SECS);
    }

    /// The made-up band is loud enough to show and never past full scale.
    #[test]
    fn the_band_plays() {
        let mut b = Band::default();
        let mut pcm = vec![0f32; 44100 * 2];
        b.fill(&mut pcm);
        let peak = pcm.iter().fold(0f32, |m, s| m.max(s.abs()));
        let rms = (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
        assert!(peak <= 1.0 && peak > 0.5, "peak {}", peak);
        assert!(rms > 0.1, "rms {}", rms);
    }

    /// What every preset costs a frame (BACKLINE_RETRO_DLL the library; BACKLINE_TIMES the file written, BACKLINE_TIME_SIZE
    /// WxH, 960x540 if not set): the slow ones are what a slower computer can't keep up with.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn times_every_preset() {
        let out = std::env::var("BACKLINE_TIMES").unwrap_or_else(|_| "retro_times.tsv".into());
        let size = std::env::var("BACKLINE_TIME_SIZE")
            .ok()
            .and_then(|v| {
                let (w, h) = v.split_once('x')?;
                Some([w.parse().ok()?, h.parse().ok()?])
            })
            .unwrap_or([960, 540]);
        let n = win::time_presets(std::path::Path::new(&out), size, 60).expect("timed");
        eprintln!("{} timed, written to {}", n, out);
    }

    /// Makes every preset's picture (run with BACKLINE_HOME a scratch folder and BACKLINE_RETRO_DLL the library) and
    /// says how long it took.
    #[test]
    #[ignore]
    fn makes_every_picture() {
        let t0 = Instant::now();
        while !thumbs().done.load(Ordering::Relaxed) {
            want_thumbs("");
            std::thread::sleep(Duration::from_millis(200));
            assert!(t0.elapsed() < Duration::from_secs(1800), "too long");
        }
        eprintln!("{} pictures in {:.0} s", thumbs_made(), t0.elapsed().as_secs_f64());
    }
}
