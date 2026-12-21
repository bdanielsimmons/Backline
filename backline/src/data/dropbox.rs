//! Dropbox: songs and videos from a Dropbox link, private ones too (signed in). Files > + ADD > From Dropbox.
//!
//! - Signing in (`sign_in`): Dropbox's page opens in the browser, the person says yes there, Dropbox sends the browser
//!   back to Backline on this computer (localhost:53739) with a one-time code, which becomes a key that only reads
//!   (PKCE: no secret in the app, no password through Backline). The key is kept in dropbox.json in the data folder
//!   (like Tidal's session.json); Disconnect forgets it here and at Dropbox.
//! - A link (`look_up`): what it is (a file, or a folder of them), how big, and for a video how much of it is sound
//!   (`soundcopy::plan_mp4`, read from the file's tables): the size box shows that before anything downloads.
//! - Adding (`import`): an MP4 / MOV brings down only its sound (`soundcopy`); anything else downloads whole (an MKV
//!   then gives its sound copy and goes). What comes down lands in Backline's "From Dropbox" folder and is added as a
//!   file song, so everything a file can do it can.
//!
//! The app's key (`KEY`) is made in Dropbox's App Console (Scoped access, Full Dropbox; permissions files.metadata.read,
//! files.content.read, sharing.read; Allow public clients on; the redirect URI below listed). Empty: Dropbox isn't
//! offered (BACKLINE_DROPBOX_KEY sets one for a test).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The app's key from Dropbox's App Console (not a secret: a desktop app can't keep one).
const KEY: &str = "ag312rr6w4vyxwn";
const PORT: u16 = 53739;
const REDIRECT: &str = "http://localhost:53739/dropbox";

fn key() -> String {
    std::env::var("BACKLINE_DROPBOX_KEY").ok().filter(|k| !k.is_empty()).unwrap_or_else(|| KEY.to_string())
}

/// Whether this build can use Dropbox at all (it has an app key).
pub fn offered() -> bool {
    !key().is_empty()
}

fn http() -> &'static reqwest::blocking::Client {
    static C: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(180))
            .connect_timeout(Duration::from_secs(20))
            .user_agent("Backline")
            .build()
            .expect("http client")
    })
}

// ------------------------------------------------------------------ the key kept, and the short-lived one in use

struct Session {
    refresh: String,
    name: String,
    access: Option<(String, Instant)>,
}

fn session() -> &'static Mutex<Option<Session>> {
    static S: OnceLock<Mutex<Option<Session>>> = OnceLock::new();
    S.get_or_init(|| {
        let saved = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        Mutex::new(saved.and_then(|v| {
            let refresh = v["refresh_token"].as_str().filter(|r| !r.is_empty())?.to_string();
            Some(Session { refresh, name: v["name"].as_str().unwrap_or("").to_string(), access: None })
        }))
    })
}

fn file() -> PathBuf {
    crate::api::config_dir().join("dropbox.json")
}

/// Who's signed in (their Dropbox name, "" if it wasn't given), or None.
pub fn signed_in() -> Option<String> {
    session().lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.name.clone())
}

/// A key that works now: the one in hand, or a new one from the kept key.
fn access() -> Result<String, String> {
    let refresh = {
        let s = session().lock().unwrap_or_else(|e| e.into_inner());
        let s = s.as_ref().ok_or("connect Dropbox first")?;
        if let Some((a, until)) = &s.access {
            if Instant::now() < *until {
                return Ok(a.clone());
            }
        }
        s.refresh.clone()
    };
    crate::api::guard()?;
    let r = http()
        .post("https://api.dropboxapi.com/oauth2/token")
        .form(&[("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", key().as_str())])
        .send()
        .map_err(|e| format!("can't reach Dropbox ({})", e))?;
    let ok = r.status().is_success();
    let v: Value = r.json().unwrap_or(Value::Null);
    if !ok {
        // (the key was taken back at Dropbox: signed out here too)
        if v["error"].as_str() == Some("invalid_grant") {
            forget();
            return Err("Dropbox signed Backline out: connect again".into());
        }
        return Err(format!("Dropbox said no ({})", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("?")));
    }
    let a = v["access_token"].as_str().ok_or("Dropbox sent no key")?.to_string();
    let secs = v["expires_in"].as_u64().unwrap_or(14400).saturating_sub(120);
    if let Some(s) = session().lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.access = Some((a.clone(), Instant::now() + Duration::from_secs(secs)));
    }
    Ok(a)
}

fn forget() {
    *session().lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::remove_file(file());
}

/// Disconnect: the key given back to Dropbox and forgotten here.
pub fn sign_out() {
    if let Ok(a) = access() {
        let _ = http().post("https://api.dropboxapi.com/2/auth/token/revoke").bearer_auth(a).send();
    }
    forget();
}

// ------------------------------------------------------------------ signing in

