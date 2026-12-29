//! Audio that doesn't come from Tidal: files on this computer, YouTube clips (through yt-dlp),
//! plus helpers that work on any audio: waveform peaks and WAV export of a loop.

use crate::Within;
use crate::decode::SymSource;
use crate::store::{hash_id, Ext};
use rodio::Source;
use std::path::{Path, PathBuf};
use std::io::BufRead;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use symphonia::core::codecs::CODEC_TYPE_NULL;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// The files Backline plays: MP3 (and MP2), FLAC, WAV, AIFF, M4A/M4B/AAC (AAC or ALAC), Ogg Vorbis, and the
/// sound of MP4, M4V and MOV videos (AAC, ALAC or MP3 in them; a video with several sound tracks plays the one
/// picked: `decode::set_pick`). What symphonia's features in Cargo.toml read.
pub const AUDIO_EXT: [&str; 19] = [
    "mp3", "mp2", "flac", "wav", "aif", "aiff", "aifc", "m4a", "m4b", "aac", "alac", "ogg", "oga", "mp4", "m4v", "mov", "mkv",
    "mka", "caf",
];

/// Files people drop that Backline can't play (no decoder for their sound): named when they're skipped. (WebM's sound
/// is nearly always Opus.)
pub const NOT_PLAYED: [&str; 10] = ["opus", "webm", "wma", "ape", "wv", "ac3", "dts", "amr", "mid", "midi"];

/// Where a non-Tidal track comes from.
#[derive(Clone)]
pub enum Src {
    File(PathBuf),
    Yt(String),
    /// a file in Dropbox, fetched when it plays (a video: only its sound): `dropbox::Item::key`
    Dropbox(String),
}

pub fn is_audio(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| AUDIO_EXT.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false)
}

/// All audio files below `dir` (a few levels deep, capped so a huge drive can't hang the app).
pub fn scan_folder(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 6 || out.len() > 5000 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            scan_folder(&p, depth + 1, out);
        } else if is_audio(&p) {
            out.push(p);
        }
    }
}

/// Length in seconds, read from the file header (or by walking the packets when there is none).
pub fn probe_duration(path: &Path) -> f32 {
    let Ok(f) = std::fs::File::open(path) else { return 0.0 };
    let mss = MediaSourceStream::new(Box::new(f), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    media_duration(mss, &hint)
}

/// The length of audio in memory (a clip whose site didn't say how long it is, once its sound is in).
pub fn bytes_duration(bytes: Vec<u8>) -> f32 {
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    media_duration(mss, &Hint::new())
}

/// Length in seconds of what `mss` holds (see `probe_duration`).
fn media_duration(mss: MediaSourceStream, hint: &Hint) -> f32 {
    let Ok(probed) = symphonia::default::get_probe().format(hint, mss, &FormatOptions::default(), &MetadataOptions::default())
    else {
        return 0.0;
    };
    let mut format = probed.format;
    let (id, params) = {
        let Some(t) = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL) else {
            return 0.0;
        };
        (t.id, t.codec_params.clone())
    };
    let rate = params.sample_rate.unwrap_or(44100) as f64;
    let secs = |n: u64| match params.time_base {
        Some(tb) => {
            let t = tb.calc_time(n);
            (t.seconds as f64 + t.frac) as f32
        }
        None => (n as f64 / rate) as f32,
    };
    // (a header that says 0 isn't believed: a sound in pieces, as Instagram's comes when yt-dlp has no ffmpeg to put
    // it back together, says 0 up front and its length is in the pieces)
    if let Some(n) = params.n_frames.filter(|&n| n > 0) {
        return secs(n);
    }
    let mut frames: u64 = 0;
    while let Ok(pkt) = format.next_packet() {
        if pkt.track_id() == id {
            frames += pkt.dur;
        }
    }
    secs(frames)
}

pub fn ext_for_file(path: &Path) -> Ext {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?").to_string();
    let parent = path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("").to_string();
    let (mut artist, mut title) = match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => (parent, stem.clone()),
    };
    // the file's own tags, when it has them, name it better than its file name
    let mut album = String::new();
    if let Some((a, t, al)) = tag_names(path) {
        if !t.is_empty() {
            title = t;
        }
        if !a.is_empty() {
            artist = a;
        }
        album = al;
    }
    let src = path.to_string_lossy().to_string();
    Ext {
        kind: "file".to_string(),
        id: hash_id(&format!("file:{}", src)),
        dur: probe_duration(path),
        src,
        title,
        artist,
        album,
        cover: String::new(),
    }
}

/// The artist, title and album in a file's tags.
fn tag_names(path: &Path) -> Option<(String, String, String)> {
    use lofty::prelude::*;
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    Some((
        tag.artist().map(|s| s.to_string()).unwrap_or_default(),
        tag.title().map(|s| s.to_string()).unwrap_or_default(),
        tag.album().map(|s| s.to_string()).unwrap_or_default(),
    ))
}

/// A file's cover picture: the one inside it (its tags), else a cover image in its folder
/// (cover / folder / front / album, .jpg or .png).
pub fn file_art(path: &Path) -> Option<Vec<u8>> {
    use lofty::prelude::*;
    let tagged = lofty::read_from_path(path).ok();
    // a cover you chose for it (or its album) comes first; "no cover" is none at all
    let (artist, album) = tagged
        .as_ref()
        .and_then(|t| t.primary_tag().or_else(|| t.first_tag()))
        .map(|t| (t.artist().map(|s| s.to_string()).unwrap_or_default(), t.album().map(|s| s.to_string()).unwrap_or_default()))
        .unwrap_or_default();
    if let Some(pic) = crate::chosen::get(path, &artist, &album) {
        return if pic.is_empty() { None } else { std::fs::read(pic).ok() };
    }
    own_art(path, tagged.as_ref())
}

/// The picture a song file brings itself, whatever was chosen for it (to offer it back in CHOOSE A COVER).
pub fn own_art_of(path: &Path) -> Option<Vec<u8>> {
    own_art(path, lofty::read_from_path(path).ok().as_ref())
}

/// The picture inside a song file, else one beside it (cover.jpg, folder.png...).
fn own_art(path: &Path, tagged: Option<&lofty::file::TaggedFile>) -> Option<Vec<u8>> {
    use lofty::prelude::*;
    if let Some(tagged) = tagged {
        for tag in tagged.tags() {
            if let Some(p) = tag.pictures().first() {
                return Some(p.data().to_vec());
            }
        }
    }
    let dir = path.parent()?;
    for name in ["cover", "folder", "front", "album", "Cover", "Folder", "Front", "AlbumArt"] {
        for ext in ["jpg", "jpeg", "png"] {
            if let Ok(b) = std::fs::read(dir.join(format!("{}.{}", name, ext))) {
                return Some(b);
            }
        }
    }
    None
}

/// Show a file in the system's file browser, selected.
pub fn reveal(path: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").raw_arg(explorer_select(path)).spawn().map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg("-R").arg(path).spawn().map(|_| ())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let d = Path::new(path).parent().unwrap_or(Path::new(path));
        std::process::Command::new("xdg-open").arg(d).spawn().map(|_| ())
    }
}

/// What Explorer is given to open a file's folder with the file picked: /select,"D:\Music\a song.mp3" -
/// backslashes, no long-path prefix, the path alone in quotes (the whole thing quoted, Explorer ignores it and opens
/// Documents).
pub fn explorer_select(path: &str) -> String {
    let p = path.replace('/', "\\");
    let p = p.strip_prefix(r"\\?\").unwrap_or(&p);
    format!("/select,\"{}\"", p)
}

// ------------------------------------------------------------------ YouTube
fn exe_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

pub fn ytdlp_dir() -> PathBuf {
    crate::api::config_dir().join("bin")
}

fn command(p: &Path) -> Command {
    let mut c = Command::new(p);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c.stdin(Stdio::null());
    // (what it says in UTF-8: on Windows it otherwise writes the system code page, and YouTube's curly quotes came
    // out garbled)
    c.args(["--encoding", "utf-8"]);
    // (Deno, when it answers YouTube's challenges: its cache kept in Backline's folder, and no looking for its own
    // updates)
    c.env("DENO_DIR", ytdlp_dir().join("deno-cache")).env("DENO_NO_UPDATE_CHECK", "1");
    c
}

/// yt-dlp next to the app, in the Backline folder, or anywhere on PATH. (On the Mac, its folder build first; a Mac
/// that only has the one-file build gets the folder build in the background: `mac_folder_soon`.)
pub fn ytdlp_path() -> Option<PathBuf> {
    // (asked every frame on the YouTube and SoundCloud pages: looked for at most every 10 seconds, as it may start
    // yt-dlp itself to see if it's on PATH)
    let mut seen = YTDLP_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, p)) = seen.as_ref() {
        if at.elapsed() < std::time::Duration::from_secs(10) {
            return p.clone();
        }
    }
    let p = find_ytdlp();
    *seen = Some((std::time::Instant::now(), p.clone()));
    p
}

/// Forget where yt-dlp was found (it was just downloaded): looked for again next time.
pub fn ytdlp_changed() {
    *YTDLP_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Where yt-dlp was found last, and when.
static YTDLP_SEEN: std::sync::Mutex<Option<(std::time::Instant, Option<PathBuf>)>> = std::sync::Mutex::new(None);

fn find_ytdlp() -> Option<PathBuf> {
    let mut cands = vec![ytdlp_dir().join(exe_name())];
    if cfg!(target_os = "macos") {
        cands.insert(0, ytdlp_dir().join("yt-dlp_macos").join("yt-dlp_macos"));
    }
    if let Ok(me) = std::env::current_exe() {
        if let Some(d) = me.parent() {
            cands.push(d.join(exe_name()));
        }
    }
    for c in cands {
        if c.is_file() {
            #[cfg(target_os = "macos")]
            mac_folder_soon(&c);
            return Some(c);
        }
    }
    let p = PathBuf::from(exe_name());
    if command(&p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        return Some(p);
    }
    None
}

/// yt-dlp's one-file build unpacks itself every time it runs, and a Mac checks what was unpacked each time: many
/// seconds before every song. A Mac that still has it (from before Backline used the folder build) gets the folder
/// build in the background, once a run; the one-file build is used till then.
#[cfg(target_os = "macos")]
fn mac_folder_soon(found: &Path) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ASKED: AtomicBool = AtomicBool::new(false);
    if found != ytdlp_dir().join(exe_name()) || ASKED.swap(true, Ordering::Relaxed) || crate::api::guard().is_err() {
        return;
    }
    std::thread::spawn(|| {
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).build();
        match client.ok().and_then(|c| ytdlp_mac_folder(&c)) {
            Some(p) => crate::api::log(&format!("youtube: yt-dlp's faster Mac build is in place ({})", p.display())),
            None => crate::api::log("youtube: couldn't get yt-dlp's faster Mac build; the one-file build stays"),
        }
    });
}

/// The Mac's folder build of yt-dlp under bin/yt-dlp_macos/: unpacked beside it first and checked to run, then put
/// in place (so one half unpacked is never used), and run once more there (the Mac checks it the first time). None:
/// use the one-file build instead.
#[cfg(target_os = "macos")]
fn ytdlp_mac_folder(client: &reqwest::blocking::Client) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos.zip";
    let bytes = client.get(url).send().ok()?.error_for_status().ok()?.bytes().ok()?;
    let fin = ytdlp_dir().join("yt-dlp_macos");
    let dir = ytdlp_dir().join("yt-dlp_macos.new");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).ok()?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).ok()?;
        let Some(rel) = f.enclosed_name() else { continue };
        let out = dir.join(rel);
        if f.is_dir() {
            let _ = std::fs::create_dir_all(&out);
            continue;
        }
        if let Some(p) = out.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut data).ok()?;
        // a link inside the folder (the zip keeps it as its target's name)
        if f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            let target = String::from_utf8_lossy(&data).to_string();
            let _ = std::os::unix::fs::symlink(target, &out);
            continue;
        }
        std::fs::write(&out, &data).ok()?;
        let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(f.unix_mode().unwrap_or(0o755) | 0o500));
    }
    // the zip may hold the folder itself
    let exe_in = |d: &Path| [d.join("yt-dlp_macos"), d.join("yt-dlp_macos").join("yt-dlp_macos")].into_iter().find(|p| p.is_file());
    let runs = |p: &Path| command(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    if !exe_in(&dir).is_some_and(|e| runs(&e)) {
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    let _ = std::fs::remove_dir_all(&fin);
    std::fs::rename(&dir, &fin).ok()?;
    let exe = exe_in(&fin)?;
    runs(&exe).then_some(exe)
}

/// Download (or update) yt-dlp from its official GitHub release into the Backline folder.
pub fn ytdlp_download() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    {
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
        if let Some(p) = ytdlp_mac_folder(&client) {
            return Ok(p);
        }
    }
    let url = if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
    };
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
    let bytes = client
        .get(url)
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .map_err(|e| e.to_string())?;
    if bytes.len() < 1_000_000 {
        return Err("download looks incomplete".to_string());
    }
    let dir = ytdlp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("yt-dlp.download");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    let fin = dir.join(exe_name());
    if std::fs::rename(&tmp, &fin).is_err() {
        // (yt-dlp running right now, on Windows: the copy in use moved aside - a running program's file can be
        // renamed, not replaced - the new one put in its place, and the old one cleared when it's free)
        let old = dir.join(format!("{}.old", exe_name()));
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&fin, &old).map_err(|e| format!("could not replace yt-dlp ({})", e))?;
        if let Err(e) = std::fs::rename(&tmp, &fin) {
            let _ = std::fs::rename(&old, &fin);
            return Err(format!("could not replace yt-dlp ({})", e));
        }
        let _ = std::fs::remove_file(&old);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&fin, std::fs::Permissions::from_mode(0o755));
    }
    Ok(fin)
}

