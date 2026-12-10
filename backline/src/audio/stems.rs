//! Stem separation (drums / bass / other / vocals) with the HT-Demucs model, run on this computer
//! through ONNX Runtime. Nothing ships inside the .exe: the runtime (about 12 MB) and the 6-part model (136 MB:
//! drums, bass, other, vocals, guitar, piano) are downloaded once, when you ask for them. A computer that got the
//! 4-part model before (about 170 MB) keeps splitting in four until it takes the upgrade, which swaps it for the 6-part
//! one: only one model is kept (`tidy_models`).
//!
//! A track is split in chunks of 7.8 s (with overlap) and the four (or six) stems are saved as WAV files in
//! `%APPDATA%\backline\stems\<track id>\`. Muting / soloing a stem simply mixes the stems that are
//! switched on and hands that mix to the normal player, so loops, slow-down, pitch, EQ etc. all work.

use crate::decode::SymSource;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::Tensor;
use rodio::Source;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// The stems in the models' order: the 4-part model gives the first four, the 6-part model all six.
pub const NAMES: [&str; 6] = ["DRUMS", "BASS", "OTHER", "VOCALS", "GUITAR", "PIANO"];
const FILES: [&str; 6] = ["drums", "bass", "other", "vocals", "guitar", "piano"];

/// Which stems are switched on, one for each of NAMES. A song split in four keeps the last two on (they aren't
/// there, so they add nothing): "all on" is the same for every song.
pub type On = [bool; 6];
pub const ALL: On = [true; 6];

/// `on` for a song with `count` stems: the ones it doesn't have stay on.
pub fn fit(mut on: On, count: usize) -> On {
    for o in on.iter_mut().skip(count) {
        *o = true;
    }
    on
}

const MODEL_URL: &str = "https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/main/htdemucs_fp16weights.onnx";
/// The 6-part model (MIT, from the same people): drums, bass, other, vocals, guitar, piano, with the same input and
/// output as the 4-part one.
const MODEL6_URL: &str = "https://huggingface.co/StemSplitio/htdemucs-6s-onnx/resolve/main/htdemucs_6s_fp16weights.onnx";
/// The ONNX Runtime library for this system, 1.22 (the version the `ort` crate wants), as Microsoft's NuGet package
/// names it: runtimes/<RUNTIME_RID>/native/<RUNTIME_FILE>. It comes from Backline's own download site (the release
/// workflow puts it there, from that package), else from the package itself. Microsoft's GitHub releases, where it
/// came from before, are gone (404 since 2026-11-19).
const RUNTIME_RID: &str = if cfg!(windows) {
    "win-x64"
} else if cfg!(target_os = "macos") {
    if cfg!(target_arch = "aarch64") {
        "osx-arm64"
    } else {
        "osx-x64"
    }
} else {
    "linux-x64"
};
const RUNTIME_FILE: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else if cfg!(target_os = "macos") {
    "libonnxruntime.dylib"
} else {
    "libonnxruntime.so"
};
const RUNTIME_NUGET: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/1.22.0/microsoft.ml.onnxruntime.1.22.0.nupkg";

fn runtime_on_site() -> String {
    format!("{}/tools/onnxruntime-1.22.0/{}/{}", crate::update::SITE, RUNTIME_RID, RUNTIME_FILE)
}

const SEG: usize = 343_980; // 7.8 s at 44.1 kHz
const OVERLAP: usize = SEG / 4;
const STRIDE: usize = SEG - OVERLAP;
const MAX_SECONDS: usize = 20 * 60;

pub static DONE: AtomicU32 = AtomicU32::new(0);
pub static TOTAL: AtomicU32 = AtomicU32::new(0);
pub static CANCEL: AtomicBool = AtomicBool::new(false);

fn stage() -> &'static Mutex<String> {
    static S: OnceLock<Mutex<String>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(String::new()))
}

