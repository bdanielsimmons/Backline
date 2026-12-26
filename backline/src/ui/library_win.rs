//! The library window: sign-in, the search box, the log, the BACKLINE page and menu, the player bar under the
//! library, the page body and the toast. Beside it, declared here: eq_view.rs, skins_page.rs, side_nav.rs.

use super::*;

#[path = "eq_view.rs"]
mod eq_view;
#[path = "skins_page.rs"]
mod skins_page;
#[path = "side_nav.rs"]
mod side_nav;
use side_nav::*;

/// The side list's (and Now Playing's) shade in a skin's library: between the list's colour and the window's
/// ground, so it sits a step apart from the page in any skin.
pub(crate) fn side_tone() -> Color32 {
    pal().display.lerp_to_gamma(pal().app_bg, 0.55)
}

/// A fine line between parts of one surface: the text colour, faint (it shows on light and dark skins alike).
pub(crate) fn divider() -> Color32 {
    pal().ink2.gamma_multiply(0.22)
}

/// The now-playing bar narrower than this (points): no room for the song beside the controls, which go under it.
const NOW_BAR_WRAP: f32 = 460.0;
/// The controls' own row then.
const NOW_BAR_ROW2: f32 = 44.0;

/// The height the now-playing bar adds, `w` wide: its controls' row when it's too narrow for them beside the song.
fn now_bar_extra(w: f32) -> f32 {
    if w < NOW_BAR_WRAP {
        NOW_BAR_ROW2
    } else {
        0.0
    }
}

