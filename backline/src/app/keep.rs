//! Copies kept on this computer: songs kept for practice, clips saved as soon as they're added, the copies
//! no longer needed, and what comes in from the linked computer over Sync.

use super::*;

/// The songs waiting to be kept (one download at a time, in the background), the ones already lined up since
/// Backline started (so a song that failed is not tried over and over), and whether the downloader is running.
pub(crate) type KeepLine = (std::collections::VecDeque<(i64, Option<Src>)>, HashSet<i64>, bool);

pub(crate) static KEEP: std::sync::LazyLock<std::sync::Mutex<KeepLine>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new((std::collections::VecDeque::new(), HashSet::new(), false)));

/// keeping songs is on (off stops the downloader after the song it is on)
pub(crate) static KEEP_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Your clips (MY CLIPS, MY REELS, MY TIKTOKS, MY FACEBOOK VIDEOS, MY SOUNDCLOUD) waiting to be saved on this computer - whatever SAVING
/// is set to, as a post can be taken down and its sound with it - one download at a time in the background; the ones
/// lined up since Backline started (one that failed waits for the next start), and whether the saver is running.
pub(crate) static CLIP_LINE: std::sync::LazyLock<std::sync::Mutex<KeepLine>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new((std::collections::VecDeque::new(), HashSet::new(), false)));

/// Clips to save (`CLIP_LINE`), the saver started if it isn't running (after `wait`: at the start, once Backline is
/// up). How many were lined up.
pub(crate) fn clip_line(api: &crate::api::Api, ctx: &egui::Context, todo: Vec<(i64, Option<Src>)>, wait: Duration) -> usize {
    let Ok(mut k) = CLIP_LINE.lock() else { return 0 };
    let mut added = 0;
    for (id, src) in todo {
        if k.1.insert(id) {
            k.0.push_back((id, src));
            added += 1;
        }
    }
    if added > 0 && !k.2 {
        k.2 = true;
        let (api, ctx) = (api.clone(), ctx.clone());
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            loop {
                let next = CLIP_LINE.lock().ok().and_then(|mut k| {
                    let n = k.0.pop_front();
                    if n.is_none() {
                        k.2 = false;
                    }
                    n
                });
                let Some((id, src)) = next else { break };
                if !cache::has(id) {
                    match crate::fetch_audio(&api, id, false, true, src) {
                        // (its saved mark, in the lists)
                        Ok(_) => ctx.request_repaint(),
                        Err(e) => crate::api::log(&format!("clips: {} not saved: {}", id, e)),
                    }
                }
            }
        });
    }
    added
}

/// Add songs to the line to keep, and start the downloader if it is not running. How many were added.
pub(crate) fn keep_queue(api: &crate::api::Api, todo: Vec<(i64, Option<Src>)>) -> usize {
    use std::sync::atomic::Ordering;
    let Ok(mut k) = KEEP.lock() else { return 0 };
    let mut added = 0;
    for (id, src) in todo {
        if k.1.insert(id) {
            k.0.push_back((id, src));
            added += 1;
        }
    }
    if added > 0 && !k.2 {
        k.2 = true;
        let api = api.clone();
        std::thread::spawn(move || loop {
            let next = KEEP.lock().ok().and_then(|mut k| {
                let n = if KEEP_ON.load(Ordering::Relaxed) { k.0.pop_front() } else { None };
                if n.is_none() {
                    // stopped or done: the rest may be lined up again later
                    for (id, _) in std::mem::take(&mut k.0) {
                        k.1.remove(&id);
                    }
                    k.2 = false;
                }
                n
            });
            let Some((id, src)) = next else { break };
            if !cache::has(id) {
                if let Err(e) = crate::fetch_audio(&api, id, false, true, src) {
                    crate::api::log(&format!("keep {}: {}", id, e));
                }
            }
        });
    }
    added
}

impl App {
    // ------------------------------------------------------------ sources
    /// Every song you still have somewhere: your clips, liked songs, saved playlists, your playlists, tunes, the queue
    /// and the song left playing.
    /// One of your clips (MY CLIPS, MY REELS, MY TIKTOKS, MY FACEBOOK VIDEOS, MY SOUNDCLOUD): always kept on this
    /// computer.
    pub(crate) fn is_clip(&self, id: i64) -> bool {
        self.store.yt.iter().chain(self.store.sc.iter()).any(|e| e.id == id)
    }

