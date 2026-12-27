//! SHARED LISTS: a playlist kept the same in a friend's Backline over the internet, with no account and no server of
//! ours. Sharing one makes a code (16 letters and digits); the friend pastes it into theirs and it joins. Each change
//! (a song put in or taken out, the loops, bookmarks and note each of you keeps on a song) goes over the relay
//! (relay.rs: ntfy.sh) sealed with the key the code stands for, under a name made from it; the service sees only
//! sealed text. It keeps a message 12 hours, so each side says what it has now and then (`Wire::Hello`) and the other
//! sends what's missing. A song is known to both by the key it was first shared under ("tidal:<id>", "yt:<video>",
//! "song:<artist - title>") and carries every way it's known to play (Tidal, YouTube, Spotify): each side plays it
//! from what it has (app/shared_ops.rs does that side: what changed here, what came in, finding songs).
//!
//! This file: the codes, what goes across, cutting a message into the relay's size and putting it back together, a
//! thread that sends (in order, a few at a time) and one that listens.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::hash::Hasher;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What a song is, as both sides know it: its name, and every way it's known to play.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Facts {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub dur: f32,
    pub cover: String,
    /// its Tidal track (0: not known)
    pub tidal: i64,
    /// its YouTube video (the official audio when it was looked for)
    pub yt: String,
    /// its Spotify track
    pub spotify: String,
    /// who put it in (their name, and their number for the list), and when (seconds since 1970)
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
    pub added: i64,
}

impl Facts {
    /// What `o` knows that this doesn't (a way to play it found on the other side), put in. True when anything was.
    pub fn take(&mut self, o: &Facts) -> bool {
        let before = self.clone();
        let fill = |a: &mut String, b: &String| {
            if a.is_empty() && !b.is_empty() {
                *a = b.clone();
            }
        };
        fill(&mut self.title, &o.title);
        fill(&mut self.artist, &o.artist);
        fill(&mut self.album, &o.album);
        fill(&mut self.cover, &o.cover);
        fill(&mut self.yt, &o.yt);
        fill(&mut self.spotify, &o.spotify);
        fill(&mut self.by, &o.by);
        fill(&mut self.from, &o.from);
        if self.tidal == 0 {
            self.tidal = o.tidal;
        }
        if self.dur <= 0.0 {
            self.dur = o.dur;
        }
        if self.added == 0 {
            self.added = o.added;
        }
        *self != before
    }
}

/// The loops and bookmarks one side keeps on a song (sent whole when they change), when they last did
/// (milliseconds since 1970), what copy of the song their times are on ("tidal:<id>", "yt:<video>", "file:<id>"), and
/// that copy's first half minute (`sketch`: its loudness, base64), for lining them up on another copy.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Notes {
    pub loops: Vec<crate::store::Section>,
    pub marks: Vec<crate::store::Bookmark>,
    pub at: i64,
    pub plays: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sketch: String,
}

/// What goes across.
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "t")]
pub enum Wire {
    /// a song in the list, or what's known about it now
    Song { key: String, facts: Facts },
    /// a song taken out, and when (seconds)
    Gone { key: String, at: i64 },
    /// the sender's own loops and bookmarks on a song
    Notes { key: String, notes: Notes },
    /// the sender was `was` a moment ago (a list joined again with a NEW CODE: the list they had took the code, and
    /// the number the new one used is forgotten)
    Moved { was: String },
    /// what the sender has: the list's name, its songs, the songs taken out (and when), when the notes it has from each
    /// of the others last changed (`heard`: their number, the song, when; each sends what's newer), whether the sender
    /// shared it, and (from the one who shared it) whether only they take out songs the others didn't put in
    Hello {
        name: String,
        songs: Vec<String>,
        gone: Vec<(String, i64)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        theirs: Vec<(String, i64)>,
        #[serde(default)]
        heard: Vec<(String, String, i64)>,
        #[serde(default)]
        owner: bool,
        #[serde(default)]
        locked: bool,
    },
}

/// A message: from whom (each side's own number for the list, and the name it goes by), and what.
#[derive(Serialize, Deserialize, Clone)]
pub struct Packet {
    pub from: String,
    pub name: String,
    pub wires: Vec<Wire>,
}

// ------------------------------------------------------------------------------------------------------ the codes
/// The letters a code is made of (no 0/O or 1/I/L to mix up).
const ABC: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

/// A number no one can guess (as sync.rs's).
pub fn random() -> u64 {
    use std::hash::BuildHasher;
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.finish()
}

