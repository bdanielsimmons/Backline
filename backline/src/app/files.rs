//! Songs that are files on this computer: adding them (drop, pick, scan), their names and tags, covers written in,
//! moving and deleting them.

use super::*;
use crate::store::Ext;

/// Adding files: 0 nothing going on, 1 the file window is open, 2 reading what was picked.
pub(crate) static FILES_STAGE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Find the files below the given paths (folders are searched, and remembered for RESCAN).
/// The songs in these paths (folders searched), the folders, and the playlist files among them: each one's name
/// and its songs' ids (the songs come in with the rest); and the kinds of file given that Backline can't play
/// (`sources::NOT_PLAYED`, by their ending), to say so.
pub(crate) type Scanned = (Vec<Ext>, Vec<String>, Vec<(String, Vec<i64>)>, Vec<String>);

pub(crate) fn scan_paths(paths: Vec<PathBuf>) -> Scanned {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    let mut lists: Vec<(String, Vec<i64>)> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for p in paths {
        if p.is_dir() {
            folders.push(p.to_string_lossy().to_string());
            sources::scan_folder(&p, 0, &mut files);
        } else if sources::is_playlist_file(&p) {
            if let Some((name, songs)) = sources::read_playlist_file(&p) {
                let ids = songs.iter().map(|s| sources::ext_for_file(s).id).collect();
                files.extend(songs);
                lists.push((name, ids));
            }
        } else if sources::is_audio(&p) {
            files.push(p);
        } else if let Some(x) = p.extension().map(|x| x.to_string_lossy().to_lowercase()).filter(|x| sources::NOT_PLAYED.contains(&x.as_str())) {
            if !skipped.contains(&x) {
                skipped.push(x);
            }
        }
    }
    let mut seen: HashSet<PathBuf> = HashSet::new();
    files.retain(|f| seen.insert(f.clone()));
    (files.iter().map(|f| sources::ext_for_file(f)).collect(), folders, lists, skipped)
}

pub(crate) fn wave_path(id: i64) -> PathBuf {
    api::config_dir().join("waves").join(format!("{}.pk", id))
}

/// Put a cover into an audio file's own tags (the front cover; one it had is replaced).
pub(crate) fn write_cover(path: &str, bytes: Vec<u8>) -> Result<(), String> {
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::*;
    let mut tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    if tagged.primary_tag().is_none() {
        let kind = tagged.primary_tag_type();
        tagged.insert_tag(lofty::tag::Tag::new(kind));
    }
    let tag = tagged.primary_tag_mut().ok_or("no tag")?;
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { MimeType::Png } else { MimeType::Jpeg };
    tag.remove_picture_type(PictureType::CoverFront);
    tag.push_picture(Picture::new_unchecked(PictureType::CoverFront, Some(mime), None, bytes));
    tag.save_to_path(path, lofty::config::WriteOptions::default()).map_err(|e| e.to_string())
}

/// Write a title and an artist into an audio file's own tags (ID3, Vorbis comments, MP4 atoms... whatever the file
/// uses; a tag is added when it has none).
pub(crate) fn write_tags(path: &str, title: &str, artist: &str, album: &str) -> Result<String, String> {
    use lofty::prelude::*;
    let mut tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    if tagged.primary_tag().is_none() {
        let kind = tagged.primary_tag_type();
        tagged.insert_tag(lofty::tag::Tag::new(kind));
    }
    let tag = tagged.primary_tag_mut().ok_or("no tag")?;
    tag.set_title(title.to_string());
    tag.set_artist(artist.to_string());
    if album.trim().is_empty() {
        tag.remove_album();
    } else {
        tag.set_album(album.to_string());
    }
    tag.save_to_path(path, lofty::config::WriteOptions::default()).map_err(|e| e.to_string())?;
    Ok(std::path::Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().to_string()))
}

