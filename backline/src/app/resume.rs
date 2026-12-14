//! Coming back after a restart for a new build (a swap: BACKLINE_QUIET; an update: BACKLINE_RESUME, set by
//! `Action::ApplyUpdate` for the program it starts): on the page you were on, with the song that was playing going
//! on from where it was. Every close writes where you are and whether a song is playing to resume.json; only a
//! restart like that reads it back, within a few minutes (a usual start opens the way it always has).

use super::*;

const FILE: &str = "resume.json";

/// This start is a restart for a new build (main sets it).
pub(crate) static RESTART: AtomicBool = AtomicBool::new(false);

/// The library's pages, by the names resume.json keeps them under (`Sec`'s own).
const SECS: [Sec; 18] = [
    Sec::Tidal,
    Sec::Files,
    Sec::Yt,
    Sec::Insta,
    Sec::Tiktok,
    Sec::Facebook,
    Sec::Sc,
    Sec::Tunes,
    Sec::Diary,
    Sec::Loops,
    Sec::Reading,
    Sec::Chords,
    Sec::Lines,
    Sec::Lists,
    Sec::Mine,
    Sec::Melodies,
    Sec::Ear,
    Sec::Chart,
];
/// (a page added to `Sec` and not to SECS fails to build here)
#[allow(dead_code)]
fn all_listed(s: Sec) {
    match s {
        Sec::Tidal
        | Sec::Files
        | Sec::Yt
        | Sec::Insta
        | Sec::Tiktok
        | Sec::Facebook
        | Sec::Sc
        | Sec::Tunes
        | Sec::Diary
        | Sec::Loops
        | Sec::Reading
        | Sec::Chords
        | Sec::Lines
        | Sec::Lists
        | Sec::Mine
        | Sec::Melodies
        | Sec::Ear
        | Sec::Chart => {}
    }
}
const TABS: [Tab; 5] = [Tab::Tracks, Tab::Recent, Tab::Lists, Tab::Albums, Tab::Artists];
const SIDES: [Side; 3] = [Side::Backline, Side::Skins, Side::Log];
const KINDS: [(Kind, &str); 4] =
    [(Kind::Album, "album"), (Kind::Playlist, "playlist"), (Kind::Artist, "artist"), (Kind::Mix, "mix")];

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl App {
    /// On closing: where you are and whether a song is playing (read back only after a restart for a new build).
    pub(crate) fn resume_note(&self) {
        let playing = self.cur.is_some() && !self.stopped && !self.paused;
        // a Tidal album, playlist, mix or artist on show (opened again once the library is in)
        let card = self.page.as_ref().filter(|_| self.sec == Sec::Tidal && self.side.is_none()).and_then(|p| {
            p.card.clone().or_else(|| {
                (p.artist && !p.artist_id.is_empty()).then(|| Card {
                    kind: Kind::Artist,
                    id: p.artist_id.clone(),
                    title: p.title.clone(),
                    subtitle: "Artist".to_string(),
                    image: p.image.clone(),
                })
            })
        });
        let card = card.map(|c| {
            let kind = KINDS.iter().find(|k| k.0 == c.kind).map_or("album", |k| k.1);
            serde_json::json!({ "kind": kind, "id": c.id, "title": c.title, "subtitle": c.subtitle, "image": c.image })
        });
        let v = serde_json::json!({
            "at": now_secs(),
            "playing": playing,
            "sec": format!("{:?}", self.sec),
            "tab": TABS.iter().position(|t| *t == self.lib_tab).unwrap_or(0),
            "tune": self.tune_open,
            "tune_tab": self.tune_tab,
            "np": self.art_view && self.cur.is_some(),
            "side": self.side.map(|s| format!("{s:?}")),
            "card": card,
        });
        let _ = std::fs::write(crate::api::config_dir().join(FILE), v.to_string());
    }

    /// At start: after a restart for a new build, the page and the song as they were. True when it came back so
    /// (the file is read once, and let go, either way).
    pub(crate) fn resume_after_restart(&mut self) -> bool {
        let path = crate::api::config_dir().join(FILE);
        let text = std::fs::read_to_string(&path).ok();
        let _ = std::fs::remove_file(&path);
        if !RESTART.load(Ordering::Relaxed) {
            return false;
        }
        let Some(v) = text.and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return false };
        // (a restart comes straight after the close, a swap's within seconds: an older note is from another start)
        if now_secs().saturating_sub(v["at"].as_u64().unwrap_or(0)) > 120 {
            return false;
        }
        // the page: the tune first (opening one picks its tempo), then the library's page over it
        if let Some(i) = v["tune"].as_u64().map(|i| i as usize).filter(|&i| i < self.store.tunes.len()) {
            self.apply(Action::OpenTune(Some(i)));
            self.tune_tab = v["tune_tab"].as_u64().unwrap_or(0).min(1) as u8;
        }
        if let Some(s) = SECS.iter().find(|s| format!("{s:?}") == v["sec"].as_str().unwrap_or("")) {
            self.sec = *s;
        }
        if let Some(t) = v["tab"].as_u64().and_then(|k| TABS.get(k as usize)) {
            self.lib_tab = *t;
        }
        self.art_view = v["np"].as_bool() == Some(true);
        self.side = v["side"].as_str().and_then(|n| SIDES.iter().find(|s| format!("{s:?}") == n).copied());
        let c = &v["card"];
        if let Some(kind) = KINDS.iter().find(|k| Some(k.1) == c["kind"].as_str()).map(|k| k.0) {
            let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
            self.resume_card = Some(Card { kind, id: s("id"), title: s("title"), subtitle: s("subtitle"), image: s("image") });
        }
        // the song, from where it was, only when one was playing (the queue came back already, the song shown and
        // still: paused, stopped or none at all stays so)
        if v["playing"].as_bool() == Some(true) {
            self.resume_song();
        }
        crate::api::log("start: back where you were (a restart for a new build)");
        true
    }

    /// The last song (`Store.last`) playing again from where it was, at the speed it was.
    fn resume_song(&mut self) {
        let Some(l) = self.store.last.clone() else { return };
        if self.queue.is_empty() {
            return;
        }
        self.play_index(l.index.min(self.queue.len() - 1));
        self.speed = if l.speed == 0 { 100 } else { l.speed.clamp(25, 250) };
        self.sync_loop();
        if l.pos > 1.0 {
            let t = (l.pos - 0.5).max(0.0);
            if self.buffering {
                self.pending_seek = Some(t);
            } else {
                self.player.send(Cmd::Seek(t));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_name_to_come_back_to() {
        for s in SECS {
            assert_eq!(SECS.iter().filter(|x| format!("{x:?}") == format!("{s:?}")).count(), 1);
        }
        for s in SIDES {
            assert!(SIDES.iter().any(|x| format!("{x:?}") == format!("{s:?}")));
        }
    }
}