fn valid_id(s: &str) -> bool {
    s.len() == 11 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The 11-character video id out of any common YouTube link (or a bare id).
pub fn yt_video_id(input: &str) -> Option<String> {
    let t = input.trim();
    if valid_id(t) {
        return Some(t.to_string());
    }
    for marker in ["v=", "youtu.be/", "/shorts/", "/embed/", "/live/"] {
        if let Some(i) = t.find(marker) {
            let rest = &t[i + marker.len()..];
            let id: String = rest.chars().take(11).collect();
            if valid_id(&id) {
                return Some(id);
            }
        }
    }
    None
}

/// A yt-dlp run to the end, with how long it took in the log (on an older Mac, starting yt-dlp is most of it).
trait Timed {
    fn timed(&mut self, what: &str) -> std::io::Result<std::process::Output>;
}

impl Timed for Command {
    fn timed(&mut self, what: &str) -> std::io::Result<std::process::Output> {
        let t0 = Instant::now();
        let r = self.output();
        let how = match &r {
            Ok(o) if !o.status.success() => format!(", failed: {}", last_line(&o.stderr)),
            Ok(_) => String::new(),
            Err(e) => format!(", couldn't run: {}", e),
        };
        crate::api::log(&format!("yt-dlp {}: {:.1} s{}", what, t0.elapsed().as_secs_f32(), how));
        r
    }
}

/// Which yt-dlp it is, for the log: the Mac's folder build, the one in Backline's folder (on a Mac, the one-file
/// build), or where it is.
fn build_name(exe: &Path) -> String {
    if exe.parent().is_some_and(|d| d.ends_with("yt-dlp_macos")) {
        "the folder build".to_string()
    } else if exe == ytdlp_dir().join(exe_name()) {
        if cfg!(target_os = "macos") { "the one-file build".to_string() } else { format!("{} in Backline's folder", exe_name()) }
    } else {
        exe.display().to_string()
    }
}

/// yt-dlp's last word (its "ERROR: " left off: the app says that itself).
fn last_line(bytes: &[u8]) -> String {
    let l = String::from_utf8_lossy(bytes).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("unknown error").trim().to_string();
    l.strip_prefix("ERROR: ").map(str::to_string).unwrap_or(l)
}

/// Which browser's SoundCloud sign-in yt-dlp borrows: 0 none, 1 firefox, 2 chrome, 3 edge.
pub static SC_BROWSER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
pub const SC_BROWSERS: [&str; 4] = ["OFF", "FIREFOX", "CHROME", "EDGE"];

/// `--cookies-from-browser <name>` for SoundCloud requests when switched on.
fn cookie_args() -> Vec<String> {
    match SC_BROWSER.load(std::sync::atomic::Ordering::Relaxed) {
        1 => vec!["--cookies-from-browser".into(), "firefox".into()],
        2 => vec!["--cookies-from-browser".into(), "chrome".into()],
        3 => vec!["--cookies-from-browser".into(), "edge".into()],
        _ => Vec::new(),
    }
}

/// Whether a link's site gets your browser's sign-in (when switched on): SoundCloud only. Never Instagram or Facebook
/// (the owner: an account used by a program gets flagged; a public post plays to anyone, as in a browser, and that's
/// enough).
fn signs_in(url: &str) -> bool {
    url.contains("soundcloud.com")
}

/// Which site a clip's source is from, by name: a YouTube video id, or a link (SoundCloud's, TikTok's, Instagram's,
/// Facebook's).
pub fn site_of(src: &str) -> &'static str {
    if src.contains("tiktok.com") {
        "TikTok"
    } else if src.contains("instagram.com") {
        "Instagram"
    } else if src.contains("facebook.com") || src.contains("fb.watch") {
        "Facebook"
    } else if src.starts_with("http") {
        "SoundCloud"
    } else {
        "YouTube"
    }
}

/// A TikTok video, an Instagram reel or post, or a Facebook video, reel or post, its link tidied (share trackers
/// dropped: nothing after `?` or `#`, but the video a Facebook watch link is), or None for anything else. Only one
/// post (a profile's link would read the whole profile).
pub fn social_link(input: &str) -> Option<String> {
    let t = input.trim();
    let (t, query) = match t.split_once('?') {
        Some((a, q)) => (a, q.split('#').next().unwrap_or("")),
        None => (t.split('#').next()?, ""),
    };
    let t = t.trim();
    let rest = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(t);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let h = host.to_ascii_lowercase();
    let h = h.trim_start_matches("www.").trim_start_matches("m.");
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    // (a Facebook watch link's video: its v=, digits)
    let v = query.split('&').find_map(|kv| kv.strip_prefix("v=")).filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
    match h {
        "instagram.com" if segs.windows(2).any(|w| ["reel", "reels", "p", "tv"].contains(&w[0])) => {}
        // (Instagram's share link, instagram.com/share/<code>: it leads to the reel or post)
        "instagram.com" if segs.first() == Some(&"share") && segs.len() >= 2 => {}
        "tiktok.com" if segs.windows(2).any(|w| ["video", "photo", "t"].contains(&w[0])) => {}
        "vm.tiktok.com" | "vt.tiktok.com" if !segs.is_empty() => {}
        // Facebook: a shared video, reel or post, a reel, a page's video or post, a watch link (one address for
        // www., m. and web.)
        "facebook.com" | "web.facebook.com" | "mbasic.facebook.com" => {
            if segs.first() == Some(&"watch") {
                return v.map(|v| format!("https://www.facebook.com/watch/?v={}", v));
            }
            let shared = segs.first() == Some(&"share") && segs.len() >= 2;
            if !shared && !segs.windows(2).any(|w| ["reel", "videos", "posts"].contains(&w[0])) {
                return None;
            }
            return Some(format!("https://www.facebook.com/{}", segs.join("/")));
        }
        "fb.watch" if !segs.is_empty() => {}
        _ => return None,
    }
    Some(format!("https://{}/{}", host, segs.join("/")))
}

/// An Instagram, TikTok or Facebook link in a shape not known here (their share links change often), tidied, to be
/// followed to where it leads by `social_post`; None for anything else. A profile's link (one part after the site)
/// isn't one.
pub fn social_unknown(input: &str) -> Option<String> {
    if social_link(input).is_some() {
        return None;
    }
    let t = input.trim().split(['?', '#']).next()?.trim();
    let rest = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(t);
    let (host, path) = rest.split_once('/')?;
    let h = host.to_ascii_lowercase();
    let site = ["instagram.com", "tiktok.com", "facebook.com"].iter().any(|s| h == *s || h.ends_with(&format!(".{}", s)));
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    (site && segs.len() >= 2).then(|| format!("https://{}/{}", host, segs.join("/")))
}

/// The post a SOCIAL link is: a reel's, video's or post's own link as it is; a share link (Instagram's) or one in a
/// new shape followed to the post it leads to, asked plainly (Instagram sends a browser to its app page, a plain
/// visit straight on to the post). An Instagram share link that can't be followed is left to yt-dlp, which
/// follows it too.
pub fn social_post(url: &str) -> Result<String, String> {
    let share = site_of(url) == "Instagram" && url.contains("/share/");
    if social_link(url).is_some() && !share {
        return Ok(url.to_string());
    }
    let post = |u: &str| social_link(u).filter(|p| !p.contains("/share/"));
    let followed = (|| {
        let client = reqwest::blocking::Client::builder()
            .user_agent("Backline")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .ok()?;
        let mut at = reqwest::Url::parse(url).ok()?;
        for _ in 0..5 {
            let r = client.get(at.clone()).send().ok()?;
            if !r.status().is_redirection() {
                return None;
            }
            let to = r.headers().get(reqwest::header::LOCATION)?.to_str().ok()?;
            at = at.join(to).ok()?;
            if let Some(p) = post(at.as_str()) {
                return Some(p);
            }
        }
        None
    })();
    match followed {
        Some(p) => Ok(p),
        None if share => Ok(url.to_string()),
        None => {
            crate::api::log(&format!("social: {} doesn't lead to a post", url));
            Err("That link doesn't lead to a post".to_string())
        }
    }
}

/// Whether a link is a TikTok, Instagram or Facebook one (a clip that shows under SOCIAL, not YouTube).
pub fn is_social(url: &str) -> bool {
    matches!(site_of(url), "TikTok" | "Instagram" | "Facebook")
}

/// Which of SOCIAL's tabs a post's link belongs on (0 Instagram, 1 TikTok, 2 Facebook: `Sec::SOCIAL`).
pub fn social_k(url: &str) -> u8 {
    match site_of(url) {
        "TikTok" => 1,
        "Facebook" => 2,
        _ => 0,
    }
}

/// A post's name from its caption: the first line, without its hashtags, mentions and emoji, cut short at a word;
/// "TikTok by name" when that leaves nothing.
fn social_title(v: &serde_json::Value, site: &str, who: &str) -> String {
    let words = |s: &str| -> String {
        let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        let plain: String = line
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace() || c.is_ascii_punctuation() || "\u{2018}\u{2019}\u{201C}\u{201D}\u{2013}\u{2014}\u{2026}".contains(*c))
            .collect();
        let kept: Vec<&str> = plain.split_whitespace().filter(|w| !w.starts_with('#') && !w.starts_with('@')).collect();
        let mut out = String::new();
        for w in kept {
            if out.chars().count() + w.chars().count() > 70 {
                out.push_str("...");
                break;
            }
            // (no space before a comma an emoji was in front of: "PAIN 🤕, COLD" is "PAIN, COLD")
            let joins = w.starts_with([',', '.', '!', '?', ';', ':']);
            if !out.is_empty() && !joins {
                out.push(' ');
            }
            out.push_str(w);
        }
        out.trim_matches(|c: char| c == ':' || c == '-' || c.is_whitespace()).to_string()
    };
    let from_caption = words(v["description"].as_str().unwrap_or(""));
    if from_caption.chars().any(char::is_alphanumeric) {
        return from_caption;
    }
    let title = v["title"].as_str().unwrap_or("");
    // (Facebook's: "5.2K views · 105 reactions | its caption | who posted it")
    let title = if site == "Facebook" {
        let counts = ["views", "reactions", "comments", "shares"];
        title.split(" | ").filter(|p| p.trim() != who && !counts.iter().any(|c| p.contains(c))).collect::<Vec<_>>().join(" | ")
    } else {
        title.to_string()
    };
    let from_title = words(&title);
    if !title.starts_with("Video by") && from_title.chars().any(char::is_alphanumeric) {
        return from_title;
    }
    format!("{} by {}", site, who)
}

/// Whether yt-dlp's details offer any sound: a format with sound, or one it can't tell about.
fn offers_sound(v: &serde_json::Value) -> bool {
    match v["formats"].as_array() {
        Some(fs) => fs.iter().any(|f| f["acodec"].as_str().is_none_or(|a| a != "none")),
        None => true,
    }
}

/// What yt-dlp says when Instagram or Facebook won't hand over a post, put plainly (a private or removed post, one
/// without a video, or too many asked for in a while); another site's as it is.
fn meta_plain(err: String, site: &str) -> String {
    let e = err.to_lowercase();
    let refused = ["empty media response", "login", "logged-in", "registered users", "rate-limit", "not available", "cannot parse data"];
    match site {
        "Instagram" if refused.iter().any(|r| e.contains(r)) => {
            "Instagram didn't share that post - it may be private or removed, or Instagram wants a break: try again later".to_string()
        }
        "Facebook" if e.contains("no video formats") || e.contains("unsupported url") => "No video in that Facebook post".to_string(),
        "Facebook" if refused.iter().any(|r| e.contains(r)) => {
            "Facebook didn't share that video - it may be private or removed, or Facebook wants a break: try again later".to_string()
        }
        _ => err,
    }
}

/// A YouTube video id, or (SoundCloud and others) a full link.
fn media_url(src: &str) -> String {
    if src.starts_with("http") {
        src.to_string()
    } else {
        format!("https://www.youtube.com/watch?v={}", src)
    }
}

/// A file-name-safe stem for the temporary download of `src`.
fn file_stem(src: &str) -> String {
    if src.starts_with("http") {
        format!("sc{}", hash_id(src).unsigned_abs())
    } else {
        src.to_string()
    }
}

/// "soundcloud.com/some-artist/cool-track" -> ("Some Artist", "Cool Track"), when the link has that shape.
fn slug_meta(url: &str) -> Option<(String, String)> {
    let rest = url.split("://").nth(1)?;
    let (host, path) = rest.split_once('/')?;
    if !host.ends_with("soundcloud.com") || host.starts_with("api.") {
        return None;
    }
    let segs: Vec<&str> = path.split(['/', '?']).filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 || ["sets", "likes", "reposts", "tracks", "albums", "popular-tracks"].contains(&segs[1]) {
        return None;
    }
    let pretty = |s: &str| -> String {
        s.split('-')
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    Some((pretty(segs[0]), pretty(segs[1])))
}

/// SoundCloud entries as yt-dlp lists them (one JSON object per line, "flat" = no per-track requests).
fn parse_entries(bytes: &[u8]) -> Vec<Ext> {
    let mut out: Vec<Ext> = Vec::new();
    for line in String::from_utf8_lossy(bytes).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let url = v["webpage_url"].as_str().or_else(|| v["url"].as_str()).unwrap_or("");
        if !url.starts_with("http") || !url.contains("soundcloud.com") || out.iter().any(|e| e.src == url) {
            continue;
        }
        let cover = v["thumbnail"]
            .as_str()
            .map(|s| s.to_string())
            .or_else(|| v["thumbnails"].as_array().and_then(|a| a.last()).and_then(|t| t["url"].as_str()).map(|s| s.to_string()))
            .unwrap_or_default();
        out.push(Ext {
            kind: "yt".to_string(),
            id: hash_id(&format!("yt:{}", url)),
            src: url.to_string(),
            // the quick listing has no titles: borrow them from the link until the real ones arrive
            title: v["title"]
                .as_str()
                .map(|s| s.to_string())
                .or_else(|| slug_meta(url).map(|m| m.1))
                .unwrap_or_else(|| "SoundCloud track".to_string()),
            artist: v["uploader"]
                .as_str()
                .or_else(|| v["channel"].as_str())
                .map(|s| s.to_string())
                .or_else(|| slug_meta(url).map(|m| m.0))
                .unwrap_or_else(|| "SoundCloud".to_string()),
            album: String::new(),
            dur: v["duration"].as_f64().unwrap_or(0.0) as f32,
            cover,
        });
    }
    out
}

/// Search SoundCloud (no account needed).
pub fn sc_search(query: &str) -> Result<Vec<Ext>, String> {
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let out = command(&exe)
        .args(["--no-warnings", "--flat-playlist", "--dump-json"])
        .args(cookie_args())
        .arg(format!("scsearch15:{}", query))
        .timed("SoundCloud search")
        .map_err(|e| format!("could not run yt-dlp: {}", e))?;
    let list = parse_entries(&out.stdout);
    if list.is_empty() {
        return Err(if out.status.success() { "nothing found".to_string() } else { last_line(&out.stderr) });
    }
    Ok(list)
}

/// Search YouTube (no account needed): the first dozen videos.
pub fn yt_search(query: &str) -> Result<Vec<Ext>, String> {
    yt_search_n(query, 12)
}

/// Search YouTube: the first `n` videos (live streams left out: they can't be played back or looped).
pub fn yt_search_n(query: &str, n: usize) -> Result<Vec<Ext>, String> {
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let out = command(&exe)
        .args(["--no-warnings", "--flat-playlist", "--dump-json"])
        .arg(format!("ytsearch{}:{}", n.clamp(1, 100), query))
        .timed("YouTube search")
        .map_err(|e| format!("could not run yt-dlp: {}", e))?;
    let mut list: Vec<Ext> = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let Some(vid) = v["id"].as_str().filter(|s| valid_id(s)) else { continue };
        if list.iter().any(|e| e.src == vid) {
            continue;
        }
        if v["live_status"].as_str().is_some_and(|s| s == "is_live" || s == "is_upcoming") {
            continue;
        }
        list.push(Ext {
            kind: "yt".to_string(),
            id: hash_id(&format!("yt:{}", vid)),
            src: vid.to_string(),
            title: v["title"].as_str().unwrap_or("YouTube clip").to_string(),
            artist: v["channel"].as_str().or_else(|| v["uploader"].as_str()).unwrap_or("YouTube").replace(" - Topic", ""),
            album: String::new(),
            dur: v["duration"].as_f64().unwrap_or(0.0) as f32,
            cover: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid),
        });
    }
    if list.is_empty() {
        return Err(if out.status.success() { "nothing found".to_string() } else { last_line(&out.stderr) });
    }
    Ok(list)
}

