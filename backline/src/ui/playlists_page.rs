//! LISTS > PLAYLISTS: your playlists, one playlist's page (SAVE TO TIDAL, a link's songs), and the offer on a Mac
//! to bring in Music's playlists. Declared in views.rs.

use super::*;

impl App {
    // ------------------------------------------------------------ PLAYLISTS
    pub(crate) fn playlists_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.add_space(6.0);
        if let Some(i) = self.pl_open.filter(|&i| i < self.store.playlists.len()) {
            self.playlist_detail(ui, acts, i);
            return;
        }
        title_line(ui, "PLAYLISTS", 3.0, pal().ink);
        title_line(ui, "your own lists, mixing Tidal, SoundCloud, YouTube and files", 2.0, pal().ink2);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let w = (ui.available_width() - 78.0).max(80.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
            let o = field(ui, &mut self.ed, F_NEW_PL, &mut self.new_pl, rect, "New playlist name", false);
            // the New Playlist panel: a name, a picture, in Backline or on Tidal
            if o.enter || retro_btn_w(ui, "NEW", 70.0, false).tip("New playlist").clicked() {
                acts.push(Action::PlaylistNew(None));
            }
        });
        // a playlist from another app: its songs found on Tidal (or YouTube, without Tidal)
        ui.horizontal_wrapped(|ui| {
            let w = (ui.available_width() - 110.0).max(80.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
            let o = field(ui, &mut self.ed, F_PL_LINK, &mut self.pl_link, rect, "Apple Music or Spotify playlist link", false);
            let busy = self.pl_importing;
            let go = retro_btn_w(ui, if busy { "FINDING..." } else { "FIND SONGS" }, 102.0, false)
                .tip("Find the songs on Tidal or YouTube")
                .clicked();
            if (o.enter || go) && !busy {
                acts.push(Action::PlaylistImport(self.pl_link.trim().to_string()));
            }
        });
        // (a Mac: your playlists in Apple's Music app, brought in)
        if cfg!(target_os = "macos") {
            ui.horizontal_wrapped(|ui| {
                let busy = self.music_importing;
                if retro_btn(ui, if busy { "BRINGING IN..." } else { "FROM MUSIC" }, busy)
                    .tip("Bring in your playlists from Apple's Music app · Songs that aren't files here are found on Tidal or YouTube")
                    .clicked()
                    && !busy
                {
                    acts.push(Action::MusicImport);
                }
            });
        }
        self.share_buttons(ui, acts);
        ui.horizontal_wrapped(|ui| {
            if retro_btn(ui, "SAVE QUEUE AS PLAYLIST", false)
                .tip("Save queue as playlist")
                .clicked()
            {
                acts.push(Action::PlaylistFromQueue);
            }
        });
        if self.store.playlists.is_empty() {
            para(ui, "Right-click a song and choose ADD TO PLAYLIST. Playlists are saved on this PC.", pal().ink2);
        }
        ui.add_space(4.0);
        // your playlists, filtered by name as you type
        let filter = self.lib_filter.trim().to_string();
        if !self.store.playlists.is_empty() {
            self.filter_box(ui, "Filter your playlists");
        }
        let order: Vec<usize> = if filter.is_empty() {
            (0..self.store.playlists.len()).collect()
        } else {
            crate::filtered(&filter, &self.store.playlists, |p| vec![p.name.clone()], 4)
        };
        if !filter.is_empty() && order.is_empty() && !self.store.playlists.is_empty() {
            title_line(ui, "No playlists match.", 2.0, pal().ink2);
        }
        for (row, &i) in order.iter().enumerate() {
            let pl = &self.store.playlists[i];
            let n = pl.items.len();
            // its own picture, else its first song's cover
            let cover = if pl.art.is_empty() { pl.items.iter().map(|v| v.cover.clone()).find(|c| !c.is_empty()).unwrap_or_default() } else { crate::new_playlist::art_url(&pl.art) };
            crate::row_art(&cover);
            crate::row_names(&pl.name, "", &pl.name);
            let link = pl.link.clone();
            if let Some(r) =
                list_row(ui, row, Some(i + 1), || pl.name.clone(), || format!("{} tracks", n), RowState::Normal, false, false)
            {
                if r.clicked() {
                    acts.push(Action::PlaylistOpen(Some(i)));
                }
                r.context_menu(|ui| {
                    // (brought in from a link: that link, to open or copy)
                    if !link.is_empty() {
                        crate::link_item(ui, acts, Some(link.clone()));
                    }
                    // (the panel has its description and cover too)
                    if menu_item(ui, "Rename...") {
                        acts.push(Action::PlaylistEdit(i));
                        ui.close_menu();
                    }
                    if menu_item(ui, "Delete This Playlist") {
                        acts.push(Action::PlaylistDelete(i));
                        ui.close_menu();
                    }
                });
            }
        }
        ui.add_space(20.0);
    }

    pub(crate) fn playlist_detail(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, pi: usize) {
        let name = self.store.playlists[pi].name.clone();
        ui.horizontal_wrapped(|ui| {
            if retro_btn(ui, "< ALL PLAYLISTS", false).clicked() {
                acts.push(Action::PlaylistOpen(None));
            }
            if retro_btn(ui, "RENAME / EDIT", false).tip("Name, description and cover").clicked() {
                acts.push(Action::PlaylistEdit(pi));
            }
            // brought in from a link: songs added there since come in (checked by itself once a day when it's opened)
            if !self.store.playlists[pi].link.is_empty() {
                let busy = self.pl_updating == Some(pi);
                if retro_btn(ui, if busy { "CHECKING..." } else { "CHECK FOR NEW SONGS" }, false)
                    .tip("Get new songs from the original playlist")
                    .clicked()
                    && !busy
                {
                    acts.push(Action::PlaylistUpdate(pi, false));
                }
                let day = 24 * 3600;
                if (crate::unix_now() as i64) - self.store.playlists[pi].checked > day && self.pl_updating.is_none() && !self.offline {
                    acts.push(Action::PlaylistUpdate(pi, true));
                }
            }
            // all Tidal songs: the same playlist on your Tidal account
            let items = &self.store.playlists[pi].items;
            if !items.is_empty()
                && items.iter().all(|v| v.kind == "tidal")
                && self.api.has_token()
                && !self.offline
                && retro_btn(ui, "SAVE TO TIDAL", false).tip("Copy playlist to Tidal").clicked()
            {
                acts.push(Action::PlaylistNewFrom(name.clone(), items.iter().map(|v| v.to_track()).collect(), true));
            }
        });
        // its cover (a record while it has none) beside the name; a click picks one
        ui.add_space(4.0);
        let url = crate::new_playlist::art_url(&self.store.playlists[pi].art);
        let desc = self.store.playlists[pi].desc.clone();
        ui.horizontal_top(|ui| {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(140.0), Sense::click());
            crate::paint_page_art(ui, &mut self.images, &url, r, false);
            if resp.hovered() {
                let band = Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 24.0), r.max);
                ui.painter().rect_filled(band, 0.0, egui::Color32::from_black_alpha(170));
                ptext_fit(ui.painter(), band.center(), Align::Center, if url.is_empty() { "ADD A COVER" } else { "CHANGE COVER" }, 1.4, r.width() - 10.0, egui::Color32::WHITE);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Action::PlaylistEdit(pi));
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                title_line(ui, &name.to_uppercase(), 3.0, pal().ink);
                if !desc.is_empty() {
                    para(ui, &desc, pal().ink2);
                }
            });
        });
        let items = self.store.playlists[pi].items.clone();
        title_line(ui, &format!("{} tracks (right-click one to move or remove it)", items.len()), 2.0, pal().ink2);
        ui.add_space(4.0);
        if items.is_empty() {
            para(ui, "Empty. Right-click a song and choose ADD TO PLAYLIST.", pal().ink2);
            return;
        }
        let order = crate::tracks::sort_order(items.len(), |i, c| {
            let v = &items[i];
            crate::tracks::song_sort_key(v.id, &v.title, &v.artist, &v.album, v.dur, &v.kind, c)
        });
        let sorted = crate::tracks::sort_now().is_some();
        // (played in the order shown)
        let tracks: Vec<Track> = order.iter().map(|&i| items[i].to_track()).collect();
        crate::set_list_link(&self.store.playlists[pi].link);
        play_buttons(ui, &tracks, acts, false);
        ui.add_space(4.0);
        let playing = self.cur_track().map(|t| t.id);
        let art = crate::row_arts_on();
        col_header(ui, true, art);
        for (pos, &k) in order.iter().enumerate() {
            let v = &items[k];
            let state = if playing == Some(v.id) { RowState::Playing } else { RowState::Normal };
            let stored = v.kind == "file" || cache::has(v.id);
            crate::row_heart(self.liked.contains(&v.id));
            crate::row_stems(v.id);
            crate::row_lyrics(v.id);
            if art {
                crate::row_art(&store::file_cover(&v.kind, &v.src, &v.cover));
                crate::row_names(&v.title, &v.artist, &v.album);
            }
            // a loop shows as its name and where it is, the song after it
            let title = match v.loop_ab {
                Some((a, b)) => format!("LOOP: {} ({}-{})  {}", v.loop_name, fmt_time(a), fmt_time(b), v.title),
                None => v.title.clone(),
            };
            let len = v.loop_ab.map_or(v.dur, |(a, b)| b - a);
            let r = list_row(
                ui,
                pos,
                Some(pos + 1),
                || track_cells(v.id, &title, &v.artist, &v.album, crate::tracks::ext_kind(&v.kind, &v.src)),
                || if col_on(2) { fmt_time(len) } else { String::new() },
                state,
                false,
                stored,
            );
            if crate::heart_clicked() {
                acts.push(Action::ToggleLike(v.to_track()));
            }
            if let Some(r) = r {
                if r.clicked() {
                    match v.loop_ab {
                        // a loop plays looping, from its start
                        Some(ab) => acts.push(Action::PlaySaved(v.clone(), Some(ab))),
                        None => acts.push(Action::Play(tracks.clone(), pos)),
                    }
                }
                let tidal = self.ext_of(v.id).is_none();
                let liked = self.liked.contains(&v.id);
                r.context_menu(|ui| {
                    let t = v.to_track();
                    if v.loop_ab.is_some() && menu_item(ui, "Play the Whole Song") {
                        acts.push(Action::PlaySaved(v.clone(), None));
                        ui.close_menu();
                    }
                    crate::song_items(ui, acts, &t, liked, tidal);
                    // (moving a song: only in the list's own order)
                    if !sorted && k > 0 && menu_item(ui, "Move Up") {
                        acts.push(Action::PlaylistMove(pi, k, -1));
                        ui.close_menu();
                    }
                    if !sorted && k + 1 < items.len() && menu_item(ui, "Move Down") {
                        acts.push(Action::PlaylistMove(pi, k, 1));
                        ui.close_menu();
                    }
                    let ext = self.ext_of(v.id);
                    crate::link_item(ui, acts, crate::track_link(&t, ext.as_ref()));
                    if menu_item(ui, "Remove from This Playlist") {
                        acts.push(Action::PlaylistRemove(pi, k));
                        ui.close_menu();
                    }
                });
            }
        }
        ui.add_space(20.0);
    }

    /// A Mac with a Music library, the first time (after the tour): an offer to bring in your playlists from Music.
    /// Asked once; FROM MUSIC in PLAYLISTS brings them in any time.
    pub(crate) fn music_offer_bar(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        if !cfg!(target_os = "macos") || self.music_offered || !self.tour_seen || self.tour.is_some() || self.frames < 60 {
            return;
        }
        if !self.music_offer {
            static LOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if LOOKED.swap(true, std::sync::atomic::Ordering::Relaxed) || !crate::music_app::has_library() {
                return;
            }
            self.music_offer = true;
        }
        egui::Area::new(egui::Id::new("music_offer"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 36.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if retro_btn(ui, "BRING IN YOUR PLAYLISTS FROM MUSIC", true)
                        .tip("Your Music playlists in Backline · Songs that aren't files here are found on YouTube or Tidal")
                        .clicked()
                    {
                        acts.push(Action::MusicImport);
                    }
                    if retro_btn(ui, "NO THANKS", false).tip("FROM MUSIC in LIBRARY > PLAYLISTS brings them in later").clicked() {
                        self.music_offer = false;
                        self.music_offered = true;
                        self.dirty = true;
                    }
                });
            });
    }
}
