//! MY TRACKS > LISTS: your playlists from Backline on your computer (pickup.rs keeps them over Wi-Fi). The playlists
//! on the phone first (tap one for its songs), then FROM YOUR COMPUTER: the code to type the first time, then how
//! it's going. Every playlist there is here and keeps up with it by itself (`pickup_tick`), the loops and bookmarks
//! on its songs too; nothing is downloaded until you SAVE (in a playlist: from the computer while it's near, else
//! from YouTube).

use crate::*;

impl App {
    /// Each frame: the playlists from your computer kept up with it (a look a few seconds after start, when the app
    /// comes back, and every few minutes while it's open), the computer's loops and bookmarks put on the songs that
    /// came, and copies nothing here uses any more taken off the phone.
    pub(crate) fn pickup_tick(&mut self) {
        // (a test phone: a file PICKUP_CODE in the app's outside folder, linked with the computer showing that code, once)
        if !self.pick.comp.linked() && !self.pick.busy() {
            if let Some(f) = std::env::var_os("BACKLINE_FILES").map(|d| std::path::PathBuf::from(d).join("PICKUP_CODE")) {
                if let Ok(code) = std::fs::read_to_string(&f) {
                    let _ = std::fs::remove_file(&f);
                    self.pick.link(code.trim());
                }
            }
        }
        self.pick.take();
        if std::mem::take(&mut self.pick.tidy) {
            self.drop_unused_copies();
        }
        let marks = self.pick.take_marks();
        if !marks.is_empty() {
            self.put_computer_marks(marks);
        }
        // (whether the computer is near: looked at every few seconds, nothing sent)
        if self.pick.near_at.map_or(true, |t| t.elapsed() >= Duration::from_secs(5)) {
            self.pick.near_at = Some(Instant::now());
            self.pick.near = self.pick.near_now();
        }
        if self.pick.busy() {
            // (what it's doing shows, and what it brings is put in place, without a touch)
            self.ctx.request_repaint_after(Duration::from_millis(500));
        } else if self.pick.auto_copy && self.pick.progress().there.is_some() {
            // (a test copy: every song saved from the computer)
            self.pick.auto_copy = false;
            let keys = self.pick.lists.iter().flat_map(|l| l.ckeys.iter().cloned()).collect();
            self.pick.save(keys);
        } else if self.pick.comp.linked() && (self.pick.soon || self.pick.checked.map_or(true, |t| t.elapsed() >= crate::pickup::CHECK_EVERY)) {
            // (SAVE from the computer, SHOW THEM: a look said out loud, what goes wrong shown)
            let quiet = !std::mem::take(&mut self.pick.soon);
            self.pick.checked = Some(Instant::now());
            let mine = self.marks_for_computer();
            self.pick.sync(quiet, mine);
        }
    }

    /// What goes back to the computer with the next look: on each of its songs here, the loops and bookmarks made or
    /// renamed on the phone, and its own removed here.
    fn marks_for_computer(&self) -> Vec<crate::pickup::PhoneMarks> {
        use crate::pickup::{PhoneLoop, PhoneMark, PhoneMarks};
        let mut out = Vec::new();
        for (vid, k) in &self.kept {
            let Some(&tid) = self.pick.comp.tids.get(vid) else { continue };
            let m = PhoneMarks {
                tid,
                loops: k.loops.iter().filter(|l| !l.pc).map(|l| PhoneLoop { name: l.name.clone(), a: l.a, b: l.b }).collect(),
                marks: k.marks.iter().filter(|m| !m.pc).map(|m| PhoneMark { t: m.t, name: m.name.clone() }).collect(),
                gone_loops: k.gone_loops.clone(),
                gone_marks: k.gone_marks.clone(),
            };
            if !(m.loops.is_empty() && m.marks.is_empty() && m.gone_loops.is_empty() && m.gone_marks.is_empty()) {
                out.push(m);
            }
        }
        out
    }

    /// The computer's loops and bookmarks on the songs that came from it, each put in place of the ones it sent before
    /// (the phone's own stay: `pickup::put_marks`).
    fn put_computer_marks(&mut self, marks: Vec<crate::pickup::SongMarks>) {
        let cur = self.cur.as_ref().map(|c| c.vid.clone());
        let mut changed = false;
        for m in marks {
            if !self.kept.contains_key(&m.song.vid) && m.loops.is_empty() && m.marks.is_empty() {
                continue;
            }
            let k = self.kept.entry(m.song.vid.clone()).or_default();
            if k.song.vid.is_empty() {
                k.song = m.song.clone();
            }
            if crate::pickup::put_marks(k, &m.loops, &m.marks) {
                changed = true;
                if k.at == 0 {
                    k.at = now_secs();
                }
                // (the song open: the loop or bookmark picked to delete may have moved)
                if cur.as_deref() == Some(m.song.vid.as_str()) {
                    self.sec_del = None;
                    self.mark_del = None;
                }
            }
        }
        if changed {
            self.save_kept();
        }
    }

