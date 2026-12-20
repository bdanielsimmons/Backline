//! The side list of places (its width, the slim strip of icons, the Listen / Practice switch, the window icons)
//! and going to a place from it. Declared in library_win.rs.

use super::*;

/// The side list as a slim strip of icons (points, at the app's size).
pub(crate) const NAV_RAIL: f32 = 58.0;

/// The side list's instrument row: its list's id and its row's number (not a place: it opens the list).
const NAV_INST: &str = "nav_inst";
const NAV_INST_KEY: u8 = 23;

/// The narrowest the whole side list goes: room for its name and the Listen / Practice switch, nothing cut.
pub(crate) fn nav_least() -> f32 {
    let sc = font::ui_scale();
    let brand = 12.0 + 22.0 * sc + 8.0 + text_w("Backline", 2.2) + 14.0;
    let switch = 2.0 * (text_w("PRACTICE", 1.4) + 18.0 + 22.0) + 20.0;
    brand.max(switch).max(170.0 * sc)
}

impl App {
    /// The places, down the side of the library (a skin worn): home, your music by where it is, the practice
    /// tools, and Backline's own pages at the foot.
    pub(crate) fn side_nav(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        let p = ui.painter().clone();
        let sc = font::ui_scale();
        // the slim strip: icons only, their names under the pointer
        let mini = r.width() < (NAV_RAIL + 20.0) * sc;
        let head_y = if mini {
            self.side_head_mini(ui, r, acts)
        } else {
            // the brand at the top
            let gem = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0), Vec2::splat(22.0 * sc));
            crate::vicon::gem(&p, gem, pal().ink, pal().ink2);
            ptext(&p, Pos2::new(gem.max.x + 8.0, gem.center().y), Align::Min, "Backline", 2.2, pal().ink);
            let y = gem.max.y + 8.0;
            let y = y + self.mode_switch(ui, r, y, acts) + 6.0;
            y + self.window_icons(ui, r, y, acts)
        };

        let side = self.side.is_some();
        let on_lib = self.page.as_ref().is_some_and(|p| p.library);
        let here = |s: Sec| !side && self.sec == s;
        // the computer this one is linked with (SYNC): its songs, under LINKED DEVICES
        let peer = crate::peer_files::peer_name();
        let there = here(Sec::Files) && self.files_there && !self.files_here && peer.is_some();
        // (icon, name, lit, what it does); no icon: a group's heading
        let mut rows: Vec<(&str, &str, bool, u8)> = vec![
            ("home", "Home", here(Sec::Tidal) && !on_lib && !self.offline && !self.search_bar, 1),
            ("search", "Search", self.search_bar, 9),
            ("", "Music", false, 0),
            ("heart", "My Tracks", here(Sec::Mine), 2),
            ("list", "Lists", here(Sec::Lists), 3),
            ("tidal", "Tidal", here(Sec::Tidal) && (on_lib || self.offline), 4),
            ("folder", "Files", here(Sec::Files) && !there, 5),
            ("cloud", "SoundCloud", here(Sec::Sc), 6),
            ("youtube", "YouTube", here(Sec::Yt), 7),
            // posts' sound: one place, Instagram, TikTok and Facebook its tabs (through yt-dlp too, never signed in)
            ("social", "Social", Sec::SOCIAL.into_iter().any(here), 19),
        ];
        if practice_tools() {
            rows.extend([
                // practice in three groups: what you play, how it works, every day
                ("", "Repertoire", false, 0),
                ("note", "Tunes", here(Sec::Tunes), 10),
                ("chart", "Chart", here(Sec::Chart), 18),
                ("loop", "Loops", here(Sec::Loops), 12),
                ("melody", "Chord Melodies", here(Sec::Melodies), 16),
                ("", "Theory", false, 0),
                ("chords", "Chords", here(Sec::Chords), 14),
                ("lines", "Lines", here(Sec::Lines), 15),
                ("ear", "Ear Training", here(Sec::Ear), 17),
                ("", "Daily", false, 0),
                ("diary", "Diary", here(Sec::Diary), 11),
                ("book", "Reading", here(Sec::Reading), 13),
            ]);
        }
        if let Some(name) = peer.as_deref() {
            rows.extend([("", "Linked devices", false, 0), ("globe", name, there, 8)]);
        }
        // (with the practice tools: the instrument you play first, a list to switch it, a click from every staff)
        let inst = crate::winamp_ui::display_case(crate::instrument::cur().name).into_owned();
        let mut foot: Vec<(&str, &str, bool, u8)> = Vec::new();
        if practice_tools() {
            foot.push(("fork", &inst, crate::list_open(ui.ctx(), NAV_INST), NAV_INST_KEY));
        }
        foot.extend([
            ("gear", "Settings", self.side == Some(Side::Backline), 20u8),
            ("skins", "Skins", self.side == Some(Side::Skins), 21),
            ("log", "Log", self.side == Some(Side::Log), 22),
        ]);
        let top = head_y + 14.0;
        let heads = rows.iter().filter(|r| r.0.is_empty()).count() as f32;
        let items = (rows.len() + foot.len()) as f32 - heads;
        // (the rows never shorter than their words: with no room for them all, the list scrolls instead, under the
        // mouse wheel, clipped to its place)
        let least = 24.0 * sc;
        let fit = (r.max.y - top - 12.0) / (items + heads * 0.9 + 0.5);
        let rh = (28.0 * sc).min(fit).max(least);
        let need = (items + heads * 0.9 + 0.5) * rh + 12.0;
        let spare = (need - (r.max.y - top)).max(0.0);
        if spare > 0.0 && ui.rect_contains_pointer(r) {
            self.nav_off -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        self.nav_off = self.nav_off.within(0.0, spare);
        let clip = Rect::from_min_max(Pos2::new(r.min.x, top - 4.0), r.max);
        let lp = p.with_clip_rect(clip.intersect(p.clip_rect()));
        let mut y = top - self.nav_off;
        let mut hit: Option<u8> = None;
        let row = |y: f32, (icon, name, on, key): (&str, &str, bool, u8), hit: &mut Option<u8>| -> Option<egui::Response> {
            let rr = Rect::from_min_size(Pos2::new(r.min.x + 6.0, y), Vec2::new(r.width() - 12.0, rh - 2.0));
            // (scrolled out of its place: not drawn, not clickable)
            if rr.max.y < clip.min.y || rr.min.y > clip.max.y {
                return None;
            }
            let resp =
                ui.interact(rr, ui.id().with(("side_nav", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let studio = crate::studio::on();
            if studio {
                // (Studio: the place you're on inverted, the pointer's shaded)
                if on {
                    lp.rect_filled(rr, 0.0, crate::studio::ink());
                } else if resp.hovered() {
                    lp.rect_filled(rr, 0.0, crate::studio::key_col());
                }
            } else if crate::hardware() && !mini {
                // (Hardware: a light by each place, lit for the one you're on)
                let c = Pos2::new(rr.min.x + 2.0, rr.center().y);
                if on {
                    crate::led(&lp, c);
                } else {
                    lp.circle_filled(c, 2.2, Color32::from_rgb(58, 52, 42));
                }
            } else if on {
                lp.rect_filled(rr, 5.0, pal().panel.lerp_to_gamma(pal().display, 0.3));
                lp.rect_filled(Rect::from_min_size(rr.min, Vec2::new(3.0, rr.height())), 1.5, pal().bar_txt);
            } else if resp.hovered() {
                lp.rect_filled(rr, 5.0, Color32::from_rgba_premultiplied(10, 10, 10, 10));
            }
            let col = if studio && on {
                crate::studio::scr()
            } else if on || resp.hovered() {
                pal().ink
            } else {
                pal().ink2
            };
            let size = Vec2::splat((16.0 * sc).min(rh - 8.0));
            if mini {
                crate::vicon::named(&lp, Rect::from_center_size(rr.center(), size), icon, col);
            } else {
                crate::vicon::named(&lp, Rect::from_center_size(Pos2::new(rr.min.x + 18.0 * sc, rr.center().y), size), icon, col);
                let tx = rr.min.x + 36.0 * sc;
                // (the instrument: a chevron at the end, as a dropdown has)
                let menu = if key == NAV_INST_KEY { 18.0 } else { 0.0 };
                ptext_fit(&lp, Pos2::new(tx, rr.center().y), Align::Min, name, 1.8, rr.max.x - tx - 4.0 - menu, col);
                if menu > 0.0 {
                    crate::chevron(&lp, Pos2::new(rr.max.x - 11.0, rr.center().y + 1.0), 3.0, col);
                }
            }
            let resp = match (key == NAV_INST_KEY, mini) {
                (true, true) => resp.tip(format!("Instrument: {}", name)),
                (true, false) => resp.tip("Instrument"),
                (false, true) => resp.tip(name),
                (false, false) => resp,
            };
            if resp.clicked() {
                *hit = Some(key);
            }
            Some(resp)
        };
        for it in rows {
            if it.0.is_empty() {
                // a group's heading: small, dim (the strip: a short line)
                y += rh * 0.3;
                if mini {
                    let cy = y + rh * 0.3;
                    lp.line_segment(
                        [Pos2::new(r.center().x - 9.0 * sc, cy), Pos2::new(r.center().x + 9.0 * sc, cy)],
                        Stroke::new(1.0_f32, pal().dim),
                    );
                } else {
                    font::keep_caps(|| {
                        ptext(&lp, Pos2::new(r.min.x + 14.0, y + rh * 0.3), Align::Min, &it.1.to_uppercase(), 1.25, pal().dim)
                    });
                }
                y += rh * 0.6;
                continue;
            }
            let _ = row(y, it, &mut hit);
            y += rh;
        }
        // Backline's own pages, at the foot
        let mut y = if spare > 0.0 { y + rh * 0.5 } else { (r.max.y - 8.0 - foot.len() as f32 * rh).max(y + rh * 0.5) };
        lp.line_segment(
            [Pos2::new(r.min.x + 12.0, y - 6.0), Pos2::new(r.max.x - 12.0, y - 6.0)],
            Stroke::new(1.0_f32, pal().panel_dk),
        );
        let mut inst_at = None;
        for it in foot {
            let resp = row(y, it, &mut hit);
            if it.3 == NAV_INST_KEY {
                inst_at = resp;
            }
            y += rh;
        }
        // the instrument's list, over the side list (it opens upward, from the foot)
        if let Some(resp) = inst_at {
            let names: Vec<&str> = crate::instrument::names();
            let rect = if mini { Rect::from_min_size(resp.rect.min, Vec2::new(170.0 * sc, resp.rect.height())) } else { resp.rect };
            if let Some(i) = crate::list_popup(ui, NAV_INST, rect, &resp, &names, crate::instrument::index()) {
                self.set_instrument(i);
            }
        }
        if let Some(k) = hit.filter(|k| *k != NAV_INST_KEY) {
            self.nav_go(k, acts);
        }
    }

    /// Goes to the side list's place `key` (its rows' numbers); the page path's first step lists them too.
    pub(crate) fn nav_go(&mut self, key: u8, acts: &mut Vec<Action>) {
        // (Search: the box at the top of the page, ready to type in; any other place puts it away)
        self.search_bar = key == 9;
        if key == 9 {
            self.ed.id = crate::tools::F_SEARCH;
            self.ed.cur = self.search.chars().count();
            self.ed.anchor = Some(0);
            return;
        }
        match key {
            1 => acts.push(if self.offline { Action::Section(Sec::Files) } else { Action::Home }),
            2 => acts.push(Action::Section(Sec::Mine)),
            3 => acts.push(Action::Section(Sec::Lists)),
            4 => acts.push(if self.offline { Action::Section(Sec::Tidal) } else { Action::Library }),
            5 => {
                self.files_there = false;
                self.files_here = true;
                acts.push(Action::Section(Sec::Files));
            }
            // the linked computer: its songs, to copy the ones you want
            8 => {
                self.files_there = true;
                self.files_here = false;
                self.peer.list = None;
                acts.push(Action::Section(Sec::Files));
            }
            6 => acts.push(Action::Section(Sec::Sc)),
            7 => acts.push(Action::Section(Sec::Yt)),
            // (Social: back to the tab you were on)
            19 => acts.push(Action::Section(Sec::SOCIAL[self.soc_k.min(2) as usize])),
            10 => acts.push(Action::Section(Sec::Tunes)),
            11 => acts.push(Action::Section(Sec::Diary)),
            12 => acts.push(Action::Section(Sec::Loops)),
            13 => acts.push(Action::Section(Sec::Reading)),
            14 => acts.push(Action::Section(Sec::Chords)),
            15 => acts.push(Action::Section(Sec::Lines)),
            16 => acts.push(Action::Section(Sec::Melodies)),
            17 => acts.push(Action::Section(Sec::Ear)),
            18 => acts.push(Action::OpenChart),
            20 => acts.push(Action::BacklinePage),
            21 => acts.push(Action::WaOpen),
            22 => acts.push(Action::ShowLog),
            _ => {}
        }
    }

    /// The window's own switches as a row of icons (a skin worn): online, focus, practice, the mini player, on top, the
    /// skin's guide. Returns the row's height.
    /// Listen / Practice: the app's two modes as a switch with words, under the name (returns its height).
    pub(crate) fn mode_switch(&mut self, ui: &mut egui::Ui, r: Rect, y: f32, acts: &mut Vec<Action>) -> f32 {
        if !practice_tools() {
            return 0.0;
        }
        let h = 30.0 * font::ui_scale();
        let area = Rect::from_min_max(Pos2::new(r.min.x + 10.0, y), Pos2::new(r.max.x - 10.0, y + h));
        let p = ui.painter().clone();
        // (the calm look's small switch: a fine outline, the mode you're in softly filled)
        p.rect_stroke(area, crate::corner(), Stroke::new(1.0_f32, pal().ink2.gamma_multiply(0.35)));
        let half = area.width() / 2.0;
        for (k, (icon, word, on)) in
            [("headphones", "LISTEN", !self.practice), ("wave", "PRACTICE", self.practice)].into_iter().enumerate()
        {
            let cell = Rect::from_min_size(Pos2::new(area.min.x + k as f32 * half, area.min.y), Vec2::new(half, h)).shrink(3.0);
            let resp = ui
                .interact(cell, ui.id().with(("mode", k)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip(if k == 0 { "Listen".to_string() } else { self.bound_tip("Practice: loop, slow down, band", &[crate::prefs::Cmd::Practice]) });
            let studio = crate::studio::on();
            if studio {
                crate::studio::key(&p, cell.expand(2.0), on, resp.is_pointer_button_down_on(), resp.hovered());
            } else if on {
                p.rect_filled(cell, (crate::corner() - 1.0).max(2.0), pal().ink.gamma_multiply(0.16));
            } else if resp.hovered() {
                p.rect_filled(cell, (crate::corner() - 1.0).max(2.0), pal().ink.gamma_multiply(0.07));
            }
            let col = if studio {
                crate::studio::key_fg(on)
            } else if on || resp.hovered() {
                pal().ink
            } else {
                pal().ink2
            };
            let tw = text_w(word, 1.4);
            let x0 = cell.center().x - (tw + 18.0) / 2.0;
            crate::vicon::named(&p, Rect::from_center_size(Pos2::new(x0 + 7.0, cell.center().y), Vec2::splat(12.0)), icon, col);
            crate::winamp_ui::as_title(|| {
                crate::ui_text(
                    &p,
                    Pos2::new(x0 + 18.0, cell.center().y),
                    Align::Min,
                    word,
                    1.4,
                    cell.width() - (x0 + 18.0 - cell.min.x),
                    col,
                )
            });
            if k == 1 {
                tour::mark("CHIP", cell);
            }
            if resp.clicked() && !on {
                acts.push(Action::TogglePractice);
            }
        }
        h
    }

    /// The side list as a slim strip (dragged narrow, or no room): the gem, Listen and Practice as two icons, the
    /// window's switches one under another. Returns where they end.
    pub(crate) fn side_head_mini(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) -> f32 {
        let p = ui.painter().clone();
        let sc = font::ui_scale();
        let cx = r.center().x;
        let gem = Rect::from_center_size(Pos2::new(cx, r.min.y + 12.0 + 11.0 * sc), Vec2::splat(22.0 * sc));
        crate::vicon::gem(&p, gem, pal().ink, pal().ink2);
        let d = 30.0 * sc;
        let mut y = gem.max.y + 10.0;
        if practice_tools() {
            let prac = self.bound_tip("Practice: loop, slow down, band", &[crate::prefs::Cmd::Practice]);
            for (k, (icon, on, tip)) in [
                ("headphones", !self.practice, "Listen"),
                ("wave", self.practice, prac.as_str()),
            ]
            .into_iter()
            .enumerate()
            {
                let b = Rect::from_center_size(Pos2::new(cx, y + d / 2.0), Vec2::splat(d));
                let resp = ui
                    .interact(b, ui.id().with(("mode_mini", k)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .tip(tip);
                if on {
                    p.rect_filled(b, d / 2.0, pal().ink);
                } else if resp.hovered() {
                    p.rect_filled(b, d / 2.0, Color32::from_white_alpha(14));
                }
                crate::vicon::named(&p, b.shrink(d * 0.27), icon, if on { pal().display } else { pal().ink2 });
                if resp.clicked() && !on {
                    acts.push(Action::TogglePractice);
                }
                y += d + 3.0;
            }
            y += 6.0;
        }
        let d = 26.0 * sc;
        for (icon, on, tip, key) in self.window_items() {
            let b = Rect::from_center_size(Pos2::new(cx, y + d / 2.0), Vec2::splat(d));
            let h = ui
                .interact(b, ui.id().with(("win_icon_mini", key)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip(tip);
            if on {
                p.rect_filled(b, 5.0, pal().panel.lerp_to_gamma(pal().display, 0.3));
            } else if h.hovered() {
                p.rect_filled(b, 5.0, Color32::from_white_alpha(10));
            }
            let col = if on {
                pal().bar_txt
            } else if h.hovered() {
                pal().ink
            } else {
                pal().ink2
            };
            crate::vicon::named(&p, b.shrink(d * 0.22), icon, col);
            if h.clicked() {
                self.window_icon_clicked(key, acts);
            }
            y += d + 2.0;
        }
        y
    }

    /// The window's switches: (icon, on, what it does, which).
    pub(crate) fn window_items(&self) -> Vec<(&'static str, bool, String, u8)> {
        let off = self.go_offline || self.net_down;
        let mut items: Vec<(&str, bool, String, u8)> = vec![(
            "globe",
            !off,
            if self.go_offline {
                "Go online".into()
            } else if self.net_down {
                "No internet connection · Stay offline".into()
            } else {
                "Go offline".into()
            },
            1,
        )];
        if practice_tools() {
            items.push(("focus", self.lib_hidden, if self.lib_hidden { "Show library" } else { "Hide library" }.into(), 2));
        }
        items.push(("mini", false, "Mini player".into(), 4));
        items.push(("pin", self.pinned, "Always on top".into(), 5));
        items.push(("guide", self.wa_guide, "Label skin buttons".into(), 6));
        items
    }

    /// One of the window's switches, clicked.
    pub(crate) fn window_icon_clicked(&mut self, key: u8, acts: &mut Vec<Action>) {
        match key {
            1 => acts.push(Action::GoOffline(!self.go_offline)),
            2 => acts.push(Action::ToggleLibrary),
            3 => acts.push(Action::TogglePractice),
            4 => acts.push(Action::ToggleMini),
            5 => acts.push(Action::TogglePin),
            _ => {
                self.wa_guide = !self.wa_guide;
                self.dirty = true;
            }
        }
    }

    pub(crate) fn window_icons(&mut self, ui: &mut egui::Ui, r: Rect, y: f32, acts: &mut Vec<Action>) -> f32 {
        let p = ui.painter().clone();
        let items = self.window_items();
        if crate::studio::on() {
            // (Studio: small tabs on the side list's frame, as Tidalite had them; the skin guide is Classic's)
            let named: Vec<(String, bool, String, u8)> = items
                .iter()
                .filter(|it| it.3 != 6)
                .map(|(_, on, tip, key)| {
                    let name = match key {
                        1 if self.go_offline || self.net_down => "Offline",
                        1 => "Online",
                        2 => "Focus",
                        4 => "Mini",
                        _ => "Pin",
                    };
                    (name.to_string(), *on, tip.clone(), *key)
                })
                .collect();
            let tabs: Vec<(&str, bool, &str)> = named.iter().map(|(n, on, t, _)| (n.as_str(), *on, t.as_str())).collect();
            if let Some(i) = crate::studio::frame_tabs(ui, r.shrink(3.0), &tabs, "studio_win") {
                self.window_icon_clicked(named[i].3, acts);
            }
            return 0.0;
        }
        let d = 26.0 * font::ui_scale();
        let names = self.icon_names;
        // the icons spread evenly across the list's width (with names: a word under each)
        let n = items.len() as f32;
        let step = ((r.width() - 20.0) / n).max(d + 3.0);
        let mut x = r.min.x + 10.0 + (step - d) / 2.0;
        for (icon, on, tip, key) in items {
            let b = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(d));
            x += step;
            if names {
                let word = match key {
                    1 => {
                        if self.go_offline || self.net_down {
                            "Offline"
                        } else {
                            "Online"
                        }
                    }
                    2 => "Focus",
                    4 => "Mini",
                    5 => "On top",
                    _ => "Guide",
                };
                font::keep_caps(|| {
                    ptext_fit(&p, Pos2::new(b.center().x, b.max.y + 7.0), Align::Center, word, 0.95, step - 4.0, pal().ink2)
                });
            }
            if b.max.x > r.max.x - 6.0 {
                break;
            }
            let h = ui
                .interact(b, ui.id().with(("win_icon", key)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .tip(tip);
            if on {
                p.rect_filled(b, 5.0, pal().panel.lerp_to_gamma(pal().display, 0.3));
            } else if h.hovered() {
                p.rect_filled(b, 5.0, Color32::from_white_alpha(10));
            }
            let col = if on {
                pal().bar_txt
            } else if h.hovered() {
                pal().ink
            } else {
                pal().ink2
            };
            crate::vicon::named(&p, b.shrink(d * 0.22), icon, col);
            if key == 3 {
                tour::mark("CHIP", b);
            }
            if h.clicked() {
                self.window_icon_clicked(key, acts);
            }
        }
        if self.icon_names {
            d + 14.0
        } else {
            d
        }
    }
}
