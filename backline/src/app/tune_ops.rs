//! The tune list behind TUNES and the lead sheets: saved versions of songs, finding a song's tune,
//! its chart, playing a saved version, taking in a shared list.

use super::*;
use crate::store::{Tune, Version};

/// Tune name from a track title: "Cherokee (Remastered 2005)" -> "Cherokee".
pub(crate) fn tune_name_from(title: &str) -> String {
    let mut s = title.to_string();
    for sep in [" (", " [", " - ", " – "] {
        if let Some(i) = s.find(sep) {
            s.truncate(i);
        }
    }
    let s = s.trim().to_string();
    if s.is_empty() {
        title.trim().to_string()
    } else {
        s
    }
}

/// A tempo written in a tune's notes: a number with "bpm" next to it, else the first plain number that could be
/// a tempo (40 to 400), as in "the song is at 300".
pub(crate) fn tempo_in_notes(notes: &str) -> Option<u32> {
    let low = notes.to_lowercase();
    let mut nums: Vec<(usize, usize, u32)> = Vec::new();
    let b = low.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            // part of a bigger token (1:23, 4/4, 3.5) is not a tempo
            let joined = |c: Option<&u8>| c.is_some_and(|c| matches!(c, b':' | b'/' | b'.' | b','));
            if !joined(s.checked_sub(1).and_then(|k| b.get(k)))
                && !(joined(b.get(i)) && b.get(i + 1).is_some_and(|c| c.is_ascii_digit()))
            {
                if let Ok(v) = low[s..i].parse::<u32>() {
                    nums.push((s, i, v));
                }
            }
        } else {
            i += 1;
        }
    }
    let ok = |v: u32| (40..=400).contains(&v);
    nums.iter()
        .find(|(s, e, v)| ok(*v) && (low[*e..].trim_start().starts_with("bpm") || low[..*s].trim_end().ends_with("bpm")))
        .or_else(|| nums.iter().find(|(_, _, v)| ok(*v)))
        .map(|n| n.2)
}

#[cfg(test)]
mod tempo_tests {
    use super::tempo_in_notes;

    #[test]
    fn tempos_from_notes() {
        assert_eq!(tempo_in_notes("the song is at 300 lol"), Some(300));
        assert_eq!(tempo_in_notes("bridge at 1:23, take it 240 bpm"), Some(240));
        assert_eq!(tempo_in_notes("32 bars, AABA, 4/4"), None);
        assert_eq!(tempo_in_notes("bpm: 180"), Some(180));
        assert_eq!(tempo_in_notes(""), None);
    }
}

impl App {
    // ------------------------------------------------------------ start-up
    pub(crate) fn init_store(&mut self) {
        // files deleted or moved since last time are gone from the lists (a drive not plugged in keeps its files:
        // only a file whose folder is there but the file is not)
        let gone: Vec<i64> = self
            .store
            .files
            .iter()
            .filter(|e| {
                let p = std::path::Path::new(&e.src);
                !p.exists() && p.parent().is_some_and(|d| d.exists())
            })
            .map(|e| e.id)
            .collect();
        for id in gone {
            self.file_gone(id);
        }
        let n = self.store.takes.len();
        self.store.takes.retain(|t| std::path::Path::new(&t.path).exists());
        if self.store.takes.len() != n {
            self.store_dirty = true;
        }
        self.register_all();
        if !self.store.folders.is_empty() {
            self.rescan();
        }
    }

    /// Every song the lists know, known to the player (where each one plays from).
    pub(crate) fn register_all(&mut self) {
        // (songs gone from Tidal that play from a copy of yours: not greyed)
        crate::tracks::set_linked(self.store.my_copies.keys());
        let mut vs: Vec<Version> = Vec::new();
        vs.extend(self.store.files.iter().map(|e| e.to_version()));
        vs.extend(self.store.yt.iter().map(|e| e.to_version()));
        vs.extend(self.store.sc.iter().map(|e| e.to_version()));
        // (hearted ones not on Tidal: MY TRACKS lists them among the Tidal ones, its SOURCE column says which)
        vs.extend(self.store.hearts.iter().map(|e| e.to_version()));
        for t in &self.store.tunes {
            vs.extend(t.versions.iter().cloned());
        }
        if let Some(l) = &self.store.last {
            vs.push(l.version.clone());
        }
        // (what you played lately too: the RECENT tab plays them)
        vs.extend(self.store.recent.iter().map(|r| r.0.clone()));
        for v in &vs {
            self.register(v);
        }
    }

