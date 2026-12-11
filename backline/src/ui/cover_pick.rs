//! A cover for one of your own files, by your hand (right-click a song: Cover): CHOOSE A COVER looks online only
//! when you ask, and offers the file's own picture back; your own picture from this computer; or no cover (the
//! drawn one). Kept on this computer (`chosen`); written into the file only with Save Cover Inside the File.

use crate::api::Track;
use crate::sources::Src;
use crate::{pal, para, retro_btn, sub_menu, menu_item, title_line, Action, App, Msg, Tip};
use eframe::egui::{self, Sense, Stroke, Vec2};

/// The song whose cover is being chosen, and what was found for it.
pub(crate) struct CoverPick {
    pub(crate) id: i64,
    pub(crate) path: String,
    pub(crate) name: String,
    /// pictures found online (None: still looking)
    pub(crate) found: Option<Vec<String>>,
    /// the file brings a picture of its own
    pub(crate) own: bool,
}

/// The Cover items of a song's right-click menu, for your own files (`label`: the submenu's name as the menu writes
/// its items).
pub(crate) fn cover_items(ui: &mut egui::Ui, acts: &mut Vec<Action>, t: &Track, label: &str) {
    let mine = crate::tracks::FILE_IDS.lock().unwrap_or_else(|e| e.into_inner()).contains(&t.id);
    let Some(path) = t.cover.strip_prefix("file:").filter(|_| mine) else { return };
    let chosen = crate::chosen::get(std::path::Path::new(path), &t.artist, &t.album).is_some_and(|p| !p.is_empty());
    sub_menu(ui, label, |ui| {
        for (text, a) in [
            ("Choose a Cover...", Action::CoverChoose(t.id)),
            ("Use My Own Picture...", Action::CoverOwn(t.id)),
            ("No Cover", Action::CoverNone(t.id)),
        ] {
            if menu_item(ui, text) {
                acts.push(a);
                ui.close_menu();
            }
        }
        if chosen && menu_item(ui, "Save Cover Inside the File") {
            acts.push(Action::CoverIntoFile(t.id));
            ui.close_menu();
        }
    });
}

impl App {
    /// The file of one of your songs (None, with a note why, when it isn't on this computer).
    fn my_file(&mut self, id: i64) -> Option<String> {
        match self.srcmap.get(&id) {
            Some(Src::File(p)) if p.exists() => Some(p.to_string_lossy().to_string()),
            _ => {
                self.set_err("THAT SONG'S FILE ISN'T ON THIS COMPUTER".to_string());
                None
            }
        }
    }

