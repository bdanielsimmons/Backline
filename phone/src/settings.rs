//! SETTINGS, as the desktop's Preferences has them: STORAGE (SAVING on or off, the saved songs, Clear Saved Songs),
//! YOUTUBE (yt-dlp's version, Update), SCREEN (Studio's screen colours).

use crate::*;

impl App {
    pub(crate) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        // the saved songs counted now and then (not every frame)
        let now = ui.input(|i| i.time);
        if now - self.stats_at > 2.0 {
            self.stats = saved_stats();
            self.stats_at = now;
        }
        egui::ScrollArea::vertical().id_salt("settings_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            // ---- everything bigger
            section_header(ui, "TEXT SIZE");
            if let Some(i) = segments(ui, &["Normal", "Large", "Largest"], self.text_size as usize) {
                self.text_size = i as u8;
                self.save_settings();
            }
            ui.add_space(8.0);
            // ---- your computer: linked here too (and in My Tracks > Lists, where its playlists go)
            section_header(ui, "YOUR COMPUTER");
            self.computer_ui(ui);
            if !self.pick.lists.is_empty() && retro_btn(ui, "OPEN YOUR LISTS", false).clicked() {
                self.mine_tab = 4;
                self.show(3);
            }
            ui.add_space(8.0);
            section_header(ui, "STORAGE");
            crate::mine::hint(ui, "Saving on: every song you add is kept on this phone and plays with no connection. Off: only the songs you press SAVE on.");
            ui.horizontal_wrapped(|ui| {
                if retro_btn(ui, if self.keep { "SAVING: ON" } else { "SAVING: OFF" }, self.keep).clicked() {
                    self.keep = !self.keep;
                    self.retry_saves();
                    self.save_settings();
                    let unsaved = self.songs.iter().filter(|s| !saved(&s.vid)).count();
                    self.set_note(&if !self.keep {
                        "Not saving new songs".to_string()
                    } else if unsaved > 0 {
                        format!("Saving songs to the phone. Your {} other songs are saved in the background", unsaved)
                    } else {
                        "Saving songs to the phone".to_string()
                    });
                }
                if self.ask_clear {
                    if retro_btn(ui, "DELETE THEM", true).clicked() {
                        clear_saved();
                        self.ask_clear = false;
                        self.retry_saves();
                        self.stats_at = -10.0;
                        self.set_note("Saved songs deleted (your songs, loops and bookmarks stay)");
                    }
                    if retro_btn(ui, "KEEP THEM", false).clicked() {
                        self.ask_clear = false;
                    }
                } else if retro_btn(ui, "CLEAR SAVED SONGS", false).clicked() {
                    self.ask_clear = true;
                }
            });
            let (n, bytes) = self.stats;
            let held = if n == 1 { "1 song".to_string() } else { format!("{} songs", n) };
            crate::mine::hint(ui, &format!("{} saved on this phone, {} used.", held, fmt_size(bytes)));
            // (songs saving: the line is in My Tracks > Saved)
            if self.saver_busy && retro_btn(ui, "SEE WHAT'S SAVING", false).clicked() {
                self.mine_tab = 1;
                self.show(3);
            }

            ui.add_space(8.0);
            // (an iPhone has no yt-dlp: songs come straight from YouTube, and your own files through the Files app)
            if cfg!(target_os = "ios") {
                section_header(ui, "YOUR FILES");
                crate::mine::hint(ui, "Put songs in the Files app, in On My iPhone > Backline (folders and all). They show in My Tracks > Files.");
            } else {
            section_header(ui, "YOUTUBE");
            if self.ytdlp_ver.is_none() && !self.ytdlp_busy {
                // (asked once each time Settings opens after a change)
                self.ytdlp_busy = true;
                self.spawn(|| Msg::YtdlpVersion(ytdlp::version()));
            }
            let ver = match &self.ytdlp_ver {
                Some(Ok(v)) => format!("yt-dlp {}, updated by itself daily.", v),
                Some(Err(e)) => format!("yt-dlp isn't working: {}", e),
                None => "Getting yt-dlp ready (the first time takes a little while)...".to_string(),
            };
            if matches!(self.ytdlp_ver, Some(Err(_))) {
                para(ui, &ver, pal().red);
            } else {
                crate::mine::hint(ui, &ver);
            }
            ui.horizontal_wrapped(|ui| {
                let busy = self.ytdlp_updating;
                if retro_btn(ui, if busy { "UPDATING..." } else { "UPDATE YT-DLP" }, false).clicked() && !busy {
                    self.ytdlp_busy = true;
                    self.ytdlp_updating = true;
                    self.ytdlp_note = "Looking for a newer yt-dlp...".to_string();
                    self.spawn(|| Msg::YtdlpUpdated(ytdlp::update()));
                }
            });
            if !self.ytdlp_note.is_empty() {
                para(ui, &self.ytdlp_note.clone(), pal().ink);
            }
            }

            ui.add_space(8.0);
            self.update_settings(ui);

            ui.add_space(8.0);
            section_header(ui, "SCREEN");
            let names: Vec<&str> = skin::STUDIO_SCREENS.iter().map(|s| s.0).collect();
            if let Some(i) = segments(ui, &names, self.screen as usize) {
                self.screen = i as u8;
                skin::STUDIO_SCREEN.store(self.screen, Ordering::Relaxed);
                self.wear();
                self.save_settings();
            }
            ui.add_space(16.0);
        });
    }
}