    /// Every clip of yours saved on this computer, whatever SAVING is set to: the ones that aren't yet, downloaded in
    /// the background one at a time (after `wait`). On adding one, and at the start. Linked to another computer
    /// (SYNC), only the ones brought in here (`here`), as the keep sweep: linking never makes a computer download the
    /// other's songs (the owner's rule) - those are kept when played.
    pub(crate) fn save_clips(&self, wait: Duration) {
        if sources::ytdlp_path().is_none() {
            return;
        }
        let linked = crate::sync::linked();
        let todo: Vec<(i64, Option<Src>)> = self
            .store
            .yt
            .iter()
            .chain(self.store.sc.iter())
            .filter(|e| !cache::has(e.id) && (!linked || self.here.contains(&e.id)))
            .map(|e| (e.id, self.src_of(e.id)))
            .filter(|(_, s)| matches!(s, Some(Src::Yt(_))))
            .collect();
        let n = clip_line(&self.api, &self.ctx, todo, wait);
        if n > 0 {
            crate::api::log(&format!("clips: {} to save on this computer", n));
        }
    }

    pub(crate) fn songs_in_use(&self) -> HashSet<i64> {
        let mut u: HashSet<i64> = HashSet::new();
        u.extend(self.store.yt.iter().chain(self.store.sc.iter()).chain(self.store.hearts.iter()).map(|e| e.id));
        for l in &self.store.lists {
            u.extend(l.shown().iter().map(|e| e.id));
        }
        for p in &self.store.playlists {
            u.extend(p.items.iter().map(|v| v.id));
        }
        for t in &self.store.tunes {
            u.extend(t.versions.iter().map(|v| v.id));
        }
        if let Some(l) = &self.store.last {
            u.insert(l.version.id);
        }
        u.extend(self.queue.iter().map(|t| t.id));
        if let Some(t) = self.cur_track() {
            u.insert(t.id);
        }
        // (the copies songs gone from Tidal play from)
        u.extend(self.store.my_copies.values().map(|v| v.id));
        u
    }

    /// The saved copies of these YouTube and SoundCloud songs (Tidal's are kept as they play, by their own rule) that
    /// nothing has any more: deleted, so nothing is left behind on the disk. How many.
    pub(crate) fn drop_unused_copies(&mut self, ids: &[i64]) -> usize {
        let candidates: Vec<i64> = ids.iter().copied().filter(|&id| id < 0 && cache::has(id)).collect();
        if candidates.is_empty() {
            return 0;
        }
        let used = self.songs_in_use();
        let mut n = 0;
        for id in candidates.into_iter().filter(|id| !used.contains(id)) {
            cache::remove(id);
            n += 1;
        }
        if n > 0 {
            api::log(&format!("deleted {} saved copies nothing has any more", n));
        }
        n
    }

    /// With keeping songs on: these songs are kept one by one in the background, so they play at once and with no
    /// internet (the ones kept already, or waiting their turn, are skipped). How many were added to the line.
    pub(crate) fn keep_all(&self, ids: Vec<i64>) -> usize {
        if !self.keep_cache || self.go_offline {
            return 0;
        }
        let todo: Vec<(i64, Option<Src>)> = ids
            .into_iter()
            .filter(|id| !cache::has(*id) && !matches!(self.srcmap.get(id), Some(Src::File(_))))
            .map(|id| (id, self.srcmap.get(&id).cloned()))
            .collect();
        keep_queue(&self.api, todo)
    }

    /// With keeping songs on: every YouTube and SoundCloud song you have (brought in, in a playlist, liked) kept on
    /// this computer, in the background, so it plays at once and offline. Tidal songs are kept as they play.
    pub(crate) fn keep_everything(&mut self) -> usize {
        if !self.keep_cache {
            return 0;
        }
        for e in self.store.yt.clone().iter().chain(self.store.sc.clone().iter()).chain(self.store.hearts.clone().iter()) {
            self.register(&e.to_version());
        }
        let mut ids: Vec<i64> = Vec::new();
        ids.extend(self.store.hearts.iter().map(|e| e.id));
        ids.extend(self.store.yt.iter().map(|e| e.id));
        ids.extend(self.store.sc.iter().map(|e| e.id));
        for pl in &self.store.playlists {
            ids.extend(pl.items.iter().filter(|v| v.kind == "yt").map(|v| v.id));
        }
        let mut seen = HashSet::new();
        ids.retain(|id| matches!(self.srcmap.get(id), Some(Src::Yt(_))) && seen.insert(*id));
        // linked to another computer: only songs brought in here are kept on their own (ones that came in the sync
        // download when they're played)
        if crate::sync::linked() {
            ids.retain(|id| self.here.contains(id));
        }
        self.keep_all(ids)
    }

