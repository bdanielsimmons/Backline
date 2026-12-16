//! yt-dlp on the phone, as YTDLnis and Seal run it: Python 3.12 and QuickJS built for Android (from youtubedl-android)
//! and yt-dlp itself are packed in the app as lib/<abi>/lib*.so (`fetch_libs.sh`), which Android unpacks on install
//! into the app's library folder, the one place an app may run programs from. Python's own files (its standard
//! library, OpenSSL...) come zipped as libpython.zip.so and are unpacked into the app's storage the first time.
//! yt-dlp is copied out beside them so it can update itself (`-U`, once a day). On the PC copy, the desktop's
//! yt-dlp.exe does the same jobs. An iPhone runs no programs: there yt-dlp runs in Python inside the app (`pyrun`).

use crate::api;
use crate::yt::{channel_name, tidy, Song};
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// One setup at a time (two downloads starting together mustn't both unpack Python).
static SETUP: Mutex<()> = Mutex::new(());

/// The app's library folder (where Android unpacked its lib*.so): the folder of this very library, read from what the
/// process has loaded.
fn native_dir() -> Option<PathBuf> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    maps.lines().filter_map(|l| l.split_whitespace().nth(5)).find(|p| p.ends_with("/libbackline_phone.so")).and_then(|p| Path::new(p).parent().map(Path::to_path_buf))
}

fn python_dir() -> PathBuf {
    api::config_dir().join("python")
}

fn ytdlp_dir() -> PathBuf {
    api::config_dir().join("yt-dlp")
}

/// Python unpacked and yt-dlp in place (the first time: a few seconds). Returns what to run: (python, yt-dlp, the
/// library folder).
#[cfg(target_os = "android")]
fn ready() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let _g = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    let lib = native_dir().ok_or("the app's library folder wasn't found")?;
    let python = lib.join("libpython.so");
    let zip = lib.join("libpython.zip.so");
    if !python.exists() || !zip.exists() {
        return Err("this copy of the app has no yt-dlp in it".to_string());
    }
    // Python's files, unpacked again whenever the app brings a different zip (its size is the version)
    let dir = python_dir();
    let mark = dir.join(".unpacked");
    let size = std::fs::metadata(&zip).map(|m| m.len()).unwrap_or(0).to_string();
    if std::fs::read_to_string(&mark).ok().as_deref() != Some(size.as_str()) {
        let _ = std::fs::remove_dir_all(&dir);
        unzip(&zip, &dir)?;
        std::fs::write(&mark, &size).map_err(|e| e.to_string())?;
    }
    // yt-dlp: the app's own copy the first time, then its updates
    let ytdlp = ytdlp_dir().join("yt-dlp");
    let packed = lib.join("libytdlp.so");
    let packed_size = std::fs::metadata(&packed).map(|m| m.len()).unwrap_or(0);
    let have = std::fs::metadata(&ytdlp).map(|m| m.len()).unwrap_or(0);
    // (a newer app brings a newer yt-dlp: it replaces an older copy that never updated itself)
    let brought = ytdlp_dir().join(".brought");
    if have == 0 || std::fs::read_to_string(&brought).ok().as_deref() != Some(packed_size.to_string().as_str()) {
        std::fs::create_dir_all(ytdlp_dir()).map_err(|e| e.to_string())?;
        std::fs::copy(&packed, &ytdlp).map_err(|e| format!("couldn't set up yt-dlp: {}", e))?;
        let _ = std::fs::write(&brought, packed_size.to_string());
    }
    Ok((python, ytdlp, lib))
}

/// A zip unpacked into `to`, keeping its links and its files' permissions.
#[cfg(target_os = "android")]
fn unzip(zip: &Path, to: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = e.enclosed_name() else { continue };
        let out = to.join(rel);
        if e.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mode = e.unix_mode().unwrap_or(0o644);
        if mode & 0o170000 == 0o120000 {
            let mut target = String::new();
            e.read_to_string(&mut target).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&out);
            std::os::unix::fs::symlink(target.trim(), &out).map_err(|e| e.to_string())?;
            continue;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut w).map_err(|e| e.to_string())?;
        let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o777 | 0o600));
    }
    Ok(())
}