fn set_stage(s: &str) {
    if let Ok(mut g) = stage().lock() {
        *g = s.to_string();
    }
}

/// What the background job is doing right now ("DOWNLOADING MODEL 42%").
pub fn stage_text() -> String {
    stage().lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn dir() -> PathBuf {
    crate::api::config_dir().join("models")
}

fn dll_path() -> PathBuf {
    dir().join(RUNTIME_FILE)
}

fn model_path(six: bool) -> PathBuf {
    dir().join(if six { "htdemucs_6s_fp16.onnx" } else { "htdemucs_fp16.onnx" })
}

/// The model splits are made with: the 6-part one, unless this computer only has the 4-part one from before.
pub fn uses_six() -> bool {
    !only_four()
}

/// Only the old 4-part model is on disk: the STEMS tab offers the upgrade.
pub fn only_four() -> bool {
    model_path(false).exists() && !model_path(true).exists()
}

/// Runtime and the model in use are both on disk.
pub fn tool_ready() -> bool {
    dll_path().exists() && model_path(uses_six()).exists()
}

/// Both models on disk (the 6-part one fetched beside the old 4-part one): the 4-part one goes, as the 6-part one does
/// all it did and more.
pub fn tidy_models() {
    if model_path(true).exists() && model_path(false).exists() {
        let r = std::fs::remove_file(model_path(false));
        crate::api::log(&format!("stems: the 4-part model removed, the 6-part one does its work ({:?})", r));
    }
}

/// How many stems this song was split into: 6 (with guitar and piano) or 4. Only means something once it's split.
pub fn count(id: i64) -> usize {
    if stems_dir(id).join("piano.wav").exists() {
        6
    } else {
        4
    }
}

pub fn stems_dir(id: i64) -> PathBuf {
    crate::api::config_dir().join("stems").join(id.to_string())
}

/// Show this song's stems in Explorer / Finder (the WAV files).
pub fn open_folder(id: i64) {
    open_path(&stems_dir(id));
}

/// Open a folder in Explorer / Finder.
pub fn open_path(d: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(d).spawn();
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(d).spawn();
    }
}

pub fn have_stems(id: i64) -> bool {
    stems_dir(id).join("ok").exists()
}

/// The songs split so far, read from disk once (then kept until a split finishes or the stems are deleted).
fn split_set() -> &'static Mutex<Option<std::collections::HashSet<i64>>> {
    static S: OnceLock<Mutex<Option<std::collections::HashSet<i64>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

fn with_split<R>(f: impl FnOnce(&std::collections::HashSet<i64>) -> R) -> R {
    let mut g = split_set().lock().unwrap_or_else(|e| e.into_inner());
    let set = g.get_or_insert_with(|| {
        let mut s = std::collections::HashSet::new();
        if let Ok(rd) = std::fs::read_dir(crate::api::config_dir().join("stems")) {
            for e in rd.flatten() {
                if let Some(id) = e.file_name().to_str().and_then(|n| n.parse::<i64>().ok()) {
                    if e.path().join("ok").exists() {
                        s.insert(id);
                    }
                }
            }
        }
        s
    });
    f(set)
}

/// Is this song split (cheap enough for every row of a list)?
pub fn is_split(id: i64) -> bool {
    with_split(|s| s.contains(&id))
}

/// Every song split so far.
pub fn split_ids() -> Vec<i64> {
    with_split(|s| s.iter().copied().collect())
}

/// The stems on disk changed: read them again next time.
pub fn forget_split() {
    *split_set().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The file that keeps how fast the last split here went (each model its own).
fn rate_file(six: bool) -> PathBuf {
    crate::api::config_dir().join("stems").join(if six { "rate6" } else { "rate" })
}

/// About how long a split takes on this computer, in seconds: from the last split here with that model, or about a
/// quarter of the song's length before the first one.
pub fn time_guess(secs: f32, six: bool) -> u64 {
    let rate = std::fs::read_to_string(rate_file(six))
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|r| *r > 0.0 && *r < 50.0)
        .unwrap_or(0.25);
    (secs.max(0.0) * rate).round() as u64 + 10
}