impl App {
    /// A song's new title and artist (files, YouTube, SoundCloud): everywhere Backline keeps it (your lists,
    /// liked songs, playlists, tunes, the queue, where you left off), and in the file's own tags for your files.
    pub(crate) fn save_info(&mut self, id: i64, title: String, artist: String) {
        let mut id = id;
        // (a song of yours - a file, YouTube, SoundCloud - takes its album too; Tidal's keep Tidal's)
        let yours = self.ext_of(id).is_some();
        let (title, artist) = (title.trim().to_string(), artist.trim().to_string());
        if title.is_empty() {
            return;
        }
        // a file: its album too, and a new file name renames it on disk (the file keeps its place in Backline)
        let (album, new_name) = std::mem::take(&mut self.edit_extra);
        let mut file: Option<String> = None;
        if let Some(e) = self.store.files.iter().find(|e| e.id == id).cloned() {
            let old = PathBuf::from(&e.src);
            let want = new_name.trim();
            if !want.is_empty() && Some(want) != old.file_name().and_then(|n| n.to_str()) {
                let mut want = want.to_string();
                if let (false, Some(ext)) = (want.contains('.'), old.extension().and_then(|x| x.to_str())) {
                    want = format!("{}.{}", want, ext);
                }
                let new_path = old.with_file_name(&want);
                match std::fs::rename(&old, &new_path) {
                    Ok(()) => id = self.file_moved(id, &new_path),
                    Err(err) => self.set_err(format!("Couldn't rename the file: {}", err)),
                }
            }
        }
        for list in [&mut self.store.files, &mut self.store.yt, &mut self.store.sc, &mut self.store.hearts] {
            for e in list.iter_mut().filter(|e| e.id == id) {
                e.title = title.clone();
                e.artist = artist.clone();
                e.album = album.clone();
                if e.kind == "file" {
                    file = Some(e.src.clone());
                }
            }
        }
        for e in self.yt_results.iter_mut().chain(self.sc_results.iter_mut()).filter(|e| e.id == id) {
            e.title = title.clone();
            e.artist = artist.clone();
            e.album = album.clone();
        }
        let fix = |v: &mut store::Version| {
            if v.id == id {
                v.title = title.clone();
                v.artist = artist.clone();
                if yours {
                    v.album = album.clone();
                }
            }
        };
        for p in &mut self.store.playlists {
            p.items.iter_mut().for_each(fix);
        }
        for t in &mut self.store.tunes {
            t.versions.iter_mut().for_each(fix);
        }
        if let Some(l) = self.store.last.as_mut() {
            fix(&mut l.version);
        }
        let fix_track = |t: &mut Track| {
            if t.id == id {
                t.title = title.clone();
                t.artist = artist.clone();
                if yours {
                    t.album = album.clone();
                }
            }
        };
        Arc::make_mut(&mut self.queue).iter_mut().for_each(fix_track);
        if let Some(q) = self.orig_queue.as_mut() {
            q.iter_mut().for_each(fix_track);
        }
        self.store_dirty = true;
        self.serial += 1;
        self.set_note(&format!("RENAMED: {} - {}", artist, title));
        // your own file: its tags too, so other players see the new names
        if let Some(path) = file {
            self.bg(move |_| Msg::TagsSaved(write_tags(&path, &title, &artist, &album)));
        }
    }

    /// A file of yours moved or renamed: its id (made from its path) changes, and everything that was kept under
    /// the old one - the file entry, likes, loops, bookmarks, key and tempo, playlists, tunes, the queue - follows.
    pub(crate) fn file_moved(&mut self, old: i64, new_path: &std::path::Path) -> i64 {
        let src = new_path.to_string_lossy().to_string();
        let new = store::hash_id(&format!("file:{}", src));
        if new == old {
            return old;
        }
        self.srcmap.insert(new, Src::File(new_path.to_path_buf()));
        crate::file_id(new, true);
        for list in [&mut self.store.files, &mut self.store.hearts] {
            for e in list.iter_mut().filter(|e| e.id == old) {
                e.id = new;
                e.src = src.clone();
            }
        }
        let fix = |v: &mut store::Version| {
            if v.id == old {
                v.id = new;
                v.src = src.clone();
            }
        };
        for p in &mut self.store.playlists {
            p.items.iter_mut().for_each(fix);
        }
        for t in &mut self.store.tunes {
            t.versions.iter_mut().for_each(fix);
        }
        for (v, _) in &mut self.store.recent {
            fix(v);
        }
        if let Some(l) = self.store.last.as_mut() {
            fix(&mut l.version);
        }
        if let Some(mut v) = self.store.songs.remove(&old) {
            fix(&mut v);
            self.store.songs.insert(new, v);
        }
        if let Some(v) = self.store.sections.remove(&old) {
            self.store.sections.insert(new, v);
        }
        if let Some(v) = self.store.marks.remove(&old) {
            self.store.marks.insert(new, v);
        }
        if let Some(v) = self.store.bpm.remove(&old) {
            self.store.bpm.insert(new, v);
        }
        if let Some(v) = self.store.meta.remove(&old) {
            self.store.meta.insert(new, v);
        }
        if let Some(v) = self.loops.remove(&old) {
            self.loops.insert(new, v);
        }
        let fix_track = |t: &mut Track| {
            if t.id == old {
                t.id = new;
            }
        };
        Arc::make_mut(&mut self.queue).iter_mut().for_each(fix_track);
        if let Some(q) = self.orig_queue.as_mut() {
            q.iter_mut().for_each(fix_track);
        }
        let _ = std::fs::rename(wave_path(old), wave_path(new));
        if let Some(e) = self.edit_info.as_mut().filter(|e| e.0 == old) {
            e.0 = new;
        }
        self.store_dirty = true;
        new
    }