    /// Songs copied from the computer that nothing here uses any more (taken out of their playlists there, or the
    /// playlist gone): off the phone, with the computer's loops and bookmarks on them. A song in Your Songs, liked,
    /// playing, or with loops, bookmarks or notes of your own keeps its copy.
    fn drop_unused_copies(&mut self) {
        let dir = crate::pickup::files_dir();
        let own = |k: &Kept| k.loops.iter().any(|l| !l.pc) || k.marks.iter().any(|m| !m.pc) || !k.notes.trim().is_empty();
        let used: std::collections::HashSet<&str> = self
            .pick
            .lists
            .iter()
            .flat_map(|l| l.songs.iter())
            .chain(self.songs.iter())
            .chain(self.liked.iter())
            .chain(self.cur.iter())
            .chain(self.kept.values().filter(|k| own(k)).map(|k| &k.song))
            .map(|s| s.path.as_str())
            .collect();
        let gone: std::collections::BTreeSet<String> =
            self.pick.comp.copied.values().filter(|h| !used.contains(h.as_str()) && std::path::Path::new(h).starts_with(&dir)).cloned().collect();
        if gone.is_empty() {
            return;
        }
        for h in &gone {
            let _ = std::fs::remove_file(h);
        }
        api::log(&format!("pickup: {} copies no playlist uses any more taken off the phone", gone.len()));
        self.pick.comp.copied.retain(|_, h| !gone.contains(h));
        save_json("computer.json", &self.pick.comp);
        let mut changed = false;
        for k in self.kept.values_mut().filter(|k| gone.contains(&k.song.path)) {
            k.loops.retain(|l| !l.pc);
            k.marks.retain(|m| !m.pc);
            k.gone_loops.clear();
            k.gone_marks.clear();
            changed = true;
        }
        if changed {
            self.save_kept();
        }
    }

