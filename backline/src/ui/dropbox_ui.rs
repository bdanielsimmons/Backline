//! Files > DROPBOX: Backline as a Dropbox browser. Not signed in: a Browser choice (the default one, or any other
//! installed) and CONNECT DROPBOX, then a wait with COPY LINK (the sign-in page for any other browser). Signed in:
//! the top of their Dropbox, folders to go into, songs and videos that play with a click (fetched as they come up, a
//! video only its sound: `Src::Dropbox`), each with a save button (a check once it's in Files: kept in
//! dropbox_saved.json) and SAVE ALL with what it downloads; a shared link or a folder's address opens here too.
//! Saved files go to "From Dropbox" (next to Backline, like Saved loops) and into Files.

use crate::dropbox::{self, Browser, Folder, Item};
use crate::{choice_line, dim_line, menu_item, pal, retro_btn, Action, Msg, RowState, Tip};
use eframe::egui::{self, Sense, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// A file being downloaded to Files: bytes so far, of how many, and a flag to cancel it.
#[derive(Clone, Default)]
pub(crate) struct Job {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

/// The link box's id (text_field).
const F_DBX: u32 = 140;

#[derive(Default, PartialEq, Clone, Copy)]
pub(crate) enum Busy {
    #[default]
    No,
    SignIn,
    Look,
}

#[derive(Default)]
pub(crate) struct Dbx {
    pub open: bool,
    pub link: String,
    /// 0: the default browser; k: `browsers[k - 1]`
    pub browser: usize,
    pub browsers: Option<Vec<(String, PathBuf)>>,
    pub busy: Busy,
    /// the sign-in page's address, while waiting for the browser
    pub url: String,
    /// the songs and videos shown (the folder's, or a link's)
    pub found: Vec<Item>,
    pub err: String,
    /// files saved to Files (by `Item::key`: where it was saved), read once; the ones being saved
    pub saved: Option<HashMap<String, PathBuf>>,
    pub saving: HashMap<String, Job>,
    /// browsing: the folder shown (its path, and as written), the folders in it; None until the top is listed
    pub path: Option<(String, String)>,
    pub folders: Vec<Folder>,
    /// a file to play once its folder is listed (an address with ?preview=)
    pub want: Option<String>,
    /// folders listed this run (by path), shown again at once (the refresh button lists one anew)
    pub listed: HashMap<String, (Vec<Folder>, Vec<Item>)>,
}

pub(crate) enum DbxMsg {
    Url(String),
    SignedIn(Result<String, String>),
    Found(Result<Vec<Item>, String>),
    Listed(String, String, Result<(Vec<Folder>, Vec<Item>), String>),
    /// one file saved (its key, its name) or not
    Saved(String, String, Result<PathBuf, String>),
    /// the files' lengths, tempos and sound worked out (`dropbox::detail`), put in where they show
    Detailed(Vec<Item>),
}

fn saved_file() -> PathBuf {
    crate::api::config_dir().join("dropbox_saved.json")
}

/// What's been saved before and is still there.
fn read_saved() -> HashMap<String, PathBuf> {
    let mut m: HashMap<String, PathBuf> =
        std::fs::read_to_string(saved_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    m.retain(|_, p| p.exists());
    m
}

/// "From Dropbox" next to Backline (or in Music), like Saved loops.
fn folder() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("From Dropbox")));
    match beside {
        Some(d) if d.is_dir() || std::fs::create_dir_all(&d).is_ok() => d,
        _ => dirs::audio_dir().unwrap_or_else(crate::api::config_dir).join("From Dropbox"),
    }
}