/// 32 bytes no one can guess (the hasher's seed comes from the system's own random source), as base64url.
fn secret() -> String {
    use base64::Engine;
    use sha2::Digest;
    use std::hash::{BuildHasher, Hasher};
    let mut h = sha2::Sha256::new();
    for i in 0..8u64 {
        let mut x = std::collections::hash_map::RandomState::new().build_hasher();
        x.write_u64(i);
        h.update(x.finish().to_le_bytes());
    }
    h.update(format!("{:?}{}", Instant::now(), std::process::id()).as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(h.finalize())
}

/// The browser the sign-in opens in: the computer's default, or one picked (its name and program).
#[derive(Clone, Debug, PartialEq)]
pub enum Browser {
    Default,
    App(String, PathBuf),
}

/// The browsers installed here (beyond the default), by name.
pub fn browsers() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    #[cfg(windows)]
    {
        let env = |k: &str| std::env::var(k).map(PathBuf::from).ok();
        let (pf, pf86, local) = (env("ProgramFiles"), env("ProgramFiles(x86)"), env("LOCALAPPDATA"));
        let spots: [(&str, &str); 8] = [
            ("Chrome", r"Google\Chrome\Application\chrome.exe"),
            ("Edge", r"Microsoft\Edge\Application\msedge.exe"),
            ("Firefox", r"Mozilla Firefox\firefox.exe"),
            ("Brave", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("Vivaldi", r"Vivaldi\Application\vivaldi.exe"),
            ("Opera", r"Programs\Opera\opera.exe"),
            ("Opera GX", r"Programs\Opera GX\opera.exe"),
            ("Firefox", r"Programs\Mozilla Firefox\firefox.exe"),
        ];
        for (name, rel) in spots {
            for root in [&pf, &pf86, &local].into_iter().flatten() {
                let p = root.join(rel);
                if p.is_file() && !out.iter().any(|(n, _)| n == name) {
                    out.push((name.to_string(), p));
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for name in ["Safari", "Google Chrome", "Firefox", "Microsoft Edge", "Brave Browser", "Vivaldi", "Arc", "Opera"] {
            let p = PathBuf::from(format!("/Applications/{}.app", name));
            if p.exists() {
                out.push((name.trim_start_matches("Google ").trim_start_matches("Microsoft ").to_string(), p));
            }
        }
    }
    out
}

fn open_in(browser: &Browser, url: &str) -> Result<(), String> {
    match browser {
        Browser::Default => webbrowser::open(url).map_err(|e| format!("can't open the browser ({})", e)),
        Browser::App(name, p) => {
            #[cfg(target_os = "macos")]
            let r = std::process::Command::new("open").arg("-a").arg(p).arg(url).spawn();
            #[cfg(not(target_os = "macos"))]
            let r = std::process::Command::new(p).arg(url).spawn();
            r.map(|_| ()).map_err(|e| format!("can't open {} ({})", name, e))
        }
    }
}

static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stop waiting for the browser.
pub fn cancel_sign_in() {
    CANCEL.store(true, Ordering::Relaxed);
}

/// Sign in to Dropbox in `browser` (waits up to 5 minutes for the person to say yes there; `show` gets the page's
/// address first, to copy into another browser). Returns their name.
pub fn sign_in(browser: Browser, show: impl FnOnce(String)) -> Result<String, String> {
    use base64::Engine;
    use sha2::Digest;
    use std::io::{Read, Write};
    if !offered() {
        return Err("Dropbox isn't set up in this copy of Backline".into());
    }
    crate::api::guard()?;
    let verifier = secret();
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let state = secret();
    // where Dropbox sends the browser back: this computer, both ways "localhost" can be reached
    let listeners: Vec<std::net::TcpListener> =
        ["127.0.0.1", "::1"].iter().filter_map(|h| std::net::TcpListener::bind((*h, PORT)).ok()).collect();
    if listeners.is_empty() {
        return Err(format!("something else is using port {} on this computer", PORT));
    }
    for l in &listeners {
        let _ = l.set_nonblocking(true);
    }
    let url = format!(
        "https://www.dropbox.com/oauth2/authorize?client_id={}&response_type=code&code_challenge={}&code_challenge_method=S256&token_access_type=offline&redirect_uri={}&state={}",
        key(),
        challenge,
        urlencoding(REDIRECT),
        state
    );
    CANCEL.store(false, Ordering::Relaxed);
    show(url.clone());
    open_in(&browser, &url)?;
    let until = Instant::now() + Duration::from_secs(300);
    let code = loop {
        if CANCEL.load(Ordering::Relaxed) {
            return Err("sign-in stopped".into());
        }
        if Instant::now() > until {
            return Err("no answer from Dropbox in 5 minutes: try again".into());
        }
        let got = listeners.iter().find_map(|l| l.accept().ok());
        let Some((mut c, _)) = got else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = c.set_nonblocking(false);
        let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = vec![0u8; 8192];
        let n = c.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
        if !path.starts_with("/dropbox") {
            let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        let q = |k: &str| -> Option<String> {
            path.split_once('?')?.1.split('&').find_map(|p| p.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| crate::chart::percent_decode(v)))
        };
        let (msg, out) = match (q("code"), q("state"), q("error")) {
            (Some(code), Some(s), _) if s == state => ("Backline is connected to Dropbox. You can close this tab.", Ok(code)),
            (_, _, Some(_)) => ("Dropbox wasn't connected. You can close this tab.", Err("Dropbox wasn't connected".to_string())),
            _ => ("That didn't come from this sign-in. You can close this tab.", Err("the sign-in didn't match: try again".to_string())),
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>Backline</title><body style=\"font:16px sans-serif;margin:3em\">{}</body>", msg);
        let _ = c.write_all(
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", page.len(), page)
                .as_bytes(),
        );
        break out?;
    };
    drop(listeners);
    let r = http()
        .post("https://api.dropboxapi.com/oauth2/token")
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("code_verifier", verifier.as_str()),
            ("client_id", key().as_str()),
            ("redirect_uri", REDIRECT),
        ])
        .send()
        .map_err(|e| format!("can't reach Dropbox ({})", e))?;
    let ok = r.status().is_success();
    let v: Value = r.json().unwrap_or(Value::Null);
    if !ok {
        return Err(format!("Dropbox said no ({})", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("?")));
    }
    let refresh = v["refresh_token"].as_str().ok_or("Dropbox sent no lasting key")?.to_string();
    let a = v["access_token"].as_str().unwrap_or("").to_string();
    let secs = v["expires_in"].as_u64().unwrap_or(14400).saturating_sub(120);
    let name = http()
        .post("https://api.dropboxapi.com/2/users/get_current_account")
        .bearer_auth(&a)
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .and_then(|v| v["name"]["display_name"].as_str().map(|s| s.to_string()))
        .unwrap_or_default();
    let _ = std::fs::write(file(), json!({ "refresh_token": refresh, "name": name }).to_string());
    *session().lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Session { refresh, name: name.clone(), access: Some((a, Instant::now() + Duration::from_secs(secs))) });
    crate::api::log(&format!("dropbox: connected{}", if name.is_empty() { String::new() } else { format!(" as {}", name) }));
    Ok(name)
}

fn urlencoding(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

// ------------------------------------------------------------------ asking Dropbox

/// A call to Dropbox's API (JSON in, JSON out); a key that ran out is renewed once.
fn api(endpoint: &str, body: Value) -> Result<Value, String> {
    crate::api::guard()?;
    let mut waits = 0;
    let mut round = 0;
    while round < 2 {
        round += 1;
        pace();
        let r = http()
            .post(format!("https://api.dropboxapi.com/2/{}", endpoint))
            .bearer_auth(access()?)
            .json(&body)
            .send()
            .map_err(|e| format!("can't reach Dropbox ({})", e))?;
        let st = r.status().as_u16();
        let h = r.headers().clone();
        let text = r.text().unwrap_or_default();
        if st == 401 {
            stale(endpoint, &text)?;
            if round == 1 {
                expire();
                continue;
            }
        }
        if st == 429 && waits < 3 {
            waits += 1;
            round -= 1;
            hold(&h, &text);
            continue;
        }
        if st == 200 {
            return serde_json::from_str(&text).map_err(|e| format!("Dropbox sent something odd ({})", e));
        }
        return Err(said(endpoint, st, &text));
    }
    Err("Dropbox keeps saying the key ran out: connect again".into())
}

/// A 401 that isn't the key running out: the sign-in lacks a permission Backline asks for now (made before it was
/// asked for). It's forgotten, so CONNECT DROPBOX shows again and a new sign-in carries it.
fn stale(endpoint: &str, text: &str) -> Result<(), String> {
    if text.contains("missing_scope") {
        crate::api::log(&format!("dropbox: {} answered 401: {}", endpoint, text.chars().take(300).collect::<String>()));
        forget();
        return Err("Connect Dropbox again: Backline needs one more permission from it".into());
    }
    Ok(())
}

fn expire() {
    if let Some(s) = session().lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.access = None;
    }
}

/// Dropbox's error in plain words (and the whole answer in the log). A bad request comes as plain text, not JSON:
/// most often "... does not have the required scope 'files.metadata.read' ...", a permission the app lacks.
fn said(endpoint: &str, status: u16, text: &str) -> String {
    crate::api::log(&format!("dropbox: {} answered {}: {}", endpoint, status, text.chars().take(400).collect::<String>()));
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let sum = v["error_summary"].as_str().unwrap_or("");
    let scope = text.split("required scope '").nth(1).and_then(|r| r.split('\'').next()).filter(|s| !s.is_empty());
    if let Some(scope) = scope {
        format!("Backline's Dropbox app doesn't have the {} permission yet: tick it in the App Console, then disconnect and connect again", scope)
    } else if sum.contains("missing_scope") {
        "Backline's Dropbox app is missing a permission: tick it in the App Console, then disconnect and connect again".into()
    } else if sum.contains("shared_link_not_found") {
        "Dropbox doesn't know that link".into()
    } else if sum.contains("access_denied") {
        "that link isn't open to your Dropbox account".into()
    } else if sum.contains("not_found") {
        "the file isn't there any more".into()
    } else if status == 429 {
        "Dropbox says slow down: try again in a minute".into()
    } else if !sum.is_empty() {
        format!("Dropbox said {}", sum.trim_end_matches('/').trim_end_matches("/."))
    } else if !text.trim().is_empty() && v.is_null() {
        // (plain text: its first sentence, without the "Error in call to API function ..." lead-in)
        let t = text.split_once("\": ").map(|(_, r)| r).unwrap_or(text).trim();
        format!("Dropbox answered {}: {}", status, t.split(". ").next().unwrap_or(t).chars().take(160).collect::<String>())
    } else {
        format!("Dropbox answered {}", status)
    }
}

/// JSON for the Dropbox-API-Arg header: anything past ASCII written as \uXXXX (Dropbox's rule for headers).
fn header_json(v: &Value) -> String {
    let mut out = String::new();
    for c in v.to_string().chars() {
        if (c as u32) < 0x7f {
            out.push(c);
        } else {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                out.push_str(&format!("\\u{:04x}", u));
            }
        }
    }
    out
}