/// A SoundCloud track, playlist, likes page or profile link: list what is in it (first 100).
pub fn sc_list(url: &str) -> Result<Vec<Ext>, String> {
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let out = command(&exe)
        .args(["--no-warnings", "--flat-playlist", "--dump-json", "--playlist-end", "100"])
        .args(cookie_args())
        .arg(url.trim())
        .timed("SoundCloud list")
        .map_err(|e| format!("could not run yt-dlp: {}", e))?;
    let mut list = parse_entries(&out.stdout);
    if list.is_empty() && out.status.success() {
        // a single track comes back as one full object
        list = parse_entries(&out.stdout);
    }
    if list.is_empty() {
        return Err(if out.status.success() { "nothing found at that link".to_string() } else { last_line(&out.stderr) });
    }
    Ok(list)
}

/// A YouTube playlist link (not a single video that happens to sit in one).
/// A playlist file (.m3u, .m3u8, .pls)?
pub fn is_playlist_file(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "m3u" | "m3u8" | "pls"))
}

/// The songs a playlist file lists, in order (paths beside it work as well as full ones), and its name.
pub fn read_playlist_file(p: &Path) -> Option<(String, Vec<PathBuf>)> {
    let bytes = std::fs::read(p).ok()?;
    // (not UTF-8: an older app's own letters, read byte for byte)
    let text = match std::str::from_utf8(&bytes) {
        Ok(t) => t.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
    let pls = p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("pls"));
    let mut out = Vec::new();
    // (lines end in CR alone in the playlists Apple's Music app saves on a Mac)
    for line in text.split(['\r', '\n']) {
        let line = line.trim().trim_start_matches('\u{feff}');
        let entry = if pls {
            match line.split_once('=') {
                Some((k, v)) if k.to_ascii_lowercase().starts_with("file") => v.trim(),
                _ => continue,
            }
        } else if line.is_empty() || line.starts_with('#') {
            continue;
        } else {
            line
        };
        // a file link: file:///Users/me/a.mp3 is /Users/me/a.mp3, file:///C:/Music/a.mp3 is C:/Music/a.mp3
        let entry = match entry.strip_prefix("file://") {
            Some(u) => {
                let u = u.strip_prefix("localhost").unwrap_or(u);
                let b = u.as_bytes();
                if b.len() > 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
                    &u[1..]
                } else {
                    u
                }
            }
            None => entry,
        };
        // as written, else with its %20s and other escapes undone (a name can hold a real %)
        let found = [entry.to_string(), crate::chart::percent_decode(entry)].into_iter().find_map(|e| {
            let path = PathBuf::from(e);
            let path = if path.is_absolute() { path } else { dir.join(path) };
            (path.exists() && is_audio(&path)).then_some(path)
        });
        out.extend(found);
    }
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Playlist").to_string();
    Some((name, out))
}

/// A YouTube link to a playlist: a playlist page, or a video played from a playlist (watch?v=...&list=...). A video
/// played from a Mix (list=RD..., made up by YouTube around that video) stays that one video.
pub fn is_yt_list(s: &str) -> bool {
    let s = s.trim();
    match yt_list_id(s) {
        Some(id) => s.contains("youtu") && (s.contains("playlist?list=") || !id.starts_with("RD")),
        None => false,
    }
}

/// The playlist a YouTube link points to (its list=...).
pub fn yt_list_id(s: &str) -> Option<String> {
    let i = s.find("list=")?;
    let prev = s[..i].chars().last();
    if !matches!(prev, Some('?') | Some('&')) {
        return None;
    }
    let id: String = s[i + 5..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!id.is_empty()).then_some(id)
}

/// A playlist link as a plain playlist page (so a video link with a list= reads the whole playlist).
pub fn yt_list_url(s: &str) -> String {
    match yt_list_id(s) {
        Some(id) => format!("https://www.youtube.com/playlist?list={}", id),
        None => s.trim().to_string(),
    }
}

/// A readable name from a link's last part: ".../sets/my-cool-mix" -> "My Cool Mix".
pub fn list_name(url: &str) -> String {
    let last = url.split('?').next().unwrap_or(url).trim_end_matches('/').rsplit('/').next().unwrap_or("playlist");
    let name: Vec<String> = last
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect();
    if name.is_empty() {
        "Playlist".to_string()
    } else {
        name.join(" ")
    }
}

/// How many videos of the playlist being read have come in so far (shown while it reads).
pub static YT_READ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A YouTube playlist: its name and everything in it, a quick listing without per-video requests. Read as it comes
/// (the count shows), at most 1000 - and a YouTube Mix (list=RD...), which never ends, its first 50.
pub fn yt_list(url: &str) -> Result<(String, Vec<Ext>), String> {
    use std::io::BufRead;
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let cap = if url.contains("list=RD") { "50" } else { "1000" };
    let mut child = command(&exe)
        .args(["--no-warnings", "--flat-playlist", "--dump-json", "--playlist-end", cap])
        .arg(url.trim())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run yt-dlp: {}", e))?;
    YT_READ.store(0, std::sync::atomic::Ordering::Relaxed);
    let mut lines_in: Vec<String> = Vec::new();
    if let Some(so) = child.stdout.take() {
        for line in std::io::BufReader::new(so).lines().map_while(Result::ok) {
            lines_in.push(line);
            YT_READ.store(lines_in.len(), std::sync::atomic::Ordering::Relaxed);
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("yt-dlp: {}", e))?;
    let mut list: Vec<Ext> = Vec::new();
    let mut name = String::new();
    let mut seen = std::collections::HashSet::new();
    for line in lines_in.iter() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if name.is_empty() {
            name = v["playlist_title"].as_str().or_else(|| v["playlist"].as_str()).unwrap_or("").to_string();
        }
        let Some(vid) = v["id"].as_str().filter(|s| valid_id(s)) else { continue };
        if !seen.insert(vid.to_string()) {
            continue;
        }
        list.push(Ext {
            kind: "yt".to_string(),
            id: hash_id(&format!("yt:{}", vid)),
            src: vid.to_string(),
            title: v["title"].as_str().unwrap_or("YouTube clip").to_string(),
            artist: v["channel"].as_str().or_else(|| v["uploader"].as_str()).unwrap_or("YouTube").replace(" - Topic", ""),
            album: String::new(),
            dur: v["duration"].as_f64().unwrap_or(0.0) as f32,
            cover: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid),
        });
    }
    if list.is_empty() {
        return Err(if out.status.success() { "nothing found at that link".to_string() } else { last_line(&out.stderr) });
    }
    if name.is_empty() {
        name = list_name(url);
    }
    Ok((name, list))
}

/// A SoundCloud user (name or profile link): their playlists as (title, link).
pub fn sc_sets(user: &str) -> Result<Vec<(String, String)>, String> {
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let u = user.trim().trim_end_matches('/');
    let name = u.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
    let name = name.trim_start_matches("soundcloud.com/").trim_start_matches('@');
    let name = name.split('/').next().unwrap_or("");
    if name.is_empty() {
        return Err("type a SoundCloud user name or paste a profile link".to_string());
    }
    let url = format!("https://soundcloud.com/{}/sets", name);
    let out = command(&exe)
        .args(["--no-warnings", "--flat-playlist", "--dump-json", "--playlist-end", "60"])
        .args(cookie_args())
        .arg(&url)
        .timed("SoundCloud playlists")
        .map_err(|e| format!("could not run yt-dlp: {}", e))?;
    let mut list = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let link = v["url"].as_str().or_else(|| v["webpage_url"].as_str()).unwrap_or("");
        if link.is_empty() {
            continue;
        }
        let title = v["title"].as_str().unwrap_or(link).to_string();
        list.push((title, link.to_string()));
    }
    if list.is_empty() {
        return Err(if out.status.success() {
            "no public playlists found for that user".to_string()
        } else {
            last_line(&out.stderr)
        });
    }
    Ok(list)
}

/// Title / uploader / length / thumbnail of a clip. YouTube's challenges are answered here too (it turns away reading
/// a video as often as fetching one), and a refusal is tried once more after a moment, then said in plain words.
pub fn yt_info(vid: &str) -> Result<Ext, String> {
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let url = media_url(vid);
    let site = site_of(vid);
    if site == "YouTube" {
        keep_ytdlp_current();
        js_on();
    }
    let read = || -> Result<Vec<u8>, String> {
        let out = command(&exe)
            .args(["--no-playlist", "--no-warnings", "--dump-single-json"])
            .args(if signs_in(&url) { cookie_args() } else { Vec::new() })
            .args(if site == "YouTube" { js_args() } else { Vec::new() })
            .arg(&url)
            .timed("reading a YouTube video")
            .map_err(|e| format!("could not run yt-dlp: {}", e))?;
        if out.status.success() { Ok(out.stdout) } else { Err(last_line(&out.stderr)) }
    };
    let json = match read() {
        Err(e) if site == "YouTube" && turned_away(&e) => {
            crate::api::log(&format!("youtube {}: turned away reading it, trying once more", vid));
            std::thread::sleep(Duration::from_secs(3));
            read()
        }
        r => r,
    }
    .map_err(|e| yt_plain(site, meta_plain(e, site)))?;
    let v: serde_json::Value = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
    // a TikTok, Instagram or Facebook post: named from its caption, by who posted it (TikTok's "artist" is its
    // background track's), kept under its own link as the site gives it (a short link, or one with share trackers,
    // the same post)
    if is_social(&url) {
        if site != "TikTok" && !offers_sound(&v) {
            return Err("No sound came with that post".to_string());
        }
        let who = v["uploader"].as_str().or_else(|| v["channel"].as_str()).unwrap_or(site).to_string();
        let src = v["webpage_url"].as_str().and_then(social_link).unwrap_or_else(|| vid.to_string());
        return Ok(Ext {
            kind: "yt".to_string(),
            id: hash_id(&format!("yt:{}", src)),
            title: social_title(&v, site, &who),
            src,
            artist: who,
            album: String::new(),
            dur: v["duration"].as_f64().unwrap_or(0.0) as f32,
            cover: v["thumbnail"].as_str().unwrap_or("").to_string(),
        });
    }
    let title = v["title"].as_str().unwrap_or("YouTube clip").to_string();
    let artist = v["artist"]
        .as_str()
        .or_else(|| v["uploader"].as_str())
        .or_else(|| v["channel"].as_str())
        .unwrap_or(site)
        .replace(" - Topic", "");
    Ok(Ext {
        kind: "yt".to_string(),
        id: hash_id(&format!("yt:{}", vid)),
        src: vid.to_string(),
        title,
        artist,
        album: String::new(),
        dur: v["duration"].as_f64().unwrap_or(0.0) as f32,
        cover: if vid.starts_with("http") {
            v["thumbnail"].as_str().unwrap_or("").to_string()
        } else {
            format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid)
        },
    })
}

/// A YouTube video added by link: its title, channel and picture from YouTube's oEmbed (well under a second - no
/// challenge to answer; its length comes once its sound is in), or read with yt-dlp when oEmbed won't say (a private
/// or removed video: yt-dlp says why).
pub fn yt_quick_info(vid: &str) -> Result<Ext, String> {
    match yt_oembed(vid) {
        Some(e) => Ok(e),
        None => yt_info(vid),
    }
}

fn yt_oembed(vid: &str) -> Option<Ext> {
    crate::api::guard().ok()?;
    let t0 = Instant::now();
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).build().ok()?;
    let r = client.get("https://www.youtube.com/oembed").query(&[("format", "json"), ("url", &media_url(vid))]).send();
    let v = r.ok()?.error_for_status().ok()?.json::<serde_json::Value>().ok()?;
    let e = oembed_ext(vid, &v);
    crate::api::log(&format!("youtube {}: named by oEmbed in {:.1} s", vid, t0.elapsed().as_secs_f32()));
    e
}

/// A clip from what YouTube's oEmbed says of video `vid` (None without a title).
fn oembed_ext(vid: &str, v: &serde_json::Value) -> Option<Ext> {
    let title = v["title"].as_str().map(str::trim).filter(|t| !t.is_empty())?.to_string();
    Some(Ext {
        kind: "yt".to_string(),
        id: hash_id(&format!("yt:{}", vid)),
        src: vid.to_string(),
        title,
        artist: v["author_name"].as_str().filter(|a| !a.is_empty()).unwrap_or("YouTube").replace(" - Topic", ""),
        album: String::new(),
        dur: 0.0,
        cover: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", vid),
    })
}

/// The waits (seconds) before asking YouTube again for a song it turned away: since 2026-12 its "not a bot" check
/// turns away the first two or three asks now and then and lets a later one through. One ask, and these: `YT_ASKS`.
const YT_AGAIN: [u64; 5] = [3, 5, 8, 12, 20];
pub const YT_ASKS: usize = YT_AGAIN.len() + 1;