/// A new list's code: 16 of `ABC` (about 79 bits), as "XXXX-XXXX-XXXX-XXXX".
pub fn new_code() -> String {
    let (mut a, mut b) = (random(), random());
    let mut s = String::new();
    for i in 0..16 {
        let n = if i < 8 { &mut a } else { &mut b };
        s.push(ABC[(*n % ABC.len() as u64) as usize] as char);
        *n /= ABC.len() as u64;
    }
    pretty(&s)
}

/// A code as typed or pasted, tidied: its letters only, in capitals (None: not a code).
pub fn tidy(code: &str) -> Option<String> {
    let s: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    (s.len() == 16 && s.bytes().all(|c| ABC.contains(&c))).then_some(s)
}

/// "XXXX-XXXX-XXXX-XXXX".
pub fn pretty(code: &str) -> String {
    let s = tidy(code).unwrap_or_else(|| code.to_string());
    s.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

#[allow(deprecated)]
fn mac(key: [u64; 2], parts: &[&[u8]]) -> u64 {
    let mut h = std::hash::SipHasher::new_with_keys(key[0], key[1]);
    for p in parts {
        h.write(&(p.len() as u64).to_le_bytes());
        h.write(p);
    }
    h.finish()
}

/// The key a code stands for.
pub fn key_of(code: &str) -> [u64; 2] {
    let s = tidy(code).unwrap_or_default();
    let k = [0x7368_6172_6564, 0x6c69_7374];
    [mac(k, &[b"shared key 0", s.as_bytes()]), mac(k, &[b"shared key 1", s.as_bytes()])]
}

// ----------------------------------------------------------------------------- cutting to size and back together
/// The most of a message's text in one sealed piece (the relay takes up to 4 KB; sealed, a piece is twice as long).
const PIECE: usize = 1900;

/// A message's text in pieces, each "<number> <k> <n> <text>" (k counted from 1).
pub fn pieces(id: u64, text: &str) -> Vec<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut cut = rest.len().min(PIECE);
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        parts.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    let n = parts.len().max(1);
    if parts.is_empty() {
        parts.push("");
    }
    parts.iter().enumerate().map(|(k, p)| format!("{:x} {} {} {}", id, k + 1, n, p)).collect()
}

/// Pieces put back together as they come (in any order); a message is handed out once all its pieces are in.
#[derive(Default)]
pub struct Joiner {
    open: HashMap<u64, Vec<Option<String>>>,
    order: VecDeque<u64>,
}

impl Joiner {
    pub fn put(&mut self, piece: &str) -> Option<String> {
        let mut f = piece.splitn(4, ' ');
        let id = u64::from_str_radix(f.next()?, 16).ok()?;
        let k: usize = f.next()?.parse().ok()?;
        let n: usize = f.next()?.parse().ok()?;
        let text = f.next().unwrap_or("");
        if n == 0 || k == 0 || k > n || n > 200 {
            return None;
        }
        if n == 1 {
            return Some(text.to_string());
        }
        if !self.open.contains_key(&id) {
            self.order.push_back(id);
            // (no more than a few half-made ones kept)
            while self.order.len() > 20 {
                if let Some(old) = self.order.pop_front() {
                    self.open.remove(&old);
                }
            }
        }
        let slots = self.open.entry(id).or_insert_with(|| vec![None; n]);
        if slots.len() != n {
            return None;
        }
        slots[k - 1] = Some(text.to_string());
        if slots.iter().all(|s| s.is_some()) {
            let whole = slots.iter().flatten().cloned().collect::<String>();
            self.open.remove(&id);
            self.order.retain(|x| *x != id);
            return Some(whole);
        }
        None
    }
}

// ------------------------------------------------------------------------------------------- sending, listening
/// A message to send, and the key of the list it's for.
type Outgoing = ([u64; 2], Packet);

struct Hub {
    /// the lists listened to: their name on the relay and key
    topics: Mutex<Vec<(String, [u64; 2])>>,
    /// goes up when they change (the listen starts again)
    gen: AtomicU64,
    /// the last message's time heard (seconds since 1970): the next listen starts a little before it
    since: AtomicI64,
    listening: AtomicBool,
    /// what came in, for the app: the list's name on the relay and the message
    inbox: Mutex<Vec<(String, Packet)>>,
    /// messages lately had (the relay may send one twice)
    seen: Mutex<VecDeque<String>>,
    ctx: Mutex<Option<eframe::egui::Context>>,
    out: OnceLock<Mutex<Sender<Outgoing>>>,
}