/// yt-dlp, ready to be given its arguments.
/// yt-dlp started through this (Python's -c, yt-dlp's path first): YouTube's player code, once QuickJS has worked
/// it over, is kept in yt-dlp's cache (`SOLVED`), so each later song skips most of that (on a phone 15-25 s of a
/// half-minute download; a switch yt-dlp has but leaves off, since it doesn't clear old ones: `tidy_cache` does).
/// Any yt-dlp without that switch just runs as before.
#[cfg(target_os = "android")]
const BOOT: &str = "import sys
sys.path.insert(0, sys.argv.pop(1))
try:
    from yt_dlp.extractor.youtube.jsc._builtin.ejs import EJSBaseJCP
    EJSBaseJCP._ENABLE_PREPROCESSED_PLAYER_CACHE = True
except Exception:
    pass
import yt_dlp
yt_dlp.main()";

/// Where yt-dlp keeps the worked-over player code (one ~4 MB file per player version).
const SOLVED: &str = "challenge-solver";

/// Only the newest few worked-over players kept (YouTube brings out a new one every few days).
fn tidy_cache() {
    let Ok(rd) = std::fs::read_dir(ytdlp_dir().join("cache").join(SOLVED)) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd.filter_map(Result::ok).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in files.into_iter().skip(3) {
        let _ = std::fs::remove_file(p);
    }
}

fn command() -> Result<Command, String> {
    #[cfg(target_os = "android")]
    {
        let (python, ytdlp, lib) = ready()?;
        let py = python_dir().join("usr");
        let tmp = api::config_dir().join("tmp");
        let _ = std::fs::create_dir_all(&tmp);
        let mut c = Command::new(python);
        c.arg("-c")
            .arg(BOOT)
            .arg(ytdlp)
            .env("LD_LIBRARY_PATH", py.join("lib"))
            .env("SSL_CERT_FILE", py.join("etc/tls/cert.pem"))
            .env("PYTHONHOME", &py)
            .env("HOME", &py)
            .env("TMPDIR", &tmp)
            .env("PATH", format!("{}:{}", std::env::var("PATH").unwrap_or_default(), lib.display()))
            // QuickJS for YouTube's challenges, and yt-dlp's cache (the player code it worked out) kept between runs
            .arg("--js-runtimes")
            .arg(format!("quickjs:{}", lib.join("libqjs.so").display()))
            .arg("--cache-dir")
            .arg(ytdlp_dir().join("cache"));
        return Ok(c);
    }
    #[allow(unreachable_code)]
    {
        // (the PC copy: the desktop's own yt-dlp)
        let exe = dirs::config_dir().unwrap_or_default().join("backline").join("bin").join("yt-dlp.exe");
        if !exe.exists() {
            return Err("no yt-dlp on this computer (the desktop app downloads it)".to_string());
        }
        let mut c = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        Ok(c)
    }
}

/// A yt-dlp run to the end: its output, each line also handed to `line` as it comes (progress). An error gives the
/// last thing yt-dlp said.
fn run(args: &[&str], mut line: impl FnMut(&str)) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let (code, out, err) = exec(args, &mut line)?;
    api::log(&format!("yt-dlp {} -> {} in {:.1} s", args.first().copied().unwrap_or(""), code, t0.elapsed().as_secs_f32()));
    if code == 0 {
        return Ok(out);
    }
    for l in err.lines().rev().take(6) {
        api::log(&format!("  {}", l));
    }
    // the last error line, without yt-dlp's prefixes
    let last = err.lines().rev().find(|l| l.contains("ERROR")).or_else(|| err.lines().rev().find(|l| !l.trim().is_empty())).unwrap_or("yt-dlp failed");
    let last = last.trim().trim_start_matches("ERROR:").trim();
    let last = last.split_once("] ").filter(|(a, _)| a.starts_with('[')).map(|(_, b)| b.trim()).unwrap_or(last);
    Err(last.chars().take(160).collect())
}

/// yt-dlp run: in Python inside the app on an iPhone (and on the PC copy with PHONE_PYRUN=1, to try that way here),
/// else as a program.
fn exec(args: &[&str], line: &mut dyn FnMut(&str)) -> Result<(i32, String, String), String> {
    #[cfg(any(target_os = "ios", windows))]
    if cfg!(target_os = "ios") || std::env::var_os("PHONE_PYRUN").is_some() {
        return in_app(args, line);
    }
    #[cfg(not(target_os = "ios"))]
    return exec_program(args, line);
    #[allow(unreachable_code)]
    Err("no way to run yt-dlp here".to_string())
}