impl App {
    pub(crate) fn login_ui(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let full = ui.max_rect();
        let inner = Rect::from_center_size(full.center(), Vec2::new(480.0, 270.0));
        window_deco(ui, inner, "BACKLINE");
        let p = ui.painter();
        let c = inner.center();
        // the name with a mark either side of it, sized to the name (not to a fixed spot)
        let (title, tpx, ty) = ("BACKLINE", 4.0, c.y - 88.0);
        let half = crate::font::text_w(title, tpx) / 2.0;
        let mpx = 2.4;
        let m = mpx * 9.0;
        logo_mark(p, Pos2::new(c.x - half - 14.0 - m, ty - m / 2.0), mpx);
        logo_mark(p, Pos2::new(c.x + half + 14.0, ty - m / 2.0), mpx);
        ptext(p, Pos2::new(c.x, ty), Align::Center, title, tpx, pal().ink);
        if practice_tools() {
            ptext(p, c + Vec2::new(0.0, -56.0), Align::Center, "A retro player for Tidal and more", 2.0, pal().ink2);
            ptext(p, c + Vec2::new(0.0, -36.0), Align::Center, "PRACTICE EDITION: LOOP, SLOW DOWN, LEARN TUNES", 1.0, pal().dim);
        } else {
            ptext(p, c + Vec2::new(0.0, -50.0), Align::Center, "A retro player for Tidal and more", 2.0, pal().ink2);
        }
        match self.auth {
            Auth::LoggingIn => match &self.login_code {
                Some((code, url)) => {
                    ptext(p, c + Vec2::new(0.0, -6.0), Align::Center, "Approve the login in your browser", 2.0, pal().ink);
                    ptext(p, c + Vec2::new(0.0, 34.0), Align::Center, code, 5.0, pal().ink);
                    let b = Rect::from_center_size(c + Vec2::new(0.0, 86.0), Vec2::new(300.0, 30.0));
                    let r =
                        ui.interact(b, ui.id().with("relink"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    raised_h(ui.painter(), b, r.is_pointer_button_down_on(), r.hovered());
                    ptext(ui.painter(), b.center(), Align::Center, "Open link again", 2.0, pal().ink);
                    if r.clicked() {
                        let _ = webbrowser::open(url);
                    }
                }
                None => {
                    ptext(p, c + Vec2::new(0.0, 24.0), Align::Center, "Contacting Tidal...", 2.0, pal().ink);
                }
            },
            _ => {
                let b = Rect::from_center_size(c + Vec2::new(0.0, 30.0), Vec2::new(320.0, 44.0));
                let r = ui.interact(b, ui.id().with("login"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                raised_h(ui.painter(), b, r.is_pointer_button_down_on(), r.hovered());
                ptext(ui.painter(), b.center(), Align::Center, "LOG IN WITH TIDAL", 3.0, pal().ink);
                if r.clicked() {
                    acts.push(Action::StartLogin);
                }
                let b2 = Rect::from_center_size(c + Vec2::new(0.0, 80.0), Vec2::new(320.0, 30.0));
                let r2 = ui.interact(b2, ui.id().with("skip"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                raised_h(ui.painter(), b2, r2.is_pointer_button_down_on(), r2.hovered());
                let skip = "USE WITHOUT TIDAL";
                ptext(ui.painter(), b2.center(), Align::Center, skip, 2.0, pal().ink2);
                if r2.clicked() {
                    acts.push(Action::Offline(true));
                }
                if !self.login_err.is_empty() {
                    let er = Rect::from_center_size(c + Vec2::new(0.0, 116.0), Vec2::new(430.0, 22.0));
                    inset(ui.painter(), er, pal().display);
                    marquee(ui, er, &self.login_err, 2.0, pal().red);
                }
            }
        }
    }

    /// The Tidal search box: the same text box as everywhere (select, Ctrl+A, copy and paste), Enter searches.
    pub(crate) fn search_input(&mut self, ui: &mut egui::Ui, rect: Rect, acts: &mut Vec<Action>) {
        const F_SEARCH: u32 = crate::tools::F_SEARCH;
        // something else took the keyboard away (the command palette opening)
        if !self.search_focus && self.ed.id == F_SEARCH {
            self.ed.id = 0;
        }
        let o = crate::views::field(ui, &mut self.ed, F_SEARCH, &mut self.search, rect, "Search Tidal", false);
        self.search_focus = self.ed.id == F_SEARCH;
        if o.enter {
            acts.push(Action::Search(self.search.clone()));
        }
    }

    pub(crate) fn log_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            if retro_btn(ui, "COPY LOG", false).clicked() {
                acts.push(Action::CopyLog);
            }
            if retro_btn(ui, "CLOSE", false).clicked() {
                self.side = None;
            }
        });
        ui.add_space(4.0);
        let w = ui.available_width() - 24.0;
        let text = crate::api::log_text();
        let mut lines: Vec<(String, bool)> = Vec::new();
        for l in text.lines() {
            let bad = l.contains("ERROR") || l.contains("PANIC") || l.contains("DECODE") || l.contains("failed");
            for piece in wrap(l, 2.0, w) {
                lines.push((piece, bad));
            }
        }
        let rh = 20.0;
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show_rows(
            ui,
            rh,
            lines.len(),
            |ui, range| {
                for i in range {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rh), Sense::hover());
                    let (txt, bad) = &lines[i];
                    ptext(
                        ui.painter(),
                        Pos2::new(rect.min.x + 6.0, rect.center().y),
                        Align::Min,
                        txt,
                        2.0,
                        if *bad { pal().red } else { pal().ink },
                    );
                }
            },
        );
    }

    /// The BACKLINE tab: the skins, then everything about the app itself (preferences, help and tours, where
    /// tracks are stored, the log, your Tidal account).
    pub(crate) fn backline_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            title_line(ui, "BACKLINE", 3.0, pal().ink);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if retro_btn(ui, "PREFERENCES", false).tip("Updates, audio, zoom and shortcuts").clicked() {
                    acts.push(Action::TogglePrefs);
                }
                if retro_btn(ui, "WHAT'S NEW", false).tip("Release notes").clicked() {
                    acts.push(Action::News);
                }
                if retro_btn(ui, "HELP AND TOURS", false).tip("Help and tours  (F1)").clicked() {
                    acts.push(Action::ToggleHelp);
                }
            });
            ui.add_space(14.0);
            title_line(ui, "TIDAL ACCOUNT", 3.0, pal().ink);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if self.offline {
                    if retro_btn(ui, "LOG IN TO TIDAL", false)
                        .tip("Log in to Tidal")
                        .clicked()
                    {
                        acts.push(Action::Offline(false));
                    }
                } else if retro_btn(ui, "LOG OUT", false).clicked() {
                    acts.push(Action::Logout);
                }
            });
            ui.add_space(14.0);
            title_line(ui, "SKIN", 3.0, pal().ink);
            ui.add_space(6.0);
            self.skin_now(ui, acts);
            ui.add_space(20.0);
        });
    }

    /// RECENT: the songs played in Backline, newest first, by day - every one, cached or not (Tidal's own history
    /// only hears of what streams from it, and isn't open to Backline).
    fn recent_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.add_space(6.0);
        title_line(ui, "RECENT", 3.0, pal().ink);
        // played here, by day
        section_header(ui, "RECENTLY PLAYED");
        if self.store.recent.is_empty() {
            dim_line(ui, "NOTHING YET. SONGS YOU PLAY APPEAR HERE", 1.0, pal().dim);
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let day = |at: u64| -> &'static str {
            let ago = now.saturating_sub(at);
            if ago < 86_400 {
                "TODAY"
            } else if ago < 2 * 86_400 {
                "YESTERDAY"
            } else if ago < 7 * 86_400 {
                "THIS WEEK"
            } else {
                "EARLIER"
            }
        };
        let recent = &self.store.recent;
        let playing = self.cur_track().map(|t| t.id);
        let mut i = 0;
        while i < recent.len() {
            let label = day(recent[i].1);
            let n = recent[i..].iter().take_while(|r| day(r.1) == label).count();
            dim_line(ui, label, 1.0, pal().ink2);
            let tracks: Vec<Track> = recent[i..i + n].iter().map(|r| r.0.to_track()).collect();
            crate::tracks_list(ui, &tracks, playing, &self.liked, None, &self.srcmap, acts);
            ui.add_space(6.0);
            i += n;
        }
        ui.add_space(20.0);
    }

    /// The BACKLINE menu, next to HOME and LIBRARY: skins (and Winamp skins), preferences, help, storage, the log.
    /// What the BACKLINE menu holds (also opened by a Winamp skin's own options button). True once something
    /// was picked, so the menu can close.
    pub(crate) fn app_menu_items(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) -> bool {
        ui.set_min_width(240.0);
        let before = acts.len();
        let mut done = false;
        if menu_item(ui, &self.bound_tip("Visuals, full screen", &[crate::prefs::Cmd::Visuals])) {
            acts.push(Action::Visuals);
        }
        // what the player's chips do, for a skin's deck (it has none)
        if self.wa_art.is_some() && !self.mini {
            if menu_item(ui, "Now Playing") {
                acts.push(Action::ToggleArt);
            }
            if practice_tools()
                && menu_item(ui, if self.practice { "Listen (practice tools off)" } else { "Practice (loop, slow down)" })
            {
                acts.push(Action::TogglePractice);
            }
            if menu_item(ui, if self.lib_hidden { "Show Library" } else { "Hide Library" }) {
                acts.push(Action::ToggleLibrary);
            }
            if menu_item(ui, if self.wa_guide { "Button Guide  (on)" } else { "Button Guide (name each button)" }) {
                self.wa_guide = !self.wa_guide;
                self.dirty = true;
            }
            if menu_item(ui, if self.wa_outline { "Button Outlines  (on)" } else { "Button Outlines (when pointing)" }) {
                self.wa_outline = !self.wa_outline;
                self.dirty = true;
            }
            ui.add_space(4.0);
        }
        // the window: keep it on top, the mini player and back
        if menu_item(ui, if self.go_offline { "Go Online" } else { "Go Offline (only what's on this computer)" }) {
            acts.push(Action::GoOffline(!self.go_offline));
        }
        if menu_item(ui, if self.pinned { "Always on Top  (on)" } else { "Always on Top" }) {
            acts.push(Action::TogglePin);
        }
        // the sleep timer: fades out and stops (the minutes left while it runs)
        let left = self.sleep_at.map(|t| t.saturating_duration_since(std::time::Instant::now()).as_secs().div_ceil(60));
        let title = match left {
            Some(m) => format!("Sleep Timer  ({} min left)", m),
            None => "Sleep Timer".to_string(),
        };
        crate::sub_menu(ui, &title, |ui| {
            for n in [0u32, 15, 30, 45, 60, 90] {
                let mark = if self.sleep_mins == n && (n == 0) == self.sleep_at.is_none() { "* " } else { "  " };
                let label = if n == 0 { "Off".to_string() } else { format!("{} min", n) };
                if menu_item(ui, &format!("{}{}", mark, label)) {
                    acts.push(Action::Sleep(n));
                    ui.close_menu();
                }
            }
        });
        if menu_item(ui, if self.mini { "Exit Mini Player" } else { "Mini Player" }) {
            acts.push(Action::ToggleMini);
        }
        if menu_item(ui, if self.fullscreen { "Exit full screen  (F11)" } else { "Full screen  (F11)" }) {
            acts.push(Action::ToggleFullscreen);
        }
        if menu_item(ui, "Preferences") {
            acts.push(Action::TogglePrefs);
        }
        if menu_item(ui, "Help and tours  (F1)") {
            acts.push(Action::ToggleHelp);
        }
        if menu_item(ui, "Storage") {
            acts.push(Action::ToggleCacheView);
        }
        let log_on = self.side == Some(Side::Log);
        if menu_item(ui, if log_on { "Log  (close)" } else { "Log" }) {
            if log_on {
                self.side = None;
            } else {
                self.side = Some(Side::Log);
                self.show_eq = false;
            }
            done = true;
        }
        // the way to the Skins page
        let wa_label = "> All Skins".to_string();
        if menu_item(ui, &wa_label) && self.side != Some(Side::Skins) {
            acts.push(Action::WaOpen);
        }
        ui.add_space(4.0);
        let worn = self.wa_worn.clone();
        let recent = self.wa_recent.clone();
        skin_menu(ui, acts, worn.as_ref(), &recent);
        done || acts.len() != before
    }

    /// The now-playing bar (a skin worn): the cover, the song and who, a heart, how far in - in the skin's colours.
    /// Click it for NOW PLAYING. Narrower than `NOW_BAR_WRAP`, the controls take a row of their own under the song
    /// (`now_bar_extra` more height), never over the cover.
    fn now_bar(&mut self, ui: &mut egui::Ui, bar: Rect, tr: &crate::api::Track, acts: &mut Vec<Action>) {
        let id = ui.id().with("now_bar");
        let resp = ui
            .interact(bar, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(self.bound_tip("Now Playing", &[crate::prefs::Cmd::Art]));
        let p = ui.painter().clone();
        // the window's foot: a shade apart from the page, a fine line over it
        p.rect_filled(bar, 0.0, if resp.hovered() { side_tone().lerp_to_gamma(pal().row_sel, 0.5) } else { side_tone() });
        p.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0_f32, divider()));
        // (narrow: the cover, the song and the heart on top, the controls in the middle of a row under them)
        let two = bar.width() < NOW_BAR_WRAP;
        let row = if two { Rect::from_min_max(bar.min, Pos2::new(bar.max.x, bar.max.y - NOW_BAR_ROW2)) } else { bar };
        let cover = Rect::from_min_size(row.min + Vec2::new(6.0, 6.0), Vec2::splat(row.height() - 12.0));
        crate::cover_names(&tr.title, &tr.artist, &tr.album);
        if tr.cover.is_empty() {
            crate::paint_page_art(ui, &mut self.images, "", cover, false);
        } else {
            crate::paint_held(ui, &mut self.images, "now_bar", &crate::cover_url(&tr.cover, 160), cover, false);
        }
        let tx = cover.max.x + 10.0;
        let heart = Rect::from_min_size(Pos2::new(bar.max.x - 30.0, row.center().y - 10.0), Vec2::new(crate::HEART_W, 20.0));
        // the controls, in the middle (or after the words when the bar is a little narrow; their own row when more)
        let playing = self.cur.is_some() && !self.stopped && !self.paused;
        let cw: f32 = if two { ((bar.width() - 74.0) / 4.0).clamp(28.0, 44.0) } else { 44.0 };
        let cx = if two { bar.center().x } else { bar.center().x.max(tx + 220.0 + cw).min(heart.min.x - 2.5 * cw - 20.0) };
        let cy = if two { (row.max.y + bar.max.y) / 2.0 - 3.0 } else { bar.center().y - 2.0 };
        let mut clicked_control = false;
        // shuffle, previous, a round PLAY / PAUSE, next, repeat: smooth icons, as over the lists (shuffle and repeat
        // lit when on)
        let rep = match self.repeat {
            crate::Repeat::Off => "Repeat: off",
            crate::Repeat::All => "Repeat: all",
            crate::Repeat::One => "Repeat: one",
        };
        let rep_on = !matches!(self.repeat, crate::Repeat::Off);
        let rep_one = matches!(self.repeat, crate::Repeat::One);
        for (n, (icon, a, tip)) in [
            ("shuffle", Action::Shuffle, if self.shuffle { "Shuffle: on" } else { "Shuffle: off" }),
            ("prev", Action::Prev, "Previous"),
            (
                if playing { "pause" } else { "play" },
                if playing { Action::PauseBtn } else { Action::PlayBtn },
                if playing { "Pause" } else { "Play" },
            ),
            ("skip", Action::Next, "Next"),
            ("loop", Action::Repeat, rep),
        ]
        .into_iter()
        .enumerate()
        {
            let c = Pos2::new(cx + (n as f32 - 2.0) * cw, cy);
            let d = if n == 2 {
                34.0
            } else if n == 0 || n == 4 {
                24.0
            } else {
                28.0
            };
            let r = Rect::from_center_size(c, Vec2::splat(d));
            let h = ui.interact(r, id.with(("ctl", n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
            if n == 2 {
                p.circle_filled(c, d / 2.0 + if h.hovered() { 1.0 } else { 0.0 }, pal().ink);
                let off = if playing { 0.0 } else { 1.5 };
                crate::vicon::named(&p, Rect::from_center_size(c + Vec2::new(off, 0.0), Vec2::splat(d * 0.42)), icon, pal().display);
            } else {
                let lit = (n == 0 && self.shuffle) || (n == 4 && rep_on);
                let col = if lit {
                    pal().bar_txt
                } else if h.hovered() {
                    pal().ink
                } else {
                    pal().ink2
                };
                crate::vicon::named(&p, Rect::from_center_size(c, Vec2::splat(d * 0.6)), icon, col);
                if lit {
                    p.circle_filled(Pos2::new(c.x, c.y + d * 0.55), 1.8, col);
                }
                if n == 4 && rep_one {
                    crate::widgets::rep_one_mark(&p, Rect::from_center_size(c, Vec2::splat(d * 0.6)), col);
                }
            }
            if h.clicked() {
                acts.push(a);
                clicked_control = true;
            }
        }
        let room = if two { heart.min.x - 10.0 - tx } else { (cx - 2.5 * cw - 12.0) - tx };
        crate::row_text(&p, Pos2::new(tx, bar.min.y + 17.0), Align::Min, &crate::widgets::seek_said_fit(ui.ctx(), |t| crate::widgets::row_text_w(&p, t) <= room).unwrap_or_else(|| tr.title.clone()), room, pal().bar_txt);
        crate::row_text(&p, Pos2::new(tx, bar.min.y + 35.0), Align::Min, &tr.artist_album(), room, pal().ink2);
        // how far in: a thin line along the foot - click or drag it to move in the song
        let f = if tr.duration > 0.0 { (self.pos() / tr.duration).clamp(0.0, 1.0) } else { 0.0 };
        let line = Rect::from_min_max(Pos2::new(bar.min.x + 2.0, bar.max.y - 4.0), Pos2::new(bar.max.x - 2.0, bar.max.y - 2.0));
        let seek = ui
            .interact(line.expand2(Vec2::new(0.0, 4.0)), id.with("seek"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let mut seeking = false;
        if seek.clicked() || seek.dragged() {
            if let (Some(pp), true) = (seek.interact_pointer_pos(), tr.duration > 0.0) {
                acts.push(Action::Seek(((pp.x - line.min.x) / line.width()).clamp(0.0, 1.0) * tr.duration));
                seeking = true;
            }
        }
        if tr.duration > 0.0 {
            crate::widgets::seek_label(ui, &seek, line, tr.duration, |x| ((x - line.min.x) / line.width()).clamp(0.0, 1.0) * tr.duration);
        }
        if crate::draw_heart(ui, heart, self.liked.contains(&tr.id), resp.hovered(), id.with("heart")) {
            acts.push(Action::ToggleLike(tr.clone()));
        } else if resp.clicked() && !clicked_control && !seeking {
            acts.push(Action::ToggleArt);
        }
        self.cur_song_menu(&resp, acts);
        p.rect_filled(line, 0.0, pal().dim.gamma_multiply(0.4));
        p.rect_filled(Rect::from_min_size(line.min, Vec2::new(line.width() * f, line.height())), 0.0, pal().bar_txt);
        if self.cur.is_some() && !self.stopped && !self.paused {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    pub(crate) fn library_ui(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        window_deco(ui, ui.max_rect(), "LIBRARY");
        // (a Style's window buttons, its menu, minimize, maximize, quit, are at the window's top right corner, over the
        // column: styled_layout)
        // a skin worn: the places down a list at the side (as Spotify has them), the page beside it
        if self.wa_art.is_some() && !self.mini && crate::winamp_ui::chrome_on() {
            // one surface inside the frame, as Spotify's and Tidal's are: the places down the side a shade apart and
            // split off by a fine line, the page straight on the list's colour, Now Playing along the foot - no
            // boxes inside boxes
            let all = crate::frame_body(ui.max_rect());
            let p = ui.painter().clone();
            // (a Style: the places and the page each a panel of its own, a gap between)
            let styled = crate::styles::styled();
            if !styled {
                p.rect_filled(all, 0.0, pal().display);
            }
            // (the places get the window's whole height; Now Playing is the page's foot; their width is yours to
            // drag, double-click its edge for their own. Never narrower than the Listen / Practice switch needs:
            // dragged past that, or no room for it, they become a slim strip of icons, as Spotify's do)
            let least = nav_least();
            let rail = NAV_RAIL * font::ui_scale();
            let most = (all.width() * 0.45).max(least);
            let auto = (212.0 * font::ui_scale()).within(160.0, (all.width() * 0.34).max(160.0));
            let sw = if self.nav_w < 0.0 || (self.nav_w == 0.0 && auto < least) {
                rail
            } else if self.nav_w > 0.0 {
                self.nav_w.within(least, most)
            } else {
                auto
            };
            // (a narrow window: the places fold to their strip of icons rather than squeeze the page)
            let sw = if all.width() - sw < 440.0 * font::ui_scale() { rail } else { sw };
            let side = Rect::from_min_max(all.min, Pos2::new(all.min.x + sw, all.max.y));
            let edge = Rect::from_min_size(Pos2::new(side.max.x - 4.0, side.min.y), Vec2::new(8.0, side.height()));
            match crate::chrome::splitter(ui.ctx(), "split_nav", edge, true) {
                Some(Some(x)) => {
                    let want = x - all.min.x;
                    // (past halfway down to the strip: the strip)
                    self.nav_w = if want < (least + rail) / 2.0 { -1.0 } else { want.within(least, most) };
                    self.dirty = true;
                }
                Some(None) => {
                    self.nav_w = 0.0;
                    self.dirty = true;
                }
                None => {}
            }
            if styled {
                crate::styles::panel_named(&p, side, "Backline");
                let page = Rect::from_min_max(Pos2::new(side.max.x + 10.0, all.min.y), all.max);
                crate::styles::panel_named(&p, page, "Library");
                // (Ambient's and Streaming's wash in the album's colour, over the whole page, corners and all)
                let wash = match crate::skin::style() {
                    crate::skin::STYLE_AMBIENT => Some(self.ambient.accent.gamma_multiply(0.14)),
                    crate::skin::STYLE_STREAMING => {
                        let t = self.amb_shown(ui.ctx().input(|i| i.time));
                        Some(t[0].lerp_to_gamma(t[1], 0.5).gamma_multiply(0.42))
                    }
                    _ => None,
                };
                if let Some(col) = wash {
                    let rad = if crate::skin::style() == crate::skin::STYLE_AMBIENT { 10.0 } else { 8.0 };
                    crate::styles::wash_rounded(&p, Rect::from_min_max(page.min, Pos2::new(page.max.x, (page.min.y + 300.0).min(page.max.y))), col, rad);
                }
            } else {
                p.rect_filled(side, 0.0, side_tone());
                p.line_segment([side.right_top(), side.right_bottom()], Stroke::new(1.0_f32, divider()));
            }
            self.side_nav(ui, side, acts);
            tour::mark("TABS", side);
            let mut rest = Rect::from_min_max(Pos2::new(side.max.x + if styled { 10.0 } else { 0.0 }, all.min.y), all.max);
            // (a Style has its own player)
            if let Some(tr) = self.cur_track().filter(|_| all.height() > 300.0 && !styled) {
                let bar = Rect::from_min_max(Pos2::new(rest.min.x, rest.max.y - 64.0 * font::ui_scale() - now_bar_extra(rest.width())), rest.max);
                rest.max.y = bar.min.y;
                self.now_bar(ui, bar, &tr, acts);
            }
            // (a style: the same padding all round)
            let main = if styled { rest.shrink(16.0) } else { rest.shrink2(Vec2::new(20.0, 14.0)) };
            let mut body = ui.new_child(egui::UiBuilder::new().max_rect(main).layout(egui::Layout::top_down(Align::Min)));
            self.library_body(&mut body, acts, false);
            let page = format!("{:?}{}", self.sec, self.side.map(|s| format!(" / {:?}", s)).unwrap_or_default());
            crate::widgets::overflow_check(&body, main, &page);
            ui.allocate_rect(all, Sense::hover());
            return;
        }
        let all = ui.max_rect();
        let mut page = crate::page_ui(ui, all);
        logo(&mut page);
        page.add_space(4.0);
        let room = page.max_rect();
        self.library_body(&mut page, acts, true);
        let name = format!("{:?}{}", self.sec, self.side.map(|s| format!(" / {:?}", s)).unwrap_or_default());
        crate::widgets::overflow_check(&page, room, &name);
        ui.allocate_rect(all, Sense::hover());
    }

    /// The library's page: the places' tabs (`tabs`: when there is no side list), the search row, the page itself.
    fn library_body(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, tabs: bool) {
        // (your own songs, for a song gone from Tidal to play from)
        crate::tracks::refresh_my_copies(&[&self.store.yt, &self.store.sc, &self.store.files]);
        // which list: Tidal / my files / YouTube / tunes / diary
        if tabs {
            let tabs_top = ui.cursor().min.y;
            self.section_bar(ui, acts);
            let lr = ui.min_rect();
            tour::mark("TABS", Rect::from_min_max(Pos2::new(lr.min.x, tabs_top), Pos2::new(lr.max.x, ui.cursor().min.y)));
        }

        // back, forward, HOME and the search box: one row
        let side = self.side.is_some();
        let online = !self.offline;
        // the search box in this row: always without a skin; with one, on every Tidal page (Home, your Tidal
        // library, an album, an artist, a search's results), where the row holds only Back and Forward
        let inline_search = online && !side && (!crate::winamp_ui::chrome_on() || self.sec == Sec::Tidal);
        // on a practice page with the side list (no tab row to hold it): the page's path ("Chords › Shapes › Chord
        // Book"), standing in for ALL PAGES and the page's own rows of tabs
        let pages = crate::practice_tools() && !tabs && !side && self.sec.practice();
        self.path_on = pages;
        let path = if pages { self.path_steps() } else { Vec::new() };
        // (too long for this row: first it leaves out its first step, the side list's group (the side list shows it),
        // then it wraps to a row of its own under it, as much of it as fits there (the page's own name at least);
        // a step is only cut short when the page's name alone is too long for the row)
        let whole_row = ui.available_width();
        let mut own_row: Option<usize> = None;
        ui.horizontal(|ui| {
            for back in [true, false] {
                let ok = self.can_go(back);
                let col = if ok { pal().ink } else { pal().dim.gamma_multiply(0.6) };
                let icon: &[&str] = if back { &IC_BACK } else { &IC_FWD };
                let r = icon_btn_w(ui, icon, false, col, 38.0).tip(if back {
                    "Back  (Mouse back)"
                } else {
                    "Forward  (Mouse forward)"
                });
                if r.clicked() && ok {
                    acts.push(if back { Action::Back } else { Action::Forward });
                }
            }
            // HOME: Tidal home in MUSIC (your files when not signed in), your tunes in PRACTICE
            if !side && tabs {
                let in_practice = self.sec.practice();
                let tip = if in_practice {
                    "Tunes"
                } else if self.offline {
                    "Files"
                } else {
                    "Tidal home"
                };
                if ibtn(ui, &IC_HOME, "HOME", false).tip(tip).clicked() {
                    if in_practice {
                        acts.push(Action::Section(Sec::Tunes));
                        acts.push(Action::OpenTune(None));
                    } else if self.offline {
                        acts.push(Action::Section(Sec::Files));
                    } else {
                        acts.push(Action::Home);
                    }
                }
            }
            if !path.is_empty() {
                let room = ui.available_width();
                let fits = |skip: usize, room: f32| crate::views::path_w(ui, &path[skip..]) <= room;
                if let Some(skip) = (0..path.len()).take(2).find(|&k| fits(k, room)) {
                    self.page_path(ui, acts, &path[skip..]);
                } else {
                    own_row = Some((0..path.len()).find(|&k| fits(k, whole_row)).unwrap_or(path.len() - 1));
                }
            }
            if inline_search {
                let go_w = 54.0;
                let w = (ui.available_width() - go_w - ui.spacing().item_spacing.x).max(80.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
                self.search_input(ui, rect, acts);
                if retro_btn_w(ui, "GO", go_w, false).clicked() {
                    acts.push(Action::Search(self.search.clone()));
                }
            }
        });
        if let Some(skip) = own_row {
            ui.add_space(4.0);
            ui.horizontal(|ui| self.page_path(ui, acts, &path[skip..]));
        }
        // a skin worn, anywhere else: the search box on a row of its own at the top of the page, when Search in the
        // side list asked for it (or the keyboard is in it)
        if crate::winamp_ui::chrome_on() && online && !side && !inline_search && (self.search_bar || self.ed.id == crate::tools::F_SEARCH) {
            self.search_bar = true;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let go_w = 54.0;
                let w = (ui.available_width() - go_w - ui.spacing().item_spacing.x).max(80.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh() + 6.0), Sense::hover());
                self.search_input(ui, rect, acts);
                if retro_btn_w(ui, "GO", go_w, false).clicked() {
                    acts.push(Action::Search(self.search.clone()));
                }
            });
            ui.add_space(4.0);
        }

        // Streaming: the page's own name big and bold under its path
        // (Ambient Color too: its Clean Glass's big title)
        let big = matches!(crate::skin::style(), crate::skin::STYLE_STREAMING | crate::skin::STYLE_AMBIENT);
        if big && self.path_on && !self.path_title.is_empty() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
            let at = Pos2::new(r.min.x + 4.0, r.center().y + 2.0);
            for dx in [0.0, 0.6, 1.2] {
                ptext(ui.painter(), at + Vec2::new(dx, 0.0), Align::Min, &self.path_title, 4.6, pal().ink);
            }
        }
        // library tabs
        let is_lib = self.sec == Sec::Tidal && self.page.as_ref().map(|p| p.library).unwrap_or(false);
        if is_lib && self.side.is_none() {
            const TABS: [(Tab, &str); 5] = [
                (Tab::Tracks, "MY TRACKS"),
                (Tab::Recent, "RECENT"),
                (Tab::Lists, "LISTS"),
                (Tab::Albums, "ALBUMS"),
                (Tab::Artists, "ARTISTS"),
            ];
            let names: Vec<&str> = TABS.iter().map(|t| t.1).collect();
            let cur = TABS.iter().position(|t| t.0 == self.lib_tab).unwrap_or(0);
            if let Some(i) = tab_row(ui, &names, cur) {
                acts.push(Action::Tab(TABS[i].0));
            }
        }

        // a song coming in to play: from where, and how far along
        if self.buffering {
            self.load_line(ui);
        }
        // persistent error line
        if self.status_err && !self.status.is_empty() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::click());
            inset(ui.painter(), rect, pal().display);
            marquee(ui, rect, &self.status, 2.0, pal().red);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Action::ClearStatus);
            }
        }
        // (on Home only: the player at the foot already shows the song everywhere else)
        let home = self.sec == Sec::Tidal && !self.page.as_ref().is_some_and(|p| p.library);
        if home && self.side.is_none() {
            self.continue_bar(ui, acts);
        }
        ui.add_space(4.0);

        // list well: down to the page's foot (PAGE_PAD above the frame), so its own border shows and the last row
        // ends inside it instead of running into the frame
        let mut avail = ui.available_rect_before_wrap();
        // (a skin worn, the library one surface: no well, and Now Playing is the window's own foot)
        let flat = !tabs && crate::winamp_ui::chrome_on();
        // with a skin and a song: the now-playing bar along the foot (click it for NOW PLAYING)
        if self.wa_art.is_some() && !self.mini && avail.height() > 200.0 && !flat {
            if let Some(tr) = self.cur_track() {
                let bar = Rect::from_min_max(Pos2::new(avail.min.x, avail.max.y - 52.0 - now_bar_extra(avail.width())), avail.max);
                avail.max.y = bar.min.y - 6.0;
                self.now_bar(ui, bar, &tr, acts);
            }
        }
        if avail.height() < 30.0 {
            return;
        }
        let area = if flat {
            avail
        } else {
            inset(ui.painter(), avail, pal().display);
            if crate::winamp_ui::chrome_on() {
                avail.shrink2(Vec2::new(12.0, 8.0))
            } else {
                avail.shrink(thick(3.0))
            }
        };
        let page = self.page.clone();
        let serial = self.serial;
        let loading = self.loading;
        let tab = self.lib_tab;
        let playing_id = self.cur_track().map(|t| t.id);
        let side = self.side;
        let sec = self.sec;
        let sec_i = sec as u8;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
            // (a skin worn: room between the things on a page; the song tables stay flush, list_row sees to that)
            // (a little more room between keys under a skin: style sheet 14)
            ui.spacing_mut().item_spacing = if crate::winamp_ui::chrome_on() { Vec2::new(10.0, GAP) } else { Vec2::new(8.0, 0.0) };
            match side {
                Some(Side::Log) => return self.log_view(ui, acts),
                Some(Side::Skins) => return self.skins_view(ui, acts),
                Some(Side::Backline) => return self.backline_page(ui, acts),
                None => {}
            }
            if sec == Sec::Melodies {
                ui.push_id((serial, sec_i), |ui| self.melodies_view(ui, acts));
                return;
            }
            // the lead sheet fills the page (it fits the chart to the room, the band along its foot)
            if sec == Sec::Chart {
                ui.push_id((serial, sec_i), |ui| self.chart_ui(ui, acts));
                return;
            }
            // Loops scrolls its two panes apart (the song list moves, the one picked stays)
            if sec == Sec::Loops {
                ui.push_id((serial, sec_i), |ui| self.loops_view(ui, acts));
                return;
            }
            // the scrollbar's room is always kept: a page about as tall as the window would otherwise gain and lose
            // its scrollbar every frame (the width changes, rows wrap, the height changes) and flicker
            // (a test copy can open scrolled down: BACKLINE_SCROLL=points; the chord finder scrolls itself)
            let mut sa = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
            if let Some(y) = std::env::var("BACKLINE_SCROLL").ok().and_then(|s| s.parse::<f32>().ok()).filter(|_| sec != Sec::Chords) {
                sa = sa.vertical_scroll_offset(y);
            }
            sa.show(ui, |ui| {
                    ui.push_id((serial, sec_i), |ui| match sec {
                        // used without Tidal: the tab is still here, and logs you in (a tour shows its own song here)
                        Sec::Tidal if self.offline && self.tour_play.is_none() => {
                            ui.add_space(10.0);
                            title_line(ui, "TIDAL", 3.0, pal().ink);
                            para(ui, "Not logged in to Tidal. Files, YouTube, SoundCloud and the practice tools still work.", pal().ink2);
                            if retro_btn(ui, "LOG IN WITH TIDAL", false).clicked() {
                                acts.push(Action::Offline(false));
                                acts.push(Action::StartLogin);
                            }
                        }
                        Sec::Tidal => {
                            if loading {
                                ui.add_space(6.0);
                                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
                                ptext(
                                    ui.painter(),
                                    Pos2::new(rect.min.x + 8.0, rect.center().y),
                                    Align::Min,
                                    "LOADING...",
                                    2.0,
                                    pal().ink2,
                                );
                            }
                            if let Some(pg) = &page {
                                // your Tidal playlists: make a new one here
                                if pg.library && tab == Tab::Lists {
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(6.0);
                                        let w = (ui.available_width() - 190.0).max(80.0);
                                        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
                                        let o = crate::views::field(
                                            ui,
                                            &mut self.ed,
                                            crate::tools::F_TIDAL_PL,
                                            &mut self.tidal_new_name,
                                            rect,
                                            "New Tidal playlist name",
                                            false,
                                        );
                                        if o.enter
                                            || retro_btn(ui, "+ NEW PLAYLIST", false)
                                                .tip("New Tidal playlist")
                                                .clicked()
                                        {
                                            let name = std::mem::take(&mut self.tidal_new_name).trim().to_string();
                                            self.open_new_playlist(crate::new_playlist::NewPl {
                                                name,
                                                tidal: true,
                                                ..Default::default()
                                            });
                                        }
                                    });
                                    ui.add_space(4.0);
                                }
                                // RECENT: what you played here
                                if pg.library && tab == Tab::Recent {
                                    self.recent_view(ui, acts);
                                    return;
                                }
                                // your library: a box that filters it down as you type (every word must match)
                                if pg.library {
                                    let hint = match tab {
                                        Tab::Tracks => "Filter by title, artist or album",
                                        Tab::Lists => "Filter your playlists",
                                        Tab::Albums => "Filter your albums",
                                        _ => "Filter your artists",
                                    };
                                    self.filter_box(ui, hint);
                                }
                                let filter = if pg.library { self.lib_filter.clone() } else { String::new() };
                                page_view(ui, &mut self.images, pg, playing_id, tab, &self.liked, &filter, &self.srcmap, acts);
                            }
                        }
                        Sec::Files => self.files_view(ui, acts),
                        Sec::Yt => self.yt_view(ui, acts),
                        Sec::Insta => self.social_view(ui, acts, 0),
                        Sec::Tiktok => self.social_view(ui, acts, 1),
                        Sec::Facebook => self.social_view(ui, acts, 2),
                        Sec::Sc => self.sc_view(ui, acts),
                        Sec::Tunes => self.tunes_view(ui, acts),
                        Sec::Diary => self.diary_view(ui, acts),
                        Sec::Reading => self.reading_view(ui, acts),
                        Sec::Chords => self.chords_view(ui, acts),
                        Sec::Lines => self.lines_view(ui, acts),
                        Sec::Melodies | Sec::Chart | Sec::Loops => {}
                        Sec::Ear => self.ear_view(ui, acts),
                        Sec::Lists => self.playlists_view(ui, acts),
                        Sec::Mine => self.mine_view(ui, acts),
                    });
                });
        });
        self.draw_toast(ui, avail);
        self.draw_copying(ui, avail);
    }

    /// The note over the library for a moment ("Added to ..."): a pill at the foot of the page, fading out.
    fn draw_toast(&mut self, ui: &egui::Ui, area: Rect) {
        let Some((text, at)) = self.toast.clone() else { return };
        const SHOW: f32 = 2.6;
        const FADE: f32 = 0.5;
        let age = (ui.input(|i| i.time) - at) as f32;
        if age > SHOW + FADE {
            self.toast = None;
            return;
        }
        let a = if age < 0.15 { age / 0.15 } else if age > SHOW { 1.0 - (age - SHOW) / FADE } else { 1.0 }.clamp(0.0, 1.0);
        let sc = font::ui_scale();
        let px = 2.0;
        let tw = font::text_w(&text, px).min((area.width() - 90.0 * sc).max(60.0));
        let (w, h) = (tw + 58.0 * sc, 34.0 * sc);
        let y = area.max.y - 18.0 * sc - h / 2.0 + (1.0 - a) * 6.0;
        let r = Rect::from_center_size(Pos2::new(area.center().x, y), Vec2::new(w, h));
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("lib_toast")));
        p.rect_filled(r.translate(Vec2::new(0.0, 3.0)), crate::corner(), egui::Color32::from_black_alpha((110.0 * a) as u8));
        p.rect_filled(r, crate::corner(), pal().bar_txt.gamma_multiply(a));
        // a tick, then the words
        let ink = pal().display.gamma_multiply(a);
        let c = Pos2::new(r.min.x + 20.0 * sc, r.center().y);
        let s = egui::Stroke::new(2.2 * sc, ink);
        p.line_segment([c + Vec2::new(-5.0, 0.0) * sc, c + Vec2::new(-1.5, 3.5) * sc], s);
        p.line_segment([c + Vec2::new(-1.5, 3.5) * sc, c + Vec2::new(5.5, -4.0) * sc], s);
        crate::ptext_fit(&p, Pos2::new(r.min.x + 36.0 * sc, r.center().y), Align::Min, &text, px, tw, ink);
        ui.ctx().request_repaint();
    }
}