/// Total size of all saved stems, in bytes.
pub fn stems_size() -> u64 {
    walk(&crate::api::config_dir().join("stems"))
}

fn walk(p: &Path) -> u64 {
    let mut t = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata() {
                t += if m.is_dir() { walk(&e.path()) } else { m.len() };
            }
        }
    }
    t
}

thread_local! {
    /// (song, its stems' size, all stems' size), so the STEMS tab doesn't read the disk every frame
    static SIZES: std::cell::Cell<Option<(i64, u64, u64)>> = const { std::cell::Cell::new(None) };
}

/// The size of this song's stems and of all the stems kept, in bytes (read once per song).
pub fn sizes(id: i64) -> (u64, u64) {
    if let Some((_, a, b)) = SIZES.with(|c| c.get()).filter(|s| s.0 == id) {
        return (a, b);
    }
    let (a, b) = (walk(&stems_dir(id)), stems_size());
    SIZES.with(|c| c.set(Some((id, a, b))));
    (a, b)
}

/// About how big a song's stems will be: four (or six) stereo tracks of 16-bit 44.1 kHz audio.
pub fn size_guess(secs: f32, six: bool) -> u64 {
    (secs.max(0.0) * 44100.0 * 2.0 * 2.0 * if six { 6.0 } else { 4.0 }) as u64
}

// ---------------------------------------------------------------- download
fn download_file(url: &str, dest: &Path, label: &str, min_len: u64) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(3600)).build().map_err(|e| e.to_string())?;
    let mut resp = client.get(url).send().map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
    let total = resp.content_length().unwrap_or(0);
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension("part");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut got: u64 = 0;
    loop {
        let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if total > 0 {
            set_stage(&format!("{} {}%", label, got * 100 / total));
        } else {
            set_stage(&format!("{} {} MB", label, got >> 20));
        }
    }
    drop(f);
    if got < min_len {
        let _ = std::fs::remove_file(&tmp);
        return Err("download looks incomplete".to_string());
    }
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

/// The runtime library taken out of Microsoft's NuGet package (a zip of every system's, a few hundred MB): only when
/// Backline's site can't give it.
fn runtime_from_nuget() -> Result<(), String> {
    let pkg = dir().join("onnxruntime.nupkg");
    download_file(RUNTIME_NUGET, &pkg, "DOWNLOADING RUNTIME", 1_000_000)?;
    set_stage("UNPACKING RUNTIME");
    let got = (|| {
        let f = std::fs::File::open(&pkg).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())?;
        let want = format!("runtimes/{}/native/{}", RUNTIME_RID, RUNTIME_FILE);
        let mut e = zip.by_name(&want).map_err(|_| format!("{} isn't in Microsoft's package", want))?;
        let mut data = Vec::new();
        e.read_to_end(&mut data).map_err(|e| e.to_string())?;
        std::fs::write(dll_path(), data).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&pkg);
    got
}

/// One-time setup: the ONNX Runtime library and the 6-part Demucs model (it takes the 4-part one's place).
pub fn download_tool() -> Result<(), String> {
    let six = true;
    if !dll_path().exists() {
        if let Err(e) = download_file(&runtime_on_site(), &dll_path(), "DOWNLOADING RUNTIME", 1_000_000) {
            crate::api::log(&format!("stems: the runtime isn't on Backline's site ({}), so from Microsoft's package", e));
            runtime_from_nuget()?;
        }
    }
    if !model_path(six).exists() {
        let url = if six { MODEL6_URL } else { MODEL_URL };
        download_file(url, &model_path(six), "DOWNLOADING MODEL", 50_000_000)?;
    }
    tidy_models();
    set_stage("");
    Ok(())
}