/// yt-dlp in Python inside the app: its exit code, output and errors.
#[cfg(any(target_os = "ios", windows))]
fn in_app(args: &[&str], line: &mut dyn FnMut(&str)) -> Result<(i32, String, String), String> {
    let cache = ytdlp_dir().join("cache").to_string_lossy().to_string();
    let mut a: Vec<&str> = vec!["--cache-dir", &cache];
    a.extend_from_slice(args);
    crate::pyrun::run(&a, line)
}

/// yt-dlp as a program: its exit code, output and errors.
#[cfg(not(target_os = "ios"))]
fn exec_program(args: &[&str], line: &mut dyn FnMut(&str)) -> Result<(i32, String, String), String> {
    let mut c = command()?;
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("yt-dlp didn't start: {}", e))?;
    let err = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = err {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let mut out = String::new();
    if let Some(o) = child.stdout.take() {
        for l in std::io::BufReader::new(o).lines().map_while(Result::ok) {
            line(&l);
            out.push_str(&l);
            out.push('\n');
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    Ok((if status.success() { 0 } else { status.code().unwrap_or(-1).max(1) }, out, err))
}

/// The song's name and who made it, as the desktop takes them from yt-dlp: YouTube Music's own fields when the video
/// has them, else the video's title and channel.
fn song_from(v: &serde_json::Value, vid: &str) -> Song {
    let s = |k: &str| v[k].as_str().map(str::to_string).filter(|t| !t.trim().is_empty());
    let channel = s("artist").or_else(|| s("channel")).or_else(|| s("uploader")).unwrap_or_default();
    let title = match (s("track"), s("artist")) {
        (Some(t), Some(a)) => format!("{} - {}", a.split(',').next().unwrap_or(&a).trim(), t),
        _ => s("title").unwrap_or_else(|| vid.to_string()),
    };
    Song { vid: vid.to_string(), title: tidy(&title), channel: channel_name(&channel), secs: v["duration"].as_f64().unwrap_or(0.0) as f32, ..Default::default() }
}

/// A link's video: its name, channel and length.
pub(crate) fn details(vid: &str) -> Result<Song, String> {
    let url = format!("https://www.youtube.com/watch?v={}", vid);
    let out = run(&["-j", "--no-playlist", "--skip-download", "--no-warnings", &url], |_| {})?;
    let v: serde_json::Value = serde_json::from_str(out.lines().last().unwrap_or("")).map_err(|_| "yt-dlp's answer couldn't be read".to_string())?;
    if v["is_live"].as_bool() == Some(true) {
        return Err("it's a live stream".to_string());
    }
    Ok(song_from(&v, vid))
}

/// YouTube's videos for `q` (when the quick search doesn't work).
pub(crate) fn search(q: &str) -> Result<Vec<Song>, String> {
    let what = format!("ytsearch15:{}", q);
    let out = run(&["-j", "--flat-playlist", "--no-warnings", &what], |_| {})?;
    Ok(out
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| v["live_status"].as_str().is_none_or(|s| s == "not_live" || s == "was_live"))
        .filter_map(|v| {
            let id = v["id"].as_str()?.to_string();
            (id.len() == 11).then(|| song_from(&v, &id))
        })
        .collect())
}

/// An Instagram, TikTok or Facebook post (`yt::post_link`) as a song: its caption's first line (else its title),
/// who posted it, its length; its picture kept for the lists (its address doesn't last).
pub(crate) fn post(link: &str) -> Result<Song, String> {
    let out = run(&["-j", "--no-playlist", "--skip-download", "--no-warnings", link], |_| {})?;
    let v: serde_json::Value = serde_json::from_str(out.lines().last().unwrap_or("")).map_err(|_| "yt-dlp's answer couldn't be read".to_string())?;
    let s = |k: &str| v[k].as_str().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let id: String = s("id").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    if id.is_empty() {
        return Err("that link isn't a post".to_string());
    }
    // (yt-dlp's own address for it: trackers off, a share link followed)
    let page = s("webpage_url").and_then(|u| crate::yt::post_link(&u)).unwrap_or_else(|| link.to_string());
    let caption = s("description").and_then(|d| d.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string));
    // (emoji off: the app's letters don't have them; flats and sharps stay)
    let plain = |t: &str| -> String {
        let t: String = t.chars().filter(|c| !matches!(*c as u32, 0x2190..=0x266C | 0x2670..=0x2BFF | 0xFE00..=0xFE0F | 0x200D | 0x1F000..)).collect();
        let t = tidy(&t);
        let t = [" ,", " .", " !", " ?", " :", " ;"].iter().fold(t, |t, p| t.replace(p, &p[1..]));
        t.trim_matches(|c: char| c == ',' || c == '-' || c == '|' || c.is_whitespace()).to_string()
    };
    let caption = caption.map(|c| plain(&c)).filter(|c| !c.is_empty());
    let mut title = caption.or_else(|| s("title").map(|t| plain(&t)).filter(|t| !t.is_empty())).unwrap_or_else(|| format!("{} post", crate::yt::post_site(&page)));
    if title.chars().count() > 90 {
        let cut: String = title.chars().take(90).collect();
        title = format!("{}...", cut.rsplit_once(' ').map(|x| x.0).unwrap_or(&cut).trim_end_matches(|c: char| !c.is_alphanumeric()));
    }
    let who = s("channel").or_else(|| s("uploader")).or_else(|| s("uploader_id")).unwrap_or_else(|| crate::yt::post_site(&page).to_string());
    let vid = format!("soc_{}", id);
    if let Some(t) = s("thumbnail") {
        let dir = crate::api::config_dir().join("thumbs");
        let got = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(20)).build().ok().and_then(|c| c.get(&t).send().ok()).and_then(|r| r.error_for_status().ok()).and_then(|r| r.bytes().ok());
        if let Some(b) = got {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join(format!("{}.jpg", vid)), &b);
        }
    }
    Ok(Song { vid, title, channel: who, secs: v["duration"].as_f64().unwrap_or(0.0) as f32, link: page, ..Default::default() })
}

