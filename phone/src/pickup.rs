//! Your playlists from your computer, over Wi-Fi. Backline on the computer (PREFERENCES > SYNC on) shows a code; typed
//! here once, the phone links with it and is given a key of its own (the computer's side: backline/src/data/sync.rs,
//! `Wire::PhoneJoin`, `serve_phone`; the messages here are written as it writes them). From then on every playlist
//! there is here too (lists.json, MY TRACKS > LISTS) and keeps up with it by itself (`sync`: a look when the app opens
//! or comes back, and every few minutes while it's open; nothing said when the computer isn't around): songs added
//! there come over, songs taken out go (their copies too, unless something else here has them), and a playlist renamed
//! or deleted there is renamed or deleted here (REMOVE here takes one off the phone: `Computer::hidden`). The loops and
//! bookmarks saved on a song there come with it (`put_marks`): kept apart from the phone's own, so the phone's stay,
//! and one of the computer's removed here doesn't come back.
//!
//! Nothing is downloaded by itself (owner, 2026-12-23): a song plays from YouTube (the computer's own video, or one
//! found by its title and artist) until you SAVE it. Saved from the computer (offered while it's near: on this Wi-Fi
//! and seen lately) it's copied into the app's own folder (from_computer/) as the computer has it, a Tidal or YouTube
//! song too (the computer gets it first if it hasn't got it: `Wire::Fetch`); `Computer::want` holds the songs asked
//! for until they're here. Saved from YouTube, it's saved as any YouTube song is (saver.rs).
//!
//! Links shared to Backline (Android's Share: a YouTube video, an Instagram, TikTok or Facebook post) go to the
//! computer, which adds them (`share`, `Wire::Links`). Each is kept here first (shared.json). Away from home they go
//! over the relay (relay.rs, sealed with the computer's key), and again over Wi-Fi once home (the computer adds each
//! once); with no connection at all, on the next look or Android's own try (java/.../Retry).
//!
//! The computer is found by trying each address on the phone's own network for Backline's port (a phone can't hear
//! the computers' announcements: an iPhone lets only apps Apple approves hear broadcasts), the last place it was
//! first. An iPhone asks once to let Backline find devices on the network.

use crate::api;
use crate::yt::{hash_str, load_json, save_json, Kept, Loop, Mark, Song};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::Hasher;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The computer's sync port, how long a step may take, and the most one message may carry (as the computer has them).
const SYNC_PORT: u16 = 47391;
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX: usize = 64 << 20;
/// How often the playlists here look for changes on the computer while the app is open, and the room a copy always
/// leaves on the phone.
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(180);
pub(crate) const ROOM: u64 = 500_000_000;

/// The computer this phone is linked with (computer.json).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct Computer {
    /// this phone's id (made once), the computer's name, the key it gave (none: not linked), where it was last
    pub me: u64,
    pub name: String,
    pub key: [u64; 2],
    pub addr: String,
    /// each song copied: where it is on the computer (a Tidal or YouTube song: "id:" and its number), and its copy here
    pub copied: BTreeMap<String, String>,
    /// the songs asked to be copied from it (SAVE from the computer; `key`), until they're here
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub want: BTreeSet<String>,
    /// its playlists taken off the phone (REMOVE): the next look doesn't bring them back (SHOW THEM does)
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
    /// each song looked for on YouTube ("artist title"): the video found (none found: empty), so the next look
    /// doesn't search again (LOOK AGAIN looks again for the ones not found)
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub found: BTreeMap<String, Song>,
    /// when the playlists here were last seen to be as the computer has them (seconds since 1970)
    pub checked: u64,
    /// the songs the computer couldn't send (`key`): a look by itself doesn't ask for them again, SAVE does
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub no: BTreeSet<String>,
    /// each song here that's the computer's recording (by its id here): its number there, for the loops and bookmarks
    /// made on it here to go back
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tids: BTreeMap<String, i64>,
}

impl Computer {
    pub(crate) fn linked(&self) -> bool {
        self.key != [0, 0]
    }
}

/// A playlist kept on the phone (lists.json): its name, the computer it came from, its songs (and each one as the
/// computer knows it, `song_key`: a playlist renamed there is known by them).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct List {
    pub name: String,
    pub from: String,
    pub songs: Vec<Song>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    /// each of `songs` as the computer has it (`key`, beside it): SAVE from the computer asks for it by this
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ckeys: Vec<String>,
}

/// A playlist as the computer lists it.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct PhoneList {
    pub name: String,
    pub songs: Vec<PhoneSong>,
}

/// A song in it: "file" (`src` where it is there), "yt" (`src` the video) or "find" (by its title and artist). `id`:
/// a Tidal or YouTube song the computer gets and sends when asked (`Fetch`; its size then about how big it comes).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct PhoneSong {
    pub kind: String,
    pub src: String,
    pub title: String,
    pub artist: String,
    pub dur: f32,
    pub size: u64,
    pub id: i64,
    /// the loops and bookmarks saved on it there, and its number there (the phone's loops on it go back by it)
    pub loops: Vec<PhoneLoop>,
    pub marks: Vec<PhoneMark>,
    pub tid: i64,
    /// a YouTube song sent as its file (saved there): its video, which plays here until it's saved
    pub vid: String,
}

/// A song's loops and bookmarks for the computer (`Wire::Marks`, by its number there): the ones made or renamed on the
/// phone, and the computer's removed here (it removes them too).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct PhoneMarks {
    pub tid: i64,
    pub loops: Vec<PhoneLoop>,
    pub marks: Vec<PhoneMark>,
    pub gone_loops: Vec<[f32; 2]>,
    pub gone_marks: Vec<f32>,
}

/// A loop saved on a song on the computer: its name, where it starts and ends (seconds).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct PhoneLoop {
    pub name: String,
    pub a: f32,
    pub b: f32,
}

/// A bookmark on a song on the computer: where (seconds), its name.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct PhoneMark {
    pub t: f32,
    pub name: String,
}

/// The computer's loops and bookmarks on a song that came from it (its copy here, or the very recording), to put on
/// it (`put_marks`, on the screen's thread: practice.json is the app's).
#[derive(Clone)]
pub(crate) struct SongMarks {
    pub song: Song,
    pub loops: Vec<PhoneLoop>,
    pub marks: Vec<PhoneMark>,
}

/// The messages this side uses, named and shaped as the computer's (sync.rs `Wire`).
#[derive(Serialize, Deserialize)]
#[serde(tag = "t")]
enum Wire {
    Join { id: u64, name: String, nonce: u64, host: bool },
    Answer { mac: u64 },
    Welcome { mac: u64, key: [u64; 2] },
    No { why: String },
    Proof { nonce: u64, mac: u64 },
    Get { path: String },
    File { size: u64 },
    Sum { mac: u64 },
    PhoneJoin { id: u64, name: String, nonce: u64, hint: u32 },
    PhoneHello { id: u64, nonce: u64 },
    Lists,
    ListsAre { name: String, lists: Vec<PhoneList> },
    Fetch { id: i64 },
    Wait,
    Marks { songs: Vec<PhoneMarks> },
    Took,
    Links {
        links: Vec<String>,
        #[serde(default)]
        ids: Vec<u64>,
    },
}