/// A colour fading down to nothing over `r` (Ambient Color's wash under a page's top).
pub(crate) fn color_wash(p: &egui::Painter, r: Rect, top: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), Color32::TRANSPARENT);
    m.colored_vertex(r.right_bottom(), Color32::TRANSPARENT);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(m);
}

impl App {
    /// A Style's window buttons in `band` (the strip over the column, the window's top right corner, so they're always
    /// in the corner), centred in it from its right end leftwards: quit, maximize, minimize, and the menu (skins,
    /// preferences, help), as the deck has them in the other looks. Gives where they begin on the left.
    pub(crate) fn stream_buttons(&mut self, ui: &mut egui::Ui, band: Rect, acts: &mut Vec<Action>) -> f32 {
        let s = 24.0_f32.min(band.height() - 4.0);
        let mut right = band.max.x;
        let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        let max_tip = if self.fullscreen {
            "Exit full screen"
        } else if max {
            "Restore"
        } else {
            "Maximize"
        };
        let menu_id = ui.id().with("stream_menu");
        for (k, icon, tip) in [(0, "close", "Quit Backline"), (1, "max", max_tip), (2, "min", "Minimize"), (3, "menu", "Menu")] {
            let r = Rect::from_min_size(Pos2::new(right - s, band.center().y - s / 2.0), Vec2::splat(s));
            right = r.min.x - 4.0;
            let h = ui.interact(r, ui.id().with(("stream_btn", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
            crate::quiet_h(ui.painter(), r, h.is_pointer_button_down_on(), h.hovered());
            let col = if h.hovered() { pal().ink } else { pal().ink2 };
            crate::vicon::named(ui.painter(), r.shrink(6.0), icon, col);
            match k {
                0 if h.clicked() => acts.push(Action::QuitApp),
                1 if h.clicked() => crate::chrome::toggle_max(ui.ctx()),
                2 if h.clicked() => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                3 => {
                    if h.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(menu_id));
                    }
                    egui::popup::popup_below_widget(ui, menu_id, &h, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                        ui.set_max_width(320.0 * crate::font::ui_scale());
                        let room = (ui.ctx().screen_rect().max.y - ui.cursor().min.y - 12.0).max(80.0);
                        egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                            if self.app_menu_items(ui, acts) {
                                ui.memory_mut(|m| m.close_popup());
                            }
                        });
                    });
                }
                _ => {}
            }
        }
        right + 4.0
    }
}