    /// Remember where a non-Tidal recording comes from, so it can be played from any list.
    pub(crate) fn register(&mut self, v: &Version) {
        match v.kind.as_str() {
            "file" => {
                // (a song of the other computer's, copied here: played from the copy)
                let p = match crate::peer_files::copy_of(&self.store.copied, v) {
                    Some(here) if !std::path::Path::new(&v.src).exists() => PathBuf::from(here),
                    _ => PathBuf::from(&v.src),
                };
                self.srcmap.insert(v.id, Src::File(p));
                crate::file_id(v.id, true);
            }
            "yt" => {
                self.srcmap.insert(v.id, Src::Yt(v.src.clone()));
            }
            "dbx" => {
                self.srcmap.insert(v.id, Src::Dropbox(v.src.clone()));
            }
            _ => {}
        }
    }

    pub(crate) fn version_of(&self, t: &Track) -> Version {
        let (kind, src) = match self.srcmap.get(&t.id) {
            Some(Src::File(p)) => ("file", p.to_string_lossy().to_string()),
            Some(Src::Yt(v)) => ("yt", v.clone()),
            Some(Src::Dropbox(k)) => ("dbx", k.clone()),
            None => ("tidal", String::new()),
        };
        Version {
            kind: kind.to_string(),
            id: t.id,
            src,
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            cover: t.cover.clone(),
            dur: t.duration,
            ..Default::default()
        }
    }

    /// A tune's tempo: the one saved with it, else one written in its notes ("300 bpm", "it's at 300").
    pub(crate) fn tune_bpm(&self, i: usize) -> Option<u32> {
        let t = self.store.tunes.get(i)?;
        (t.bpm > 0).then_some(t.bpm).or_else(|| tempo_in_notes(&t.notes))
    }

    pub(crate) fn cur_tune(&self) -> Option<usize> {
        self.cur_track().and_then(|t| self.store.tune_of(t.id))
    }

    pub(crate) fn find_tune(&self, name: &str) -> Option<usize> {
        let w = name.trim().to_lowercase();
        self.store.tunes.iter().position(|t| t.name.trim().to_lowercase() == w)
    }

    /// The tune the lead sheet follows: the one you opened, or the playing track's tune. None = a
    /// track that is in no tune (its chart is looked up on its own).
    pub(crate) fn chart_tune(&self) -> Option<usize> {
        if self.chart_live || self.prac_chart.is_some() {
            return None;
        }
        self.chart_pick.filter(|i| *i < self.store.tunes.len()).or_else(|| self.cur_tune())
    }

    /// Show the lead sheet: its own page in the library, so Back returns to where you were and the queue's window
    /// stays the queue. In focus mode (no library) it takes the queue's window, as a tab beside the queue.
    pub(crate) fn open_chart(&mut self) {
        if self.lib_hidden {
            self.rtab = 1;
            return;
        }
        self.rtab = 0;
        self.side = None;
        if self.sec != Sec::Chart {
            self.apply(Action::Section(Sec::Chart));
        }
    }

    /// The queue's window shows the lead sheet (focus mode only: elsewhere the chart has its page).
    pub(crate) fn chart_in_queue(&self) -> bool {
        crate::practice_tools() && self.lib_hidden && self.rtab == 1
    }

    /// Put the lead sheet on the song playing: its tune when it is in one, else its changes looked up.
    pub(crate) fn chart_follow(&mut self, id: i64) {
        self.prac_chart = None;
        self.chart_sel = None;
        match self.store.tune_of(id) {
            Some(i) => {
                self.chart_pick = Some(i);
                self.chart_live = false;
            }
            None => self.chart_live = true,
        }
    }

    /// Chart text on show right now.
    pub(crate) fn chart_text(&self) -> Option<String> {
        if let Some((_, c)) = &self.prac_chart {
            return Some(c.clone());
        }
        match self.chart_tune() {
            Some(i) => Some(self.store.tunes[i].chart.clone()),
            None => self.live.as_ref().map(|l| l.0.clone()),
        }
        .filter(|t| !t.trim().is_empty())
    }

    pub(crate) fn chart_for(&mut self, text: &str) -> crate::chart::Chart {
        if self.chart_cache.0 != text {
            self.chart_cache = (text.to_string(), crate::chart::parse_friendly(text));
        }
        self.chart_cache.1.clone()
    }

    /// Keep a song's details (for LOOPS and the diary), once.
    pub(crate) fn remember_song(&mut self, t: &Track) {
        if !self.store.songs.contains_key(&t.id) {
            let v = self.version_of(t);
            self.store.songs.insert(t.id, v);
            self.store_dirty = true;
        }
    }