    /// A song off this computer: your own file goes to the Recycle Bin (and out of Backline's lists), a streamed
    /// song's saved copy is deleted (it is downloaded again when played).
    pub(crate) fn delete_song(&mut self, t: &Track) {
        let name = t.title.to_uppercase();
        if let Some(Src::File(p)) = self.srcmap.get(&t.id).cloned() {
            if self.cur_track().map(|c| c.id) == Some(t.id) {
                self.player.send(Cmd::Stop);
            }
            match trash::delete(&p) {
                Ok(()) => {
                    self.file_gone(t.id);
                    self.set_note(&format!("MOVED TO THE {}: {}", if cfg!(target_os = "macos") { "TRASH" } else { "RECYCLE BIN" }, name));
                }
                Err(e) => self.set_err(format!("Couldn't delete {}: {}", p.display(), e)),
            }
        } else if cache::has(t.id) {
            cache::remove(t.id);
            self.set_note(&format!("SAVED COPY DELETED: {} (IT DOWNLOADS AGAIN WHEN PLAYED)", name));
        } else {
            self.set_note("THIS SONG ISN'T SAVED ON THIS COMPUTER");
        }
    }

    /// A file of yours that is no longer on disk: out of the file list, likes, playlists, tunes and the queue
    /// (its loops and notes stay, in case it comes back under the same path).
    pub(crate) fn file_gone(&mut self, id: i64) {
        crate::file_id(id, false);
        self.store.files.retain(|e| e.id != id);
        self.store.hearts.retain(|e| e.id != id);
        for p in &mut self.store.playlists {
            p.items.retain(|v| v.id != id);
        }
        for t in &mut self.store.tunes {
            t.versions.retain(|v| v.id != id);
        }
        self.store.recent.retain(|(v, _)| v.id != id);
        let was = self.cur.and_then(|c| self.queue.get(c).map(|t| t.id));
        Arc::make_mut(&mut self.queue).retain(|t| t.id != id);
        if let Some(q) = self.orig_queue.as_mut() {
            q.retain(|t| t.id != id);
        }
        if was == Some(id) {
            self.cur = None;
        } else if let Some(c) = self.cur {
            self.cur = self.queue.iter().position(|t| Some(t.id) == was).or(Some(c.min(self.queue.len().saturating_sub(1))));
        }
        self.srcmap.remove(&id);
        self.store_dirty = true;
        self.serial += 1;
    }

    pub(crate) fn show_file(&mut self, id: i64) {
        let path = match self.srcmap.get(&id) {
            Some(Src::File(p)) => Some(p.clone()),
            _ => cache::file_of(id),
        };
        let Some(path) = path.as_ref().filter(|p| p.exists()).cloned() else {
            self.set_err(match (path, self.srcmap.get(&id)) {
                (Some(p), Some(Src::File(_))) => format!("FILE NOT FOUND ({})", p.display()),
                _ => "CAN'T SHOW THE FILE: THIS SONG STREAMS AND ISN'T SAVED. TURN ON SAVING IN SETTINGS".to_string(),
            });
            return;
        };
        // (a path with spaces has to reach Explorer as /select,"path": quoted whole, Explorer opens Documents)
        if let Err(e) = crate::sources::reveal(&path.to_string_lossy()) {
            self.set_err(format!("Couldn't open the file manager: {}", e));
        }
    }