/// Download the audio of a clip (AAC in an m4a, which the player can decode) and return the bytes. YouTube's
/// challenges are answered every time (Deno, or QuickJS until it's in: let through); a run YouTube still turns
/// away (a 403 on the download, or its "not a bot" check) is asked for again after a wait, longer each time (another
/// site's, once), the loading line saying so (`load_try_of`), and only then said in plain words.
pub fn yt_fetch(src: &str) -> Result<Vec<u8>, String> {
    use std::sync::atomic::Ordering::Relaxed;
    let site = site_of(src);
    keep_ytdlp_current();
    if site == "YouTube" {
        js_on();
    }
    let waits: &[u64] = if site == "YouTube" { &YT_AGAIN } else { &YT_AGAIN[..1] };
    // (asked for afresh: a stop meant for an earlier fetch of it, which has given up by now, isn't this one's)
    let stop = load_stop();
    stop.store(false, Relaxed);
    let mut r = yt_fetch_once(src);
    for (k, wait) in waits.iter().enumerate() {
        match &r {
            Err(e) if turned_away(e) => {
                let why = if k == 0 { format!(" ({})", e) } else { String::new() };
                crate::api::log(&format!("youtube {}: turned away, asking again in {} s ({} of {}){}", src, wait, k + 2, waits.len() + 1, why));
            }
            _ => break,
        }
        load_try(k as u8 + 2);
        // (the wait in steps, so a song stopped coming in stops asking)
        let until = Instant::now() + Duration::from_secs(*wait);
        while Instant::now() < until {
            if stop.load(Relaxed) {
                load_try(0);
                return Err("stopped".to_string());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        r = yt_fetch_once(src);
    }
    load_try(0);
    r.map_err(|e| yt_plain(site, e))
}

// ------------------------------------------------- YouTube's challenges (QuickJS) and yt-dlp kept current
/// QuickJS-NG, the small JavaScript engine yt-dlp answers YouTube's challenges with (YouTube turns away more and more
/// of what yt-dlp asks for without one): this release, checked against its SHA-256 as GitHub lists it.
const QJS_RELEASE: &str = "https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/";
fn qjs_asset() -> Option<(&'static str, &'static str)> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    Some(match (os, arch) {
        ("windows", "x86_64") => ("qjs-windows-x86_64.exe", "ff03398d74ea6e6bd3a8e58058f7003225abcac229d7d57775b7aaae812a49c7"),
        ("windows", "x86") => ("qjs-windows-x86.exe", "79aa85a8208596dc04333e99726c254d43b9e814803f2100ea593341f2c95b0e"),
        ("macos", "aarch64") => ("qjs-darwin-arm64", "91fe89916d3b0a6c01c4dc8382a99c3c1fd91ecfc214aa81ca051902bcce590d"),
        ("macos", "x86_64") => ("qjs-darwin-x86_64", "fa2c5dc78095daff566b32fab995ced12927875253b84216b91b834af2ef2b74"),
        ("linux", "x86_64") => ("qjs-linux-x86_64", "85ded23b9fabe8c1644fc40a8d2bbdd71157affcbd807359c618cc717ee24d7d"),
        ("linux", "aarch64") => ("qjs-linux-aarch64", "2c005c7171424a598d31c53c8dc4a0ae2e4958eb6fbb37908c885a307c78187c"),
        _ => return None,
    })
}

/// Where QuickJS is kept: beside yt-dlp (`qjs.exe` / `qjs`, the name yt-dlp looks for).
fn qjs_path() -> PathBuf {
    ytdlp_dir().join(if cfg!(windows) { "qjs.exe" } else { "qjs" })
}

/// Deno, the faster engine (about a second a song where QuickJS takes ten - measured): this release's zip, checked
/// against its SHA-256 as GitHub lists it. A big download (about 44 MB), so fetched in the background the first time
/// a YouTube song is; QuickJS answers until it's in.
const DENO_RELEASE: &str = "https://github.com/denoland/deno/releases/download/v2.9.9/";
fn deno_asset() -> Option<(&'static str, &'static str)> {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    Some(match (os, arch) {
        ("windows", "x86_64") => ("deno-x86_64-pc-windows-msvc.zip", "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade"),
        ("windows", "aarch64") => ("deno-aarch64-pc-windows-msvc.zip", "ff26a561821d20dde72a982a69d5db2dfc70cec75abdfdf620666f4f076d9d41"),
        ("macos", "x86_64") => ("deno-x86_64-apple-darwin.zip", "a9b39ef1fb1839eb3a5c37573f3967ce43be4ea0cc0592cacec7a924b2f9e6cb"),
        ("macos", "aarch64") => ("deno-aarch64-apple-darwin.zip", "09a92f9c78ae8f6215631156dd5585f038aa81f9e20d185d6f8a7dcfe925e17f"),
        ("linux", "x86_64") => ("deno-x86_64-unknown-linux-gnu.zip", "96d071a7efe3104f3aab665ea4cfd7be8268a9b0e1ecdb4648b0108da91dd909"),
        ("linux", "aarch64") => ("deno-aarch64-unknown-linux-gnu.zip", "038787cef2029b4c8260abfea17bbfd7b7af2d62e023d4d629d0006848c36df1"),
        _ => return None,
    })
}

/// Where Deno is kept: beside yt-dlp.
fn deno_path() -> PathBuf {
    ytdlp_dir().join(if cfg!(windows) { "deno.exe" } else { "deno" })
}

/// Which engine yt-dlp answers YouTube's challenges with this session: 0 none yet (switched on with the first YouTube
/// song), 1 QuickJS, 2 Deno.
static JS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Switch on answering YouTube's challenges: Deno once it's in (asked for in the background the first time), else
/// QuickJS, fetched the first time: whether it's on (false: neither for this computer, or neither could be fetched;
/// QuickJS fetched at most once a session, so songs don't each wait on GitHub).
fn js_on() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    deno_soon();
    if deno_path().is_file() {
        JS.store(2, Ordering::Relaxed);
        return true;
    }
    static FETCHING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static TRIED: AtomicBool = AtomicBool::new(false);
    let _one = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
    if JS.load(Ordering::Relaxed) != 0 {
        return true;
    }
    let ok = qjs_path().is_file() || !TRIED.swap(true, Ordering::Relaxed) && {
        let r = qjs_download();
        match &r {
            Ok(p) => crate::api::log(&format!("youtube: QuickJS in place to answer YouTube's challenges ({})", p.display())),
            Err(e) => crate::api::log(&format!("youtube: couldn't get QuickJS: {}", e)),
        }
        r.is_ok()
    };
    if ok {
        let _ = JS.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed);
    }
    ok
}

/// yt-dlp's `--js-runtimes deno:<path>` (or `quickjs:<path>`) once answering YouTube's challenges is on.
fn js_args() -> Vec<String> {
    match JS.load(std::sync::atomic::Ordering::Relaxed) {
        2 => vec!["--js-runtimes".to_string(), format!("deno:{}", deno_path().display())],
        1 => vec!["--js-runtimes".to_string(), format!("quickjs:{}", qjs_path().display())],
        _ => Vec::new(),
    }
}

/// Deno fetched in the background, once a session, if it isn't in yet.
fn deno_soon() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ASKED: AtomicBool = AtomicBool::new(false);
    if deno_asset().is_none() || deno_path().is_file() || crate::api::guard().is_err() || ASKED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        let t0 = Instant::now();
        match deno_download() {
            Ok(p) => crate::api::log(&format!("youtube: Deno in place to answer YouTube's challenges faster, in {:.0} s ({})", t0.elapsed().as_secs_f32(), p.display())),
            Err(e) => crate::api::log(&format!("youtube: couldn't get Deno (QuickJS answers instead): {}", e)),
        }
    });
}

/// Deno from its GitHub release into Backline's folder: the zip's SHA-256 checked, then Deno taken out of it.
fn deno_download() -> Result<PathBuf, String> {
    use sha2::Digest;
    crate::api::guard()?;
    let (name, sha) = deno_asset().ok_or("no Deno for this computer")?;
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(900)).build().map_err(|e| e.to_string())?;
    let bytes = client.get(format!("{}{}", DENO_RELEASE, name)).send().map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.bytes().map_err(|e| e.to_string())?;
    let got: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{:02x}", b)).collect();
    if got != sha {
        return Err("Deno didn't match its published SHA-256".to_string());
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).map_err(|e| e.to_string())?;
    let mut inside = zip.by_name(if cfg!(windows) { "deno.exe" } else { "deno" }).map_err(|e| e.to_string())?;
    let dir = ytdlp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("deno.download");
    let wrote = std::fs::File::create(&tmp).and_then(|mut f| std::io::copy(&mut inside, &mut f));
    if let Err(e) = wrote {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    let fin = deno_path();
    std::fs::rename(&tmp, &fin).map_err(|e| e.to_string())?;
    Ok(fin)
}

/// QuickJS from its GitHub release into Backline's folder, its SHA-256 checked first.
fn qjs_download() -> Result<PathBuf, String> {
    use sha2::Digest;
    crate::api::guard()?;
    let (name, sha) = qjs_asset().ok_or("no QuickJS for this computer")?;
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
    let bytes = client.get(format!("{}{}", QJS_RELEASE, name)).send().map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.bytes().map_err(|e| e.to_string())?;
    let got: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{:02x}", b)).collect();
    if got != sha {
        return Err("QuickJS didn't match its published SHA-256".to_string());
    }
    let dir = ytdlp_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("qjs.download");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    let fin = qjs_path();
    std::fs::rename(&tmp, &fin).map_err(|e| e.to_string())?;
    Ok(fin)
}

/// yt-dlp kept current (YouTube changes, yt-dlp follows within days): Backline's own copy, looked over once a day
/// in the background the first time a clip is fetched, and replaced when GitHub has a newer release.
fn keep_ytdlp_current() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ASKED: AtomicBool = AtomicBool::new(false);
    let mark = ytdlp_dir().join(".checked");
    let fresh = std::fs::metadata(&mark).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < 20 * 3600);
    // (only the copy Backline got itself: one on PATH is someone else's to update)
    let ours = ytdlp_path().filter(|p| p.starts_with(ytdlp_dir()));
    let Some(exe) = ours.filter(|_| !fresh && !ASKED.swap(true, Ordering::Relaxed) && crate::api::guard().is_ok()) else {
        return;
    };
    std::thread::spawn(move || {
        let Some(have) = ytdlp_version(&exe) else { return };
        let Some(newest) = newest_ytdlp() else { return };
        if !newer(&newest, &have) {
            let _ = std::fs::write(&mark, "");
            return;
        }
        // (not replaced while a song is being fetched with it, on Windows: tried again next time Backline opens)
        match ytdlp_download() {
            Ok(_) => {
                ytdlp_changed();
                let _ = std::fs::write(&mark, "");
                crate::api::log(&format!("youtube: yt-dlp brought up to date ({} -> {})", have, newest));
            }
            Err(e) => crate::api::log(&format!("youtube: couldn't bring yt-dlp up to date ({}): {}", newest, e)),
        }
    });
}

/// A yt-dlp's version.
fn ytdlp_version(exe: &Path) -> Option<String> {
    let out = command(exe).arg("--version").output().ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !v.is_empty()).then_some(v)
}

/// yt-dlp's newest release, by name (GitHub's latest-release page leads to its tag).
fn newest_ytdlp() -> Option<String> {
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)).build().ok()?;
    let r = client.head("https://github.com/yt-dlp/yt-dlp/releases/latest").send().ok()?;
    let tag = r.url().path().rsplit("/tag/").next().filter(|t| !t.contains('/'))?.to_string();
    tag.chars().next().filter(char::is_ascii_digit).map(|_| tag)
}

/// Whether release `a` is newer than `b` (yt-dlp's are dates: 2026.12.06, a nightly's 2026.12.06.123456).
fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a) > parts(b)
}

/// YouTube saying no to this run (worth another): a 403 on the download, or its "Sign in to confirm you're not a bot".
fn turned_away(e: &str) -> bool {
    let e = e.to_lowercase();
    e.contains("http error 403") || e.contains("not a bot") || e.contains("sign in to confirm")
}

/// YouTube's refusals in plain words (others as yt-dlp said them).
fn yt_plain(site: &str, err: String) -> String {
    let e = err.to_lowercase();
    if site != "YouTube" {
        err
    } else if e.contains("not a bot") || e.contains("sign in to confirm") {
        "YouTube wants to check this computer isn't a robot - try again in a few minutes".to_string()
    } else if e.contains("http error 403") {
        "YouTube turned the download away - press play to try again".to_string()
    } else {
        err
    }
}

fn yt_fetch_once(src: &str) -> Result<Vec<u8>, String> {
    let exe = ytdlp_path().ok_or_else(|| "yt-dlp is not installed - press GET YT-DLP".to_string())?;
    let tmp = crate::api::config_dir().join("tmp");
    let _ = std::fs::create_dir_all(&tmp);
    let stem = file_stem(src);
    let vid = stem.as_str();
    // (each run its own file name, so two runs for one clip never write into the same file - that left damaged
    // copies that stopped partway; leftovers of a run cut off by a crash cleared once they're an hour old)
    static RUN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let run = format!("{}~{}", vid, RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    if let Ok(rd) = std::fs::read_dir(&tmp) {
        for e in rd.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600);
            if old && e.file_name().to_string_lossy().starts_with(vid) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let url = media_url(src);
    let t0 = Instant::now();
    // TikTok: the video's own sound (its "audio" is the post's background track, which can leave the playing out; its
    // "download" is watermarked and ends on TikTok's jingle). Instagram and Facebook: its sound alone, else a video
    // with sound
    let formats = if url.contains("tiktok.com") {
        "best[acodec!=none][vcodec!=none][format_id!=download]/best[acodec!=none][format_id!=download]/best"
    } else if matches!(site_of(src), "Instagram" | "Facebook") {
        "bestaudio[ext=m4a]/bestaudio/best[acodec!=none]/best"
    } else {
        "140/http_mp3_1_0/http_mp3_0_0/bestaudio[ext=mp3]/bestaudio[ext=m4a]/bestaudio"
    };
    let mut child = command(&exe)
        .args(["--no-playlist", "--newline", "--no-continue", "-f", formats])
        .args(["--progress-template", "download:BLP %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s"])
        .args(if signs_in(&url) { cookie_args() } else { Vec::new() })
        .args(if site_of(src) == "YouTube" { js_args() } else { Vec::new() })
        .arg("-o")
        .arg(tmp.join(format!("{}.%(ext)s", run)))
        .arg(&url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run yt-dlp: {}", e))?;
    // (what it says on stderr, read alongside, so a lot of it never holds yt-dlp up)
    // (its progress lines counted, for the loading line, on whichever output they come)
    let load = load_counters();
    let load2 = load.clone();
    let errs = child.stderr.take().map(|e| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            for line in std::io::BufReader::new(e).lines().map_while(Result::ok) {
                if !progress_line(&line, &load2) {
                    b.extend_from_slice(line.as_bytes());
                    b.push(b'\n');
                }
            }
            b
        })
    });
    // when yt-dlp first says something (it has started) and when the download begins (it has found the audio)
    let (mut spoke, mut found) = (None, None);
    if let Some(out) = child.stdout.take() {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            spoke.get_or_insert(t0.elapsed());
            if progress_line(&line, &load) {
                found.get_or_insert(t0.elapsed());
                continue;
            }
            if found.is_none() && line.starts_with("[download]") {
                found = Some(t0.elapsed());
            }
        }
    }
    let status = child.wait().map_err(|e| format!("yt-dlp: {}", e))?;
    let stderr = errs.and_then(|h| h.join().ok()).unwrap_or_default();
    let at = |d: Option<Duration>| d.map_or("-".to_string(), |d| format!("{:.1} s", d.as_secs_f32()));
    let said: Vec<String> = String::from_utf8_lossy(&stderr)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(3)
        .map(|l| l.chars().take(160).collect())
        .collect();
    crate::api::log(&format!(
        "youtube {}: {} started after {}, found the audio after {}, done after {:.1} s{}",
        vid,
        build_name(&exe),
        at(spoke),
        at(found),
        t0.elapsed().as_secs_f32(),
        if said.is_empty() { String::new() } else { format!(" (it said: {})", said.join(" | ")) }
    ));
    // (this run's file: not a part-file or a leftover of another; whatever else this run left, cleared)
    let mut found: Option<PathBuf> = None;
    let mine = format!("{}.", run);
    if let Ok(rd) = std::fs::read_dir(&tmp) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with(&mine) {
                continue;
            }
            if status.success() && found.is_none() && !name.ends_with(".part") && !name.ends_with(".ytdl") && !name.contains(".temp.") {
                found = Some(e.path());
            } else {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if !status.success() {
        return Err(meta_plain(last_line(&stderr), site_of(src)));
    }
    let path = found.ok_or_else(|| "yt-dlp finished but the file is missing".to_string())?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let bytes = std::fs::read(&path).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&path);
    if ext == "webm" || ext == "opus" || ext == "ogg" {
        return Err("Only Opus audio was offered - press UPDATE YT-DLP and try again".to_string());
    }
    bytes
}

