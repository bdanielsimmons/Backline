//! Signing in to Tidal and loading pages: the library (all of it, in the background), playlists, lyrics.

use super::*;

impl App {
    pub(crate) fn sync_library_like(&mut self, t: &Track, like: bool) {
        let f = |p: &mut Arc<Page>| {
            if p.library {
                let pg = Arc::make_mut(p);
                if like {
                    if !pg.tracks.iter().any(|x| x.id == t.id) {
                        pg.tracks.insert(0, t.clone());
                        pg.total += 1;
                    }
                } else {
                    pg.tracks.retain(|x| x.id != t.id);
                    pg.total = pg.total.saturating_sub(1);
                }
            }
        };
        if let Some(p) = self.page.as_mut() {
            f(p);
        }
        // the saved copy of your library too, unless it is the page on show (already done)
        if let Some(l) = self.lib_page.as_mut() {
            if !self.page.as_ref().is_some_and(|p| Arc::ptr_eq(p, l)) {
                f(l);
            }
        }
        for b in self.back.iter_mut() {
            f(b);
        }
    }

    /// The name of the page these songs are the songs of (a radio, a mix, an album); empty when they're not.
    pub(crate) fn list_name(&self, tracks: &[Track]) -> String {
        match &self.page {
            Some(p) if !p.library && p.tracks.len() == tracks.len() && p.tracks.iter().zip(tracks).all(|(a, b)| a.id == b.id) => {
                p.title.clone()
            }
            _ => String::new(),
        }
    }

    /// Keep what the menus know of your Tidal playlists in step, and fetch them when a menu asked for them.
    pub(crate) fn sync_pl_menu(&mut self) {
        let tidal_on = self.api.has_token() && !self.offline;
        let want = PL_MENU.with(|m| {
            let mut m = m.borrow_mut();
            if m.tidal != self.tidal_lists {
                m.tidal = self.tidal_lists.clone();
            }
            m.tidal_on = tidal_on;
            std::mem::take(&mut m.want_tidal)
        });
        if want && tidal_on {
            self.load_tidal_lists();
        }
        let sound = self.sound.as_ref().map(|(id, _, names, at)| (*id, names.clone(), *at));
        crate::tracks::SOUND_MENU.with(|m| {
            if *m.borrow() != sound {
                *m.borrow_mut() = sound;
            }
        });
        // (and the songs your other computer may copy from this one, and the playlists your phone may)
        self.share_files();
        self.share_lists();
    }

    /// Fetch your own Tidal playlists in the background (once; they're kept till something changes them).
    pub(crate) fn load_tidal_lists(&mut self) {
        if self.tidal_lists.is_some() || self.tidal_lists_busy {
            return;
        }
        self.tidal_lists_busy = true;
        self.bg(move |api| Msg::TidalLists(api.own_playlists()));
    }

    // ------------------------------------------------------------- loading
    /// Work done away from the frame: `f` runs on a thread of its own, with the API at hand, and the message it makes
    /// comes back (the window woken for it).
    /// A song's length, measured from its sound: into every saved copy of it (its clip, a tune's recording, a list,
    /// a playlist, the recently played) and the queue.
    pub(crate) fn set_length(&mut self, id: i64, secs: f32) {
        if secs <= 0.0 {
            return;
        }
        let s = &mut self.store;
        let clips = s.yt.iter_mut().chain(s.hearts.iter_mut()).chain(s.files.iter_mut()).chain(s.sc.iter_mut());
        for e in clips.chain(s.lists.iter_mut().flat_map(|l| l.items.iter_mut())).filter(|e| e.id == id) {
            e.dur = secs;
        }
        let saved =
            s.tunes.iter_mut().flat_map(|t| t.versions.iter_mut()).chain(s.playlists.iter_mut().flat_map(|p| p.items.iter_mut()));
        let more = s.recent.iter_mut().map(|r| &mut r.0).chain(s.songs.get_mut(&id)).chain(s.my_copies.get_mut(&id));
        for v in saved.chain(more).filter(|v| v.id == id) {
            v.dur = secs;
        }
        if self.queue.iter().any(|t| t.id == id) {
            for t in Arc::make_mut(&mut self.queue).iter_mut().filter(|t| t.id == id) {
                t.duration = secs;
            }
        }
        self.store_dirty = true;
    }

