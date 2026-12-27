//! What comes back from the work done in the background (`Msg`: pages and songs loaded, pictures, sound files
//! ready, sync, charts found...), taken in once a frame: `drain` (the player and the library) hands the rest to
//! `drain_extra` (practice, files, tunes).

use super::*;
use crate::store::Version;

// ------------------------------------------------------------------ messages
pub(crate) enum Msg {
    /// an album's or playlist's songs, fetched to queue them: (its name, the songs, next or at the end)
    CardTracks(String, Result<Vec<Track>, String>, bool),
    /// LISTENING: a record's songs found ("artist - album"), to play
    RecordFound(String, Result<Vec<Track>, String>),
    Code(String, String),
    LoggedIn,
    NeedLogin(String),
    /// Tidal couldn't be reached at all (no internet): carry on with what is on this computer
    NoInternet,
    /// transcriptions brought in: the names, or what went wrong
    CmImported(Result<Vec<String>, String>),
    Page(Page, bool),
    /// an artist followed or unfollowed (their id, followed now?, how it went)
    Followed(String, bool, Result<(), String>),
    /// an album or playlist saved to (true) or removed from your Tidal albums / playlists
    CardSaved(Card, bool, Result<(), String>),
    MoreTracks(u64, Vec<Track>),
    /// the quick look at the library: its newest liked songs, how many in all, and its lists (or why not)
    LibraryHead(Result<(Vec<Track>, usize, Vec<(String, Vec<Card>)>), String>),
    /// the whole library, read again quietly
    LibraryWhole(Page),
    /// all of them read (true), or the reading stopped (false)
    MoreTracksDone(u64, bool),
    Err(String),
    Audio(u64, i64, Vec<u8>),
    PlayErr(u64, String),
    Prefetched(i64, Vec<u8>),
    Img(String, Option<egui::ColorImage>),
    /// CHOOSE A COVER: the pictures found online for a song, and whether its file has one of its own
    CoverMatches(i64, Vec<String>, bool),
    /// a cover chosen (or written into a file): what to say, or what went wrong
    CoverDone(Result<String, String>),
    Lyrics(i64, Result<(Vec<(f32, String)>, bool), String>),
    Media(u8),
    LikeFailed(i64, bool, String),
    /// a song found and liked on Tidal for you (BACKLINE_TIDAL_LIKE): into My Tracks
    LikedOnTidal(Track),
    /// release notes for the WHAT'S NEW panel: (tag, notes), newest first
    News(Result<Vec<(String, String)>, String>),
    /// the sound outputs changed (something plugged in or out, a Bluetooth device connected or gone): the default
    /// one, all of them, and the Bluetooth ones
    Outputs(String, Vec<String>, Vec<String>),
    /// a share file written (where), or read (its contents)
    ShareSaved(Result<String, String>),
    ShareIn(Result<store::Share, String>),
    /// a pack read (to tick what to bring in), and one saved (where)
    PackIn(Result<pack::Opened, String>),
    PackSaved(Result<String, String>),
    /// SYNC: files that came from your other computer (read them again), and library parts (put them in)
    SyncFiles(Vec<String>),
    SyncLibrary(Vec<(String, serde_json::Value)>),
    /// loops and bookmarks made, renamed or removed on your phone, for songs in the playlists it copied
    PhoneMarks(Vec<sync::PhoneMarks>),
    /// links shared to Backline on your phone, to add
    PhoneLinks(Vec<String>),
    /// your own Tidal playlists, for adding to: (id, name)
    TidalLists(Result<Vec<(String, String)>, String>),
    /// a song put in a Tidal playlist: what to say
    TidalListDone(Result<String, String>),
    /// a song taken out of one of your Tidal playlists: (the playlist, the song, its nth time there), or why not
    TidalListRemoved(String, i64, usize, Result<(), String>),
    /// a new playlist made on your Tidal account (what to say), shown once the library is loaded again
    TidalListMade(Result<String, String>),
    /// a playlist link being read: how far it's got; then what it found (or why not)
    PlaylistImportStep(String),
    PlaylistImported(Result<playlist_link::Imported, String>),
    /// your playlists from Apple's Music app, brought in (or why not)
    MusicImported(Result<Vec<music_app::Brought>, String>),
    /// one of your Tidal playlists renamed: (its id, the new name), or why not
    TidalListRenamed(String, String, Result<(), String>),
    /// a song is in that Tidal playlist already: (its id, its name, the song), to ask before adding it again
    TidalListDupe(String, String, Track),
    /// the other computer's song files (or why not); a song copied from it (or why not); the copying done (how many)
    PeerFiles(Result<Vec<sync::Shared>, String>),
    Copied(peer_files::Job, Result<PathBuf, String>),
    CopyEnd(usize),
    /// files / folders chosen or dropped: the audio found (and the folders to watch)
    /// files added: the songs, the folders, and playlist files read (their name and songs)
    Added(crate::files::Scanned),
    /// A song's sound tracks as it starts (`decode::sound_tracks`): its file's fingerprint, their names, the one
    /// playing.
    SoundTracks(i64, Option<(u64, Vec<String>, usize)>),
    /// Dropbox: signed in, a link looked up, files brought down (`dropbox_ui`)
    Dbx(crate::dropbox_ui::DbxMsg),
    /// a rescan of the watched folders
    Scanned(Vec<store::Ext>),
    YtAdded(Result<store::Ext, String>),
    /// A post read for SOCIAL's page (0 Instagram, 1 TikTok, 2 Facebook).
    SocAdded(u8, Result<store::Ext, String>),
    /// A clip's length, measured once its sound is in (its site didn't say).
    ClipLen(i64, f32),
    /// A YouTube video just added whose sound couldn't be got (its title, why).
    YtNoSound(String, String),
    /// a YouTube search's videos (what was searched)
    YtFound(String, Result<Vec<store::Ext>, String>),
    YtTool(Result<PathBuf, String>),
    Sc(Result<Vec<store::Ext>, String>),
    ScSets(Result<Vec<(String, String)>, String>),
    UpdateFound(Result<Option<update::Info>, String>),
    /// a click in the macOS menu bar
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Menu(String),
    Tuning(i64, Result<Option<(i32, f32)>, String>),
    UpdateStaged(Result<(), String>),
    YtList(String, Result<(String, Vec<store::Ext>), String>),
    ScMeta(store::Ext),
    Wave(i64, Option<Vec<u8>>),
    /// The waveform's fine outline (`sources::wave_data`), for zooming in.
    WaveFine(i64, Vec<[i8; 2]>, Vec<u8>),
    /// The note view's map for a song and the stems it was made from (0: the whole song).
    Notes(i64, u8, Option<notes::NoteMap>),
    Exported(Result<String, String>),
    /// EXPORT's new folder, picked
    ExportDir(std::path::PathBuf),
    /// a folder picked for saved songs (None: the usual one)
    SongsDir(Option<std::path::PathBuf>),
    /// the saved songs moved: (moved, couldn't be) or what went wrong
    SongsMoved(Result<(usize, usize), String>),
    /// LOOK UP result: tune name, who wrote it, other versions found on Tidal
    /// A tune looked up: who wrote it, and recordings (from Tidal, or YouTube without it: those come with their links).
    Lookup(String, Result<sources::Work, String>, Vec<(Track, u32)>, Vec<store::Ext>),
    /// who wrote a tune and when, looked up on its own when the tune is opened
    TuneDetails(String, Result<sources::Work, String>),
    Chart(String, Result<(String, String, String), (String, Vec<String>)>),
    Live(String, Result<(String, String, String), (String, Vec<String>)>),
    Beats(i64, Option<band::BeatInfo>),
    /// the beat worked out in the background as a song starts (kept for FIND BEAT)
    BeatsBg(i64, Option<band::BeatInfo>),
    /// tempo / key detected from a track's audio
    Meta(i64, meta::Info),
    /// Winamp skins found (the list, whether they add to what is shown)
    WaList(Result<Vec<winamp::WaSkin>, String>, bool),
    /// a Winamp skin fetched and turned into colours
    WaSkin(Result<(winamp::WaSkin, skin::Pal, winamp::Art), String>),
    /// Now Playing's blurred cover made (the cover's address, the picture)
    NpBlur(String, egui::ColorImage),
    /// Studio's cover printed in ink (which cover and screen, the picture)
    StudioDither(&'static str, String, egui::ColorImage),
    /// a playlist's original read again: (its place, its link, quiet, what's new there)
    PlaylistUpdated(usize, String, bool, Result<playlist_link::Imported, String>),
    /// Ambient Color worked out from a cover (its address): the colours and the look made in them
    Ambient(String, skin::CustomLook, [Color32; 4], Result<(winamp::WaSkin, skin::Pal, winamp::Art), String>),
    /// a free playlist font fetched
    FontReady(Result<Vec<u8>, String>),
    /// the file picked for the opening sound
    IntroFile(Option<String>),
    /// the tour's song, fetched
    TourSong(Result<std::path::PathBuf, String>),
    /// the backing track was saved (its path) or not
    BandSaved(Result<String, String>),
    /// a file's own tags were written (or why not)
    TagsSaved(Result<String, String>),
    /// a track's credits: (role, names)
    Credits(Result<Vec<(String, String)>, String>),
    /// Tidal's credits for Hardware's CREDITS screen (the song's id)
    HwCredits(i64, Result<Vec<(String, String)>, String>),
    /// stem separation finished for this track id
    Stems(#[allow(dead_code)] i64, Result<(), String>),
    /// the stem tool (runtime + model) finished downloading
    StemTool(Result<(), String>),
}

impl App {
    pub(crate) fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Code(c, u) => self.login_code = Some((c, u)),
                Msg::LoggedIn => self.after_login(),
                Msg::NeedLogin(e) => {
                    self.auth = Auth::LoggedOut;
                    self.login_err = if crate::api::no_internet(&e) {
                        "NO INTERNET RIGHT NOW. PRESS USE WITHOUT TIDAL: YOUR FILES, KEPT YOUTUBE AND SOUNDCLOUD SONGS, LOOPS AND ALL THE PRACTICE TOOLS WORK. LOG IN WHEN YOU'RE ONLINE".to_string()
                    } else {
                        e
                    };
                }
                Msg::NoInternet => {
                    let first = !self.net_down;
                    self.net_down = true;
                    self.net_try = Instant::now();
                    self.loading = false;
                    // each failed try waits twice as long before the next (30 s, 1, 2, 4... up to 10 minutes)
                    self.net_wait = if first { 30 } else { (self.net_wait * 2).min(600) };
                    if !self.go_offline {
                        self.ctx.request_repaint_after(Duration::from_secs(self.net_wait + 1));
                    }
                    if first {
                        // your Tidal likes as last seen; the ones kept on this computer play
                        let tracks = crate::api::load_liked();
                        if !tracks.is_empty() && self.lib_page.is_none() {
                            let p = Page {
                                title: "My Library".to_string(),
                                total: tracks.len(),
                                tracks,
                                library: true,
                                ..Default::default()
                            };
                            self.liked.extend(p.tracks.iter().map(|t| t.id));
                            let p = Arc::new(p);
                            self.lib_page = Some(p.clone());
                            self.page = Some(p);
                        }
                        self.set_note(if self.go_offline {
                            "OFFLINE MODE: ONLY WHAT'S ON THIS COMPUTER"
                        } else {
                            "NO INTERNET. PLAYING WHAT'S ON THIS COMPUTER UNTIL TIDAL RECONNECTS"
                        });
                    }
                }
                Msg::Page(mut p, push) => {
                    // a tour (or recording one): the library holds only the tour's song (your own comes back after)
                    if p.library && (tour::demo_kind().is_some() || self.tour_play.is_some()) {
                        p.tracks = self.demo_track.iter().cloned().collect();
                        p.total = p.tracks.len();
                    }
                    crate::api::log(&format!(
                        "page '{}': {} rows, {} tracks (of {})",
                        p.title,
                        p.rows.len(),
                        p.tracks.len(),
                        p.total
                    ));
                    if p.library {
                        self.liked.extend(p.tracks.iter().map(|t| t.id));
                        self.lib_gen += 1;
                        self.lib_at = Some(Instant::now());
                        if p.total > p.tracks.len() {
                            self.spawn_more_tracks(p.tracks.len(), p.total, self.lib_gen);
                        } else {
                            LIB_LOAD.store(1, Ordering::Relaxed);
                        }
                    }
                    if push {
                        if let Some(old) = self.page.take() {
                            self.back.push(old);
                        }
                        self.fwd.clear();
                    }
                    let library = p.library;
                    self.page = Some(Arc::new(p));
                    self.serial += 1;
                    self.loading = false;
                    // back after a restart for a new build: the album, playlist or artist you were on (app/resume.rs)
                    if let Some(c) = self.resume_card.take().filter(|_| library) {
                        self.load(true, move |a| a.open(&c));
                    }
                    // a test copy: an artist's page once the library is in (Pat Metheny, or BACKLINE_ARTIST=<id>)
                    static ARTIST_SHOWN: AtomicBool = AtomicBool::new(false);
                    if library
                        && std::env::var("BACKLINE_OPEN").as_deref() == Ok("artist")
                        && !ARTIST_SHOWN.swap(true, Ordering::Relaxed)
                    {
                        let id = std::env::var("BACKLINE_ARTIST").unwrap_or_else(|_| "14068".to_string());
                        let card = Card {
                            kind: Kind::Artist,
                            id,
                            title: String::new(),
                            subtitle: "Artist".to_string(),
                            image: String::new(),
                        };
                        self.load(true, move |a| a.open(&card));
                    }
                }
                Msg::Media(k) => match k {
                    1 => self.apply(Action::Toggle),
                    2 => self.apply(Action::Next),
                    3 => self.apply(Action::Prev),
                    _ => self.apply(Action::StopBtn),
                },
                Msg::LikeFailed(id, like, e) => {
                    if like {
                        self.liked.remove(&id);
                    } else {
                        self.liked.insert(id);
                    }
                    self.set_err(format!("LIKE FAILED: {}", e));
                }
                Msg::LikedOnTidal(t) => {
                    self.liked.insert(t.id);
                    self.sync_library_like(&t, true);
                }
                Msg::LibraryWhole(p) => {
                    self.lib_looking = false;
                    self.lib_gen += 1;
                    self.liked.extend(p.tracks.iter().map(|t| t.id));
                    LIB_LOAD.store(1, Ordering::Relaxed);
                    let fresh = Arc::new(p);
                    let pages = self.page.iter_mut().chain(self.lib_page.iter_mut()).chain(self.back.iter_mut()).chain(self.fwd.iter_mut());
                    for p in pages.filter(|p| p.library) {
                        *p = fresh.clone();
                    }
                    self.tidal_lists = None;
                }
                Msg::LibraryHead(r) => {
                    self.lib_looking = false;
                    if let Ok((newest, total, rows)) = r {
                        self.library_merge(newest, total, rows);
                    }
                }
                Msg::MoreTracksDone(g, ok) => {
                    if g == self.lib_gen {
                        LIB_LOAD.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
                    }
                }
                Msg::MoreTracks(g, v) => {
                    if g == self.lib_gen {
                        self.liked.extend(v.iter().map(|t| t.id));
                        let mut done = false;
                        // during a tour your songs go to your library as it was, not the tour's page
                        if let Some(p) = self.tour_library() {
                            push_tracks(p, &v);
                            done = true;
                        }
                        // every copy of the library page (the one shown, the one kept, and those back and forward), so
                        // going back to it never shows fewer songs than have come in
                        if !done {
                            let pages = self.page.iter_mut().chain(self.lib_page.iter_mut()).chain(self.back.iter_mut()).chain(self.fwd.iter_mut());
                            for p in pages.filter(|p| p.library) {
                                push_tracks(p, &v);
                            }
                        }
                    }
                }
                Msg::Err(e) => {
                    self.loading = false;
                    self.set_err(e);
                }
                Msg::CardSaved(c, on, r) => match r {
                    Ok(()) => {
                        // the page shows it, and the library's ALBUMS / PLAYLISTS list follows along
                        if let Some(p) = self.page.as_mut().filter(|p| p.card.as_ref().is_some_and(|pc| pc.id == c.id)) {
                            Arc::make_mut(p).saved = Some(on);
                        }
                        let row_name = if c.kind == Kind::Album { "Albums" } else { "Playlists" };
                        if let Some(lp) = self.lib_page.as_mut() {
                            let lp = Arc::make_mut(lp);
                            match lp.rows.iter_mut().find(|r| r.0 == row_name) {
                                Some(row) => {
                                    row.1.retain(|x| x.id != c.id);
                                    if on {
                                        row.1.insert(0, c.clone());
                                    }
                                }
                                None => {
                                    if on {
                                        lp.rows.push((row_name.to_string(), vec![c.clone()]));
                                    }
                                }
                            }
                        }
                        let what = if c.kind == Kind::Album { "ALBUMS" } else { "PLAYLISTS" };
                        self.set_note(&if on {
                            format!("SAVED TO YOUR {}", what)
                        } else {
                            format!("REMOVED FROM YOUR {}", what)
                        });
                    }
                    Err(e) => self.set_err(format!("Couldn't {} on Tidal: {}", if on { "save it" } else { "remove it" }, e)),
                },
                Msg::Followed(id, on, r) => match r {
                    Ok(()) => {
                        // the artist's page shows it, and the library's ARTISTS list follows along
                        let mut card: Option<Card> = None;
                        if let Some(p) = self.page.as_mut().filter(|p| p.artist_id == id) {
                            let p = Arc::make_mut(p);
                            p.following = on;
                            card = Some(Card {
                                kind: Kind::Artist,
                                id: id.clone(),
                                title: p.title.clone(),
                                subtitle: "Artist".to_string(),
                                image: p.image.clone(),
                            });
                        }
                        if let Some(lp) = self.lib_page.as_mut() {
                            let lp = Arc::make_mut(lp);
                            match lp.rows.iter_mut().find(|r| r.0 == "Artists") {
                                Some(row) => {
                                    row.1.retain(|c| c.id != id);
                                    if let (true, Some(c)) = (on, card.clone()) {
                                        row.1.insert(0, c);
                                    }
                                }
                                None => {
                                    if let (true, Some(c)) = (on, card) {
                                        lp.rows.push(("Artists".to_string(), vec![c]));
                                    }
                                }
                            }
                        }
                        self.set_note(if on { "FOLLOWING ON TIDAL" } else { "UNFOLLOWED" });
                    }
                    Err(e) => self.set_err(format!("Couldn't {} on Tidal: {}", if on { "follow" } else { "unfollow" }, e)),
                },
                Msg::Audio(g, id, bytes) => {
                    if g == self.play_gen {
                        let n = bytes.len();
                        crate::api::log(&format!("downloaded {} bytes for track {}", n, id));
                        // a song whose length isn't known yet (a Dropbox file played before it's saved): read from
                        // its sound, so the time shows and it can be scrubbed
                        if self.cur_track().is_some_and(|t| t.id == id && t.duration <= 0.0) {
                            let b = bytes.clone();
                            self.bg(move |_| Msg::ClipLen(id, crate::sources::bytes_duration(b)));
                        }
                        self.start_wave(id, &bytes);
                        self.start_meta(id, &bytes);
                        self.start_beats(id, &bytes);
                        self.player.send(Cmd::Play(bytes));
                        self.after_play();
                        self.set_kbps(n);
                        self.buffering = false;
                        self.paused = false;
                        self.stopped = false;
                        self.prefetch_next(id);
                        // a Dropbox song, with SAVING on: added to Files too (from the copy that just came in)
                        if self.keep_cache {
                            if let Some(Src::Dropbox(k)) = self.srcmap.get(&id) {
                                if let Some(it) = crate::dropbox::Item::from_key(k) {
                                    self.dropbox_save(vec![it]);
                                }
                            }
                        }
                    }
                }
                Msg::PlayErr(g, e) => {
                    if g == self.play_gen {
                        self.buffering = false;
                        self.stopped = true;
                        // a Tidal song out of reach (offline, or Tidal down): on to the next song that is on this
                        // computer - your files and the songs kept - rather than stopping
                        let tidal = self.cur_track().is_some_and(|t| !self.srcmap.contains_key(&t.id));
                        let here = |t: &Track| cache::has(t.id) || matches!(self.srcmap.get(&t.id), Some(Src::File(_)));
                        let next = self.cur.and_then(|c| (c + 1..self.queue.len()).find(|k| here(&self.queue[*k])));
                        match next.filter(|_| tidal) {
                            Some(k) => {
                                let name = self.queue[k].title.to_uppercase();
                                self.advance_to(k);
                                let why = if crate::api::too_often(&e) { slow_down() } else { "TIDAL CAN'T BE REACHED".to_string() };
                                self.set_err(format!("{}. PLAYING {} INSTEAD, WHICH IS ON THIS COMPUTER", why, name));
                            }
                            None if tidal && crate::api::too_often(&e) => {
                                self.set_err(format!("{}. YOUR FILES AND SAVED SONGS STILL PLAY", slow_down()))
                            }
                            None if tidal && crate::api::no_internet(&e) => {
                                if !self.net_down && !self.offline {
                                    let _ = self.tx.send(Msg::NoInternet);
                                }
                                self.set_err(
                                    "NO INTERNET, AND THIS SONG ISN'T ON THIS COMPUTER YET. YOUR FILES AND KEPT SONGS (MARKED WITH A TICK) STILL PLAY"
                                        .to_string(),
                                )
                            }
                            None if tidal => self.set_err(format!(
                                "TIDAL CAN'T BE REACHED ({}). SONGS WITH LOOPS OR BOOKMARKS, AND YOUR FILES, STILL PLAY",
                                e
                            )),
                            // (cancelled from its row: stopped, nothing to say)
                            None if e == crate::soundcopy::STOPPED => self.set_note("STOPPED"),
                            None => self.set_err(format!("CAN'T PLAY: {}", e)),
                        }
                    }
                }
                Msg::Prefetched(id, b) => self.prefetched = Some((id, b)),
                Msg::Lyrics(id, r) => {
                    crate::lyrics_known::learn(id, &r);
                    if let Some(l) = self.lyrics.as_mut() {
                        if l.id == id {
                            match r {
                                Ok((lines, synced)) => {
                                    l.lines = lines;
                                    l.synced = synced;
                                    l.status = 1;
                                }
                                Err(e) => {
                                    crate::api::log(&format!("lyrics: none for {} ({})", id, e));
                                    l.status = 2;
                                }
                            }
                            self.lyric_scroll = 0.0;
                        }
                    }
                }
                Msg::CoverMatches(id, found, own) => {
                    if let Some(c) = self.cover_pick.as_mut().filter(|c| c.id == id) {
                        c.found = Some(found);
                        c.own = own;
                    }
                }
                Msg::CoverDone(res) => {
                    // (every file's picture read again: a choice can cover a whole album)
                    self.images.forget_files();
                    match res {
                        Ok(note) => self.toast(&note),
                        Err(e) => self.set_err(e),
                    }
                }
                Msg::Img(url, img) => {
                    if let Some(ci) = &img {
                        let half = ci.pixels.len() / 2;
                        let mean = |px: &[Color32]| -> Color32 {
                            let n = px.len().max(1) as u32;
                            let s =
                                px.iter().fold([0u32; 3], |a, c| [a[0] + c.r() as u32, a[1] + c.g() as u32, a[2] + c.b() as u32]);
                            Color32::from_rgb((s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8)
                        };
                        let (top, bot) = ci.pixels.split_at(half);
                        self.images.avg.insert(url.clone(), [mean(top), mean(bot)]);
                    }
                    // (a skin's screenshot is pixel art: crisp when shown bigger, smooth when smaller)
                    let opts = if url.contains("webampskins.org/screenshots") {
                        egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR }
                    } else {
                        egui::TextureOptions::LINEAR
                    };
                    let tex = img.map(|ci| ctx.load_texture(&url, ci, opts));
                    self.images.trim();
                    self.images.map.insert(url, (tex, Instant::now()));
                }
                Msg::CardTracks(name, r, next) => match r {
                    Ok(tracks) if !tracks.is_empty() => {
                        let n = tracks.len();
                        if next {
                            // each goes in right after the song playing: last first keeps them in order
                            for t in tracks.into_iter().rev() {
                                self.apply(Action::PlayNext(t));
                            }
                        } else {
                            for t in tracks {
                                self.apply(Action::Enqueue(t));
                            }
                        }
                        self.set_note(&format!(
                            "{} {} SONGS FROM {}",
                            if next { "PLAYING NEXT:" } else { "QUEUED" },
                            n,
                            name.to_uppercase()
                        ));
                    }
                    Ok(_) => self.set_note("NO SONGS IN IT"),
                    Err(e) => self.set_err(format!("COULDN'T OPEN {}: {}", name.to_uppercase(), e)),
                },
                other => self.drain_extra(other),
            }
        }
    }
}