/// What the work in the background is doing, for the screen.
#[derive(Default, Clone)]
pub(crate) struct Progress {
    pub busy: bool,
    /// what it's doing now, and what went wrong
    pub step: String,
    pub err: String,
    /// how far (0-1)
    pub done: f32,
    /// what the computer has (after a look), and the linked computer when it changed (to keep)
    pub there: Option<Arc<Vec<PhoneList>>>,
    pub comp: Option<Computer>,
    /// the copy finished: lists.json to read again
    pub copied: bool,
    /// the computer's loops and bookmarks for the songs that came, to put on them
    pub marks: Vec<SongMarks>,
    /// what a look by itself has to say (new songs that don't fit)
    pub note: String,
}

/// MY TRACKS > LISTS: the computer, the playlists here, the code being typed, the playlist open.
pub(crate) struct Pickup {
    pub comp: Computer,
    pub lists: Vec<List>,
    pub code: String,
    pub open: Option<usize>,
    pub prog: Arc<Mutex<Progress>>,
    /// REMOVE pressed once on the open playlist
    pub del_ask: bool,
    /// (a test copy: every song saved from the computer once its playlists are in)
    pub auto_copy: bool,
    /// a look to make as soon as nothing else is under way (SAVE from the computer, SHOW THEM)
    pub soon: bool,
    /// the computer is near: on this Wi-Fi and seen lately (`near_now`, looked at every few seconds); SAVE takes
    /// from it then (`from_pc`), else from YouTube
    pub near: bool,
    pub near_at: Option<Instant>,
    pub from_pc: bool,
    /// when the playlists here last looked for changes on the computer (the first look a few seconds after start)
    pub checked: Option<Instant>,
    /// playlists or songs gone from here: copies nothing uses any more to take off the phone (`drop_unused_copies`)
    pub tidy: bool,
}

impl Pickup {
    pub(crate) fn load() -> Pickup {
        let mut comp: Computer = load_json("computer.json");
        if comp.me == 0 {
            comp.me = random().max(1);
            save_json("computer.json", &comp);
        }
        Pickup {
            comp,
            lists: load_json("lists.json"),
            code: String::new(),
            open: None,
            prog: Default::default(),
            del_ask: false,
            auto_copy: false,
            soon: false,
            near: false,
            near_at: None,
            from_pc: true,
            checked: Instant::now().checked_sub(CHECK_EVERY.saturating_sub(Duration::from_secs(4))),
            tidy: false,
        }
    }

    pub(crate) fn progress(&self) -> Progress {
        lock(&self.prog).clone()
    }

    pub(crate) fn busy(&self) -> bool {
        lock(&self.prog).busy
    }

    /// What the background work left: the computer to keep, the playlists to read again (the one open stays open).
    /// Songs asked for and playlists removed meanwhile are kept (the work had the computer as it was).
    pub(crate) fn take(&mut self) {
        let mut p = lock(&self.prog);
        if let Some(mut c) = p.comp.take() {
            let before = (c.want.clone(), c.hidden.clone());
            c.want.extend(self.comp.want.iter().filter(|k| !c.copied.contains_key(*k) && !c.no.contains(*k)).cloned());
            c.hidden = self.comp.hidden.clone();
            if (c.want.clone(), c.hidden.clone()) != before {
                save_json("computer.json", &c);
            }
            self.comp = c;
        }
        if std::mem::take(&mut p.copied) {
            let open = self.open.and_then(|i| self.lists.get(i)).map(|l| (l.name.clone(), l.from.clone()));
            self.lists = load_json("lists.json");
            self.open = open.and_then(|(name, from)| self.lists.iter().position(|l| l.name == name && l.from == from));
            self.tidy = true;
        }
    }

    /// Whether the computer is near now: the phone on the network it was last found on, and seen there in the last
    /// 10 minutes (nothing is sent to tell).
    pub(crate) fn near_now(&self) -> bool {
        self.comp.linked() && home_net(&self.comp) && crate::yt::now_secs().saturating_sub(self.comp.checked) < 600
    }

    /// SAVE from the computer: these songs (`List::ckeys`) copied to the phone with the next look, which starts as
    /// soon as nothing else is under way.
    pub(crate) fn save(&mut self, keys: Vec<String>) {
        for k in keys.into_iter().filter(|k| !k.is_empty()) {
            self.comp.no.remove(&k);
            self.comp.want.insert(k);
        }
        save_json("computer.json", &self.comp);
        self.soon = true;
    }

    /// How much a playlist's songs not on the phone yet take, copied from the computer (from its last look; none:
    /// not looked at this run; the ones it couldn't send left out: they come from YouTube).
    pub(crate) fn list_bytes(&self, name: &str) -> Option<u64> {
        let there = self.progress().there?;
        let l = there.iter().find(|l| l.name == name)?;
        Some(bytes_to_copy(&self.comp, std::iter::once(l), false, true))
    }

    /// The playlists taken off the phone brought back with the next look (SHOW THEM).
    pub(crate) fn show_hidden(&mut self) {
        self.comp.hidden.clear();
        save_json("computer.json", &self.comp);
        self.soon = true;
    }

    /// The computer's loops and bookmarks for the songs that came (once).
    pub(crate) fn take_marks(&self) -> Vec<SongMarks> {
        std::mem::take(&mut lock(&self.prog).marks)
    }

    /// Link with the computer showing this code, then look at its playlists.
    pub(crate) fn link(&self, code: &str) {
        let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        let comp = self.comp.clone();
        self.work(false, move |p| {
            say(p, "Looking for your computer...");
            let comp = link_with(&comp, &code, p)?;
            lock(p).comp = Some(comp.clone());
            sync_with(comp, Vec::new(), false, p)
        });
    }

    /// The playlists here brought up to date with the linked computer's (`quiet`: a look by itself, nothing said
    /// when it isn't around): `sync_with`.
    pub(crate) fn sync(&self, quiet: bool, mine: Vec<PhoneMarks>) {
        let comp = self.comp.clone();
        if !comp.linked() {
            return;
        }
        self.work(quiet, move |p| sync_with(comp, mine, quiet, p));
    }

    /// Unlink: the code is typed again to copy more (the playlists here stay).
    pub(crate) fn unlink(&mut self) {
        self.comp = Computer { me: self.comp.me, copied: std::mem::take(&mut self.comp.copied), ..Default::default() };
        save_json("computer.json", &self.comp);
        *lock(&self.prog) = Progress::default();
        self.near = false;
    }

    /// A playlist taken off the phone (its copied files too, unless something else here has them: the app's
    /// `drop_unused_copies`); one from the computer stays off (`Computer::hidden`). Not while a copy or a look is
    /// under way (it writes the playlists too).
    pub(crate) fn remove(&mut self, i: usize) {
        if i >= self.lists.len() || self.busy() {
            return;
        }
        let l = self.lists.remove(i);
        if l.from == self.comp.name && self.comp.linked() {
            self.comp.hidden.insert(l.name);
            save_json("computer.json", &self.comp);
        }
        save_json("lists.json", &self.lists);
        self.open = None;
        self.tidy = true;
    }

    /// Work in the background (one piece at a time). `quiet`: a look by itself, whose failures (the computer not
    /// around) are only written to the log.
    fn work(&self, quiet: bool, f: impl FnOnce(&Arc<Mutex<Progress>>) -> Result<(), String> + Send + 'static) {
        {
            let mut p = lock(&self.prog);
            if p.busy {
                return;
            }
            p.busy = true;
            if !quiet {
                p.err.clear();
            }
            p.note.clear();
            p.done = 0.0;
        }
        let prog = self.prog.clone();
        let _ = std::thread::Builder::new().name("pickup".into()).spawn(move || {
            let r = f(&prog);
            let mut p = lock(&prog);
            p.busy = false;
            p.step.clear();
            if let Err(e) = r {
                api::log(&format!("pickup: {}", e));
                if !quiet {
                    p.err = e;
                }
            }
        });
    }
}

