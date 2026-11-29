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
            self.pick.auto_copy = false;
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
                    // each of the computer's playlists, picked to copy or not
                    let mut flip = None;
                    for l in there.iter() {
                        let on = !self.pick.skip.contains(&l.name);
                        let label = format!("{} · {}", l.name, l.songs.len());
                        if check_box(ui, &label, on).clicked() {
                            flip = Some(l.name.clone());
                        }
                    }
                    if let Some(n) = flip {
                        if !self.pick.skip.remove(&n) {
                            self.pick.skip.insert(n);
                        }
                    }
                    // how much is new to copy
                    let mut seen = std::collections::BTreeSet::new();
                    let bytes: u64 = there
                        .iter()
                        .filter(|l| !self.pick.skip.contains(&l.name))
                        .flat_map(|l| l.songs.iter())
                        .filter(|s| s.kind == "file" && !self.pick.comp.copied.contains_key(&s.src) && seen.insert(s.src.clone()))
                        .map(|s| s.size)
                        .sum();
                    let picked = there.iter().any(|l| !self.pick.skip.contains(&l.name));
                    ui.horizontal_wrapped(|ui| {
                        let label = if bytes > 0 { format!("COPY TO PHONE ({})", fmt_size(bytes)) } else { "COPY TO PHONE".to_string() };
                        if retro_btn(ui, &label, false).clicked() && picked && !pr.busy {
                            self.pick.copy();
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
