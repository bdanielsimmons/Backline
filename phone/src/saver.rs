//! Saving songs on the phone, one at a time, on a thread of its own: the songs you press SAVE on first, in order, then
//! (Saving on) your other songs not on the phone yet. It goes on while the phone shows another app (the screens don't
//! run then: Android keeps its network through the Saving service, an iPhone gives it a little while), and MY TRACKS
//! > SAVED shows the line: the song saving now and how far, the ones waiting (X takes one out of the line).

use crate::yt::{parts, saved, yt_audio};
use crate::{Msg, Song};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Songs loading to play right now (the saver waits for them: two downloads at once slow each other on a phone).
pub(crate) static LOADING: AtomicU32 = AtomicU32::new(0);

/// After this many songs in a row that wouldn't save, the line stops (no connection: not every song tried in turn).
const GIVE_UP: u32 = 3;

#[derive(Default)]
pub(crate) struct Line {
    /// the songs SAVE was pressed on, in order
    pub asked: Vec<Song>,
    /// (Saving on) your other songs not on the phone, as the screens last looked
    pub rest: Vec<Song>,
    /// the song saving now
    pub now: Option<Song>,
    /// songs that wouldn't save this run (not tried again by themselves), and songs taken out of the line (X)
    pub failed: HashSet<String>,
    pub skip: HashSet<String>,
    /// the line stopped (songs in a row wouldn't save): why
    pub stalled: Option<String>,
    pub running: bool,
}

impl Line {
    fn next(&self) -> Option<Song> {
        self.asked.iter().find(|s| !saved(&s.vid)).or_else(|| self.rest.iter().find(|s| !self.failed.contains(&s.vid) && !self.skip.contains(&s.vid) && !saved(&s.vid))).cloned()
    }

    /// Whether a song is in the line (asked for, or saving now).
    pub(crate) fn has(&self, vid: &str) -> bool {
        self.now.as_ref().is_some_and(|s| s.vid == vid) || self.asked.iter().any(|s| s.vid == vid)
    }

    /// The songs asked for that are still waiting (not the one saving now).
    pub(crate) fn waiting_asked(&self) -> Vec<Song> {
        let now = self.now.as_ref().map(|s| s.vid.as_str());
        self.asked.iter().filter(|s| Some(s.vid.as_str()) != now).cloned().collect()
    }

    /// Your other songs still waiting (Saving on), after the ones asked for.
    pub(crate) fn waiting_rest(&self) -> Vec<Song> {
        let now = self.now.as_ref().map(|s| s.vid.as_str());
        self.rest.iter().filter(|s| Some(s.vid.as_str()) != now && !self.failed.contains(&s.vid) && !self.skip.contains(&s.vid) && !self.asked.iter().any(|a| a.vid == s.vid)).cloned().collect()
    }
}

pub(crate) fn lock(l: &Mutex<Line>) -> MutexGuard<'_, Line> {
    l.lock().unwrap_or_else(|e| e.into_inner())
}

/// The line set going, if it isn't and has a song waiting. It runs till the line is empty, out of sight too.
pub(crate) fn kick(line: &Arc<Mutex<Line>>, pct: &Arc<AtomicU32>, tx: &Sender<Msg>, ctx: &eframe::egui::Context) {
    {
        let mut l = lock(line);
        if l.running || l.stalled.is_some() || l.next().is_none() {
            return;
        }
        l.running = true;
    }
    let (line, pct, tx, ctx) = (line.clone(), pct.clone(), tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        // (one hold on the phone's network for the whole line, so it doesn't drop between songs)
        let busy = crate::bridge::busy("Saving songs");
        let mut fails = 0;
        loop {
            if LOADING.load(Ordering::Relaxed) > 0 {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
            let s = {
                let mut l = lock(&line);
                match l.next() {
                    Some(s) => {
                        l.now = Some(s.clone());
                        s
                    }
                    None => {
                        l.now = None;
                        l.running = false;
                        break;
                    }
                }
            };
            pct.store(0, Ordering::Relaxed);
            ctx.request_repaint();
            let (_, name) = parts(&s);
            // the download, and meanwhile the notification kept up: the song, how far, how many after it
            let r = std::thread::scope(|sc| {
                let job = sc.spawn(|| yt_audio(&s.vid, true, &pct).map(|_| ()));
                let mut shown = (u32::MAX, usize::MAX);
                while !job.is_finished() {
                    let p = pct.load(Ordering::Relaxed);
                    let more = {
                        let l = lock(&line);
                        l.waiting_asked().len() + l.waiting_rest().len()
                    };
                    if (p, more) != shown {
                        shown = (p, more);
                        let sub = match more {
                            0 => String::new(),
                            1 => "1 more waiting".to_string(),
                            n => format!("{} more waiting", n),
                        };
                        busy.say(&format!("Saving {}", name), &sub, p as i32);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                job.join().unwrap_or_else(|_| Err("the save stopped".to_string()))
            });
            let asked;
            {
                let mut l = lock(&line);
                l.now = None;
                asked = l.asked.iter().any(|x| x.vid == s.vid);
                l.asked.retain(|x| x.vid != s.vid);
                l.rest.retain(|x| x.vid != s.vid);
                match &r {
                    Ok(()) => fails = 0,
                    Err(e) => {
                        l.failed.insert(s.vid.clone());
                        fails += 1;
                        if fails >= GIVE_UP {
                            l.stalled = Some(e.clone());
                            l.running = false;
                        }
                    }
                }
            }
            let stop = fails >= GIVE_UP;
            let _ = tx.send(Msg::Saved(s.vid.clone(), asked, r));
            ctx.request_repaint();
            if stop {
                break;
            }
        }
        ctx.request_repaint();
    });
}
