//! Every frame: input first (Ctrl+click is a right-click), then the messages, the timers, the window and the page.

use super::*;

/// Control-click is a right-click (a Mac's way, for a mouse or trackpad with one button): the press and its release
/// both go to the right button. `held`: a press was turned, so its release is too.
pub(crate) fn ctrl_click_is_right_click(events: &mut [egui::Event], held: &mut bool) {
    for e in events.iter_mut() {
        if let egui::Event::PointerButton { button, pressed, modifiers, .. } = e {
            if *button != egui::PointerButton::Primary {
                continue;
            }
            if *pressed && modifiers.ctrl && !modifiers.mac_cmd {
                *button = egui::PointerButton::Secondary;
                *held = true;
            } else if !*pressed && *held {
                *button = egui::PointerButton::Secondary;
                *held = false;
            }
        }
    }
}

/// What the full window leaves of the screen's work area (points): a little at the sides, a title bar's height and a
/// little at the bottom.
pub(crate) const SCREEN_KEEP: Vec2 = Vec2::new(16.0, 40.0);

/// The smallest the full window goes (points): 980 x 640, less on a screen without the room for that.
pub(crate) fn min_inner() -> Vec2 {
    let min = Vec2::new(980.0, 640.0);
    match frame_win::work_area() {
        Some(wa) => min.min(wa.size() - SCREEN_KEEP),
        None => min,
    }
}

