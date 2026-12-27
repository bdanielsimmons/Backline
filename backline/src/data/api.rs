//! Tidal API layer: device-code login, token refresh, browsing, stream URLs.
//! Unofficial endpoints (same ones the Tidal apps and the `tidalapi` Python lib use).

use base64::Engine as _;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub type Res<T> = Result<T, String>;

const API: &str = "https://api.tidal.com/v1";
/// The library's row of what is new from the artists you follow.
pub const NEW_FROM_FOLLOWED: &str = "New from artists you follow";
const AUTH: &str = "https://auth.tidal.com/v1/oauth2";
// Public client credentials as published in the open-source `tidalapi` library.
// Tidal rotates these occasionally. Override without recompiling by creating
// <config dir>/backline/credentials.json: {"client_id":"...","client_secret":"..."}
const DEFAULT_CLIENT_ID: &str = "fX2JxdmntZWK0ixT";
const DEFAULT_CLIENT_SECRET: &str = "1Nn9AfDAjxrgJFJbKNWLeAyKGVGmINuXPPLHVXAvxAg=";
const SCOPE: &str = "r_usr w_usr w_sub";

fn e2s<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn config_dir() -> PathBuf {
    // BACKLINE_HOME: use another folder instead (a clean, empty profile for recording demos)
    if let Some(home) = std::env::var_os("BACKLINE_HOME") {
        return PathBuf::from(home);
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("backline")
}

/// Append a line to %APPDATA%\backline\log.txt (handy when something won't play).
static LOG_RING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Offline mode (you chose it): nothing goes out to the internet - every request stops here.
pub static OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// What a request says in offline mode.
pub const OFFLINE_MSG: &str = "You're offline";

/// In offline mode: stop before anything goes out.
pub fn guard() -> Res<()> {
    if OFFLINE.load(std::sync::atomic::Ordering::Relaxed) {
        Err(OFFLINE_MSG.to_string())
    } else {
        Ok(())
    }
}

/// Did this fail because there is no internet (nothing reached the server), rather than the server saying no?
pub fn no_internet(e: &str) -> bool {
    let e = e.to_lowercase();
    ["error sending request", "dns", "timed out", "connection refused", "connect error", "no such host", "network is unreachable"]
        .iter()
        .any(|w| e.contains(w))
}

/// Tidal turned a song away for being asked too often (its 429, "too many requests"): until when no song is asked of
/// it at all, and how many times in a row (a minute the first time, twice as long each time after, up to a quarter
/// of an hour; a song that comes clears it). The laptop once asked for one song thousands of times in a few minutes
/// and Tidal shut it out for over half an hour (owner, 2026-12-27).
static PLAY_COOL: Mutex<Option<(std::time::Instant, u32)>> = Mutex::new(None);

/// The words a turned-away song's error starts with (see `too_often`).
pub const TOO_OFTEN: &str = "429 too often";

/// Whether an error is Tidal turning Backline away for asking too often, rather than not being there.
pub fn too_often(e: &str) -> bool {
    e.starts_with("429 ")
}

/// Seconds till songs are asked of Tidal again, when it turned one away lately.
pub fn play_cooling() -> Option<u64> {
    let c = PLAY_COOL.lock().unwrap_or_else(|e| e.into_inner());
    c.and_then(|(until, _)| until.checked_duration_since(std::time::Instant::now())).map(|d| d.as_secs() + 1)
}

fn play_cool_more() {
    let mut c = PLAY_COOL.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.map_or(1, |(_, n)| (n + 1).min(5));
    let secs = (60u64 << (n - 1)).min(900);
    *c = Some((std::time::Instant::now() + Duration::from_secs(secs), n));
    log(&format!("tidal: songs turned away for being asked too often; none asked for {} s", secs));
}

fn play_cool_clear() {
    *PLAY_COOL.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// An error in plain words: no internet said as such (a network library's own words otherwise).
pub fn plain(e: &str) -> String {
    if no_internet(e) {
        "NO INTERNET - TRY AGAIN WHEN YOU'RE ONLINE".to_string()
    } else {
        e.to_string()
    }
}

fn track_row(t: &Track) -> Value {
    json!({
        "id": t.id, "title": t.title, "artist": t.artist, "album": t.album, "cover": t.cover,
        "duration": t.duration, "artists": t.artists.iter().map(|a| json!([a.0, a.1])).collect::<Vec<_>>(),
    })
}

/// Your Tidal liked songs as last loaded, kept on this computer so the library still shows with no internet.
pub fn save_liked(tracks: &[Track]) {
    let rows: Vec<Value> = tracks.iter().map(track_row).collect();
    let _ = std::fs::write(config_dir().join("tidal_liked.json"), Value::Array(rows).to_string());
    crate::cache::know(tracks);
}

/// The liked songs kept by `save_liked` (empty if none).
pub fn load_liked() -> Vec<Track> {
    load_tracks("tidal_liked.json")
}

pub fn load_tracks_file(file: &str) -> Vec<Track> {
    load_tracks(file)
}

fn load_tracks(file: &str) -> Vec<Track> {
    let Ok(b) = std::fs::read(config_dir().join(file)) else { return Vec::new() };
    let Ok(Value::Array(rows)) = serde_json::from_slice::<Value>(&b) else { return Vec::new() };
    rows.iter()
        .map(|v| Track {
            id: v["id"].as_i64().unwrap_or(0),
            title: v["title"].as_str().unwrap_or_default().to_string(),
            artist: v["artist"].as_str().unwrap_or_default().to_string(),
            album: v["album"].as_str().unwrap_or_default().to_string(),
            cover: v["cover"].as_str().unwrap_or_default().to_string(),
            duration: v["duration"].as_f64().unwrap_or(0.0) as f32,
            artists: v["artists"]
                .as_array()
                .map(|a| a.iter().map(|x| (x[0].as_i64().unwrap_or(0), x[1].as_str().unwrap_or_default().to_string())).collect())
                .unwrap_or_default(),
            qid: 0,
            gone: false,
        })
        .filter(|t| t.id != 0)
        .collect()
}

pub fn log(msg: &str) {
    use std::io::Write;
    let t = now() % 86400; // UTC time of day
    let line = format!("[{:02}:{:02}:{:02}] {}", t / 3600, (t / 60) % 60, t % 60, msg);
    if let Ok(mut r) = LOG_RING.lock() {
        r.push(line.clone());
        let n = r.len();
        if n > 400 {
            r.drain(0..n - 400);
        }
    }
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("log.txt")) {
        let _ = writeln!(f, "{}", line);
    }
}

/// Everything logged this run (shown by the LOG button).
pub fn log_text() -> String {
    LOG_RING.lock().map(|r| r.join("\n")).unwrap_or_default()
}

// ---------------------------------------------------------------- data types

#[derive(Clone, Default)]
pub struct Track {
    pub id: i64,
    pub title: String,
    /// the main artist (what lookups search by)
    pub artist: String,
    /// everyone credited on the track, main artist first (Tidal tracks; empty for files, YouTube...)
    pub artists: Vec<(i64, String)>,
    pub album: String,
    pub cover: String,
    pub duration: f32,
    /// a copy you added to the queue (Play next / Add to queue) has its own number, so it can leave the queue
    /// once played without taking the playlist's own copy with it; 0 for everything else
    pub qid: u64,
    /// a Tidal song Tidal can't stream any more (still in your lists: shown greyed, and skipped unless a copy is kept
    /// on this computer)
    pub gone: bool,
}

impl Track {
    /// All the artists, kept short: "A", "A & B", "A, B & C", then "A, B, C +2".
    /// Everyone credited, written out in full ("A, B & C"), for a file's artist tag.
    pub fn artist_line(&self) -> String {
        let names: Vec<&str> = self.artists.iter().map(|a| a.1.as_str()).collect();
        match names.len() {
            0 => self.artist.clone(),
            1 => names[0].to_string(),
            n => format!("{} & {}", names[..n - 1].join(", "), names[n - 1]),
        }
    }

    /// The artist, then the album when it's known ("Artist · Album"): the line under the song in every Now Playing.
    pub fn artist_album(&self) -> String {
        if self.album.is_empty() {
            self.artists_text()
        } else {
            format!("{} · {}", self.artists_text(), self.album)
        }
    }

    pub fn artists_text(&self) -> String {
        let names: Vec<&str> = self.artists.iter().map(|a| a.1.as_str()).collect();
        match names.len() {
            0 => self.artist.clone(),
            1 => names[0].to_string(),
            n @ (2 | 3) => format!("{} & {}", names[..n - 1].join(", "), names[n - 1]),
            n => format!("{} +{}", names[..3].join(", "), n - 3),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Album,
    Playlist,
    Artist,
    Mix,
}

/// Where "Go to ..." in a track's right-click menu leads.
#[derive(Clone, Copy)]
pub enum GoTo {
    Album,
    Artist,
    Radio,
}

#[derive(Clone)]
pub struct Card {
    pub kind: Kind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub image: String,
}

/// A piece of an artist's bio: its words, and the artist or album they link to, if any.
#[derive(Clone)]
pub struct BioBit {
    pub text: String,
    pub link: Option<Card>,
}

/// Tidal's bio text cut into plain words and links: `[wimpLink artistId="1"]Name[/wimpLink]` (or albumId) becomes
/// a link to that artist or album; line breaks start a new line.
pub fn parse_bio(text: &str) -> Vec<BioBit> {
    let text = text.replace("<br/>", "\n").replace("<br />", "\n").replace("<br>", "\n");
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("[wimpLink ") {
        if i > 0 {
            out.push(BioBit { text: rest[..i].to_string(), link: None });
        }
        let after = &rest[i..];
        let (Some(close), Some(end)) = (after.find(']'), after.find("[/wimpLink]")) else { break };
        if end < close {
            break;
        }
        let attrs = &after[..close];
        let name = after[close + 1..end].to_string();
        let id_of = |k: &str| {
            attrs.find(k).map(|p| {
                attrs[p + k.len()..]
                    .trim_start_matches(['=', '"', '\\'])
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>()
            })
        };
        let link = match (id_of("artistId"), id_of("albumId")) {
            (Some(id), _) if !id.is_empty() => {
                Some(Card { kind: Kind::Artist, id, title: name.clone(), subtitle: "Artist".to_string(), image: String::new() })
            }
            (_, Some(id)) if !id.is_empty() => {
                Some(Card { kind: Kind::Album, id, title: name.clone(), subtitle: String::new(), image: String::new() })
            }
            _ => None,
        };
        out.push(BioBit { text: name, link });
        rest = &after[end + "[/wimpLink]".len()..];
    }
    if !rest.is_empty() {
        out.push(BioBit { text: rest.to_string(), link: None });
    }
    out
}

#[derive(Clone, Default)]
pub struct Page {
    pub title: String,
    pub subtitle: String,
    pub image: String,
    pub tracks: Vec<Track>,
    pub rows: Vec<(String, Vec<Card>)>,
    /// The "Your Library" page (shown with MY TRACKS / LISTS / ALBUMS / ARTISTS tabs).
    pub library: bool,
    /// an artist's page: the picture is shown round
    pub artist: bool,
    /// an artist's page: their id, their bio (empty when Tidal has none), their radio, and whether you follow them
    pub artist_id: String,
    pub bio: Vec<BioBit>,
    pub radio: Option<Card>,
    pub following: bool,
    /// Total number of liked songs on Tidal (only set on the library page).
    pub total: usize,
    /// an album or playlist page: what was opened, whether it is in your Tidal albums / playlists (None: it is one
    /// of your own playlists, nothing to save), and the album's artist (the name under the title opens them)
    pub card: Option<Card>,
    pub saved: Option<bool>,
    pub by: Option<Card>,
}

pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub url: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[derive(Clone, Default)]
struct Session {
    client_id: String,
    client_secret: String,
    access_token: String,
    refresh_token: String,
    expires_at: u64,
    user_id: i64,
    country: String,
}

impl Session {
    fn to_json(&self) -> Value {
        json!({
            "client_id": self.client_id,
            "client_secret": self.client_secret,
            "access_token": self.access_token,
            "refresh_token": self.refresh_token,
            "expires_at": self.expires_at,
            "user_id": self.user_id,
            "country": self.country,
        })
    }

    fn from_json(v: &Value) -> Option<Session> {
        Some(Session {
            client_id: v["client_id"].as_str()?.to_string(),
            client_secret: v["client_secret"].as_str()?.to_string(),
            access_token: v["access_token"].as_str()?.to_string(),
            refresh_token: v["refresh_token"].as_str().unwrap_or("").to_string(),
            expires_at: v["expires_at"].as_u64().unwrap_or(0),
            user_id: v["user_id"].as_i64().unwrap_or(0),
            country: v["country"].as_str().unwrap_or("").to_string(),
        })
    }
}

// ------------------------------------------------------------------- helpers

pub fn cover_url(uuid: &str, size: u32) -> String {
    image_url(uuid, size, size)
}

fn image_url(uuid: &str, w: u32, h: u32) -> String {
    if uuid.is_empty() {
        return String::new();
    }
    if uuid.starts_with("http") || uuid.starts_with("file:") || uuid.starts_with("img:") {
        return uuid.to_string(); // YouTube thumbnails are full URLs already
    }
    format!("https://resources.tidal.com/images/{}/{}x{}.jpg", uuid.replace('-', "/"), w, h)
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

/// Many endpoints wrap the real object: {"item": {...}}, {"data": {...}}, {"playlist": {...}}
fn unwrap(v: &Value) -> &Value {
    for k in ["item", "data", "playlist"] {
        if let Some(x) = v.get(k) {
            if x.is_object() {
                return x;
            }
        }
    }
    v
}

fn parse_track(v: &Value) -> Option<Track> {
    if v["type"].as_str() == Some("video") {
        return None;
    }
    let t = unwrap(v);
    let id = t["id"].as_i64()?;
    t.get("album")?;
    let mut title = t["title"].as_str()?.to_string();
    if let Some(ver) = t["version"].as_str() {
        if !ver.is_empty() {
            title = format!("{} ({})", title, ver);
        }
    }
    let artist = t["artist"]["name"].as_str().or_else(|| t["artists"][0]["name"].as_str()).unwrap_or("").to_string();
    let mut artists: Vec<(i64, String)> =
        arr(&t["artists"]).iter().filter_map(|a| Some((a["id"].as_i64()?, a["name"].as_str()?.to_string()))).collect();
    if artists.is_empty() {
        if let Some(id) = t["artist"]["id"].as_i64() {
            artists.push((id, artist.clone()));
        }
    }
    // tempo and key, when Tidal has them for this track
    let bpm = t["bpm"].as_f64().filter(|b| *b > 0.0).map(|b| b.round() as u16);
    let key = t["key"].as_str().and_then(|k| crate::meta::parse_key(k, t["keyScale"].as_str().unwrap_or("")));
    if bpm.is_some() || key.is_some() {
        crate::meta::from_tidal(id, bpm, key);
    }
    Some(Track {
        id,
        title,
        artist,
        artists,
        album: t["album"]["title"].as_str().unwrap_or("").to_string(),
        cover: t["album"]["cover"].as_str().unwrap_or("").to_string(),
        duration: t["duration"].as_f64().unwrap_or(0.0) as f32,
        qid: 0,
        gone: t["allowStreaming"].as_bool() == Some(false) || t["streamReady"].as_bool() == Some(false),
    })
}

/// Parse "[mm:ss.xx] text" lines (LRC) into (seconds, text), sorted by time.
fn parse_lrc(s: &str) -> Vec<(f32, String)> {
    let mut out: Vec<(f32, String)> = Vec::new();
    for line in s.lines() {
        let mut rest = line.trim();
        let mut times: Vec<f32> = Vec::new();
        while rest.starts_with('[') {
            match rest.find(']') {
                Some(end) => {
                    if let Some((m, sec)) = rest[1..end].split_once(':') {
                        if let (Ok(m), Ok(sec)) = (m.trim().parse::<f32>(), sec.trim().parse::<f32>()) {
                            times.push(m * 60.0 + sec);
                        }
                    }
                    rest = rest[end + 1..].trim_start();
                }
                None => break,
            }
        }
        for t in times {
            out.push((t, rest.to_string()));
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Tidal's credits list: [{"type": "Producer", "contributors": [{"name": ...}, ...]}, ...]
fn parse_credits(v: &Value) -> Vec<(String, String)> {
    arr(v)
        .iter()
        .filter_map(|role| {
            let names: Vec<&str> = arr(&role["contributors"]).iter().filter_map(|p| p["name"].as_str()).collect();
            // some roles arrive squashed ("BassVocalist"): space them out
            let mut role_name = String::new();
            for (i, c) in role["type"].as_str()?.chars().enumerate() {
                if i > 0 && c.is_uppercase() && !role_name.ends_with(' ') {
                    role_name.push(' ');
                }
                role_name.push(c);
            }
            (!names.is_empty()).then(|| (role_name, names.join(", ")))
        })
        .collect()
}

fn tracks_from(items: &[Value]) -> Vec<Track> {
    items.iter().filter_map(parse_track).collect()
}

/// Where a track sits in a playlist's items (everything in it counts, videos too): its `nth` time there, or its
/// last when it is there fewer times now.
fn item_at(items: &[Value], id: i64, nth: usize) -> Option<usize> {
    let at: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, v)| v["type"].as_str() != Some("video") && unwrap(v)["id"].as_i64() == Some(id))
        .map(|(i, _)| i)
        .collect();
    at.get(nth).or(at.last()).copied()
}

fn parse_card(v: &Value) -> Option<Card> {
    let v = unwrap(v);
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();

    if let Some(uuid) = v["uuid"].as_str() {
        let image = if let Some(sq) = v["squareImage"].as_str() {
            image_url(sq, 320, 320)
        } else if let Some(im) = v["image"].as_str() {
            image_url(im, 320, 214)
        } else {
            String::new()
        };
        let subtitle = match v["numberOfTracks"].as_u64() {
            Some(n) => format!("{} tracks", n),
            None => "Playlist".to_string(),
        };
        return Some(Card { kind: Kind::Playlist, id: uuid.to_string(), title: s("title"), subtitle, image });
    }

    if v["mixType"].is_string() || (v["id"].is_string() && v["images"].is_object()) {
        let imgs = &v["images"];
        let image = imgs["MEDIUM"]["url"]
            .as_str()
            .or_else(|| imgs["LARGE"]["url"].as_str())
            .or_else(|| imgs["SMALL"]["url"].as_str())
            .unwrap_or("")
            .to_string();
        let title = v["title"].as_str().or_else(|| v["titleTextInfo"]["text"].as_str()).unwrap_or("Mix").to_string();
        let subtitle = v["subTitle"].as_str().or_else(|| v["subTitleTextInfo"]["text"].as_str()).unwrap_or("Mix").to_string();
        return Some(Card { kind: Kind::Mix, id: s("id"), title, subtitle, image });
    }

    if v["cover"].is_string() && v["title"].is_string() && v["id"].is_number() && v.get("album").is_none() {
        let artist = v["artist"]["name"].as_str().or_else(|| v["artists"][0]["name"].as_str()).unwrap_or("").to_string();
        return Some(Card {
            kind: Kind::Album,
            id: v["id"].as_i64()?.to_string(),
            title: s("title"),
            subtitle: artist,
            image: image_url(v["cover"].as_str().unwrap_or(""), 320, 320),
        });
    }

    // artists have a name (everything else has a title); many have no photo, only a stand-in album cover
    if v["name"].is_string() && v["id"].is_number() && v.get("title").is_none() {
        let pic = v["picture"].as_str().or_else(|| v["selectedAlbumCoverFallback"].as_str()).unwrap_or("");
        return Some(Card {
            kind: Kind::Artist,
            id: v["id"].as_i64()?.to_string(),
            title: s("name"),
            subtitle: "Artist".to_string(),
            image: image_url(pic, 320, 320),
        });
    }
    None
}

fn cards_from(items: &[Value]) -> Vec<Card> {
    items.iter().filter_map(parse_card).collect()
}

// ----------------------------------------------------------------------- Api

#[derive(Clone)]
pub struct Api {
    http: reqwest::blocking::Client,
    session: Arc<Mutex<Session>>,
}

impl Api {
    pub fn new() -> Api {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("Mozilla/5.0 (backline)")
            .build()
            .expect("http client");

        // a long log starts again, the last one kept beside it as log.old.txt (what led up to a crash survives)
        if let Ok(m) = std::fs::metadata(config_dir().join("log.txt")) {
            if m.len() > 200_000 {
                let _ = std::fs::remove_file(config_dir().join("log.old.txt"));
                let _ = std::fs::rename(config_dir().join("log.txt"), config_dir().join("log.old.txt"));
            }
        }
        let mut s = Session {
            client_id: DEFAULT_CLIENT_ID.to_string(),
            client_secret: DEFAULT_CLIENT_SECRET.to_string(),
            ..Default::default()
        };
        if let Some(saved) = std::fs::read_to_string(config_dir().join("session.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| Session::from_json(&v))
        {
            s = saved;
        }
        if let Some(c) = std::fs::read_to_string(config_dir().join("credentials.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            if let (Some(i), Some(sec)) = (c["client_id"].as_str(), c["client_secret"].as_str()) {
                s.client_id = i.to_string();
                s.client_secret = sec.to_string();
            }
        }
        Api { http, session: Arc::new(Mutex::new(s)) }
    }

    pub fn has_token(&self) -> bool {
        !self.session.lock().unwrap().access_token.is_empty()
    }

    fn uid(&self) -> i64 {
        self.session.lock().unwrap().user_id
    }

    fn creds(&self) -> (String, String) {
        let s = self.session.lock().unwrap();
        (s.client_id.clone(), s.client_secret.clone())
    }

    fn save(&self) {
        let s = self.session.lock().unwrap().clone();
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("session.json"), s.to_json().to_string());
    }

    pub fn logout(&self) {
        {
            let mut s = self.session.lock().unwrap();
            s.access_token.clear();
            s.refresh_token.clear();
            s.expires_at = 0;
        }
        let _ = std::fs::remove_file(config_dir().join("session.json"));
    }

    // ---------------------------------------------------------------- login

    pub fn start_login(&self) -> Res<DeviceCode> {
        guard()?;
        let (cid, _) = self.creds();
        let r = self
            .http
            .post(format!("{}/device_authorization", AUTH))
            .form(&[("client_id", cid.as_str()), ("scope", SCOPE)])
            .send()
            .map_err(e2s)?;
        let st = r.status();
        let v: Value = r.json().map_err(e2s)?;
        if !st.is_success() {
            return Err(format!("Device login failed ({}): {}", st.as_u16(), v));
        }
        let mut url = v["verificationUriComplete"]
            .as_str()
            .or_else(|| v["verificationUri"].as_str())
            .unwrap_or("link.tidal.com")
            .to_string();
        if !url.starts_with("http") {
            url = format!("https://{}", url);
        }
        Ok(DeviceCode {
            device_code: v["deviceCode"].as_str().ok_or("no deviceCode in reply")?.to_string(),
            user_code: v["userCode"].as_str().unwrap_or("").to_string(),
            url,
            interval: v["interval"].as_u64().unwrap_or(2),
            expires_in: v["expiresIn"].as_u64().unwrap_or(300),
        })
    }

    /// Blocks, polling until the user approves in the browser.
    pub fn finish_login(&self, dc: &DeviceCode) -> Res<()> {
        guard()?;
        let deadline = now() + dc.expires_in;
        loop {
            if now() > deadline {
                return Err("Login timed out - try again.".to_string());
            }
            std::thread::sleep(Duration::from_secs(dc.interval.max(2)));
            let (cid, sec) = self.creds();
            let r = self
                .http
                .post(format!("{}/token", AUTH))
                .basic_auth(&cid, Some(&sec))
                .form(&[
                    ("client_id", cid.as_str()),
                    ("device_code", dc.device_code.as_str()),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("scope", SCOPE),
                ])
                .send()
                .map_err(e2s)?;
            let st = r.status();
            let v: Value = r.json().unwrap_or(Value::Null);
            if st.is_success() {
                self.apply_token(&v)?;
                self.save();
                return Ok(());
            }
            let err = v["error"].as_str().unwrap_or("");
            if err == "authorization_pending" || err == "slow_down" {
                continue;
            }
            return Err(format!("Login failed: {}", v));
        }
    }

    fn apply_token(&self, v: &Value) -> Res<()> {
        let at = v["access_token"].as_str().ok_or("no access_token in reply")?;
        let mut s = self.session.lock().unwrap();
        s.access_token = at.to_string();
        if let Some(rt) = v["refresh_token"].as_str() {
            s.refresh_token = rt.to_string();
        }
        s.expires_at = now() + v["expires_in"].as_u64().unwrap_or(3600);
        if let Some(u) = v["user"]["userId"].as_i64().or_else(|| v["user_id"].as_i64()) {
            s.user_id = u;
        }
        if let Some(c) = v["user"]["countryCode"].as_str() {
            s.country = c.to_string();
        }
        Ok(())
    }

    fn refresh(&self) -> Res<()> {
        guard()?;
        let (cid, sec) = self.creds();
        let rt = self.session.lock().unwrap().refresh_token.clone();
        if rt.is_empty() {
            return Err("Session expired - log in again.".to_string());
        }
        let r = self
            .http
            .post(format!("{}/token", AUTH))
            .basic_auth(&cid, Some(&sec))
            .form(&[
                ("client_id", cid.as_str()),
                ("refresh_token", rt.as_str()),
                ("grant_type", "refresh_token"),
                ("scope", SCOPE),
            ])
            .send()
            .map_err(e2s)?;
        let st = r.status();
        let v: Value = r.json().unwrap_or(Value::Null);
        if !st.is_success() {
            return Err(format!("Session expired ({}). Log in again.", st.as_u16()));
        }
        self.apply_token(&v)?;
        self.save();
        Ok(())
    }

    /// Fills in user id + country. Doubles as "is my token still good?".
    pub fn refresh_info(&self) -> Res<()> {
        let v = self.get("/sessions", &[])?;
        {
            let mut s = self.session.lock().unwrap();
            if let Some(c) = v["countryCode"].as_str() {
                s.country = c.to_string();
            }
            if let Some(u) = v["userId"].as_i64() {
                s.user_id = u;
            }
        }
        self.save();
        Ok(())
    }

    // -------------------------------------------------------------- requests

    pub fn get(&self, path: &str, params: &[(&str, &str)]) -> Res<Value> {
        guard()?;
        let (exp, has_rt) = {
            let s = self.session.lock().unwrap();
            (s.expires_at, !s.refresh_token.is_empty())
        };
        if has_rt && exp > 0 && exp < now() + 60 {
            let _ = self.refresh();
        }
        for attempt in 0..2 {
            let (tok, country) = {
                let s = self.session.lock().unwrap();
                (s.access_token.clone(), s.country.clone())
            };
            let mut q: Vec<(&str, &str)> = params.to_vec();
            if !country.is_empty() {
                q.push(("countryCode", country.as_str()));
            }
            let t0 = std::time::Instant::now();
            let url = if path.starts_with("https://") { path.to_string() } else { format!("{}{}", API, path) };
            let r = match self.http.get(url).bearer_auth(&tok).query(&q).send() {
                Ok(r) => r,
                Err(e) => {
                    log(&format!("GET {} failed to send: {}", path, e));
                    return Err(e.to_string());
                }
            };
            let st = r.status();
            log(&format!("GET {} -> {} ({} ms)", path, st.as_u16(), t0.elapsed().as_millis()));
            if st.as_u16() == 401 && attempt == 0 {
                self.refresh()?;
                continue;
            }
            if !st.is_success() {
                let t = r.text().unwrap_or_default();
                log(&format!("  error body: {}", t.chars().take(300).collect::<String>()));
                return Err(format!("{} {}: {}", st.as_u16(), path, t.chars().take(160).collect::<String>()));
            }
            return r.json::<Value>().map_err(e2s);
        }
        Err("Unauthorized".to_string())
    }

    fn paged(&self, path: &str, extra: &[(&str, &str)], max: usize) -> Res<Vec<Value>> {
        let mut out: Vec<Value> = Vec::new();
        let mut off = 0usize;
        loop {
            let offs = off.to_string();
            let mut p: Vec<(&str, &str)> = extra.to_vec();
            p.push(("limit", "100"));
            p.push(("offset", offs.as_str()));
            let v = self.get(path, &p)?;
            let items = arr(&v["items"]).to_vec();
            let n = items.len();
            out.extend(items);
            off += n;
            let total = v["totalNumberOfItems"].as_u64().unwrap_or(0) as usize;
            if n == 0 || off >= max || (total > 0 && off >= total) || (total == 0 && n < 100) {
                break;
            }
        }
        Ok(out)
    }

    /// Raw bytes of any URL (cover art, audio file).
    pub fn fetch(&self, url: &str) -> Res<Vec<u8>> {
        self.fetch_counted(url, &Default::default(), &Default::default())
    }

    /// `fetch`, counting the bytes as they come (`done`) of how many (`total`, when the server says).
    pub fn fetch_counted(
        &self,
        url: &str,
        done: &std::sync::atomic::AtomicU64,
        total: &std::sync::atomic::AtomicU64,
    ) -> Res<Vec<u8>> {
        use std::io::Read;
        use std::sync::atomic::Ordering::Relaxed;
        guard()?;
        let mut r = self.http.get(url).timeout(Duration::from_secs(600)).send().map_err(e2s)?.error_for_status().map_err(e2s)?;
        let n = r.content_length().unwrap_or(0);
        total.store(n, Relaxed);
        let mut out = Vec::with_capacity(n.min(1 << 30) as usize);
        let mut buf = vec![0u8; 256 << 10];
        loop {
            let k = r.read(&mut buf).map_err(e2s)?;
            if k == 0 {
                break;
            }
            out.extend_from_slice(&buf[..k]);
            done.fetch_add(k as u64, Relaxed);
        }
        Ok(out)
    }

    // ----------------------------------------------------------------- pages

    pub fn home(&self) -> Res<Page> {
        let mut p = Page { title: "Home".to_string(), ..Default::default() };
        if let Ok(v) = self.get("/pages/home", &[("deviceType", "BROWSER"), ("locale", "en_US")]) {
            for row in arr(&v["rows"]) {
                for m in arr(&row["modules"]) {
                    let title = m["title"].as_str().unwrap_or("");
                    let cards = cards_from(arr(&m["pagedList"]["items"]));
                    if !title.is_empty() && !cards.is_empty() {
                        p.rows.push((title.to_string(), cards));
                    }
                }
            }
        }
        if p.rows.is_empty() {
            // Home feed format changed or unavailable: fall back to the library.
            return self.library();
        }
        Ok(p)
    }

    pub fn my_playlists(&self) -> Res<Vec<Card>> {
        let uid = self.uid();
        // (Tidal gives at most 50 at a time: a page at a time; asking for more is turned down)
        if let Ok(items) = self.paged50(&format!("/users/{}/playlistsAndFavoritePlaylists", uid)) {
            let c = cards_from(&items);
            if !c.is_empty() {
                return Ok(c);
            }
        }
        let mut out: Vec<Card> = Vec::new();
        let mut last_err = String::new();
        for p in ["playlists", "favorites/playlists"] {
            match self.paged50(&format!("/users/{}/{}", uid, p)) {
                Ok(items) => out.extend(cards_from(&items)),
                Err(e) => last_err = e,
            }
        }
        if out.is_empty() && !last_err.is_empty() {
            return Err(last_err);
        }
        Ok(out)
    }

    /// Every item of a list Tidal gives 50 at a time (up to 500).
    fn paged50(&self, path: &str) -> Res<Vec<Value>> {
        let mut out: Vec<Value> = Vec::new();
        for page in 0..10 {
            let off = (page * 50).to_string();
            let v = self.get(path, &[("limit", "50"), ("offset", off.as_str())])?;
            let items = arr(&v["items"]).to_vec();
            let n = items.len();
            out.extend(items);
            let total = v["totalNumberOfItems"].as_u64().unwrap_or(0) as usize;
            if n < 50 || (total > 0 && out.len() >= total) {
                break;
            }
        }
        Ok(out)
    }

    /// The playlists you made on Tidal (the ones you can add to): (id, name).
    pub fn own_playlists(&self) -> Res<Vec<(String, String)>> {
        // Tidal gives at most 50 at a time
        let mut out = Vec::new();
        for page in 0..10 {
            let off = (page * 50).to_string();
            let v = self.get(&format!("/users/{}/playlists", self.uid()), &[("limit", "50"), ("offset", off.as_str())])?;
            let items = arr(&v["items"]);
            out.extend(
                items
                    .iter()
                    .filter_map(|p| Some((p["uuid"].as_str()?.to_string(), p["title"].as_str().unwrap_or("").to_string()))),
            );
            if items.len() < 50 {
                break;
            }
        }
        Ok(out)
    }

    /// The token, country and user id for a change to your Tidal account (the token renewed first if it is about
    /// to run out).
    fn auth(&self) -> (String, String, i64) {
        let (exp, has_rt) = {
            let s = self.session.lock().unwrap();
            (s.expires_at, !s.refresh_token.is_empty())
        };
        if has_rt && exp > 0 && exp < now() + 60 {
            let _ = self.refresh();
        }
        let s = self.session.lock().unwrap();
        (s.access_token.clone(), s.country.clone(), s.user_id)
    }

    /// Add a track to one of your Tidal playlists (already in it: left as it is, unless `again`).
    pub fn playlist_add(&self, uuid: &str, id: i64, again: bool) -> Res<()> {
        self.playlist_add_all(uuid, &[id], again)
    }

    /// Whether a track is in one of your Tidal playlists already.
    pub fn playlist_has(&self, uuid: &str, id: i64) -> Res<bool> {
        let items = self.paged(&format!("/playlists/{}/items", uuid), &[], 10_000)?;
        Ok(item_at(&items, id, 0).is_some())
    }

    /// Add tracks to one of your Tidal playlists, in order, a batch at a time (those already in it are left as they
    /// are, unless `again`: then they're in it twice).
    pub fn playlist_add_all(&self, uuid: &str, ids: &[i64], again: bool) -> Res<()> {
        let dupes = if again { "ADD" } else { "SKIP" };
        guard()?;
        let (tok, country, _) = self.auth();
        for batch in ids.chunks(50) {
            // Tidal wants the playlist's current version with a change, so two edits never cross
            let etag = self.playlist_etag(uuid, &tok, &country)?;
            let idstr = batch.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            let r = self
                .http
                .post(format!("{}/playlists/{}/items", API, uuid))
                .bearer_auth(&tok)
                .header("If-None-Match", etag)
                .query(&[("countryCode", country.as_str())])
                .form(&[("trackIds", idstr.as_str()), ("onDupes", dupes), ("onArtifactNotFound", "SKIP")])
                .send()
                .map_err(e2s)?;
            let st = r.status();
            log(&format!("POST playlist {} {} item(s) ({}) -> {}", uuid, batch.len(), dupes, st.as_u16()));
            if !st.is_success() {
                return Err(format!("{}: {}", st.as_u16(), r.text().unwrap_or_default().chars().take(120).collect::<String>()));
            }
        }
        Ok(())
    }

    /// A playlist's current version (Tidal's ETag), which a change to it has to name.
    fn playlist_etag(&self, uuid: &str, tok: &str, country: &str) -> Res<String> {
        let head = self
            .http
            .get(format!("{}/playlists/{}", API, uuid))
            .bearer_auth(tok)
            .query(&[("countryCode", country)])
            .send()
            .map_err(e2s)?;
        Ok(head.headers().get("etag").and_then(|e| e.to_str().ok()).unwrap_or("*").to_string())
    }

    /// Give one of your Tidal playlists a new name (its description stays as it is).
    pub fn playlist_rename(&self, uuid: &str, title: &str) -> Res<()> {
        guard()?;
        let (tok, country, _) = self.auth();
        let head = self
            .http
            .get(format!("{}/playlists/{}", API, uuid))
            .bearer_auth(&tok)
            .query(&[("countryCode", country.as_str())])
            .send()
            .map_err(e2s)?;
        let etag = head.headers().get("etag").and_then(|e| e.to_str().ok()).unwrap_or("*").to_string();
        let cur: Value = head.json().map_err(e2s)?;
        let desc = cur["description"].as_str().unwrap_or("").to_string();
        let r = self
            .http
            .post(format!("{}/playlists/{}", API, uuid))
            .bearer_auth(&tok)
            .header("If-None-Match", etag)
            .query(&[("countryCode", country.as_str())])
            .form(&[("title", title), ("description", desc.as_str())])
            .send()
            .map_err(e2s)?;
        let st = r.status();
        log(&format!("POST playlist {} rename -> {}", uuid, st.as_u16()));
        if st.is_success() {
            Ok(())
        } else {
            Err(format!("{}: {}", st.as_u16(), r.text().unwrap_or_default().chars().take(120).collect::<String>()))
        }
    }

    /// Take a track out of one of your Tidal playlists: its `nth` time there (a song can be in it twice).
    pub fn playlist_remove(&self, uuid: &str, id: i64, nth: usize) -> Res<()> {
        guard()?;
        let (tok, country, _) = self.auth();
        // the playlist's current version, as for adding; then where the song is in it now
        let head = self
            .http
            .get(format!("{}/playlists/{}", API, uuid))
            .bearer_auth(&tok)
            .query(&[("countryCode", country.as_str())])
            .send()
            .map_err(e2s)?;
        let etag = head.headers().get("etag").and_then(|e| e.to_str().ok()).unwrap_or("*").to_string();
        let items = self.paged(&format!("/playlists/{}/items", uuid), &[], 10_000)?;
        let at = item_at(&items, id, nth).ok_or_else(|| "that song is not in the playlist any more".to_string())?;
        let r = self
            .http
            .delete(format!("{}/playlists/{}/items/{}", API, uuid, at))
            .bearer_auth(&tok)
            .header("If-None-Match", etag)
            .query(&[("countryCode", country.as_str())])
            .send()
            .map_err(e2s)?;
        let st = r.status();
        log(&format!("DELETE playlist {} item {} (at {}) -> {}", uuid, id, at, st.as_u16()));
        if st.is_success() {
            Ok(())
        } else {
            Err(format!("{}: {}", st.as_u16(), r.text().unwrap_or_default().chars().take(120).collect::<String>()))
        }
    }

    /// Make a new playlist on your Tidal account; its id.
    pub fn playlist_create(&self, title: &str, description: &str) -> Res<String> {
        guard()?;
        let (tok, country, uid) = self.auth();
        let r = self
            .http
            .post(format!("{}/users/{}/playlists", API, uid))
            .bearer_auth(&tok)
            .query(&[("countryCode", country.as_str())])
            .form(&[("title", title), ("description", description)])
            .send()
            .map_err(e2s)?;
        let st = r.status();
        log(&format!("POST new playlist -> {}", st.as_u16()));
        let v: Value = r.json().map_err(e2s)?;
        match v["uuid"].as_str() {
            Some(u) if st.is_success() => Ok(u.to_string()),
            _ => Err(format!("{}: could not create the playlist", st.as_u16())),
        }
    }

    /// The ids of the artists you follow.
    pub fn followed_artists(&self) -> Res<Vec<String>> {
        self.fav_ids("ARTIST")
    }

    /// The ids of what you keep on Tidal of one kind (ARTIST, ALBUM, PLAYLIST, TRACK).
    fn fav_ids(&self, kind: &str) -> Res<Vec<String>> {
        let v = self.get(&format!("/users/{}/favorites/ids", self.uid()), &[])?;
        Ok(arr(&v[kind])
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string).or_else(|| x.as_i64().map(|n| n.to_string())))
            .collect())
    }

    /// Save (true) or remove (false) an album or a playlist in your Tidal albums / playlists.
    pub fn save_card(&self, c: &Card, on: bool) -> Res<()> {
        guard()?;
        let (what, key) = match c.kind {
            Kind::Album => ("albums", "albumIds"),
            Kind::Playlist => ("playlists", "uuids"),
            _ => return Err("only albums and playlists can be saved".to_string()),
        };
        let _ = self.get(&format!("/users/{}/favorites/ids", self.uid()), &[])?; // a fresh login first, as any request
        self.favorite(what, key, &c.id, on)
    }

    /// Add (`on`) or take away one of your Tidal favorites: `what` tracks, albums, playlists or artists, `key` the
    /// form's name for its id (a fresh login first is the caller's).
    fn favorite(&self, what: &str, key: &str, id: &str, on: bool) -> Res<()> {
        let (tok, country, uid) = {
            let s = self.session.lock().unwrap();
            (s.access_token.clone(), s.country.clone(), s.user_id)
        };
        let base = format!("{}/users/{}/favorites/{}", API, uid, what);
        let r = if on {
            self.http
                .post(&base)
                .bearer_auth(&tok)
                .query(&[("countryCode", country.as_str())])
                .form(&[(key, id), ("onArtifactNotFound", "SKIP")])
                .send()
        } else {
            self.http.delete(format!("{}/{}", base, id)).bearer_auth(&tok).query(&[("countryCode", country.as_str())]).send()
        };
        let r = r.map_err(e2s)?;
        let st = r.status();
        log(&format!("{} favorite {} {} -> {}", if on { "POST" } else { "DELETE" }, what, id, st.as_u16()));
        if st.is_success() {
            Ok(())
        } else {
            let t = r.text().unwrap_or_default();
            log(&format!("  error body: {}", t.chars().take(300).collect::<String>()));
            Err(format!("{}: {}", st.as_u16(), t.chars().take(120).collect::<String>()))
        }
    }

    /// Follow (true) or unfollow (false) an artist on Tidal.
    pub fn follow_artist(&self, id: &str, on: bool) -> Res<()> {
        guard()?;
        let _ = self.get(&format!("/artists/{}", id), &[])?; // a fresh login first, as any request
        self.favorite("artists", "artistIds", id, on)
    }

    /// What is new from the artists you follow (Tidal's activity feed): their new albums and singles, newest first.
    pub fn followed_new(&self) -> Res<Vec<Card>> {
        let uid = self.uid().to_string();
        let v = self.get(
            "https://api.tidal.com/v2/feed/activities",
            &[("userId", uid.as_str()), ("locale", "en_US"), ("deviceType", "BROWSER")],
        )?;
        let mut out = Vec::new();
        for a in arr(&v["activities"]) {
            let al = &a["followableActivity"]["album"];
            if let Some(mut c) = parse_card(al) {
                // just the main artist, so the title has room
                c.subtitle = arr(&al["artists"]).first().and_then(|x| x["name"].as_str()).unwrap_or("").to_string();
                out.push(c);
            }
        }
        out.truncate(30);
        Ok(out)
    }

    /// Like (true) or unlike (false) a track.
    pub fn set_liked(&self, id: i64, like: bool) -> Res<()> {
        guard()?;
        let (exp, has_rt) = {
            let s = self.session.lock().unwrap();
            (s.expires_at, !s.refresh_token.is_empty())
        };
        if has_rt && exp > 0 && exp < now() + 60 {
            let _ = self.refresh();
        }
        self.favorite("tracks", "trackIds", &id.to_string(), like)
    }

    /// One page (100) of liked songs starting at `offset`.
    /// Returns (tracks, total liked songs, raw item count in this page).
    pub fn fav_tracks(&self, offset: usize) -> Res<(Vec<Track>, usize, usize)> {
        let uid = self.uid();
        let off = offset.to_string();
        let v = self.get(
            &format!("/users/{}/favorites/tracks", uid),
            &[("limit", "100"), ("offset", off.as_str()), ("order", "DATE"), ("orderDirection", "DESC")],
        )?;
        let total = v["totalNumberOfItems"].as_u64().unwrap_or(0) as usize;
        let raw = arr(&v["items"]);
        Ok((tracks_from(raw), total, raw.len()))
    }

    /// Your library's lists: your playlists (made and kept), albums and artists (what couldn't be read in `errs`).
    fn library_rows(&self, errs: &mut Vec<String>) -> Vec<(String, Vec<Card>)> {
        let uid = self.uid();
        let mut rows = Vec::new();
        match self.my_playlists() {
            Ok(pl) => {
                if !pl.is_empty() {
                    rows.push(("Playlists".to_string(), pl));
                }
            }
            Err(e) => errs.push(e),
        }
        for (kind, name) in [("albums", "Albums"), ("artists", "Artists")] {
            if let Ok(items) = self.paged(&format!("/users/{}/favorites/{}", uid, kind), &[], 1000) {
                let c = cards_from(&items);
                if !c.is_empty() {
                    rows.push((name.to_string(), c));
                }
            }
        }
        rows
    }

    /// A quick look at what changed in your library elsewhere (your phone, the web): the newest liked songs (a
    /// hundred) with how many there are in all, and your playlists, albums and artists. A few requests, not the
    /// whole library.
    pub fn library_head(&self) -> Res<(Vec<Track>, usize, Vec<(String, Vec<Card>)>)> {
        let (tracks, total, _) = self.fav_tracks(0)?;
        let mut errs = Vec::new();
        let rows = self.library_rows(&mut errs);
        if let (true, Some(e)) = (rows.is_empty(), errs.into_iter().next()) {
            return Err(e);
        }
        Ok((tracks, total, rows))
    }

    pub fn library(&self) -> Res<Page> {
        let mut p = Page { title: "Your Library".to_string(), library: true, ..Default::default() };
        let mut errs: Vec<String> = Vec::new();
        match self.fav_tracks(0) {
            Ok((t, total, _)) => {
                p.total = total.max(t.len());
                p.tracks = t;
            }
            Err(e) => errs.push(e),
        }
        p.rows = self.library_rows(&mut errs);
        if let Ok(c) = self.followed_new() {
            if !c.is_empty() {
                p.rows.push((NEW_FROM_FOLLOWED.to_string(), c));
            }
        }
        if p.tracks.is_empty() && p.rows.is_empty() {
            if let Some(e) = errs.into_iter().next() {
                return Err(e);
            }
        }
        Ok(p)
    }

    /// Lyrics for a track: (lines with start time in seconds, true if the timings are real).
    pub fn lyrics(&self, id: i64) -> Res<(Vec<(f32, String)>, bool)> {
        let v = self.get(&format!("/tracks/{}/lyrics", id), &[("deviceType", "PHONE"), ("locale", "en_US")])?;
        if let Some(s) = v["subtitles"].as_str() {
            let l = parse_lrc(s);
            if !l.is_empty() {
                return Ok((l, true));
            }
        }
        if let Some(s) = v["lyrics"].as_str() {
            let l: Vec<(f32, String)> = s.lines().map(|x| (-1.0, x.trim().to_string())).collect();
            if l.iter().any(|(_, t)| !t.is_empty()) {
                return Ok((l, false));
            }
        }
        Err("no lyrics".to_string())
    }

    pub fn search(&self, q: &str) -> Res<Page> {
        let v = self.get("/search", &[("query", q), ("limit", "30"), ("types", "TRACKS,ALBUMS,ARTISTS,PLAYLISTS")])?;
        let mut p = Page { title: format!("Results for \"{}\"", q), ..Default::default() };
        p.tracks = tracks_from(arr(&v["tracks"]["items"]));
        // songs first (drawn above these), then artists, albums and playlists
        for (label, key) in [("Artists", "artists"), ("Albums", "albums"), ("Playlists", "playlists")] {
            let c = cards_from(arr(&v[key]["items"]));
            if !c.is_empty() {
                p.rows.push((label.to_string(), c));
            }
        }
        Ok(p)
    }

    /// Songs only, the closest `limit` (finding a song from another app: `playlist_link`).
    pub fn search_tracks(&self, q: &str, limit: usize) -> Res<Vec<Track>> {
        let n = limit.to_string();
        let v = self.get("/search", &[("query", q), ("limit", n.as_str()), ("types", "TRACKS")])?;
        Ok(tracks_from(arr(&v["tracks"]["items"])))
    }

    /// Recordings worth studying, best first: Tidal's 0-100 popularity, adjusted for practice. Karaoke, tribute and
    /// compilation tracks sink; artists already in your tunes float up. With a style (1 jazz, 2 gospel) the search is
    /// widened and players of that world (and the composer's own recording) float above chart pop. One per artist.
    pub fn popular(&self, name: &str, known: &[String], style: u8, composer: &str) -> Res<Vec<(Track, u32)>> {
        let mut queries = vec![name.to_string()];
        match style {
            1 => {
                queries.push(format!("{} jazz", name));
                if !composer.trim().is_empty() {
                    queries.push(format!("{} {}", name, composer.trim()));
                }
            }
            2 => {
                queries.push(format!("{} gospel", name));
                queries.push(format!("{} choir", name));
            }
            _ => {}
        }
        let mut all: Vec<(Track, u32)> = Vec::new();
        for (qi, q) in queries.iter().enumerate() {
            let v = match self.get("/search", &[("query", q.as_str()), ("limit", "50"), ("types", "TRACKS")]) {
                Ok(v) => v,
                Err(e) if qi == 0 => return Err(e),
                Err(_) => continue,
            };
            for it in arr(&v["tracks"]["items"]) {
                let pop = unwrap(it)["popularity"].as_u64().unwrap_or(0) as u32;
                if let Some(t) = parse_track(it) {
                    if !all.iter().any(|(x, _)| x.id == t.id) {
                        all.push((t, pop));
                    }
                }
            }
        }
        const JUNK: [&str; 14] = [
            "karaoke",
            "tribute",
            "made famous",
            "originally performed",
            "backing track",
            "in the style of",
            "lullaby",
            "remix",
            "sing-along",
            "play along",
            "cover version",
            "workout",
            "ringtone",
            "8-bit",
        ];
        const COMP: [&str; 9] =
            ["greatest hits", "best of", "essential", "collection", "anthology", "very best", "ultimate", "playlist", "hits"];
        const JAZZ: [&str; 62] = [
            "miles davis",
            "coltrane",
            "bill evans",
            "thelonious monk",
            "charlie parker",
            "dizzy gillespie",
            "duke ellington",
            "count basie",
            "louis armstrong",
            "ella fitzgerald",
            "sarah vaughan",
            "billie holiday",
            "art blakey",
            "sonny rollins",
            "cannonball adderley",
            "wes montgomery",
            "oscar peterson",
            "dave brubeck",
            "herbie hancock",
            "wayne shorter",
            "stan getz",
            "chet baker",
            "charles mingus",
            "ahmad jamal",
            "keith jarrett",
            "pat metheny",
            "joe pass",
            "wynton kelly",
            "hank mobley",
            "lee morgan",
            "freddie hubbard",
            "horace silver",
            "jimmy smith",
            "kenny burrell",
            "dexter gordon",
            "lester young",
            "coleman hawkins",
            "ben webster",
            "clifford brown",
            "max roach",
            "tommy flanagan",
            "red garland",
            "mccoy tyner",
            "brad mehldau",
            "kenny barron",
            "chick corea",
            "joe henderson",
            "woody shaw",
            "phil woods",
            "paul chambers",
            "ron carter",
            "jim hall",
            "bud powell",
            "nat king cole",
            "frank sinatra",
            "tony bennett",
            "joe williams",
            "carmen mcrae",
            "john scofield",
            "michael brecker",
            "gerry mulligan",
            "jackie mclean",
        ];
        const JAZZ_WORDS: [&str; 8] = ["quartet", "quintet", "trio", "sextet", "orchestra", "big band", "jazz", "sessions"];
        const GOSPEL: [&str; 34] = [
            "mahalia jackson",
            "kirk franklin",
            "yolanda adams",
            "winans",
            "marvin sapp",
            "tamela mann",
            "mcclurkin",
            "fred hammond",
            "john p. kee",
            "hezekiah walker",
            "tye tribbett",
            "israel houghton",
            "james cleveland",
            "andrae crouch",
            "shirley caesar",
            "clark sisters",
            "richard smallwood",
            "hawkins",
            "commissioned",
            "take 6",
            "mary mary",
            "smokie norful",
            "earnest pugh",
            "jonathan mcreynolds",
            "travis greene",
            "charles jenkins",
            "anthony brown",
            "kim burrell",
            "karen clark",
            "myron butler",
            "gospel",
            "choir",
            "chorale",
            "mass choir",
        ];
        let last_name = composer.split_whitespace().last().unwrap_or("").to_lowercase();
        let score = |t: &Track, pop: u32| -> i32 {
            let (ti, al, ar) = (t.title.to_lowercase(), t.album.to_lowercase(), t.artist.to_lowercase());
            let mut s = pop as i32;
            if JUNK.iter().any(|j| ti.contains(j) || al.contains(j)) {
                s -= 60;
            }
            if COMP.iter().any(|c| al.contains(c)) {
                s -= 20;
            }
            if ti.contains("live") || al.contains("live") {
                s -= 5;
            }
            if known.iter().any(|k| k.eq_ignore_ascii_case(&t.artist)) {
                s += 15;
            }
            match style {
                1 => {
                    let world = JAZZ.iter().any(|j| ar.contains(j));
                    let words = JAZZ_WORDS.iter().any(|j| ar.contains(j) || al.contains(j));
                    let own = last_name.len() > 3 && ar.contains(&last_name);
                    if world {
                        s += 35;
                    }
                    if words {
                        s += 20;
                    }
                    if own {
                        s += 25;
                    }
                    if !world && !words && !own {
                        s -= 25;
                    }
                    if ti.contains("feat.") || ar.contains("feat.") || ar.contains(" & ") && !words && !world {
                        s -= 10;
                    }
                }
                2 => {
                    let world = GOSPEL.iter().any(|g| ar.contains(g) || al.contains(g));
                    s += if world { 35 } else { -20 };
                }
                _ => {}
            }
            s
        };
        let want = name.to_lowercase();
        let mut all: Vec<(i32, Track, u32)> = all.into_iter().map(|(t, p)| (score(&t, p), t, p)).collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.0));
        let (named, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, t, _)| t.title.to_lowercase().contains(&want));
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for (s, t, p) in if named.len() >= 3 { named } else { named.into_iter().chain(rest).collect() } {
            if s > -25 && !seen.contains(&t.artist) {
                seen.push(t.artist.clone());
                out.push((t, p));
            }
        }
        out.truncate(12);
        Ok(out)
    }

    pub fn open(&self, c: &Card) -> Res<Page> {
        let mut p = Page { title: c.title.clone(), subtitle: c.subtitle.clone(), image: c.image.clone(), ..Default::default() };
        match c.kind {
            Kind::Album => {
                let items = self.paged(&format!("/albums/{}/items", c.id), &[], 500)?;
                p.tracks = tracks_from(&items);
                p.card = Some(c.clone());
                p.saved = Some(self.fav_ids("ALBUM").map(|ids| ids.contains(&c.id)).unwrap_or(false));
                if let Ok(a) = self.get(&format!("/albums/{}", c.id), &[]) {
                    let artist = &a["artist"];
                    let id = artist["id"].as_i64().map(|n| n.to_string()).or_else(|| artist["id"].as_str().map(str::to_string));
                    if let (Some(id), Some(name)) = (id, artist["name"].as_str()) {
                        p.by = Some(Card { kind: Kind::Artist, id, title: name.to_string(), subtitle: "Artist".to_string(), image: String::new() });
                    }
                }
            }
            Kind::Playlist => {
                let items = self.paged(&format!("/playlists/{}/items", c.id), &[], 1000)?;
                p.tracks = tracks_from(&items);
                p.card = Some(c.clone());
                // (one of your own playlists has nothing to save)
                let mine = self
                    .get(&format!("/playlists/{}", c.id), &[])
                    .ok()
                    .and_then(|v| v["creator"]["id"].as_i64())
                    .is_some_and(|id| id == self.uid());
                p.saved = if mine { None } else { Some(self.fav_ids("PLAYLIST").map(|ids| ids.contains(&c.id)).unwrap_or(false)) };
            }
            Kind::Artist => {
                p.artist = true;
                // reached from a track (go to artist), there is no picture yet: ask for the artist itself;
                // an artist without a photo has a stand-in album cover
                if p.image.is_empty() {
                    if let Ok(a) = self.get(&format!("/artists/{}", c.id), &[]) {
                        let pic = a["picture"].as_str().or_else(|| a["selectedAlbumCoverFallback"].as_str()).unwrap_or("");
                        p.image = image_url(pic, 320, 320);
                        if let Some(name) = a["name"].as_str() {
                            p.title = name.to_string();
                        }
                    }
                }
                let v = self.get(&format!("/artists/{}/toptracks", c.id), &[("limit", "30")])?;
                p.tracks = tracks_from(arr(&v["items"]));
                if let Ok(a) = self.get(&format!("/artists/{}/albums", c.id), &[("limit", "30")]) {
                    let cards = cards_from(arr(&a["items"]));
                    if p.image.is_empty() {
                        // still no picture: their newest album will do
                        p.image = cards.first().map(|c| c.image.clone()).unwrap_or_default();
                    }
                    if !cards.is_empty() {
                        p.rows.push(("Albums".to_string(), cards));
                    }
                }
                // a featured credit often points at a second, empty profile of the same artist: use the real one
                if p.tracks.is_empty() && p.rows.is_empty() {
                    if let Some(main) = self.same_name_artist(&p.title, &c.id) {
                        return self.open(&main);
                    }
                }
                if p.image.is_empty() {
                    if let Some(main) = self.same_name_artist(&p.title, &c.id) {
                        p.image = main.image;
                    }
                }
                p.artist_id = c.id.clone();
                // their bio (most artists have one; a 404 means none)
                if let Ok(b) = self.get(&format!("/artists/{}/bio", c.id), &[]) {
                    p.bio = parse_bio(b["text"].as_str().unwrap_or(""));
                }
                // their radio: Tidal's mix of music like theirs
                if let Ok(a) = self.get(&format!("/artists/{}", c.id), &[]) {
                    if let Some(mix) = a["mixes"]["ARTIST_MIX"].as_str() {
                        p.radio = Some(Card {
                            kind: Kind::Mix,
                            id: mix.to_string(),
                            title: format!("{} radio", p.title),
                            subtitle: "Artist radio".to_string(),
                            image: p.image.clone(),
                        });
                    }
                }
                p.following = self.followed_artists().map(|ids| ids.contains(&c.id)).unwrap_or(false);
            }
            Kind::Mix => {
                let v = self.get("/pages/mix", &[("mixId", c.id.as_str()), ("deviceType", "BROWSER")])?;
                for row in arr(&v["rows"]) {
                    for m in arr(&row["modules"]) {
                        p.tracks.extend(tracks_from(arr(&m["pagedList"]["items"])));
                    }
                }
            }
        }
        Ok(p)
    }

    /// Another artist profile with exactly this name and a picture (Tidal keeps duplicates for some credits).
    /// An album found by artist and title (the closest match Tidal has), and its songs.
    pub fn find_album(&self, artist: &str, album: &str) -> Res<Vec<Track>> {
        let q = format!("{} {}", artist, album);
        let v = self.get("/search", &[("query", q.as_str()), ("limit", "10"), ("types", "ALBUMS")])?;
        let cards: Vec<Card> = cards_from(arr(&v["albums"]["items"])).into_iter().filter(|c| c.kind == Kind::Album).collect();
        let want = album.to_lowercase();
        let first_word = artist.split_whitespace().next().unwrap_or("").to_lowercase();
        let best = cards
            .iter()
            .find(|c| c.title.to_lowercase() == want && c.subtitle.to_lowercase().contains(&first_word))
            .or_else(|| cards.iter().find(|c| c.title.to_lowercase().starts_with(&want)))
            .or_else(|| cards.first())
            .ok_or_else(|| format!("{} - {} not found on Tidal", artist, album))?;
        Ok(self.open(best)?.tracks)
    }

    fn same_name_artist(&self, name: &str, not_id: &str) -> Option<Card> {
        let v = self.get("/search", &[("query", name), ("limit", "10"), ("types", "ARTISTS")]).ok()?;
        cards_from(arr(&v["artists"]["items"]))
            .into_iter()
            .find(|a| a.kind == Kind::Artist && a.id != not_id && a.title.eq_ignore_ascii_case(name) && !a.image.is_empty())
    }

    /// One Tidal track, from its id (a pasted Tidal link).
    pub fn track(&self, id: i64) -> Res<Track> {
        parse_track(&self.get(&format!("/tracks/{}", id), &[])?).ok_or_else(|| "no such track".to_string())
    }

    /// The album, the artist or the radio of a track, from just its id (works for any Tidal track, saved ones too).
    pub fn track_page(&self, id: i64, to: GoTo) -> Res<Page> {
        let t = self.get(&format!("/tracks/{}", id), &[])?;
        let artist = &t["artists"][0];
        let artist = if t["artist"]["id"].is_number() { &t["artist"] } else { artist };
        let artist_name = artist["name"].as_str().unwrap_or("").to_string();
        let cover = image_url(t["album"]["cover"].as_str().unwrap_or(""), 320, 320);
        let title = t["title"].as_str().unwrap_or("").to_string();
        let card = match to {
            GoTo::Album => Card {
                kind: Kind::Album,
                id: t["album"]["id"].as_i64().ok_or("no album for this track")?.to_string(),
                title: t["album"]["title"].as_str().unwrap_or("").to_string(),
                subtitle: artist_name,
                image: cover,
            },
            GoTo::Artist => Card {
                kind: Kind::Artist,
                id: artist["id"].as_i64().ok_or("no artist for this track")?.to_string(),
                title: artist_name,
                subtitle: "Artist".to_string(),
                image: image_url(artist["picture"].as_str().unwrap_or(""), 320, 320),
            },
            GoTo::Radio => {
                let name = format!("{} radio", title);
                // Tidal's own "more like this" mix for the track; older tracks fall back to the radio endpoint
                if let Some(mix) = t["mixes"]["TRACK_MIX"].as_str() {
                    Card { kind: Kind::Mix, id: mix.to_string(), title: name, subtitle: artist_name, image: cover }
                } else {
                    let v = self.get(&format!("/tracks/{}/radio", id), &[("limit", "100")])?;
                    let tracks = tracks_from(arr(&v["items"]));
                    return Ok(Page { title: name, subtitle: artist_name, image: cover, tracks, ..Default::default() });
                }
            }
        };
        self.open(&card)
    }

    /// Who made a track: (role, names), e.g. ("Producer", "Kaytranada"). Empty when Tidal has none.
    /// Who made a track (producer, writers, players, engineers), led by the record itself: its album, the year
    /// it came out (the album's release date, else when it first streamed) and the copyright line.
    pub fn credits(&self, id: i64) -> Res<Vec<(String, String)>> {
        let v = self.get(&format!("/tracks/{}/credits", id), &[("limit", "100")])?;
        let mut out: Vec<(String, String)> = Vec::new();
        if let Ok(tr) = self.get(&format!("/tracks/{}", id), &[]) {
            let album = tr["album"]["title"].as_str().unwrap_or("").to_string();
            let released = tr["album"]["id"]
                .as_i64()
                .and_then(|a| self.get(&format!("/albums/{}", a), &[]).ok())
                .and_then(|al| al["releaseDate"].as_str().map(str::to_string))
                .or_else(|| tr["streamStartDate"].as_str().map(str::to_string))
                .unwrap_or_default();
            if !album.is_empty() {
                out.push(("Album".to_string(), album));
            }
            if released.len() >= 4 {
                // the year first, then the full date
                let day = released.get(..10).unwrap_or(&released).to_string();
                out.push(("Released".to_string(), format!("{}  ({})", &released[..4], day)));
            }
            if let Some(c) = tr["copyright"].as_str().filter(|c| !c.is_empty()) {
                out.push(("Copyright".to_string(), c.to_string()));
            }
        }
        out.extend(parse_credits(&v));
        Ok(out)
    }

    // -------------------------------------------------------------- playback

    /// Direct audio URL for a track. Lossless first (if allowed), then 320k AAC, then low.
    /// Every failure reason is collected and logged so a "won't play" is diagnosable.
    pub fn stream_url(&self, id: i64, lossless: bool) -> Res<String> {
        // (turned away lately: not asked again till it said to - asking anyway keeps it turning us away)
        if let Some(s) = play_cooling() {
            return Err(format!("{}: Tidal asked Backline to wait ({} s left)", TOO_OFTEN, s));
        }
        let quals: &[&str] = if lossless { &["LOSSLESS", "HIGH", "LOW"] } else { &["HIGH", "LOW"] };
        let mut errs: Vec<String> = Vec::new();
        // turned away, or no internet: the other qualities and the older endpoint would fare the same, so none asked
        let stop = |e: &str| {
            if too_often(e) {
                play_cool_more();
                return true;
            }
            no_internet(e)
        };

        for q in quals {
            let r = self.get(
                &format!("/tracks/{}/playbackinfopostpaywall", id),
                &[("audioquality", *q), ("playbackmode", "STREAM"), ("assetpresentation", "FULL")],
            );
            match r {
                Ok(v) => {
                    let mime = v["manifestMimeType"].as_str().unwrap_or("").to_string();
                    if mime.contains("bts") {
                        let raw = v["manifest"].as_str().unwrap_or("");
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(raw) {
                            if let Ok(m) = serde_json::from_slice::<Value>(&bytes) {
                                if let Some(u) = m["urls"][0].as_str() {
                                    log(&format!("track {} -> {} ({})", id, q, m["codecs"].as_str().unwrap_or("?")));
                                    play_cool_clear();
                                    return Ok(u.to_string());
                                }
                            }
                        }
                        errs.push(format!("{}: manifest unreadable", q));
                    } else {
                        errs.push(format!("{}: unsupported stream type {}", q, mime));
                    }
                }
                Err(e) => {
                    if stop(&e) {
                        log(&format!("track {} FAILED: {}", id, e));
                        return Err(e);
                    }
                    errs.push(format!("{}: {}", q, e))
                }
            }
        }

        // Older endpoint that returns the URL directly.
        for q in quals {
            let r = self.get(
                &format!("/tracks/{}/urlpostpaywall", id),
                &[("urlusagemode", "STREAM"), ("audioquality", *q), ("assetpresentation", "FULL")],
            );
            match r {
                Ok(v) => {
                    if let Some(u) = v["urls"][0].as_str() {
                        log(&format!("track {} -> {} via urlpostpaywall", id, q));
                        play_cool_clear();
                        return Ok(u.to_string());
                    }
                    errs.push(format!("{}: no url in reply", q));
                }
                Err(e) => {
                    if stop(&e) {
                        log(&format!("track {} FAILED: {}", id, e));
                        return Err(e);
                    }
                    errs.push(format!("url {}: {}", q, e))
                }
            }
        }

        let msg = errs.join(" | ");
        log(&format!("track {} FAILED: {}", id, msg));
        Err(msg)
    }
}

#[cfg(test)]
mod tests {

    /// Turned away: the next ask waits a minute, twice as long each time in a row, and a song that comes clears it;
    /// a 429 reads as asking too often, not as no internet.
    #[test]
    fn turned_away_waits_longer_each_time() {
        assert!(too_often("429 /tracks/1/playbackinfopostpaywall: ") && too_often(TOO_OFTEN) && !too_often("404 /x"));
        assert!(!no_internet("429 /tracks/1/playbackinfopostpaywall: "));
        play_cool_clear();
        assert_eq!(play_cooling(), None);
        play_cool_more();
        assert!(play_cooling().is_some_and(|s| (59..=61).contains(&s)), "{:?}", play_cooling());
        play_cool_more();
        assert!(play_cooling().is_some_and(|s| (119..=121).contains(&s)), "{:?}", play_cooling());
        for _ in 0..6 {
            play_cool_more();
        }
        assert!(play_cooling().is_some_and(|s| s <= 901), "{:?}", play_cooling());
        play_cool_clear();
        assert_eq!(play_cooling(), None);
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn tells_no_internet_from_other_errors() {
        assert!(no_internet("error sending request for url (https://api.tidal.com/v1/sessions)"));
        assert!(no_internet("operation timed out"));
        assert!(!no_internet("401 /sessions: Unauthorized"));
        assert_eq!(plain("401 /x: nope"), "401 /x: nope");
        assert!(plain("error sending request").starts_with("NO INTERNET"));
    }

    #[test]
    fn image_urls() {
        assert_eq!(cover_url("ab-cd-ef", 320), "https://resources.tidal.com/images/ab/cd/ef/320x320.jpg");
        assert_eq!(image_url("ab-cd", 320, 214), "https://resources.tidal.com/images/ab/cd/320x214.jpg");
        assert_eq!(cover_url("", 320), "");
        // YouTube thumbnails are full links already
        assert_eq!(cover_url("https://i.ytimg.com/vi/x/hq.jpg", 80), "https://i.ytimg.com/vi/x/hq.jpg");
    }

    #[test]
    fn tracks_plain_and_wrapped() {
        let plain = json!({"id": 1, "title": "So What", "artist": {"name": "Miles Davis"},
            "album": {"title": "Kind of Blue", "cover": "c-1"}, "duration": 562});
        let t = parse_track(&plain).unwrap();
        assert_eq!((t.id, t.title.as_str(), t.artist.as_str(), t.album.as_str()), (1, "So What", "Miles Davis", "Kind of Blue"));
        assert_eq!((t.cover.as_str(), t.duration), ("c-1", 562.0));
        // playlist items come wrapped, and the version goes into the title
        let wrapped = json!({"type": "track", "item": {"id": 2, "title": "Blue in Green", "version": "Take 2",
            "artists": [{"name": "Bill Evans"}], "album": {"title": "x"}}});
        let t = parse_track(&wrapped).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str()), ("Blue in Green (Take 2)", "Bill Evans"));
        assert!(!t.gone, "streams unless Tidal says it doesn't");
        // a song Tidal took down stays, marked as gone
        let gone = json!({"id": 3, "title": "Flamenco Sketches", "album": {"title": "x"}, "allowStreaming": false, "streamReady": false});
        assert!(parse_track(&gone).unwrap().gone);
    }

    #[test]
    fn tracks_that_are_not_tracks() {
        assert!(parse_track(&json!({"type": "video", "item": {"id": 3, "title": "v", "album": {}}})).is_none());
        // no album = an artist, a playlist... not a track
        assert!(parse_track(&json!({"id": 4, "title": "x"})).is_none());
        assert!(parse_track(&json!({"title": "no id", "album": {}})).is_none());
        let list =
            [json!({"id": 5, "title": "a", "album": {}}), json!({"type": "video"}), json!({"id": 6, "title": "b", "album": {}})];
        assert_eq!(tracks_from(&list).iter().map(|t| t.id).collect::<Vec<_>>(), vec![5, 6]);
    }

    #[test]
    fn where_a_song_is_in_a_playlist() {
        let t = |id: i64| json!({"type": "track", "item": {"id": id, "title": "t", "album": {}}});
        let items = [t(1), json!({"type": "video", "item": {"id": 2}}), t(2), t(1)];
        // everything in it counts toward the place, a video too (a video's number is not a song's)
        assert_eq!(item_at(&items, 2, 0), Some(2));
        // a song in it twice: the one picked
        assert_eq!(item_at(&items, 1, 0), Some(0));
        assert_eq!(item_at(&items, 1, 1), Some(3));
        // there fewer times now: its last place; not there at all: nowhere
        assert_eq!(item_at(&items, 2, 1), Some(2));
        assert_eq!(item_at(&items, 9, 0), None);
    }

    #[test]
    fn tidal_tempo_and_key_reach_the_table() {
        parse_track(&json!({"id": 777001, "title": "t", "album": {}, "bpm": 121.6, "key": "FSharp", "keyScale": "MINOR"}));
        let i = crate::meta::get(777001).unwrap();
        assert_eq!((i.bpm, i.key, i.tidal), (Some(122), Some(12 + 6), true));
        // 0 bpm and unknown keys are "not known", not values
        parse_track(&json!({"id": 777002, "title": "t", "album": {}, "bpm": 0, "key": "UNKNOWN", "keyScale": "UNKNOWN"}));
        assert!(crate::meta::get(777002).is_none());
    }

    #[test]
    fn lyrics_lines() {
        // tags like [ar:...] and untimed lines are skipped; a line can carry several times
        let l = parse_lrc("[ar:Someone]\n[00:12.50] second\n[00:01.00][01:00.00] first and again\nno time\n[00:05]tight");
        let times: Vec<f32> = l.iter().map(|x| x.0).collect();
        assert_eq!(times, vec![1.0, 5.0, 12.5, 60.0]);
        let words: Vec<&str> = l.iter().map(|x| x.1.as_str()).collect();
        assert_eq!(words, vec!["first and again", "tight", "second", "first and again"]);
    }

    #[test]
    fn bio_links_become_cards() {
        let b = parse_bio("Guitarist [wimpLink artistId=\"14068\"]Pat Metheny[/wimpLink] cut [wimpLink albumId=\"149753588\"]Bright Size Life[/wimpLink].<br/>Next.");
        let texts: Vec<&str> = b.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(texts, ["Guitarist ", "Pat Metheny", " cut ", "Bright Size Life", ".\nNext."]);
        let a = b[1].link.as_ref().unwrap();
        assert!(a.kind == Kind::Artist && a.id == "14068" && a.title == "Pat Metheny");
        let al = b[3].link.as_ref().unwrap();
        assert!(al.kind == Kind::Album && al.id == "149753588");
        assert!(b[0].link.is_none());
    }

    #[test]
    fn several_artists_kept_short() {
        let mut t = parse_track(&json!({"id": 21, "title": "x", "album": {}, "artist": {"id": 1, "name": "Main"},
            "artists": [{"id": 1, "name": "Main"}, {"id": 2, "name": "Guest"}]}))
        .unwrap();
        assert_eq!(t.artist, "Main", "lookups still use the main artist");
        assert_eq!(t.artists, vec![(1, "Main".to_string()), (2, "Guest".to_string())]);
        assert_eq!(t.artists_text(), "Main & Guest");
        t.artists.push((3, "Third".to_string()));
        assert_eq!(t.artists_text(), "Main, Guest & Third");
        t.artists.extend([(4, "D".to_string()), (5, "E".to_string())]);
        assert_eq!(t.artists_text(), "Main, Guest, Third +2");
        // only the old single "artist" field: still one artist to go to
        let t = parse_track(&json!({"id": 22, "title": "x", "album": {}, "artist": {"id": 9, "name": "Solo"}})).unwrap();
        assert_eq!((t.artists.clone(), t.artists_text()), (vec![(9, "Solo".to_string())], "Solo".to_string()));
        // files and clips have no artist list: the plain name is shown
        let f = Track { artist: "Someone".to_string(), ..Default::default() };
        assert_eq!(f.artists_text(), "Someone");
    }

    #[test]
    fn credits_list() {
        let v = json!([
            {"type": "Producer", "contributors": [{"name": "Kaytranada"}]},
            {"type": "BassVocalist", "contributors": [{"name": "A"}, {"name": "B"}]},
            {"type": "Mastering Engineer", "contributors": [{"name": "C"}]},
            {"type": "Empty", "contributors": []},
            {"contributors": [{"name": "no role"}]}
        ]);
        let c = parse_credits(&v);
        let want: Vec<(String, String)> = [("Producer", "Kaytranada"), ("Bass Vocalist", "A, B"), ("Mastering Engineer", "C")]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        assert_eq!(c, want);
        assert!(parse_credits(&json!({"error": 1})).is_empty());
    }

    #[test]
    fn cards_of_every_kind() {
        let pl = parse_card(&json!({"uuid": "u-1", "title": "Mix", "squareImage": "s-q", "numberOfTracks": 12})).unwrap();
        assert!(pl.kind == Kind::Playlist && pl.id == "u-1" && pl.subtitle == "12 tracks");
        assert!(pl.image.ends_with("s/q/320x320.jpg"));
        let mix = parse_card(
            &json!({"id": "m1", "mixType": "TRACK_MIX", "title": "My Mix", "images": {"MEDIUM": {"url": "http://i"}}}),
        )
        .unwrap();
        assert!(mix.kind == Kind::Mix && mix.id == "m1" && mix.image == "http://i");
        let al = parse_card(&json!({"id": 9, "title": "Album", "cover": "c-v", "artists": [{"name": "A"}]})).unwrap();
        assert!(al.kind == Kind::Album && al.id == "9" && al.subtitle == "A");
        let ar = parse_card(&json!({"item": {"id": 10, "name": "Artist", "picture": "p-x"}})).unwrap();
        assert!(ar.kind == Kind::Artist && ar.title == "Artist");
        // a track is not a card
        assert!(parse_card(&json!({"id": 11, "title": "t", "cover": "c", "album": {}})).is_none());
    }

    #[test]
    fn artists_without_a_photo_still_count() {
        // only a stand-in album cover: shown with that
        let a = parse_card(&json!({"id": 12, "name": "No Photo", "picture": null, "selectedAlbumCoverFallback": "f-b"})).unwrap();
        assert!(a.kind == Kind::Artist && a.title == "No Photo" && a.image.ends_with("f/b/320x320.jpg"));
        // nothing at all: still listed (the record stands in for the picture)
        let a = parse_card(&json!({"id": 13, "name": "Nobody Pictured"})).unwrap();
        assert!(a.kind == Kind::Artist && a.image.is_empty());
        // a photo wins over the stand-in
        let a = parse_card(&json!({"id": 14, "name": "X", "picture": "p-1", "selectedAlbumCoverFallback": "f-b"})).unwrap();
        assert!(a.image.ends_with("p/1/320x320.jpg"));
        // albums and tracks have titles: never mistaken for artists
        assert!(parse_card(&json!({"id": 15, "name": "n", "title": "t"})).map_or(true, |c| c.kind != Kind::Artist));
    }
}