/// Where a file's bytes come from: a path in the person's own Dropbox, or a shared link (and a path inside it, for
/// a file in a shared folder).
#[derive(Clone, Debug)]
pub enum Remote {
    Path(String),
    Link { url: String, path: Option<String> },
}

// ------------------------------------------------------------------ asking politely

/// Asks out at once, everything together (songs coming in to play, downloads to Files, sizes being worked out):
/// Dropbox shuts a whole account out for minutes when it's asked too hard.
const IN_FLIGHT: usize = crate::soundcopy::AT_ONCE;
static FLYING: Mutex<usize> = Mutex::new(0);
static LANDED: std::sync::Condvar = std::sync::Condvar::new();
/// Dropbox said to slow down: nothing's asked till then.
static HOLD: Mutex<Option<Instant>> = Mutex::new(None);

/// The hold, kept over a restart (Dropbox's clock keeps running: asking again early starts it over).
fn hold_file() -> PathBuf {
    crate::api::config_dir().join("dropbox_wait.txt")
}

/// How long Dropbox has asked Backline to wait still (for the loading line).
pub fn held() -> Option<Duration> {
    static READ: std::sync::Once = std::sync::Once::new();
    READ.call_once(|| {
        let until = std::fs::read_to_string(hold_file()).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if until > now {
            *HOLD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(until - now));
        }
    });
    let h = *HOLD.lock().unwrap_or_else(|e| e.into_inner());
    h.and_then(|t| t.checked_duration_since(Instant::now())).filter(|d| !d.is_zero())
}

/// The wait, as the loading line and the Dropbox tab say it.
pub fn wait_words() -> Option<String> {
    held().map(|w| {
        let s = w.as_secs() + 1;
        format!("DROPBOX ASKED BACKLINE TO SLOW DOWN · GOING ON IN {}:{:02}", s / 60, s % 60)
    })
}

/// Wait for Dropbox's pace: past any hold, and no more than PER_SEC asks a second (ten at once after a rest).
fn pace() {
    while let Some(d) = held() {
        std::thread::sleep(d.min(Duration::from_millis(250)));
    }
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let gap = Duration::from_secs_f64(1.0 / crate::soundcopy::PER_SEC);
    let wait = {
        let mut n = NEXT.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let at = n.map_or(now, |t| t.max(now - Duration::from_secs(1)));
        *n = Some(at + gap);
        at.saturating_duration_since(now)
    };
    std::thread::sleep(wait);
}

/// Dropbox answered 429: everything waits as long as it says (its header, or its answer's retry_after; a few seconds
/// if neither says).
fn hold(headers: &reqwest::header::HeaderMap, text: &str) {
    let secs = headers
        .get("retry-after")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.trim().parse::<u64>().ok())
        .or_else(|| serde_json::from_str::<Value>(text).ok()?.pointer("/error/retry_after")?.as_u64())
        .unwrap_or(5)
        .clamp(1, 600);
    let until = Instant::now() + Duration::from_secs(secs);
    let mut h = HOLD.lock().unwrap_or_else(|e| e.into_inner());
    if h.is_none_or(|t| t < until) {
        *h = Some(until);
        log(&format!("dropbox: asked to slow down: waiting {} s", secs));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = std::fs::write(hold_file(), (now + secs).to_string());
    }
}

/// A turn to ask (`turn`): the next one's let go when it's dropped.
struct Turn;
impl Drop for Turn {
    fn drop(&mut self) {
        *FLYING.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        LANDED.notify_one();
    }
}