impl App {
    /// A panel is open over the app (a question, a window to fill in, help, preferences, the tour...): what's behind
    /// it doesn't take keys or the mouse's side buttons till it closes.
    pub(crate) fn panel_open(&self) -> bool {
        self.show_help
            || self.show_prefs
            || self.palette_open
            || self.tour.is_some()
            || self.credits.is_some()
            || self.viz_panel.is_some()
            || self.studio_terr_panel
            || self.vis_terr_panel
            || self.vis_browse.is_some()
            || self.artist_pick.is_some()
            || self.new_pl_dlg.is_some()
            || self.pl_picker.is_some()
            || self.pl_dupe.is_some()
            || self.queue_ask.is_some()
            || self.queue_save.is_some()
            || self.wa_preview.is_some()
            || self.peer_ask.is_some()
            || self.edit_info.is_some()
            || self.cover_pick.is_some()
            || self.takes_open
            || self.news.is_some()
            || self.pack_in.is_some()
            || self.share_view.is_some()
            || self.look_edit.is_some()
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if crate::test_hooks::hidden_test_copy() {
            // (clicks still to come: keep drawing, or an idle window would never reach their time)
            if crate::test_hooks::fake_clicks(raw) {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            crate::test_hooks::jumps_input(raw);
        }
        if cfg!(target_os = "macos") {
            static HELD: AtomicBool = AtomicBool::new(false);
            let mut held = HELD.load(Ordering::Relaxed);
            ctrl_click_is_right_click(&mut raw.events, &mut held);
            HELD.store(held, Ordering::Relaxed);
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // a test copy can picture itself (BACKLINE_SHOT=file.png, after BACKLINE_SHOT_AT seconds): for checking layouts
        // when no one is at the screen
        test_shot(ctx);
        crate::test_hooks::practice_demo(self);
        crate::test_hooks::pause_at(self);
        // (a long gap since the last frame, as after the computer sleeps, goes in the log: the laptop's graphics driver
        // has crashed a few minutes after waking)
        let wall = std::time::SystemTime::now();
        if let Some(gap) = self.last_frame_wall.and_then(|t| wall.duration_since(t).ok()).filter(|g| g.as_secs() >= 300) {
            crate::api::log(&format!("frames: none for {} min (asleep or hidden), drawing again", gap.as_secs() / 60));
        }
        self.last_frame_wall = Some(wall);
        // can anyone see the window? (minimized or covered: the visuals and the redraws while playing stop)
        onscreen::check(ctx, frame);
        // Ambient Color follows the cover playing; Now Playing's blurred cover too
        self.ambient_tick();
        self.np_blur_tick();
        // (shared playlists: what came from the friend, what changed here)
        self.shared_tick();
        // (a test copy says how often its main window draws, every few seconds)
        if hidden_test_copy() {
            static DRAWN: std::sync::Mutex<(u32, f64)> = std::sync::Mutex::new((0, 0.0));
            let now = ctx.input(|i| i.time);
            let mut d = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
            d.0 += 1;
            // (BACKLINE_POP_LOG=<seconds>: how often; 5 if not set)
            let every = std::env::var("BACKLINE_POP_LOG").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0);
            if now - d.1 >= every {
                if d.1 > 0.0 {
                    crate::api::log(&format!("main window: {:.0} frames a second", d.0 as f64 / (now - d.1)));
                }
                *d = (0, now);
            }
        }
        TOUR_ON.store(self.tour.is_some(), std::sync::atomic::Ordering::Relaxed);
        // a skin worn in the full window (Windows): no system title bar - the skin's own bars are the app's, as a
        // modern app's are (the mini player decides its own, below)
        let own_bar = cfg!(windows) && !self.mini && self.wa_art.is_some();
        APP_BAR.store(own_bar, std::sync::atomic::Ordering::Relaxed);
        if !self.mini && self.deco_now != Some(!own_bar) {
            self.deco_now = Some(!own_bar);
            // (the inside kept its size: the bar coming off or on would otherwise grow or shrink it, a little more
            // every start)
            let (inner, max) =
                ctx.input(|i| (i.viewport().inner_rect.map(|r| r.size()), i.viewport().maximized.unwrap_or(false)));
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!own_bar));
            if let (Some(sz), false) = (inner, max || self.fullscreen) {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(sz));
            }
        }
        // ctrl + / - / 0 size the whole app - except over the library, where they zoom the library (done there)
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let over_lib = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.lib_rect.contains(p));
        if !over_lib {
            let (plus, minus, zero) = ctx.input_mut(|i| {
                let m = i.modifiers;
                if !m.command {
                    return (false, false, false);
                }
                (
                    i.consume_key(m, egui::Key::Plus) | i.consume_key(m, egui::Key::Equals),
                    i.consume_key(m, egui::Key::Minus),
                    i.consume_key(m, egui::Key::Num0),
                )
            });
            let z = ctx.zoom_factor();
            let nz = if zero {
                1.0
            } else if plus {
                z + 0.1
            } else if minus {
                z - 0.1
            } else {
                z
            };
            if nz != z {
                ctx.set_zoom_factor(nz.clamp(0.8, 2.0));
                self.dirty = true;
            }
        }
        // This app draws and handles its own buttons and text boxes. egui's own keyboard focus would make Enter / Space
        // "press" whichever button was clicked last (typing a loop time and pressing Enter also hit the + next to it), so drop it.
        if let Some(id) = ctx.memory(|mem| mem.focused()) {
            ctx.memory_mut(|mem| mem.surrender_focus(id));
        }
        font::set_ppp(ctx.pixels_per_point());
        // smooth text in the sleek looks, and wherever a skin's frames are on (in the skin's own font)
        font::set_modern(winamp_ui::chrome_on());
        // the mini window's size once more, after the title bar has come off
        if let Some((at, size)) = self.mini_size_at {
            if at.elapsed() > Duration::from_millis(300) {
                self.mini_size_at = None;
                if self.mini {
                    // (a window still filling the screen takes no size: out of that first)
                    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        tour::begin_frame();
        // the window's scale and size settle over the first frames: keep drawing until they do
        {
            let (ppp, sz) = (ctx.pixels_per_point(), ctx.screen_rect().size());
            if (ppp - self.last_ppp).abs() > 0.001 || sz != self.last_size || self.frames < 10 {
                self.last_ppp = ppp;
                self.last_size = sz;
                self.frames += 1;
                ctx.request_repaint();
                // once it has settled: all of it on the screen (Windows can open it hanging past the bottom)
                if self.frames == 5 && !hidden_test_copy() && tour::demo_kind().is_none() {
                    frame_win::fit_on_screen(onscreen::main_window());
                }
            }
        }
        self.drain(ctx);
        // (a drawn cover's names never carry over from the last frame)
        crate::put_names(None);
        // the covers the rows asked for last frame: ready to draw this one (or known to have no picture)
        let wants: Vec<String> = ART_WANT.with(|w| std::mem::take(&mut *w.borrow_mut()));
        let mut ready: HashMap<String, Option<egui::TextureId>> = HashMap::new();
        for u in wants {
            if !ready.contains_key(&u) {
                match crate::art_tex(&mut self.images, &u, false) {
                    Some(id) => {
                        ready.insert(u, Some(id));
                    }
                    None if self.images.failed(&u) => {
                        ready.insert(u, None);
                    }
                    None => {}
                }
            }
        }
        ART_TEX.with(|t| *t.borrow_mut() = ready);
        self.sync_pl_menu();
        // back to the window after a while: the library looked over, quietly (what changed on your phone comes in)
        let focused = ctx.input(|i| i.focused);
        if focused && !self.was_focused {
            self.library_look();
        }
        self.was_focused = focused;
        // the visuals' own window, while it is open (it draws on a thread of its own)
        self.pop_frame(ctx);
        let mut acts: Vec<Action> = Vec::new();

        // files / folders dropped onto the window
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let (Some(d), Some(pic)) = (self.new_pl_dlg.as_mut(), dropped.iter().find(|p| new_playlist::is_picture(p))) {
            d.art = pic.to_string_lossy().into_owned();
        } else if !dropped.is_empty() {
            self.handle_paths(dropped);
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());

        // Player events: errors and end-of-track
        {
            let (ended, err, advanced) = {
                let mut g = self.player.shared.lock().unwrap();
                let e = g.ended;
                g.ended = false;
                (e, g.error.take(), std::mem::take(&mut g.advanced))
            };
            // the song lined up has started, with no gap: the app catches up (the next song, unless the queue moved)
            if advanced && self.armed != 0 {
                let armed = self.armed;
                match self.next_index().filter(|&j| self.queue.get(j).is_some_and(|t| t.id == armed)) {
                    Some(j) => {
                        self.gapless_next = true;
                        self.advance_to(j);
                    }
                    None => {
                        if let Some(j) = self.next_index() {
                            self.advance_to(j);
                        }
                    }
                }
            }
            if let Some(e) = err {
                self.buffering = false;
                if e.starts_with("DECODE") {
                    // a damaged stored copy must not keep failing: forget it so it is fetched again
                    if let Some(t) = self.cur_track() {
                        cache::remove(t.id);
                    }
                }
                if e.starts_with("DECODE") && self.prefer_lossless {
                    api::log(&format!("lossless decode failed ({}), retrying as AAC", e));
                    self.prefer_lossless = false;
                    self.prefetched = None;
                    self.prefetching = 0;
                    if let Some(c) = self.cur {
                        self.play_index(c);
                    }
                    self.set_note("LOSSLESS FAILED, SO USING 320K AAC");
                } else {
                    self.stopped = true;
                    self.set_err(e);
                }
            }
            // crossfade: the next song comes in over the last seconds of this one - only as one song follows another
            // by itself, once the next one is here, and never over a loop or a song on repeat
            let looping = self.loop_on && self.loop_a.is_some() && self.loop_b.is_some();
            // gapless (crossfade off): the next song lined up in the player in the last seconds, to follow with no gap;
            // called off if the song after this one is no longer it, or a loop or repeat came on
            if self.armed != 0 {
                let want = self.next_index().and_then(|j| self.queue.get(j)).map(|t| t.id);
                if looping || self.repeat == Repeat::One || want != Some(self.armed) || self.xfade > 0 {
                    self.player.send(Cmd::Unqueue);
                    self.armed = 0;
                }
            } else if self.xfade == 0 && self.cur.is_some() && !self.stopped && !self.buffering && !ended && !advanced {
                let (dur, pos) = (self.track_len(), self.pos());
                if self.repeat != Repeat::One && !looping && dur > 20.0 && pos > 1.0 && dur - pos <= 8.0 {
                    let next = self.next_index().and_then(|j| self.queue.get(j)).map(|t| t.id);
                    if let (Some(id), Some((pid, bytes))) = (next, self.prefetched.as_ref()) {
                        if *pid == id {
                            self.player.send(Cmd::Queue(bytes.clone()));
                            self.armed = id;
                        }
                    }
                }
            }
            if self.xfade > 0 && self.cur.is_some() && !self.stopped && !self.paused && !self.buffering && !ended {
                let (dur, pos, secs) = (self.track_len(), self.pos(), self.xfade as f32);
                if self.repeat != Repeat::One && !looping && dur > secs * 3.0 && pos > 1.0 && dur - pos <= secs {
                    let next = self.next_index().filter(|&j| {
                        self.queue.get(j).is_some_and(|t| self.prefetched.as_ref().is_some_and(|p| p.0 == t.id))
                    });
                    if let Some(j) = next {
                        self.fade_next = (dur - pos).max(0.5);
                        self.advance_to(j);
                    }
                }
            }
            if ended && !self.buffering && !self.stopped {
                if self.repeat == Repeat::One {
                    if let Some(c) = self.cur {
                        self.play_index(c);
                    }
                } else if let Some(j) = self.next_index() {
                    self.advance_to(j);
                } else {
                    self.stopped = true;
                }
            }
        }
        let dead = self.player.shared.lock().unwrap().dead.clone();
        if let Some(d) = dead {
            if !self.audio_err_shown && self.cur.is_some() && !self.stopped {
                self.audio_err_shown = true;
                self.stopped = true;
                self.buffering = false;
                self.set_err(d);
            }
        }
        self.update_bands(ctx.input(|i| i.unstable_dt));
        self.sleep_tick();
        self.link_tick();
        self.tick_practice();
        let mut title = match self.cur_track() {
            Some(t) if !self.stopped => {
                format!("{} - {} ({})", t.artists_text(), t.title, if self.paused { "Paused" } else { "Now Playing" })
            }
            _ => "Backline".to_string(),
        };
        // the same in Windows' media flyout: playing whenever sound plays (a practice loop too), paused, or nothing
        let now: media::Shown = match self.cur_track().filter(|_| !self.stopped) {
            Some(t) => (
                Some((
                    t.artists_text(),
                    t.title.clone(),
                    t.album.clone(),
                    Some(cover_url(&t.cover, 320)).filter(|c| c.starts_with("http")).unwrap_or_default(),
                )),
                if self.paused { 2 } else { 1 },
            ),
            None => (None, 0),
        };
        let playing = now.1 == 1;
        if let Some(m) = self.media.as_mut() {
            media::show(m, now);
        }
        // the taskbar buttons, once the taskbar has made the window's button (a couple of seconds in)
        if !self.thumb_tried && self.media.is_some() && ctx.input(|i| i.time) > 2.0 {
            self.thumb_tried = true;
            self.thumb = media::thumb_bar(self.tx.clone(), ctx.clone());
        }
        if let Some(tb) = self.thumb.as_mut() {
            media::thumb_show(tb, playing);
        }
        if let (true, Some(end)) = (self.pomo > 0, self.pomo_end) {
            let left = end.saturating_duration_since(Instant::now()).as_secs();
            title = format!("{}:{:02} {}  |  {}", left / 60, left % 60, if self.pomo == 1 { "FOCUS" } else { "BREAK" }, title);
        } else if self.pomo == 3 {
            title = format!("BREAK OVER, NEXT FOCUS  |  {}", title);
        }
        if self.pomo_end.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        if COLS_CHANGED.swap(false, Ordering::Relaxed) {
            self.dirty = true;
        }
        if self.dirty && self.last_save.elapsed() > Duration::from_secs(1) {
            self.save_settings();
        }

        if self.auth != Auth::In && !self.offline {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(pal().app_bg))
                .show(ctx, |ui| self.login_ui(ui, &mut acts));
        } else {
            // Keyboard: Space = play/pause, arrows = seek, classic Winamp keys Z X C V B,
            // A = art viewer, G = black & white, L = lyrics, F / F11 = fullscreen, Esc = back.
            // (a panel open: the keys and the mouse's side buttons are its own; only the keyboard's media keys and the
            // pop-out visuals' buttons, which don't come this way, still reach the player)
            let panel = self.panel_open();
            if !self.search_focus && self.ed.id == 0 && !panel {
                let kp = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
                for cmd in self.key_commands(ctx) {
                    // tapping a progression in: Space is the tap, not play / pause
                    if cmd == prefs::Cmd::PlayPause && self.lab_tapping() {
                        continue;
                    }
                    // the Lab's Ctrl+Z is its undo, not the player's Z
                    if self.lab_here() && ctx.input(|i| i.modifiers.command) {
                        continue;
                    }
                    // the chord book's walk: its arrow keys walk it; NOTES ON THE NECK: the letters are its answers;
                    // My Plan's timer: Space
                    if self.cb_owns(cmd) || self.nn_owns(cmd) || self.esp_owns(cmd) || self.plan_owns(cmd, ctx.cumulative_pass_nr()) {
                        continue;
                    }
                    self.run_cmd(cmd, &mut acts);
                }
                // (Esc in the walk, with a chord being tried: back to the walk's chord)
                if kp(egui::Key::Escape) && !self.cb_trying_here() {
                    if self.fullscreen {
                        acts.push(Action::ToggleFullscreen);
                    } else if self.art_view {
                        acts.push(Action::ToggleArt);
                    }
                }
            }
            if !panel && ctx.input(|i| i.key_pressed(egui::Key::F11)) {
                acts.push(Action::ToggleFullscreen);
            }
            // (off EAR > EAR AND VOICE: its mic lets go, its drone fades)
            self.esp_watch();
            // the mouse's side buttons: back closes the album view, otherwise both walk the page history
            let (m_back, m_fwd) = ctx.input(|i| {
                (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2))
            });
            let (m_back, m_fwd) = (m_back && !panel, m_fwd && !panel);
            if m_back && self.art_view {
                acts.push(Action::ToggleArt);
            } else if m_back {
                acts.push(Action::Back);
            }
            if m_fwd && !self.art_view {
                acts.push(Action::Forward);
            }

            // lyrics are fetched on demand, only while the viewer is open (Hardware's amp lights LYRICS only for a
            // song that has them, so it always asks)
            if self.art_view && (self.show_lyrics || crate::hardware()) {
                if let Some(t) = self.cur_track() {
                    if self.lyrics.as_ref().map(|l| l.id) != Some(t.id) {
                        self.fetch_lyrics(t.id);
                    }
                }
            }

            self.vis_idle_check(ctx);
            if self.vis_full {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(Color32::BLACK))
                    .show(ctx, |ui| self.vis_full_ui(ui, &mut acts));
            } else if self.mini {
                self.mini_stack_size(ctx);
                // (a Style: its own mini player)
                let styled = crate::styles::styled() && self.wa_art.is_some();
                let fill = if styled { Color32::TRANSPARENT } else { pal().app_bg };
                egui::CentralPanel::default().frame(egui::Frame::none().fill(fill)).show(ctx, |ui| {
                    if styled {
                        self.style_mini(ui, &mut acts)
                    } else {
                        self.mini_window(ui, &mut acts)
                    }
                });
            } else if self.art_view {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(pal().app_bg))
                    .show(ctx, |ui| self.art_ui(ui, &mut acts));
            } else {
                self.main_layout(ctx, &mut acts);
            }
        }

        if hovering {
            let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop_hint"));
            let p = ctx.layer_painter(layer);
            let r = ctx.screen_rect();
            p.rect_filled(r, Rounding::same(0.0), Color32::from_black_alpha(170));
            ptext(&p, r.center(), Align::Center, "DROP AUDIO FILES OR FOLDERS TO ADD THEM", 3.0, pal().bar_txt);
        }
        self.floating_tools(ctx, &mut acts);
        // THE CHORD BOOK popped out: its own window
        self.chord_book_window(ctx, &mut acts);
        // (its own size kept, for a drag out of full screen)
        if !self.mini {
            crate::chrome::keep_windowed_size(ctx);
        }
        // the window can also go fullscreen/windowed by itself (the green Mac button, F11): follow it,
        // except for a moment after our own command, while the window reports the old state
        if self.fs_cmd_at.is_none_or(|t| t.elapsed() > Duration::from_millis(1500)) {
            if let Some(f) = ctx.input(|i| i.viewport().fullscreen) {
                self.fullscreen = f;
                self.fs_by_art &= f;
            }
        }
        // left the album view (Esc, A, a mode button...) after going fullscreen in it: back to the window
        if self.fs_by_art && !self.art_view {
            self.apply(Action::ToggleFullscreen);
        }
        #[cfg(target_os = "macos")]
        if self.frames == 3 {
            self.menu_keep = macmenu::install(&self.tx, &self.ctx);
        }
        self.update_banner(ctx, &mut acts);
        self.music_offer_bar(ctx, &mut acts);
        self.floating_modes(ctx, &mut acts);
        self.help_overlay(ctx, &mut acts);
        self.credits_overlay(ctx);
        self.art_preview_overlay(ctx);
        self.new_playlist_panel(ctx, &mut acts);
        self.picker_panel(ctx, &mut acts);
        self.peer_ask_panel(ctx);
        self.dupe_panel(ctx, &mut acts);
        self.queue_ask_panel(ctx);
        self.queue_save_panel(ctx, &mut acts);
        self.wa_preview_panel(ctx, &mut acts);
        self.edit_info_panel(ctx);
        self.cover_pick_panel(ctx);
        self.takes_panel(ctx);
        self.skin_loading_panel(ctx);
        self.viz_panel(ctx);
        self.studio_terr_panel(ctx);
        self.terrain_panel(ctx);
        self.vis_browser(ctx);
        self.share_panel(ctx, &mut acts);
        self.pack_panel(ctx, &mut acts);
        self.news_panel(ctx);
        self.artist_picker(ctx, &mut acts);
        self.palette_overlay(ctx);
        self.prefs_overlay(ctx, &mut acts);
        self.look_panel(ctx);
        self.style_panel(ctx);
        // the first time in: once you've chosen Tidal or not, straight into the tour
        if !self.tour_seen && (self.auth == Auth::In || self.offline) && self.frames >= 10 && self.tour.is_none() {
            self.tour_seen = true;
            self.dirty = true;
            self.tour_start(0);
        }
        // the very first run wears Backline's first look
        if self.first_look {
            self.first_look = false;
            self.apply(Action::Look(FIRST_LOOK));
        }
        self.tour_overlay(ctx);
        self.demo_tick(ctx);
        if self.tour.is_none()
            && !self.show_prefs
            && !crate::views::tools_typing(ctx.cumulative_pass_nr())
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K))
        {
            self.open_palette();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            acts.push(Action::ToggleHelp);
        }
        if self.show_help && self.tour.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_help = false;
        }
        if app_bar() {
            // (Now Playing draws its own bar, always there: `art_ui`)
            if self.vis_full && !self.mini && !self.fullscreen {
                floating_app_bar(ctx);
            }
            // (Windows sizes the window at its edges itself when it knows the title bar: frame_win)
            if !frame_win::active() {
                edge_resize(ctx);
            }
        }
        // whatever floats over the windows (the update bar, a menu, a tip, a dialog) takes its own clicks, also where
        // it lies over a title strip Windows would otherwise take for the title bar (the floating bar over the
        // visuals is a title bar itself)
        {
            let ppp = ctx.pixels_per_point();
            let float_bar = egui::Id::new("float_app_bar_area");
            ctx.memory(|m| {
                for layer in m.areas().visible_layer_ids() {
                    if layer.order == egui::Order::Background || layer.id == float_bar {
                        continue;
                    }
                    if let Some(r) = m.area_rect(layer.id) {
                        frame_win::hole(r, ppp);
                    }
                }
            });
        }
        frame_win::end_frame(app_bar() && !self.fullscreen);
        for a in acts {
            self.apply(a);
        }
        self.hist_track();
        // keep the library copy current (more songs arrive in pages; likes change it)
        if self.page.as_ref().is_some_and(|p| p.library) && self.tour_play.is_none() {
            self.lib_page = self.page.clone();
            // the list, once it has finished coming in (some likes never arrive - gone from Tidal): kept on disk
            // for when there is no internet
            if let Some(p) = self.lib_page.as_ref().filter(|_| !self.net_down) {
                let n = p.tracks.len();
                if n != self.lib_seen.0 {
                    self.lib_seen = (n, Instant::now());
                    self.ctx.request_repaint_after(Duration::from_secs(6));
                } else if n != self.lib_saved_n && self.lib_seen.1.elapsed() > Duration::from_secs(5) {
                    self.lib_saved_n = n;
                    let tracks = p.tracks.clone();
                    std::thread::spawn(move || crate::api::save_liked(&tracks));
                }
            }
        }
        // (STUDY's PLAY THROUGH stops once its tab is left: it loops till stopped, and only the tab has its STOP)
        if self.study_play.is_some() && self.study_seen.elapsed() > Duration::from_millis(500) {
            self.study_stop();
        }
        // (what notes boxes' tools were under the pointer this frame, for the next one's presses)
        self.ed.hold = std::mem::take(&mut self.ed.hold_next);
        // covers rows asked for that weren't drawn: asked for now, and one more frame when they are in already
        let more: Vec<String> =
            ART_WANT.with(|w| ART_TEX.with(|t| w.borrow().iter().filter(|u| !t.borrow().contains_key(*u)).cloned().collect()));
        for u in more {
            if self.images.get(&u).is_some() || self.images.failed(&u) {
                ctx.request_repaint();
            }
        }
        // (out of sight, a playing song needs no clock or spectrum drawn: the player says when it ends)
        let seen = onscreen::seen();
        let busy = self.cur.is_some() && !self.stopped && !self.paused && seen;
        // (fast only while something moves and can be seen, or the band or the metronome plays: they keep time with
        // the frames; out of sight and still, hardly at all: whatever comes in from the network asks for its own
        // redraw)
        // (Studio's terrain in sight asks for its own frames, as fast as the computer manages without strain: egui
        // takes 16 ms off any wait, so 16 here drew it as fast as the screen goes, 144 times a second on a fast one)
        let terrain = crate::studio::on() && self.art_view && self.studio_np == 5 && self.studio_vis == 2;
        let wait = Duration::from_millis(if terrain && seen && !self.band_on && !self.mt.on {
            250
        } else if self.art_view && busy {
            16
        } else if busy || self.band_on || self.mt.on || (seen && (self.search_focus || self.peaks.iter().any(|v| *v > 0.0))) {
            33
        } else if seen {
            250
        } else {
            1000
        });
        ctx.request_repaint_after(wait);
        // (songs on screen whose lyrics aren't known yet: Tidal asked about them, one at a time, for their rows' microphones)
        if self.auth == Auth::In && !self.offline && !self.net_down {
            crate::lyrics_known::tick(&self.api, ctx);
        }
        // (a test copy with BACKLINE_JUMPS: its buttons clicked one by one, watching for any that move)
        crate::test_hooks::jumps_tick(self, ctx);
        // (a test copy with BACKLINE_SCAN: this frame looked over for text cut off or drawn over)
        crate::test_hooks::scan_layout(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // the visuals' own window closes first, its thread letting go of its graphics
        self.pop_shut();
    }
}