fn hub() -> &'static Hub {
    static H: OnceLock<Hub> = OnceLock::new();
    H.get_or_init(|| Hub {
        topics: Mutex::new(Vec::new()),
        gen: AtomicU64::new(0),
        since: AtomicI64::new(0),
        listening: AtomicBool::new(false),
        inbox: Mutex::new(Vec::new()),
        seen: Mutex::new(VecDeque::new()),
        ctx: Mutex::new(None),
        out: OnceLock::new(),
    })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Off in tests, and when Backline is offline.
fn quiet() -> bool {
    cfg!(test) || crate::api::OFFLINE.load(Ordering::Relaxed)
}

fn client(timeout: u64) -> Option<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder().user_agent("Backline").timeout(Duration::from_secs(timeout)).build().ok()
}

/// Sends `p` on the list with key `key` (after the ones before it, a moment apart).
pub fn send(key: [u64; 2], p: Packet) {
    if quiet() {
        return;
    }
    let tx = hub().out.get_or_init(|| {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new().name("shared lists: sending".into()).spawn(move || sender(rx));
        Mutex::new(tx)
    });
    let _ = lock(tx).send((key, p));
}

/// The sending thread: messages for the same list that wait together go as one, each cut into pieces and sealed;
/// a piece the relay won't take is tried again a few times.
fn sender(rx: Receiver<([u64; 2], Packet)>) {
    let Some(http) = client(20) else { return };
    while let Ok(first) = rx.recv() {
        // (what else is waiting, a moment later: the same list's put together)
        std::thread::sleep(Duration::from_millis(400));
        let mut batch = vec![first];
        while let Ok(m) = rx.try_recv() {
            batch.push(m);
        }
        let mut joined: Vec<([u64; 2], Packet)> = Vec::new();
        for (k, p) in batch {
            match joined.iter_mut().find(|(jk, jp)| *jk == k && jp.from == p.from) {
                Some((_, jp)) => {
                    jp.name = p.name;
                    jp.wires.extend(p.wires);
                }
                None => joined.push((k, p)),
            }
        }
        for (key, p) in joined {
            let Ok(text) = serde_json::to_string(&p) else { continue };
            let url = format!("{}/{}", crate::relay::base(), crate::relay::topic(key));
            for piece in pieces(random(), &text) {
                let sealed = crate::relay::seal(key, random(), 0, &piece);
                // (too many at once: the relay lets one more through every few seconds)
                for attempt in 0..8u64 {
                    let wait = match http.post(&url).body(sealed.clone()).send() {
                        Ok(r) if r.status().is_success() => break,
                        Ok(r) if r.status().as_u16() == 429 => 6,
                        Ok(r) => {
                            crate::api::log(&format!("shared lists: the relay said {}", r.status()));
                            2 + attempt * 4
                        }
                        Err(e) => {
                            crate::api::log(&format!("shared lists: {}", e.without_url()));
                            2 + attempt * 4
                        }
                    };
                    std::thread::sleep(Duration::from_secs(wait));
                }
                // (gently: the relay limits how fast one sends)
                std::thread::sleep(Duration::from_millis(300));
            }
        }
    }
}

/// The lists to listen to (their keys), and the last message's time heard (0: none yet): the listening thread
/// started, or started again on these. Once a frame or so.
pub fn keep(ctx: &eframe::egui::Context, keys: &[[u64; 2]], since: i64) {
    let h = hub();
    {
        let mut c = lock(&h.ctx);
        if c.is_none() {
            *c = Some(ctx.clone());
        }
    }
    if h.since.load(Ordering::Relaxed) < since {
        h.since.store(since, Ordering::Relaxed);
    }
    let want: Vec<(String, [u64; 2])> = keys.iter().map(|k| (crate::relay::topic(*k), *k)).collect();
    {
        let mut t = lock(&h.topics);
        if *t != want {
            *t = want;
            h.gen.fetch_add(1, Ordering::Relaxed);
        }
    }
    if quiet() || keys.is_empty() || h.listening.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("shared lists: listening".into()).spawn(|| {
        listener();
        hub().listening.store(false, Ordering::Relaxed);
    });
}

/// What came in since last asked.
pub fn take() -> Vec<(String, Packet)> {
    std::mem::take(&mut *lock(&hub().inbox))
}

/// The last message's time heard (seconds since 1970), to keep for next time.
pub fn heard_until() -> i64 {
    hub().since.load(Ordering::Relaxed)
}