/// The runtime has been loaded in this run (on a Mac it must not be unloaded at exit: see main).
pub static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn init_runtime() -> Result<(), String> {
    LOADED.store(true, std::sync::atomic::Ordering::Relaxed);
    static INIT: OnceLock<Result<(), String>> = OnceLock::new();
    INIT.get_or_init(|| {
        let p = dll_path();
        if !p.exists() {
            return Err("stem tool is not installed".to_string());
        }
        ort::init_from(p.to_string_lossy().to_string()).commit().map(|_| ()).map_err(|e| e.to_string())
    })
    .clone()
}

// ---------------------------------------------------------------- audio
/// Decode to 44.1 kHz stereo floats.
fn decode_44k(bytes: Vec<u8>) -> Result<(Vec<f32>, Vec<f32>), String> {
    let src = SymSource::new(bytes)?;
    let ch = (src.channels() as usize).max(1);
    let rate = src.sample_rate().max(8000) as usize;
    let mut l: Vec<f32> = Vec::new();
    let mut r: Vec<f32> = Vec::new();
    let mut frame = [0.0f32; 2];
    let mut i = 0usize;
    for s in src {
        if i < 2 {
            frame[i] = s as f32 / 32768.0;
        }
        i += 1;
        if i == ch {
            if ch == 1 {
                frame[1] = frame[0];
            }
            l.push(frame[0]);
            r.push(frame[1]);
            i = 0;
            if l.len() > MAX_SECONDS * rate {
                return Err("this track is too long to split".to_string());
            }
        }
    }
    if l.is_empty() {
        return Err("no audio to split".to_string());
    }
    if rate == 44100 {
        return Ok((l, r));
    }
    let n_out = (l.len() as f64 * 44100.0 / rate as f64) as usize;
    let conv = |x: &Vec<f32>| -> Vec<f32> {
        (0..n_out)
            .map(|k| {
                let p = k as f64 * rate as f64 / 44100.0;
                let i0 = (p as usize).min(x.len() - 1);
                let i1 = (i0 + 1).min(x.len() - 1);
                let fr = (p - i0 as f64) as f32;
                x[i0] * (1.0 - fr) + x[i1] * fr
            })
            .collect()
    };
    Ok((conv(&l), conv(&r)))
}

/// A stereo 44.1 kHz WAV's header, for `data_len` bytes of sound.
fn wav_header(data_len: u32) -> Vec<u8> {
    crate::band::wav_head(data_len, 44100, 2)
}

fn write_wav(path: &Path, data: &[i16]) -> Result<(), String> {
    let out = crate::band::wav_of(data, 44100, 2);
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, out).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- separation
/// Split one track into four stems (six with `six`) and save them. Takes minutes; reports through DONE / TOTAL.
pub fn separate(bytes: Vec<u8>, id: i64, six: bool) -> Result<(), String> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| separate_inner(bytes, id, six)));
    match r {
        Ok(x) => x,
        Err(_) => Err("the stem tool crashed (is onnxruntime.dll blocked? try GET STEMS TOOL again)".to_string()),
    }
}

fn separate_inner(bytes: Vec<u8>, id: i64, six: bool) -> Result<(), String> {
    let parts = if six { 6 } else { 4 };
    CANCEL.store(false, Ordering::Relaxed);
    DONE.store(0, Ordering::Relaxed);
    TOTAL.store(0, Ordering::Relaxed);
    set_stage("PREPARING");
    let t0 = std::time::Instant::now();
    init_runtime()?;
    let (l, r) = decode_44k(bytes)?;
    let n = l.len();
    let out = run_model(&l, &r, six, &(0..parts).collect::<Vec<_>>())?;
    drop((l, r));

    set_stage("SAVING");
    let d = stems_dir(id);
    let _ = std::fs::remove_file(d.join("ok"));
    // (split again in four: a 6-part split's guitar and piano go, or they'd be counted)
    for f in &FILES[parts..] {
        let _ = std::fs::remove_file(d.join(format!("{}.wav", f)));
    }
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    for (s, (l, r)) in out.iter().enumerate() {
        write_wav(&d.join(format!("{}.wav", FILES[s])), &to_pcm(l, r))?;
    }
    std::fs::write(d.join("ok"), b"1").map_err(|e| e.to_string())?;
    // how fast this computer splits (seconds per second of song), for the next guess
    let rate = t0.elapsed().as_secs_f32() / (n as f32 / 44100.0).max(1.0);
    let _ = std::fs::write(rate_file(six), format!("{:.3}", rate));
    forget_split();
    set_stage("");
    Ok(())
}