/// The playlists here brought up to date with the computer's: the work of `sync` (and of a link, once linked). First
/// the links shared to Backline and the loops and bookmarks made here go to it; then its playlists, renamed and
/// deleted ones followed here, and the songs (`copy_lists`).
fn sync_with(comp: Computer, mine: Vec<PhoneMarks>, quiet: bool, p: &Arc<Mutex<Progress>>) -> Result<(), String> {
    let links = any_shared();
    say(p, &format!("Checking {} for changes...", comp.name));
    // (not around: links shared meanwhile go over the relay; a look by itself looks over the network only when it's
    // the one the computer was on: a phone out and about doesn't knock on a cafe's devices)
    let (mut c, _) = match call_with(&comp, p, quiet, !quiet || home_net(&comp)) {
        Ok(c) => c,
        Err(e) => {
            if links {
                relay_waiting(&comp);
            }
            return Err(e);
        }
    };
    // (links shared to Backline first; an older Backline there doesn't know them and hangs up: called again)
    if links && send_links(&mut c).is_err() {
        c = call(&comp, p, quiet)?.0;
    }
    if !mine.is_empty() {
        // (an older Backline there doesn't know them and hangs up: called again for the playlists)
        let took = c.send(&Wire::Marks { songs: mine }).is_ok() && matches!(c.recv(), Ok(Wire::Took));
        if !took {
            api::log("pickup: the computer didn't take the phone's loops and bookmarks (an older Backline?)");
            c = call(&comp, p, quiet)?.0;
        }
    }
    let there = lists_on(&mut c)?;
    drop(c);
    lock(p).there = Some(Arc::new(there.clone()));
    let here: Vec<List> = load_json::<Vec<List>>("lists.json").into_iter().filter(|l| l.from == comp.name).collect();
    let (_, renamed, gone) = follow(&here, &there);
    if !renamed.is_empty() || !gone.is_empty() {
        let mut kept: Vec<List> = load_json("lists.json");
        kept.retain(|k| !(k.from == comp.name && gone.contains(&k.name)));
        for (old, new) in &renamed {
            if let Some(k) = kept.iter_mut().find(|k| k.from == comp.name && &k.name == old) {
                k.name = new.clone();
            }
        }
        save_json("lists.json", &kept);
        api::log(&format!("pickup: renamed {:?}, gone {:?}", renamed, gone));
        lock(p).copied = true;
    }
    let lists = prepared(&comp, there);
    copy_lists(comp, lists, quiet, p)
}

/// The computer's playlists the phone has: all but the ones removed here.
fn prepared(comp: &Computer, lists: Vec<PhoneList>) -> Vec<PhoneList> {
    lists.into_iter().filter(|l| !comp.hidden.contains(&l.name)).collect()
}

/// How much copying these playlists' songs would bring onto the phone: the ones not here yet, each once (`asked`:
/// only the ones asked for, SAVE; `quiet`, a look by itself: not the ones the computer couldn't send).
fn bytes_to_copy<'a>(comp: &Computer, lists: impl Iterator<Item = &'a PhoneList>, asked: bool, quiet: bool) -> u64 {
    let mut seen = BTreeSet::new();
    lists
        .flat_map(|l| l.songs.iter())
        .filter(|s| to_copy(comp, s) && (!asked || comp.want.contains(&key(s))) && !(quiet && comp.no.contains(&key(s))) && seen.insert(key(s)))
        .map(|s| s.size)
        .sum()
}

/// The computer's playlists the phone's (from it) keep up with: the one of the same name, else (renamed there) the one
/// with the most of its songs, at least half, that no playlist here is named for. And the phone's that are gone there
/// (none when the computer has no playlists at all: more likely a fresh start there than every one deleted).
fn follow(here: &[List], there: &[PhoneList]) -> (Vec<PhoneList>, Vec<(String, String)>, Vec<String>) {
    let (mut keep, mut renamed, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    let mut taken: BTreeSet<&str> = here.iter().map(|h| h.name.as_str()).collect();
    for h in here {
        if let Some(t) = there.iter().find(|t| t.name == h.name) {
            keep.push(t.clone());
            continue;
        }
        // (a playlist copied before the keys were kept: its songs' names here, as the computer named the ones copied)
        let mine: BTreeSet<String> = match h.keys.is_empty() {
            true => h.songs.iter().map(|s| format!("{}|{}", s.title, s.channel)).collect(),
            false => h.keys.iter().cloned().collect(),
        };
        let best = there
            .iter()
            .filter(|t| !taken.contains(t.name.as_str()))
            .map(|t| (t.songs.iter().filter(|s| mine.contains(&song_key(s))).count(), t))
            .filter(|(n, t)| *n > 0 && n * 2 >= mine.len().min(t.songs.len()))
            .max_by_key(|(n, _)| *n);
        match best {
            Some((_, t)) => {
                taken.insert(t.name.as_str());
                renamed.push((h.name.clone(), t.name.clone()));
                keep.push(t.clone());
            }
            None if !there.is_empty() => gone.push(h.name.clone()),
            None => {}
        }
    }
    (keep, renamed, gone)
}

/// The computer's loops and bookmarks on a song put in place of the ones it sent before. One of the computer's removed
/// here stays removed while the computer still has it. The phone's own stay, unless the computer has one at the same
/// spot: it took the phone's (sent first: `sync_with`), so from now on it's the computer's, kept as it has it (removed
/// here, removed there). The computer's come first, as it has them. True when anything changed.
pub(crate) fn put_marks(k: &mut Kept, loops: &[PhoneLoop], marks: &[PhoneMark]) -> bool {
    let near = |x: f32, y: f32| (x - y).abs() < 0.05;
    let before = (k.loops.clone(), k.marks.clone(), k.gone_loops.len(), k.gone_marks.len());
    k.gone_loops.retain(|g| loops.iter().any(|l| near(l.a, g[0]) && near(l.b, g[1])));
    k.gone_marks.retain(|g| marks.iter().any(|m| near(m.t, *g)));
    let mut out: Vec<Loop> = Vec::new();
    for (i, l) in loops.iter().enumerate().filter(|(_, l)| l.b > l.a) {
        if !k.gone_loops.iter().any(|g| near(g[0], l.a) && near(g[1], l.b)) {
            let name = if l.name.trim().is_empty() { format!("Loop {}", i + 1) } else { l.name.clone() };
            out.push(Loop { name, a: l.a, b: l.b, pc: true });
        }
    }
    let theirs = |a: f32, b: f32| loops.iter().any(|l| near(l.a, a) && near(l.b, b));
    out.extend(k.loops.iter().filter(|l| !l.pc && !theirs(l.a, l.b)).cloned());
    k.loops = out;
    let mut out: Vec<Mark> = marks
        .iter()
        .filter(|m| !k.gone_marks.iter().any(|g| near(*g, m.t)))
        .map(|m| Mark { t: m.t, name: m.name.clone(), pc: true })
        .collect();
    out.extend(k.marks.iter().filter(|m| !m.pc && !marks.iter().any(|x| near(x.t, m.t))).cloned());
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    k.marks = out;
    (k.loops.clone(), k.marks.clone(), k.gone_loops.len(), k.gone_marks.len()) != before
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn say(p: &Arc<Mutex<Progress>>, s: &str) {
    lock(p).step = s.to_string();
}

/// The room left on the phone, where copied songs go (unknown on the PC copy, but for PHONE_FREE_GB).
pub(crate) fn free_space() -> Option<u64> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let dir = files_dir();
        let _ = std::fs::create_dir_all(&dir);
        let c = std::ffi::CString::new(dir.to_string_lossy().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        return Some(st.f_bavail as u64 * st.f_frsize as u64);
    }
    #[allow(unreachable_code)]
    std::env::var("PHONE_FREE_GB").ok().and_then(|g| g.parse::<f64>().ok()).map(|g| (g * 1e9) as u64)
}

/// Where copied songs live: the app's own folder (an iPhone's Files app doesn't show it twice).
pub(crate) fn files_dir() -> std::path::PathBuf {
    api::config_dir().join("from_computer")
}

/// The phone's name, as the computer shows it.
fn phone_name() -> String {
    if cfg!(target_os = "ios") {
        "iPhone".to_string()
    } else {
        "Android phone".to_string()
    }
}

// ---------------------------------------------------------------- finding and linking

/// The phone's own address on the network (nothing is sent to find it).
fn own_ip() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match s.local_addr().ok()? {
        SocketAddr::V4(a) if !a.ip().is_loopback() && !a.ip().is_unspecified() => Some(*a.ip()),
        _ => None,
    }
}