/// Wait for a turn to ask: past any hold, and fewer than IN_FLIGHT out. Cancelled (`stop`) while waiting: STOPPED.
fn turn(stop: &AtomicBool) -> Result<Turn, String> {
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(crate::soundcopy::STOPPED.into());
        }
        if let Some(d) = held() {
            std::thread::sleep(d.min(Duration::from_millis(250)));
            continue;
        }
        let n = FLYING.lock().unwrap_or_else(|e| e.into_inner());
        if *n < IN_FLIGHT {
            let mut n = n;
            *n += 1;
            drop(n);
            pace();
            return Ok(Turn);
        }
        let _ = LANDED.wait_timeout(n, Duration::from_millis(250));
    }
}

/// A file of your own as a plain link to Dropbox's file servers (good for 4 hours; kept 3): the pieces of it are
/// asked of those, not of Dropbox's API, which allows far fewer asks.
static LINKS: Mutex<Vec<(String, String, Instant)>> = Mutex::new(Vec::new());

fn stream_link(path: &str, stop: &AtomicBool) -> Result<String, String> {
    let kept = || {
        let l = LINKS.lock().unwrap_or_else(|e| e.into_inner());
        l.iter().find(|(p, _, t)| p == path && t.elapsed() < Duration::from_secs(3 * 3600)).map(|x| x.1.clone())
    };
    if let Some(u) = kept() {
        return Ok(u);
    }
    // (one asks for it; the others wanting the same file wait, then use it)
    static ASKING: Mutex<()> = Mutex::new(());
    let _one = ASKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(u) = kept() {
        return Ok(u);
    }
    if stop.load(Ordering::Relaxed) {
        return Err(crate::soundcopy::STOPPED.into());
    }
    let v = api("files/get_temporary_link", json!({ "path": path }))?;
    let u = v["link"].as_str().ok_or("Dropbox sent no link for the file")?.to_string();
    let mut l = LINKS.lock().unwrap_or_else(|e| e.into_inner());
    l.retain(|(p, _, t)| p != path && t.elapsed() < Duration::from_secs(3 * 3600));
    l.push((path.to_string(), u.clone(), Instant::now()));
    Ok(u)
}

fn drop_link(path: &str) {
    LINKS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(p, _, _)| p != path);
}

/// Bytes `a..b` of a file (end not included); `stop` cancels it while it waits its turn.
fn read_range(src: &Remote, a: u64, b: u64, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    crate::api::guard()?;
    let (endpoint, arg) = match src {
        Remote::Path(p) => ("files/download", json!({ "path": p })),
        Remote::Link { url, path: Some(p) } => ("sharing/get_shared_link_file", json!({ "url": url, "path": p })),
        Remote::Link { url, path: None } => ("sharing/get_shared_link_file", json!({ "url": url })),
    };
    let (mut refreshed, mut relinked, mut waits) = (false, false, 0);
    loop {
        // a file of your own from its plain link (no key needed); a shared link's through the API
        let link = match src {
            Remote::Path(p) => Some(stream_link(p, stop)?),
            _ => None,
        };
        let _t = turn(stop)?;
        let ask = match &link {
            Some(u) => http().get(u),
            None => http()
                .post(format!("https://content.dropboxapi.com/2/{}", endpoint))
                .bearer_auth(access()?)
                .header("Dropbox-API-Arg", header_json(&arg)),
        };
        let r = ask.header("Range", format!("bytes={}-{}", a, b.saturating_sub(1))).send().map_err(|e| format!("can't reach Dropbox ({})", e))?;
        let st = r.status().as_u16();
        // the plain link ran out (or was refused): a fresh one, once
        if link.is_some() && matches!(st, 400 | 401 | 403 | 404 | 410) && !relinked {
            relinked = true;
            if let Remote::Path(p) = src {
                drop_link(p);
            }
            continue;
        }
        if st == 401 {
            let text = r.text().unwrap_or_default();
            stale(endpoint, &text)?;
            if !refreshed {
                refreshed = true;
                expire();
                continue;
            }
            return Err(said(endpoint, st, &text));
        }
        // too many asks: everything waits as long as Dropbox says, then this asks again (a few times)
        if st == 429 && waits < 4 {
            waits += 1;
            let h = r.headers().clone();
            let text = r.text().unwrap_or_default();
            hold(&h, &text);
            continue;
        }
        if st == 206 {
            let from = r
                .headers()
                .get("content-range")
                .and_then(|h| h.to_str().ok())
                .and_then(|h| h.trim_start_matches("bytes ").split('-').next()?.parse::<u64>().ok());
            if from.is_some_and(|f| f != a) {
                return Err("Dropbox sent the wrong part of the file".into());
            }
            return r.bytes().map(|b| b.to_vec()).map_err(|e| format!("the download broke off ({})", e));
        }
        if st == 200 {
            // (the range wasn't kept to: the whole file came, the part wanted cut out)
            let all = r.bytes().map_err(|e| format!("the download broke off ({})", e))?;
            let (a, b) = (a.min(all.len() as u64) as usize, b.min(all.len() as u64) as usize);
            return Ok(all[a..b].to_vec());
        }
        let text = r.text().unwrap_or_default();
        return Err(said(endpoint, st, &text));
    }
}

// ------------------------------------------------------------------ links

/// A Dropbox link (a shared file or folder).
pub fn is_link(s: &str) -> bool {
    let s = s.trim();
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or("");
    let host = rest.split(['/', '?']).next().unwrap_or("").to_ascii_lowercase();
    (host == "dropbox.com" || host == "www.dropbox.com") && ["/s/", "/sh/", "/scl/"].iter().any(|p| rest.contains(p))
}

/// A folder's (or a file's) address in the person's own Dropbox, as the browser shows it:
/// dropbox.com/home/Jazz%20Lessons, or .../home/Jazz%20Lessons?preview=take%201.mp4. The folder's path ("" the top)
/// and the file's name, if one was open.
pub fn home_path(s: &str) -> Option<(String, Option<String>)> {
    let s = s.trim();
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    if !(host.eq_ignore_ascii_case("dropbox.com") || host.eq_ignore_ascii_case("www.dropbox.com")) {
        return None;
    }
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = path.split('#').next().unwrap_or("");
    let folder = path.strip_prefix("home").filter(|r| r.is_empty() || r.starts_with('/'))?;
    let folder = crate::chart::percent_decode(folder.trim_end_matches('/'));
    let file = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("preview="))
        .map(|f| crate::chart::percent_decode(&f.replace('+', " ")))
        .filter(|f| !f.is_empty());
    Some((folder, file))
}