    /// A song starting whose length isn't known yet (a Dropbox file played before it's saved, a clip that came
    /// without one): read from its sound, so the time shows, it can be scrubbed and looped.
    pub(crate) fn measure_unknown(&self, id: i64, bytes: &[u8]) {
        if self.cur_track().is_some_and(|t| t.id == id && t.duration <= 0.0) {
            let b = bytes.to_vec();
            self.bg(move |_| Msg::ClipLen(id, crate::sources::bytes_duration(b)));
        }
    }

    /// Once, at start: the songs saved without a length (a tune's recording added before its clip was measured, say):
    /// given their clip's, or measured from their sound when it's here.
    pub(crate) fn measure_lengths(&mut self) {
        let s = &self.store;
        let clips = || {
            s.yt.iter()
                .chain(s.hearts.iter())
                .chain(s.files.iter())
                .chain(s.sc.iter())
                .chain(s.lists.iter().flat_map(|l| l.items.iter()))
        };
        let known: std::collections::HashMap<i64, f32> = clips().filter(|e| e.dur > 0.0).map(|e| (e.id, e.dur)).collect();
        let saved = s.tunes.iter().flat_map(|t| t.versions.iter()).chain(s.playlists.iter().flat_map(|p| p.items.iter()));
        let mut ids: Vec<i64> =
            saved.filter(|v| v.dur <= 0.0).map(|v| v.id).chain(clips().filter(|e| e.dur <= 0.0).map(|e| e.id)).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut far = Vec::new();
        for id in ids {
            match known.get(&id) {
                Some(&d) => self.set_length(id, d),
                None if cache::has(id) => far.push(id),
                None => {}
            }
        }
        if far.is_empty() {
            return;
        }
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            for id in far {
                if let Some(p) = cache::file_of(id) {
                    let _ = tx.send(Msg::ClipLen(id, crate::sources::probe_duration(&p)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn bg(&self, f: impl FnOnce(&Api) -> Msg + Send + 'static) {
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f(&api));
            ctx.request_repaint();
        });
    }

    pub(crate) fn load(&mut self, push: bool, f: impl FnOnce(&Api) -> Result<Page, String> + Send + 'static) {
        self.loading = true;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = match f(&api) {
                Ok(p) => tx.send(Msg::Page(p, push)),
                Err(e) => tx.send(Msg::Err(e)),
            };
            ctx.request_repaint();
        });
    }

    /// Look the library over, quietly, when it was loaded or looked at more than a few minutes ago: what changed on
    /// your phone or the web (a song liked, a playlist made) comes in without reloading anything. Called on coming back
    /// to the window and on opening the library or one of its tabs; never on a timer.
    pub(crate) fn library_look(&mut self) {
        const STALE: Duration = Duration::from_secs(180);
        let stale = self.lib_at.is_some_and(|t| t.elapsed() > STALE);
        if !stale || self.lib_looking || self.lib_page.is_none() || self.auth != Auth::In || self.offline || self.net_down {
            return;
        }
        if self.tour_play.is_some() || tour::demo_kind().is_some() {
            return;
        }
        self.lib_looking = true;
        self.lib_at = Some(Instant::now());
        self.bg(move |api| Msg::LibraryHead(api.library_head()));
    }

    /// What the look found, put in every copy of the library page (shown, kept, back, forward) without a reload: the
    /// lists as they are now, and the songs liked since at the top. Songs taken out elsewhere (fewer than it adds up
    /// to) read the whole library again, in the background.
    pub(crate) fn library_merge(&mut self, newest: Vec<Track>, total: usize, rows: Vec<(String, Vec<Card>)>) {
        let Some(lib) = self.lib_page.clone() else { return };
        let Some((songs, added)) = liked_top(&lib.tracks, lib.total.max(lib.tracks.len()), &newest, total) else {
            crate::api::log(&format!("library changed elsewhere ({} now, had {}): reading it again", total, lib.total));
            self.load_quietly();
            return;
        };
        // (the songs in the same order as before: nothing to change there)
        let same_order = songs.len() == lib.tracks.len() && songs.iter().zip(lib.tracks.iter()).all(|(a, b)| a.id == b.id);
        let lists_same = rows.iter().all(|(n, c)| lib.rows.iter().any(|(m, d)| m == n && d.len() == c.len() && d.iter().zip(c).all(|(a, b)| a.id == b.id && a.title == b.title)));
        if same_order && lists_same && rows.len() == lib.rows.iter().filter(|r| r.0 != api::NEW_FROM_FOLLOWED).count() {
            return;
        }
        crate::api::log(&format!(
            "library changed elsewhere: {} new song(s){}, lists {}",
            added,
            if same_order || added > 0 { "" } else { ", some moved up" },
            if lists_same { "the same" } else { "changed" }
        ));
        self.liked.extend(newest.iter().map(|t| t.id));
        let songs = Arc::new(songs);
        let pages = self.page.iter_mut().chain(self.lib_page.iter_mut()).chain(self.back.iter_mut()).chain(self.fwd.iter_mut());
        for p in pages.filter(|p| p.library) {
            let pg = Arc::make_mut(p);
            if !same_order {
                pg.tracks = songs.as_ref().clone();
                pg.total = total;
            }
            // the lists as they are now (NEW FROM ARTISTS YOU FOLLOW stays as it was)
            let followed: Vec<(String, Vec<Card>)> = pg.rows.drain(..).filter(|r| r.0 == api::NEW_FROM_FOLLOWED).collect();
            pg.rows = rows.clone();
            pg.rows.extend(followed);
        }
        // (the playlists the menus offer are read again when next wanted)
        self.tidal_lists = None;
    }

