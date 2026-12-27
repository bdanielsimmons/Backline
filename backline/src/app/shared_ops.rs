//! SHARED LISTS, the app's side (data/shared.rs has the codes and what goes across). Once a second, what changed in a
//! shared playlist here goes across (`shared_look`: a song put in or taken out, your loops and bookmarks on one, the
//! first half minute of your copy once it has played); what comes in is put in (`shared_in`): the friend's songs,
//! played here from Tidal (logged in) or YouTube and looked for there when there's nothing to play them from yet
//! (`shared_place`, `shared_find`), their loops and bookmarks in a group named after them, moved when your copy of
//! the song starts a little earlier or later than theirs (`shared_put_theirs`, with `shared::line_up`).

use super::*;
use crate::shared::{self, Facts, Notes, Packet, Wire};
use crate::store::{Shared, SharedSong, Version};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Songs being looked for (by the list's code and the song's key), and what came of it: the facts with a way to play
/// it filled in, or nothing found.
static FINDING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static FOUND: Mutex<Vec<(String, String, Option<Facts>)>> = Mutex::new(Vec::new());
/// Song links pasted into a shared list, read: the list's code, the song's key and what it is (or what went wrong).
type LinkRead = Result<(String, Facts), String>;
static PASTED: Mutex<Vec<(String, LinkRead)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn is_video(src: &str) -> bool {
    src.len() == 11 && src.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A song's key, as both sides know it: its Tidal track, its YouTube video, or (a file, a SoundCloud song) its name.
pub(crate) fn song_key(v: &Version) -> String {
    match v.kind.as_str() {
        "tidal" => format!("tidal:{}", v.id),
        "yt" if is_video(&v.src) => format!("yt:{}", v.src),
        _ => format!("song:{} - {}", crate::sources::title_key(&v.artist), crate::sources::title_key(&v.title)),
    }
}

/// The copy of the song a version plays (its loops' times are on it).
fn plays_of(v: &Version) -> String {
    match v.kind.as_str() {
        "tidal" => format!("tidal:{}", v.id),
        "yt" => format!("yt:{}", v.src),
        k => format!("{}:{}", k, v.id),
    }
}

/// What a song here is, for the friend (put in by `by`, whose number for the list is `me`).
fn facts_of(v: &Version, by: &str, me: &str) -> Facts {
    let file = v.kind == "file" || v.kind == "dbx";
    Facts {
        title: v.title.clone(),
        artist: v.artist.clone(),
        album: v.album.clone(),
        dur: v.dur,
        // (a picture both can get: a Tidal cover or a web address; a file's own picture stays here)
        cover: if file { String::new() } else { v.cover.clone() },
        tidal: if v.kind == "tidal" { v.id } else { 0 },
        yt: if v.kind == "yt" && is_video(&v.src) { v.src.clone() } else { String::new() },
        spotify: String::new(),
        by: by.to_string(),
        from: me.to_string(),
        added: crate::unix_now() as i64,
    }
}

/// The song in the list here: from Tidal (logged in), else its YouTube video (None: neither known yet).
fn item_of(f: &Facts, tidal: bool) -> Option<Version> {
    let base =
        Version { title: f.title.clone(), artist: f.artist.clone(), album: f.album.clone(), dur: f.dur, ..Default::default() };
    if tidal && f.tidal != 0 {
        return Some(Version { kind: "tidal".into(), id: f.tidal, cover: f.cover.clone(), ..base });
    }
    if f.yt.is_empty() {
        return None;
    }
    let cover = if f.cover.is_empty() {
        format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", f.yt)
    } else {
        crate::api::cover_url(&f.cover, 320)
    };
    Some(Version { kind: "yt".into(), id: crate::store::hash_id(&format!("yt:{}", f.yt)), src: f.yt.clone(), cover, ..base })
}

/// Where a song opens in another app: Spotify, Tidal or YouTube (its own page when known, else a search for it).
pub(crate) fn open_link(f: &Facts, app: &str) -> String {
    let q = crate::sources::urlenc(format!("{} {}", f.artist, f.title).trim());
    match app {
        "spotify" if !f.spotify.is_empty() => format!("https://open.spotify.com/track/{}", f.spotify),
        "spotify" => format!("https://open.spotify.com/search/{}", q),
        "tidal" if f.tidal != 0 => format!("https://tidal.com/browse/track/{}", f.tidal),
        "tidal" => format!("https://listen.tidal.com/search?q={}", q),
        _ if !f.yt.is_empty() => format!("https://www.youtube.com/watch?v={}", f.yt),
        _ => format!("https://music.youtube.com/search?q={}", q),
    }
}

/// What a pasted song link is: Spotify, YouTube or Tidal (its key, and how it's read).
fn link_kind(link: &str) -> Option<(String, &'static str)> {
    if let Some(id) = crate::playlist_link::spotify_track_id(link) {
        return Some((format!("spotify:{}", id), "spotify"));
    }
    if let Some(v) = crate::sources::yt_video_id(link) {
        return Some((format!("yt:{}", v), "yt"));
    }
    let l = link.to_lowercase();
    if l.contains("tidal.com/") {
        let at = l.find("/track/").map(|i| i + 7)?;
        let id: String = l[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
        return id.parse::<i64>().ok().map(|n| (format!("tidal:{}", n), "tidal"));
    }
    None
}

fn hash_of(parts: &[&str]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish().max(1)
}

impl App {
    /// The shared lists by index, with their sharing.
    fn shared_lists(&self) -> Vec<usize> {
        (0..self.store.playlists.len()).filter(|&i| self.store.playlists[i].shared.is_some()).collect()
    }

    fn sh(&mut self, pi: usize) -> Option<&mut Shared> {
        self.store.playlists.get_mut(pi).and_then(|p| p.shared.as_mut())
    }

    fn by_code(&self, code: &str) -> Option<usize> {
        self.store.playlists.iter().position(|p| p.shared.as_ref().is_some_and(|s| s.code == code))
    }

    /// Every frame: what came in, put in; once a second, what changed here sent, and the relay listened to.
    pub(crate) fn shared_tick(&mut self) {
        for (topic, p) in shared::take() {
            if let Some(pi) = self.shared_lists().into_iter().find(|&i| {
                self.store.playlists[i].shared.as_ref().is_some_and(|s| crate::relay::topic(shared::key_of(&s.code)) == topic)
            }) {
                self.shared_in(pi, p);
            }
        }
        let found = std::mem::take(&mut *lock(&FOUND));
        for (code, key, f) in found {
            self.shared_found(&code, &key, f);
        }
        let pasted = std::mem::take(&mut *lock(&PASTED));
        for (code, r) in pasted {
            self.shared_pasted(&code, r);
        }
        let now = self.ctx.input(|i| i.time);
        if now - self.shared_looked < 1.0 {
            return;
        }
        self.shared_looked = now;
        let lists = self.shared_lists();
        let keys: Vec<[u64; 2]> =
            lists.iter().filter_map(|&i| self.store.playlists[i].shared.as_ref()).map(|s| shared::key_of(&s.code)).collect();
        shared::keep(&self.ctx, &keys, self.shared_since);
        if lists.is_empty() {
            return;
        }
        let heard = shared::heard_until();
        if heard > self.shared_since {
            self.shared_since = heard;
            self.dirty = true;
        }
        self.shared_sketch();
        for pi in lists {
            self.shared_look(pi);
        }
    }

    /// The song playing, once its waveform is made: its first half minute kept for the shared lists it's in (sent with
    /// your loops; the friend's loops lined up with it).
    fn shared_sketch(&mut self) {
        let (id, Some(env)) = (self.wave.0, self.wave.1.as_ref()) else { return };
        if env.len() < 250 {
            return;
        }
        let sk = shared::sketch(env);
        for pi in self.shared_lists() {
            let keys: Vec<String> = match self.sh(pi) {
                Some(sh) => sh.songs.iter().filter(|(_, s)| s.here == id && s.sketch != sk).map(|(k, _)| k.clone()).collect(),
                None => continue,
            };
            for k in keys {
                if let Some(s) = self.sh(pi).and_then(|sh| sh.songs.get_mut(&k)) {
                    s.sketch = sk.clone();
                }
                self.shared_put_theirs(pi, &k);
                self.store_dirty = true;
            }
        }
    }

    /// Your own loops and bookmarks on the song `here` in the list, as they go across.
    fn my_notes(&self, pi: usize, here: i64, sketch: &str) -> Notes {
        let plays = self.store.playlists[pi].items.iter().find(|v| v.id == here).map(plays_of).unwrap_or_default();
        Notes {
            loops: self
                .store
                .sections
                .get(&here)
                .map(|v| v.iter().filter(|l| l.from.is_empty()).cloned().collect())
                .unwrap_or_default(),
            marks: self
                .store
                .marks
                .get(&here)
                .map(|v| v.iter().filter(|m| m.from.is_empty()).cloned().collect())
                .unwrap_or_default(),
            at: 0,
            plays,
            sketch: sketch.to_string(),
        }
    }

    /// What changed in shared list `pi` since it was last looked at, sent: songs put in or taken out here, your loops
    /// and bookmarks on its songs; and, the first time this run and every 6 hours, what this side has (`Wire::Hello`).
    fn shared_look(&mut self, pi: usize) {
        let by = self.shared_name.trim().to_string();
        let now = crate::unix_now() as i64;
        let items = self.store.playlists[pi].items.clone();
        let Some(sh) = self.sh(pi) else { return };
        let mut wires = Vec::new();
        let mut changed = false;
        let known: HashSet<i64> = sh.songs.values().map(|s| s.here).filter(|h| *h != 0).collect();
        let mut seen = HashSet::new();
        for v in &items {
            if known.contains(&v.id) || !seen.insert(v.id) {
                continue;
            }
            // put in here
            let key = song_key(v);
            let f = facts_of(v, &by, &sh.me);
            sh.gone.remove(&key);
            match sh.songs.get_mut(&key) {
                Some(s) => {
                    s.here = v.id;
                    s.lost = false;
                    s.facts.take(&f);
                }
                None => {
                    sh.songs.insert(key.clone(), SharedSong { facts: f, here: v.id, ..Default::default() });
                }
            }
            wires.push(Wire::Song { key: key.clone(), facts: sh.songs[&key].facts.clone() });
            changed = true;
        }
        // taken out here (a song the friend put in, in a list only they take songs out of: put back)
        let ids: HashSet<i64> = items.iter().map(|v| v.id).collect();
        let out: Vec<String> =
            sh.songs.iter().filter(|(_, s)| s.here != 0 && !ids.contains(&s.here)).map(|(k, _)| k.clone()).collect();
        let theirs_only = sh.locked && !sh.owner;
        let mut back = Vec::new();
        for k in out {
            if theirs_only && sh.songs[&k].facts.from != sh.me {
                back.push(k);
                continue;
            }
            sh.songs.remove(&k);
            sh.gone.insert(k.clone(), now);
            wires.push(Wire::Gone { key: k, at: now });
            changed = true;
        }
        // (a song taken out long ago is forgotten)
        sh.gone.retain(|_, at| now - *at < 90 * 86400);
        // your loops and bookmarks, sent when they change
        let placed: Vec<(String, i64, String)> =
            sh.songs.iter().filter(|(_, s)| s.here != 0).map(|(k, s)| (k.clone(), s.here, s.sketch.clone())).collect();
        if !back.is_empty() {
            let tidal = self.api.has_token() && !self.offline;
            for k in &back {
                let Some(f) = self.sh(pi).and_then(|sh| sh.songs.get(k)).map(|s| s.facts.clone()) else { continue };
                if let Some(v) = item_of(&f, tidal) {
                    self.register(&v);
                    if let Some(s) = self.sh(pi).and_then(|sh| sh.songs.get_mut(k)) {
                        s.here = v.id;
                    }
                    self.store.playlists[pi].items.push(v);
                }
            }
            self.set_note("YOU CAN ONLY REMOVE SONGS YOU ADDED");
            changed = true;
        }
        for (k, here, sketch) in placed {
            let notes = self.my_notes(pi, here, &sketch);
            let h = hash_of(&[&serde_json::to_string(&notes).unwrap_or_default()]);
            let Some(s) = self.sh(pi).and_then(|sh| sh.songs.get_mut(&k)) else { continue };
            if h == s.mine_hash {
                continue;
            }
            let first = s.mine_hash == 0;
            s.mine_hash = h;
            changed = true;
            // (nothing on it yet: nothing to say)
            if first && notes.loops.is_empty() && notes.marks.is_empty() && notes.sketch.is_empty() {
                continue;
            }
            s.mine_at = now_ms();
            wires.push(Wire::Notes { key: k, notes: Notes { at: s.mine_at, ..notes } });
        }
        // songs not found here yet: looked for (again, once yt-dlp is here)
        let waiting: Vec<String> = match self.sh(pi) {
            Some(sh) => sh.songs.iter().filter(|(_, s)| s.here == 0 && !s.looked).map(|(k, _)| k.clone()).collect(),
            None => return,
        };
        for k in waiting {
            self.shared_place(pi, &k);
        }
        let Some(sh) = self.sh(pi) else { return };
        let code = sh.code.clone();
        let said = self.shared_hellos.get(&code).copied();
        let sh = self.store.playlists[pi].shared.as_mut().expect("shared");
        if said.is_none() || now - sh.hello_at > 6 * 3600 {
            sh.hello_at = now;
            changed = true;
            wires.push(hello_of(&self.store.playlists[pi]));
            self.shared_hellos.insert(code.clone(), self.shared_looked);
        }
        if changed {
            self.store_dirty = true;
        }
        self.shared_send(pi, wires);
    }

    fn shared_send(&self, pi: usize, wires: Vec<Wire>) {
        let Some(sh) = self.store.playlists.get(pi).and_then(|p| p.shared.as_ref()) else { return };
        if !wires.is_empty() {
            shared::send(
                shared::key_of(&sh.code),
                Packet { from: sh.me.clone(), name: self.shared_name.trim().to_string(), wires },
            );
        }
    }

    /// A message from someone else in the list, put in.
    fn shared_in(&mut self, pi: usize, p: Packet) {
        let Some(sh) = self.sh(pi) else { return };
        // (this side's own, heard back)
        if p.from == sh.me || sh.was.contains(&p.from) {
            return;
        }
        let who = p.from.clone();
        let name = p.name.trim().to_string();
        let renamed = sh.people.get(&who).is_none_or(|n| !name.is_empty() && *n != name);
        if renamed {
            sh.people.insert(who.clone(), name);
        }
        sh.left.remove(&who);
        // (a list just joined with a NEW CODE, by its sharer's Hello: the list you had from them takes the new code)
        if p.wires.iter().any(|w| matches!(w, Wire::Hello { owner: true, .. })) && self.shared_adopt(pi, &who) {
            return;
        }
        let mut reply = Vec::new();
        for w in p.wires {
            match w {
                Wire::Song { key, facts } => self.shared_song_in(pi, &key, facts),
                Wire::Gone { key, at } => self.shared_gone_in(pi, &key, at, Some(&who)),
                Wire::Notes { key, notes } => {
                    let Some(s) = self.sh(pi).and_then(|sh| sh.songs.get_mut(&key)) else { continue };
                    if s.notes.get(&who).is_none_or(|n| notes.at > n.at) {
                        s.notes.insert(who.clone(), notes);
                        self.shared_put_theirs(pi, &key);
                    }
                }
                Wire::Moved { was } => {
                    if let Some(sh) = self.sh(pi) {
                        sh.people.remove(&was);
                        for s in sh.songs.values_mut() {
                            s.notes.remove(&was);
                            s.shifts.remove(&was);
                            if s.facts.from == was {
                                s.facts.from = who.clone();
                            }
                        }
                    }
                }
                Wire::Hello { name, songs, gone, heard, owner, locked, .. } => {
                    // (joined with a code: the list takes its name from the one who shared it, and their rule on
                    // taking songs out)
                    if let Some(pl) = self.store.playlists.get_mut(pi) {
                        if let Some(sh) = pl.shared.as_mut().filter(|s| !s.owner && owner) {
                            sh.locked = locked;
                        }
                        if let Some(sh) = pl.shared.as_mut().filter(|s| !s.named && !name.trim().is_empty()) {
                            sh.named = true;
                            pl.name = name.trim().to_string();
                        }
                    }
                    for (k, at) in gone {
                        self.shared_gone_in(pi, &k, at, None);
                    }
                    let me = self.sh(pi).map(|s| s.me.clone()).unwrap_or_default();
                    let had: HashMap<String, i64> = heard.into_iter().filter(|h| h.0 == me).map(|h| (h.1, h.2)).collect();
                    reply.extend(self.shared_answer(pi, &songs, &had));
                }
            }
        }
        if renamed {
            let keys: Vec<String> = self.sh(pi).map(|sh| sh.songs.keys().cloned().collect()).unwrap_or_default();
            for k in keys {
                self.shared_put_theirs(pi, &k);
            }
        }
        self.store_dirty = true;
        self.shared_send(pi, reply);
    }

    /// What someone's `Wire::Hello` shows they're missing: songs, songs taken out, your newer loops (`had`: when the
    /// ones they have from you last changed, by song); and this side's own Hello back (not more than once a minute, so
    /// no two answer each other for ever).
    fn shared_answer(&mut self, pi: usize, songs: &[String], had: &HashMap<String, i64>) -> Vec<Wire> {
        let mut out = Vec::new();
        let has: HashSet<&String> = songs.iter().collect();
        let pl = &self.store.playlists[pi];
        let Some(sh) = pl.shared.as_ref() else { return out };
        for (k, s) in &sh.songs {
            if !has.contains(k) {
                out.push(Wire::Song { key: k.clone(), facts: s.facts.clone() });
            }
            if s.here != 0 && s.mine_at > had.get(k).copied().unwrap_or(0) {
                out.push(Wire::Notes { key: k.clone(), notes: Notes { at: s.mine_at, ..self.my_notes(pi, s.here, &s.sketch) } });
            }
        }
        for (k, at) in &sh.gone {
            if has.contains(k) {
                out.push(Wire::Gone { key: k.clone(), at: *at });
            }
        }
        let code = sh.code.clone();
        if self.shared_hellos.get(&code).is_none_or(|t| self.shared_looked - t > 60.0) {
            out.push(hello_of(pl));
            self.shared_hellos.insert(code, self.shared_looked);
        }
        out
    }

    /// A song from the friend (new, or what's known about it now).
    fn shared_song_in(&mut self, pi: usize, key: &str, facts: Facts) {
        let Some(sh) = self.sh(pi) else { return };
        // (taken out here after it was put in there)
        if sh.gone.get(key).is_some_and(|at| *at >= facts.added) {
            return;
        }
        sh.gone.remove(key);
        match sh.songs.get_mut(key) {
            Some(s) => {
                if !s.facts.take(&facts) {
                    return;
                }
            }
            None => {
                sh.songs.insert(key.to_string(), SharedSong { facts, ..Default::default() });
            }
        }
        self.shared_place(pi, key);
    }

    /// A song someone took out (`by`, when they say so themselves), gone here too: unless it was put back in since,
    /// or it's a list shared from here that only you take songs out of and they didn't put it in (it goes back).
    fn shared_gone_in(&mut self, pi: usize, key: &str, at: i64, by: Option<&str>) {
        let Some(sh) = self.sh(pi) else { return };
        let e = sh.gone.entry(key.to_string()).or_insert(at);
        *e = (*e).max(at);
        let locked = sh.owner && sh.locked;
        let Some(s) = sh.songs.get_mut(key) else { return };
        if s.facts.added > at {
            sh.gone.remove(key);
            return;
        }
        if locked && by.is_some_and(|b| s.facts.from != b) {
            s.facts.added = crate::unix_now() as i64;
            let facts = s.facts.clone();
            sh.gone.remove(key);
            self.store_dirty = true;
            self.shared_send(pi, vec![Wire::Song { key: key.to_string(), facts }]);
            return;
        }
        let here = s.here;
        sh.songs.remove(key);
        let others = sh.songs.values().any(|s| s.here == here);
        if here != 0 && !others {
            self.store.playlists[pi].items.retain(|v| v.id != here);
            self.drop_theirs(here);
        }
        self.store_dirty = true;
    }

    /// Song `key` in list `pi`, put in the list here: from what plays it here now (Tidal logged in, else YouTube), and
    /// looked for once when there's nothing yet, or when the YouTube copy was one found for it rather than the video
    /// the friend picked and Tidal may have it.
    fn shared_place(&mut self, pi: usize, key: &str) {
        let tidal = self.api.has_token() && !self.offline;
        let Some(sh) = self.sh(pi) else { return };
        let code = sh.code.clone();
        let Some(s) = sh.songs.get(key) else { return };
        let (f, here, looked) = (s.facts.clone(), s.here, s.looked);
        let now_kind = self.store.playlists[pi].items.iter().find(|v| v.id == here).map(|v| v.kind.clone());
        if let Some(v) = item_of(&f, tidal) {
            if here == 0 || (v.kind == "tidal" && now_kind.as_deref() != Some("tidal")) {
                self.shared_put(pi, key, v);
            }
        }
        let have = self.sh(pi).and_then(|sh| sh.songs.get(key)).is_some_and(|s| s.here != 0);
        let ytdlp = crate::sources::ytdlp_path().is_some();
        let look = !looked && !self.go_offline && ((tidal && f.tidal == 0 && !key.starts_with("yt:")) || (!have && !tidal && ytdlp));
        if look {
            self.shared_find(code, key.to_string(), f, tidal);
        }
    }

    /// The song in the list here as `v` (in place of the copy it had, else at the end), and the friend's loops on it.
    fn shared_put(&mut self, pi: usize, key: &str, v: Version) {
        self.register(&v);
        let Some(sh) = self.store.playlists[pi].shared.as_mut() else { return };
        let Some(s) = sh.songs.get_mut(key) else { return };
        let old = s.here;
        s.here = v.id;
        s.lost = false;
        if old != v.id {
            // (a new copy: its own start)
            s.sketch.clear();
            s.shifts.clear();
        }
        let items = &mut self.store.playlists[pi].items;
        match items.iter().position(|x| x.id == old).filter(|_| old != 0) {
            Some(i) => items[i] = v.clone(),
            None if !items.iter().any(|x| x.id == v.id) => items.push(v.clone()),
            None => {}
        }
        if old != 0 && old != v.id {
            self.drop_theirs(old);
        }
        self.store.songs.entry(v.id).or_insert_with(|| v.clone());
        self.shared_put_theirs(pi, key);
        self.store_dirty = true;
    }

    /// The song looked for on its own thread: on Tidal (logged in), or YouTube.
    fn shared_find(&mut self, code: String, key: String, f: Facts, tidal: bool) {
        {
            let mut busy = lock(&FINDING);
            if busy.iter().any(|b| b.0 == code && b.1 == key) {
                return;
            }
            busy.push((code.clone(), key.clone()));
        }
        let api = self.api.clone();
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("shared lists: finding".into()).spawn(move || {
            let song = crate::playlist_link::Song {
                title: f.title.clone(),
                artists: vec![f.artist.clone()],
                album: f.album.clone(),
                dur: f.dur,
            };
            let mut out = f.clone();
            let mut found = false;
            if tidal {
                if let Some((t, _)) = crate::playlist_link::find_one(&api, &song) {
                    out.tidal = t.id;
                    out.take(&Facts { album: t.album.clone(), cover: t.cover.clone(), dur: t.duration, ..Default::default() });
                    found = true;
                }
            }
            if !found && out.yt.is_empty() && crate::sources::ytdlp_path().is_some() {
                if let Some(e) = crate::playlist_link::on_youtube(&song) {
                    out.yt = e.src.clone();
                    found = true;
                }
            }
            crate::api::log(&format!("shared lists: {} {}", if found { "found" } else { "didn't find" }, key));
            lock(&FOUND).push((code.clone(), key.clone(), found.then_some(out)));
            lock(&FINDING).retain(|b| !(b.0 == code && b.1 == key));
            ctx.request_repaint();
        });
    }

    /// A song looked for: put in the list here, and the way to play it found sent (the friend may use it too).
    fn shared_found(&mut self, code: &str, key: &str, f: Option<Facts>) {
        let Some(pi) = self.by_code(code) else { return };
        self.store_dirty = true;
        let Some(s) = self.sh(pi).and_then(|sh| sh.songs.get_mut(key)) else { return };
        s.looked = true;
        match f {
            Some(f) => {
                if s.facts.take(&f) {
                    let facts = s.facts.clone();
                    self.shared_send(pi, vec![Wire::Song { key: key.to_string(), facts }]);
                }
                self.shared_place(pi, key);
            }
            None => {
                s.lost = s.here == 0;
            }
        }
    }

    /// Everyone else's loops and bookmarks on song `key`, put on the song here (in place of theirs from before), each
    /// one's in a group named after them, moved by how much later their copy starts.
    fn shared_put_theirs(&mut self, pi: usize, key: &str) {
        let Some(pl) = self.store.playlists.get_mut(pi) else { return };
        let Some(sh) = pl.shared.as_mut() else { return };
        let (people, left) = (sh.people.clone(), sh.left.clone());
        let Some(s) = sh.songs.get_mut(key) else { return };
        if s.here == 0 {
            return;
        }
        let here = s.here;
        let mine = pl.items.iter().find(|v| v.id == here).map(plays_of).unwrap_or_default();
        let mut put: Vec<(String, String, f32, Notes)> = Vec::new();
        for (who, n) in &s.notes {
            // (the same copy on both sides: no shift; another: worked out from the two copies' starts, once each)
            let off = if n.plays == mine || n.plays.is_empty() || s.sketch.is_empty() || n.sketch.is_empty() {
                0.0
            } else {
                let k = hash_of(&[&s.sketch, &n.sketch]);
                match s.shifts.get(who) {
                    Some(&(o, of)) if of == k => o,
                    _ => {
                        let o = shared::line_up(&s.sketch, &n.sketch).unwrap_or(0.0);
                        s.shifts.insert(who.clone(), (o, k));
                        crate::api::log(&format!("shared lists: {} lined up, {:+.2} s", key, o));
                        o
                    }
                }
            };
            let name = people.get(who).or_else(|| left.get(who)).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| "Friend".to_string());
            put.push((who.clone(), format!("{}'s", name), off, n.clone()));
        }
        let theirs: HashSet<String> = put.iter().map(|p| p.0.clone()).collect();
        let loops = self.store.sections.entry(here).or_default();
        loops.retain(|l| !theirs.contains(&l.from));
        for (who, group, off, n) in &put {
            for l in n.loops.iter().filter(|l| l.b - off > 0.0) {
                loops.push(crate::store::Section { a: (l.a - off).max(0.0), b: l.b - off, from: who.clone(), group: group.clone(), ..l.clone() });
            }
        }
        if loops.is_empty() {
            self.store.sections.remove(&here);
        }
        let marks = self.store.marks.entry(here).or_default();
        marks.retain(|m| !theirs.contains(&m.from));
        for (who, _, off, n) in &put {
            for m in n.marks.iter().filter(|m| m.t - off >= 0.0) {
                marks.push(crate::store::Bookmark { t: m.t - off, from: who.clone(), ..m.clone() });
            }
        }
        marks.sort_by(|a, b| a.t.total_cmp(&b.t));
        if marks.is_empty() {
            self.store.marks.remove(&here);
        }
        if put.iter().any(|p| !p.3.loops.is_empty() || !p.3.marks.is_empty()) {
            if let Some(v) = self.store.playlists[pi].items.iter().find(|v| v.id == here).cloned() {
                self.store.songs.entry(here).or_insert(v);
            }
        }
        self.store_dirty = true;
    }

    /// Everyone else's loops and bookmarks taken off song `here` (yours stay).
    fn drop_theirs(&mut self, here: i64) {
        if let Some(l) = self.store.sections.get_mut(&here) {
            l.retain(|l| l.from.is_empty());
        }
        if let Some(m) = self.store.marks.get_mut(&here) {
            m.retain(|m| m.from.is_empty());
        }
    }

    // ------------------------------------------------------------------------------------------- what you do
    /// SHARE WITH A FRIEND: the list gets a code (copied, to send your friend).
    pub(crate) fn shared_start(&mut self, pi: usize) {
        let Some(pl) = self.store.playlists.get_mut(pi) else { return };
        if pl.shared.is_none() {
            pl.shared = Some(Shared {
                code: shared::tidy(&shared::new_code()).unwrap_or_default(),
                me: format!("{:016x}", shared::random()),
                named: true,
                owner: true,
                locked: true,
                ..Default::default()
            });
            self.store_dirty = true;
        }
        self.pl_open = Some(pi);
        self.shared_copy(pi);
    }

    pub(crate) fn shared_copy(&mut self, pi: usize) {
        let Some(code) = self.store.playlists.get(pi).and_then(|p| p.shared.as_ref()).map(|s| shared::pretty(&s.code)) else {
            return;
        };
        self.ctx.output_mut(|o| o.copied_text = code.clone());
        self.set_note(&format!("CODE COPIED: {}. SEND IT TO YOUR FRIEND", code));
    }

    /// JOIN: a friend's code typed in: their list here (its songs and name come over in a moment).
    pub(crate) fn shared_join(&mut self, code: &str) {
        let Some(code) = shared::tidy(code) else {
            self.set_err("THAT'S NOT A SHARE CODE. IT'S 16 LETTERS AND NUMBERS".to_string());
            return;
        };
        if let Some(pi) = self.by_code(&code) {
            self.pl_open = Some(pi);
            return;
        }
        self.store.playlists.push(crate::store::Playlist {
            name: "Shared Playlist".to_string(),
            shared: Some(Shared { code, me: format!("{:016x}", shared::random()), ..Default::default() }),
            ..Default::default()
        });
        self.pl_open = Some(self.store.playlists.len() - 1);
        self.shared_join.clear();
        self.store_dirty = true;
        self.set_note("JOINED. THE SONGS COME IN WHEN YOUR FRIEND'S BACKLINE IS OPEN");
    }

    /// NEW CODE (a list shared from here): the list goes on under a new code (copied), the old one no longer heard.
    /// Whoever you send it to types it under JOIN, and the list they had takes it (`shared_adopt`); the others stop
    /// getting changes.
    pub(crate) fn shared_new_code(&mut self, pi: usize) {
        let Some(sh) = self.sh(pi).filter(|s| s.owner) else { return };
        let old = std::mem::replace(&mut sh.code, shared::tidy(&shared::new_code()).unwrap_or_default());
        let people = std::mem::take(&mut sh.people);
        sh.left.extend(people);
        sh.hello_at = 0;
        self.shared_hellos.remove(&old);
        self.store_dirty = true;
        let code = self.sh(pi).map(|s| shared::pretty(&s.code)).unwrap_or_default();
        self.ctx.output_mut(|o| o.copied_text = code.clone());
        self.set_note(&format!("NEW CODE COPIED: {}. SEND IT TO THE PEOPLE YOU WANT TO KEEP", code));
    }

    /// List `pi`, just joined with a code, hearing from `who` who shared it: when you already have a list from them
    /// (they made a NEW CODE for it), that one takes the new code and what came into `pi` so far, and `pi` goes. True
    /// when it did.
    fn shared_adopt(&mut self, pi: usize, who: &str) -> bool {
        let Some(pl) = self.store.playlists.get(pi) else { return false };
        let Some(sh) = pl.shared.as_ref() else { return false };
        if sh.owner || sh.named {
            return false;
        }
        let (code, was, songs, items) = (sh.code.clone(), sh.me.clone(), sh.songs.clone(), pl.items.clone());
        let Some(pj) = (0..self.store.playlists.len()).find(|&j| {
            j != pi
                && self.store.playlists[j].shared.as_ref().is_some_and(|s| !s.owner && (s.people.contains_key(who) || s.left.contains_key(who)))
        }) else {
            return false;
        };
        let pl = &mut self.store.playlists[pj];
        if let Some(s) = pl.shared.as_mut() {
            let old = std::mem::replace(&mut s.code, code);
            s.hello_at = 0;
            s.was.push(was.clone());
            s.people.remove(&was);
            self.shared_hellos.remove(&old);
            // (songs that came in, or you added, while it was a list of its own)
            for (k, mut song) in songs {
                if song.facts.from == was {
                    song.facts.from = s.me.clone();
                }
                if s.songs.contains_key(&k) {
                    continue;
                }
                if let Some(v) = items.iter().find(|v| v.id == song.here && song.here != 0) {
                    if !pl.items.iter().any(|x| x.id == v.id) {
                        pl.items.push(v.clone());
                    }
                }
                s.songs.insert(k, song);
            }
        }
        let name = self.store.playlists[pj].name.clone();
        self.store.playlists.remove(pi);
        let pj = if pj > pi { pj - 1 } else { pj };
        self.pl_open = match self.pl_open {
            Some(o) if o == pi => Some(pj),
            Some(o) if o > pi => Some(o - 1),
            o => o,
        };
        self.store_dirty = true;
        self.set_note(&format!("BACK IN {}", name.to_uppercase()));
        // (the others: the number the new list used was this one)
        self.shared_send(pj, vec![Wire::Moved { was }]);
        true
    }

    /// ONLY I REMOVE SONGS (a list shared from here), on or off: the friend's Backline is told at once.
    pub(crate) fn shared_lock(&mut self, pi: usize) {
        let Some(sh) = self.sh(pi).filter(|s| s.owner) else { return };
        sh.locked = !sh.locked;
        let code = sh.code.clone();
        self.shared_hellos.remove(&code);
        self.store_dirty = true;
    }

    /// Whether song `id` in shared list `pi` may be taken out here: always, but in a friend's list that only they take
    /// songs out of, only the ones you put in.
    pub(crate) fn shared_can_remove(&self, pi: usize, id: i64) -> bool {
        let Some(sh) = self.store.playlists.get(pi).and_then(|p| p.shared.as_ref()) else { return true };
        !sh.locked || sh.owner || self.shared_song(pi, id).is_none_or(|s| s.facts.from == sh.me)
    }

    /// STOP SHARING: the list stays here as it is, no longer kept the same as the friend's.
    pub(crate) fn shared_stop(&mut self, pi: usize) {
        if let Some(pl) = self.store.playlists.get_mut(pi) {
            pl.shared = None;
            self.store_dirty = true;
            self.set_note("STOPPED SHARING. THE SONGS STAY HERE");
        }
    }

    /// A song link pasted into a shared list (Spotify, YouTube or Tidal): read on its own thread, then put in.
    pub(crate) fn shared_add(&mut self, pi: usize, link: &str) {
        let link = crate::links::untrack(link.trim());
        let Some(code) = self.store.playlists.get(pi).and_then(|p| p.shared.as_ref()).map(|s| s.code.clone()) else { return };
        let Some((key, kind)) = link_kind(&link) else {
            self.set_err("PASTE A SONG LINK FROM SPOTIFY, YOUTUBE OR TIDAL".to_string());
            return;
        };
        if kind == "tidal" && !self.api.has_token() {
            self.set_err("TIDAL LINKS NEED TIDAL. PASTE A SPOTIFY OR YOUTUBE LINK".to_string());
            return;
        }
        self.shared_link.clear();
        self.shared_adding = true;
        let by = self.shared_name.trim().to_string();
        let from = self.store.playlists[pi].shared.as_ref().map(|s| s.me.clone()).unwrap_or_default();
        let api = self.api.clone();
        let ctx = self.ctx.clone();
        let _ = std::thread::Builder::new().name("shared lists: reading a link".into()).spawn(move || {
            let added = crate::unix_now() as i64;
            let id = key.split_once(':').map(|k| k.1.to_string()).unwrap_or_default();
            let r: Result<Facts, String> = match kind {
                "spotify" => crate::playlist_link::spotify_track(&id).map(|s| Facts {
                    title: s.title,
                    artist: s.artists.first().cloned().unwrap_or_default(),
                    dur: s.dur,
                    spotify: id.clone(),
                    ..Default::default()
                }),
                "yt" => crate::sources::yt_quick_info(&id).map(|e| Facts {
                    title: e.title,
                    artist: e.artist,
                    dur: e.dur,
                    cover: e.cover,
                    yt: id.clone(),
                    ..Default::default()
                }),
                _ => id
                    .parse::<i64>()
                    .ok()
                    .and_then(|n| api.track(n).ok())
                    .map(|t| Facts {
                        title: t.title,
                        artist: t.artist,
                        album: t.album,
                        dur: t.duration,
                        cover: t.cover,
                        tidal: t.id,
                        ..Default::default()
                    })
                    .ok_or_else(|| "Couldn't find that song on Tidal.".to_string()),
            };
            lock(&PASTED).push((code, r.map(|f| (key, Facts { by, from, added, ..f }))));
            ctx.request_repaint();
        });
    }

    fn shared_pasted(&mut self, code: &str, r: LinkRead) {
        self.shared_adding = false;
        let Some(pi) = self.by_code(code) else { return };
        let (key, facts) = match r {
            Ok(k) => k,
            Err(e) => {
                self.set_err(format!("COULDN'T ADD THAT SONG: {}", e.to_uppercase()));
                return;
            }
        };
        let Some(sh) = self.sh(pi) else { return };
        if sh.songs.get(&key).is_some_and(|s| s.here != 0) {
            self.set_note("THAT SONG IS IN THE LIST ALREADY");
            return;
        }
        sh.gone.remove(&key);
        sh.songs.insert(key.clone(), SharedSong { facts: facts.clone(), ..Default::default() });
        self.shared_send(pi, vec![Wire::Song { key: key.clone(), facts: facts.clone() }]);
        self.shared_place(pi, &key);
        self.set_note(&format!("ADDED: {}", facts.title.to_uppercase()));
        self.store_dirty = true;
    }

    /// The shared song that's track `id` in list `pi`, if it is one.
    pub(crate) fn shared_song(&self, pi: usize, id: i64) -> Option<&SharedSong> {
        self.store.playlists.get(pi)?.shared.as_ref()?.songs.values().find(|s| s.here == id)
    }

    /// Who put song `id` in shared list `pi`, when it wasn't you: the name they go by now, else the one they had.
    pub(crate) fn shared_added_by(&self, pi: usize, id: i64) -> Option<String> {
        let sh = self.store.playlists.get(pi)?.shared.as_ref()?;
        let f = &self.shared_song(pi, id)?.facts;
        if f.from.is_empty() || f.from == sh.me {
            return None;
        }
        let name = sh.people.get(&f.from).or_else(|| sh.left.get(&f.from)).filter(|n| !n.is_empty()).unwrap_or(&f.by);
        Some(if name.is_empty() { "a friend".to_string() } else { name.clone() })
    }

    /// Songs in shared list `pi` not found here (their names).
    pub(crate) fn shared_lost(&self, pi: usize) -> Vec<(String, Facts)> {
        let Some(sh) = self.store.playlists.get(pi).and_then(|p| p.shared.as_ref()) else { return Vec::new() };
        sh.songs.iter().filter(|(_, s)| s.here == 0).map(|(k, s)| (k.clone(), s.facts.clone())).collect()
    }

    /// Being looked for, or read from a pasted link.
    pub(crate) fn shared_busy(&self, code: &str) -> bool {
        self.shared_adding || lock(&FINDING).iter().any(|b| b.0 == code)
    }
}

/// What this side has (`Wire::Hello`).
fn hello_of(pl: &crate::store::Playlist) -> Wire {
    let sh = pl.shared.as_ref().expect("shared");
    Wire::Hello {
        name: if sh.named { pl.name.clone() } else { String::new() },
        songs: sh.songs.keys().cloned().collect(),
        gone: sh.gone.iter().map(|(k, at)| (k.clone(), *at)).collect(),
        theirs: Vec::new(),
        heard: sh.songs.iter().flat_map(|(k, s)| s.notes.iter().map(move |(who, n)| (who.clone(), k.clone(), n.at))).collect(),
        owner: sh.owner,
        locked: sh.owner && sh.locked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_have_one_key_and_links_open_where_they_should() {
        let t = Version { kind: "tidal".into(), id: 77, title: "Stella".into(), artist: "Joe Pass".into(), ..Default::default() };
        let y = Version { kind: "yt".into(), id: 5, src: "dQw4w9WgXcQ".into(), ..Default::default() };
        let f = Version {
            kind: "file".into(),
            id: -3,
            title: "Stella By Starlight!".into(),
            artist: "Joe Pass".into(),
            ..Default::default()
        };
        assert_eq!(song_key(&t), "tidal:77");
        assert_eq!(song_key(&y), "yt:dQw4w9WgXcQ");
        assert_eq!(song_key(&f), "song:joepass - stellabystarlight");
        let facts = facts_of(&t, "Dan", "a1");
        assert_eq!(item_of(&facts, true).map(|v| (v.kind, v.id)), Some(("tidal".to_string(), 77)));
        // (no Tidal here, nothing found on YouTube yet: not in the list yet)
        assert!(item_of(&facts, false).is_none());
        let with_yt = Facts { yt: "dQw4w9WgXcQ".into(), ..facts.clone() };
        let v = item_of(&with_yt, false).unwrap();
        assert_eq!((v.kind.as_str(), v.src.as_str()), ("yt", "dQw4w9WgXcQ"));
        assert!(open_link(&facts, "spotify").starts_with("https://open.spotify.com/search/Joe%20Pass%20Stella"));
        assert_eq!(open_link(&facts, "tidal"), "https://tidal.com/browse/track/77");
        assert_eq!(open_link(&with_yt, "youtube"), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(
            link_kind("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC").map(|k| k.0),
            Some("spotify:4uLU6hMCjMI75M1A2tKUQC".into())
        );
        assert_eq!(link_kind("https://tidal.com/browse/track/12345?u").map(|k| k.0), Some("tidal:12345".into()));
        assert_eq!(link_kind("https://youtu.be/dQw4w9WgXcQ").map(|k| k.0), Some("yt:dQw4w9WgXcQ".into()));
        assert_eq!(link_kind("hello"), None);
    }
}