    pub(crate) fn handle_paths(&mut self, mut paths: Vec<PathBuf>) {
        // a pack dropped on the window opens as a pack, not as music
        if let Some(i) = paths.iter().position(|p| crate::pack::is_pack(p)) {
            let p = paths.remove(i);
            self.bg(move |_| Msg::PackIn(crate::pack::open(&p)));
        }
        if paths.is_empty() {
            return;
        }
        self.files_busy = true;
        self.sec = Sec::Files;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            FILES_STAGE.store(2, std::sync::atomic::Ordering::Relaxed);
            ctx.request_repaint();
            FILES_STAGE.store(0, std::sync::atomic::Ordering::Relaxed);
            let _ = tx.send(Msg::Added(scan_paths(paths)));
            ctx.request_repaint();
        });
    }

    pub(crate) fn pick_files(&mut self, folder: bool) {
        if self.files_busy {
            return;
        }
        self.files_busy = true;
        FILES_STAGE.store(1, std::sync::atomic::Ordering::Relaxed);
        self.bg(move |_| {
            let paths: Vec<PathBuf> = if folder {
                rfd::FileDialog::new().set_title("Add a folder of music").pick_folder().into_iter().collect()
            } else {
                let mut kinds: Vec<&str> = sources::AUDIO_EXT.to_vec();
                kinds.extend(["m3u", "m3u8", "pls"]);
                rfd::FileDialog::new()
                    .set_title("Add audio files or playlist files")
                    .add_filter("Audio and playlists", &kinds)
                    .pick_files()
                    .unwrap_or_default()
            };
            Msg::Added(scan_paths(paths))
        });
    }

    pub(crate) fn rescan(&mut self) {
        let folders = self.store.folders.clone();
        let known: HashSet<i64> = self.store.files.iter().map(|e| e.id).chain(self.store.removed_files.iter().copied()).collect();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut found: Vec<PathBuf> = Vec::new();
            for f in &folders {
                sources::scan_folder(&PathBuf::from(f), 0, &mut found);
            }
            let new: Vec<Ext> = found
                .iter()
                .filter(|p| !known.contains(&store::hash_id(&format!("file:{}", p.to_string_lossy()))))
                .map(|p| sources::ext_for_file(p))
                .collect();
            if !new.is_empty() {
                let _ = tx.send(Msg::Scanned(new));
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn add_exts(&mut self, exts: Vec<Ext>) -> usize {
        let mut n = 0;
        for e in exts {
            if self.store.files.iter().any(|x| x.id == e.id) {
                continue;
            }
            self.register(&e.to_version());
            self.store.files.push(e);
            n += 1;
        }
        if n > 0 {
            self.store_dirty = true;
        }
        n
    }

    /// The saved external item (YouTube / SoundCloud / file) behind a negative track id.
    pub(crate) fn ext_of(&self, id: i64) -> Option<crate::store::Ext> {
        if id > 0 {
            return None;
        }
        let s = &self.store;
        s.yt.iter().chain(&s.sc).chain(&s.files).chain(&s.hearts).find(|e| e.id == id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_files_fade_in_and_out() {
        // a second of stereo at full level: silent at both ends, untouched in the middle, 5 ms of fade
        let mut d = vec![10000i16; 44100 * 2];
        sources::fade_ends(&mut d, 2, 44100);
        assert_eq!((d[0], d[1], d[d.len() - 1], d[d.len() - 2]), (0, 0, 0, 0));
        assert_eq!(d[44100], 10000);
        assert_eq!(d[220 * 2], 10000);
        assert!(d[110 * 2] > 4000 && d[110 * 2] < 6000);
        // too short to fade, or empty: left alone, no panic
        let mut one = vec![5i16; 2];
        sources::fade_ends(&mut one, 2, 44100);
        sources::fade_ends(&mut [], 2, 44100);
    }

    #[test]
    fn tags_are_written_into_files() {
        use lofty::prelude::*;
        let dir = std::env::temp_dir().join("backline_tag_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("song.wav");
        std::fs::write(&path, crate::band::wav(&vec![0i16; 4410])).unwrap();
        let p = path.to_string_lossy().to_string();
        write_tags(&p, "New Title", "New Artist", "New Album").unwrap();
        let back = lofty::read_from_path(&p).unwrap();
        let tag = back.primary_tag().unwrap();
        assert_eq!(tag.title().as_deref(), Some("New Title"));
        assert_eq!(tag.artist().as_deref(), Some("New Artist"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