    /// The whole library read again in the background, put in place of the old one once it's all in (no reload to
    /// see, no counting up again).
    pub(crate) fn load_quietly(&mut self) {
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        self.lib_looking = true;
        std::thread::spawn(move || {
            let r = api.library().map(|mut p| {
                while p.tracks.len() < p.total {
                    match api.fav_tracks(p.tracks.len()) {
                        Ok((t, _, raw)) if raw > 0 => p.tracks.extend(t),
                        _ => break,
                    }
                }
                p
            });
            if let Ok(p) = r {
                let _ = tx.send(Msg::LibraryWhole(p));
                ctx.request_repaint();
            }
        });
    }

    /// Fetch the rest of the liked songs in the background (the first 100 arrive with the page).
    pub(crate) fn spawn_more_tracks(&self, start: usize, total: usize, gen: u64) {
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        LIB_LOAD.store(if start < total { 0 } else { 1 }, Ordering::Relaxed);
        std::thread::spawn(move || {
            let mut off = start;
            let mut ok = true;
            while off < total {
                match api.fav_tracks(off) {
                    Ok((t, _total, raw)) => {
                        if raw == 0 {
                            break;
                        }
                        off += raw;
                        let _ = tx.send(Msg::MoreTracks(gen, t));
                        ctx.request_repaint();
                    }
                    Err(e) => {
                        crate::api::log(&format!("liked songs: stopped at {} ({})", off, e));
                        ok = false;
                        break;
                    }
                }
            }
            let _ = tx.send(Msg::MoreTracksDone(gen, ok));
            ctx.request_repaint();
        });
    }

    pub(crate) fn fetch_lyrics(&mut self, id: i64) {
        // only Tidal has lyrics: a file, YouTube or SoundCloud song simply has none (no asking)
        if id <= 0 {
            self.lyrics = Some(Lyrics { id, status: 2, lines: Vec::new(), synced: false });
            return;
        }
        self.lyrics = Some(Lyrics { id, status: 0, lines: Vec::new(), synced: false });
        self.lyric_scroll = 0.0;
        self.bg(move |api| {
            let r = api.lyrics(id);
            Msg::Lyrics(id, r)
        });
    }

    pub(crate) fn after_login(&mut self) {
        if self.net_down {
            self.net_down = false;
            self.images.retry_failed();
            self.set_note("BACK ONLINE");
        }
        self.auth = Auth::In;
        self.offline = false;
        self.dirty = true;
        self.login_code = None;
        self.back.clear();
        self.fwd.clear();
        crate::api::log("logged in; loading library");
        self.load(false, |a| a.library());
    }

    pub(crate) fn start_login(&mut self) {
        self.auth = Auth::LoggingIn;
        self.login_err.clear();
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            match api.start_login() {
                Ok(dc) => {
                    let _ = webbrowser::open(&dc.url);
                    let _ = tx.send(Msg::Code(dc.user_code.clone(), dc.url.clone()));
                    ctx.request_repaint();
                    match api.finish_login(&dc) {
                        Ok(()) => {
                            let _ = api.refresh_info();
                            let _ = tx.send(Msg::LoggedIn);
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::NeedLogin(e));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(Msg::NeedLogin(e));
                }
            }
            ctx.request_repaint();
        });
    }
}