    pub(crate) fn lists_ui(&mut self, ui: &mut egui::Ui) {
        self.pick.take();
        // ---- a playlist open: its songs
        if let Some(i) = self.pick.open.filter(|i| *i < self.pick.lists.len()) {
            self.list_open_ui(ui, i);
            return;
        }
        self.pick.open = None;
        egui::ScrollArea::vertical().id_salt("lists_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            // ---- the playlists on the phone
            let mut tapped = None;
            for (i, l) in self.pick.lists.iter().enumerate() {
                if list_row(ui, &l.name, &format!("{} {} · from {}", l.songs.len(), if l.songs.len() == 1 { "song" } else { "songs" }, l.from), ("list_row", i)) {
                    tapped = Some(i);
                }
            }
            if let Some(i) = tapped {
                self.pick.open = Some(i);
                self.pick.del_ask = false;
            }
            ui.add_space(4.0);
            section_header(ui, "FROM YOUR COMPUTER");
            self.computer_ui(ui);
            ui.add_space(12.0);
        });
    }

    /// Your computer: the code to type the first time (Preferences > SYNC on the computer shows it), then how the
    /// playlists from it are, what it's doing and what went wrong. In LISTS and in Settings.
    pub(crate) fn computer_ui(&mut self, ui: &mut egui::Ui) {
        self.pick.take();
        let pr = self.pick.progress();
        if pr.busy {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        if !self.pick.comp.linked() {
            crate::mine::hint(ui, "Your playlists from Backline on your computer, over Wi-Fi. On the computer, open Preferences and turn SYNC on. Then type the code it shows:");
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 80.0).min(180.0);
                let r = crate::songs::text_box(ui, &mut self.pick.code, w, "6-digit code", "pick_code");
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = self.pick.code.chars().filter(|c| c.is_ascii_digit()).count() == 6;
                if (retro_btn_w(ui, if pr.busy { "..." } else { "LINK" }, 70.0, pr.busy).clicked() || enter) && ready && !pr.busy {
                    ui.memory_mut(|m| m.surrender_focus(r.id));
                    self.pick.link(&self.pick.code.clone());
                    self.pick.code.clear();
                }
            });
        } else {
            let name = self.pick.comp.name.clone();
            // (the playlists here keep up with it by themselves: when they last were seen to)
            let ago = now_secs().saturating_sub(self.pick.comp.checked);
            let when = match ago {
                _ if self.pick.comp.checked == 0 => String::new(),
                0..=89 => " · up to date".to_string(),
                90..=5399 => format!(" · up to date {} min ago", (ago + 30) / 60),
                5400..=129_599 => format!(" · up to date {} h ago", (ago + 1800) / 3600),
                _ => format!(" · up to date {} days ago", (ago + 43_200) / 86_400),
            };
            dim_line(ui, &format!("Linked with {}{}", name, when), 1.0, pal().ink2);
            // (links shared to Backline that haven't gone yet)
            let waiting = crate::pickup::waiting_links().len();
            if waiting > 0 {
                let what = if waiting == 1 { "1 shared link".to_string() } else { format!("{} shared links", waiting) };
                dim_line(ui, &format!("{} waiting to go to {}", what, name), 1.0, pal().ink2);
            } else if cfg!(target_os = "android") {
                crate::mine::hint(ui, &format!("Share a YouTube video or a post to Backline from its app, and it's added on {}.", name));
            }
            crate::mine::hint(ui, &format!("Playlists from {} stay up to date here, with their loops and bookmarks. Nothing downloads until you save it in a playlist.", name));
            let hidden = self.pick.comp.hidden.len();
            if hidden > 0 {
                let what = if hidden == 1 { "1 playlist".to_string() } else { format!("{} playlists", hidden) };
                ui.horizontal_wrapped(|ui| {
                    dim_line_short(ui, &format!("{} taken off the phone", what));
                    if retro_btn(ui, "SHOW THEM", false).clicked() && !pr.busy {
                        self.pick.show_hidden();
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if retro_btn(ui, "LOOK AGAIN", false).clicked() && !pr.busy {
                    self.pick.soon = true;
                }
                if !pr.busy && retro_btn(ui, "UNLINK", false).clicked() {
                    self.pick.unlink();
                }
            });
        }
        // ---- what it's doing, and what went wrong
        if pr.busy {
            crate::mine::hint(ui, &pr.step);
            if pr.done > 0.0 {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
                inset(ui.painter(), r, pal().display);
                let f = Rect::from_min_size(r.min, Vec2::new(r.width() * pr.done.clamp(0.0, 1.0), r.height()));
                ui.painter().rect_filled(f.shrink(1.0), 0.0, pal().ink);
            }
        }
        if !pr.err.is_empty() {
            crate::mine::hint(ui, &pr.err);
        }
        if !pr.note.is_empty() {
            crate::mine::hint(ui, &pr.note);
        }
    }

    /// One playlist's songs: tap one to practise it (Previous and Next go through the playlist). One from the
    /// computer: SAVE on a song (and SAVE ALL) puts it on the phone, from the computer while it's near (or YouTube,
    /// picked; a song the computer couldn't send, from YouTube), else from YouTube; a song copied from it says SAVED,
    /// one asked for and on its way "...".
    fn list_open_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let l = self.pick.lists[i].clone();
        ui.horizontal(|ui| {
            if retro_btn_w(ui, "< LISTS", 72.0, false).clicked() {
                self.pick.open = None;
            }
            let ask = self.pick.del_ask;
            if retro_btn_w(ui, if ask { "SURE?" } else { "REMOVE" }, 76.0, ask).clicked() {
                if ask {
                    self.pick.remove(i);
                    return;
                }
                self.pick.del_ask = true;
            }
            dim_line(ui, &format!("{} · {}", l.name, l.songs.len()), 1.0, pal().ink2);
        });
        if self.pick.open.is_none() {
            return;
        }
        if l.songs.is_empty() {
            crate::mine::hint(ui, "None of this playlist's songs could be found yet.");
            return;
        }
        let comp = self.pick.comp.clone();
        let theirs = comp.linked() && l.from == comp.name && l.ckeys.len() == l.songs.len();
        let pc = theirs && self.pick.near && self.pick.from_pc;
        let busy = self.pick.busy();
        // what's not on the phone yet: the songs to save (from the computer: by its keys; asked for already, left out)
        let ckey = |j: usize| if theirs { l.ckeys.get(j).cloned().unwrap_or_default() } else { String::new() };
        let by_pc = |j: usize| pc && !ckey(j).is_empty() && !comp.no.contains(&ckey(j));
        let unsaved: Vec<usize> = (0..l.songs.len()).filter(|&j| !device::is_file(&l.songs[j].vid) && !saved(&l.songs[j].vid)).collect();
        if !unsaved.is_empty() {
            if theirs && self.pick.near {
                ui.horizontal_wrapped(|ui| {
                    dim_line_short(ui, "SAVE FROM");
                    if let Some(k) = segments(ui, &[comp.name.as_str(), "YouTube"], (!self.pick.from_pc) as usize) {
                        self.pick.from_pc = k == 0;
                    }
                });
            }
            let todo: Vec<usize> = unsaved.iter().copied().filter(|&j| !(pc && comp.want.contains(&ckey(j)))).collect();
            ui.horizontal_wrapped(|ui| {
                let size = if pc { self.pick.list_bytes(&l.name).filter(|b| *b > 0).map(|b| format!(" ({})", fmt_size(b))).unwrap_or_default() } else { String::new() };
                let label = format!("SAVE ALL {}{}", todo.len(), size);
                if !todo.is_empty() && retro_btn(ui, &label, false).clicked() {
                    let (here, yt): (Vec<usize>, Vec<usize>) = todo.iter().partition(|&&j| by_pc(j));
                    if !here.is_empty() {
                        self.pick.save(here.iter().map(|&j| ckey(j)).collect());
                    }
                    for &j in &yt {
                        self.save_song(&l.songs[j]);
                    }
                    self.set_note(&format!("Saving {} songs on this phone", todo.len()));
                }
            });
            crate::mine::hint(
                ui,
                &if pc {
                    format!("SAVE copies a song from {} as it has it: it plays with no connection, and its loops line up.", comp.name)
                } else if theirs && !self.pick.near {
                    format!("SAVE gets a song from YouTube. On the same Wi-Fi as {}, it can come from there.", comp.name)
                } else {
                    "SAVE gets a song from YouTube: it plays with no connection.".to_string()
                },
            );
        }
        // (songs on their way from the computer: how it's going, and what went wrong)
        let pr = self.pick.progress();
        if theirs && (pr.busy && l.ckeys.iter().any(|k| comp.want.contains(k)) || !pr.err.is_empty() || !pr.note.is_empty()) {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            for t in [if pr.busy { pr.step.as_str() } else { "" }, pr.err.as_str(), pr.note.as_str()] {
                if !t.is_empty() {
                    crate::mine::hint(ui, t);
                }
            }
        }
        // the songs: SAVE on each that isn't here (from the computer: ... while it's on its way, SAVED once here)
        let cur = self.cur.as_ref().map(|c| c.vid.clone());
        let (mut tapped, mut hearted, mut saving) = (None, None, None);
        egui::ScrollArea::vertical().id_salt(("list_songs", i)).auto_shrink([false, false]).show_rows(ui, 46.0, l.songs.len(), |ui, rows| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
            for j in rows {
                let s = &l.songs[j];
                let copied = device::is_file(&s.vid);
                let coming = theirs && !copied && comp.want.contains(&ckey(j));
                let side = if copied && theirs { "SAVED" } else if coming { if busy { "..." } else { "WAITING" } } else { "" };
                let hit = self.song_row(ui, s, cur.as_deref() == Some(s.vid.as_str()), side, true, !copied && !coming);
                if hit.heart {
                    hearted = Some(s.clone());
                } else if hit.save {
                    saving = Some(j);
                } else if hit.tap {
                    tapped = Some(s.clone());
                }
            }
        });
        if let Some(s) = hearted {
            self.toggle_like(&s);
        }
        if let Some(j) = saving {
            let k = ckey(j);
            if by_pc(j) {
                self.pick.save(vec![k]);
                self.set_note(&format!("Copying {} from {}", l.songs[j].title, comp.name));
            } else {
                self.save_song(&l.songs[j]);
            }
        }
        if let Some(s) = tapped {
            self.play_list = l.songs.clone();
            self.load(s, true);
            self.save_settings();
        }
    }
}