// --------------------------------------------------------------- analysis
/// The loudness envelope, 50 values per second (0..255), for drawing the waveform, and a fine outline for zooming in: the lowest and highest sample of each
/// millisecond, scaled so the loudest moment reaches the edge.
/// The loudness envelope, the fine outline and the brightness (see `wave_data`).
pub type WaveData = (Vec<u8>, Vec<[i8; 2]>, Vec<u8>);

/// The song's shape: its loudness 50 times a second, the low and high of every millisecond, and how bright it sounds
/// 50 times a second (0 all bass, 255 all treble, stretched over the song's own range: the waveform's "coloured by
/// sound" drawing).
#[cfg(test)]
pub fn wave_data(bytes: Vec<u8>) -> Option<WaveData> {
    wave_data_shared(std::sync::Arc::new(bytes))
}

/// `wave_data` over a file other readers share.
pub fn wave_data_shared(bytes: std::sync::Arc<Vec<u8>>) -> Option<WaveData> {
    let src = SymSource::shared(bytes).ok()?;
    let ch = src.channels().max(1) as usize;
    let per = (src.sample_rate() / 50).max(1) as usize;
    let rate = src.sample_rate().max(1) as u64;
    let mut out = Vec::new();
    let mut fine: Vec<[i16; 2]> = Vec::new();
    let (mut peak, mut n, mut c) = (0i32, 0usize, 0usize);
    // (milliseconds counted from the frame number, so a 44.1 kHz song doesn't drift)
    let (mut lo, mut hi, mut frame) = (0i16, 0i16, 0u64);
    // the lows (under ~250 Hz), the middle and the highs (over ~2.5 kHz), from two one-pole low-passes on the mono mix
    let k = |hz: f32| 1.0 - (-2.0 * std::f32::consts::PI * hz / rate as f32).exp();
    let (k1, k2) = (k(250.0), k(2500.0));
    let (mut lp1, mut lp2, mut sum) = (0.0f32, 0.0f32, 0.0f32);
    let (mut el, mut em, mut eh) = (0.0f32, 0.0f32, 0.0f32);
    let mut tone_raw: Vec<f32> = Vec::new();
    for s in src {
        peak = peak.max((s as i32).abs());
        lo = lo.min(s);
        hi = hi.max(s);
        sum += s as f32;
        c += 1;
        if c == ch {
            c = 0;
            n += 1;
            frame += 1;
            let x = sum / ch as f32 / 32768.0;
            sum = 0.0;
            lp1 += k1 * (x - lp1);
            lp2 += k2 * (x - lp2);
            el += lp1 * lp1;
            em += (lp2 - lp1) * (lp2 - lp1);
            eh += (x - lp2) * (x - lp2);
            if frame * 1000 / rate > fine.len() as u64 {
                fine.push([lo, hi]);
                lo = 0;
                hi = 0;
            }
            if n == per {
                let v = (peak as f32 / 32768.0).clamp(0.0, 1.0).powf(0.6);
                out.push((v * 255.0) as u8);
                let (l, m, h) = (el.sqrt(), em.sqrt(), eh.sqrt());
                tone_raw.push(if l + m + h > 1e-4 { (0.5 * m + h) / (l + m + h) } else { -1.0 });
                (el, em, eh) = (0.0, 0.0, 0.0);
                peak = 0;
                n = 0;
            }
        }
    }
    if out.is_empty() {
        return None;
    }
    // (stretched from the song's 5th to 95th percentile, so every song uses the whole range; silence sits in the middle)
    let mut known: Vec<f32> = tone_raw.iter().copied().filter(|v| *v >= 0.0).collect();
    known.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f32| known.get(((known.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(0.0);
    let (t0, t1) = (at(0.05), at(0.95).max(at(0.05) + 1e-3));
    let tone: Vec<u8> = tone_raw.iter().map(|v| if *v < 0.0 { 128 } else { (((v - t0) / (t1 - t0)).clamp(0.0, 1.0) * 255.0) as u8 }).collect();
    let top = fine.iter().map(|p| (p[0] as i32).abs().max((p[1] as i32).abs())).max().unwrap_or(1).max(1) as f32;
    let scale = |v: i16| {
        let f = v as f32 / top;
        (f.signum() * f.abs().powf(0.8) * 127.0) as i8
    };
    Some((out, fine.into_iter().map(|p| [scale(p[0]), scale(p[1])]).collect(), tone))
}

/// Samples from `a` to `b` seconds of an encoded song (all of it with `b` at 0), with its channels and rate.
pub fn decode_span(bytes: Vec<u8>, a: f32, b: f32) -> Result<(Vec<i16>, u16, u32), String> {
    let mut src = SymSource::new(bytes)?;
    let (ch, rate) = (src.channels(), src.sample_rate());
    if a > 0.0 {
        src.try_seek(Duration::from_secs_f32(a)).map_err(|_| "can't seek in this file".to_string())?;
    }
    let data: Vec<i16> = if b > a { src.take(((b - a) * rate as f32) as usize * ch as usize).collect() } else { src.collect() };
    if data.is_empty() {
        return Err("nothing to export".to_string());
    }
    Ok((data, ch, rate))
}

/// The stems that are on, mixed, from `a` to `b` seconds (to the end with `b` at 0): stereo at 44.1 kHz.
pub fn mix_stems_span(data: &[Vec<i16>], on: crate::stems::On, a: f32, b: f32) -> Vec<i16> {
    let len = data.iter().map(|d| d.len()).max().unwrap_or(0);
    let s0 = ((a.max(0.0) * 44100.0) as usize * 2).min(len);
    let s1 = if b > a { ((b * 44100.0) as usize * 2).min(len) } else { len };
    (s0..s1.max(s0))
        .map(|i| {
            let v: i32 = (0..data.len()).filter(|k| on[*k]).map(|k| data[k].get(i).copied().unwrap_or(0) as i32).sum();
            v.within(i16::MIN as i32, i16::MAX as i32) as i16
        })
        .collect()
}

/// A 5 ms fade in and out, so a file cut from the middle of a song doesn't click at either end.
pub fn fade_ends(data: &mut [i16], ch: u16, rate: u32) {
    let ch = ch.max(1) as usize;
    let frames = data.len() / ch;
    let n = (rate as usize / 200).min(frames / 2);
    for f in 0..n {
        let g = f as f32 / n as f32;
        for c in 0..ch {
            for i in [f * ch + c, (frames - 1 - f) * ch + c] {
                data[i] = (data[i] as f32 * g) as i16;
            }
        }
    }
}

/// Write 16-bit samples as a WAV file.
// ------------------------------------------------------------ cover lookup
/// Covers for a song found online (Apple's free music search, no account), only when you ask (CHOOSE A COVER): its
/// album's when it names one, else the song's. Up to six web addresses of 600 pixel pictures, best match first.
pub fn cover_matches(api: &crate::api::Api, artist: &str, album: &str, title: &str) -> Result<Vec<String>, String> {
    let (what, entity) = if album.trim().is_empty() { (title, "song") } else { (album, "album") };
    let term = format!("{} {}", artist.trim(), what.trim());
    if term.trim().is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("https://itunes.apple.com/search?term={}&media=music&entity={}&limit=12", urlenc(term.trim()), entity);
    let b = api.fetch(&url)?;
    let v: serde_json::Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
    Ok(itunes_art(&v))
}

/// The pictures in an Apple music search's answer, made 600 pixels across, each once, at most six.
fn itunes_art(v: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in v["results"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let Some(u) = r["artworkUrl100"].as_str().filter(|u| u.starts_with("https://")) else { continue };
        let big = u.replace("100x100bb", "600x600bb");
        if !out.contains(&big) {
            out.push(big);
        }
        if out.len() == 6 {
            break;
        }
    }
    out
}

// ------------------------------------------------------------ tune lookup
/// Text for a web address (every byte but letters, digits and -_.~ as %XX).
pub fn urlenc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

/// What's known about a tune: its title, who wrote it, and the year it came out.
#[derive(Clone, Default, Debug)]
pub struct Work {
    pub title: String,
    /// "Cole Porter" or "Harry Warren, Mack Gordon (words)"; empty when none is found
    pub writers: String,
    /// the year it was written or first published (never a later recording's or a reissue's)
    pub year: String,
}

/// A title the way two spellings of it compare: letters and digits only ("So Near, So Far" = "so near so far").
pub fn title_key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// `title_key` without "(song)" and the like, and without a leading "The" or "A".
fn bare_title_key(s: &str) -> String {
    let mut t = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => t.push(c),
            _ => {}
        }
    }
    let low = t.trim().to_lowercase();
    let low = low.strip_prefix("the ").or_else(|| low.strip_prefix("a ")).unwrap_or(&low);
    title_key(low)
}

/// A composer as the standards list or an iReal link writes it, the way people read it: "Jimmy Van-Heusen" is
/// "Jimmy Van Heusen", a team of last names ("Raye-DePaul") is "Raye, DePaul", and with `last_first` (iReal's own
/// order, "Warren Harry") the two names are turned round.
pub fn tidy_composer(s: &str, last_first: bool) -> String {
    let s = s.trim();
    if !s.contains(' ') {
        return s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
    }
    let mut words: Vec<String> = s.split_whitespace().map(|w| w.replace('-', " ")).collect();
    let suffix = |w: &str| matches!(w.trim_end_matches('.').to_lowercase().as_str(), "ii" | "iii" | "jr" | "sr");
    if last_first && words.len() == 2 && !suffix(&words[1]) {
        words.swap(0, 1);
    }
    words.join(" ")
}

/// The words in names worth matching on ("Sonny Rollins Trio" -> sonny, rollins): four letters or more, no band words.
fn name_words(s: &str) -> Vec<String> {
    const SKIP: [&str; 9] = ["trio", "quartet", "quintet", "sextet", "band", "orchestra", "group", "with", "featuring"];
    s.split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_lowercase())
        .filter(|w| w.chars().count() >= 4 && !SKIP.contains(&w.as_str()))
        .collect()
}

/// A song as Wikidata has it (names already read from their own entries).
#[derive(Clone, Default, Debug)]
struct Song {
    label: String,
    about: String,
    composers: Vec<String>,
    lyricists: Vec<String>,
    performers: Vec<String>,
    year: String,
}

impl Song {
    /// "Harry Warren, Mack Gordon (words)": the composers, then whoever wrote only the words.
    fn writers(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for c in &self.composers {
            if !out.contains(c) {
                out.push(c.clone());
            }
        }
        for l in &self.lyricists {
            if !self.composers.contains(l) && !out.contains(&format!("{} (words)", l)) {
                out.push(format!("{} (words)", l));
            }
        }
        out.join(", ")
    }
}

/// The year a description starts with ("1960 composition by John Coltrane").
fn lead_year(about: &str) -> Option<String> {
    let y: String = about.chars().take_while(|c| c.is_ascii_digit()).collect();
    (y.len() == 4 && about[4..].starts_with(' ') && ("1600".."2100").contains(&y.as_str())).then_some(y)
}

/// Of the songs found, the one with this title that the hints point to: a writer's or a player's name in its
/// credits or its description. None when nothing points anywhere, since another song's details are worse than none.
fn pick_song<'a>(songs: &'a [Song], name: &str, hints: &[String]) -> Option<&'a Song> {
    let want = bare_title_key(name);
    let text = |s: &Song| {
        title_key(&format!("{} {} {} {}", s.about, s.composers.join(" "), s.lyricists.join(" "), s.performers.join(" ")))
    };
    let mut hit: Vec<&Song> = songs
        .iter()
        .filter(|s| bare_title_key(&s.label) == want)
        .filter(|s| {
            let t = text(s);
            hints.iter().any(|h| t.contains(h.as_str()))
        })
        .collect();
    // the fullest first (named writers, then a year); otherwise the search's order
    hit.sort_by_key(|s| (s.composers.is_empty() && s.lyricists.is_empty(), s.year.is_empty()));
    hit.first().copied()
}

/// A client for the lookups, and a GET that reads JSON.
fn json_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("Backline/0.7 (personal practice app)")
        .build()
        .map_err(|e| e.to_string())
}

/// Asked too often ("too many requests", or MusicBrainz's "unavailable"), it waits as long as it's told (a few
/// seconds at most) and asks again, twice.
fn get_json(client: &reqwest::blocking::Client, url: &str) -> Result<serde_json::Value, String> {
    crate::api::guard()?;
    let mut tries = 0;
    loop {
        let r = client.get(url).send().map_err(|e| e.to_string())?;
        let busy = matches!(r.status().as_u16(), 429 | 503);
        if busy && tries < 2 {
            tries += 1;
            let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(2).clamp(1, 5);
            std::thread::sleep(Duration::from_secs(wait));
            continue;
        }
        return r.error_for_status().map_err(|e| e.to_string())?.json::<serde_json::Value>().map_err(|e| e.to_string());
    }
}