/// A file a link leads to, with what downloading it takes.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    /// the whole file's size
    pub size: u64,
    pub src: Remote,
    /// what comes down: a video's sound only (found from its tables), else the whole file
    pub down: u64,
    /// whether only its sound comes down
    pub sound_only: bool,
    /// a video whose sound is uncompressed (as recorded: big)
    pub raw: bool,
    /// about how long bringing it down takes (0: not reckoned; the whole file's own time is reckoned from its size)
    pub secs: f64,
    /// how long it plays, in seconds, and the tempo its maker wrote in it (0: not known)
    pub length: f64,
    pub bpm: f32,
}

fn ext(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn playable(name: &str) -> bool {
    crate::sources::AUDIO_EXT.contains(&ext(name).as_str())
}

/// Videos whose sound alone can be fetched (MP4's layout says where it is).
fn plannable(name: &str) -> bool {
    ["mp4", "m4v", "mov"].contains(&ext(name).as_str())
}

/// What a link holds: the file, or the songs and videos in the folder (not its folders), with their sizes.
pub fn look_up(url: &str) -> Result<Vec<Item>, String> {
    let url = url.trim();
    let m = api("sharing/get_shared_link_metadata", json!({ "url": url }))?;
    let mut items: Vec<Item> = Vec::new();
    let item = |name: &str, size: u64, src: Remote| Item { name: name.to_string(), size, src, down: size, sound_only: false, raw: false, secs: 0.0, length: 0.0, bpm: 0.0 };
    match m[".tag"].as_str() {
        Some("file") => {
            let name = m["name"].as_str().unwrap_or("Dropbox file");
            if !playable(name) {
                return Err(format!("{} isn't a song or a video Backline plays", name));
            }
            // (a file of the person's own opens by its path; someone else's through the link)
            let src = match m["path_lower"].as_str() {
                Some(p) => Remote::Path(p.to_string()),
                None => Remote::Link { url: url.to_string(), path: None },
            };
            items.push(item(name, m["size"].as_u64().unwrap_or(0), src));
        }
        Some("folder") => {
            let own = m["path_lower"].as_str().map(|s| s.to_string());
            let mut v = match &own {
                Some(p) => api("files/list_folder", json!({ "path": p, "limit": 2000 }))?,
                None => api("files/list_folder", json!({ "path": "", "shared_link": { "url": url }, "limit": 2000 }))?,
            };
            loop {
                for e in v["entries"].as_array().cloned().unwrap_or_default() {
                    let name = e["name"].as_str().unwrap_or("");
                    if e[".tag"].as_str() != Some("file") || !playable(name) {
                        continue;
                    }
                    let src = match (&own, e["path_lower"].as_str()) {
                        (Some(_), Some(p)) => Remote::Path(p.to_string()),
                        _ => Remote::Link { url: url.to_string(), path: Some(format!("/{}", name)) },
                    };
                    items.push(item(name, e["size"].as_u64().unwrap_or(0), src));
                }
                if v["has_more"].as_bool() != Some(true) || items.len() > 2000 {
                    break;
                }
                v = api("files/list_folder/continue", json!({ "cursor": v["cursor"] }))?;
            }
            if items.is_empty() {
                return Err("no songs or videos in that folder".into());
            }
            items.sort_by_key(|a| a.name.to_lowercase());
        }
        _ => return Err("that link isn't a file or a folder".into()),
    }
    Ok(items)
}

/// A folder in the person's Dropbox: its name, its path (to list it) and the path as they wrote it (to show).
#[derive(Clone, Debug)]
pub struct Folder {
    pub name: String,
    pub path: String,
    pub shown: String,
}

/// Browsing: the folders and the songs and videos in a folder of the person's own Dropbox ("" the top).
pub fn browse(path: &str) -> Result<(Vec<Folder>, Vec<Item>), String> {
    let (mut folders, mut items) = (Vec::new(), Vec::new());
    let mut v = api("files/list_folder", json!({ "path": path, "limit": 2000 }))?;
    loop {
        for e in v["entries"].as_array().cloned().unwrap_or_default() {
            let name = e["name"].as_str().unwrap_or("").to_string();
            let p = e["path_lower"].as_str().unwrap_or("").to_string();
            match e[".tag"].as_str() {
                Some("folder") => {
                    folders.push(Folder { name, shown: e["path_display"].as_str().unwrap_or(&p).to_string(), path: p })
                }
                Some("file") if playable(&name) => {
                    let size = e["size"].as_u64().unwrap_or(0);
                    items.push(Item { name, size, src: Remote::Path(p), down: size, sound_only: false, raw: false, secs: 0.0, length: 0.0, bpm: 0.0 });
                }
                _ => {}
            }
        }
        if v["has_more"].as_bool() != Some(true) || folders.len() + items.len() > 5000 {
            break;
        }
        v = api("files/list_folder/continue", json!({ "cursor": v["cursor"] }))?;
    }
    folders.sort_by_key(|f| f.name.to_lowercase());
    items.sort_by_key(|i| i.name.to_lowercase());
    Ok((folders, items))
}

/// Videos: how much of each is sound (a few small reads each, several at once).
/// What's worked out about each file after it's listed (the list shows at once, these fill in): how long it plays
/// and its tempo, from its first bytes (and an AIFF's or WAV's last chunks); a video's sound, where it is and how much.
pub fn detail(mut items: Vec<Item>) -> Vec<Item> {
    let per = items.len().div_ceil(6).max(1);
    std::thread::scope(|s| {
        for chunk in items.chunks_mut(per) {
            s.spawn(move || {
                for it in chunk.iter_mut().filter(|i| i.size > 0) {
                    let src = it.src.clone();
                    let read = |a: u64, b: u64| read_range(&src, a, b, &AtomicBool::new(false));
                    if ["aif", "aiff", "aifc", "wav", "flac"].contains(&ext(&it.name).as_str()) {
                        (it.length, it.bpm) = sound_info(&read, it.size);
                        continue;
                    }
                    if ext(&it.name) == "m4a" {
                        if let Ok(Some(p)) = crate::soundcopy::plan_mp4(&read, it.size) {
                            it.length = p.length;
                        }
                        continue;
                    }
                    if !plannable(&it.name) {
                        continue;
                    }
                    if let Ok(Some(p)) = crate::soundcopy::plan_mp4(&read, it.size) {
                        it.length = p.length;
                        let whole = p.whole_better(it.size);
                        log(&format!(
                            "dropbox: {}: sound {:?}, {} in {} pieces; to fetch {} in {} asks of {} (about {:.0} s){}",
                            it.name,
                            p.codec,
                            size_words(p.pure),
                            p.pieces,
                            size_words(p.total()),
                            p.ranges.len(),
                            size_words(it.size),
                            p.secs(),
                            if whole { ": the whole file instead" } else { "" }
                        ));
                        it.raw = p.uncompressed();
                        if !whole {
                            it.down = p.total();
                            it.sound_only = true;
                            it.secs = p.secs();
                        }
                    }
                }
            });
        }
    });
    items
}

/// An AIFF's, a WAV's or a FLAC's length (seconds) and the tempo it was made at, where its maker wrote one (Logic's
/// "Tempo: 155.0" marker in an AIFF, the acid chunk of a WAV loop): read from its first 64 KB, and the chunks after
/// the sound (two asks at most). 0 for what isn't known.
fn sound_info(read: &dyn Fn(u64, u64) -> Result<Vec<u8>, String>, size: u64) -> (f64, f32) {
    let Ok(head) = read(0, size.min(64 << 10)) else { return (0.0, 0.0) };
    sound_info_in(head, read, size)
}

fn sound_info_in(head: Vec<u8>, read: &dyn Fn(u64, u64) -> Result<Vec<u8>, String>, size: u64) -> (f64, f32) {
    // FLAC: its STREAMINFO (the rate in 20 bits, the samples in 36)
    if head.starts_with(b"fLaC") && head.len() >= 42 {
        let b = &head[8..42];
        let rate = (b[10] as u64) << 12 | (b[11] as u64) << 4 | (b[12] as u64) >> 4;
        let total = ((b[13] & 0x0f) as u64) << 32 | u32::from_be_bytes([b[14], b[15], b[16], b[17]]) as u64;
        return (if rate > 0 { total as f64 / rate as f64 } else { 0.0 }, 0.0);
    }
    let aiff = head.len() >= 12 && &head[0..4] == b"FORM" && (&head[8..12] == b"AIFF" || &head[8..12] == b"AIFC");
    let wav = head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE";
    if !aiff && !wav {
        return (0.0, 0.0);
    }
    let num = |b: &[u8]| if aiff { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } as u64;
    let (mut buf, mut base, mut fetched) = (head, 0u64, 0);
    let (mut length, mut bpm, mut byte_rate) = (0.0f64, 0.0f32, 0u64);
    let mut pos = 12u64;
    while pos + 8 <= size {
        // [pos, pos + need) in hand, or brought (from pos to the end, 512 KB at most)
        let mut have = |a: u64, need: u64, buf: &mut Vec<u8>, base: &mut u64| -> bool {
            if a >= *base && a + need <= *base + buf.len() as u64 {
                return true;
            }
            if fetched >= 2 || need > 4 << 20 {
                return false;
            }
            fetched += 1;
            match read(a, size.min((a + need).max(a + (512 << 10)))) {
                Ok(v) => {
                    *buf = v;
                    *base = a;
                    a + need <= *base + buf.len() as u64
                }
                Err(_) => false,
            }
        };
        if !have(pos, 8, &mut buf, &mut base) {
            break;
        }
        let i = (pos - base) as usize;
        let id: [u8; 4] = buf[i..i + 4].try_into().unwrap();
        let n = num(&buf[i + 4..i + 8]);
        // (the sound itself isn't read: only its size, for a WAV's length)
        let wanted = matches!(&id, b"COMM" | b"MARK" | b"fmt " | b"acid");
        if wanted && have(pos, 8 + n, &mut buf, &mut base) {
            let i = (pos - base) as usize;
            let body = &buf[i + 8..i + 8 + n as usize];
            match &id {
                b"COMM" if body.len() >= 18 => {
                    let frames = u32::from_be_bytes([body[2], body[3], body[4], body[5]]) as f64;
                    let rate = ext80(&body[8..18]);
                    if rate > 0.0 {
                        length = frames / rate;
                    }
                }
                b"MARK" if body.len() >= 2 => {
                    let mut j = 2;
                    for _ in 0..u16::from_be_bytes([body[0], body[1]]) {
                        let Some(&len) = body.get(j + 6) else { break };
                        let name = String::from_utf8_lossy(body.get(j + 7..j + 7 + len as usize).unwrap_or(&[])).to_string();
                        if let Some(t) = name.strip_prefix("Tempo:").and_then(|t| t.trim().parse::<f32>().ok()) {
                            bpm = t;
                        }
                        j += 7 + len as usize;
                        j += j % 2;
                    }
                }
                b"fmt " if body.len() >= 12 => byte_rate = num(&body[8..12]),
                b"acid" if body.len() >= 24 => {
                    let t = f32::from_le_bytes([body[20], body[21], body[22], body[23]]);
                    if t.is_finite() && t > 0.0 {
                        bpm = t;
                    }
                }
                _ => {}
            }
        }
        if wav && &id == b"data" && byte_rate > 0 {
            length = n as f64 / byte_rate as f64;
        }
        pos += 8 + n + (n & 1);
    }
    (length, (bpm * 10.0).round() / 10.0)
}

/// An AIFF's 80-bit float (its sample rate).
fn ext80(b: &[u8]) -> f64 {
    let exp = ((b[0] as i32 & 0x7f) << 8) | b[1] as i32;
    let mant = u64::from_be_bytes(b[2..10].try_into().unwrap());
    if exp == 0 && mant == 0 {
        return 0.0;
    }
    mant as f64 * 2f64.powi(exp - 16383 - 63)
}

/// A name in `dir` not taken yet ("x.m4a", then "x (2).m4a"...).
fn free(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let clean: String = stem.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let mut p = dir.join(format!("{}.{}", clean, ext));
    let mut n = 2;
    while p.exists() || p.with_extension(format!("{}.part", ext)).exists() {
        p = dir.join(format!("{} ({}).{}", clean, n, ext));
        n += 1;
    }
    p
}

/// One file brought down into `dir`: a video's sound only where its layout allows, else the whole file (a video's
/// then copied to its sound and let go). `done` counts the bytes as they come. Returns the file to add.
pub fn import(it: &Item, dir: &Path, done: &AtomicU64, total: &AtomicU64, stop: &Arc<AtomicBool>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("can't make {} ({})", dir.display(), e))?;
    let stem = Path::new(&it.name).file_stem().and_then(|s| s.to_str()).unwrap_or("Dropbox").to_string();
    let e = ext(&it.name);
    let src = it.src.clone();
    let halt = stop.clone();
    let read: Arc<dyn Fn(u64, u64) -> Result<Vec<u8>, String> + Send + Sync> = Arc::new(move |a, b| read_range(&src, a, b, &halt));
    let t0 = std::time::Instant::now();
    total.store(it.size, Ordering::Relaxed);
    if plannable(&it.name) {
        if let Some(plan) = crate::soundcopy::plan_mp4(&*read, it.size)? {
            let (asks, want) = (plan.ranges.len(), plan.total());
            // (a short clip whose sound is most of it: the whole file, in big pieces at once, comes quicker)
            if !plan.whole_better(it.size) {
                total.store(want, Ordering::Relaxed);
                done.fetch_add(plan.parts.iter().map(|p| p.1.len() as u64).sum(), Ordering::Relaxed);
                let parts = crate::soundcopy::fetch_parts(plan, read, done, stop)?;
                let out = free(dir, &stem, "m4a");
                let base = out.with_extension("");
                let got = crate::soundcopy::copy(Box::new(crate::soundcopy::Sparse::new(parts, it.size)), Some(&e), &base, &|_| {})?;
                log(&format!("dropbox: {}: its sound in {} asks, {} of {}, {:.1} s", it.name, asks, size_words(want), size_words(it.size), t0.elapsed().as_secs_f32()));
                return Ok(got);
            }
            log(&format!("dropbox: {}: the sound is {} of {}: the whole file instead", it.name, size_words(want), size_words(it.size)));
        }
    }
    // the whole file: 8 MB pieces, several at once (a file past 256 MB one piece after another, never all in memory)
    let whole = free(dir, &stem, &e);
    let part = whole.with_extension(format!("{}.part", e));
    {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&part).map_err(|e| format!("can't write {} ({})", part.display(), e))?);
        let pieces: Vec<(u64, u64)> = (0..it.size.div_ceil(8 << 20)).map(|k| (k * (8 << 20), ((k + 1) * (8 << 20)).min(it.size))).collect();
        if it.size <= 256 << 20 {
            let plan = crate::soundcopy::Plan { sound_bytes: it.size, ranges: pieces, ..Default::default() };
            let parts = crate::soundcopy::fetch_parts(plan, read, done, stop).inspect_err(|_| {
                let _ = std::fs::remove_file(&part);
            })?;
            for v in parts.values() {
                f.write_all(v).map_err(|e| format!("can't write {} ({})", part.display(), e))?;
            }
        } else {
            for (a, b) in pieces {
                if stop.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&part);
                    return Err(crate::soundcopy::STOPPED.into());
                }
                let v = read(a, b).or_else(|_| read(a, b)).inspect_err(|_| {
                    let _ = std::fs::remove_file(&part);
                })?;
                f.write_all(&v).map_err(|e| format!("can't write {} ({})", part.display(), e))?;
                done.fetch_add(v.len() as u64, Ordering::Relaxed);
            }
        }
        f.flush().map_err(|e| e.to_string())?;
    }
    log(&format!("dropbox: {}: the whole file, {}, {:.1} s", it.name, size_words(it.size), t0.elapsed().as_secs_f32()));
    if crate::soundcopy::VIDEO_EXT.contains(&e.as_str()) {
        let out = free(dir, &stem, "m4a");
        let f = std::fs::File::open(&part).map_err(|e| e.to_string())?;
        let got = crate::soundcopy::copy(Box::new(f), Some(&e), &out.with_extension(""), &|_| {});
        let _ = std::fs::remove_file(&part);
        return got;
    }
    std::fs::rename(&part, &whole).map_err(|e| format!("can't keep {} ({})", whole.display(), e))?;
    Ok(whole)
}