/// A song split in four gets guitar and piano too, without splitting it again: the 6-part model takes them out of
/// its OTHER stem, and OTHER keeps what's left. Drums, bass and vocals stay as they were, all six together still add
/// up to the four, and the song itself isn't needed (only its stems).
pub fn add_guitar_piano(id: i64) -> Result<(), String> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| add_inner(id)));
    match r {
        Ok(x) => x,
        Err(_) => Err("the stem tool crashed (is onnxruntime.dll blocked? try GET STEMS TOOL again)".to_string()),
    }
}

fn add_inner(id: i64) -> Result<(), String> {
    CANCEL.store(false, Ordering::Relaxed);
    DONE.store(0, Ordering::Relaxed);
    TOTAL.store(0, Ordering::Relaxed);
    if !have_stems(id) || count(id) != 4 {
        return Err("this song isn't split in four".to_string());
    }
    set_stage("PREPARING");
    init_runtime()?;
    let d = stems_dir(id);
    let b = std::fs::read(d.join("other.wav")).map_err(|e| e.to_string())?;
    if b.len() < 44 {
        return Err("damaged stem file".to_string());
    }
    let (mut l, mut r): (Vec<f32>, Vec<f32>) =
        b[44..].as_chunks::<4>().0.iter().map(|c| (i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0, i16::from_le_bytes([c[2], c[3]]) as f32 / 32768.0)).unzip();
    drop(b);
    let out = run_model(&l, &r, true, &[4, 5])?;
    // what OTHER keeps: itself less the guitar and the piano
    for (gl, gr) in out.iter().map(|(a, b)| (a, b)) {
        for i in 0..l.len() {
            l[i] -= gl[i];
            r[i] -= gr[i];
        }
    }
    set_stage("SAVING");
    // (every file written whole first; the piano last, as it's what says "six")
    let part = |name: &str, pcm: Vec<i16>| -> Result<std::path::PathBuf, String> {
        let p = d.join(format!("{}.new", name));
        std::fs::write(&p, crate::band::wav_of(&pcm, 44100, 2)).map_err(|e| e.to_string())?;
        Ok(p)
    };
    let g = part("guitar", to_pcm(&out[0].0, &out[0].1))?;
    let p = part("piano", to_pcm(&out[1].0, &out[1].1))?;
    let o = part("other", to_pcm(&l, &r))?;
    for (from, to) in [(o, "other"), (g, "guitar"), (p, "piano")] {
        std::fs::rename(&from, d.join(format!("{}.wav", to))).map_err(|e| e.to_string())?;
    }
    forget_split();
    set_stage("");
    Ok(())
}

/// 16-bit stereo samples from two channels.
fn to_pcm(l: &[f32], r: &[f32]) -> Vec<i16> {
    let mut pcm: Vec<i16> = Vec::with_capacity(l.len() * 2);
    for (a, b) in l.iter().zip(r) {
        pcm.push((a.clamp(-1.0, 1.0) * 32767.0) as i16);
        pcm.push((b.clamp(-1.0, 1.0) * 32767.0) as i16);
    }
    pcm
}

