//! Playing songs: getting a song's sound, the queue and shuffle, moving to a song, the next one fetched ahead,
//! the loop, speed and equalizer sent to the player, the sleep timer.

use super::*;

// ---------------------------------------------------------------- random
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new() -> Rng {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Rng(n ^ 0x9E37_79B9_7F4A_7C15)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

pub(crate) fn shuffle_vec<T>(v: &mut [T]) {
    let mut r = Rng::new();
    for i in (1..v.len()).rev() {
        let j = (r.next() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

/// `tracks` reordered randomly, with tracks[first] moved to the front.
pub(crate) fn shuffled_from(tracks: &[Track], first: usize) -> Vec<Track> {
    let mut rest: Vec<Track> = tracks.to_vec();
    if rest.is_empty() {
        return rest;
    }
    let f = rest.remove(first.min(rest.len() - 1));
    shuffle_vec(&mut rest);
    let mut v = Vec::with_capacity(rest.len() + 1);
    v.push(f);
    v.extend(rest);
    v
}

/// A list longer than this is asked about before all of it goes in the queue (an album or a playlist isn't).
pub(crate) const QUEUE_ASK_OVER: usize = 100;

/// A Tidal song just got (when someone else asked for it while it came, and it isn't stored: they take this), or
/// just failed (anyone asking again within `FAILED_SECS` gets the same answer, not a new ask of Tidal).
type Got = (i64, Instant, Result<Arc<Vec<u8>>, String>);
static RECENT: Mutex<Vec<Got>> = Mutex::new(Vec::new());
/// Songs asked for again while they came (their bytes are kept a moment for the ones waiting), and the last such ask
/// put in the log (once a song per half minute).
static WANTED_AGAIN: Mutex<Vec<i64>> = Mutex::new(Vec::new());
static SAID_AGAIN: Mutex<Option<(i64, Instant)>> = Mutex::new(None);
const RECENT_SECS: u64 = 20;
const FAILED_SECS: u64 = 10;

/// A Tidal song got or failed just now, for the ones asking again (`RECENT`).
fn recent(id: i64) -> Option<Result<Vec<u8>, String>> {
    let mut r = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    r.retain(|(_, at, got)| at.elapsed().as_secs() < if got.is_ok() { RECENT_SECS } else { FAILED_SECS });
    r.iter().find(|g| g.0 == id).map(|g| g.2.as_ref().map(|b| b.to_vec()).map_err(|e| e.clone()))
}

/// Audio bytes for a track: a file on this computer, from the local cache if it's stored,
/// a YouTube clip (downloaded once with yt-dlp), or otherwise downloaded from Tidal
/// (and then stored, unless caching is switched off). A Tidal song is fetched once however many ask for it at a
/// time: the others wait for it (and where they ask from goes in the log, to find what asked twice).
#[track_caller]
pub(crate) fn fetch_audio(api: &Api, id: i64, lossless: bool, keep: bool, src: Option<Src>) -> Result<Vec<u8>, String> {
    let from = std::panic::Location::caller();
    // (how far along, for the loading line)
    let _load = sources::Loading::new(id);
    match src {
        Some(Src::File(p)) => {
            // (a big video: its sound copy, made the first time)
            return crate::soundcopy::file_bytes(&p);
        }
        Some(Src::Yt(vid)) => {
            if let Some(b) = cache::get(id) {
                crate::api::log(&format!("youtube {}: playing from disk ({} bytes)", vid, b.len()));
                return Ok(b);
            }
            crate::api::guard()?;
            // (asked for twice at once - played while the saver fetches it - one download; the other waits and
            // takes the stored copy)
            let _one = cache::fetching(id);
            if let Some(b) = cache::get(id) {
                crate::api::log(&format!("youtube {}: playing from disk ({} bytes)", vid, b.len()));
                return Ok(b);
            }
            let t0 = Instant::now();
            let b = sources::yt_fetch(&vid)?;
            crate::api::log(&format!("youtube {}: {} bytes in {:.1} s", vid, b.len(), t0.elapsed().as_secs_f32()));
            if keep {
                if let Some(p) = cache::put(id, &b) {
                    crate::api::log(&format!("youtube {}: saved to {}", vid, p.display()));
                }
            }
            return Ok(b);
        }
        Some(Src::Dropbox(key)) => {
            // (kept in the song store once down, whatever that's set to: bringing it down again is slow, and saving it
            // to Files takes it from there)
            if let Some(b) = cache::get(id) {
                return Ok(b);
            }
            let _one = cache::fetching(id);
            if let Some(b) = cache::get(id) {
                return Ok(b);
            }
            let t0 = Instant::now();
            let b = crate::dropbox::fetch(&key)?;
            crate::api::log(&format!("dropbox song {}: {} bytes in {:.1} s", id, b.len(), t0.elapsed().as_secs_f32()));
            let _ = cache::put(id, &b);
            return Ok(b);
        }
        None => {}
    }
    if let Some(b) = cache::get(id) {
        crate::api::log(&format!("track {}: playing from disk ({} bytes)", id, b.len()));
        return Ok(b);
    }
    // (asked for again while it comes: this waits for that one, and takes its copy or its answer)
    if cache::is_fetching(id) {
        let mut w = WANTED_AGAIN.lock().unwrap_or_else(|e| e.into_inner());
        if !w.contains(&id) {
            w.push(id);
        }
        drop(w);
        let mut said = SAID_AGAIN.lock().unwrap_or_else(|e| e.into_inner());
        if !said.is_some_and(|(i, at)| i == id && at.elapsed().as_secs() < 30) {
            *said = Some((id, Instant::now()));
            crate::api::log(&format!("track {}: asked for again while it comes (from {}:{})", id, from.file(), from.line()));
        }
    }
    let _one = cache::fetching(id);
    if let Some(b) = cache::get(id) {
        return Ok(b);
    }
    if let Some(r) = recent(id) {
        return r;
    }
    let r = api.stream_url(id, lossless).and_then(|u| {
        let (done, total) = sources::load_counters();
        api.fetch_counted(&u, &done, &total)
    });
    {
        // (kept a moment for the ones waiting: its bytes only when someone is, and it won't be stored)
        let again = {
            let mut w = WANTED_AGAIN.lock().unwrap_or_else(|e| e.into_inner());
            let had = w.contains(&id);
            w.retain(|x| *x != id);
            had
        };
        let mut rc = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        rc.retain(|g| g.0 != id);
        match &r {
            Err(e) => rc.push((id, Instant::now(), Err(e.clone()))),
            Ok(b) if again && !keep => rc.push((id, Instant::now(), Ok(Arc::new(b.clone())))),
            Ok(_) => {}
        }
    }
    let b = r?;
    if keep {
        match cache::put(id, &b) {
            Some(p) => crate::api::log(&format!("track {}: saved to {}", id, p.display())),
            None => crate::api::log(&format!("track {}: could not save to {}", id, cache::dir().display())),
        }
    }
    Ok(b)
}

impl App {
    pub(crate) fn apply_eq(&self) {
        self.player.eq.set(self.eq_gains, self.eq_pre, self.eq_on);
    }

    /// Fade out and stop when the sleep timer runs out.
    pub(crate) fn sleep_tick(&mut self) {
        let Some(at) = self.sleep_at else { return };
        let now = Instant::now();
        if now >= at {
            self.sleep_at = None;
            self.sleep_mins = 0;
            self.apply(Action::StopBtn);
            self.player.send(Cmd::Volume(self.volume * self.volume));
            self.set_note("SLEEP TIMER DONE. GOOD NIGHT");
        } else {
            let rem = (at - now).as_secs_f32();
            if rem < 20.0 {
                self.player.send(Cmd::Volume(self.volume * self.volume * (rem / 20.0)));
            }
        }
    }

    /// Push loop / speed state to the audio thread and remember the loop for this track.
    pub(crate) fn sync_loop(&mut self) {
        let both = self.loop_a.zip(self.loop_b);
        let on = self.practice && self.loop_on && both.is_some();
        let (a, b) = both.unwrap_or((0.0, 0.0));
        self.player.ctl.set_loop(on, a, b);
        self.player.ctl.set_speed(self.speed);
        self.player.ctl.set_semis(if self.practice { self.semis } else { 0 });
        self.player.ctl.set_chan(if self.practice { self.chan } else { 0 });
        self.player.ctl.set_balance(self.balance);
        self.player.ctl.set_count_in(if self.practice { self.count_in } else { 0 }, self.bpm as f32);
        // the loop is remembered for the song (not for the tour's demo song)
        if let (Some((id, i)), Some(t), Some((a, b))) = (self.loop_saved, self.cur_track(), both) {
            if t.id == id {
                if let Some(s) = self.store.sections.get_mut(&id).and_then(|l| l.get_mut(i)) {
                    if (s.a - a).abs() > 0.001 || (s.b - b).abs() > 0.001 {
                        s.a = a;
                        s.b = b;
                        self.store_dirty = true;
                    }
                }
            }
        }
        if let Some(t) = self.cur_track().filter(|t| !self.is_demo(t.id)) {
            let before = self.loops.get(&t.id).copied();
            match both {
                Some(ab) => {
                    self.loops.insert(t.id, ab);
                }
                None => {
                    self.loops.remove(&t.id);
                }
            }
            // (saved only when it changed: this runs at every song's start)
            if self.loops.get(&t.id).copied() != before {
                self.dirty = true;
            }
        }
    }

    pub(crate) fn track_len(&self) -> f32 {
        self.cur_track().map(|t| t.duration).unwrap_or(0.0)
    }

    // ------------------------------------------------------------ playback
    pub(crate) fn set_kbps(&mut self, bytes: usize) {
        let dur = self.cur_track().map(|t| t.duration).unwrap_or(0.0);
        self.kbps = if dur > 1.0 { (bytes as f32 * 8.0 / 1000.0 / dur) as u32 } else { 0 };
    }

    /// The songs you queued by hand (PLAY NEXT / ADD TO QUEUE) still ahead of the one playing, in their order, for a
    /// new list to carry on with (all but `starting`, the song the new list begins with); the rest of your queued
    /// copies are forgotten with the old list.
    pub(crate) fn queued_ahead(&mut self, starting: i64) -> Vec<Track> {
        let from = self.cur.map_or(0, |c| c + 1);
        let kept: Vec<Track> = self
            .queue
            .iter()
            .skip(from)
            .filter(|t| t.qid != 0 && self.q_added.contains(&t.qid) && t.id != starting)
            .cloned()
            .collect();
        self.q_added.retain(|q| kept.iter().any(|t| t.qid == *q));
        kept
    }

    /// On to song `i` because the one playing finished or was skipped (NEXT): a queued copy that was playing leaves
    /// the queue. Any other way of picking a song (clicking around in the playlist) leaves the queue as it is.
    pub(crate) fn advance_to(&mut self, i: usize) {
        self.advancing = true;
        self.play_index(i);
        self.advancing = false;
    }

    pub(crate) fn play_index(&mut self, mut i: usize) {
        // (the song before, if it's still coming in)
        let before = self.cur_track().map(|p| p.id).filter(|_| self.buffering);
        // the next song in line (not a jump): one fewer of your queued songs ahead
        let next_in_line = self.cur.is_some_and(|c| i == c + 1);
        if let Some(c) = self.cur.filter(|c| i > *c && self.q_drop && self.advancing) {
            if let Some(q) = self.queue.get(c).map(|t| t.qid).filter(|q| *q != 0 && self.q_added.remove(q)) {
                Arc::make_mut(&mut self.queue).remove(c);
                if let Some(o) = self.orig_queue.as_mut() {
                    if let Some(k) = o.iter().position(|t| t.qid == q) {
                        o.remove(k);
                    }
                }
                i -= 1;
            }
        }
        let Some(t) = self.queue.get(i).cloned() else { return };
        // a song Tidal can't stream any more, with no copy here: on to the next one
        if self.cant_play(&t) {
            crate::api::log(&format!("play: '{}' - '{}' is no longer on Tidal, with no copy here: passed over", t.artist, t.title));
            if let Some(k) = (i + 1..self.queue.len()).find(|&k| !self.cant_play(&self.queue[k])) {
                self.play_index(k);
            } else {
                self.set_note("NO LONGER AVAILABLE ON TIDAL");
            }
            return;
        }
        // a file of yours that was deleted or moved: out of the lists, and on to the next song
        if let Some(Src::File(p)) = self.srcmap.get(&t.id) {
            if !p.exists() {
                let name = format!("{} - {}", t.artist, t.title);
                // a song on your other computer's disk (it came in the sync): not gone, just not on this one
                if sync::linked() && !self.store.files.iter().any(|e| e.id == t.id) {
                    // played from there, or copied here, or asked which
                    let there = p.to_string_lossy().into_owned();
                    self.song_elsewhere(&t, there);
                    return;
                }
                self.apply(Action::FileGone(t.id));
                self.set_note(&format!("FILE MISSING, REMOVED: {}", name.to_uppercase()));
                if i < self.queue.len() {
                    self.play_index(i);
                }
                return;
            }
        }
        self.q_manual = if next_in_line { self.q_manual.saturating_sub(1) } else { 0 };
        // (the one before was waiting on YouTube - turned away, asked again after a while: no more asking for it, as
        // each ask can keep YouTube's check up longer)
        if let Some(b) = before.filter(|b| *b != t.id && matches!(self.src_of(*b), Some(Src::Yt(_)))) {
            sources::stop_load(b);
        }
        self.cur = Some(i);
        self.on_track_change(&t);
        self.q_scroll = true;
        self.play_gen += 1;
        let g = self.play_gen;
        // (a crossfade into the song downloaded ahead: the one playing isn't stopped, it fades out)
        let fade = std::mem::take(&mut self.fade_next);
        let fading = fade > 0.0 && self.prefetched.as_ref().is_some_and(|p| p.0 == t.id);
        // (it followed the last one with no gap: it's playing already)
        let followed = std::mem::take(&mut self.gapless_next) && self.prefetched.as_ref().is_some_and(|p| p.0 == t.id);
        self.armed = 0;
        if !fading && !followed {
            self.player.send(Cmd::Stop);
        }
        self.status.clear();
        self.stopped = false;
        self.paused = false;
        self.audio_err_shown = false;
        crate::api::log(&format!("play: '{}' - '{}' (lossless: {})", t.artist, t.title, self.prefer_lossless));
        // kept for RECENT (the same song again moves to the top)
        if !self.is_demo(t.id) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if !matches!(self.srcmap.get(&t.id), Some(Src::File(_))) && !self.is_demo(t.id) {
                // (its stored copy is named by number only: its details go into the file's tags)
                cache::know(std::slice::from_ref(&t));
            }
            let v = self.version_of(&t);
            self.store.recent.retain(|(r, _)| r.id != t.id);
            self.store.recent.insert(0, (v, now));
            self.store.recent.truncate(500);
            self.store_dirty = true;
        }

        if let Some((id, bytes)) = self.prefetched.take() {
            if id == t.id {
                let n = bytes.len();
                self.measure_unknown(id, &bytes);
                self.start_wave(id, &bytes);
                self.start_meta(id, &bytes);
                self.start_beats(id, &bytes);
                if !followed {
                    self.player.send(if fading { Cmd::PlayFade(bytes, fade) } else { Cmd::Play(bytes) });
                }
                self.after_play();
                self.set_kbps(n);
                self.buffering = false;
                self.prefetch_next(id);
                return;
            }
        }
        self.buffering = true;
        let lossless = self.prefer_lossless;
        let src = self.src_of(t.id);
        // (a song gone from Tidal that plays from your copy keeps it, so it plays at once from then on; a clip of
        // yours is always kept)
        let keep = self.keeps(t.id);
        // (a YouTube song not saved here comes down whole before it plays)
        if matches!(src, Some(Src::Yt(_))) && !cache::has(t.id) {
            self.set_note("GETTING THE SONG FROM YOUTUBE...");
        }
        if matches!(src, Some(Src::Dropbox(_))) && !cache::has(t.id) {
            self.set_note("GETTING THE SONG FROM DROPBOX...");
        }
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = fetch_audio(&api, t.id, lossless, keep, src);
            let _ = match r {
                Ok(b) => tx.send(Msg::Audio(g, t.id, b)),
                Err(e) => tx.send(Msg::PlayErr(g, e)),
            };
            ctx.request_repaint();
        });
    }

    pub(crate) fn next_index(&self) -> Option<usize> {
        let cur = self.cur?;
        let n = self.queue.len();
        if n == 0 {
            return None;
        }
        if cur + 1 < n {
            Some(cur + 1)
        } else if self.repeat == Repeat::All {
            Some(0)
        } else {
            None
        }
    }

    pub(crate) fn prefetch_next(&mut self, _playing_id: i64) {
        if self.repeat == Repeat::One {
            return;
        }
        let Some(cur) = self.cur else { return };
        let Some(next) = self.queue.get(cur + 1) else { return };
        if self.prefetching == next.id || self.prefetched.as_ref().map(|p| p.0) == Some(next.id) {
            return;
        }
        self.prefetching = next.id;
        let id = next.id;
        let lossless = self.prefer_lossless;
        let keep = self.keeps(id);
        let src = self.src_of(id);
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Ok(b) = fetch_audio(&api, id, lossless, keep, src) {
                let _ = tx.send(Msg::Prefetched(id, b));
                ctx.request_repaint();
            }
        });
    }

    /// The queue order changed: forget the old prefetch and fetch the new "next" track.
    pub(crate) fn refresh_prefetch(&mut self) {
        // (the song after this one unchanged: the one fetched, or being fetched, ahead stays - fetching it again each
        // time the queue is touched asked Tidal for one song over and over)
        let next = self.cur.and_then(|c| self.queue.get(c + 1)).map(|t| t.id);
        if next.is_some_and(|n| self.prefetching == n || self.prefetched.as_ref().is_some_and(|p| p.0 == n)) {
            return;
        }
        self.prefetched = None;
        self.prefetching = 0;
        if self.cur.is_some() && !self.stopped && !self.buffering {
            self.prefetch_next(0);
        }
    }

    pub(crate) fn pos(&self) -> f32 {
        self.player.shared.lock().unwrap().pos
    }

    /// Where a song plays from when it isn't Tidal's stream: your files, YouTube and SoundCloud, or for a song gone
    /// from Tidal the copy of yours it plays from (`Store.my_copies`) while that isn't saved on this computer yet
    pub(crate) fn src_of(&self, id: i64) -> Option<Src> {
        if let Some(s) = self.srcmap.get(&id) {
            return Some(s.clone());
        }
        if cache::has(id) {
            return None;
        }
        let v = self.store.my_copies.get(&id)?;
        match v.kind.as_str() {
            "file" => {
                // (a file: here, or copied here from the other computer)
                let p = match crate::peer_files::copy_of(&self.store.copied, v) {
                    Some(here) if !std::path::Path::new(&v.src).exists() => PathBuf::from(here),
                    _ => PathBuf::from(&v.src),
                };
                p.exists().then_some(Src::File(p))
            }
            "dbx" => Some(Src::Dropbox(v.src.clone())),
            _ => (!v.src.is_empty()).then(|| Src::Yt(v.src.clone())),
        }
    }

    /// A song that can't play on this computer: gone from Tidal, with no copy saved here and none of yours to fetch.
    pub(crate) fn cant_play(&self, t: &Track) -> bool {
        t.gone && !cache::has(t.id) && self.src_of(t.id).is_none()
    }

    pub(crate) fn cur_track(&self) -> Option<Track> {
        self.cur.and_then(|i| self.queue.get(i).cloned())
    }

    pub(crate) fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if on {
            let orig: Vec<Track> = (*self.queue).clone();
            let new = match self.cur {
                Some(c) if c < orig.len() => {
                    self.cur = Some(0);
                    shuffled_from(&orig, c)
                }
                _ => {
                    let mut v = orig.clone();
                    shuffle_vec(&mut v);
                    v
                }
            };
            self.orig_queue = Some(orig);
            self.queue = Arc::new(new);
        } else if let Some(orig) = self.orig_queue.take() {
            let cur_id = self.cur_track().map(|t| t.id);
            let pos = cur_id.and_then(|id| orig.iter().position(|t| t.id == id));
            self.queue = Arc::new(orig);
            if self.cur.is_some() {
                self.cur = Some(pos.unwrap_or(0));
            }
        }
        self.q_scroll = true;
        self.refresh_prefetch();
    }

    /// The opening sound, as set in Preferences.
    pub(crate) fn play_intro(&self) {
        let file = match self.intro {
            0 => return,
            2 => self.intro_file.clone(),
            _ => None,
        };
        intro::play(file, self.intro_sound as usize, self.out_device.clone(), (self.volume * self.volume).max(0.15));
    }
}
