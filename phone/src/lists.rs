//! MY TRACKS > LISTS: your playlists from Backline on your computer (pickup.rs copies them over Wi-Fi). The playlists
//! on the phone first (tap one for its songs), then FROM YOUR COMPUTER: the code to type the first time, then the
//! computer's playlists to pick from and COPY TO PHONE (again later for what's new).

use crate::*;

impl App {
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
            dim_line(ui, &format!("Linked with {}", self.pick.comp.name), 1.0, pal().ink2);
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
                    crate::mine::hint(ui, "Pick the playlists to put on this phone. Nothing is copied until you press COPY TO PHONE.");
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
                    let too_big = free.is_some_and(|f| bytes > f.saturating_sub(500_000_000));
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