/// Every address on the phone's network with Backline's port open (and this device itself, for the PC copy), the
/// last place the computer was first.
fn open_ports(last: &str) -> Vec<SocketAddr> {
    // (a test copy, PHONE_PICKUP_ADDR or a file PICKUP_ADDR in the app's outside folder: that address alone, nothing
    // else on the network tried)
    let file = std::env::var_os("BACKLINE_FILES").map(|d| std::path::PathBuf::from(d).join("PICKUP_ADDR"));
    let test = file.and_then(|f| std::fs::read_to_string(f).ok()).or_else(|| std::env::var("PHONE_PICKUP_ADDR").ok());
    if let Some(a) = test.and_then(|a| a.trim().parse::<SocketAddr>().ok()) {
        return TcpStream::connect_timeout(&a, Duration::from_millis(600)).map(|_| vec![a]).unwrap_or_default();
    }
    let mut cands: Vec<SocketAddr> = last.parse().into_iter().collect();
    cands.push(SocketAddr::from((Ipv4Addr::LOCALHOST, SYNC_PORT)));
    let own = own_ip();
    if let Some(ip) = own {
        let o = ip.octets();
        for h in 1..=254u8 {
            let a = Ipv4Addr::new(o[0], o[1], o[2], h);
            if a != ip {
                cands.push(SocketAddr::from((a, SYNC_PORT)));
            }
        }
    }
    cands.dedup();
    let (found, next, cands) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicUsize::new(0)), Arc::new(cands));
    let threads: Vec<_> = (0..48)
        .map(|_| {
            let (found, next, cands) = (found.clone(), next.clone(), cands.clone());
            std::thread::spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(a) = cands.get(i) else { break };
                if TcpStream::connect_timeout(a, Duration::from_millis(600)).is_ok() {
                    lock(&found).push((i, *a));
                }
            })
        })
        .collect();
    for t in threads {
        let _ = t.join();
    }
    let mut v = std::mem::take(&mut *lock(&found));
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

/// Whether the phone is on the network the computer was last found on (nothing is sent to tell).
fn home_net(comp: &Computer) -> bool {
    match (comp.addr.parse::<SocketAddr>(), own_ip()) {
        (Ok(SocketAddr::V4(a)), _) if a.ip().is_loopback() => true,
        (Ok(SocketAddr::V4(a)), Some(me)) => a.ip().octets()[..3] == me.octets()[..3],
        _ => false,
    }
}