impl App {
    pub(crate) fn drain_extra(&mut self, m: Msg) {
        match m {
            Msg::CmImported(r) => match r {
                Ok(names) => {
                    self.cm_list = None;
                    self.set_note(&format!(
                        "{} TRANSCRIPTION{} IMPORTED",
                        names.len(),
                        if names.len() == 1 { "" } else { "S" }
                    ));
                }
                Err(e) => self.set_err(format!("IMPORT: {}", e)),
            },
            Msg::News(r) => match r {
                Ok(mut n) if !n.is_empty() => {
                    let num = |t: &str| t.rsplit('.').next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
                    let (seen, me) = (self.seen_build, crate::update::build());
                    if seen > 0 && seen < me {
                        let newer: Vec<_> = n.iter().filter(|(t, _)| num(t) > seen).cloned().collect();
                        if !newer.is_empty() {
                            n = newer;
                        }
                    } else {
                        n.truncate(3);
                    }
                    self.news = Some(n);
                }
                Ok(_) => self.set_note("NO RELEASE NOTES FOUND"),
                Err(e) => self.set_err(format!("WHAT'S NEW: {}", e)),
            },
            Msg::Outputs(default, list, bt) => {
                let first = self.sys_output.is_empty() && self.out_list.is_empty();
                let old_list = std::mem::replace(&mut self.out_list, list);
                let old_bt = std::mem::replace(&mut self.out_bt, bt);
                let old_default = std::mem::replace(&mut self.sys_output, default.clone());
                // the first look is where things already play
                if first || default.is_empty() {
                    return;
                }
                // where it was playing, and where it plays now: the output you picked while it is there, else the
                // system's default
                let was = self.out_device.clone().filter(|d| old_list.contains(d)).unwrap_or(old_default);
                let picked = self.out_device.clone().filter(|d| self.out_list.contains(d));
                let now = picked.clone().unwrap_or_else(|| default.clone());
                if now == was {
                    return;
                }
                // Bluetooth headphones or a speaker gone (out of range, switched off): the music pauses rather than
                // carry on out loud; anything else, it keeps playing on the new output
                let bt_gone = !self.out_list.contains(&was) && old_bt.contains(&was);
                if bt_gone && self.cur.is_some() && !self.stopped && !self.paused {
                    self.apply(Action::PauseBtn);
                }
                let keep = self.out_device.clone();
                self.apply(Action::SetDevice(picked));
                self.out_device = keep;
                if bt_gone {
                    self.set_note(&format!("{} DISCONNECTED, SO PLAYBACK PAUSED", was.to_uppercase()));
                } else {
                    self.set_note(&format!("NOW PLAYING THROUGH {}", now.to_uppercase()));
                }
            }
            Msg::ShareSaved(r) => match r {
                Ok(p) => self.set_note(&format!("SAVED: {}. IMPORT IT IN BACKLINE ON THE OTHER COMPUTER", p)),
                Err(e) => self.set_err(format!("EXPORT: {}", e)),
            },
            Msg::ShareIn(Ok(s)) => self.share_view = Some((true, s)),
            Msg::SyncFiles(names) => self.sync_files(names),
            Msg::SyncLibrary(parts) => self.sync_library(parts),
            Msg::PhoneMarks(songs) => self.phone_marks_in(songs),
            Msg::PhoneLinks(links) => {
                let n = links.len();
                self.link_line.extend(links.into_iter().map(|l| (l, false)));
                self.toast(&if n == 1 { "Adding a link from your phone".to_string() } else { format!("Adding {} links from your phone", n) });
            }
            Msg::PackIn(Ok(p)) => {
                if p.parts.is_empty() && p.share.is_none() {
                    self.set_note("NOTHING NEW IN THAT PACK: YOU HAVE IT ALL ALREADY");
                } else {
                    self.show_prefs = false;
                    self.pack_in = Some(p);
                }
            }
            Msg::PackIn(Err(e)) => self.set_err(format!("PACK: {}", e)),
            Msg::PackSaved(r) => match r {
                Ok(p) => self.set_note(&format!("PACK SAVED: {}. SEND IT, AND DROP IT ON BACKLINE TO OPEN IT", p)),
                Err(e) => self.set_err(format!("PACK: {}", e)),
            },
            Msg::ShareIn(Err(e)) => self.set_err(format!("IMPORT: {}", e)),
            Msg::TidalLists(r) => {
                self.tidal_lists_busy = false;
                match r {
                    Ok(l) => self.tidal_lists = Some(l),
                    Err(e) => {
                        self.tidal_lists = Some(Vec::new());
                        self.set_err(format!("TIDAL PLAYLISTS: {}", e));
                    }
                }
            }
            Msg::TidalListMade(r) => match r {
                Ok(said) => {
                    self.toast(&said);
                    self.tidal_lists = None;
                    self.apply(Action::RefreshLibrary);
                }
                Err(e) => {
                    self.toast = None;
                    self.set_err(format!("TIDAL PLAYLIST: {}", e))
                }
            },
            Msg::PlaylistImportStep(s) => self.toast(&s),
            Msg::PlaylistUpdated(pi, url, quiet, r) => {
                self.pl_updating = None;
                // (still the same playlist at that place)
                if self.store.playlists.get(pi).is_none_or(|p| p.link != url) {
                    return;
                }
                match r {
                    Ok(im) => {
                        for e in &im.clips {
                            self.srcmap.insert(e.id, crate::sources::Src::Yt(e.src.clone()));
                        }
                        let items: Vec<store::Version> = im.tracks.iter().map(|t| self.version_of(t)).collect();
                        let n = items.len();
                        let pl = &mut self.store.playlists[pi];
                        pl.items.extend(items);
                        pl.seen = im.seen;
                        let name = pl.name.clone();
                        self.store_dirty = true;
                        self.serial += 1;
                        let lost = if im.missing.is_empty() { String::new() } else { format!(" ({} not found)", im.missing.len()) };
                        if n > 0 {
                            self.toast(&format!("Added {} new song{} to {} from {}{}", n, if n == 1 { "" } else { "s" }, name, im.from, lost));
                        } else if !quiet {
                            self.toast(&format!("{} is up to date with {}{}", name, im.from, lost));
                        }
                    }
                    Err(e) => {
                        if !quiet {
                            self.toast = None;
                            self.set_err(format!("PLAYLIST UPDATE: {}", e));
                        }
                    }
                }
            }
            Msg::PlaylistImported(r) => {
                self.pl_importing = false;
                match r {
                    Ok(im) if !im.tracks.is_empty() => {
                        // YouTube clips play (and are kept) as clips
                        for e in &im.clips {
                            self.srcmap.insert(e.id, crate::sources::Src::Yt(e.src.clone()));
                        }
                        let read = if im.total > im.tracks.len() + im.missing.len() {
                            format!(" (the first {} of its {})", im.tracks.len() + im.missing.len(), im.total)
                        } else {
                            String::new()
                        };
                        self.toast(&format!("Found {} of {} songs{}", im.tracks.len(), im.tracks.len() + im.missing.len(), read));
                        let link = crate::clean_link(&std::mem::take(&mut self.pl_link));
                        let d = crate::new_playlist::NewPl {
                            name: im.name,
                            tracks: im.tracks,
                            desc: format!("From {}", im.from),
                            missing: im.missing,
                            link,
                            seen: im.seen,
                            ..Default::default()
                        };
                        self.open_new_playlist(d);
                    }
                    Ok(im) => {
                        self.toast = None;
                        self.set_err(format!("PLAYLIST LINK: none of its {} songs were found", im.missing.len()));
                    }
                    Err(e) => {
                        self.toast = None;
                        self.set_err(format!("PLAYLIST LINK: {}", e));
                    }
                }
            }
            Msg::MusicImported(r) => {
                self.music_importing = false;
                self.toast = None;
                match r {
                    Ok(lists) if lists.is_empty() => self.set_err("MUSIC: no playlists of your own in Music".to_string()),
                    Ok(lists) => {
                        let (mut made, mut songs, mut missing) = (0, 0, 0);
                        for l in lists {
                            let files: Vec<crate::store::Ext> = l
                                .items
                                .iter()
                                .filter_map(|i| match i {
                                    crate::music_app::Item::File(e) => Some(e.clone()),
                                    _ => None,
                                })
                                .collect();
                            self.add_exts(files);
                            // (YouTube songs play, and are kept, as clips)
                            for i in &l.items {
                                if let crate::music_app::Item::Found(_, Some(e)) = i {
                                    self.srcmap.insert(e.id, crate::sources::Src::Yt(e.src.clone()));
                                }
                            }
                            let items: Vec<Version> = l
                                .items
                                .iter()
                                .map(|i| match i {
                                    crate::music_app::Item::File(e) => e.to_version(),
                                    crate::music_app::Item::Found(t, _) => self.version_of(t),
                                })
                                .collect();
                            missing += l.missing.len();
                            if items.is_empty() {
                                continue;
                            }
                            songs += items.len();
                            made += 1;
                            // brought in before: replaced by what Music has now
                            let desc = "From Music".to_string();
                            match self.store.playlists.iter_mut().find(|p| p.name == l.name && p.desc == desc) {
                                Some(p) => p.items = items,
                                None => self.store.playlists.push(store::Playlist { name: l.name, items, desc, ..Default::default() }),
                            }
                        }
                        self.store_dirty = true;
                        let not = if missing > 0 { format!(" ({} NOT FOUND)", missing) } else { String::new() };
                        self.set_note(&format!("BROUGHT IN {} PLAYLIST{} FROM MUSIC, {} SONGS{}", made, if made == 1 { "" } else { "S" }, songs, not));
                    }
                    Err(e) => self.set_err(format!("MUSIC: {}", e)),
                }
            }
            Msg::TidalListDone(r) => match r {
                Ok(note) => self.toast(&note),
                Err(e) => {
                    self.toast = None;
                    self.set_err(format!("TIDAL PLAYLIST: {}", e))
                }
            },
            Msg::PeerFiles(r) => self.peer_files_in(r),
            Msg::Copied(job, r) => self.copied(job, r),
            Msg::CopyEnd(ok) => self.copy_end(ok),
            Msg::TidalListDupe(uuid, name, t) => {
                self.toast = None;
                self.set_note("");
                self.pl_dupe = Some(crate::new_playlist::PlDupe::Tidal(uuid, name, t));
            }
            Msg::TidalListRenamed(uuid, name, r) => match r {
                Ok(()) => {
                    // the new name everywhere it shows: your playlists, the library's LISTS, the page itself
                    if let Some(l) = self.tidal_lists.as_mut() {
                        for (_, n) in l.iter_mut().filter(|(u, _)| *u == uuid) {
                            *n = name.clone();
                        }
                    }
                    for p in self.page.iter_mut().chain(self.back.iter_mut()).chain(self.fwd.iter_mut()).chain(self.lib_page.iter_mut()) {
                        let here = p.card.as_ref().is_some_and(|c| c.id == uuid);
                        let listed = p.rows.iter().any(|(_, cs)| cs.iter().any(|c| c.id == uuid));
                        if !here && !listed {
                            continue;
                        }
                        let pg = Arc::make_mut(p);
                        if here {
                            pg.title = name.clone();
                            if let Some(c) = pg.card.as_mut() {
                                c.title = name.clone();
                            }
                        }
                        for (_, cs) in pg.rows.iter_mut() {
                            for c in cs.iter_mut().filter(|c| c.id == uuid) {
                                c.title = name.clone();
                            }
                        }
                    }
                    self.serial += 1;
                    self.toast(&format!("Renamed to {} on Tidal", name));
                }
                Err(e) => self.set_err(format!("TIDAL PLAYLIST: {}", e)),
            },
            Msg::TidalListRemoved(uuid, id, nth, r) => match r {
                Ok(()) => {
                    // out of the page, and of the same page kept for going back and forward
                    for p in self.page.iter_mut().chain(self.back.iter_mut()).chain(self.fwd.iter_mut()) {
                        if !p.card.as_ref().is_some_and(|c| c.id == uuid) {
                            continue;
                        }
                        let pg = Arc::make_mut(p);
                        let at: Vec<usize> = pg.tracks.iter().enumerate().filter(|(_, t)| t.id == id).map(|(k, _)| k).collect();
                        if let Some(&k) = at.get(nth).or(at.last()) {
                            pg.tracks.remove(k);
                        }
                        if let Some(n) = pg.subtitle.strip_suffix(" tracks").and_then(|n| n.parse::<usize>().ok()) {
                            pg.subtitle = format!("{} tracks", n.saturating_sub(1));
                        }
                    }
                    self.set_note("REMOVED FROM THIS PLAYLIST");
                }
                Err(e) => self.set_err(format!("TIDAL PLAYLIST: {}", e)),
            },
            Msg::Added((files, folders, lists, skipped)) => {
                self.files_busy = false;
                let (found, picked_folder) = (files.len(), !folders.is_empty());
                for f in folders {
                    if !self.store.folders.contains(&f) {
                        self.store.folders.push(f);
                    }
                }
                let n = self.add_exts(files);
                self.store_dirty = true;
                // playlist files: each a Backline playlist (in LISTS) of its songs, in order
                if !lists.is_empty() {
                    let mut names = Vec::new();
                    for (name, ids) in lists {
                        let items: Vec<Version> = ids
                            .iter()
                            .filter_map(|id| self.store.files.iter().find(|e| e.id == *id))
                            .map(|e| e.to_version())
                            .collect();
                        if items.is_empty() {
                            continue;
                        }
                        names.push(format!("{} ({} SONGS)", name.to_uppercase(), items.len()));
                        self.store.playlists.push(store::Playlist { name, items, ..Default::default() });
                    }
                    if !names.is_empty() {
                        self.set_note(&format!("PLAYLIST ADDED TO LISTS: {}", names.join(", ")));
                        return;
                    }
                }
                // say what happened: songs added, nothing there, already here, or nothing picked
                let note = if n > 0 {
                    format!("ADDED {} SONG{}", n, if n == 1 { "" } else { "S" })
                } else if found > 0 {
                    "THOSE SONGS ARE ALREADY IN YOUR FILES".to_string()
                } else if picked_folder {
                    "NO MUSIC FILES IN THAT FOLDER".to_string()
                } else if !skipped.is_empty() {
                    String::new()
                } else {
                    "NOTHING ADDED".to_string()
                };
                // (files whose sound can't be played: said by kind)
                let note = match skipped.len() {
                    0 => note,
                    k => {
                        let kinds: Vec<String> = skipped.iter().map(|x| format!(".{}", x.to_uppercase())).collect();
                        let not = format!("{} {} PLAYABLE", kinds.join(", "), if k == 1 { "ISN'T" } else { "AREN'T" });
                        if note.is_empty() { not } else { format!("{} \u{00B7} {}", note, not) }
                    }
                };
                self.set_note(&note);
            }
            Msg::Scanned(files) => {
                let n = self.add_exts(files);
                if n > 0 {
                    self.set_note(&format!("FOUND {} NEW FILES", n));
                }
            }
            Msg::YtAdded(r) => {
                self.yt_busy = false;
                match r {
                    Ok(e) => {
                        self.yt_msg = format!("ADDED: {}", e.title);
                        self.yt_in.clear();
                        self.register(&e.to_version());
                        if !self.store.yt.iter().any(|x| x.id == e.id) {
                            self.here.insert(e.id);
                            self.store.yt.insert(0, e.clone());
                            self.store_dirty = true;
                        }
                        // (its sound saved here now, not when first played: the video can be taken down - and named
                        // by oEmbed, its length measured from it)
                        if e.dur <= 0.0 {
                            let (api, lossless, id, title) = (self.api.clone(), self.prefer_lossless, e.id, e.title.clone());
                            self.bg(move |_| match crate::fetch_audio(&api, id, lossless, true, Some(crate::Src::Yt(e.src))) {
                                Ok(b) => Msg::ClipLen(id, crate::sources::bytes_duration(b)),
                                Err(why) => Msg::YtNoSound(title, why),
                            });
                        } else {
                            self.save_clips(Duration::ZERO);
                        }
                    }
                    Err(e) => {
                        api::log(&format!("youtube: {}", e));
                        self.yt_msg = format!("ERROR: {}", api::plain(&e));
                    }
                }
            }
            Msg::SocAdded(k, r) => {
                self.soc_busy = false;
                let i = (k as usize).min(2);
                match r {
                    Ok(e) => {
                        self.soc_msg[i] = format!("ADDED: {}", e.title);
                        self.soc_in[i].clear();
                        self.register(&e.to_version());
                        if !self.store.yt.iter().any(|x| x.id == e.id) {
                            self.here.insert(e.id);
                            self.store.yt.insert(0, e.clone());
                            self.store_dirty = true;
                        }
                        if std::mem::take(&mut self.soc_like) && !self.liked.contains(&e.id) {
                            self.apply(Action::ToggleLike(e.to_track()));
                        }
                        // (Instagram doesn't say how long a post is: measured once its sound is in - the copy saved
                        // here, as every clip's is, the post can be taken down)
                        if e.dur <= 0.0 {
                            let (api, lossless, id, src) = (self.api.clone(), self.prefer_lossless, e.id, e.src.clone());
                            self.bg(move |_| {
                                let secs = crate::fetch_audio(&api, id, lossless, true, Some(crate::Src::Yt(src))).map_or(0.0, crate::sources::bytes_duration);
                                Msg::ClipLen(id, secs)
                            });
                        } else {
                            self.save_clips(Duration::ZERO);
                        }
                    }
                    Err(e) => {
                        self.soc_like = false;
                        api::log(&format!("social: {}", e));
                        self.soc_msg[i] = format!("ERROR: {}", api::plain(&e));
                    }
                }
            }
            Msg::YtNoSound(title, why) => {
                api::log(&format!("youtube: no sound for {}: {}", title, why));
                self.yt_msg = format!("ERROR: {} ({})", api::plain(&why), title);
            }
            Msg::ClipLen(id, secs) => self.set_length(id, secs),
            Msg::YtFound(q, r) => {
                self.yt_busy = false;
                match r {
                    Ok(list) => {
                        self.yt_msg.clear();
                        for e in &list {
                            self.register(&e.to_version());
                        }
                        // (a new search starts at the top of its page)
                        if q != self.yt_q {
                            self.yt_scroll_top = true;
                        }
                        self.yt_q = q;
                        self.yt_found = list;
                        self.yt_browse = true;
                        // (a playlist page open goes back under the results)
                        self.yt_cur = None;
                    }
                    Err(e) => {
                        api::log(&format!("youtube search: {}", e));
                        self.yt_msg = if e == "nothing found" { format!("NOTHING FOUND FOR \"{}\"", q.to_uppercase()) } else { format!("ERROR: {}", api::plain(&e)) };
                    }
                }
            }
            Msg::YtList(url, r) => {
                self.yt_busy = false;
                match r {
                    Ok((name, mut list)) => {
                        // (the songs you took out of it stay out)
                        if let Some(l) = self.store.lists.iter().find(|l| l.url == url) {
                            list.retain(|e| !l.removed.contains(&e.id));
                        }
                        self.yt_msg.clear();
                        self.yt_in.clear();
                        for e in &list {
                            self.register(&e.to_version());
                        }
                        // imported: kept with your playlists, and open on its own page
                        match self.store.lists.iter_mut().find(|l| l.url == url) {
                            Some(l) => l.items = list.clone(),
                            None => self.store.lists.push(store::SavedList {
                                kind: "yt".to_string(),
                                name: name.clone(),
                                url: url.clone(),
                                items: list.clone(),
                                ..Default::default()
                            }),
                        }
                        self.store_dirty = true;
                        self.keep_all(list.iter().map(|e| e.id).collect());
                        self.yt_results = list;
                        self.yt_title = name;
                        self.yt_cur = Some(url);
                    }
                    Err(e) => {
                        api::log(&format!("youtube playlist: {}", e));
                        self.yt_msg = format!("ERROR: {}", api::plain(&e));
                    }
                }
            }
            Msg::ScSets(r) => {
                self.sc_busy = false;
                match r {
                    Ok(list) => {
                        self.sc_msg = format!("{} PLAYLISTS. CLICK ONE TO OPEN IT", list.len());
                        self.sc_sets = list;
                    }
                    Err(e) => {
                        api::log(&format!("soundcloud sets: {}", e));
                        self.sc_msg = format!("ERROR: {}", api::plain(&e));
                    }
                }
            }
            Msg::Sc(r) => {
                self.sc_busy = false;
                match r {
                    Ok(mut list) => {
                        // (a saved playlist's songs you took out stay out)
                        if let Some(l) = self.sc_cur.as_ref().and_then(|u| self.store.lists.iter().find(|l| l.url == *u)) {
                            list.retain(|e| !l.removed.contains(&e.id));
                        }
                        self.sc_msg = format!("{} TRACKS", list.len());
                        for e in &list {
                            self.register(&e.to_version());
                        }
                        // the real titles, covers and lengths: four at a time, shown as they arrive
                        let srcs: Vec<String> = list.iter().take(40).map(|e| e.src.clone()).collect();
                        for w in 0..4 {
                            let mine: Vec<String> = srcs.iter().skip(w).step_by(4).cloned().collect();
                            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                            std::thread::spawn(move || {
                                for s in mine {
                                    if let Ok(e) = sources::yt_info(&s) {
                                        let _ = tx.send(Msg::ScMeta(e));
                                        ctx.request_repaint();
                                    }
                                }
                            });
                        }
                        // a playlist (a link with several songs): kept with your playlists, on its own page
                        if let Some(u) = self.sc_cur.clone().filter(|_| list.len() > 1) {
                            match self.store.lists.iter_mut().find(|l| l.url == u) {
                                Some(l) => l.items = list.clone(),
                                None => {
                                    let name = self
                                        .sc_sets
                                        .iter()
                                        .find(|(_, x)| *x == u)
                                        .map(|(t, _)| t.clone())
                                        .unwrap_or_else(|| sources::list_name(&u));
                                    self.store.lists.push(store::SavedList {
                                        kind: "sc".to_string(),
                                        name,
                                        url: u,
                                        items: list.clone(),
                                        ..Default::default()
                                    });
                                }
                            }
                            self.store_dirty = true;
                            self.keep_all(list.iter().map(|e| e.id).collect());
                        }
                        self.sc_results = list;
                    }
                    Err(e) => {
                        api::log(&format!("soundcloud: {}", e));
                        self.sc_msg = format!("ERROR: {}", api::plain(&e));
                    }
                }
            }
            Msg::ScMeta(e) => {
                let kept = self.store.lists.iter_mut().flat_map(|l| l.items.iter_mut());
                for slot in self.sc_results.iter_mut().chain(self.store.sc.iter_mut()).chain(kept) {
                    if slot.id == e.id {
                        slot.title = e.title.clone();
                        slot.artist = e.artist.clone();
                        slot.dur = e.dur;
                        slot.cover = e.cover.clone();
                    }
                }
                if self.store.sc.iter().chain(self.store.lists.iter().flat_map(|l| l.items.iter())).any(|x| x.id == e.id) {
                    self.store_dirty = true;
                }
            }
            Msg::YtTool(r) => {
                crate::sources::ytdlp_changed();
                self.yt_busy = false;
                match r {
                    Ok(p) => self.yt_msg = format!("YT-DLP READY: {}", p.display()),
                    Err(e) => {
                        api::log(&format!("yt-dlp download: {}", e));
                        self.yt_msg = format!("ERROR: {}", api::plain(&e));
                    }
                }
            }
            Msg::Dbx(m) => self.dropbox_msg(m),
            Msg::SoundTracks(id, st) => match st {
                Some((fp, names, at)) if names.len() > 1 => {
                    // (said once a file, until a track is picked for it)
                    let new = self.sound.as_ref().is_none_or(|s| s.1 != fp);
                    if new && !crate::decode::picks().contains_key(&fp) && self.cur_track().is_some_and(|t| t.id == id) {
                        self.set_note(&format!("{} SOUND TRACKS: PLAYING TRACK {} \u{00B7} RIGHT-CLICK THE SONG TO PICK ANOTHER", names.len(), at + 1));
                    }
                    self.sound = Some((id, fp, names, at));
                }
                _ => {
                    if self.sound.as_ref().is_some_and(|s| s.0 == id) {
                        self.sound = None;
                    }
                }
            },
            Msg::Wave(id, w) => {
                if self.wave.0 == id {
                    self.wave.1 = w;
                }
            }
            Msg::Notes(id, mask, m) => {
                if self.notes.0 == id && self.notes.1 == mask {
                    self.notes_busy = false;
                    match m {
                        Some(m) => self.notes.2 = Some(Arc::new(m)),
                        None => self.set_err("COULDN'T ANALYZE THIS SONG'S NOTES".to_string()),
                    }
                }
            }
            Msg::WaveFine(id, f, tone) => {
                if self.wave_fine.0 == id {
                    self.wave_fine.1 = Some(f);
                    self.wave_tone = tone;
                }
            }
            Msg::Exported(r) => {
                self.exporting = false;
                match r {
                    Ok(p) => {
                        let path = std::path::PathBuf::from(p);
                        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        self.set_note(&format!("SAVED: {}", name));
                        self.export_last = Some(path);
                    }
                    Err(e) if e == "cancelled" => {}
                    Err(e) => self.set_err(format!("EXPORT FAILED: {}", e)),
                }
            }
            Msg::ExportDir(d) => {
                self.export_dir = Some(d);
                self.dirty = true;
            }
            Msg::SongsDir(d) => {
                if !crate::cache::moving() {
                    crate::cache::MOVED.0.store(0, std::sync::atomic::Ordering::Relaxed);
                    crate::cache::MOVED.1.store(0, std::sync::atomic::Ordering::Relaxed);
                    self.bg(move |_| Msg::SongsMoved(crate::cache::move_to(d)));
                    self.set_note("MOVING YOUR SAVED SONGS");
                }
            }
            Msg::SongsMoved(r) => {
                self.dirty = true;
                self.cache_stats = crate::cache::stats();
                let at = crate::cache::dir().display().to_string();
                match r {
                    Ok((0, 0)) => self.set_note(&format!("SONGS SAVE IN {}", at)),
                    Ok((n, 0)) => self.set_note(&format!("{} SAVED SONGS MOVED. SONGS SAVE IN {}", n, at)),
                    Ok((n, f)) => self.set_err(format!("{} SAVED SONGS MOVED TO {}. {} COULDN'T BE AND STAY IN THE OLD FOLDER", n, at, f)),
                    Err(e) => self.set_err(format!("COULDN'T SAVE SONGS THERE: {}", e)),
                }
            }
            Msg::Stems(id, r) => {
                self.stem_busy = 0;
                let job = self.stem_job.take().map(|j| j.0).filter(|t| t.id == id);
                let name = job.as_ref().map_or(String::new(), |t| t.title.to_uppercase());
                let more = !self.stem_line.is_empty();
                match r {
                    Ok(()) => {
                        // remembered, so MY TRACKS > WITH STEMS can name it
                        if let Some(t) = job.or_else(|| self.queue.iter().find(|t| t.id == id).cloned()) {
                            self.remember_song(&t);
                        }
                        if more {
                            self.set_note(&format!("{} IS SPLIT. ON TO THE NEXT IN LINE", name));
                        } else {
                            self.set_note("STEMS READY. USE THEM IN THE STEMS TAB")
                        }
                    }
                    Err(e) if e == "cancelled" => self.set_note(if more { "SPLIT CANCELED. ON TO THE NEXT IN LINE" } else { "SPLIT CANCELED" }),
                    Err(e) if name.is_empty() => self.set_err(format!("STEMS FAILED: {}", e)),
                    Err(e) => self.set_err(format!("STEMS FAILED FOR {}: {}", name, e)),
                }
                // the next song in line
                self.stem_next();
            }
            Msg::StemTool(r) => {
                self.stem_busy = 0;
                match r {
                    Ok(()) => {
                        self.set_note("STEM TOOL READY. NOW SPLIT A TRACK");
                        // (songs put in line while it downloaded)
                        self.stem_next();
                    }
                    Err(e) => self.set_err(format!("STEM TOOL DOWNLOAD FAILED: {}", e)),
                }
            }
            Msg::Lookup(name, info, tracks, found) => {
                self.look_busy = false;
                // YouTube recordings: playable from the list like any other song
                for e in &found {
                    self.register(&e.to_version());
                }
                match info {
                    Ok(w) => {
                        if w.writers.is_empty() {
                            self.set_note(&format!("NO WRITER LISTED FOR {}", w.title.to_uppercase()));
                        }
                        self.fill_details(&name, &w);
                    }
                    Err(e) => self.set_note(&format!("NO WRITER INFO FOUND ({})", e)),
                }
                self.look_for = name;
                self.look_tracks = tracks;
            }
            Msg::TuneDetails(name, Ok(w)) => self.fill_details(&name, &w),
            Msg::TuneDetails(_, Err(_)) => {}
            Msg::RecordFound(key, r) => match r {
                Ok(tracks) if !tracks.is_empty() => {
                    *self.store.listened.entry(key.clone()).or_insert(0) += 1;
                    self.store_dirty = true;
                    self.apply(Action::Play(tracks, 0));
                    self.set_note(&format!("LISTENING: {}", key.to_uppercase()));
                }
                Ok(_) => self.set_note(&format!("{}: NO SONGS ON TIDAL", key.to_uppercase())),
                Err(e) => self.set_note(&e.to_uppercase()),
            },
            Msg::Chart(name, r) => {
                self.chart_busy = false;
                // a recommended tune being looked at: its chart on the lead sheet, not one of your tunes
                if self.find_tune(&name).is_none() && self.preview_tune.as_deref() == Some(name.as_str()) {
                    match r {
                        Ok((chart, _, _)) => {
                            self.set_prac_chart(name.to_uppercase(), chart);
                            self.open_chart();
                            self.chart_sugg.clear();
                        }
                        Err((e, _)) => self.set_note(&format!("NO CHART FOR {}: {}", name.to_uppercase(), e.to_uppercase())),
                    }
                    return;
                }
                let Some(i) = self.find_tune(&name) else { return };
                match r {
                    Ok((chart, key, composer)) => {
                        let t = &mut self.store.tunes[i];
                        t.chart = chart;
                        if t.key.is_empty() {
                            t.key = key;
                        }
                        if t.written_by.is_empty() && !composer.is_empty() {
                            t.written_by = composer;
                        }
                        self.chart_sugg.clear();
                        self.store_dirty = true;
                        self.set_note(&format!("FOUND THE CHANGES FOR {}", name.to_uppercase()));
                    }
                    Err((e, sugg)) => {
                        self.chart_sugg = sugg;
                        self.set_note(&format!("NO CHART FOR {}: {}", name.to_uppercase(), e.to_uppercase()));
                    }
                }
            }
            Msg::UpdateFound(r) => match r {
                Ok(Some(info)) => {
                    if self.upd.as_ref().is_none_or(|u| u.build < info.build) {
                        self.upd = Some(info.clone());
                        self.upd_state = 1;
                        self.bg(move |_| Msg::UpdateStaged(crate::update::stage(&info)));
                    }
                }
                Ok(None) => {
                    if crate::update::build() == 0 {
                        self.upd_note = "Updates are off: this is a development build (no build number).".to_string();
                    } else {
                        // (PREFERENCES says how long ago, from this)
                        self.upd_at = crate::unix_now();
                        self.upd_note.clear();
                        self.dirty = true;
                    }
                }
                Err(e) => {
                    api::log(&format!("update check: {}", e));
                    self.upd_note = format!("Last check failed: {}", e);
                    self.upd_state = 3;
                }
            },
            Msg::Menu(id) => self.run_named(&id),
            Msg::Credits(r) => {
                if let Some(c) = &mut self.credits {
                    c.1 = Some(r);
                }
            }
            Msg::HwCredits(id, r) => {
                if let Some(c) = self.hw_credits.as_mut().filter(|c| c.0 == id) {
                    c.1 = Some(r);
                }
            }
            Msg::WaList(r, more) => {
                self.wa_busy = false;
                match r {
                    Ok(list) => {
                        self.wa_end = list.len() < 30;
                        if more {
                            self.wa_list.extend(list);
                        } else {
                            self.wa_list = list;
                        }
                    }
                    Err(e) => self.set_err(format!("SKINS: {}", e)),
                }
            }
            Msg::WaSkin(r) => self.wear_skin(r, true),
            Msg::StudioDither(slot, key, img) => {
                if self.studio_dith_busy.get(slot).is_some_and(|b| b.0 == key) {
                    self.studio_dith_busy.remove(slot);
                    let cover = key.rsplit_once('|').map_or(key.as_str(), |(c, _)| c).to_string();
                    let img = std::sync::Arc::new(img);
                    let now = self.ctx.input(|i| i.time);
                    match self.studio_dith.get_mut(slot) {
                        // (another cover in the same place at the same size: the new one dissolves in over it)
                        Some(h) if h.0 != cover && h.3.size == img.size => {
                            self.studio_dith_anim.insert(slot, (h.3.clone(), img.clone(), now));
                            h.0 = cover;
                            h.1 = key;
                            h.3 = img;
                        }
                        _ => {
                            let tex = self.ctx.load_texture(format!("studio_dither_{}", slot), (*img).clone(), egui::TextureOptions::NEAREST);
                            self.studio_dith.insert(slot, (cover, key, tex, img));
                        }
                    }
                }
            }
            Msg::NpBlur(url, img) => {
                if url == self.np_blur_for {
                    self.np_blur = Some(self.ctx.load_texture("np_blur", img, egui::TextureOptions::LINEAR));
                }
            }
            Msg::Ambient(url, look, tint, r) => {
                // (Streaming: only its wash takes the album's colours)
                if crate::skin::style() == crate::skin::STYLE_STREAMING && url == self.amb_for {
                    let now = self.ctx.input(|i| i.time);
                    self.amb_from = self.amb_shown(now);
                    self.amb_t0 = now;
                    self.amb_tint = tint;
                }
                // (still worn, and still the cover playing)
                if crate::ambient_worn(self.wa_worn.as_ref()) && url == self.amb_for {
                    self.ambient = look;
                    let now = self.ctx.input(|i| i.time);
                    self.amb_from = self.amb_shown(now);
                    self.amb_t0 = now;
                    self.amb_tint = tint;
                    self.wear_skin(r, false);
                }
            }
            Msg::TagsSaved(r) => match r {
                Ok(name) => self.set_note(&format!("FILE TAGS UPDATED: {}", name)),
                Err(e) => self.set_err(format!("RENAMED IN BACKLINE, BUT COULDN'T UPDATE THE FILE: {}", e)),
            },
            Msg::BandSaved(r) => match r {
                Ok(p) => self.set_note(&format!("SAVED: {}", p)),
                Err(e) => self.set_err(format!("COULD NOT SAVE THE BACKING TRACK: {}", e)),
            },
            Msg::TourSong(r) => match r {
                Ok(path) => self.tour_put_on(path),
                Err(e) => crate::api::log(&format!("tour song: {}", e)),
            },
            Msg::IntroFile(f) => {
                if f.is_some() {
                    self.intro_file = f;
                    self.intro = 2;
                    self.dirty = true;
                    self.apply(Action::Intro(4));
                }
            }
            Msg::FontReady(r) => match r {
                Ok(_) => {
                    // kept on disk now: wear it if it is still the one wanted
                    self.apply_pl_font();
                    self.set_note("FONT READY");
                }
                Err(e) => self.set_err(format!("FONT: {}", e)),
            },
            Msg::Meta(id, found) => {
                crate::meta::set_detected(id, found);
                self.store.meta = crate::meta::saved();
                self.store_dirty = true;
                // the playing song's tempo just heard: the count-off can use it
                if self.bpm == 0 && self.cur_track().is_some_and(|t| t.id == id) {
                    if let Some(b) = crate::meta::get(id).and_then(|m| m.bpm) {
                        self.bpm = b as u32;
                        self.sync_loop();
                    }
                }
            }
            Msg::Tuning(id, r) => {
                self.tuning_busy = false;
                match r {
                    Err(e) => self.set_err(format!("TUNING CHECK FAILED: {}", e)),
                    Ok(Some((c, conf))) if conf >= 0.04 => {
                        self.tuning = Some((id, c, conf));
                        // the record's A, kept with the song (PITCH shows it and matches it to yours)
                        let hz = crate::meta::a4_of(c as f32);
                        crate::meta::set_a4(id, Some((hz * 10.0).round() / 10.0));
                        self.store_dirty = true;
                        let mut how = if c.abs() <= 4 {
                            "IT IS TUNED TO A440".to_string()
                        } else {
                            format!("THIS TRACK IS AT A = {:.1} HZ, {} CENTS {} OF A440", hz, c.abs(), if c > 0 { "SHARP" } else { "FLAT" })
                        };
                        if let Some(k) = crate::meta::get(id).and_then(|i| i.key) {
                            how += &format!(". KEY: {}", crate::meta::key_long(k).to_uppercase());
                        }
                        self.set_note(&how);
                    }
                    _ => {
                        self.tuning = Some((id, 0, -1.0));
                        self.set_note("COULDN'T DETECT THE TUNING: TOO LITTLE PITCHED MUSIC");
                    }
                }
            }
            Msg::UpdateStaged(r) => match r {
                Ok(()) => {
                    self.upd_state = 2;
                    self.set_note("UPDATE READY. CLICK THE BAR AT THE TOP");
                }
                Err(e) => {
                    api::log(&format!("update download: {}", e));
                    self.upd_state = 3;
                }
            },
            Msg::Live(q, r) => {
                self.chart_busy = false;
                if q == self.live_q {
                    match r {
                        Ok(found) => {
                            self.live = Some(found);
                            self.chart_sugg.clear();
                        }
                        Err((_, sugg)) => self.chart_sugg = sugg,
                    }
                }
            }
            Msg::BeatsBg(id, r) => {
                self.beat_known.insert(id, r.clone());
                // FIND BEAT was pressed before it was ready: answer it now
                if self.beat_wait == Some(id) {
                    self.beat_wait = None;
                    self.beat_busy = true;
                    let _ = self.tx.send(Msg::Beats(id, r.clone()));
                }
            }
            Msg::Beats(id, r) => {
                self.beat_busy = false;
                match r {
                    Some((period, phase, grid)) => {
                        self.beat_failed.remove(&id);
                        self.beat = Some((id, period, phase));
                        self.beat_grid = Some((id, grid, period));
                        self.mt_gen += 1;
                        self.set_note(&format!("BEAT FOUND: {:.0} BPM. NOW TURN ON LOCK TO TRACK", 60.0 / period));
                    }
                    None => {
                        self.beat_failed.insert(id);
                        self.mt_gen += 1;
                        self.set_note("NO STEADY BEAT FOUND. USING YOUR OWN TEMPO");
                    }
                }
            }
            _ => {}
        }
    }
}

/// Tidal turning songs away for being asked too often, in plain words, with about how long till it plays again.
fn slow_down() -> String {
    match crate::api::play_cooling() {
        Some(s) if s > 90 => format!("TIDAL IS ASKING BACKLINE TO SLOW DOWN. TIDAL SONGS PLAY AGAIN IN ABOUT {} MINUTES", s.div_ceil(60)),
        _ => "TIDAL IS ASKING BACKLINE TO SLOW DOWN. TIDAL SONGS PLAY AGAIN IN A MINUTE OR SO".to_string(),
    }
}
