//! Your playlists from Apple's Music app on a Mac. Backline asks Music for them in AppleScript's JavaScript
//! (`osascript -l JavaScript`; the Mac asks once to let Backline control Music): each playlist of your own with its
//! songs' titles, artists, albums, lengths and, for a song that's a file on this Mac, where it is. LIBRARY >
//! PLAYLISTS > FROM MUSIC brings them in (offered once, on a Mac with a Music library): a song that's a file plays from it, and a
//! song streamed from Apple Music (no file Backline can play: Apple's downloads are locked) is found on Tidal (logged
//! in) or YouTube, as a playlist link's songs are (playlist_link.rs). Brought in again, a playlist from Music is
//! replaced by what Music has now.

use crate::api::{Api, Track};
use crate::playlist_link::Song;
use crate::store::Ext;
use serde::Deserialize;
use std::collections::HashMap;

/// A song as Music lists it: title, artist, album, length (seconds), and its file ("" when it isn't one here).
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MusicSong {
    pub t: String,
    pub a: String,
    pub al: String,
    pub d: f32,
    pub f: String,
}

/// One of your playlists in Music: its name and songs.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MusicList {
    pub n: String,
    pub songs: Vec<MusicSong>,
}

/// A song brought in: a file here, or found (a YouTube one with its clip, to play as a clip).
pub enum Item {
    File(Ext),
    Found(Track, Option<Ext>),
}

/// A playlist brought in: its name, its songs in order, and the ones not found ("Title - Artist").
pub struct Brought {
    pub name: String,
    pub items: Vec<Item>,
    pub missing: Vec<String>,
}

/// Every playlist of your own (not Music's own lists, folders or smart playlists), as JSON. Each list's titles,
/// artists, albums and lengths are asked for at once (one question each, not one per song), and the files by the
/// file tracks' ids.
const SCRIPT: &str = r#"
function run() {
  var M = Application('Music');
  var out = [];
  var pls = M.userPlaylists();
  for (var i = 0; i < pls.length; i++) {
    var p = pls[i];
    try {
      if (p.specialKind() !== 'none' || p.smart()) continue;
      var t = p.tracks;
      var ids = t.databaseID();
      if (!ids.length) continue;
      var names = t.name(), artists = t.artist(), albums = t.album(), durs = t.duration();
      var where = {};
      try {
        var ft = p.fileTracks, fids = ft.databaseID(), locs = ft.location();
        for (var k = 0; k < fids.length; k++) {
          if (locs[k]) where[fids[k]] = locs[k].toString();
        }
      } catch (e) {}
      var songs = [];
      for (var j = 0; j < ids.length; j++) {
        songs.push({ t: names[j] || '', a: artists[j] || '', al: albums[j] || '', d: durs[j] || 0, f: where[ids[j]] || '' });
      }
      out.push({ n: p.name(), songs: songs });
    } catch (e) {}
  }
  return JSON.stringify(out);
}
"#;

/// Whether this Mac has a Music library (or an older iTunes one).
pub fn has_library() -> bool {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().is_some_and(|h| h.join("Music/Music/Music Library.musiclibrary").exists() || h.join("Music/iTunes/iTunes Library.itl").exists())
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Your playlists in Music (asked: from a thread of your own; Music opens if it isn't open).
pub fn read() -> Result<Vec<MusicList>, String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript").args(["-l", "JavaScript", "-e", SCRIPT]).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            crate::api::log(&format!("music: {}", err));
            if err.contains("-1743") || err.contains("Not authorized") || err.contains("not allowed") {
                return Err("Backline isn't allowed to ask Music. In System Settings > Privacy & Security > Automation, turn on Music under Backline (or Terminal), then try again.".to_string());
            }
            return Err(format!("Music didn't answer ({})", err));
        }
        parse(&String::from_utf8_lossy(&out.stdout))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = SCRIPT;
        Err("Apple's Music app is on a Mac".to_string())
    }
}

/// Music's answer: the playlists with songs in them.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse(json: &str) -> Result<Vec<MusicList>, String> {
    let v: Vec<MusicList> = serde_json::from_str(json.trim()).map_err(|e| format!("Music's answer couldn't be read: {}", e))?;
    Ok(v.into_iter().filter(|l| !l.songs.is_empty() && !l.n.trim().is_empty()).collect())
}

/// A song's file, when it's one Backline plays (Apple's locked downloads, .m4p, aren't).
fn playable(f: &str) -> Option<Ext> {
    let p = std::path::Path::new(f);
    (!f.is_empty() && p.is_file() && crate::sources::is_audio(p)).then(|| crate::sources::ext_for_file(p))
}

/// Each playlist's songs: the files here as files, the others found (Tidal logged in, else YouTube; each song once,
/// however many playlists have it). `step` hears how far it's got.
pub fn bring_in(api: &Api, lists: Vec<MusicList>, step: impl Fn(String)) -> Vec<Brought> {
    let total: usize = lists.iter().map(|l| l.songs.len()).sum();
    let mut found: HashMap<String, Option<(Track, Option<Ext>)>> = HashMap::new();
    let mut n = 0;
    let mut out = Vec::new();
    for l in lists {
        let mut b = Brought { name: l.n.trim().to_string(), items: Vec::new(), missing: Vec::new() };
        for s in &l.songs {
            n += 1;
            if let Some(e) = playable(&s.f) {
                b.items.push(Item::File(e));
                continue;
            }
            let song = Song { title: s.t.clone(), artists: if s.a.is_empty() { Vec::new() } else { vec![s.a.clone()] }, album: s.al.clone(), dur: s.d };
            let key = song.label();
            step(format!("Bringing in your Music playlists: {} of {} ({})", n, total, b.name));
            let hit = found.entry(key.clone()).or_insert_with(|| crate::playlist_link::find_one(api, &song)).clone();
            match hit {
                Some((t, clip)) => b.items.push(Item::Found(t, clip)),
                None => b.missing.push(key),
            }
        }
        out.push(b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_musics_answer() {
        let dir = std::env::temp_dir().join("backline_music_app");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("Blue Bossa.m4a");
        std::fs::write(&file, b"x").unwrap();
        let f = file.to_string_lossy().replace('\\', "/");
        let json = format!(
            r#"[{{"n":"Bossa","songs":[{{"t":"Blue Bossa","a":"Joe Henderson","al":"Page One","d":393.2,"f":"{}"}},{{"t":"Recorda Me","a":"Joe Henderson","al":"Page One","d":405,"f":""}}]}},{{"n":"Empty","songs":[]}}]"#,
            f
        );
        let lists = parse(&json).unwrap();
        assert_eq!(lists.len(), 1, "an empty playlist is left out");
        assert_eq!(lists[0].n, "Bossa");
        assert_eq!(lists[0].songs[1], MusicSong { t: "Recorda Me".into(), a: "Joe Henderson".into(), al: "Page One".into(), d: 405.0, f: String::new() });
        // a file here plays from it; one that isn't (streamed, or Apple's locked .m4p) is looked for
        assert!(playable(&lists[0].songs[0].f).is_some());
        assert!(playable("").is_none());
        let locked = dir.join("Song.m4p");
        std::fs::write(&locked, b"x").unwrap();
        assert!(playable(&locked.to_string_lossy()).is_none());
        assert!(parse("not json").is_err());
    }
}