/// Looks a few times (an iPhone's first look waits for its question about the network to be answered).
fn find(last: &str, p: &Arc<Mutex<Progress>>) -> Vec<SocketAddr> {
    for i in 0..4 {
        let v = open_ports(last);
        if !v.is_empty() {
            return v;
        }
        if i == 0 && cfg!(target_os = "ios") {
            say(p, "If your iPhone asks, let Backline find devices on your network...");
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    Vec::new()
}

const NOT_FOUND: &str = "Your computer wasn't found. On the computer, open Backline > Preferences and turn SYNC on; both need to be on the same Wi-Fi.";

/// Links with the computer showing `code`: each Backline found is asked (only the one with that code answers).
fn link_with(comp: &Computer, code: &str, p: &Arc<Mutex<Progress>>) -> Result<Computer, String> {
    if code.len() != 6 {
        return Err("The code is 6 digits".to_string());
    }
    let ck = code_key(code);
    let hint = (mac(ck, &[b"hint"]) & 0xffff) as u32;
    let (mut last_no, mut others) = (String::new(), false);
    for a in find(&comp.addr, p) {
        let Ok(s) = TcpStream::connect_timeout(&a, Duration::from_secs(3)) else { continue };
        let mut c = Conn::new(s);
        let nj = random();
        if c.send(&Wire::PhoneJoin { id: comp.me, name: phone_name(), nonce: nj, hint }).is_err() {
            continue;
        }
        let (nh, name) = match c.recv() {
            Ok(Wire::Join { nonce, name, .. }) => (nonce, name),
            Ok(Wire::No { why }) => {
                if why.contains("not this computer") {
                    others = true;
                } else {
                    last_no = why;
                }
                continue;
            }
            _ => continue,
        };
        c.send(&Wire::Answer { mac: mac(ck, &[b"phone", &le(nj), &le(nh)]) })?;
        match c.recv()? {
            Wire::Welcome { mac: m, key } if m == mac(ck, &[b"host", &le(nh), &le(nj)]) => {
                let pad = pad(ck, nj, nh);
                let comp = Computer { name, key: [key[0] ^ pad[0], key[1] ^ pad[1]], addr: a.to_string(), ..comp.clone() };
                save_json("computer.json", &comp);
                return Ok(comp);
            }
            Wire::No { why } => last_no = why,
            _ => {}
        }
    }
    Err(if !last_no.is_empty() {
        format!("{}: check the code on your computer.", last_no)
    } else if others {
        "No computer here shows that code. Check it in Backline > Preferences > SYNC on your computer (it changes once it's used).".to_string()
    } else {
        NOT_FOUND.to_string()
    })
}

/// A call to the linked computer, proven (it holds the key): where it was last, else wherever it is now (`quiet`: one
/// look over the network, no waiting for it).
fn call(comp: &Computer, p: &Arc<Mutex<Progress>>, quiet: bool) -> Result<(Conn, Computer), String> {
    call_with(comp, p, quiet, true)
}

/// The same, where it was last only, unless `scan`.
fn call_with(comp: &Computer, p: &Arc<Mutex<Progress>>, quiet: bool, scan: bool) -> Result<(Conn, Computer), String> {
    let mut tried = Vec::new();
    for round in 0..2 {
        let addrs: Vec<SocketAddr> = match round {
            0 => comp.addr.parse().into_iter().collect(),
            _ if !scan => Vec::new(),
            _ if quiet => open_ports(""),
            _ => find("", p),
        };
        for a in addrs {
            if tried.contains(&a) {
                continue;
            }
            tried.push(a);
            let Ok(s) = TcpStream::connect_timeout(&a, Duration::from_secs(3)) else { continue };
            let mut c = Conn::new(s);
            let mine = random();
            if c.send(&Wire::PhoneHello { id: comp.me, nonce: mine }).is_err() {
                continue;
            }
            match c.recv() {
                Ok(Wire::Proof { nonce, mac: m }) if m == mac(comp.key, &[b"phone", &le(mine), &le(nonce)]) => {
                    c.key = Some(session(comp.key, mine, nonce));
                    let mut comp = comp.clone();
                    if comp.addr != a.to_string() {
                        comp.addr = a.to_string();
                        save_json("computer.json", &comp);
                        lock(p).comp = Some(comp.clone());
                    }
                    return Ok((c, comp));
                }
                Ok(Wire::No { why }) if round == 0 => return Err(why),
                _ => {}
            }
        }
        if round == 0 {
            say(p, &format!("Looking for {}...", comp.name));
        }
    }
    Err(NOT_FOUND.to_string())
}

/// The computer's playlists, asked on a call made.
fn lists_on(c: &mut Conn) -> Result<Vec<PhoneList>, String> {
    c.send(&Wire::Lists)?;
    match c.recv()? {
        Wire::ListsAre { lists, .. } => Ok(lists),
        Wire::No { why } => Err(why),
        _ => Err("an unexpected answer".to_string()),
    }
}

// ---------------------------------------------------------------- links shared to Backline

/// A link shared to Backline, kept until the computer has it over Wi-Fi (shared.json): its own number (the computer
/// adds it once, however it comes), the link, and when it went over the relay (0: not yet; sent then, it still goes
/// over Wi-Fi once home, in case the computer missed it).
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub(crate) struct SharedLink {
    pub id: u64,
    pub link: String,
    pub relayed: u64,
}

/// One at a time: the shared links read, sent and written back (the app's look, a share and Android's try can come at
/// once).
static SENDING: Mutex<()> = Mutex::new(());

/// The link in what was shared (an app often shares words around it: "Watch this! https://...").
pub(crate) fn first_link(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|w| {
        let i = w.find("https://").or_else(|| w.find("http://"))?;
        let l = w[i..].trim_end_matches(|c: char| ")]>\"',.!?\u{201D}\u{2019}".contains(c));
        (l.len() > 12).then(|| l.to_string())
    })
}

/// The shared links kept (ones that went over the relay a fortnight ago or more let go: the computer has had them).
fn shared() -> Vec<SharedLink> {
    let mut v: Vec<SharedLink> = load_json("shared.json");
    // (the first version's list: links alone)
    let old: Vec<String> = load_json("outbox.json");
    if !old.is_empty() {
        v.extend(old.into_iter().map(|link| SharedLink { id: random().max(1), link, relayed: 0 }));
        save_json("shared.json", &v);
        let _ = std::fs::remove_file(api::config_dir().join("outbox.json"));
    }
    let now = crate::yt::now_secs();
    v.retain(|l| l.relayed == 0 || now.saturating_sub(l.relayed) < 14 * 86_400);
    v
}

/// The links shared to Backline that haven't gone to the computer yet (over Wi-Fi or the relay).
pub(crate) fn waiting_links() -> Vec<String> {
    shared().into_iter().filter(|l| l.relayed == 0).map(|l| l.link).collect()
}

/// Whether any shared link is still to go over Wi-Fi (the relay's too).
pub(crate) fn any_shared() -> bool {
    !shared().is_empty()
}

/// A link shared, kept to go (the same one shared twice before it's gone goes once).
fn keep_link(link: &str) {
    let _one = lock(&SENDING);
    let mut v = shared();
    if !v.iter().any(|l| l.link == link && l.relayed == 0) {
        v.push(SharedLink { id: random().max(1), link: link.to_string(), relayed: 0 });
        save_json("shared.json", &v);
    }
}

/// The shared links, on a call made (the relay's too: the computer drops ones it had): how many it took (off the list
/// then; one shared meanwhile stays).
fn send_links(c: &mut Conn) -> Result<usize, String> {
    let _one = lock(&SENDING);
    let v = shared();
    if v.is_empty() {
        return Ok(0);
    }
    c.send(&Wire::Links { links: v.iter().map(|l| l.link.clone()).collect(), ids: v.iter().map(|l| l.id).collect() })?;
    match c.recv()? {
        Wire::Took => {
            let mut now = shared();
            now.retain(|l| !v.iter().any(|x| x.id == l.id));
            save_json("shared.json", &now);
            let n = v.iter().filter(|l| l.relayed == 0).count();
            api::log(&format!("pickup: {} went to the computer ({} sent again after the relay)", n, v.len() - n));
            Ok(n)
        }
        Wire::No { why } => Err(why),
        _ => Err("an unexpected answer".to_string()),
    }
}

/// The links waiting dropped on the relay for the computer (relay.rs): how many went, and how many still wait (no
/// connection; a link too long for it waits for Wi-Fi).
fn relay_waiting(comp: &Computer) -> (usize, usize) {
    let _one = lock(&SENDING);
    let mut v = shared();
    let (mut sent, mut left) = (0, 0);
    for l in v.iter_mut().filter(|l| l.relayed == 0) {
        match crate::relay::publish(comp.key, random(), l.id, &l.link) {
            Ok(()) => {
                l.relayed = crate::yt::now_secs();
                sent += 1;
            }
            Err(e) => {
                api::log(&format!("pickup: the relay didn't take a link: {}", e));
                left += 1;
            }
        }
    }
    if sent > 0 {
        save_json("shared.json", &v);
        api::log(&format!("pickup: {} went over the relay", sent));
    }
    (sent, left)
}

/// Something shared to Backline (Android's Share): its link kept, then sent. What to say, and whether any still wait
/// (Android tries again once there's a connection).
pub(crate) fn share(text: &str) -> (String, bool) {
    let Some(link) = first_link(text) else {
        return ("Nothing to send: share a link to a video or a post".to_string(), !waiting_links().is_empty());
    };
    keep_link(&link);
    let r = send_waiting();
    api::log(&format!("share: {} (waiting: {})", r.0, r.1));
    r
}

/// The shared links sent to the linked computer: over Wi-Fi when it's around (where it was last, else looked for on
/// this network when that's the network it was on: a phone out and about doesn't knock on a cafe's devices), else the
/// ones waiting over the relay.
pub(crate) fn send_waiting() -> (String, bool) {
    let comp: Computer = load_json("computer.json");
    if !comp.linked() {
        // (nothing for Android to try again: it goes with the first look once linked)
        return ("Link Backline with your computer first (My Tracks > Lists). Your link goes once it is.".to_string(), false);
    }
    let p = Arc::new(Mutex::new(Progress::default()));
    match call_with(&comp, &p, true, home_net(&comp)).and_then(|(mut c, _)| send_links(&mut c)) {
        Ok(n) => return (if n > 1 { format!("Sent {} links to {}", n, comp.name) } else { format!("Sent to {}", comp.name) }, false),
        Err(e) => api::log(&format!("pickup: not over Wi-Fi: {}", e)),
    }
    let (sent, left) = relay_waiting(&comp);
    match (sent, left) {
        (_, 0) => (if sent > 1 { format!("Sent {} links to {}", sent, comp.name) } else { format!("Sent to {}", comp.name) }, false),
        (_, n) => {
            let what = if n > 1 { format!("{} links", n) } else { "the link".to_string() };
            (format!("No connection right now: {} goes to {} once there is one", what, comp.name), true)
        }
    }
}

// ---------------------------------------------------------------- copying

/// The playlists to the phone: the songs asked for copied (`Computer::want`, each once), YouTube songs as their
/// videos, the rest looked for on YouTube. The phone's playlists of the same names are replaced (only written when
/// they change); the others stay. The computer's loops and bookmarks go with the songs (`Progress::marks`). `quiet`: a
/// look by itself.
fn copy_lists(mut comp: Computer, lists: Vec<PhoneList>, quiet: bool, p: &Arc<Mutex<Progress>>) -> Result<(), String> {
    // (computer.json written when it changes: when it was last checked alone isn't worth a write)
    let unchecked = |c: &Computer| serde_json::to_string(&Computer { checked: 0, ..c.clone() }).unwrap_or_default();
    let comp_before = unchecked(&comp);
    let dir = files_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // (songs asked for that are here now, or in none of its playlists any more: not wanted)
    let all: BTreeSet<String> = lists.iter().flat_map(|l| l.songs.iter()).filter(|s| to_copy(&comp, s)).map(key).collect();
    comp.want.retain(|k| all.contains(k));
    // the songs to copy (each once, however many playlists have it), and how much (a song the computer gets first:
    // about); too much for the room the phone has: none, and that's said
    let mut want: Vec<&PhoneSong> = Vec::new();
    for s in lists.iter().flat_map(|l| l.songs.iter()).filter(|s| to_copy(&comp, s) && comp.want.contains(&key(s)) && !(quiet && comp.no.contains(&key(s)))) {
        if !want.iter().any(|w| key(w) == key(s)) {
            want.push(s);
        }
    }
    let total: u64 = want.iter().map(|s| s.size).sum::<u64>();
    if !want.is_empty() && free_space().is_some_and(|f| total > f.saturating_sub(ROOM)) {
        lock(p).note = format!("The songs to save need {}, more than this phone has room for.", crate::yt::fmt_size(total));
        want.clear();
    }
    let (total, mut got, mut cant) = (total.max(1), 0u64, 0usize);
    if !want.is_empty() {
        // (goes on when the phone shows another app)
        let _busy = crate::bridge::busy("Copying songs from your computer");
        let (mut c, now) = call(&comp, p, quiet)?;
        comp.addr = now.addr;
        for (i, s) in want.iter().enumerate() {
            say(p, &format!("Copying {} of {} from {}: {}", i + 1, want.len(), comp.name, s.title));
            // a file there as it is; a Tidal or YouTube song as the computer has it (or gets it: it may take a while)
            let fetch = s.kind != "file";
            let ext = match fetch {
                true => "m4a".to_string(),
                false => std::path::Path::new(&s.src).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_else(|| "mp3".into()),
            };
            let mut to = dir.join(format!("{:016x}.{}", hash_str(&key(s)), ext));
            c.send(&if fetch { Wire::Fetch { id: s.id } } else { Wire::Get { path: s.src.clone() } })?;
            match recv_file(&mut c, &to, |n| {
                lock(p).done = (((got + n) as f64 / total as f64) as f32).min(1.0);
            }) {
                Ok(n) => {
                    got += n;
                    if fetch {
                        to = named_by_kind(&to);
                    }
                    let here = to.to_string_lossy().to_string();
                    if s.kind == "file" {
                        comp.copied.insert(s.src.clone(), here.clone());
                    }
                    if s.id != 0 {
                        comp.copied.insert(id_key(s.id), here);
                    }
                    comp.no.remove(&key(s));
                    comp.want.remove(&key(s));
                }
                // (that one can't be had: it plays from YouTube)
                Err(Fail::No(why)) => {
                    api::log(&format!("pickup: {}: {}", s.title, why));
                    comp.no.insert(key(s));
                    comp.want.remove(&key(s));
                    cant += 1;
                }
                Err(Fail::Net(why)) => {
                    save_json("computer.json", &comp);
                    lock(p).comp = Some(comp.clone());
                    return Err(format!("The copy stopped: {}", why));
                }
            }
            if i % 10 == 9 {
                save_json("computer.json", &comp);
            }
        }
        save_json("computer.json", &comp);
        if cant > 0 {
            let what = if cant == 1 { "1 song".to_string() } else { format!("{} songs", cant) };
            lock(p).note = format!("{} couldn't come from {}: they play from YouTube.", what, comp.name);
        }
    }
    // each playlist as phone songs (the songs looked for on YouTube now, once each; one looked for before, as it was
    // found then: LOOK AGAIN looks again for the ones not found). Written as they're found, every 20, so a long first
    // look shows songs early and a look cut short keeps what it found.
    let mut found: BTreeMap<String, Option<Song>> = BTreeMap::new();
    let finds: Vec<&PhoneSong> =
        lists.iter().flat_map(|l| l.songs.iter()).filter(|s| (s.kind == "find" || s.kind == "file") && video(s).is_empty() && have(&comp, s).is_none()).collect();
    let mut searched = 0;
    for (i, s) in finds.iter().enumerate() {
        let q = query(s);
        if found.contains_key(&q) {
            continue;
        }
        if let Some(f) = comp.found.get(&q).filter(|f| quiet || !f.vid.is_empty()) {
            found.insert(q, (!f.vid.is_empty()).then(|| f.clone()));
            continue;
        }
        say(p, &format!("Finding {} of {} on YouTube: {}", i + 1, finds.len(), s.title));
        lock(p).done = (i + 1) as f32 / finds.len() as f32;
        match crate::yt::yt_search(&q) {
            Ok(v) => {
                let hit = best(s, v);
                comp.found.insert(q.clone(), hit.clone().unwrap_or_default());
                found.insert(q, hit);
            }
            // (no connection: not "not found"; the next look carries on)
            Err(e) => {
                api::log(&format!("pickup: YouTube search stopped: {}", e));
                break;
            }
        }
        searched += 1;
        if searched % 20 == 0 {
            write_lists(&comp, &lists, &found, p);
            save_json("computer.json", &comp);
        }
    }
    write_lists(&comp, &lists, &found, p);
    // the computer's loops and bookmarks, for the songs here that are its recording: its copy, the same video, or one
    // found on YouTube as long as its own (within 2 s)
    let mut marks: Vec<SongMarks> = Vec::new();
    for s in lists.iter().flat_map(|l| l.songs.iter()) {
        let Some(here) = phone_song(&comp, s, &found) else { continue };
        let same = !here.path.is_empty() || (!video(s).is_empty() && here.vid == video(s)) || (s.dur > 0.0 && here.secs > 0.0 && (here.secs - s.dur).abs() <= 2.0);
        if same && !marks.iter().any(|m| m.song.vid == here.vid) {
            if s.tid != 0 {
                comp.tids.insert(here.vid.clone(), s.tid);
            }
            marks.push(SongMarks { song: here, loops: s.loops.clone(), marks: s.marks.clone() });
        }
    }
    comp.checked = crate::yt::now_secs();
    let mut pr = lock(p);
    if unchecked(&comp) != comp_before {
        save_json("computer.json", &comp);
    }
    pr.marks = marks;
    pr.comp = Some(comp);
    Ok(())
}

/// The computer's playlists as the phone has them, into lists.json (when they changed; the screen reads them again).
fn write_lists(comp: &Computer, lists: &[PhoneList], found: &BTreeMap<String, Option<Song>>, p: &Arc<Mutex<Progress>>) {
    let mut kept: Vec<List> = load_json("lists.json");
    let before = serde_json::to_string(&kept).unwrap_or_default();
    for l in lists {
        let (mut songs, mut ckeys) = (Vec::new(), Vec::new());
        for s in &l.songs {
            if let Some(x) = phone_song(comp, s, found) {
                songs.push(x);
                ckeys.push(key(s));
            }
        }
        let list = List { name: l.name.clone(), from: comp.name.clone(), songs, keys: l.songs.iter().map(song_key).collect(), ckeys };
        match kept.iter_mut().find(|k| k.name == l.name && k.from == comp.name) {
            Some(k) => *k = list,
            None => kept.push(list),
        }
    }
    if serde_json::to_string(&kept).unwrap_or_default() != before {
        save_json("lists.json", &kept);
        lock(p).copied = true;
    }
}

/// A song from the computer as it is on the phone: its copy here, its YouTube video, or the one found on YouTube for
/// it (none: not found).
fn phone_song(comp: &Computer, s: &PhoneSong, found: &BTreeMap<String, Option<Song>>) -> Option<Song> {
    match (have(comp, s), video(s)) {
        (Some(here), _) => Some(Song { vid: format!("file:{}", hash_str(&here)), title: s.title.clone(), channel: s.artist.clone(), secs: s.dur, path: here, ..Default::default() }),
        (None, v) if v.len() == 11 => Some(Song { vid: v.to_string(), title: s.title.clone(), channel: s.artist.clone(), secs: s.dur, ..Default::default() }),
        _ => found.get(&query(s)).cloned().flatten(),
    }
}

/// A song's own YouTube video: a YouTube song's (sent as its file when it's saved there; none: not a YouTube song).
fn video(s: &PhoneSong) -> &str {
    if s.kind == "yt" {
        &s.src
    } else {
        &s.vid
    }
}

/// What a song is looked for on YouTube by: its artist and title.
fn query(s: &PhoneSong) -> String {
    format!("{} {}", s.artist, s.title).trim().to_string()
}

/// A song as the computer names it (the same whether it's saved there or not, copied or found on YouTube): its title
/// and artist.
fn song_key(s: &PhoneSong) -> String {
    format!("{}|{}", s.title, s.artist)
}

/// Where a song from the computer is on the phone, if it's been copied: a file by where it is there (the same size),
/// a Tidal or YouTube song by its number.
fn have(comp: &Computer, s: &PhoneSong) -> Option<String> {
    let by_path = comp.copied.get(&s.src).filter(|h| s.kind == "file" && std::fs::metadata(h).is_ok_and(|m| m.len() == s.size));
    let by_id = comp.copied.get(&id_key(s.id)).filter(|h| s.id != 0 && std::fs::metadata(h).is_ok_and(|m| m.len() > 0));
    by_path.or(by_id).cloned()
}

/// Whether this song can be copied from the computer: a file there, or a Tidal or YouTube song the computer can send
/// (not one this phone has already: copied, or a YouTube song it saved itself).
fn to_copy(comp: &Computer, s: &PhoneSong) -> bool {
    let can = match s.kind.as_str() {
        "file" => s.vid.is_empty() || !crate::yt::saved(&s.vid),
        "yt" => s.id != 0 && !crate::yt::saved(&s.src),
        _ => s.id != 0,
    };
    can && have(comp, s).is_none()
}

/// A song's key in `Computer::copied`: a Tidal or YouTube song's number, else where its file is there.
fn key(s: &PhoneSong) -> String {
    if s.id != 0 {
        id_key(s.id)
    } else {
        s.src.clone()
    }
}

fn id_key(id: i64) -> String {
    format!("id:{}", id)
}

/// A song sent as the computer had it, named for what it is (FLAC, MP3, Ogg, WAV; else the m4a it came as).
fn named_by_kind(p: &std::path::Path) -> std::path::PathBuf {
    let mut head = [0u8; 4];
    let n = std::fs::File::open(p).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    let h = &head[..n];
    let ext = if h.starts_with(b"fLaC") {
        "flac"
    } else if h.starts_with(b"ID3") || (n > 1 && h[0] == 0xFF && h[1] & 0xE0 == 0xE0) {
        "mp3"
    } else if h.starts_with(b"OggS") {
        "ogg"
    } else if h.starts_with(b"RIFF") {
        "wav"
    } else {
        return p.to_path_buf();
    };
    let to = p.with_extension(ext);
    match std::fs::rename(p, &to) {
        Ok(()) => to,
        Err(_) => p.to_path_buf(),
    }
}

/// The song among YouTube's results: one with its title in the name, by the same artist when one is, the nearest in
/// length; else the first.
fn best(s: &PhoneSong, v: Vec<Song>) -> Option<Song> {
    let lower = s.title.to_lowercase();
    let core = [" (", " [", " - "].iter().fold(lower.as_str(), |t, sep| t.split(sep).next().unwrap_or(t)).trim().to_string();
    let artist = s.artist.to_lowercase();
    let by = |x: &Song| !artist.is_empty() && (x.title.to_lowercase().contains(&artist) || x.channel.to_lowercase().contains(&artist));
    let near = |x: &&Song| if s.dur > 0.0 && x.secs > 0.0 { (x.secs - s.dur).abs() as i64 } else { 0 };
    let titled: Vec<&Song> = v.iter().filter(|x| !core.is_empty() && x.title.to_lowercase().contains(&core)).collect();
    let theirs: Vec<&Song> = titled.iter().copied().filter(|x| by(x)).collect();
    let pool = if theirs.is_empty() { titled } else { theirs };
    pool.into_iter().min_by_key(near).or(v.first()).cloned()
}

enum Fail {
    /// the computer said no to this one (the copy goes on)
    No(String),
    /// the connection broke
    Net(String),
}

/// A file as it comes (File, its bytes, Sum: checked), written whole (a .part file, then renamed). Its size.
fn recv_file(c: &mut Conn, to: &std::path::Path, mut on: impl FnMut(u64)) -> Result<u64, Fail> {
    // (Wait: the computer is still getting the song)
    let size = loop {
        match c.recv().map_err(Fail::Net)? {
            Wire::File { size } => break size,
            Wire::Wait => continue,
            Wire::No { why } => return Err(Fail::No(why)),
            _ => return Err(Fail::Net("an unexpected answer".to_string())),
        }
    };
    let part = to.with_extension("part");
    let mut f = std::fs::File::create(&part).map_err(|e| Fail::Net(e.to_string()))?;
    let mut h = file_hasher(c.key.unwrap_or_default(), size);
    let mut buf = vec![0u8; 256 << 10];
    let mut left = size;
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let n = c.s.read(&mut buf[..want]).map_err(|e| Fail::Net(e.to_string()))?;
        if n == 0 {
            return Err(Fail::Net("the computer hung up".to_string()));
        }
        h.write(&buf[..n]);
        f.write_all(&buf[..n]).map_err(|e| Fail::Net(e.to_string()))?;
        left -= n as u64;
        on(size - left);
    }
    drop(f);
    match c.recv().map_err(Fail::Net)? {
        Wire::Sum { mac: m } if m == h.finish() => {}
        _ => {
            let _ = std::fs::remove_file(&part);
            return Err(Fail::Net("a file came in damaged".to_string()));
        }
    }
    std::fs::rename(&part, to).map_err(|e| Fail::Net(e.to_string()))?;
    Ok(size)
}