impl Item {
    /// The file as one line, for a song that plays from Dropbox (`Src::Dropbox`): where it is, its size and name.
    pub fn key(&self) -> String {
        let at = match &self.src {
            Remote::Path(p) => format!("p\t{}\t", p),
            Remote::Link { url, path } => format!("l\t{}\t{}", url, path.as_deref().unwrap_or("")),
        };
        format!("{}\t{}\t{}", at, self.size, self.name)
    }

    pub fn from_key(k: &str) -> Option<Item> {
        let f: Vec<&str> = k.splitn(5, '\t').collect();
        let [kind, a, b, size, name] = f[..] else { return None };
        let src = match kind {
            "p" => Remote::Path(a.to_string()),
            "l" => Remote::Link { url: a.to_string(), path: (!b.is_empty()).then(|| b.to_string()) },
            _ => return None,
        };
        let size = size.parse().ok()?;
        Some(Item { name: name.to_string(), size, src, down: size, sound_only: false, raw: false, secs: 0.0, length: 0.0, bpm: 0.0 })
    }

    /// Its song's id: the same file (by where it is and its size) always the same song.
    pub fn song_id(&self) -> i64 {
        crate::store::hash_id(&format!("dropbox:{}", self.key()))
    }
}

/// A song playing from Dropbox: its sound, brought down now (a video: only the sound, as `import` does).
pub fn fetch(key: &str) -> Result<Vec<u8>, String> {
    let it = Item::from_key(key).ok_or("that Dropbox song can't be read")?;
    let dir = std::env::temp_dir().join(format!("backline_dbx_{}", it.song_id().unsigned_abs()));
    let _ = std::fs::remove_dir_all(&dir);
    // (how far along, for the loading line; stopped from its row)
    let (done, total) = crate::sources::load_counters();
    let stop = crate::sources::load_stop();
    let r = import(&it, &dir, &done, &total, &stop).and_then(|p| std::fs::read(&p).map_err(|e| e.to_string()));
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// Save a file that's already played (its sound in the song store) without bringing it down again: an audio file
/// as it is, a video's sound as M4A (or FLAC, when its sound wasn't AAC).
pub fn save_from(it: &Item, dir: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("can't make {} ({})", dir.display(), e))?;
    let stem = Path::new(&it.name).file_stem().and_then(|s| s.to_str()).unwrap_or("Dropbox").to_string();
    let e = ext(&it.name);
    let e = if !crate::soundcopy::VIDEO_EXT.contains(&e.as_str()) {
        e
    } else if bytes.starts_with(b"fLaC") {
        "flac".to_string()
    } else {
        "m4a".to_string()
    };
    let out = free(dir, &stem, &e);
    std::fs::write(&out, bytes).map_err(|e| format!("can't write {} ({})", out.display(), e))?;
    Ok(out)
}