/// The listening thread: one listen on all the lists at a time, started again when they change or the relay hangs
/// up (a while later each time it fails); stops when there are none.
fn listener() {
    let h = hub();
    let mut wait = 3u64;
    loop {
        let topics = lock(&h.topics).clone();
        if topics.is_empty() || quiet() {
            return;
        }
        let gen = h.gen.load(Ordering::Relaxed);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let since = h.since.load(Ordering::Relaxed);
        // (a little before the last one heard: one that came in the same second isn't missed; twice is passed over)
        let since = if since > now - 12 * 3600 { (since - 5).to_string() } else { "12h".to_string() };
        let names: Vec<String> = topics.iter().map(|t| t.0.clone()).collect();
        match listen_once(&crate::relay::listen_url(&names, &since), &topics, gen) {
            Ok(()) => wait = 3,
            Err(e) => {
                crate::api::log(&format!("shared lists: {}", e));
                wait = (wait * 2).min(300);
            }
        }
        for _ in 0..wait {
            if h.gen.load(Ordering::Relaxed) != gen {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

fn listen_once(url: &str, topics: &[(String, [u64; 2])], gen: u64) -> Result<(), String> {
    use std::io::BufRead;
    let h = hub();
    let http = client(120).ok_or("no web client")?;
    let r = http.get(url).send().map_err(|e| e.without_url().to_string())?;
    if !r.status().is_success() {
        return Err(format!("the relay said {}", r.status()));
    }
    let mut joiners: HashMap<String, Joiner> = HashMap::new();
    for line in std::io::BufReader::new(r).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if h.gen.load(Ordering::Relaxed) != gen {
            return Ok(());
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        if v["event"] != "message" {
            continue;
        }
        let (Some(id), Some(topic), Some(msg)) = (v["id"].as_str(), v["topic"].as_str(), v["message"].as_str()) else { continue };
        if let Some(t) = v["time"].as_i64() {
            h.since.fetch_max(t, Ordering::Relaxed);
        }
        {
            let mut seen = lock(&h.seen);
            if seen.iter().any(|s| s == id) {
                continue;
            }
            seen.push_back(id.to_string());
            if seen.len() > 500 {
                seen.pop_front();
            }
        }
        let Some(key) = topics.iter().find(|t| t.0 == topic).map(|t| t.1) else { continue };
        let Some((_, piece)) = crate::relay::open(key, msg) else { continue };
        let Some(text) = joiners.entry(topic.to_string()).or_default().put(&piece) else { continue };
        let Ok(p) = serde_json::from_str::<Packet>(&text) else { continue };
        lock(&h.inbox).push((topic.to_string(), p));
        if let Some(c) = lock(&h.ctx).as_ref() {
            c.request_repaint();
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ lining up
/// The loudness 50 times a second the waveform has (`App::wave`), and how much of it a sketch keeps (30 s).
const PER_S: f32 = 50.0;
const SKETCH: usize = 1500;

/// A copy's first half minute, to send: its loudness (base64).
pub fn sketch(env: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(&env[..env.len().min(SKETCH)])
}

fn unsketch(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s.trim()).unwrap_or_default()
}

/// How much later (seconds) the same moment comes in their copy than in mine, from the two sketches: the shift
/// within 10 s either way where their loudness follows mine most closely (None: no shift fits well, as for two
/// different recordings).
pub fn line_up(mine: &str, theirs: &str) -> Option<f32> {
    let (x, y) = (unsketch(mine), unsketch(theirs));
    let (x, y): (Vec<f32>, Vec<f32>) = (x.iter().map(|v| *v as f32).collect(), y.iter().map(|v| *v as f32).collect());
    let most = (10.0 * PER_S) as i64;
    let score = |lag: i64| -> Option<f32> {
        // (mine at i against theirs at i + lag, where both have it; 5 s of it at least)
        let i0 = 0.max(-lag) as usize;
        let i1 = (x.len() as i64).min(y.len() as i64 - lag).max(0) as usize;
        if i1 < i0 + (5.0 * PER_S) as usize {
            return None;
        }
        let a = &x[i0..i1];
        let b = &y[(i0 as i64 + lag) as usize..(i1 as i64 + lag) as usize];
        let n = a.len() as f32;
        let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
        let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
        for (p, q) in a.iter().zip(b) {
            let (p, q) = (p - ma, q - mb);
            sab += p * q;
            saa += p * p;
            sbb += q * q;
        }
        (saa > 1.0 && sbb > 1.0).then(|| sab / (saa * sbb).sqrt())
    };
    let scores: Vec<(i64, f32)> = (-most..=most).filter_map(|l| score(l).map(|s| (l, s))).collect();
    let &(lag, best) = scores.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    if best < 0.6 {
        return None;
    }
    // (between two steps: where a curve through the best and its neighbours tops out)
    let at = |l: i64| scores.iter().find(|s| s.0 == l).map(|s| s.1);
    let fine = match (at(lag - 1), at(lag + 1)) {
        (Some(l), Some(r)) if l + r - 2.0 * best < 0.0 => (0.5 * (l - r) / (l + r - 2.0 * best)).clamp(-0.5, 0.5),
        _ => 0.0,
    };
    Some((lag as f32 + fine) / PER_S)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_tidy_and_stand_for_keys() {
        let c = new_code();
        assert_eq!(c.len(), 19);
        assert_eq!(c.matches('-').count(), 3);
        let t = tidy(&c).unwrap();
        // typed in small letters, with spaces, or pasted with dashes: the same code, the same key
        assert_eq!(tidy(&c.to_lowercase().replace('-', " ")), Some(t.clone()));
        assert_eq!(key_of(&c), key_of(&t));
        assert_ne!(key_of(&c), key_of(&new_code()));
        assert_eq!(tidy("ABCD-EFGH"), None);
        assert_eq!(tidy("0000-1111-OOOO-IIII"), None);
        // (pinned: two Backlines must agree)
        assert_eq!(key_of("2345-6789-ABCD-EFGH"), key_of("23456789abcdefgh"));
    }

    #[test]
    fn a_long_message_goes_in_pieces_and_comes_back_whole() {
        let text: String = (0..5000).map(|i| if i % 7 == 0 { 'é' } else { 'a' }).collect();
        let ps = pieces(42, &text);
        assert!(ps.len() > 2 && ps.iter().all(|p| p.len() <= PIECE + 20));
        let mut j = Joiner::default();
        // (in any order)
        let mut got = None;
        for p in ps.iter().rev() {
            got = j.put(p).or(got);
        }
        assert_eq!(got.as_deref(), Some(text.as_str()));
        assert_eq!(Joiner::default().put(&pieces(1, "hi")[0]).as_deref(), Some("hi"));
        assert_eq!(Joiner::default().put("junk"), None);
    }

    #[test]
    fn facts_from_the_other_side_fill_in_what_is_missing() {
        let mut a = Facts { title: "Stella".into(), tidal: 5, ..Default::default() };
        let b = Facts {
            title: "Stella By Starlight".into(),
            yt: "abc".into(),
            spotify: "xyz".into(),
            tidal: 9,
            ..Default::default()
        };
        assert!(a.take(&b));
        assert_eq!((a.title.as_str(), a.tidal, a.yt.as_str(), a.spotify.as_str()), ("Stella", 5, "abc", "xyz"));
        assert!(!a.take(&b));
    }

    #[test]
    fn two_copies_line_up() {
        // a made-up song's loudness (50 a second), and a copy of it that starts 1.3 s later
        let song: Vec<u8> =
            (0..3000).map(|i| (128.0 + 100.0 * ((i as f32 * 0.07).sin() * (i as f32 * 0.013).cos())) as u8).collect();
        let later: Vec<u8> = std::iter::repeat(0).take(65).chain(song.iter().copied()).collect();
        let off = line_up(&sketch(&song), &sketch(&later)).unwrap();
        assert!((off - 1.3).abs() < 0.03, "{}", off);
        let back = line_up(&sketch(&later), &sketch(&song)).unwrap();
        assert!((back + 1.3).abs() < 0.03, "{}", back);
        // the same copy: no shift; a different song: none found
        assert!(line_up(&sketch(&song), &sketch(&song)).unwrap().abs() < 0.01);
        let other: Vec<u8> = (0..3000).map(|i| ((i * 7919 % 251) as u8)).collect();
        assert_eq!(line_up(&sketch(&song), &sketch(&other)), None);
    }

    #[test]
    fn what_goes_across_reads_back() {
        let p = Packet { from: "a1".into(), name: "Dan".into(), wires: vec![Wire::Gone { key: "tidal:5".into(), at: 9 }] };
        let s = serde_json::to_string(&p).unwrap();
        let back: Packet = serde_json::from_str(&s).unwrap();
        assert!(matches!(&back.wires[0], Wire::Gone { key, at: 9 } if key == "tidal:5"));
    }
}