/// Where Dropbox's songs are on this computer, to compare with (`inside`): Backline's "From Dropbox" (beside it and
/// in Music) and the Dropbox app's own folders (its info.json says where; else Dropbox in your home folder).
fn dropbox_places() -> &'static [String] {
    static PLACES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    PLACES.get_or_init(|| {
        let mut places: Vec<PathBuf> =
            std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("From Dropbox"))).into_iter().collect();
        places.push(dirs::audio_dir().unwrap_or_else(crate::api::config_dir).join("From Dropbox"));
        let mut infos: Vec<PathBuf> = [dirs::config_dir(), dirs::data_local_dir()]
            .into_iter()
            .flatten()
            .map(|d| d.join("Dropbox").join("info.json"))
            .collect();
        if let Some(h) = dirs::home_dir() {
            infos.push(h.join(".dropbox").join("info.json"));
            places.push(h.join("Dropbox"));
        }
        for f in infos {
            let Some(v) = std::fs::read_to_string(f).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else {
                continue;
            };
            // ("personal" and "business", each with its "path")
            if let Some(o) = v.as_object() {
                places.extend(o.values().filter_map(|a| a["path"].as_str()).map(PathBuf::from));
            }
        }
        places.iter().map(|p| compared(p)).collect()
    })
}

/// A path as it's compared: "/" between folders, no "/" at the end, and on Windows lower case.
fn compared(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// `p` inside one of `places` (compared paths).
fn inside(p: &Path, places: &[String]) -> bool {
    let s = compared(p);
    places.iter().any(|d| !d.is_empty() && s.len() > d.len() && s.starts_with(d.as_str()) && s.as_bytes()[d.len()] == b'/')
}

/// A file that came from Dropbox: saved from it here, or in the Dropbox app's folder (SOURCE says Dropbox).
pub(crate) fn from_dropbox(p: &Path) -> bool {
    inside(p, dropbox_places())
}

impl crate::App {
    /// Open the box (from + ADD, or a Dropbox link pasted elsewhere: looked up straight away).
    pub(crate) fn dropbox_open(&mut self, link: Option<String>) {
        self.sec = crate::Sec::Files;
        self.dbx.open = true;
        if let Some(l) = link {
            self.dbx.link = crate::links::untrack(l.trim());
            if dropbox::signed_in().is_some() {
                self.dropbox_look();
            }
        }
    }

    fn dropbox_look(&mut self) {
        let link = self.dbx.link.trim().to_string();
        // a folder's address from the browser bar: open it in the browser here
        if let Some((folder, file)) = dropbox::home_path(&link) {
            self.dbx.want = file;
            self.dbx.link.clear();
            self.dropbox_browse(folder.clone(), folder);
            return;
        }
        if !dropbox::is_link(&link) {
            self.dbx.err = "Paste a Dropbox link (Share > Copy link) or a folder's address".into();
            return;
        }
        self.dbx.err.clear();
        self.dbx.found.clear();
        // (a link's files take the browser's place until they're added)
        self.dbx.folders.clear();
        self.dbx.path = None;
        self.dbx.busy = Busy::Look;
        self.bg(move |_| Msg::Dbx(DbxMsg::Found(dropbox::look_up(&link))));
    }

    /// Show a folder of the person's Dropbox ("" the top).
    fn dropbox_browse(&mut self, path: String, shown: String) {
        self.dbx.err.clear();
        // (listed before this run: at once, nothing asked of Dropbox)
        if let Some((folders, items)) = self.dbx.listed.get(&path.to_lowercase()).cloned() {
            self.dbx.folders = folders;
            self.dbx.found = items;
            self.dbx.path = Some((path, shown));
            return;
        }
        self.dbx.busy = Busy::Look;
        self.bg(move |_| {
            let r = dropbox::browse(&path);
            Msg::Dbx(DbxMsg::Listed(path, shown, r))
        });
    }

    /// Work out the files' lengths, tempos and sound in the background (`DbxMsg::Detailed`).
    fn dropbox_detail(&mut self, items: Vec<Item>) {
        if items.is_empty() {
            return;
        }
        self.bg(move |_| Msg::Dbx(DbxMsg::Detailed(dropbox::detail(items))));
    }

    fn saved_map(&mut self) -> &mut HashMap<String, PathBuf> {
        self.dbx.saved.get_or_insert_with(read_saved)
    }

    /// The songs shown as a list to play: each plays from Dropbox when it comes up (a video only its sound), or from
    /// its saved copy.
    fn dropbox_tracks(&mut self) -> Vec<crate::Track> {
        let album = match &self.dbx.path {
            Some((_, shown)) if !shown.is_empty() => shown.rsplit('/').next().unwrap_or("Dropbox").to_string(),
            _ => "Dropbox".to_string(),
        };
        let saved = self.saved_map().clone();
        let mut out = Vec::new();
        for it in &self.dbx.found {
            let id = it.song_id();
            let src = match saved.get(&it.key()) {
                Some(p) => crate::Src::File(p.clone()),
                None => crate::Src::Dropbox(it.key()),
            };
            self.srcmap.insert(id, src);
            let title = std::path::Path::new(&it.name).file_stem().and_then(|s| s.to_str()).unwrap_or(&it.name).to_string();
            out.push(crate::Track {
                id,
                title,
                artist: "Dropbox".into(),
                album: album.clone(),
                duration: it.length as f32,
                ..Default::default()
            });
        }
        out
    }

    /// Save files into "From Dropbox" and add them to Files, one after another (a song that's played already
    /// from what's in the song store, not brought down again).
    pub(crate) fn dropbox_save(&mut self, items: Vec<Item>) {
        let saved = self.saved_map().clone();
        let items: Vec<Item> =
            items.into_iter().filter(|i| !saved.contains_key(&i.key()) && !self.dbx.saving.contains_key(&i.key())).collect();
        if items.is_empty() {
            return;
        }
        let jobs: Vec<(Item, Job)> = items.into_iter().map(|i| (i, Job::default())).collect();
        for (i, j) in &jobs {
            self.dbx.saving.insert(i.key(), j.clone());
        }
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let dir = folder();
            for (it, job) in jobs {
                let t0 = std::time::Instant::now();
                let r = if job.stop.load(Ordering::Relaxed) {
                    Err(crate::soundcopy::STOPPED.to_string())
                } else {
                    match crate::cache::get(it.song_id()) {
                        Some(b) => dropbox::save_from(&it, &dir, &b),
                        None => dropbox::import(&it, &dir, &job.done, &job.total, &job.stop),
                    }
                };
                match &r {
                    Ok(p) => crate::api::log(&format!(
                        "dropbox: saved {} -> {} in {:.1} s",
                        it.name,
                        p.display(),
                        t0.elapsed().as_secs_f32()
                    )),
                    Err(e) => crate::api::log(&format!("dropbox: saving {} failed: {}", it.name, e)),
                }
                let _ = tx.send(Msg::Dbx(DbxMsg::Saved(it.key(), it.name.clone(), r)));
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn dropbox_msg(&mut self, m: DbxMsg) {
        match m {
            DbxMsg::Url(u) => self.dbx.url = u,
            DbxMsg::SignedIn(r) => {
                self.dbx.busy = Busy::No;
                self.dbx.url.clear();
                match r {
                    Ok(name) => {
                        self.dbx.err.clear();
                        // (the top of their Dropbox, listed anew)
                        self.dbx.path = None;
                        self.dbx.found.clear();
                        self.dbx.folders.clear();
                        self.set_note(&if name.is_empty() {
                            "DROPBOX CONNECTED".to_string()
                        } else {
                            format!("DROPBOX CONNECTED: {}", name)
                        });
                        if dropbox::is_link(&self.dbx.link) {
                            self.dropbox_look();
                        }
                    }
                    Err(e) => self.dbx.err = cap(&e),
                }
            }
            DbxMsg::Listed(path, shown, r) => {
                self.dbx.busy = Busy::No;
                match r {
                    Ok((folders, items)) => {
                        self.dropbox_detail(items.clone());
                        self.dbx.listed.insert(path.to_lowercase(), (folders.clone(), items.clone()));
                        self.dbx.found = items;
                        self.dbx.folders = folders;
                        self.dbx.path = Some((path, shown));
                        // a file named in the address: played
                        if let Some(w) = self.dbx.want.take().map(|w| w.to_lowercase()) {
                            if let Some(k) = self.dbx.found.iter().position(|i| i.name.to_lowercase() == w) {
                                let tracks = self.dropbox_tracks();
                                self.apply(Action::Play(tracks, k));
                            }
                        }
                    }
                    Err(e) => self.dbx.err = cap(&e),
                }
            }
            DbxMsg::Found(r) => {
                self.dbx.busy = Busy::No;
                match r {
                    Ok(items) => {
                        self.dropbox_detail(items.clone());
                        self.dbx.found = items;
                    }
                    Err(e) => self.dbx.err = cap(&e),
                }
            }
            DbxMsg::Detailed(items) => {
                let by: HashMap<String, Item> = items.into_iter().map(|i| (i.key(), i)).collect();
                let fill = |list: &mut Vec<Item>| {
                    for it in list.iter_mut() {
                        if let Some(d) = by.get(&it.key()) {
                            *it = d.clone();
                        }
                    }
                };
                fill(&mut self.dbx.found);
                for (_, items) in self.dbx.listed.values_mut() {
                    fill(items);
                }
            }
            DbxMsg::Saved(key, name, r) => {
                self.dbx.saving.remove(&key);
                match r {
                    Ok(p) => {
                        self.saved_map().insert(key, p.clone());
                        let map = self.saved_map().clone();
                        if let Ok(s) = serde_json::to_string_pretty(&map) {
                            let _ = std::fs::write(saved_file(), s);
                        }
                        self.handle_paths(vec![p]);
                    }
                    // (cancelled: nothing to say)
                    Err(e) if e == crate::soundcopy::STOPPED => {}
                    Err(e) => self.dbx.err = format!("{}: {}", name, e),
                }
            }
        }
    }

    /// Files' DROPBOX tab.
    pub(crate) fn dropbox_box(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        if !dropbox::offered() {
            dim_line(ui, "DROPBOX ISN'T SET UP IN THIS COPY OF BACKLINE", 2.0, pal().ink2);
            return;
        }
        let busy = self.dbx.busy;
        match dropbox::signed_in() {
            None => {
                self.dbx.path = None;
                self.dbx.found.clear();
                self.dbx.folders.clear();
                self.dropbox_sign_in(ui, busy)
            }
            Some(name) => {
                ui.horizontal_wrapped(|ui| {
                    crate::label(
                        ui,
                        &if name.is_empty() { "Connected".to_string() } else { format!("Connected: {}", name) },
                        0.0,
                    );
                    if retro_btn(ui, "DISCONNECT", false).tip("Sign out of Dropbox").clicked() {
                        std::thread::spawn(dropbox::sign_out);
                        // (gone from the screen now; the sign-out finishes in the background)
                        self.dbx.found.clear();
                        self.dbx.folders.clear();
                        self.dbx.path = None;
                    }
                });
                self.dropbox_link(ui, busy);
            }
        }
        // Dropbox asked to slow down: how long till it goes on
        if let Some(w) = dropbox::wait_words() {
            dim_line(ui, &w, 2.0, pal().red);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        if !self.dbx.err.is_empty() {
            dim_line(ui, &self.dbx.err.to_uppercase(), 2.0, pal().red);
        }
        if busy != Busy::No {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn dropbox_sign_in(&mut self, ui: &mut egui::Ui, busy: Busy) {
        let found = self.dbx.browsers.get_or_insert_with(dropbox::browsers).clone();
        let mut names: Vec<&str> = vec!["Default browser"];
        names.extend(found.iter().map(|(n, _)| n.as_str()));
        if busy == Busy::SignIn {
            dim_line(ui, "SAY YES ON DROPBOX'S PAGE IN THE BROWSER...", 2.0, pal().ink2);
            ui.horizontal_wrapped(|ui| {
                if !self.dbx.url.is_empty()
                    && retro_btn(ui, "COPY LINK", false).tip("Sign-in page, for another browser").clicked()
                {
                    ui.ctx().copy_text(self.dbx.url.clone());
                    self.set_note("SIGN-IN LINK COPIED");
                }
                if retro_btn(ui, "CANCEL", false).clicked() {
                    dropbox::cancel_sign_in();
                }
            });
            return;
        }
        if let Some(k) = choice_line(ui, "dbx_browser", "Browser", &names, self.dbx.browser.min(names.len() - 1), 160.0) {
            self.dbx.browser = k;
        }
        if retro_btn(ui, "CONNECT DROPBOX", true).tip("Sign in on Dropbox's page").clicked() {
            let browser = match self.dbx.browser {
                0 => Browser::Default,
                k => found.get(k - 1).map(|(n, p)| Browser::App(n.clone(), p.clone())).unwrap_or(Browser::Default),
            };
            self.dbx.err.clear();
            self.dbx.busy = Busy::SignIn;
            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let (tx2, ctx2) = (tx.clone(), ctx.clone());
                let r = dropbox::sign_in(browser, move |u| {
                    let _ = tx2.send(Msg::Dbx(DbxMsg::Url(u)));
                    ctx2.request_repaint();
                });
                let _ = tx.send(Msg::Dbx(DbxMsg::SignedIn(r)));
                ctx.request_repaint();
            });
        }
    }

    fn dropbox_link(&mut self, ui: &mut egui::Ui, busy: Busy) {
        let mut look = false;
        ui.horizontal_wrapped(|ui| {
            let w = (ui.available_width() - 90.0).max(120.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, crate::bh()), Sense::hover());
            let o = crate::views::field(ui, &mut self.ed, F_DBX, &mut self.dbx.link, rect, "Paste a Dropbox link", false);
            if o.changed {
                self.dbx.err.clear();
            }
            if o.enter || retro_btn(ui, "OPEN", false).tip("Open a shared link or folder").clicked() {
                look = true;
            }
        });
        if look && busy == Busy::No {
            self.dropbox_look();
        }
        // the top of their Dropbox the first time, then wherever they go
        if self.dbx.path.is_none() && busy == Busy::No && self.dbx.found.is_empty() && self.dbx.err.is_empty() {
            self.dropbox_browse(String::new(), String::new());
        }
        let mut go: Option<(String, String)> = None;
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            match &self.dbx.path {
                Some((path, shown)) => {
                    // the way here, each step a click away: Dropbox / Jazz Lessons / Week 1
                    let lows: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
                    let names: Vec<&str> = shown.split('/').filter(|s| !s.is_empty()).collect();
                    let n = names.len().min(lows.len());
                    for k in 0..=n {
                        if k > 0 {
                            crate::label(ui, "/", 0.0);
                        }
                        let name = if k == 0 { "Dropbox" } else { names[k - 1] };
                        if retro_btn(ui, name, k == n).tip(if k == n { "This folder" } else { "Go to this folder" }).clicked()
                            && k < n
                        {
                            let at = |v: &[&str]| v[..k].iter().map(|s| format!("/{}", s)).collect::<String>();
                            go = Some((at(&lows), at(&names)));
                        }
                    }
                    ui.add_space(8.0);
                    if !path.is_empty() && retro_btn(ui, "UP", false).tip("Folder above").clicked() {
                        let up = |p: &str| p.rsplit_once('/').map(|(a, _)| a.to_string()).unwrap_or_default();
                        go = Some((up(path), up(shown)));
                    }
                    if crate::tools::ibutton(ui, "refresh", "Look again", false).clicked() && busy == Busy::No {
                        self.dbx.listed.remove(&path.to_lowercase());
                        go = Some((path.clone(), shown.clone()));
                    }
                }
                None if !self.dbx.found.is_empty() => {
                    crate::label(ui, "Shared link", 0.0);
                    if retro_btn(ui, "MY DROPBOX", false).tip("Back to your folders").clicked() {
                        go = Some((String::new(), String::new()));
                    }
                }
                None => {}
            }
        });
        if busy == Busy::Look {
            dim_line(ui, "LOOKING...", 2.0, pal().ink2);
        }
        // the folders, then the songs and videos (headed as Files' are)
        let full = ui.available_width();
        let mut n = 0;
        if !self.dbx.folders.is_empty() {
            crate::section_header(ui, "FOLDERS");
            ui.add_space(4.0);
            head_band(ui, full, None);
        }
        for f in &self.dbx.folders {
            if let Some(r) = crate::list_row(ui, n, None, || format!("{}/", f.name), String::new, RowState::Normal, false, false)
            {
                if r.clicked() {
                    go = Some((f.path.clone(), f.shown.clone()));
                }
            }
            n += 1;
        }
        if let Some((p, s)) = go {
            if busy == Busy::No {
                self.dbx.found.clear();
                self.dropbox_browse(p, s);
            }
            return;
        }
        if self.dbx.path.is_some() && self.dbx.folders.is_empty() && self.dbx.found.is_empty() && busy == Busy::No {
            dim_line(ui, "NO SONGS, VIDEOS OR FOLDERS HERE", 2.0, pal().ink2);
        }
        if self.dbx.found.is_empty() {
            return;
        }
        // the songs and videos: a click plays from there on; the button at each one's end downloads it into Files (a
        // check, pressed in, once it's there)
        crate::section_header(ui, "SONGS AND VIDEOS");
        let tracks = self.dropbox_tracks();
        let mut acts = Vec::new();
        ui.add_space(4.0);
        crate::play_buttons(ui, &tracks, &mut acts, false);
        ui.add_space(4.0);
        // (the button's column, the rows and their header kept clear of it)
        let bw = 30.0;
        let w = (full - bw - 4.0).max(80.0);
        head_band(ui, full, Some((w, bw)));
        let playing = self.cur_track().map(|t| t.id);
        let saved = self.saved_map().clone();
        let (mut play, mut save) = (None, None);
        for (k, it) in self.dbx.found.iter().enumerate() {
            let key = it.key();
            let size =
                if it.sound_only { format!("{} SOUND", dropbox::size_words(it.down)) } else { dropbox::size_words(it.down) };
            // how long it plays, then the size; the tempo by the name, where the file says it
            let size = if it.length > 0.0 { format!("{} · {}", long_time(it.length), size) } else { size };
            let name = if it.bpm > 0.0 { format!("{}  ·  {} BPM", it.name, it.bpm) } else { it.name.clone() };
            let state = if playing == Some(it.song_id()) { RowState::Playing } else { RowState::Normal };
            let left = ui.cursor().min.x;
            let row = ui
                .allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(w);
                    crate::list_row(ui, n + k, None, || name, || size, state, false, false)
                })
                .inner;
            let Some(r) = row else { continue };
            let rr = r.rect;
            let r = r.on_hover_text(if it.raw && it.sound_only {
                format!(
                    "Play {}\nThe sound only: {} of the {} video, {} the first time. It's uncompressed, as recorded (kept as FLAC, about half)",
                    it.name,
                    dropbox::size_words(it.down),
                    dropbox::size_words(it.size),
                    dropbox::time_words(it.time())
                )
            } else if it.sound_only {
                format!(
                    "Play {}\nThe sound only: {} of the {} video, {} the first time",
                    it.name,
                    dropbox::size_words(it.down),
                    dropbox::size_words(it.size),
                    dropbox::time_words(it.time())
                )
            } else {
                format!("Play {}\n{} the first time", it.name, dropbox::time_words(it.time()))
            });
            if r.clicked() {
                play = Some(k);
            }
            r.context_menu(|ui| {
                if menu_item(ui, "Play") {
                    play = Some(k);
                }
                if !saved.contains_key(&key) && menu_item(ui, "Download to Files") {
                    save = Some(k);
                }
            });
            let h = rr.height().min(26.0);
            let b = egui::Rect::from_min_size(egui::pos2(left + w + 4.0, rr.center().y - h / 2.0), Vec2::new(bw.min(h + 4.0), h));
            // downloading (to Files, or coming in to play): a ring filling up, an x under the pointer to cancel
            let job = self.dbx.saving.get(&key).cloned();
            let coming = crate::sources::load_of(it.song_id());
            if saved.contains_key(&key) {
                row_button(ui, b, ("dbx_dl", k), "check", "In Files", true);
            } else if let Some(j) = &job {
                let (d, t) = (j.done.load(Ordering::Relaxed), j.total.load(Ordering::Relaxed));
                if ring_button(ui, b, ("dbx_dl", k), d, t, "Downloading to Files · click to cancel").clicked() {
                    j.stop.store(true, Ordering::Relaxed);
                }
            } else if let Some((d, t, _)) = coming {
                if ring_button(ui, b, ("dbx_dl", k), d, t, "Getting it to play · click to cancel").clicked() {
                    crate::sources::stop_load(it.song_id());
                }
            } else if row_button(ui, b, ("dbx_dl", k), "download", "Download to Files", false).clicked() {
                save = Some(k);
            }
            if job.is_some() || coming.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        for a in acts {
            self.apply(a);
        }
        if let Some(k) = play {
            let tracks = self.dropbox_tracks();
            self.apply(Action::Play(tracks, k));
        }
        if let Some(k) = save {
            let it = self.dbx.found[k].clone();
            self.dropbox_save(vec![it]);
        }
        // the rest of them into Files: what that downloads first
        let left: Vec<&Item> =
            self.dbx.found.iter().filter(|i| !saved.contains_key(&i.key()) && !self.dbx.saving.contains_key(&i.key())).collect();
        ui.add_space(4.0);
        if !self.dbx.saving.is_empty() {
            let n = self.dbx.saving.len();
            dim_line(ui, &format!("DOWNLOADING {} {} TO FILES...", n, if n == 1 { "FILE" } else { "FILES" }), 2.0, pal().ink2);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        if left.len() < 2 {
            return;
        }
        let down: u64 = left.iter().map(|i| i.down).sum();
        let whole: u64 = left.iter().map(|i| i.size).sum();
        let all: Vec<Item> = left.into_iter().cloned().collect();
        let secs: f64 = all.iter().map(|i| i.time()).sum();
        // (wrapped, one size: never squeezed)
        let mut line =
            format!("{} not saved · {} to download, {}.", all.len(), dropbox::size_words(down), dropbox::time_words(secs));
        if whole > down + (1 << 20) {
            line.push_str(&format!(" The files are {}: only the videos' sound comes.", dropbox::size_words(whole)));
        }
        crate::para(ui, &line, pal().ink2);
        if retro_btn(ui, "DOWNLOAD ALL TO FILES", false).tip("Download them all and add to Files").clicked() {
            self.dropbox_save(all);
        }
    }
}

/// The band over a list, its headings in a colour that reads on it: NAME, and for the songs SIZE over the sizes and a
/// download mark over the buttons (`cols`: the rows' width, the buttons').
fn head_band(ui: &mut egui::Ui, full: f32, cols: Option<(f32, f32)>) {
    let (hr, _) = ui.allocate_exact_size(Vec2::new(full, 20.0 * crate::font::ui_scale()), Sense::hover());
    let p = ui.painter();
    crate::fill_rect(p, hr, pal().edge);
    let head = crate::readable_on(pal().edge, pal().accent);
    let cy = hr.center().y;
    crate::font::ptext(p, egui::pos2(hr.min.x + 8.0, cy), egui::Align::Min, "NAME", 2.0, head);
    if let Some((w, bw)) = cols {
        crate::font::ptext(p, egui::pos2(hr.min.x + w - 10.0, cy), egui::Align::Max, "LENGTH · SIZE", 2.0, head);
        let b = egui::Rect::from_center_size(egui::pos2(hr.min.x + w + 4.0 + bw / 2.0, cy), Vec2::splat(hr.height() * 0.7));
        crate::vicon::named(p, b, "download", head);
    }
}

/// A length as the lists show it: 5:03, 1:58:12.
fn long_time(secs: f64) -> String {
    let s = secs.round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A download under way, in a row's button: a ring filling up (turning, while its size isn't known yet); under the
/// pointer an x, to cancel it.
fn ring_button(ui: &mut egui::Ui, r: egui::Rect, id: (&str, usize), done: u64, total: u64, tip: &str) -> egui::Response {
    let resp = ui.interact(r, ui.id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let c = r.center();
    let rad = r.height() * 0.32;
    let w = (r.height() * 0.09).max(1.5);
    if resp.hovered() {
        crate::raised_h(p, r, resp.is_pointer_button_down_on(), true);
        let k = rad * 0.7;
        for (a, b) in [(egui::vec2(-k, -k), egui::vec2(k, k)), (egui::vec2(-k, k), egui::vec2(k, -k))] {
            p.line_segment([c + a, c + b], egui::Stroke::new(w, pal().red));
        }
        return resp.tip(tip);
    }
    p.circle_stroke(c, rad, egui::Stroke::new(w, pal().ink2.gamma_multiply(0.35)));
    let (from, span) = if total > 0 {
        (-std::f32::consts::FRAC_PI_2, std::f32::consts::TAU * (done as f32 / total as f32).clamp(0.0, 1.0))
    } else {
        // (not known yet: a quarter turning)
        (ui.input(|i| i.time) as f32 * 4.0, std::f32::consts::FRAC_PI_2)
    };
    let n = 32;
    let pts: Vec<egui::Pos2> = (0..=n)
        .map(|i| {
            let a = from + span * i as f32 / n as f32;
            c + egui::vec2(a.cos(), a.sin()) * rad
        })
        .collect();
    if span > 0.01 {
        p.add(egui::Shape::line(pts, egui::Stroke::new(w, pal().ink)));
    }
    let pct = match (done * 100).checked_div(total) {
        Some(p) => format!("{}% of {}", p.min(100), dropbox::size_words(total)),
        None => "starting".into(),
    };
    resp.on_hover_text(format!("{}\n{}", tip, pct))
}

/// A row's own button (at its end): raised, pressed in when `on` (a check once the file's in Files).
fn row_button(ui: &mut egui::Ui, r: egui::Rect, id: (&str, usize), icon: &str, tip: &str, on: bool) -> egui::Response {
    let resp = ui.interact(r, ui.id().with(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    crate::raised_h(p, r, on || resp.is_pointer_button_down_on(), resp.hovered());
    let s = r.height() * 0.62;
    crate::vicon::named(p, egui::Rect::from_center_size(r.center(), Vec2::splat(s)), icon, pal().ink);
    resp.tip(tip)
}

/// An error as a sentence: its first letter up.
fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_in_dropbox_folders_are_told_apart() {
        let places = vec![compared(Path::new("C:/Users/me/Dropbox")), compared(Path::new("D:/Music/From Dropbox/"))];
        assert!(inside(Path::new("C:/Users/me/Dropbox/tingly and numb.mp3"), &places));
        assert!(inside(Path::new("D:/Music/From Dropbox/Week 1/a.m4a"), &places));
        assert!(!inside(Path::new("C:/Users/me/Dropbox Old/a.mp3"), &places), "a folder that only starts the same");
        assert!(!inside(Path::new("C:/Users/me/Dropbox"), &places), "the folder itself");
        assert!(!inside(Path::new("C:/Users/me/Downloads/a.mp3"), &places));
        if cfg!(windows) {
            assert!(inside(Path::new(r"c:\users\ME\dropbox\b.wav"), &places), "Windows paths: either slash, any case");
        }
    }
}