fn log(s: &str) {
    crate::api::log(s);
}

impl Item {
    /// About how long bringing it down takes, in seconds.
    pub fn time(&self) -> f64 {
        if self.secs > 0.0 {
            self.secs
        } else {
            crate::soundcopy::secs(self.size.div_ceil(8 << 20) as usize, self.size)
        }
    }
}

/// A wait as people say it: "a few seconds", "about 40 seconds", "about 4 minutes".
pub fn time_words(secs: f64) -> String {
    if secs < 10.0 {
        "a few seconds".into()
    } else if secs < 90.0 {
        format!("about {} seconds", (secs / 10.0).round() as u64 * 10)
    } else {
        format!("about {} minutes", (secs / 60.0).round() as u64)
    }
}

/// Sizes as people read them: "850 KB", "85 MB", "4.2 GB".
pub fn size_words(b: u64) -> String {
    let mb = b as f64 / 1048576.0;
    if mb < 1.0 {
        format!("{} KB", (b / 1024).max(1))
    } else if mb < 1000.0 {
        format!("{:.0} MB", mb.max(1.0))
    } else {
        format!("{:.1} GB", mb / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_tempos_read() {
        // an AIFF as Logic bounces it: the sound first, the tempo marker after it (brought in a second ask)
        let mut f = b"FORM\0\0\0\0AIFF".to_vec();
        let mut comm = vec![0, 2];
        comm.extend(13_383_639u32.to_be_bytes());
        comm.extend([0, 24, 0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]);
        f.extend(b"COMM");
        f.extend((comm.len() as u32).to_be_bytes());
        f.extend(&comm);
        f.extend(b"SSND");
        f.extend(200_000u32.to_be_bytes());
        f.extend(vec![0u8; 200_000]);
        let name = b"Tempo: 155.0";
        let mut mark = vec![0, 1, 0, 1, 0, 0, 0, 0, name.len() as u8];
        mark.extend(name);
        if mark.len() % 2 == 1 {
            mark.push(0);
        }
        f.extend(b"MARK");
        f.extend((mark.len() as u32).to_be_bytes());
        f.extend(&mark);
        let size = f.len() as u64;
        let asks = std::cell::Cell::new(0);
        let read = |a: u64, b: u64| -> Result<Vec<u8>, String> {
            asks.set(asks.get() + 1);
            Ok(f[a as usize..b.min(size) as usize].to_vec())
        };
        let (len, bpm) = sound_info(&read, size);
        assert!((len - 303.49).abs() < 0.1, "{}", len);
        assert_eq!(bpm, 155.0);
        assert_eq!(asks.get(), 2);
        // a WAV loop with its acid chunk: 2 s at 48 kHz, 16-bit stereo
        let mut w = b"RIFF\0\0\0\0WAVE".to_vec();
        let mut fmt = vec![1, 0, 2, 0];
        fmt.extend(48_000u32.to_le_bytes());
        fmt.extend(192_000u32.to_le_bytes());
        fmt.extend([4, 0, 16, 0]);
        w.extend(b"fmt ");
        w.extend((fmt.len() as u32).to_le_bytes());
        w.extend(&fmt);
        let mut acid = vec![0u8; 20];
        acid.extend(92.5f32.to_le_bytes());
        w.extend(b"acid");
        w.extend((acid.len() as u32).to_le_bytes());
        w.extend(&acid);
        w.extend(b"data");
        w.extend(384_000u32.to_le_bytes());
        w.extend(vec![0u8; 384_000]);
        let size = w.len() as u64;
        let read = |a: u64, b: u64| -> Result<Vec<u8>, String> { Ok(w[a as usize..b.min(size) as usize].to_vec()) };
        let (len, bpm) = sound_info(&read, size);
        assert!((len - 2.0).abs() < 0.01, "{}", len);
        assert_eq!(bpm, 92.5);
    }

    #[test]
    fn keys_come_back() {
        for src in [Remote::Path("/jazz lessons/a b.mp4".into()), Remote::Link { url: "https://www.dropbox.com/scl/fo/x?rlkey=1".into(), path: Some("/take 1.wav".into()) }, Remote::Link { url: "https://www.dropbox.com/s/y".into(), path: None }] {
            let it = Item { name: "a b.mp4".into(), size: 1234, src, down: 99, sound_only: true, raw: false, secs: 0.0, length: 0.0, bpm: 0.0 };
            let back = Item::from_key(&it.key()).unwrap();
            assert_eq!(back.key(), it.key());
            assert_eq!(back.song_id(), it.song_id());
        }
        assert!(Item::from_key("junk").is_none());
    }

    #[test]
    fn home_addresses() {
        assert_eq!(home_path("https://www.dropbox.com/home"), Some((String::new(), None)));
        assert_eq!(home_path("https://www.dropbox.com/home/Jazz%20Lessons/"), Some(("/Jazz Lessons".into(), None)));
        assert_eq!(
            home_path("https://www.dropbox.com/home/Jazz%20Lessons?preview=take+1.mp4"),
            Some(("/Jazz Lessons".into(), Some("take 1.mp4".into())))
        );
        assert_eq!(home_path("https://www.dropbox.com/homework"), None);
        assert_eq!(home_path("https://www.dropbox.com/scl/fo/abc/xyz?rlkey=1"), None);
        assert_eq!(home_path("https://example.com/home/x"), None);
    }

    #[test]
    fn plain_text_errors_read() {
        let t = "Error in call to API function \"files/list_folder\": Your app (ID: 1) is not permitted to access this endpoint because it does not have the required scope 'files.metadata.read'. The owner of the app can enable the scope.";
        assert!(said("files/list_folder", 400, t).contains("files.metadata.read permission"));
        let t = "Error in call to API function \"files/list_folder\": request body: path: wrong. More words";
        assert_eq!(said("files/list_folder", 400, t), "Dropbox answered 400: request body: path: wrong");
    }

    #[test]
    fn dropbox_links_are_known() {
        assert!(is_link("https://www.dropbox.com/scl/fi/abc123/Lesson.mp4?rlkey=xyz&dl=0"));
        assert!(is_link("https://www.dropbox.com/s/abc/song.mp3?dl=0"));
        assert!(is_link("https://www.dropbox.com/scl/fo/abc/def?rlkey=1"));
        assert!(!is_link("https://www.dropbox.com/home"));
        assert!(!is_link("https://evil.example/www.dropbox.com/s/x"));
    }

    #[test]
    fn headers_keep_to_ascii() {
        assert_eq!(header_json(&json!({ "path": "/caf\u{e9}" })), r#"{"path":"/caf\u00e9"}"#);
        assert_eq!(header_json(&json!({ "p": "\u{1F3B8}" })), r#"{"p":"\ud83c\udfb8"}"#);
    }

    #[test]
    fn sizes_read_plainly() {
        assert_eq!(size_words(900 * 1024), "900 KB");
        assert_eq!(size_words(85 << 20), "85 MB");
        assert_eq!(size_words(4300 << 20), "4.2 GB");
    }

    #[test]
    fn secrets_differ() {
        let (a, b) = (secret(), secret());
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
    }
}