impl App {
    /// The loading line: a bar filling as the song comes in (Tidal, YouTube and the like, Dropbox; a big video's
    /// sound copy being made), with where from, how far and how big.
    fn load_line(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.cur_track() else { return };
        let (done, total, took) = crate::sources::load_of(t.id).unwrap_or((0, 0, std::time::Duration::ZERO));
        let from = match self.src_of(t.id) {
            Some(crate::Src::Dropbox(_)) => "DROPBOX".to_string(),
            Some(crate::Src::Yt(v)) => crate::sources::site_of(&v).to_uppercase(),
            Some(crate::Src::File(_)) => String::new(),
            None => "TIDAL".to_string(),
        };
        let mb = |b: u64| crate::dropbox::size_words(b);
        let wait = crate::dropbox::wait_words().filter(|_| from == "DROPBOX");
        let ask = crate::sources::load_try_of(t.id);
        let text = if from.is_empty() {
            "OPENING THE FILE...".to_string()
        } else if let Some(w) = wait {
            // (Dropbox asked to slow down: how long till it goes on)
            w
        } else if ask > 0 && done == 0 {
            // (turned away - YouTube's "not a bot" check - and being asked again)
            format!("{} SAID WAIT · TRYING AGAIN ({} OF {})", from, ask, crate::sources::YT_ASKS)
        } else if total > 0 {
            // (and how long it has to go, at the pace so far, once there's a pace to tell)
            let secs = took.as_secs_f64();
            let left = if done > 0 && secs > 3.0 && done < total { (total - done) as f64 * secs / done as f64 } else { 0.0 };
            let more = if left > 0.0 { format!(" · {} LEFT", crate::dropbox::time_words(left).to_uppercase()) } else { String::new() };
            format!("GETTING THE SONG FROM {} · {}% · {} OF {}{}", from, (done * 100 / total).min(100), mb(done.min(total)), mb(total), more)
        } else if done > 0 {
            format!("GETTING THE SONG FROM {} · {}", from, mb(done))
        } else {
            format!("GETTING THE SONG FROM {}...", from)
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let p = ui.painter();
        inset(p, rect, pal().display);
        if total > 0 {
            let f = (done as f32 / total as f32).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(rect.min + Vec2::splat(2.0), Vec2::new((rect.width() - 4.0) * f, rect.height() - 4.0));
            crate::fill_rect(p, fill, pal().ink2.gamma_multiply(0.35));
        }
        crate::font::ptext_fit(p, rect.center(), Align::Center, &text, 1.5, rect.width() - 12.0, pal().ink);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
    }
}
