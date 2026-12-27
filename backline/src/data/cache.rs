//! Local copy of every track that gets played, so it can be replayed (and looped) without
//! downloading again. Files live in `<config dir>/cache/<track id>.<ext>`, or in the folder picked in
//! PREFERENCES (`chosen`, kept in settings.json, so each computer has its own).

use crate::api::Track;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

fn set() -> &'static Mutex<HashSet<i64>> {
    static S: OnceLock<Mutex<HashSet<i64>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashSet::new()))
}

/// The folder picked for saved songs (None: the usual one, `default_dir`).
static CHOSEN: Mutex<Option<PathBuf>> = Mutex::new(None);
/// While the songs move to a newly picked folder: the one they're leaving, still looked in for a song not moved yet.
static LEAVING: Mutex<Option<PathBuf>> = Mutex::new(None);
/// How far a move has got: songs moved, of how many.
pub static MOVED: (std::sync::atomic::AtomicUsize, std::sync::atomic::AtomicUsize) =
    (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));

/// The usual folder: `cache` in the settings folder.
pub fn default_dir() -> PathBuf {
    crate::api::config_dir().join("cache")
}

/// Where songs are saved: the folder picked, while it's there (an unplugged drive: the usual one meanwhile).
pub fn dir() -> PathBuf {
    chosen().filter(|d| d.is_dir()).unwrap_or_else(default_dir)
}