    /// Play a kept song - in the queue where it already is, else straight after the song playing - and go to one of
    /// its loops when asked.
    pub(crate) fn play_saved(&mut self, v: &Version, lp: Option<(f32, f32)>) {
        if let Some((a, b)) = lp {
            self.loops.insert(v.id, (a, b));
            self.loop_next = Some((v.id, (a, b)));
            self.practice = true;
        }
        // already playing: just go to the loop
        if self.cur_track().map(|t| t.id) == Some(v.id) {
            if let Some((a, b)) = lp {
                self.loop_a = Some(a);
                self.loop_b = Some(b);
                self.loop_on = true;
                self.new_current_loop();
                self.sync_loop();
                self.player.send(Cmd::Seek(a));
            }
            return;
        }
        self.register(v);
        let at = match self.queue.iter().position(|t| t.id == v.id) {
            Some(i) => i,
            None => {
                let mut q: Vec<Track> = (*self.queue).clone();
                let at = self.cur.map(|c| c + 1).unwrap_or(0).min(q.len());
                q.insert(at, v.to_track());
                self.queue = Arc::new(q);
                self.orig_queue = None;
                at
            }
        };
        self.play_index(at);
        if let Some((a, _)) = lp {
            if self.buffering {
                self.pending_seek = Some(a);
            } else {
                self.player.send(Cmd::Seek(a));
            }
        }
    }

    /// Only the songs' loops and the playlists ticked in the preview.
    pub(crate) fn share_ticked(&mut self, mut s: crate::store::Share) -> crate::store::Share {
        if let Some((songs, lists)) = self.share_pick.take() {
            s.loops.retain(|id, _| songs.contains(id));
            s.songs.retain(|id, _| songs.contains(id));
            s.playlists.retain(|p| lists.contains(&p.name));
        }
        s
    }

    /// Bring an import in (from its preview) and say what it added and what it found.
    pub(crate) fn take_import(&mut self, s: crate::store::Share) {
        let newer = s.version > crate::store::SHARE_VERSION;
        let t = self.store.take_share(s);
        self.store_dirty = true;
        self.serial += 1;
        let mut note =
            format!("IMPORTED: {} NEW LOOPS, {} NEW PLAYLISTS, {} SONGS ADDED TO PLAYLISTS", t.loops, t.playlists, t.items);
        if t.relinked > 0 {
            note += &format!(". {} FILES MATCHED TO YOURS", t.relinked);
        }
        if t.missing > 0 {
            note += &format!(". {} FILES NOT FOUND. ADD THEM IN MY FILES, THEN IMPORT AGAIN", t.missing);
        }
        if t.tidal > 0 && !self.api.has_token() {
            note += &format!(". {} TIDAL SONGS NEED A TIDAL LOGIN TO PLAY", t.tidal);
        }
        if newer {
            note += ". MADE WITH A NEWER VERSION OF BACKLINE. UPDATE TO IMPORT EVERYTHING";
        }
        self.set_note(&note);
    }

    // -------------------------------------------------------------- tunes
    pub(crate) fn add_version(&mut self, i: usize, v: Version) {
        if i >= self.store.tunes.len() {
            return;
        }
        self.register(&v);
        let t = &mut self.store.tunes[i];
        if t.versions.iter().any(|x| x.id == v.id) {
            let n = t.name.clone();
            self.set_note(&format!("ALREADY IN {}", n.to_uppercase()));
            return;
        }
        let n = t.name.clone();
        t.versions.push(v);
        self.store_dirty = true;
        self.set_note(&format!("ADDED TO {}", n.to_uppercase()));
    }

    /// Who wrote a tune and when, from a lookup: into a field that's empty or still holds what a lookup put
    /// there (what you typed is kept). A tune from before lookups were kept had its guesses from the older,
    /// rougher lookup (a reissue's year, another song's writers), so those are replaced, even by nothing.
    pub(crate) fn fill_details(&mut self, name: &str, w: &sources::Work) {
        let Some(i) = self.find_tune(name) else { return };
        let t = &mut self.store.tunes[i];
        let old = t.looked.len() < 2;
        let guess = |now: &str, k: usize| now.is_empty() || old || t.looked.get(k).is_some_and(|l| l == now);
        let (by, year) = (guess(&t.written_by, 0), guess(&t.year, 1));
        if by && (old || !w.writers.is_empty()) {
            t.written_by = w.writers.clone();
        }
        if year && (old || !w.year.is_empty()) {
            t.year = w.year.clone();
        }
        t.looked = vec![w.writers.clone(), w.year.clone()];
        self.store_dirty = true;
    }

    pub(crate) fn new_tune_named(&mut self, name: &str) -> usize {
        if let Some(i) = self.find_tune(name) {
            return i;
        }
        self.store.tunes.push(Tune { name: name.trim().to_string(), ..Default::default() });
        self.store_dirty = true;
        self.store.tunes.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tune_names() {
        assert_eq!(tune_name_from("Cherokee (Remastered 2005)"), "Cherokee");
        assert_eq!(tune_name_from("Giant Steps - Alternate Take"), "Giant Steps");
        assert_eq!(tune_name_from("So What [Live]"), "So What");
        assert_eq!(tune_name_from("  Autumn Leaves  "), "Autumn Leaves");
        assert_eq!(tune_name_from("(Untitled)"), "(Untitled)", "never empty");
    }
}