/// The model (the 6-part one with `six`) over a stereo track at 44.1 kHz, in overlapping chunks: the stems in `keep`
/// (by their place in NAMES), each as its left and right. Reports through DONE / TOTAL; stops on CANCEL.
fn run_model(l: &[f32], r: &[f32], six: bool, keep: &[usize]) -> Result<Vec<(Vec<f32>, Vec<f32>)>, String> {
    let parts = if six { 6 } else { 4 };
    let n = l.len();
    let chunks = n.div_ceil(STRIDE).max(1);
    TOTAL.store(chunks as u32, Ordering::Relaxed);

    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4).saturating_sub(1).clamp(1, 12);
    let mut session = Session::builder()
        .map_err(|e| e.to_string())?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| e.to_string())?
        .with_intra_threads(threads)
        .map_err(|e| e.to_string())?
        .commit_from_file(model_path(six))
        .map_err(|e| format!("can't load the model: {}", e))?;

    // each stem kept, left and right -> accumulated audio; plus the overlap weights
    let mut acc: Vec<(Vec<f32>, Vec<f32>)> = keep.iter().map(|_| (vec![0.0f32; n], vec![0.0f32; n])).collect();
    let mut weight = vec![0.0f32; n];

    set_stage("SPLITTING");
    for k in 0..chunks {
        if CANCEL.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let start = k * STRIDE;
        let end = (start + SEG).min(n);
        let valid = end - start;
        let mut input = vec![0.0f32; 2 * SEG];
        input[..valid].copy_from_slice(&l[start..end]);
        input[SEG..SEG + valid].copy_from_slice(&r[start..end]);
        let tensor = Tensor::from_array(([1usize, 2, SEG], input)).map_err(|e| e.to_string())?;
        let outputs = session.run(ort::inputs!["mix" => tensor]).map_err(|e| format!("model error: {}", e))?;
        let (shape, data) = outputs["stems"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if data.len() < 2 * parts * SEG {
            return Err(format!("unexpected model output ({} values)", shape.num_elements()));
        }
        for i in 0..valid {
            let up = (i + 1) as f32 / OVERLAP as f32;
            let down = (SEG - i) as f32 / OVERLAP as f32;
            let w = up.min(down).min(1.0);
            weight[start + i] += w;
            for (k, (al, ar)) in keep.iter().zip(acc.iter_mut()) {
                al[start + i] += data[(k * 2) * SEG + i] * w;
                ar[start + i] += data[(k * 2 + 1) * SEG + i] * w;
            }
        }
        DONE.store(k as u32 + 1, Ordering::Relaxed);
    }
    drop(session);
    for (al, ar) in acc.iter_mut() {
        for i in 0..n {
            let w = weight[i].max(1e-8);
            al[i] /= w;
            ar[i] /= w;
        }
    }
    Ok(acc)
}

// ---------------------------------------------------------------- mixing
pub struct Stems {
    /// the song's stems in NAMES' order: four or six
    pub data: Vec<Vec<i16>>,
}

pub fn load(id: i64) -> Result<Stems, String> {
    let d = stems_dir(id);
    let mut out = Vec::new();
    for f in &FILES[..count(id)] {
        let b = std::fs::read(d.join(format!("{}.wav", f))).map_err(|e| e.to_string())?;
        if b.len() < 44 {
            return Err("damaged stem file".to_string());
        }
        out.push(b[44..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]])).collect());
    }
    Ok(Stems { data: out })
}

/// The stems that are switched on, added together, as a WAV file in memory.
pub fn mix_wav(st: &Stems, on: On) -> Vec<u8> {
    let n = st.data.iter().map(|v| v.len()).min().unwrap_or(0);
    let mut out = wav_header((n * 2) as u32);
    out.reserve(n * 2);
    for i in 0..n {
        let mut sum: i32 = 0;
        for s in 0..st.data.len() {
            if on[s] {
                sum += st.data[s][i] as i32;
            }
        }
        out.extend_from_slice(&(sum.clamp(-32768, 32767) as i16).to_le_bytes());
    }
    out
}

