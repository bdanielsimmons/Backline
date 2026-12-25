//! Packs and shared lists over the dimmed app: a pack being opened (pick its pieces, UNLOCK), the export / import
//! preview (what's in the file, what's new to you, what can't play here). Declared in views.rs.

use super::*;

impl App {
    /// A pack being opened, over the dimmed app: each piece in it, ticked (one that would replace yours starts
    /// unticked, and says so), then UNLOCK or cancel. Its loops and playlists come after, in the import window.
    pub(crate) fn pack_panel(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let Some(mut p) = self.pack_in.take() else { return };
        // the practice version's download, for this computer
        const PRACTICE_FILE: &str = if cfg!(target_os = "macos") { "BACKLINE-PRACTICE-MAC.TAR.GZ" } else { "BACKLINE-PRACTICE.EXE" };
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("pack_dim"))).rect_filled(
            screen,
            0.0,
            egui::Color32::from_black_alpha(170),
        );
        let mut close = false;
        egui::Area::new(egui::Id::new("pack_panel")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(
            ctx,
            |ui| {
                crate::widgets::float_frame(ui, "", egui::Frame::none().fill(pal().panel).stroke(egui::Stroke::new(2.0_f32, pal().edge)).inner_margin(16.0), |ui| {
                    ui.set_width(440.0_f32.min(screen.width() - 40.0));
                    title_line(ui, "OPEN A PACK", 3.0, pal().ink);
                    para(ui, "Choose what to import. Each item unlocks its part of the app.", pal().ink2);
                    ui.add_space(4.0);
                    for part in p.parts.iter_mut() {
                        let label = if part.replaces { format!("{}  (REPLACES YOURS)", part.label) } else { part.label.clone() };
                        if crate::check_box(ui, &label, part.on).clicked() {
                            part.on = !part.on;
                        }
                    }
                    if p.share.is_some() {
                        para(ui, "Loops & playlists are picked next. They're added, never replaced.", pal().ink2);
                    }
                    if p.parts.iter().any(|x| x.replaces && x.on) {
                        para(ui, "A checked item marked REPLACES YOURS replaces the one you have.", pal().red);
                    }
                    // the plain player has no DIARY, MY PLAN, LINES or READING: say so, rather than unlock into nothing
                    if !crate::practice_tools() && !p.parts.is_empty() {
                        crate::views::dim_line(
                            ui,
                            "THIS IS THE PLAIN PLAYER: MY PLAN, THE BOOKS, LINES AND CHORD MELODIES ARE IN THE PRACTICE VERSION.",
                            1.0,
                            pal().red,
                        );
                        crate::views::dim_line(
                            ui,
                            &format!("GET {} FROM THE RELEASES PAGE. WHAT YOU UNLOCK HERE SHOWS UP THERE.", PRACTICE_FILE),
                            1.0,
                            pal().red,
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if retro_btn(ui, "UNLOCK", false).clicked() {
                            acts.push(Action::PackUnlock);
                        }
                        if retro_btn(ui, "CANCEL", false).clicked() {
                            close = true;
                        }
                    });
                });
            },
        );
        if !(close || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.pack_in = Some(p);
        }
    }

    /// The export / import preview, over the dimmed app: what is in the file (songs, loops, playlists) and, for an
    /// import, what is new to you and what can't play here - then go ahead or cancel.
    pub(crate) fn share_panel(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let Some((importing, s)) = self.share_view.clone() else {
            self.share_pick = None;
            return;
        };
        // everything ticked to begin with
        if self.share_pick.is_none() {
            let songs = s.loops.iter().filter(|(_, l)| !l.is_empty()).map(|(id, _)| *id).collect();
            let lists = s.playlists.iter().map(|p| p.name.clone()).collect();
            self.share_pick = Some((songs, lists));
        }
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("share_dim"))).rect_filled(
            screen,
            0.0,
            egui::Color32::from_black_alpha(170),
        );
        let mut songs: Vec<(i64, String, usize)> = s
            .loops
            .iter()
            .filter(|(_, l)| !l.is_empty())
            .map(|(id, l)| {
                let name = s.songs.get(id).map(|v| format!("{} - {}", v.artist, v.title)).unwrap_or_else(|| "a song".into());
                (*id, name, l.len())
            })
            .collect();
        songs.sort_by(|a, b| a.1.cmp(&b.1));
        let lists: Vec<(String, usize)> = s.playlists.iter().map(|p| (p.name.clone(), p.items.len())).collect();
        let (picked_songs, picked_lists) = self.share_pick.clone().unwrap_or_default();
        let n_loops: usize = songs.iter().filter(|x| picked_songs.contains(&x.0)).map(|x| x.2).sum();
        let n_songs = songs.iter().filter(|x| picked_songs.contains(&x.0)).count();
        let n_lists = lists.iter().filter(|x| picked_lists.contains(&x.0)).count();
        // what an import would add, counting only what's ticked
        let took = if importing {
            let mut t = s.clone();
            t.loops.retain(|id, _| picked_songs.contains(id));
            t.songs.retain(|id, _| picked_songs.contains(id));
            t.playlists.retain(|p| picked_lists.contains(&p.name));
            Some(self.store.preview_share(&t))
        } else {
            None
        };
        let mut pick = self.share_pick.take().unwrap_or_default();
        let newer = s.version > store::SHARE_VERSION;
        let mut close = false;
        // above the dimming (which is on the foreground layer)
        egui::Area::new(egui::Id::new("share_panel"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                crate::widgets::float_frame(
                    ui, "", egui::Frame::none().fill(pal().panel).stroke(egui::Stroke::new(2.0_f32, pal().edge)).inner_margin(16.0),
                    |ui| {
                        ui.set_width(520.0_f32.min(screen.width() - 40.0));
                        title_line(
                            ui,
                            if importing { "IMPORT LOOPS & PLAYLISTS" } else { "EXPORT LOOPS & PLAYLISTS" },
                            3.0,
                            pal().ink,
                        );
                        para(ui, &format!("SELECTED: {} LOOPS ON {} SONGS, {} PLAYLISTS", n_loops, n_songs, n_lists), pal().ink);
                        ui.horizontal_wrapped(|ui| {
                            let all_songs: std::collections::HashSet<i64> = songs.iter().map(|x| x.0).collect();
                            let all_lists: std::collections::HashSet<String> = lists.iter().map(|x| x.0.clone()).collect();
                            if retro_btn(ui, "EVERYTHING", false).clicked() {
                                pick = (all_songs.clone(), all_lists.clone());
                            }
                            if retro_btn(ui, "ALL LOOPS", false).tip("Loops only").clicked() {
                                pick = (all_songs.clone(), std::collections::HashSet::new());
                            }
                            if retro_btn(ui, "ALL PLAYLISTS", false).tip("Playlists only").clicked() {
                                pick = (std::collections::HashSet::new(), all_lists.clone());
                            }
                            if retro_btn(ui, "NONE", false).clicked() {
                                pick = Default::default();
                            }
                        });
                        if let Some(t) = &took {
                            para(
                                ui,
                                &format!(
                                    "NEW: {} LOOPS, {} PLAYLISTS, {} SONGS FOR YOUR EXISTING PLAYLISTS",
                                    t.loops, t.playlists, t.items
                                ),
                                pal().ink,
                            );
                            if t.relinked > 0 {
                                para(ui, &format!("{} FILES WILL BE MATCHED TO YOUR OWN COPIES", t.relinked), pal().ink2);
                            }
                            if t.missing > 0 {
                                para(
                                    ui,
                                    &format!("{} FILES AREN'T ON THIS COMPUTER. THEIR LOOPS ARE IMPORTED BUT WON'T PLAY.", t.missing),
                                    pal().ink2,
                                );
                            }
                            if t.tidal > 0 && !self.api.has_token() {
                                para(ui, &format!("{} TIDAL SONGS NEED A TIDAL LOGIN TO PLAY", t.tidal), pal().ink2);
                            }
                        }
                        if newer {
                            para(
                                ui,
                                "MADE BY A NEWER VERSION OF BACKLINE, SO SOME ITEMS MAY BE SKIPPED. UPDATE TO IMPORT EVERYTHING.",
                                pal().red,
                            );
                        }
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height((screen.height() * 0.45).max(120.0)).show(ui, |ui| {
                            if !songs.is_empty() {
                                section_header(ui, "LOOPS");
                                for (id, name, n) in &songs {
                                    let on = pick.0.contains(id);
                                    let label = format!("{}  ({} {})", name, n, if *n == 1 { "LOOP" } else { "LOOPS" });
                                    if crate::check_box(ui, &label, on).clicked() {
                                        if on {
                                            pick.0.remove(id);
                                        } else {
                                            pick.0.insert(*id);
                                        }
                                    }
                                }
                            }
                            if !lists.is_empty() {
                                section_header(ui, "PLAYLISTS");
                                for (name, n) in &lists {
                                    let on = pick.1.contains(name);
                                    if crate::check_box(ui, &format!("{}  ({} SONGS)", name, n), on).clicked() {
                                        if on {
                                            pick.1.remove(name);
                                        } else {
                                            pick.1.insert(name.clone());
                                        }
                                    }
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let go = if importing { "IMPORT" } else { "SAVE..." };
                            if retro_btn(ui, go, false).clicked() {
                                acts.push(if importing { Action::ShareTake } else { Action::ShareSave });
                            }
                            if retro_btn(ui, "CANCEL", false).clicked() {
                                close = true;
                            }
                        });
                    },
                );
            });
        self.share_pick = Some(pick);
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.share_view = None;
            self.share_pick = None;
        }
    }

    /// Take your loops and playlists to another computer: a file to save, send however you like, and open there.
    pub(crate) fn share_buttons(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.horizontal_wrapped(|ui| {
            if retro_btn(ui, "EXPORT LOOPS & PLAYLISTS...", false)
                .tip("Save loops and playlists to a file")
                .clicked()
            {
                acts.push(Action::ShareExport);
            }
            if retro_btn(ui, "IMPORT...", false)
                .tip("Import from a file · Adds, never replaces")
                .clicked()
            {
                acts.push(Action::ShareImport);
            }
        });
    }
}