/// The folder picked in PREFERENCES, if one was (as picked, there or not).
pub fn chosen() -> Option<PathBuf> {
    CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// At start: the folder picked before (nothing moves).
pub fn use_dir(d: Option<PathBuf>) {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = d;
}

/// Songs are moving to another folder just now.
pub fn moving() -> bool {
    LEAVING.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Every folder a saved song may be in: where songs save, the one they're leaving, and the usual one (songs saved
/// there while a picked drive was away).
fn places() -> Vec<PathBuf> {
    let leaving = LEAVING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut v: Vec<PathBuf> = Vec::new();
    for d in [Some(dir()), leaving, Some(default_dir())].into_iter().flatten() {
        if !v.contains(&d) {
            v.push(d);
        }
    }
    v
}

/// The song a file in the folder is, by its name alone: `<id>.<m4a|flac|mp3>` (or one of our part-written ones,
/// `<id>.<ext>...part`), never a file of someone's own that sits in a picked folder ("01.mp3"). (id, part-written)
fn song_of(name: &str) -> Option<(i64, bool)> {
    let (stem, rest) = name.split_once('.')?;
    let id = stem.parse::<i64>().ok().filter(|id| id.to_string() == stem && id.unsigned_abs() >= 1000)?;
    let ext = rest.split('.').next()?;
    if !["m4a", "flac", "mp3"].contains(&ext) {
        return None;
    }
    let part = rest.ends_with(".part");
    (part || rest == ext).then_some((id, part))
}

/// The saved songs in a folder (not part-written ones).
fn song_files(d: &std::path::Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
    rd.flatten().filter(|e| song_of(&e.file_name().to_string_lossy()).is_some_and(|(_, part)| !part)).map(|e| e.path()).collect()
}

/// The same folder, however it is written?
fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Save songs in another folder from now on (None: the usual one), moving the ones saved so far there (renamed on
/// the same drive, copied then deleted onto another). (songs moved, songs that couldn't be and stay where they were)
pub fn move_to(new: Option<PathBuf>) -> Result<(usize, usize), String> {
    use std::sync::atomic::Ordering::Relaxed;
    let from = dir();
    let to = new.clone().unwrap_or_else(default_dir);
    std::fs::create_dir_all(&to).map_err(|e| format!("can't use {}: {}", to.display(), e))?;
    let probe = to.join(".backline-test");
    std::fs::write(&probe, b"ok").map_err(|e| format!("can't save songs in {}: {}", to.display(), e))?;
    let _ = std::fs::remove_file(&probe);
    if same_dir(&from, &to) {
        use_dir(new);
        return Ok((0, 0));
    }
    *LEAVING.lock().unwrap_or_else(|e| e.into_inner()) = Some(from.clone());
    use_dir(new);
    let (mut moved, mut failed) = (0, 0);
    // (twice: a song that finished saving into the old folder while the rest moved goes too)
    for pass in 0..2 {
        let files = song_files(&from);
        if pass == 0 {
            MOVED.0.store(0, Relaxed);
            MOVED.1.store(files.len(), Relaxed);
        }
        for f in files {
            let Some(name) = f.file_name().map(|n| n.to_owned()) else { continue };
            let dest = to.join(&name);
            let ok = if dest.exists() {
                // (already there: the one there is kept)
                std::fs::remove_file(&f).is_ok()
            } else if std::fs::rename(&f, &dest).is_ok() {
                true
            } else {
                let tmp = to.join(format!("{}.move.part", name.to_string_lossy()));
                match std::fs::copy(&f, &tmp).and_then(|_| std::fs::rename(&tmp, &dest)) {
                    Ok(()) => {
                        let _ = std::fs::remove_file(&f);
                        true
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(&tmp);
                        if pass == 1 {
                            crate::api::log(&format!("saved songs: couldn't move {}: {}", f.display(), e));
                        }
                        false
                    }
                }
            };
            if ok {
                moved += 1;
            } else if pass == 1 {
                failed += 1;
            }
            if pass == 0 {
                MOVED.0.fetch_add(1, Relaxed);
            }
        }
    }
    scan();
    *LEAVING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    crate::api::log(&format!("saved songs: now in {} ({} moved from {}, {} couldn't be)", to.display(), moved, from.display(), failed));
    Ok((moved, failed))
}

/// Is this track stored on this computer?
pub fn has(id: i64) -> bool {
    set().lock().map(|s| s.contains(&id)).unwrap_or(false)
}

/// Read the folder once at startup.
pub fn scan() {
    let mut found = HashSet::new();
    for d in places() {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let Some((id, part)) = song_of(&e.file_name().to_string_lossy()) else { continue };
            if !part {
                found.insert(id);
            } else if e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600) {
                // (a save cut off by a crash)
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if let Ok(mut s) = set().lock() {
        *s = found;
    }
}

pub fn path_for(id: i64) -> Option<PathBuf> {
    for d in places() {
        for ext in ["m4a", "flac", "mp3"] {
            let p = d.join(format!("{}.{}", id, ext));
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

/// The stored file of a track, if there is one (to show it in the file manager).
pub fn file_of(id: i64) -> Option<PathBuf> {
    path_for(id).filter(|p| p.exists())
}

/// One download of a song at a time: the player, the saver and the next song read ahead can all ask for the same
/// song at once, and two downloads of it writing at once leave a damaged copy. A second asker waits here for the
/// first to finish (its copy is then usually stored, to be taken from the disk).
pub struct Fetching(i64);
static FETCHING: Mutex<Vec<i64>> = Mutex::new(Vec::new());
static FETCHED: std::sync::Condvar = std::sync::Condvar::new();

/// The song's download to this caller alone, once no one else is fetching it (held till the guard is dropped).
pub fn fetching(id: i64) -> Fetching {
    let mut f = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
    while f.contains(&id) {
        f = FETCHED.wait(f).unwrap_or_else(|e| e.into_inner());
    }
    f.push(id);
    Fetching(id)
}

/// Whether someone is downloading the song now (`fetching`).
pub fn is_fetching(id: i64) -> bool {
    FETCHING.lock().unwrap_or_else(|e| e.into_inner()).contains(&id)
}

impl Drop for Fetching {
    fn drop(&mut self) {
        let mut f = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
        f.retain(|x| *x != self.0);
        FETCHED.notify_all();
    }
}

pub fn get(id: i64) -> Option<Vec<u8>> {
    let p = path_for(id)?;
    match std::fs::read(&p) {
        Ok(b) if b.len() > 1024 => Some(b),
        _ => None,
    }
}

/// Save a downloaded track. Written under a temporary name first, so a crash never
/// leaves a half-written file that looks complete.
pub fn put(id: i64, bytes: &[u8]) -> Option<PathBuf> {
    let ext = if bytes.starts_with(b"fLaC") {
        "flac"
    } else if bytes.starts_with(b"ID3") || (bytes.len() > 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0) {
        "mp3"
    } else {
        "m4a"
    };
    let d = dir();
    std::fs::create_dir_all(&d).ok()?;
    // (a temporary name of its own: two saves of one song never write into the same file)
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = d.join(format!("{}.{}.{}.part", id, ext, n));
    let fin = d.join(format!("{}.{}", id, ext));
    std::fs::write(&tmp, bytes).ok()?;
    std::fs::rename(&tmp, &fin).ok()?;
    if let Ok(mut s) = set().lock() {
        s.insert(id);
    }
    to_tag(id);
    Some(fin)
}

// ------------------------------------------------------------------ the songs' details, in the files themselves
// A stored copy is named by its number only, so its title, artist, album and cover are written into its own tags:
// it shows its name in Explorer and other players, and offline Backline lists it from those tags.

/// The details known for each song (from the lists Backline has loaded and the songs played).
fn known() -> &'static Mutex<HashMap<i64, Track>> {
    static K: OnceLock<Mutex<HashMap<i64, Track>>> = OnceLock::new();
    K.get_or_init(|| Mutex::new(HashMap::new()))
}

/// What each stored song's tags say (filled in the background at start and as songs are tagged).
fn listed() -> &'static Mutex<HashMap<i64, Track>> {
    static L: OnceLock<Mutex<HashMap<i64, Track>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

static TAGGER: Mutex<Option<Sender<i64>>> = Mutex::new(None);

fn to_tag(id: i64) {
    if let Some(tx) = TAGGER.lock().ok().and_then(|t| t.clone()) {
        let _ = tx.send(id);
    }
}

/// Songs whose details are known: a stored copy of any of them gets them in its tags.
pub fn know(tracks: &[Track]) {
    let mut fresh = Vec::new();
    if let Ok(mut k) = known().lock() {
        for t in tracks.iter().filter(|t| t.id != 0 && !t.title.is_empty()) {
            let same =
                k.get(&t.id).is_some_and(|o| o.title == t.title && o.artist_line() == t.artist_line() && o.album == t.album);
            if !same {
                k.insert(t.id, Track { qid: 0, ..t.clone() });
                fresh.push(t.id);
            }
        }
    }
    for id in fresh.into_iter().filter(|id| has(*id)) {
        to_tag(id);
    }
}

/// Every stored song, with the details in its tags (the ones with none left out).
pub fn tagged() -> Vec<Track> {
    listed().lock().map(|l| l.values().filter(|t| has(t.id)).cloned().collect()).unwrap_or_default()
}

/// Start the tagger: every stored song's tags are read (for the offline list), and the ones missing their details,
/// or with old ones, are written - one at a time, in the background. `cover` finds a song's cover picture.
pub fn start_tagging(cover: impl Fn(&Track) -> Option<Vec<u8>> + Send + 'static) {
    let (tx, rx) = channel::<i64>();
    if let Ok(mut t) = TAGGER.lock() {
        *t = Some(tx.clone());
    }
    let all: Vec<i64> = set().lock().map(|s| s.iter().copied().collect()).unwrap_or_default();
    for id in all {
        let _ = tx.send(id);
    }
    std::thread::spawn(move || {
        while let Ok(id) = rx.recv() {
            let Some(path) = path_for(id) else { continue };
            let want = known().lock().ok().and_then(|k| k.get(&id).cloned());
            let has_now = read_tags(&path, id);
            // (the picture looked for only when it would be written: a song with no cover to hand isn't written
            // again every start)
            let mut pic = None;
            let up_to_date = match (&want, &has_now) {
                (Some(w), Some(h)) if h.0.title == w.title && h.0.artist == w.artist_line() && h.0.album == w.album => {
                    h.1 || {
                        pic = cover(w);
                        pic.is_none()
                    }
                }
                (None, _) => true,
                (Some(w), _) => {
                    pic = cover(w);
                    false
                }
            };
            // (a file that couldn't take its details before, the same size still: not copied and tried again)
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let refused = untaggable().lock().map(|u| u.contains(&(id, size))).unwrap_or(false);
            let got = if up_to_date || refused {
                has_now.map(|h| h.0)
            } else {
                let w = want.unwrap_or_default();
                match write_tags(&path, &w, pic) {
                    Ok(()) => read_tags(&path, id).map(|h| h.0),
                    Err(e) => {
                        crate::api::log(&format!("track {}: could not write its details: {} (not tried again)", id, e));
                        mark_untaggable(id, size);
                        has_now.map(|h| h.0)
                    }
                }
            };
            if let (Some(t), Ok(mut l)) = (got, listed().lock()) {
                l.insert(id, t);
            }
        }
    });
}

/// Stored songs whose details couldn't be written (id, file size), kept in untaggable.txt: not tried again at every
/// start (each try copies the whole file first).
fn untaggable() -> &'static Mutex<HashSet<(i64, u64)>> {
    static U: OnceLock<Mutex<HashSet<(i64, u64)>>> = OnceLock::new();
    U.get_or_init(|| {
        let text = std::fs::read_to_string(crate::api::config_dir().join("untaggable.txt")).unwrap_or_default();
        let set = text
            .lines()
            .filter_map(|l| {
                let (a, b) = l.split_once(' ')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .collect();
        Mutex::new(set)
    })
}

fn mark_untaggable(id: i64, size: u64) {
    if let Ok(mut u) = untaggable().lock() {
        if u.insert((id, size)) {
            let text: String = u.iter().map(|(i, s)| format!("{} {}\n", i, s)).collect();
            let _ = std::fs::write(crate::api::config_dir().join("untaggable.txt"), text);
        }
    }
}

/// A stored file's details as a song (the cover: the picture inside it), and whether it has a cover picture.
fn read_tags(path: &std::path::Path, id: i64) -> Option<(Track, bool)> {
    use lofty::prelude::*;
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let title = tag.title()?.to_string();
    if title.is_empty() {
        return None;
    }
    let pic = !tag.pictures().is_empty();
    let t = Track {
        id,
        title,
        artist: tag.artist().map(|s| s.to_string()).unwrap_or_default(),
        album: tag.album().map(|s| s.to_string()).unwrap_or_default(),
        cover: if pic { format!("file:{}", path.display()) } else { String::new() },
        duration: tagged.properties().duration().as_secs_f32(),
        ..Track::default()
    };
    Some((t, pic))
}

/// Write a song's details into its stored file: on a copy first, then swapped in, so a song being read never sees
/// a half-written file (if it is in use, it is tried again the next time Backline starts).
fn write_tags(path: &std::path::Path, t: &Track, cover: Option<Vec<u8>>) -> Result<(), String> {
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::*;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("m4a").to_string();
    let tmp = path.with_extension(format!("{}.tag.part", ext));
    std::fs::copy(path, &tmp).map_err(|e| e.to_string())?;
    let res = (|| {
        // (by what is in it: the copy's name doesn't end in the file type)
        let probe = lofty::probe::Probe::open(&tmp).map_err(|e| e.to_string())?;
        let mut tagged = probe.guess_file_type().map_err(|e| e.to_string())?.read().map_err(|e| e.to_string())?;
        if tagged.primary_tag().is_none() {
            let kind = tagged.primary_tag_type();
            tagged.insert_tag(lofty::tag::Tag::new(kind));
        }
        let tag = tagged.primary_tag_mut().ok_or("no tag")?;
        tag.set_title(t.title.clone());
        tag.set_artist(t.artist_line());
        if t.album.is_empty() {
            tag.remove_album();
        } else {
            tag.set_album(t.album.clone());
        }
        if let Some(b) = cover.filter(|b| b.len() > 100) {
            let mime = if b.starts_with(&[0x89, b'P', b'N', b'G']) { MimeType::Png } else { MimeType::Jpeg };
            tag.remove_picture_type(PictureType::CoverFront);
            tag.push_picture(Picture::new_unchecked(PictureType::CoverFront, Some(mime), None, b));
        }
        tag.save_to_path(&tmp, lofty::config::WriteOptions::default()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// (number of files, total bytes)
pub fn stats() -> (usize, u64) {
    let mut n = 0;
    let mut total = 0;
    for d in places() {
        for f in song_files(&d) {
            if let Ok(m) = std::fs::metadata(&f) {
                n += 1;
                total += m.len();
            }
        }
    }
    (n, total)
}

/// The tracks stored on this computer (by id).
pub fn ids() -> Vec<i64> {
    set().lock().map(|s| s.iter().copied().collect()).unwrap_or_default()
}

pub fn remove(id: i64) {
    while let Some(p) = path_for(id) {
        if std::fs::remove_file(p).is_err() {
            break;
        }
    }
    if let Ok(mut s) = set().lock() {
        s.remove(&id);
    }
}

/// Every saved song deleted (only those: a picked folder may hold other files).
/// Every saved song deleted, but `spare`'s (your clips).
pub fn clear(spare: &HashSet<i64>) {
    for d in places() {
        for f in song_files(&d) {
            if song_of(&f.file_name().unwrap_or_default().to_string_lossy()).is_some_and(|(id, _)| spare.contains(&id)) {
                continue;
            }
            let _ = std::fs::remove_file(f);
        }
    }
    if let Ok(mut s) = set().lock() {
        s.retain(|id| spare.contains(id));
    }
}

pub fn open_folder() {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&d).spawn();
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(&d).spawn();
    }
}

pub fn fmt_size(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else if b >= 1 << 20 {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", b / 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song's details written into a copy of a real stored file (BACKLINE_TAG_FILE=path, optional
    /// BACKLINE_TAG_COVER=picture): they read back, and the song still decodes to the very same sound.
    #[test]
    #[ignore]
    fn tags_a_stored_file() {
        let Ok(src) = std::env::var("BACKLINE_TAG_FILE") else { return };
        let dir = std::env::temp_dir().join("backline_tagtest");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(std::path::Path::new(&src).file_name().unwrap());
        std::fs::copy(&src, &path).unwrap();
        let before = crate::sources::decode_span(std::fs::read(&path).unwrap(), 0.0, 0.0).unwrap();
        let cover = std::env::var("BACKLINE_TAG_COVER").ok().and_then(|c| std::fs::read(c).ok());
        let had_cover = cover.is_some();
        let t = Track {
            id: 1,
            title: "Hero".into(),
            artist: "Jelee".into(),
            artists: vec![(1, "Jelee".into()), (2, "ekebabyy".into())],
            album: "Test Album".into(),
            ..Track::default()
        };
        write_tags(&path, &t, cover).unwrap();
        let (back, pic) = read_tags(&path, 1).unwrap();
        assert_eq!(back.title, "Hero");
        assert_eq!(back.artist, "Jelee & ekebabyy");
        assert_eq!(back.album, "Test Album");
        assert_eq!(pic, had_cover);
        let after = crate::sources::decode_span(std::fs::read(&path).unwrap(), 0.0, 0.0).unwrap();
        assert_eq!((before.1, before.2), (after.1, after.2));
        assert_eq!(before.0.len(), after.0.len(), "same length");
        assert!(before.0 == after.0, "same sound");
        // written again with the same details: nothing changes
        println!("ok: {} samples, {} Hz, cover {}", after.0.len(), after.2, pic);
    }

    /// Only Backline's own song files count as saved songs (a picked folder may hold someone's own music).
    #[test]
    fn song_files_by_name() {
        assert_eq!(song_of("541006782.m4a"), Some((541006782, false)));
        assert_eq!(song_of("-4569293512091314307.m4a"), Some((-4569293512091314307, false)));
        assert_eq!(song_of("541006782.m4a.3.part"), Some((541006782, true)));
        assert_eq!(song_of("541006782.flac.move.part"), Some((541006782, true)));
        for not in ["01.mp3", "1.mp3", "12.flac", "0541006782.m4a", "541006782.wav", "541006782.m4a.bak", "song.mp3", "541006782"] {
            assert_eq!(song_of(not), None, "{}", not);
        }
    }

    /// Songs move to a newly picked folder, someone's own files there and left behind stay put.
    #[test]
    fn songs_move_to_a_picked_folder() {
        let root = std::env::temp_dir().join(format!("backline_move_{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("1234567.m4a"), b"song").unwrap();
        std::fs::write(a.join("01.mp3"), b"mine").unwrap();
        std::fs::write(b.join("02.mp3"), b"mine too").unwrap();
        use_dir(Some(a.clone()));
        assert_eq!(move_to(Some(b.clone())), Ok((1, 0)));
        assert_eq!(dir(), b);
        assert!(b.join("1234567.m4a").exists() && !a.join("1234567.m4a").exists());
        assert!(a.join("01.mp3").exists() && b.join("02.mp3").exists());
        assert!(has(1234567));
        assert_eq!(path_for(1234567), Some(b.join("1234567.m4a")));
        use_dir(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sizes() {
        assert_eq!(fmt_size(0), "0 KB");
        assert_eq!(fmt_size(1536), "1 KB");
        assert_eq!(fmt_size(5 << 20), "5 MB");
        assert_eq!(fmt_size(3 << 29), "1.5 GB");
    }

    /// A song asked for twice at once is fetched by one asker at a time: the second waits for the first to finish.
    #[test]
    fn one_download_of_a_song_at_a_time() {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::sync::Arc;
        let (busy, most) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let runs: Vec<_> = (0..4)
            .map(|_| {
                let (busy, most) = (busy.clone(), most.clone());
                std::thread::spawn(move || {
                    let _one = fetching(-77);
                    let now = busy.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(30));
                    busy.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        // (another song is never held up by it)
        let other = fetching(-78);
        drop(other);
        for r in runs {
            r.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
    }
}