    /// CHOOSE A COVER for a file: the panel opens at once, what's found online comes in behind it.
    pub(crate) fn cover_choose(&mut self, id: i64) {
        let Some(path) = self.my_file(id) else { return };
        let (title, artist, album) = self
            .store
            .files
            .iter()
            .find(|e| e.id == id)
            .map(|e| (e.title.clone(), e.artist.clone(), e.album.clone()))
            .or_else(|| self.cur_track().filter(|t| t.id == id).map(|t| (t.title, t.artist, t.album)))
            .unwrap_or_default();
        self.cover_pick = Some(CoverPick { id, path: path.clone(), name: title.clone(), found: None, own: false });
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let p = std::path::Path::new(&path);
            // (the names in the file first: what its cover is kept under)
            let (ta, tl) = crate::chosen::tag_names(p);
            let artist = if ta.trim().is_empty() { artist } else { ta };
            let album = if tl.trim().is_empty() { album } else { tl };
            let own = crate::sources::own_art_of(p).is_some();
            let found = crate::sources::cover_matches(&api, &artist, &album, &title).unwrap_or_default();
            let _ = tx.send(Msg::CoverMatches(id, found, own));
            ctx.request_repaint();
        });
    }

    /// A picture from this computer as a file's cover (and its album's).
    pub(crate) fn cover_own(&mut self, id: i64) {
        let Some(path) = self.my_file(id) else { return };
        let Some(pic) = rfd::FileDialog::new().set_title("Pick a picture for the cover").add_filter("Pictures", &["jpg", "jpeg", "png", "bmp"]).pick_file() else {
            return;
        };
        self.cover_set(path, Some(format!("img:{}", pic.to_string_lossy())));
    }

    /// No cover for a file (and its album): the drawn one.
    pub(crate) fn cover_none(&mut self, id: i64) {
        if let Some(path) = self.my_file(id) {
            self.cover_set(path, Some(String::new()));
        }
    }

    /// Set a file's cover (and its album's), off the window: a web address or "img:<a picture on this computer>",
    /// "" for none, None for the file's own picture again.
    pub(crate) fn cover_set(&mut self, path: String, pic: Option<String>) {
        self.cover_pick = None;
        let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let p = std::path::Path::new(&path);
            let (artist, album) = crate::chosen::tag_names(p);
            let res = (|| -> Result<String, String> {
                let kept = match pic.as_deref() {
                    None => None,
                    Some("") => Some(String::new()),
                    Some(src) => {
                        let bytes = match src.strip_prefix("img:") {
                            Some(f) => std::fs::read(f).map_err(|e| e.to_string())?,
                            // (shown in the panel, so most likely on disk already)
                            None => match std::fs::read(crate::cover_path(src)).ok().filter(|b| b.len() > 100) {
                                Some(b) => b,
                                None => api.fetch(src)?,
                            },
                        };
                        Some(crate::chosen::keep(&bytes)?)
                    }
                };
                let note = match kept.as_deref() {
                    None => "THE FILE'S OWN COVER AGAIN",
                    Some("") => "NO COVER",
                    Some(_) if album.trim().is_empty() => "COVER CHOSEN",
                    Some(_) => "COVER CHOSEN FOR THE ALBUM",
                };
                crate::chosen::set(p, &artist, &album, kept)?;
                Ok(note.to_string())
            })();
            let _ = tx.send(Msg::CoverDone(res));
            ctx.request_repaint();
        });
    }

    /// The chosen cover written into the file itself, so other players show it too.
    pub(crate) fn cover_into_file(&mut self, id: i64) {
        let Some(path) = self.my_file(id) else { return };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let p = std::path::Path::new(&path);
            let (artist, album) = crate::chosen::tag_names(p);
            let res = match crate::chosen::get(p, &artist, &album).filter(|c| !c.is_empty()) {
                None => Err("NO CHOSEN COVER TO SAVE".to_string()),
                Some(pic) => std::fs::read(&pic)
                    .map_err(|e| e.to_string())
                    .and_then(|b| crate::extras::write_cover(&path, b))
                    .map(|_| "COVER SAVED INSIDE THE FILE".to_string())
                    .map_err(|e| format!("COULDN'T SAVE THE COVER IN THE FILE: {}", e)),
            };
            let _ = tx.send(Msg::CoverDone(res));
            ctx.request_repaint();
        });
    }

    /// CHOOSE A COVER: the file's own picture (when it has one) and what was found online, big enough to tell
    /// apart; a click takes one. MY OWN PICTURE, NO COVER or CANCEL (ESC) below.
    pub(crate) fn cover_pick_panel(&mut self, ctx: &egui::Context) {
        let Some(c) = self.cover_pick.as_ref() else { return };
        let (id, path, name, found, own) = (c.id, c.path.clone(), c.name.clone(), c.found.clone(), c.own);
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        // Some(None): the file's own; Some(Some(address)): a picture found online
        let mut pick: Option<Option<String>> = None;
        let mut acts: Vec<Action> = Vec::new();
        let mut waiting = found.is_none();
        let t = ctx.input(|i| i.time) as f32;
        let mut opts: Vec<(String, Option<String>)> = Vec::new();
        if own {
            opts.push((format!("fileown:{}", path), None));
        }
        for u in found.iter().flatten() {
            opts.push((u.clone(), Some(u.clone())));
        }
        crate::credits::panel(ctx, "cover_pick", 520.0, |ui| {
            title_line(ui, "CHOOSE A COVER", 3.0, pal().ink);
            if !name.is_empty() {
                para(ui, &name, pal().ink2);
            }
            ui.add_space(8.0);
            let gap = 10.0;
            let side = ((ui.available_width() - 2.0 * gap) / 3.0).floor();
            for row in opts.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (url, what) in row {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
                        match self.images.get(url) {
                            Some(tex) => egui::Image::new(egui::load::SizedTexture::new(tex, r.size())).paint_at(ui, r),
                            None if self.images.failed(url) => crate::paint_drawn(ui.painter(), r, None, false),
                            None => {
                                waiting = true;
                                crate::paint_record(ui.painter(), r, Some(t));
                            }
                        }
                        if resp.hovered() {
                            ui.painter().rect_stroke(r.expand(3.0), 0.0, Stroke::new(2.0_f32, pal().accent));
                        }
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let resp = if what.is_none() { resp.tip("The file's own picture") } else { resp.tip("Found online") };
                        if resp.clicked() {
                            pick = Some(what.clone());
                        }
                    }
                });
                ui.add_space(gap);
            }
            match &found {
                None => para(ui, "Looking online...", pal().ink2),
                Some(f) if f.is_empty() => para(ui, "Nothing found online.", pal().ink2),
                _ => {}
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if retro_btn(ui, "MY OWN PICTURE", false).clicked() {
                    acts.push(Action::CoverOwn(id));
                }
                if retro_btn(ui, "NO COVER", false).clicked() {
                    acts.push(Action::CoverNone(id));
                }
                if retro_btn(ui, "CANCEL", false).clicked() {
                    close = true;
                }
            });
        });
        if waiting {
            ctx.request_repaint();
        }
        if let Some(what) = pick {
            self.cover_set(path, what);
        } else if close {
            self.cover_pick = None;
        }
        for a in acts {
            self.apply(a);
        }
    }
}