// ---------------------------------------------------------------- the connection (as sync.rs has it)

/// A connection: each message with its length first and, once both hold the key, a signature after (over the side
/// it's from and its number in that direction). The phone is always the side that calls (0).
struct Conn {
    s: TcpStream,
    key: Option<[u64; 2]>,
    sent: u64,
    got: u64,
}

impl Conn {
    fn new(s: TcpStream) -> Conn {
        let _ = s.set_read_timeout(Some(TIMEOUT));
        let _ = s.set_write_timeout(Some(TIMEOUT));
        let _ = s.set_nodelay(true);
        Conn { s, key: None, sent: 0, got: 0 }
    }

    fn send(&mut self, w: &Wire) -> Result<(), String> {
        let body = serde_json::to_vec(w).map_err(|e| e.to_string())?;
        let sig = self.key.map_or(0, |k| mac(k, &[&[0], &le(self.sent), &body]));
        self.sent += 1;
        let mut out = Vec::with_capacity(body.len() + 12);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&le(sig));
        self.s.write_all(&out).map_err(|e| e.to_string())
    }

    fn recv(&mut self) -> Result<Wire, String> {
        let mut n = [0u8; 4];
        self.s.read_exact(&mut n).map_err(|e| e.to_string())?;
        let n = u32::from_le_bytes(n) as usize;
        if n > MAX {
            return Err("a message too big".to_string());
        }
        let mut body = vec![0u8; n + 8];
        self.s.read_exact(&mut body).map_err(|e| e.to_string())?;
        let mut sig = [0u8; 8];
        sig.copy_from_slice(&body[n..]);
        body.truncate(n);
        if let Some(k) = self.key {
            if u64::from_le_bytes(sig) != mac(k, &[&[1], &le(self.got), &body]) {
                return Err("a message not signed with the shared key".to_string());
            }
        }
        self.got += 1;
        serde_json::from_slice(&body).map_err(|e| e.to_string())
    }
}