/// A short dim line, as wide as its words.
fn dim_line_short(ui: &mut egui::Ui, text: &str) {
    let w = (text_w(text, 1.3) + 10.0).min(ui.available_width() - 4.0).max(40.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
    ptext_fit(ui.painter(), Pos2::new(r.min.x + 2.0, r.center().y), Align::Min, text, 1.3, w - 4.0, pal().ink2);
}

/// A playlist as a row: its name, and a dim line under it. True when tapped.
fn list_row(ui: &mut egui::Ui, name: &str, sub: &str, id: impl std::hash::Hash) -> bool {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::click());
    let _ = id;
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, 0.0, pal().row_alt);
    }
    let th = Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.min.y + 5.0), Vec2::splat(36.0));
    p.rect_filled(th, 0.0, studio::ghost());
    crate::vicon::named(p, th.shrink(9.0), "note", studio::dim());
    p.rect_stroke(th, 0.0, Stroke::new(1.0_f32, pal().ink));
    let tx = th.max.x + 10.0;
    let tw = r.max.x - tx - 4.0;
    font::keep_caps(|| {
        ptext(p, Pos2::new(tx, r.min.y + 15.0), Align::Min, &fit(name, 1.35, tw), 1.35, pal().ink);
    });
    ptext(p, Pos2::new(tx, r.min.y + 33.0), Align::Min, &fit(sub, 1.1, tw), 1.1, pal().dim);
    resp.clicked()
}