/// A video's audio into `out` (AAC in an m4a, which the player reads), from its address (a YouTube video, or a
/// post: one of those has no sound alone, so the clip whole, its sound read from it): `pct` told how far along it
/// is (0-100).
pub(crate) fn audio(url: &str, out: &Path, pct: &dyn Fn(u32)) -> Result<(), String> {
    let formats = if url.contains("youtube.com") {
        "140/139/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]"
    } else {
        "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/best[ext=mp4][acodec!=none]/best[acodec^=mp4a]"
    };
    let part = out.with_extension("download");
    let _ = std::fs::remove_file(&part);
    if let Some(d) = out.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    tidy_cache();
    let part_s = part.to_string_lossy().to_string();
    let args = ["-f", formats, "--no-playlist", "--no-part", "--no-mtime", "--newline", "--no-warnings", "-o", &part_s, url];
    let got = run(&args, |l| {
        // [download]  45.3% of    7.96MiB at ...
        if let Some(p) = l.strip_prefix("[download]").and_then(|r| r.split_whitespace().next()).and_then(|t| t.strip_suffix('%')).and_then(|t| t.parse::<f32>().ok()) {
            pct(p.clamp(0.0, 100.0) as u32);
        }
    });
    match got {
        Ok(_) if std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) > 0 => std::fs::rename(&part, out).map_err(|e| e.to_string()),
        Ok(_) => Err("the download came back empty".to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// yt-dlp's version (none until it has run once).
pub(crate) fn version() -> Result<String, String> {
    run(&["--version"], |_| {}).map(|v| v.trim().to_string())
}

/// yt-dlp brought up to date from its GitHub releases (what it said).
pub(crate) fn update() -> Result<String, String> {
    #[cfg(target_os = "ios")]
    return crate::pyrun::update();
    // (the PC copy borrows the desktop's yt-dlp: the desktop keeps that one up to date)
    #[allow(unreachable_code)]
    if cfg!(not(target_os = "android")) {
        return Ok("The PC copy uses the desktop's yt-dlp".to_string());
    }
    let out = run(&["-U"], |_| {})?;
    let _ = std::fs::write(ytdlp_dir().join(".checked"), "");
    Ok(out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string())
}

/// Whether yt-dlp last looked for an update over a day ago.
pub(crate) fn update_due() -> bool {
    std::fs::metadata(ytdlp_dir().join(".checked")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e.as_secs() > 20 * 3600)
}