/// SipHash 2-4 over the parts (each with its length first) under a 128-bit key.
#[allow(deprecated)]
fn mac(key: [u64; 2], parts: &[&[u8]]) -> u64 {
    let mut h = std::hash::SipHasher::new_with_keys(key[0], key[1]);
    for p in parts {
        h.write(&(p.len() as u64).to_le_bytes());
        h.write(p);
    }
    h.finish()
}

#[allow(deprecated)]
fn file_hasher(key: [u64; 2], size: u64) -> std::hash::SipHasher {
    let mut h = std::hash::SipHasher::new_with_keys(key[0], key[1]);
    h.write(b"file");
    h.write(&le(size));
    h
}

fn random() -> u64 {
    use std::hash::BuildHasher;
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.finish()
}

fn code_key(code: &str) -> [u64; 2] {
    [mac([0x6261_636b, 0x6c69_6e65], &[b"code0", code.as_bytes()]), mac([0x6261_636b, 0x6c69_6e65], &[b"code1", code.as_bytes()])]
}

fn pad(ck: [u64; 2], nj: u64, nh: u64) -> [u64; 2] {
    [mac(ck, &[b"key0", &le(nj), &le(nh)]), mac(ck, &[b"key1", &le(nj), &le(nh)])]
}

fn session(key: [u64; 2], a: u64, b: u64) -> [u64; 2] {
    [mac(key, &[b"s0", &le(a), &le(b)]), mac(key, &[b"s1", &le(a), &le(b)])]
}

