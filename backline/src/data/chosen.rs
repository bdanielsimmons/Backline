//! Covers you chose for your own files (right-click a song: Cover > Choose a Cover, Use My Own Picture, No Cover).
//! Kept on this computer only: the pictures in covers/ ("chosen-..."), which song or album has which in
//! chosen_covers.json. A song with an album shares the album's choice, one without has its own. The picture loader
//! asks here first (`sources::file_art`), so a choice shows wherever the file's cover does. Nothing is written into
//! the file unless you ask (Save Cover Inside the File).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// key (`key`) -> the picture's path, or "" for no cover (the drawn one)
static MAP: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

fn file() -> PathBuf {
    crate::api::config_dir().join("chosen_covers.json")
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Where a file's choice is kept: its album's (by the artist and album its tags name), else the file's own.
pub fn key(path: &Path, artist: &str, album: &str) -> String {
    if album.trim().is_empty() {
        format!("path:{}", path.to_string_lossy())
    } else {
        format!("album:{}\u{1f}{}", norm(artist), norm(album))
    }
}

fn with<R>(f: impl FnOnce(&mut HashMap<String, String>) -> R) -> R {
    let mut g = MAP.write().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(|| std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default());
    f(m)
}

/// The choice for a file (`artist` and `album` as its tags have them): Some(picture's path), Some("") no cover, None
/// nothing chosen (its own picture, if it has one).
pub fn get(path: &Path, artist: &str, album: &str) -> Option<String> {
    with(|m| {
        let own = m.get(&key(path, "", "")).cloned();
        own.or_else(|| if album.trim().is_empty() { None } else { m.get(&key(path, artist, album)).cloned() })
    })
}

/// Choose for a file and the album it's on: `pic` a picture's path, "" no cover, None back to the file's own.
pub fn set(path: &Path, artist: &str, album: &str, pic: Option<String>) -> Result<(), String> {
    let text = with(|m| {
        // (a song's own choice would hide its album's)
        m.remove(&key(path, "", ""));
        let k = key(path, artist, album);
        match pic {
            Some(p) => m.insert(k, p),
            None => m.remove(&k),
        };
        serde_json::to_string_pretty(&*m).map_err(|e| e.to_string())
    })?;
    let f = file();
    let tmp = f.with_extension("json.part");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &f).map_err(|e| e.to_string())
}

/// Keep a picture as a chosen cover: under covers/, named from what's in it; a big one (a phone's photo) made
/// 1200 pixels across, anything but JPEG or PNG made a PNG. Gives its path.
pub fn keep(bytes: &[u8]) -> Result<String, String> {
    let im = image::load_from_memory(bytes).map_err(|_| "THAT FILE ISN'T A PICTURE BACKLINE CAN READ (JPEG, PNG OR BMP)".to_string())?;
    let jpeg = bytes.starts_with(&[0xFF, 0xD8]);
    let png = bytes.starts_with(&[0x89, b'P', b'N', b'G']);
    let (data, ext) = if (jpeg || png) && im.width().max(im.height()) <= 1200 {
        (bytes.to_vec(), if png { "png" } else { "jpg" })
    } else {
        let im = if im.width().max(im.height()) > 1200 { im.thumbnail(1200, 1200) } else { im };
        let mut out = std::io::Cursor::new(Vec::new());
        if jpeg {
            im.to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
            (out.into_inner(), "jpg")
        } else {
            im.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            (out.into_inner(), "png")
        }
    };
    let mut h: u64 = 0xcbf29ce484222325;
    for b in &data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let dir = crate::api::config_dir().join("covers");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("chosen-{:016x}.{}", h, ext));
    std::fs::write(&p, &data).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

/// A song file's artist and album, as its tags have them (what its choice is kept under).
pub fn tag_names(path: &Path) -> (String, String) {
    use lofty::prelude::*;
    lofty::read_from_path(path)
        .ok()
        .and_then(|t| {
            let tag = t.primary_tag().or_else(|| t.first_tag())?;
            Some((tag.artist().map(|s| s.to_string()).unwrap_or_default(), tag.album().map(|s| s.to_string()).unwrap_or_default()))
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_of_one_album_share_a_choice() {
        let a = key(Path::new("C:/m/one.flac"), "Grant Green", "Idle Moments");
        let b = key(Path::new("C:/m/two.flac"), "grant  green", " idle moments");
        assert_eq!(a, b);
        assert!(key(Path::new("C:/m/take.wav"), "", "").starts_with("path:"));
        assert_ne!(key(Path::new("C:/m/a.wav"), "x", ""), key(Path::new("C:/m/b.wav"), "x", ""));
    }
}
