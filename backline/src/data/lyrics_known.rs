//! Which Tidal songs have lyrics, for the small microphone on their rows in every song list. Learned as a song's
//! lyrics are fetched to be shown, and asked of Tidal quietly, one song at a time, for the rows on screen that
//! aren't known yet. Kept in lyrics_known.json, so each song is asked about once.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Known {
    has: HashMap<i64, bool>,
    // (rows on screen this frame whose song isn't known yet, top first)
    want: Vec<i64>,
    // (asked this session and Tidal didn't answer: not asked again till next time)
    failed: HashSet<i64>,
    dirty: bool,
    saved: Option<Instant>,
    // (when the next song may be asked: a moment apart, longer after Tidal says slow down)
    next: Option<Instant>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
static ASKING: AtomicBool = AtomicBool::new(false);

fn path() -> std::path::PathBuf {
    crate::api::config_dir().join("lyrics_known.json")
}

fn with<R>(f: impl FnOnce(&mut Known) -> R) -> R {
    let mut g = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let k = g.get_or_insert_with(|| {
        let has = std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, bool>>(&s).ok())
            .map(|m| m.into_iter().filter_map(|(k, v)| Some((k.parse::<i64>().ok()?, v))).collect())
            .unwrap_or_default();
        Known { has, want: Vec::new(), failed: HashSet::new(), dirty: false, saved: None, next: None }
    });
    f(k)
}

/// Does the song have lyrics, as far as is known? A row on screen asks: a Tidal song not known yet is asked about
/// (`tick`), and shows its microphone once the answer is in. Files, YouTube and SoundCloud songs have none here.
pub(crate) fn shown(id: i64) -> bool {
    if id <= 0 {
        return false;
    }
    with(|k| match k.has.get(&id) {
        Some(h) => *h,
        None => {
            if !k.failed.contains(&id) && !k.want.contains(&id) && k.want.len() < 200 {
                k.want.push(id);
            }
            false
        }
    })
}

/// What fetching a song's lyrics found (`Err` text as `Api::lyrics` gives it): kept, unless it was only Tidal not
/// answering.
pub(crate) fn learn(id: i64, r: &Result<(Vec<(f32, String)>, bool), String>) {
    let has = match r {
        Ok(_) => true,
        Err(e) if e == "no lyrics" || e.starts_with("404") => false,
        Err(_) => return,
    };
    with(|k| {
        if k.has.insert(id, has) != Some(has) {
            k.dirty = true;
        }
    });
}

/// Once a frame, after the rows are drawn (logged in to Tidal and online): asks about the first row on screen whose
/// song isn't known, one song in flight at a time, a third of a second apart; saves what's known now and then.
pub(crate) fn tick(api: &crate::api::Api, ctx: &eframe::egui::Context) {
    let pick = with(|k| {
        let want = std::mem::take(&mut k.want);
        if k.dirty && k.saved.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            k.dirty = false;
            k.saved = Some(Instant::now());
            let m: HashMap<String, bool> = k.has.iter().map(|(id, h)| (id.to_string(), *h)).collect();
            if let Ok(s) = serde_json::to_string(&m) {
                let _ = std::fs::write(path(), s);
            }
        }
        if ASKING.load(Ordering::Relaxed) || k.next.is_some_and(|t| Instant::now() < t) {
            // (still waiting: the rows ask again next frame)
            if !want.is_empty() {
                ctx.request_repaint_after(Duration::from_millis(350));
            }
            return None;
        }
        want.into_iter().find(|id| !k.has.contains_key(id) && !k.failed.contains(id))
    });
    let Some(id) = pick else { return };
    ASKING.store(true, Ordering::Relaxed);
    let (api, ctx) = (api.clone(), ctx.clone());
    std::thread::spawn(move || {
        let r = api.lyrics(id);
        let slow = matches!(&r, Err(e) if e.starts_with("429"));
        learn(id, &r);
        with(|k| {
            if r.as_ref().is_err_and(|e| e != "no lyrics" && !e.starts_with("404")) {
                k.failed.insert(id);
            }
            k.next = Some(Instant::now() + Duration::from_millis(if slow { 30_000 } else { 330 }));
        });
        ASKING.store(false, Ordering::Relaxed);
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_what_tidal_says() {
        let id = 987_654_321;
        learn(id, &Ok((vec![(0.0, "la".into())], true)));
        assert!(shown(id));
        learn(id, &Err("404 /tracks/987654321/lyrics: not found".into()));
        assert!(!shown(id));
        // (Tidal not answering changes nothing)
        learn(id, &Ok((vec![], false)));
        learn(id, &Err("timed out".into()));
        assert!(shown(id));
        learn(id, &Err("no lyrics".into()));
        assert!(!shown(id));
        // (files and the like have none, and aren't asked about)
        assert!(!shown(-5));
        assert!(with(|k| !k.want.contains(&-5)));
    }
}