/// The song in Wikidata (songs and compositions only) that the hints point to, with its writers and year.
fn wikidata_song(client: &reqwest::blocking::Client, name: &str, hints: &[String]) -> Result<Option<Work>, String> {
    const API: &str = "https://www.wikidata.org/w/api.php";
    if hints.is_empty() {
        return Ok(None);
    }
    let pause = || std::thread::sleep(Duration::from_millis(700));
    // song, musical work / composition
    let q = format!("{} haswbstatement:P31=Q7366|P31=Q105543609|P31=Q2188189|P31=Q207628", name);
    let v = get_json(client, &format!("{API}?action=query&list=search&srsearch={}&srlimit=10&format=json", urlenc(&q)))?;
    let ids: Vec<String> = v["query"]["search"]
        .as_array()
        .map(|a| a.iter().filter_map(|h| h["title"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return Ok(None);
    }
    pause();
    let e = get_json(
        client,
        &format!("{API}?action=wbgetentities&ids={}&props={}&languages=en&format=json", urlenc(&ids.join("|")), urlenc("claims|labels|descriptions")),
    )?;
    let items: Vec<&serde_json::Value> = ids.iter().filter_map(|id| e["entities"].get(id)).collect();
    let refs = |it: &serde_json::Value, p: &str| -> Vec<String> {
        it["claims"][p]
            .as_array()
            .map(|a| a.iter().filter_map(|c| c["mainsnak"]["datavalue"]["value"]["id"].as_str().map(String::from)).collect())
            .unwrap_or_default()
    };
    let years = |it: &serde_json::Value, p: &str| -> Vec<String> {
        it["claims"][p]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| c["mainsnak"]["datavalue"]["value"]["time"].as_str())
                    .filter(|t| t.starts_with('+') && t.len() >= 5)
                    .map(|t| t[1..5].to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    // everyone named, in one more request
    let mut people: Vec<String> = Vec::new();
    for &it in &items {
        for p in ["P86", "P676", "P175"] {
            for id in refs(it, p) {
                if !people.contains(&id) && people.len() < 50 {
                    people.push(id);
                }
            }
        }
    }
    let names = if people.is_empty() {
        serde_json::Value::Null
    } else {
        pause();
        get_json(client, &format!("{API}?action=wbgetentities&ids={}&props=labels&languages=en&format=json", urlenc(&people.join("|"))))?
    };
    let name_of = |id: &String| names["entities"][id]["labels"]["en"]["value"].as_str().map(String::from);
    let songs: Vec<Song> = items
        .iter()
        .map(|&it| {
            let about = it["descriptions"]["en"]["value"].as_str().unwrap_or("").to_string();
            let mut ys = years(it, "P577");
            if ys.is_empty() {
                ys = years(it, "P571");
            }
            ys.sort();
            Song {
                label: it["labels"]["en"]["value"].as_str().unwrap_or("").to_string(),
                composers: refs(it, "P86").iter().filter_map(name_of).collect(),
                lyricists: refs(it, "P676").iter().filter_map(name_of).collect(),
                performers: refs(it, "P175").iter().filter_map(name_of).collect(),
                year: ys.first().cloned().or_else(|| lead_year(&about)).unwrap_or_default(),
                about,
            }
        })
        .collect();
    Ok(pick_song(&songs, name, hints).map(|s| Work { title: s.label.clone(), writers: s.writers(), year: s.year.clone() }))
}

/// Who wrote a tune and when, from MusicBrainz (free, no key). With `artist` (someone who recorded it) the song is
/// found through that recording, so a title other songs share still finds the right one; without, only a title no
/// other song has. The year is the one given for the writing, else the recording's when it's the writer's own.
fn musicbrainz_work(client: &reqwest::blocking::Client, name: &str, artist: Option<&str>) -> Result<Work, String> {
    let get = |url: String| get_json(client, &url);
    let want = title_key(name);
    let pause = || std::thread::sleep(Duration::from_millis(1100)); // MusicBrainz asks for one request a second
    let artist = artist.map(str::trim).filter(|a| !a.is_empty());
    // through a recording by someone who played it: that recording's song
    let mut via: Option<(String, String)> = None; // (work id, the recording's year)
    if let Some(a) = artist {
        let q = format!("recording:\"{}\" AND artist:\"{}\"", name, a);
        let v = get(format!("https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=10", urlenc(&q)))?;
        let recs = v["recordings"].as_array().cloned().unwrap_or_default();
        let same: Vec<&serde_json::Value> = recs.iter().filter(|r| r["title"].as_str().is_some_and(|t| title_key(t) == want)).collect();
        // the year of their earliest release of it (later ones are reissues and compilations)
        let year = same
            .iter()
            .filter_map(|r| r["first-release-date"].as_str().filter(|d| d.len() >= 4).map(|d| d[..4].to_string()))
            .min()
            .unwrap_or_default();
        for r in same.iter().take(3) {
            let Some(rid) = r["id"].as_str() else { continue };
            pause();
            let rv = get(format!("https://musicbrainz.org/ws/2/recording/{}?inc=work-rels&fmt=json", rid))?;
            let work = rv["relations"].as_array().and_then(|a| a.iter().find_map(|x| x["work"]["id"].as_str().map(String::from)));
            if let Some(w) = work {
                via = Some((w, year.clone()));
                break;
            }
        }
        // their recording is there but not tied to a song: better nothing than another song's details
        if via.is_none() && !same.is_empty() {
            return Ok(Work { title: name.to_string(), ..Default::default() });
        }
        pause();
    }
    let (id, rec_year) = match via {
        Some(v) => v,
        None => {
            let q = format!("work:\"{}\"", name);
            let v = get(format!("https://musicbrainz.org/ws/2/work/?query={}&fmt=json&limit=10", urlenc(&q)))?;
            let works = v["works"].as_array().cloned().unwrap_or_default();
            let same: Vec<&serde_json::Value> = works.iter().filter(|w| w["title"].as_str().is_some_and(|t| title_key(t) == want)).collect();
            match same.len() {
                0 => return Err("no song with that title".to_string()),
                1 => (same[0]["id"].as_str().ok_or_else(|| "no work id".to_string())?.to_string(), String::new()),
                _ => return Err("several songs have that title".to_string()),
            }
        }
    };
    pause();
    let w = get(format!("https://musicbrainz.org/ws/2/work/{}?inc=artist-rels&fmt=json", id))?;
    let mut writers: Vec<String> = Vec::new();
    let mut years: Vec<String> = Vec::new();
    for r in w["relations"].as_array().cloned().unwrap_or_default() {
        let t = r["type"].as_str().unwrap_or("");
        if t == "composer" || t == "writer" || t == "lyricist" {
            if let Some(n) = r["artist"]["name"].as_str() {
                // someone who wrote the music and the words is named once
                let tag = if t == "lyricist" { format!("{} (words)", n) } else { n.to_string() };
                let music_too = t == "lyricist" && writers.iter().any(|w| w == n);
                if !writers.contains(&tag) && !music_too {
                    if t != "lyricist" {
                        writers.retain(|w| *w != format!("{} (words)", n));
                    }
                    writers.push(tag);
                }
            }
            if let Some(y) = r["begin"].as_str().filter(|y| y.len() >= 4) {
                years.push(y[..4].to_string());
            }
        }
    }
    // no year for the writing: the recording's, only when it's the writer's own (anyone else's came later)
    if years.is_empty() && !rec_year.is_empty() {
        let own = artist.map(name_words).unwrap_or_default();
        if writers.iter().any(|w| own.iter().any(|x| title_key(w).contains(x.as_str()))) {
            years.push(rec_year);
        }
    }
    years.sort();
    let title = w["title"].as_str().unwrap_or(name).to_string();
    Ok(Work { title, writers: writers.join(", "), year: years.first().cloned().unwrap_or_default() })
}

/// Who wrote a tune and when it came out. Wikidata first: it has the composer, the lyricist and the year a
/// song came out for most standards, and the song is picked by a name it should carry (the writer in the jazz
/// standards list, or the player of your recording). Then MusicBrainz, through your recording. The standards
/// list's composer covers what neither knows. A year stays empty rather than being a later recording's.
pub fn lookup_work(name: &str, artist: Option<&str>) -> Result<Work, String> {
    let client = json_client()?;
    let listed = listed_composer(name);
    let mut hints: Vec<String> = Vec::new();
    for n in listed.iter().map(String::as_str).chain(artist) {
        hints.extend(name_words(n));
    }
    // the standards list's writer, when the other answer isn't plainly the same people
    let agrees = |writers: &str| listed.as_ref().is_none_or(|l| name_words(l).iter().any(|x| title_key(writers).contains(x.as_str())));
    if let Ok(Some(mut w)) = wikidata_song(&client, name, &hints) {
        if w.writers.is_empty() {
            w.writers = listed.clone().unwrap_or_default();
        }
        if w.year.is_empty() || w.writers.is_empty() {
            if let Ok(m) = musicbrainz_work(&client, name, artist) {
                if !m.writers.is_empty() && agrees(&m.writers) {
                    if w.writers.is_empty() {
                        w.writers = m.writers;
                    }
                    if w.year.is_empty() {
                        w.year = m.year;
                    }
                }
            }
        }
        return Ok(w);
    }
    match musicbrainz_work(&client, name, artist) {
        Ok(m) if !m.writers.is_empty() && agrees(&m.writers) => Ok(m),
        Ok(m) => Ok(Work { title: m.title, writers: listed.clone().unwrap_or_default(), year: String::new() }),
        Err(_) if listed.is_some() => Ok(Work { title: name.to_string(), writers: listed.unwrap_or_default(), year: String::new() }),
        Err(e) => Err(e),
    }
}

/// The open Jazz Standards data (about 1,300 songs), downloaded once and kept next to the other app data.
fn standards() -> Result<Vec<serde_json::Value>, String> {
    let path = crate::api::config_dir().join("charts.json");
    if !path.exists() {
        crate::api::guard()?;
        let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(40)).build().map_err(|e| e.to_string())?;
        let body = client
            .get("https://raw.githubusercontent.com/mikeoliphant/JazzStandards/main/JazzStandards.json")
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.text())
            .map_err(|e| format!("couldn't reach the chart list ({})", e))?;
        let _ = std::fs::create_dir_all(crate::api::config_dir());
        std::fs::write(&path, body).map_err(|e| e.to_string())?;
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.to_string()
    })
}

/// Who the standards list says wrote a tune with exactly this title.
fn listed_composer(name: &str) -> Option<String> {
    let list = standards().ok()?;
    let want = bare_title_key(name);
    let song = list.iter().find(|v| v["Title"].as_str().is_some_and(|t| bare_title_key(t) == want))?;
    Some(tidy_composer(song["Composer"].as_str()?, false)).filter(|c| !c.is_empty())
}