/// A real split in six parts, by hand: BACKLINE_HOME=<a test folder> BACKLINE_STEMS_SONG=<an audio file>
/// cargo test --release --bin backline six_parts -- --ignored (downloads the 6-part model into the test folder).
#[cfg(test)]
mod six {
    use super::*;

    #[test]
    #[ignore]
    fn six_parts_split_and_mix() {
        let Some(song) = std::env::var_os("BACKLINE_STEMS_SONG") else { return };
        assert!(std::env::var_os("BACKLINE_HOME").is_some(), "set BACKLINE_HOME to a test folder");
        download_tool().expect("6-part model download");
        let id = -99;
        let t = std::time::Instant::now();
        separate(std::fs::read(song).expect("the song"), id, true).expect("split in six");
        println!("split in {:.0} s", t.elapsed().as_secs_f32());
        assert!(have_stems(id) && count(id) == 6);
        let st = load(id).expect("load");
        assert_eq!(st.data.len(), 6);
        // how loud each stem is (root mean square, 0..1)
        for (s, d) in st.data.iter().enumerate() {
            let rms = (d.iter().map(|x| (*x as f64 / 32768.0).powi(2)).sum::<f64>() / d.len().max(1) as f64).sqrt();
            println!("{:7} {:.4}", NAMES[s], rms);
        }
        // without the guitar: the mix of the other five
        let mut on = ALL;
        on[4] = false;
        let wav = mix_wav(&st, on);
        assert!(wav.len() > 44);
        std::fs::write(stems_dir(id).join("no guitar.wav"), wav).unwrap();
        println!("stems in {}", stems_dir(id).display());
    }

    /// BACKLINE_HOME=<a test folder> BACKLINE_STEMS_ID=<a song split in four there> ... add_guitar_piano -- --ignored
    #[test]
    #[ignore]
    fn add_guitar_piano_to_four() {
        let Some(id) = std::env::var("BACKLINE_STEMS_ID").ok().and_then(|i| i.parse::<i64>().ok()) else { return };
        assert!(std::env::var_os("BACKLINE_HOME").is_some(), "set BACKLINE_HOME to a test folder");
        download_tool().expect("6-part model download");
        let before = load(id).expect("the four");
        assert_eq!(before.data.len(), 4);
        let t = std::time::Instant::now();
        add_guitar_piano(id).expect("guitar and piano");
        println!("added in {:.0} s", t.elapsed().as_secs_f32());
        let after = load(id).expect("the six");
        assert_eq!(after.data.len(), 6);
        // drums, bass and vocals as they were; all six still add up to the four
        for s in [0, 1, 3] {
            assert!(before.data[s] == after.data[s], "{} changed", NAMES[s]);
        }
        let n = before.data[2].len();
        let worst = (0..n)
            .map(|i| (before.data[2][i] as i32 - (after.data[2][i] as i32 + after.data[4][i] as i32 + after.data[5][i] as i32)).abs())
            .max()
            .unwrap_or(0);
        println!("other = new other + guitar + piano, off by {} at most (of 32768)", worst);
        assert!(worst <= 4);
        for (s, d) in after.data.iter().enumerate() {
            let rms = (d.iter().map(|x| (*x as f64 / 32768.0).powi(2)).sum::<f64>() / d.len().max(1) as f64).sqrt();
            println!("{:7} {:.4}", NAMES[s], rms);
        }
    }
}

/// The stem tool on a real machine - run by the Mac test on GitHub (`-- --ignored smoke`).
#[cfg(test)]
mod smoke {
    use super::*;

    #[test]
    #[ignore]
    fn smoke_stems_runtime_downloads_and_loads() {
        download_tool().expect("stem tool download");
        assert!(tool_ready(), "runtime or model missing after the download");
        init_runtime().expect("the runtime loads");
        println!("stems runtime loaded from {}", dll_path().display());
    }
}