fn le(n: u64) -> [u8; 8] {
    n.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lp(name: &str, a: f32, b: f32) -> PhoneLoop {
        PhoneLoop { name: name.into(), a, b }
    }

    fn mk(t: f32, name: &str) -> PhoneMark {
        PhoneMark { t, name: name.into() }
    }

    #[test]
    fn the_computers_loops_and_bookmarks_come_with_the_song() {
        let mut k = Kept::default();
        // the phone's own loops and bookmark are there first
        k.loops.push(Loop { name: "sent".into(), a: 1.0, b: 2.0, pc: false });
        k.loops.push(Loop { name: "not yet".into(), a: 70.0, b: 80.0, pc: false });
        k.marks.push(Mark { t: 50.0, name: "my spot".into(), pc: false });
        // the computer's come in front; the phone's it has too (it took them) are its own now, as it has them
        let theirs = [lp("head", 10.0, 20.0), lp("sent", 1.01, 2.0), lp("", 30.0, 40.0)];
        assert!(put_marks(&mut k, &theirs, &[mk(5.0, "solo"), mk(50.02, "my spot")]));
        let got: Vec<(&str, bool)> = k.loops.iter().map(|l| (l.name.as_str(), l.pc)).collect();
        assert_eq!(got, [("head", true), ("sent", true), ("Loop 3", true), ("not yet", false)]);
        assert_eq!(k.marks.iter().map(|m| (m.t, m.pc)).collect::<Vec<_>>(), [(5.0, true), (50.02, true)]);
        // the same again: nothing changes
        assert!(!put_marks(&mut k, &theirs, &[mk(5.0, "solo"), mk(50.02, "my spot")]));
        // renamed on the computer: renamed here; deleted there: gone here (the phone's own not sent yet stays)
        assert!(put_marks(&mut k, &[lp("the head", 10.0, 20.0)], &[]));
        assert_eq!(k.loops.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["the head", "not yet"]);
        assert!(k.marks.is_empty());
    }

    #[test]
    fn a_computer_loop_removed_on_the_phone_stays_removed() {
        let mut k = Kept::default();
        put_marks(&mut k, &[lp("head", 10.0, 20.0), lp("bridge", 30.0, 40.0)], &[mk(5.0, "solo")]);
        // removed here (as practice.rs does)
        let l = k.loops.remove(0);
        k.gone_loops.push([l.a, l.b]);
        let m = k.marks.remove(0);
        k.gone_marks.push(m.t);
        put_marks(&mut k, &[lp("head", 10.0, 20.0), lp("bridge", 30.0, 40.0)], &[mk(5.0, "solo")]);
        assert_eq!(k.loops.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["bridge"]);
        assert!(k.marks.is_empty());
        // deleted on the computer too: forgotten, so one saved there again later does come
        put_marks(&mut k, &[lp("bridge", 30.0, 40.0)], &[]);
        assert!(k.gone_loops.is_empty() && k.gone_marks.is_empty());
        put_marks(&mut k, &[lp("head again", 10.0, 20.0), lp("bridge", 30.0, 40.0)], &[]);
        assert_eq!(k.loops.len(), 2);
    }

    fn song(title: &str) -> PhoneSong {
        PhoneSong { kind: "find".into(), title: title.into(), artist: "Joe Henderson".into(), ..Default::default() }
    }

    fn there(name: &str, titles: &[&str]) -> PhoneList {
        PhoneList { name: name.into(), songs: titles.iter().map(|t| song(t)).collect() }
    }

    fn here(name: &str, titles: &[&str]) -> List {
        List { name: name.into(), from: "DESKTOP".into(), keys: titles.iter().map(|t| song_key(&song(t))).collect(), ..Default::default() }
    }

    #[test]
    fn playlists_here_follow_renames_and_deletes_on_the_computer() {
        let phone = [here("Gig", &["Blue Bossa", "Recorda Me", "Inner Urge"]), here("Old", &["Isotope"]), here("Same", &["Punjab"])];
        // "Gig" renamed "Friday gig" (a song added), "Old" deleted, "Same" as it was; "New" there isn't picked
        let comp = [there("Friday gig", &["Blue Bossa", "Recorda Me", "Inner Urge", "Serenity"]), there("Same", &["Punjab", "Mamacita"]), there("New", &["Isotope 2"])];
        let (keep, renamed, gone) = follow(&phone, &comp);
        assert_eq!(keep.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Friday gig", "Same"]);
        assert_eq!(renamed, [("Gig".to_string(), "Friday gig".to_string())]);
        assert_eq!(gone, ["Old"]);
        // a computer with no playlists at all: nothing here is taken away
        let (keep, renamed, gone) = follow(&phone, &[]);
        assert!(keep.is_empty() && renamed.is_empty() && gone.is_empty());
        // too few songs in common for a rename: gone
        let (_, renamed, gone) = follow(&[here("Gig", &["A", "B", "C", "D"])], &[there("Other", &["A", "X", "Y", "Z"])]);
        assert!(renamed.is_empty());
        assert_eq!(gone, ["Gig"]);
    }
}