    /// SYNC: files that came from your other computer, read again (the plan's log at once: a tick before the next
    /// look would start from nothing and write that over it).
    pub(crate) fn sync_files(&mut self, names: Vec<String>) {
        for n in names {
            match n.as_str() {
                "plan.json" | "plan_log.json" | "plan_moves.json" | "plan_keepers.json" => self.plan.reread(),
                "atonal_lines.json" => self.at.seen = None,
                "reading_book.txt" if self.rd_book_loaded => self.rd_reload(),
                "pattern_book.txt" => crate::lines::reload_book(),
                "chord_book.txt" => self.cb_tried = false,
                "chord_book_stars.json" => self.cb_stars = None,
                _ => {}
            }
        }
    }

    /// SYNC: library parts that came from your other computer, put in place of these ones and saved at once (the
    /// sync reads library.json again only then). Lists may have changed under what's open.
    pub(crate) fn sync_library(&mut self, parts: Vec<(String, serde_json::Value)>) {
        let fresh = match serde_json::to_value(&self.store) {
            Ok(serde_json::Value::Object(mut m)) => {
                for (k, v) in parts {
                    m.insert(k, v);
                }
                serde_json::from_value::<store::Store>(serde_json::Value::Object(m))
                    .map_err(|e| api::log(&format!("sync: the library parts didn't fit: {}", e)))
                    .ok()
            }
            _ => None,
        };
        let ok = fresh.is_some();
        if let Some(s) = fresh {
            self.store = s;
            if self.pl_open.is_some_and(|i| i >= self.store.playlists.len()) {
                self.pl_open = None;
            }
            if self.tune_open.is_some_and(|i| i >= self.store.tunes.len()) {
                self.tune_open = None;
            }
            if self.entry_edit.is_some_and(|i| i >= self.store.entries.len()) {
                self.entry_edit = None;
            }
            self.register_all();
            self.liked.extend(self.store.hearts.iter().map(|e| e.id));
            crate::meta::load(&self.store.meta);
            // (a song taken out of everything on the other computer leaves no saved copy behind here)
            self.drop_unused_copies(&cache::ids());
            // (the day's notes read again, in case they came over too)
            self.diary_note = Default::default();
            // (the page stays where it is: the other computer practicing sends its time every few seconds, and a
            // page sent back to the top each time can't be scrolled)
            self.store.save();
            self.store_dirty = false;
            self.store_saved = Instant::now();
        }
        crate::sync::library_saved(ok);
    }
}

impl App {
    /// A song played is kept on this computer: SAVING on, or a song you practise, one gone from Tidal that plays from
    /// your copy, or one of your clips (a post can be taken down).
    pub(crate) fn keeps(&self, id: i64) -> bool {
        self.keep_cache || self.practised(id) || self.store.my_copies.contains_key(&id) || self.is_clip(id)
    }

    /// A song with saved loops or bookmarks: it stays on this computer, so practising it never waits on Tidal.
    pub(crate) fn practised(&self, id: i64) -> bool {
        self.store.sections.get(&id).is_some_and(|l| !l.is_empty()) || self.store.marks.get(&id).is_some_and(|l| !l.is_empty())
    }

    /// Keep this song on this computer (in the background), now that it has loops or bookmarks.
    pub(crate) fn keep_for_practice(&mut self, id: i64) {
        if cache::has(id) || matches!(self.srcmap.get(&id), Some(Src::File(_))) || self.is_demo(id) {
            return;
        }
        // (one at a time per song: a bookmark after a bookmark doesn't start a second download)
        if !self.keeping.insert(id) {
            return;
        }
        let lossless = self.prefer_lossless;
        let src = self.srcmap.get(&id).cloned();
        let api = self.api.clone();
        let have = self.playing_bytes(id);
        std::thread::spawn(move || match have {
            Some(b) => {
                cache::put(id, &b);
            }
            None => {
                let _ = fetch_audio(&api, id, lossless, true, src);
            }
        });
    }

    /// The playing song's audio as the player has it, when `id` is that song (so it isn't fetched again).
    pub(crate) fn playing_bytes(&self, id: i64) -> Option<Arc<Vec<u8>>> {
        if self.cur_track().map(|t| t.id) != Some(id) || self.buffering || self.stopped {
            return None;
        }
        self.player.viz.lock().ok()?.song.as_ref().map(|s| s.1.clone())
    }
}