/// Chord changes for a tune from the open Jazz Standards data (about 1,300 songs).
/// The file is downloaded once and kept next to the other app data. On a miss the error
/// carries the closest titles, for "did you mean" buttons.
pub fn find_chart(name: &str) -> Result<(String, String, String), (String, Vec<String>)> {
    let list = standards().map_err(|e| (e, Vec::new()))?;
    match crate::chart::find_standard(&list, name) {
        Some(song) => crate::chart::from_standard(song)
            .map(|(chart, key, composer)| (chart, key, tidy_composer(&composer, false)))
            .ok_or_else(|| ("that chart has no chords".to_string(), Vec::new())),
        None => Err(("not in the free chart list (jazz standards only)".to_string(), crate::chart::suggest(&list, name, 5))),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tiktok_and_instagram_links_are_known_and_tidied() {
        use super::social_link;
        assert_eq!(
            social_link("  https://www.tiktok.com/@someone/video/7412345678901234567?is_from_webapp=1&sender_device=pc  ").as_deref(),
            Some("https://www.tiktok.com/@someone/video/7412345678901234567")
        );
        assert_eq!(social_link("https://vm.tiktok.com/ZMabc123/").as_deref(), Some("https://vm.tiktok.com/ZMabc123"));
        assert_eq!(social_link("https://www.tiktok.com/t/ZT8abcd/").as_deref(), Some("https://www.tiktok.com/t/ZT8abcd"));
        assert_eq!(social_link("https://www.instagram.com/reel/Chunk8-jurw/?igsh=MWQ1ZGUxMzBkMA==").as_deref(), Some("https://www.instagram.com/reel/Chunk8-jurw"));
        assert_eq!(social_link("instagram.com/p/Bs3mZiNhJl4").as_deref(), Some("https://instagram.com/p/Bs3mZiNhJl4"));
        assert_eq!(social_link("https://www.instagram.com/someone/reel/Abc123/").as_deref(), Some("https://www.instagram.com/someone/reel/Abc123"));
        // Instagram's share link (2026-12)
        assert_eq!(social_link("https://www.instagram.com/share/ExDxeBrLj").as_deref(), Some("https://www.instagram.com/share/ExDxeBrLj"));
        assert_eq!(social_link("https://www.instagram.com/share/reel/BAxyz?igsh=abc").as_deref(), Some("https://www.instagram.com/share/reel/BAxyz"));
        // a link in a shape not known yet: followed to its post, not a profile's
        assert_eq!(super::social_unknown("https://www.instagram.com/sh/AbC123?x=1").as_deref(), Some("https://www.instagram.com/sh/AbC123"));
        assert_eq!(super::social_unknown("https://m.facebook.com/x/y/").as_deref(), Some("https://m.facebook.com/x/y"));
        for no in ["https://www.instagram.com/someone/", "https://www.instagram.com/reel/Abc123", "https://youtube.com/a/b", "https://notinstagram.com/a/b", "instagram.com"] {
            assert_eq!(super::social_unknown(no), None, "{}", no);
        }
        // a profile, YouTube, words: not a post
        for no in ["https://www.instagram.com/someone/", "https://www.tiktok.com/@someone", "https://youtu.be/dQw4w9WgXcQ", "reel guitar", ""] {
            assert_eq!(social_link(no), None, "{}", no);
        }
        assert_eq!(super::site_of("https://www.tiktok.com/@a/video/1"), "TikTok");
        assert_eq!(super::site_of("https://www.instagram.com/reel/x"), "Instagram");
        assert_eq!(super::site_of("https://soundcloud.com/a/b"), "SoundCloud");
        assert_eq!(super::site_of("dQw4w9WgXcQ"), "YouTube");
    }

    #[test]
    fn facebook_links_are_known_and_tidied() {
        use super::{site_of, social_k, social_link};
        let fb = |s: &str| social_link(s);
        // the share link from the app, with its trackers
        assert_eq!(fb("https://www.facebook.com/share/v/1FGwa3JV5K/?mibextid=wwXIfr").as_deref(), Some("https://www.facebook.com/share/v/1FGwa3JV5K"));
        assert_eq!(fb("https://www.facebook.com/share/r/15abcDEF/").as_deref(), Some("https://www.facebook.com/share/r/15abcDEF"));
        // what yt-dlp says the video is (m., and its _rdr): one address
        assert_eq!(fb("https://m.facebook.com/watch/?v=943540425459705&_rdr").as_deref(), Some("https://www.facebook.com/watch/?v=943540425459705"));
        assert_eq!(fb("https://www.facebook.com/watch?v=943540425459705&ref=sharing").as_deref(), Some("https://www.facebook.com/watch/?v=943540425459705"));
        assert_eq!(fb("https://www.facebook.com/reel/1234567890/?s=fb_shorts_tab").as_deref(), Some("https://www.facebook.com/reel/1234567890"));
        assert_eq!(fb("https://web.facebook.com/SomePage/videos/987654321/").as_deref(), Some("https://www.facebook.com/SomePage/videos/987654321"));
        assert_eq!(fb("https://fb.watch/abCD12/?mibextid=x").as_deref(), Some("https://fb.watch/abCD12"));
        // a profile, a page, the feed, a watch link without its video: not a post
        for no in ["https://www.facebook.com/someone", "https://www.facebook.com/", "https://www.facebook.com/watch/", "https://www.facebook.com/watch/?v=abc", "https://fb.watch/"] {
            assert_eq!(fb(no), None, "{}", no);
        }
        assert_eq!(site_of("https://www.facebook.com/watch/?v=1"), "Facebook");
        assert_eq!(site_of("https://fb.watch/abCD12"), "Facebook");
        assert_eq!([social_k("https://www.instagram.com/reel/x"), social_k("https://www.tiktok.com/t/x"), social_k("https://fb.watch/x")], [0, 1, 2]);
    }

    #[test]
    fn a_posts_name_comes_from_its_caption() {
        use super::social_title;
        let v = serde_json::json!({"description": "Tag 1 Friend reverse this Video \u{1F929}\u{1F631} @skyandtami  are the Best #patrox #viral\nmore", "title": "x"});
        assert_eq!(social_title(&v, "TikTok", "patrox"), "Tag 1 Friend reverse this Video are the Best");
        let v = serde_json::json!({"description": "\u{201C}Gingerton\u{201D}\n\n@august loves dressing up", "title": "Video by instagram"});
        assert_eq!(social_title(&v, "Instagram", "Instagram"), "\u{201C}Gingerton\u{201D}");
        // emoji gone, no space left before a comma
        let v = serde_json::json!({"description": "RAIN \u{2614}\u{FE0F} PAIN \u{1F915}\u{1F912}, COLD \u{1F328}\u{FE0F}NOTHING IS STOPPING THE WORK..", "title": "Video by x"});
        assert_eq!(social_title(&v, "Instagram", "x"), "RAIN PAIN, COLD NOTHING IS STOPPING THE WORK..");
        // nothing but tags: who posted it
        let v = serde_json::json!({"description": "#guitar #jazz \u{1F3B8}", "title": "Video by someone"});
        assert_eq!(social_title(&v, "Instagram", "someone"), "Instagram by someone");
        // Facebook's title, without its counts and who posted it (when there's no caption)
        let v = serde_json::json!({"title": "5.2K views \u{00B7} 105 reactions | Just some practicing session | Misha Mendelenko"});
        assert_eq!(social_title(&v, "Facebook", "Misha Mendelenko"), "Just some practicing session");
        let long = "word ".repeat(30);
        let v = serde_json::json!({"description": long});
        let t = social_title(&v, "TikTok", "a");
        assert!(t.ends_with("...") && t.chars().count() <= 75, "{}", t);
    }

    #[test]
    fn explorer_is_given_the_path_in_quotes() {
        assert_eq!(super::explorer_select("D:/Music/My Song (live).mp3"), r#"/select,"D:\Music\My Song (live).mp3""#);
        assert_eq!(super::explorer_select(r"\\?\C:\Users\me\a b.wav"), r#"/select,"C:\Users\me\a b.wav""#);
    }

    /// QuickJS fetched (its SHA-256 checked) and YouTube's challenges answered with it; yt-dlp's newest release read
    /// (run by hand: BACKLINE_HOME with yt-dlp in its bin folder).
    #[test]
    #[ignore]
    fn youtube_challenges_answered_with_quickjs() {
        assert!(js_on(), "QuickJS in place");
        assert!(qjs_path().is_file());
        let t0 = Instant::now();
        let b = yt_fetch_once("BfgUj860hG8").expect("fetched");
        assert!(b.len() > 1_000_000);
        let log = std::fs::read_to_string(crate::api::config_dir().join("log.txt")).unwrap();
        println!("FETCHED {} bytes in {:.1} s; {}", b.len(), t0.elapsed().as_secs_f32(), log.lines().rev().find(|l| l.contains("youtube BfgUj860hG8")).unwrap_or(""));
        let newest = newest_ytdlp().expect("newest yt-dlp");
        println!("NEWEST yt-dlp {}, have {:?}", newest, ytdlp_version(&ytdlp_dir().join(exe_name())));
        // an older yt-dlp brought up to date in the background
        let _ = std::fs::remove_file(ytdlp_dir().join(".checked"));
        keep_ytdlp_current();
        let t0 = Instant::now();
        // (yt-dlp started alongside, as a song fetched meanwhile would: the update goes in all the same)
        let busy = std::process::Command::new(ytdlp_dir().join(exe_name())).arg("--version").spawn();
        let said = |l: &&str| l.contains("yt-dlp brought up to date") || l.contains("couldn't bring");
        let line = loop {
            let log = std::fs::read_to_string(crate::api::config_dir().join("log.txt")).unwrap_or_default();
            if let Some(l) = log.lines().rev().take(5).find(said) {
                break l.to_string();
            }
            assert!(t0.elapsed() < Duration::from_secs(120), "nothing logged");
            std::thread::sleep(Duration::from_millis(500));
        };
        let _ = busy.map(|mut c| c.wait());
        println!("UPDATED in {:.1} s: {}", t0.elapsed().as_secs_f32(), line);
        assert_eq!(ytdlp_version(&ytdlp_dir().join(exe_name())), Some(newest));
        assert!(ytdlp_dir().join(".checked").is_file());
    }

    /// Deno fetched (the zip's SHA-256 checked, Deno taken out) and YouTube's challenges answered with it (run by hand:
    /// BACKLINE_HOME with yt-dlp in its bin folder).
    #[test]
    #[ignore]
    fn youtube_challenges_answered_with_deno() {
        let t0 = Instant::now();
        let p = deno_download().expect("Deno fetched");
        println!("DENO in {:.1} s: {}", t0.elapsed().as_secs_f32(), p.display());
        assert!(js_on() && JS.load(std::sync::atomic::Ordering::Relaxed) == 2, "Deno answers");
        let t0 = Instant::now();
        let b = yt_fetch_once("BfgUj860hG8").expect("fetched");
        assert!(b.len() > 1_000_000);
        let log = std::fs::read_to_string(crate::api::config_dir().join("log.txt")).unwrap();
        println!("FETCHED {} bytes in {:.1} s; {}", b.len(), t0.elapsed().as_secs_f32(), log.lines().rev().find(|l| l.contains("youtube BfgUj860hG8")).unwrap_or(""));
    }

    /// Fetching a YouTube song logs how long each part took (run by hand: BACKLINE_HOME with yt-dlp in its bin folder).
    #[test]
    #[ignore]
    fn yt_fetch_logs_how_long_each_part_took() {
        let b = yt_fetch("aqz-KE-bpKQ").expect("fetched");
        assert!(b.len() > 1_000_000);
        let log = std::fs::read_to_string(crate::api::config_dir().join("log.txt")).unwrap();
        let line = log.lines().rev().find(|l| l.contains("youtube aqz-KE-bpKQ")).unwrap().to_string();
        println!("LOGGED {}", line);
        assert!(line.contains("found the audio after") && line.contains("done after"));
    }

    /// Two runs for one clip at once each get the whole clip, the same bytes (they once wrote into one file and left
    /// a damaged copy). Run by hand: BACKLINE_HOME with yt-dlp in its bin folder.
    #[test]
    #[ignore]
    fn two_runs_for_one_clip_at_once() {
        let runs: Vec<_> = (0..2).map(|_| std::thread::spawn(|| yt_fetch("aqz-KE-bpKQ").expect("fetched"))).collect();
        let got: Vec<Vec<u8>> = runs.into_iter().map(|r| r.join().unwrap()).collect();
        assert!(got[0].len() > 1_000_000);
        assert!(got[0] == got[1], "{} and {} bytes", got[0].len(), got[1].len());
        let mut s = SymSource::new(got[0].clone()).unwrap();
        while s.next().is_some() {}
        assert_eq!(s.bad, 0);
    }

    use super::*;

    #[test]
    fn itunes_pictures_come_big_and_once() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"results":[{"artworkUrl100":"https://is1.mzstatic.com/a/100x100bb.jpg"},{"artworkUrl100":"https://is1.mzstatic.com/a/100x100bb.jpg"},{"artworkUrl100":"http://x/100x100bb.jpg"},{}]}"#,
        )
        .unwrap();
        assert_eq!(itunes_art(&v), vec!["https://is1.mzstatic.com/a/600x600bb.jpg".to_string()]);
    }

    #[test]
    fn fine_wave_shows_each_attack() {
        // one second of stereo silence with a short note starting at half a second
        let n = 44100usize;
        let mut data = Vec::new();
        for i in 0..n {
            let t = i as f32 / 44100.0;
            let v = if (0.5..0.52).contains(&t) { (16000.0 * (t * 440.0 * std::f32::consts::TAU).sin()) as i16 } else { 0 };
            data.extend_from_slice(&v.to_le_bytes());
            data.extend_from_slice(&v.to_le_bytes());
        }
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        for v in [16u32] { wav.extend_from_slice(&v.to_le_bytes()); }
        for v in [1u16, 2] { wav.extend_from_slice(&v.to_le_bytes()); }
        for v in [44100u32, 44100 * 4] { wav.extend_from_slice(&v.to_le_bytes()); }
        for v in [4u16, 16] { wav.extend_from_slice(&v.to_le_bytes()); }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        let (coarse, fine, tone) = wave_data(wav).expect("a wave");
        assert_eq!(coarse.len(), 50);
        assert_eq!(tone.len(), 50);
        assert_eq!(fine.len(), 1000);
        // silent before, full height during the note, silent again after
        assert_eq!(fine[400], [0, 0]);
        let (lo, hi) = fine[502..510].iter().fold((0, 0), |(l, h), p| (p[0].min(l), p[1].max(h)));
        assert!(hi >= 120 && lo <= -120, "{} {}", lo, hi);
        assert_eq!(fine[600], [0, 0]);
    }

    #[test]
    fn youtube_ids_from_any_link() {
        let id = Some("dQw4w9WgXcQ".to_string());
        for link in [
            "dQw4w9WgXcQ",
            "  dQw4w9WgXcQ  ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?list=PL123&v=dQw4w9WgXcQ&t=42s",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ",
        ] {
            assert_eq!(yt_video_id(link), id, "{}", link);
        }
        for bad in ["", "hello", "https://www.youtube.com/watch?v=short", "https://example.com/x", "dQw4w9WgXc!"] {
            assert_eq!(yt_video_id(bad), None, "{}", bad);
        }
    }

    #[test]
    fn playlist_links_and_names() {
        assert!(is_yt_list("https://www.youtube.com/playlist?list=PLabc"));
        // a video played from a playlist reads the whole playlist
        let v = "https://www.youtube.com/watch?v=YYC5enmW69o&list=PLVbKYLGZgn8GIHg6A-3tW-v06arFGWdXy";
        assert!(is_yt_list(v));
        assert_eq!(yt_list_url(v), "https://www.youtube.com/playlist?list=PLVbKYLGZgn8GIHg6A-3tW-v06arFGWdXy");
        assert!(is_yt_list("https://www.youtube.com/watch?list=PLabc&v=dQw4w9WgXcQ&t=42s"));
        // ...but one played from a Mix (made up by YouTube around it) is that one video
        assert!(!is_yt_list("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ&start_radio=1"));
        assert!(is_yt_list("https://www.youtube.com/playlist?list=RDCLAK5uy_abc"));
        assert!(!is_yt_list("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(!is_yt_list("https://www.youtube.com/watch?v=dQw4w9WgXcQ&playlist=x"));
        assert_eq!(list_name("https://soundcloud.com/someone/sets/my-cool_mix?si=1"), "My Cool Mix");
        assert_eq!(list_name("https://soundcloud.com/someone/sets/late-night/"), "Late Night");
        assert_eq!(list_name("https://soundcloud.com/---"), "Playlist");
    }

    #[test]
    fn soundcloud_names_from_the_link() {
        assert_eq!(
            slug_meta("https://soundcloud.com/some-artist/cool-track?in=x"),
            Some(("Some Artist".to_string(), "Cool Track".to_string()))
        );
        assert_eq!(slug_meta("https://m.soundcloud.com/a/b"), Some(("A".to_string(), "B".to_string())));
        // playlists, likes and API links are not a single track
        assert_eq!(slug_meta("https://soundcloud.com/someone/sets/a-mix"), None);
        assert_eq!(slug_meta("https://soundcloud.com/someone/likes"), None);
        assert_eq!(slug_meta("https://api.soundcloud.com/tracks/1"), None);
        assert_eq!(slug_meta("https://youtube.com/a/b"), None);
        assert_eq!(slug_meta("https://soundcloud.com/only-artist"), None);
    }

    #[test]
    fn soundcloud_listing() {
        let lines = concat!(
            r#"{"url": "https://soundcloud.com/dj-x/first-song", "duration": 200.5}"#,
            "\n",
            r#"{"webpage_url": "https://soundcloud.com/dj-x/second", "title": "Real Title", "uploader": "DJ X", "thumbnail": "http://t"}"#,
            "\n",
            "not json\n",
            r#"{"url": "https://soundcloud.com/dj-x/first-song"}"#,
            "\n",
            r#"{"url": "https://youtube.com/watch?v=1"}"#,
        );
        let e = parse_entries(lines.as_bytes());
        assert_eq!(e.len(), 2, "duplicates, junk and other sites are skipped");
        // no title in a quick listing: borrowed from the link
        assert_eq!((e[0].title.as_str(), e[0].artist.as_str(), e[0].dur), ("First Song", "Dj X", 200.5));
        assert_eq!((e[1].title.as_str(), e[1].artist.as_str(), e[1].cover.as_str()), ("Real Title", "DJ X", "http://t"));
        assert_eq!(e[0].id, hash_id("yt:https://soundcloud.com/dj-x/first-song"));
    }

    #[test]
    fn download_names() {
        assert_eq!(media_url("dQw4w9WgXcQ"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(media_url("https://soundcloud.com/a/b"), "https://soundcloud.com/a/b");
        assert_eq!(file_stem("dQw4w9WgXcQ"), "dQw4w9WgXcQ");
        let s = file_stem("https://soundcloud.com/a/b");
        assert!(s.starts_with("sc") && s[2..].chars().all(|c| c.is_ascii_digit()), "{}", s);
        assert_eq!(last_line(b"line one\nERROR: it broke\n\n  "), "it broke");
        assert_eq!(last_line(b""), "unknown error");
    }

    #[test]
    fn sound_in_pieces_has_its_length() {
        // (a 3 s tone kept as Instagram's sound is without ffmpeg: in pieces, its header saying 0)
        let secs = bytes_duration(include_bytes!("testdata/frag.m4a").to_vec());
        assert!((secs - 3.0).abs() < 0.1, "{}", secs);
    }

    #[test]
    fn audio_files() {
        assert!(is_audio(Path::new("a/b/song.FLAC")));
        assert!(is_audio(Path::new("x.m4a")));
        assert!(!is_audio(Path::new("cover.jpg")));
        assert!(!is_audio(Path::new("noext")));
    }
}

#[cfg(test)]
mod playlist_file_tests {
    use super::*;

    #[test]
    fn reads_m3u_and_pls() {
        let dir = std::env::temp_dir().join("backline_pl_test");
        let _ = std::fs::create_dir_all(dir.join("sub"));
        std::fs::write(dir.join("one.mp3"), b"x").unwrap();
        std::fs::write(dir.join("sub").join("two song.flac"), b"x").unwrap();
        let abs = dir.join("one.mp3");
        let m3u = format!(
            "#EXTM3U
#EXTINF:123,One
one.mp3
sub/two%20song.flac
file:///{}
missing.mp3
notes.txt
",
            abs.to_string_lossy().replace('\\', "/")
        );
        std::fs::write(dir.join("set.m3u"), m3u).unwrap();
        let (name, songs) = read_playlist_file(&dir.join("set.m3u")).unwrap();
        assert_eq!(name, "set");
        assert_eq!(songs.len(), 3, "{:?}", songs);
        assert!(songs[1].ends_with("two song.flac"));
        std::fs::write(
            dir.join("gig.pls"),
            "[playlist]
File1=one.mp3
Title1=One
NumberOfEntries=1
",
        )
        .unwrap();
        let (name, songs) = read_playlist_file(&dir.join("gig.pls")).unwrap();
        assert_eq!((name.as_str(), songs.len()), ("gig", 1));
        assert!(is_playlist_file(Path::new("a.M3U8")) && !is_playlist_file(Path::new("a.mp3")));
    }

    /// A playlist as Apple's Music app saves it on a Mac (File > Library > Export Playlist): lines ending in CR alone,
    /// full paths; and file links with escapes, a real % in a name.
    #[test]
    fn reads_mac_music_playlists() {
        let dir = std::env::temp_dir().join("backline_pl_mac");
        let _ = std::fs::create_dir_all(&dir);
        for f in ["Só Danço Samba.m4a", "100% Blues.mp3", "Night Train.mp3"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let full = |f: &str| dir.join(f).to_string_lossy().replace('\\', "/");
        let link = |f: &str| {
            let p = full(f).replace(' ', "%20");
            if p.starts_with('/') { format!("file://{}", p) } else { format!("file:///{}", p) }
        };
        let text = format!(
            "#EXTM3U\r#EXTINF:211,Só Danço Samba - Stan Getz\r{}\r#EXTINF:180,100% Blues - Someone\r{}\r{}\r",
            full("Só Danço Samba.m4a"),
            full("100% Blues.mp3"),
            link("Night Train.mp3")
        );
        std::fs::write(dir.join("Bossa.m3u"), text).unwrap();
        let (name, songs) = read_playlist_file(&dir.join("Bossa.m3u")).unwrap();
        assert_eq!(name, "Bossa");
        assert_eq!(songs.len(), 3, "{:?}", songs);
        assert!(songs[0].ends_with("Só Danço Samba.m4a") && songs[1].ends_with("100% Blues.mp3") && songs[2].ends_with("Night Train.mp3"));
    }
}

/// Checks that need the internet and a real machine - run by the Mac test on GitHub (`-- --ignored smoke`).
#[cfg(test)]
mod smoke {
    use super::*;

    #[test]
    #[ignore]
    fn smoke_ytdlp_downloads_starts_fast_and_reads_a_playlist() {
        let exe = ytdlp_download().expect("yt-dlp download");
        println!("yt-dlp at {}", exe.display());
        // a second start is the one you wait for every time: it must be quick
        let _ = command(&exe).arg("--version").output();
        let t0 = std::time::Instant::now();
        let out = command(&exe).arg("--version").output().expect("yt-dlp runs");
        let secs = t0.elapsed().as_secs_f32();
        println!("yt-dlp {} started in {:.2} s", String::from_utf8_lossy(&out.stdout).trim(), secs);
        assert!(out.status.success(), "yt-dlp --version failed");
        assert!(secs < 3.0, "yt-dlp takes {:.1} s to start", secs);
        // a playlist (YouTube may turn a cloud machine away: reported, not failed)
        let t0 = std::time::Instant::now();
        match yt_list("https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI") {
            Ok((name, list)) => println!("playlist '{}': {} videos in {:.1} s", name, list.len(), t0.elapsed().as_secs_f32()),
            Err(e) => println!("playlist not read here: {}", e),
        }
    }
}

#[cfg(test)]
mod details_tests {
    use super::*;

    #[test]
    fn a_video_added_by_link_is_named_from_youtubes_oembed() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"title":"Thomas Pridgen w/ Brad Miller playing \u201cKim's Request\u201d","author_name":"Wes Montgomery - Topic","thumbnail_url":"https://i.ytimg.com/vi/YYbleVQsKmE/hqdefault.jpg"}"#,
        )
        .unwrap();
        let e = oembed_ext("YYbleVQsKmE", &v).unwrap();
        assert_eq!((e.title.as_str(), e.artist.as_str(), e.src.as_str()), ("Thomas Pridgen w/ Brad Miller playing \u{201c}Kim's Request\u{201d}", "Wes Montgomery", "YYbleVQsKmE"));
        assert_eq!((e.dur, e.id), (0.0, hash_id("yt:YYbleVQsKmE")));
        assert!(oembed_ext("x", &serde_json::json!({"title": " "})).is_none());
    }

    #[test]
    fn youtube_turning_a_run_away_is_tried_again_and_said_plainly() {
        let bot = "ERROR: [youtube] BfgUj860hG8: Sign in to confirm you\u{2019}re not a bot. This helps protect our community.";
        let gone = "ERROR: unable to download video data: HTTP Error 403: Forbidden";
        assert!(turned_away(bot) && turned_away(gone));
        assert!(!turned_away("ERROR: [youtube] abc: Video unavailable"));
        assert!(yt_plain("YouTube", bot.to_string()).starts_with("YouTube wants to check"));
        assert!(yt_plain("YouTube", gone.to_string()).starts_with("YouTube turned the download away"));
        assert_eq!(yt_plain("SoundCloud", gone.to_string()), gone);
        assert_eq!(yt_plain("YouTube", "Video unavailable".to_string()), "Video unavailable");
        assert!(newer("2026.12.06", "2026.11.23") && newer("2026.12.06.123456", "2026.12.06") && newer("2027.01.02", "2026.12.31"));
        assert!(!newer("2026.11.23", "2026.11.23") && !newer("2026.10.26", "2026.11.23"));
    }

    #[test]
    fn composers_read_the_way_people_write_them() {
        assert_eq!(tidy_composer("Jimmy Van-Heusen", false), "Jimmy Van Heusen");
        assert_eq!(tidy_composer("Raye-DePaul", false), "Raye, DePaul");
        assert_eq!(tidy_composer("Antonio-Carlos Jobim", false), "Antonio Carlos Jobim");
        assert_eq!(tidy_composer("Traditional", false), "Traditional");
        // iReal's own order, last name first
        assert_eq!(tidy_composer("Warren Harry", true), "Harry Warren");
        assert_eq!(tidy_composer("Van-Heusen Jimmy", true), "Jimmy Van Heusen");
        assert_eq!(tidy_composer("Rodgers-Hammerstein II", true), "Rodgers Hammerstein II");
    }

    #[test]
    fn titles_match_whatever_the_punctuation() {
        assert_eq!(title_key("So Near, So Far"), title_key("so near so far"));
        assert_eq!(bare_title_key("Cherokee (song)"), "cherokee");
        assert_eq!(bare_title_key("The Song Is You"), bare_title_key("Song Is You"));
        assert_eq!(lead_year("1960 composition by John Coltrane").as_deref(), Some("1960"));
        assert_eq!(lead_year("song by Gomez"), None);
        assert_eq!(lead_year("19605 things"), None);
    }

    fn song(label: &str, about: &str, composers: &[&str], year: &str) -> Song {
        Song {
            label: label.into(),
            about: about.into(),
            composers: composers.iter().map(|c| c.to_string()).collect(),
            year: year.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_song_the_names_point_to_is_picked() {
        let found = vec![
            song("Countdown", "2013 song by Hardwell and MAKJ", &[], "2013"),
            song("Countdown", "1960 composition by John Coltrane", &[], "1960"),
            song("The Final Countdown", "song by Europe", &["Joey Tempest"], "1986"),
        ];
        assert_eq!(pick_song(&found, "Countdown", &name_words("John Coltrane")).map(|s| s.year.as_str()), Some("1960"));
        // a song of the same name by other people is no answer
        let gomez = vec![song("See the World", "song by Gomez", &["Ian Ball", "Tom Gray"], "2006")];
        assert!(pick_song(&gomez, "See The World", &name_words("Pat Metheny")).is_none());
        // the original over a later version of it
        let mut first = song("There Will Never Be Another You", "original song", &["Harry Warren"], "1942");
        first.performers = vec!["Chet Baker".into()];
        let found = vec![song("There Will Never Be Another You", "1978 live album by Sonny Rollins", &[], "1978"), first];
        let hints: Vec<String> = name_words("Harry Warren").into_iter().chain(name_words("Sonny Rollins")).collect();
        assert_eq!(pick_song(&found, "There Will Never Be Another You", &hints).map(|s| s.year.as_str()), Some("1942"));
    }

    #[test]
    fn writers_name_the_words_apart() {
        let mut s = song("There Will Never Be Another You", "", &["Harry Warren"], "1942");
        s.lyricists = vec!["Mack Gordon".into()];
        assert_eq!(s.writers(), "Harry Warren, Mack Gordon (words)");
        let mut c = song("Corcovado", "", &["Antônio Carlos Jobim"], "1960");
        c.lyricists = vec!["Antônio Carlos Jobim".into()];
        assert_eq!(c.writers(), "Antônio Carlos Jobim");
    }

    /// What the lookup finds for tunes that came back wrong before (run by hand: it asks Wikidata and MusicBrainz).
    #[test]
    #[ignore]
    fn tune_details_from_the_web() {
        for (name, artist) in [
            ("There Will Never Be Another You", Some("Joe Pass")),
            ("Cherokee", Some("Sonny Stitt")),
            ("Billie's Bounce", None),
            ("I'll Remember April", Some("Bud Powell")),
            ("so near so far", Some("Joe Henderson")),
            ("See The World", Some("Pat Metheny")),
            ("Corcovado", Some("Joe Pass")),
            ("Oleo", Some("Sonny Rollins Trio")),
            ("It Could Happen to You", None),
            ("Joy Spring", None),
            ("Countdown", None),
            ("Inner Urge", Some("Joe Henderson")),
            ("In Walked Bud", Some("Thelonious Monk")),
            ("All the Things You Are", None),
            ("Incompatibilidade de Gênios", Some("João Bosco")),
            ("He Can Handle It", Some("Crystal Aikin")),
        ] {
            let r = lookup_work(name, artist);
            println!("DETAILS {name} | {:?}", r.map(|w| (w.writers, w.year)));
            std::thread::sleep(Duration::from_secs(4));
        }
    }
}

// ------------------------------------------------------------------ loading
/// A song's bytes so far and of how many (0 while that isn't known).
pub type LoadCounters = (std::sync::Arc<std::sync::atomic::AtomicU64>, std::sync::Arc<std::sync::atomic::AtomicU64>);

/// How far each song coming in to play has got, for the loading line (`load_of`): set by the threads bringing it in
/// (`Loading`; asked for again while it's coming, the same counters, held by both), counted by whatever downloads it
/// (`load_counters`: Tidal, yt-dlp, Dropbox), and since when.
struct Load {
    id: i64,
    c: LoadCounters,
    held: usize,
    since: Instant,
    /// cancelled (`stop_load`): the download leaves the rest
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// which ask it's on while its site turns it away (0: the first; `load_try`)
    ask: std::sync::Arc<std::sync::atomic::AtomicU8>,
}
static LOADS: std::sync::Mutex<Vec<Load>> = std::sync::Mutex::new(Vec::new());

thread_local! {
    static LOADING: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

fn counters() -> LoadCounters {
    (std::sync::Arc::new(Default::default()), std::sync::Arc::new(Default::default()))
}

/// This thread brings song `id` in while it's held: its counters start at nothing, and go when it's dropped.
pub struct Loading(i64);

impl Loading {
    pub fn new(id: i64) -> Loading {
        LOADING.with(|c| c.set(id));
        let mut l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
        match l.iter_mut().find(|x| x.id == id) {
            Some(x) => x.held += 1,
            None => l.push(Load { id, c: counters(), held: 1, since: Instant::now(), stop: Default::default(), ask: Default::default() }),
        }
        Loading(id)
    }
}

impl Drop for Loading {
    fn drop(&mut self) {
        LOADING.with(|c| c.set(0));
        let mut l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(x) = l.iter_mut().find(|x| x.id == self.0) {
            x.held -= 1;
        }
        l.retain(|x| x.held > 0);
    }
}

/// The counters of the song this thread brings in (ones nobody reads, when it isn't bringing one in).
pub fn load_counters() -> LoadCounters {
    let id = LOADING.with(|c| c.get());
    let l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
    l.iter().find(|x| x.id == id && id != 0).map(|x| x.c.clone()).unwrap_or_else(counters)
}

/// The stop flag of the song this thread brings in (one nobody sets, when it isn't bringing one in).
pub fn load_stop() -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    let id = LOADING.with(|c| c.get());
    let l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
    l.iter().find(|x| x.id == id && id != 0).map(|x| x.stop.clone()).unwrap_or_default()
}

/// The song this thread brings in is on its `n`th ask, its site having turned the ones before away (0: done asking).
fn load_try(n: u8) {
    let id = LOADING.with(|c| c.get());
    let l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = l.iter().find(|x| x.id == id && id != 0) {
        x.ask.store(n, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Which ask song `id` is on while its site turns it away (0: the first, or not coming in).
pub fn load_try_of(id: i64) -> u8 {
    let l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
    l.iter().find(|x| x.id == id).map_or(0, |x| x.ask.load(std::sync::atomic::Ordering::Relaxed))
}

/// Cancel song `id` coming in (where its download looks: Dropbox's).
pub fn stop_load(id: i64) {
    let l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = l.iter().find(|x| x.id == id) {
        x.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// How far song `id` has come in: bytes so far, of how many (0: not known yet), and for how long it's been coming.
pub fn load_of(id: i64) -> Option<(u64, u64, Duration)> {
    use std::sync::atomic::Ordering::Relaxed;
    let l = LOADS.lock().unwrap_or_else(|e| e.into_inner());
    l.iter().find(|x| x.id == id).map(|x| (x.c.0.load(Relaxed), x.c.1.load(Relaxed), x.since.elapsed()))
}

/// A yt-dlp progress line (`--progress-template`): "BLP <bytes so far> <total> <estimated total>", any of them NA.
fn progress_line(line: &str, c: &LoadCounters) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(rest) = line.trim().strip_prefix("BLP ") else { return false };
    let f: Vec<u64> = rest.split_whitespace().map(|v| v.parse::<f64>().map_or(0, |x| x as u64)).collect();
    if let Some(&d) = f.first() {
        c.0.store(d, Relaxed);
    }
    if let Some(&t) = f.get(1).filter(|&&t| t > 0).or_else(|| f.get(2)) {
        c.1.store(t, Relaxed);
    }
    true
}

#[cfg(test)]
mod load_tests {
    use super::*;

    #[test]
    fn progress_lines_count() {
        let c = counters();
        assert!(progress_line("BLP 1048576 4194304 NA", &c));
        assert_eq!((c.0.load(std::sync::atomic::Ordering::Relaxed), c.1.load(std::sync::atomic::Ordering::Relaxed)), (1048576, 4194304));
        assert!(progress_line("BLP 2097152 NA 5000000.5", &c));
        assert_eq!(c.1.load(std::sync::atomic::Ordering::Relaxed), 5000000);
        assert!(!progress_line("[download] Destination: x.m4a", &c));
    }

    #[test]
    fn loads_by_song() {
        assert!(load_of(-77).is_none());
        {
            let _l = Loading::new(-77);
            load_counters().1.store(10, std::sync::atomic::Ordering::Relaxed);
            assert_eq!(load_of(-77).map(|l| (l.0, l.1)), Some((0, 10)));
            // asked for again while it's coming (played twice): the same counters, still there when one lets go
            let again = std::thread::spawn(|| {
                let _l2 = Loading::new(-77);
                load_counters().0.store(4, std::sync::atomic::Ordering::Relaxed);
            });
            again.join().unwrap();
            assert_eq!(load_of(-77).map(|l| (l.0, l.1)), Some((4, 10)));
        }
        assert!(load_of(-77).is_none());
    }
}
