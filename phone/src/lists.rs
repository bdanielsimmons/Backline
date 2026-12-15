//! MY TRACKS > LISTS: your playlists from Backline on your computer (pickup.rs copies them over Wi-Fi). The playlists
//! on the phone first (tap one for its songs), then FROM YOUR COMPUTER: the code to type the first time, then the
//! computer's playlists to pick from and COPY TO PHONE. Once on the phone they keep up with the computer by themselves
//! (`pickup_tick`), the loops and bookmarks on their songs too.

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
        if self.pick.busy() {
            // (what it's doing shows, and what it brings is put in place, without a touch)
            self.ctx.request_repaint_after(Duration::from_millis(500));
        } else if self.pick.comp.linked() && self.pick.checked.map_or(true, |t| t.elapsed() >= crate::pickup::CHECK_EVERY) {
            self.pick.checked = Some(Instant::now());
            let mine = self.marks_for_computer();
            self.pick.refresh(mine);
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

    /// Your computer: the code to type the first time (Preferences > SYNC on the computer shows it), then its
    /// playlists to pick from and COPY TO PHONE; what it's doing and what went wrong. In LISTS and in Settings.
    pub(crate) fn computer_ui(&mut self, ui: &mut egui::Ui) {
        self.pick.take();
        let pr = self.pick.progress();
        if pr.busy {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        // (linked: the computer's playlists looked at once a run, without being asked)
        if self.pick.comp.linked() && pr.there.is_none() && !pr.busy && pr.err.is_empty() && !self.pick.asked {
            self.pick.asked = true;
            self.pick.look();
        }
        if self.pick.auto_copy && pr.there.is_some() && !pr.busy {
            // (a test copy: every playlist picked)
            self.pick.auto_copy = false;
            self.pick.chosen = pr.there.as_ref().map(|t| t.iter().map(|l| l.name.clone()).collect());
            self.pick.copy();
        }
        if !self.pick.comp.linked() {
            crate::mine::hint(ui, "Copy your playlists from Backline on your computer, over Wi-Fi. On the computer, open Preferences and turn SYNC on. Then type the code it shows:");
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
            // (the playlists here keep up with it by themselves: when they last were seen to)
            let ago = now_secs().saturating_sub(self.pick.comp.checked);
            let when = match ago {
                _ if self.pick.comp.checked == 0 || !self.pick.lists.iter().any(|l| l.from == self.pick.comp.name) => String::new(),
                0..=89 => " · up to date".to_string(),
                90..=5399 => format!(" · up to date {} min ago", (ago + 30) / 60),
                5400..=129_599 => format!(" · up to date {} h ago", (ago + 1800) / 3600),
                _ => format!(" · up to date {} days ago", (ago + 43_200) / 86_400),
            };
            dim_line(ui, &format!("Linked with {}{}", self.pick.comp.name, when), 1.0, pal().ink2);
            // (links shared to Backline that haven't gone yet)
            let waiting = crate::pickup::waiting_links().len();
            if waiting > 0 {
                let what = if waiting == 1 { "1 shared link".to_string() } else { format!("{} shared links", waiting) };
                dim_line(ui, &format!("{} waiting to go to {}", what, self.pick.comp.name), 1.0, pal().ink2);
            } else if cfg!(target_os = "android") {
                crate::mine::hint(ui, &format!("Share a YouTube video or a post to Backline from its app, and it's added on {}.", self.pick.comp.name));
            }
            match &pr.there {
                Some(there) if there.is_empty() => crate::mine::hint(ui, "No playlists in Backline on your computer yet."),
                Some(there) => {
                    // (the first look: nothing picked but the playlists already here from this computer, so COPY
                    // brings their new songs; a phone fills up fast, so the rest wait to be picked)
                    if self.pick.chosen.is_none() {
                        let from = self.pick.comp.name.clone();
                        let here: std::collections::BTreeSet<String> =
                            self.pick.lists.iter().filter(|l| l.from == from && there.iter().any(|t| t.name == l.name)).map(|l| l.name.clone()).collect();
                        self.pick.chosen = Some(here);
                        if self.pick.auto_pick {
                            self.pick.chosen = Some(there.iter().map(|l| l.name.clone()).collect());
                        }
                    }
                    let chosen = self.pick.chosen.clone().unwrap_or_default();
                    crate::mine::hint(ui, "Pick playlists and press COPY TO PHONE. After that they keep up with your computer by themselves, loops and bookmarks too.");
                    // each of the computer's playlists: its name, how many songs, and how much room they take
                    let mut flip = None;
                    for l in there.iter() {
                        let n = l.songs.len();
                        let size = self.pick.new_bytes(std::iter::once(l));
                        let room = if size > 0 { format!(" · {}", fmt_size(size)) } else { String::new() };
                        let sub = format!("{} {}{}", n, if n == 1 { "song" } else { "songs" }, room);
                        if pick_row(ui, &l.name, &sub, chosen.contains(&l.name)).clicked() {
                            flip = Some(l.name.clone());
                        }
                    }
                    if let (Some(n), Some(c)) = (flip, self.pick.chosen.as_mut()) {
                        if !c.remove(&n) {
                            c.insert(n);
                        }
                    }
                    let chosen = self.pick.chosen.clone().unwrap_or_default();
                    // the songs: copied, Tidal and YouTube ones too (they play with no connection), or found on
                    // YouTube by name (almost no room)
                    ui.add_space(4.0);
                    label(ui, "THE SONGS", 0.0);
                    if let Some(i) = segments(ui, &["Copy Them", "Use YouTube"], self.pick.comp.youtube_only as usize) {
                        self.pick.comp.youtube_only = i == 1;
                        save_json("computer.json", &self.pick.comp);
                    }
                    crate::mine::hint(
                        ui,
                        if self.pick.comp.youtube_only {
                            "Each song is found on YouTube by its name: almost no room on the phone, but it needs a connection to play."
                        } else {
                            "The songs are copied to the phone, Tidal and YouTube ones too: they play with no connection, and take room. A song the computer hasn't saved, it gets first."
                        },
                    );
                    // what's picked, how much it takes, and the room the phone has (too much: COPY waits)
                    let picked: Vec<&crate::pickup::PhoneList> = there.iter().filter(|l| chosen.contains(&l.name)).collect();
                    let bytes = self.pick.new_bytes(picked.iter().copied());
                    let songs: usize = picked.iter().map(|l| l.songs.len()).sum();
                    let free = crate::pickup::free_space();
                    let too_big = free.is_some_and(|f| bytes > f.saturating_sub(crate::pickup::ROOM));
                    let mut line = String::new();
                    if !picked.is_empty() {
                        line = format!(
                            "Picked: {} {}, {} {}",
                            picked.len(),
                            if picked.len() == 1 { "playlist" } else { "playlists" },
                            songs,
                            if songs == 1 { "song" } else { "songs" }
                        );
                        if bytes > 0 {
                            line += &format!(", {} to copy", fmt_size(bytes));
                        }
                        line.push_str(". ");
                    }
                    if let Some(f) = free {
                        line += &format!("This phone has {} free.", fmt_size(f));
                    }
                    if !line.is_empty() {
                        crate::mine::hint(ui, line.trim());
                    }
                    if too_big {
                        para(ui, "That's more than this phone has room for. Pick fewer playlists, or Use YouTube.", pal().red);
                    }
                    let ready = !picked.is_empty() && !too_big;
                    ui.horizontal_wrapped(|ui| {
                        let label = if bytes > 0 { format!("COPY TO PHONE ({})", fmt_size(bytes)) } else { "COPY TO PHONE".to_string() };
                        if retro_btn(ui, &label, ready).clicked() && ready && !pr.busy {
                            self.pick.copy();
                        }
                        if !chosen.is_empty() && retro_btn(ui, "PICK NONE", false).clicked() {
                            self.pick.chosen = Some(Default::default());
                        }
                        if retro_btn(ui, "LOOK AGAIN", false).clicked() && !pr.busy {
                            self.pick.look();
                        }
                    });
                }
                None if !pr.busy => {
                    if retro_btn(ui, "SEE YOUR PLAYLISTS", false).clicked() {
                        self.pick.look();
                    }
                }
                None => {}
            }
            if !pr.busy && retro_btn(ui, "UNLINK", false).clicked() {
                self.pick.unlink();
            }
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

    /// One playlist's songs: tap one to practise it (Previous and Next go through the playlist).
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
            crate::mine::hint(ui, "None of this playlist's songs could be brought over.");
            return;
        }
        self.song_rows(ui, l.songs, ("list_songs", i), true);
    }
}

/// A playlist as a row: its name, and a dim line under it. True when tapped.
/// One of the computer's playlists to pick: a box, its name, and under it its songs and the room they take (each
/// cut to fit: never past the screen's edge).
fn pick_row(ui: &mut egui::Ui, name: &str, sub: &str, on: bool) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::click());
    let p = ui.painter();
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, 0.0, pal().row_alt);
    }
    let b = Rect::from_center_size(Pos2::new(r.min.x + 11.0, r.center().y), Vec2::splat(16.0));
    inset(p, b, pal().display);
    if on {
        pixmap(p, Pos2::new(b.min.x + 3.0, b.min.y + 4.0), 2.0, &CHECK[..], pal().ink);
    }
    let tx = r.min.x + 30.0;
    let tw = r.max.x - tx - 4.0;
    ptext(p, Pos2::new(tx, r.min.y + 13.0), Align::Min, &fit(name, 1.35, tw), 1.35, pal().ink);
    ptext(p, Pos2::new(tx, r.min.y + 31.0), Align::Min, &fit(sub, 1.1, tw), 1.1, pal().dim);
    resp
}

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
