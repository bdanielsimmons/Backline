//! SKINS: the Backline / Winamp switch, Backline's looks as cards of their decks, the skin worn, and the Winamp
//! side (wearing strip, Browse / Favorites / Recent, search, cards, the big preview). Declared in library_win.rs.

use super::*;

/// A Backline look's card on the Skins page: its deck (in the look's own panel color until drawn), its name under it,
/// ringed and tagged when worn. True when clicked.
pub(crate) fn look_card(ui: &mut egui::Ui, tex: Option<egui::TextureId>, base: Color32, name: &str, cw: f32, on: bool, tip: &str) -> bool {
    let sc = crate::font::ui_scale();
    let ch = cw * 116.0 / 275.0;
    let name_h = 26.0 * sc;
    let (cell, r) = ui.allocate_exact_size(Vec2::new(cw, ch + name_h), Sense::click());
    if !ui.is_rect_visible(cell) {
        return false;
    }
    let shot = Rect::from_min_size(cell.min, Vec2::new(cw, ch));
    let p = ui.painter().clone();
    match tex {
        Some(id) => {
            egui::Image::new(egui::load::SizedTexture::new(id, shot.size())).paint_at(ui, shot);
        }
        None => {
            p.rect_filled(shot, 4.0, base);
        }
    }
    let hover = r.hovered();
    if on {
        p.rect_stroke(shot.expand(2.0), 4.0, Stroke::new(2.0_f32, pal().bar_txt));
        p.rect_stroke(shot.expand(5.0), 6.0, Stroke::new(3.0_f32, pal().bar_txt.gamma_multiply(0.25)));
        tag(&p, Pos2::new(shot.min.x + 8.0, shot.max.y - 8.0), "Wearing", pal().bar_txt, pal().display);
    } else if hover {
        p.rect_stroke(shot.expand(1.5), 4.0, Stroke::new(1.5_f32, pal().ink2));
    }
    let label = crate::font::fit(name, 1.5, cw);
    crate::font::ptext(&p, Pos2::new(cell.min.x + 2.0, cell.max.y - name_h / 2.0 + 2.0), Align::Min, &label, 1.5, if on { pal().ink } else { pal().ink2 });
    r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip).clicked()
}

/// A small rounded tag on a picture, its bottom-left corner at `at`.
pub(crate) fn tag(p: &egui::Painter, at: Pos2, text: &str, bg: Color32, fg: Color32) {
    let sc = crate::font::ui_scale();
    let w = crate::font::text_w(text, 1.0) + 16.0 * sc;
    let r = Rect::from_min_max(Pos2::new(at.x, at.y - 20.0 * sc), Pos2::new(at.x + w, at.y));
    p.rect_filled(r, crate::corner(), bg);
    crate::font::ptext(p, r.center(), Align::Center, text, 1.0, fg);
}

/// A five-pointed star of radius `r`: filled with `fill` (None: an outline only), edged in `edge`.
pub(crate) fn star_mark(p: &egui::Painter, c: Pos2, r: f32, fill: Option<Color32>, edge: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            let rr = if k % 2 == 0 { r } else { r * 0.45 };
            c + Vec2::new(a.cos() * rr, a.sin() * rr)
        })
        .collect();
    if let Some(f) = fill {
        for k in 0..10 {
            p.add(egui::Shape::convex_polygon(vec![c, pts[k], pts[(k + 1) % 10]], f, Stroke::NONE));
        }
    }
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.4_f32, edge)));
}

impl App {
    /// The skin worn, in little (its deck, or the museum's picture of it) with its name, and the ways to change it:
    /// the Skins page, and your own colors.
    pub(crate) fn skin_now(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let sc = crate::font::ui_scale();
        let worn = self.wa_worn.clone();
        let custom = crate::custom_worn(worn.as_ref());
        // (one of the styles: its own name, not the look it's built on)
        let style_kind = worn.as_ref().and_then(|w| match w.0.as_str() {
            crate::looks::AMBIENT_MD5 => Some(crate::skin::STYLE_AMBIENT),
            crate::looks::STREAMING_MD5 => Some(crate::skin::STYLE_STREAMING),
            crate::looks::HARDWARE_MD5 => Some(crate::skin::STYLE_HARDWARE),
            crate::looks::STUDIO_MD5 => Some(crate::skin::STYLE_STUDIO),
            _ => None,
        });
        let style = style_kind.is_some();
        let ours = crate::backline_look(worn.as_ref()) || worn.is_none();
        let cur = SKIN.load(Ordering::Relaxed) % LOOKS.len();
        let name = if style {
            worn.as_ref().map(|w| crate::winamp_ui::display_case(&w.1).to_string()).unwrap_or_default()
        } else if custom {
            "Custom".to_string()
        } else if ours {
            crate::winamp_ui::display_case(SKIN_NAMES[cur]).to_string()
        } else {
            worn.as_ref().map(|w| w.1.clone()).unwrap_or_default()
        };
        let kind = if style {
            "Style"
        } else if ours {
            "Backline look"
        } else {
            "Winamp skin"
        };
        egui::Frame::none()
            .fill(pal().row_alt)
            .stroke(Stroke::new(1.0_f32, pal().groove))
            .rounding(6.0)
            .inner_margin(egui::Margin::symmetric(14.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(14.0, 6.0);
                    // the deck as worn: Backline's looks drawn here, a Winamp skin's from the museum
                    let tex = if style {
                        None
                    } else if custom {
                        crate::looks::custom_deck(ui.ctx(), &self.custom)
                    } else if ours {
                        crate::looks::look_deck(ui.ctx(), cur)
                    } else {
                        worn.as_ref().and_then(|w| self.images.get(&crate::winamp::shot_url(&w.0)))
                    };
                    let th = (80.0 * sc).min(ui.available_width() * 0.5 * 116.0 / 275.0).max(30.0);
                    let size = if style {
                        Vec2::new(th / 0.6, th)
                    } else if ours {
                        Vec2::new(th * 275.0 / 116.0, th)
                    } else {
                        Vec2::new(th * 275.0 / 348.0, th)
                    };
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    match tex {
                        Some(id) => {
                            egui::Image::new(egui::load::SizedTexture::new(id, r.size())).paint_at(ui, r);
                        }
                        None if style => crate::styles::style_picture(ui.painter(), r, style_kind.unwrap_or_default()),
                        None => {
                            ui.painter().rect_filled(r, 3.0, pal().display);
                        }
                    }
                    ui.vertical(|ui| {
                        let nw = ui.available_width().max(60.0);
                        crate::views::dim_line(ui, kind, 1.0, pal().ink2);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(nw, 26.0 * sc), Sense::hover());
                        crate::font::ptext_fit(ui.painter(), Pos2::new(r.min.x + 4.0, r.center().y), Align::Min, &name, 2.4, nw - 8.0, pal().ink);
                        // (a style: the colour it wears, a chip and its name)
                        let worn_col = match style_kind {
                            Some(crate::skin::STYLE_STUDIO) => {
                                let s = crate::skin::studio_screen();
                                Some((format!("{} screen", s.0), s.3, s.1))
                            }
                            Some(crate::skin::STYLE_HARDWARE) => {
                                let s = crate::skin::hw_screen_named();
                                Some((format!("{} screen", s.0), s.1, s.2))
                            }
                            Some(crate::skin::STYLE_STREAMING) => {
                                let s = crate::skin::stream_accent();
                                Some((format!("{} accent", s.0), s.1, Color32::from_rgb(18, 18, 18)))
                            }
                            Some(_) => {
                                let f = crate::skin::AMB_FEELS[crate::skin::AMB_FEEL.load(Ordering::Relaxed) as usize % crate::skin::AMB_FEELS.len()];
                                Some((format!("{}, from the album", f), pal().ink2, pal().row_alt))
                            }
                            None => None,
                        };
                        if let Some((cname, main, back)) = worn_col {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(nw, 22.0 * sc), Sense::hover());
                            let chip = Rect::from_min_size(Pos2::new(r.min.x + 4.0, r.center().y - 8.0 * sc), Vec2::splat(16.0 * sc));
                            let p = ui.painter();
                            p.rect_filled(chip, crate::corner(), back);
                            p.rect_filled(chip.shrink(4.0 * sc), 0.0, main);
                            p.rect_stroke(chip, crate::corner(), Stroke::new(1.0_f32, pal().edge));
                            crate::font::ptext_fit(p, Pos2::new(chip.max.x + 8.0, r.center().y), Align::Min, &cname, 1.6, (r.max.x - chip.max.x - 12.0).max(10.0), pal().ink2);
                        }
                    });
                });
                // the ways to change it, under it (they wrap on a narrow page, never off the edge)
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if retro_btn(ui, "Change Skin", false).tip("Looks and Winamp skins").clicked() {
                        acts.push(Action::WaOpen);
                    }
                    // (Ambient Color's colours come from the album: nothing to pick)
                    if style_kind != Some(crate::skin::STYLE_AMBIENT) {
                        let tip = if style { "Custom colors for this style" } else { "Custom colors" };
                        if retro_btn(ui, "Your Own Colors", false).tip(tip).clicked() {
                            acts.push(Action::EditLook);
                        }
                    }
                });
            });
    }

    /// SKINS: every skin on one page, a switch at the top between Backline's own looks (each shown as its deck) and
    /// skins made for Winamp (the museum's, your favorites, the ones worn lately).
    pub(crate) fn skins_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.add_space(6.0);
        title_line(ui, "SKINS", 3.0, pal().ink);
        ui.add_space(4.0);
        // (the owner's pick, 2026-11-24: first the style, each a whole window in little; then that style's colours)
        use crate::skin::{STYLE_AMBIENT, STYLE_HARDWARE, STYLE_STREAMING, STYLE_STUDIO};
        let st = crate::skin::style();
        let step = |ui: &mut egui::Ui, n: &str, text: &str| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
            ptext(ui.painter(), Pos2::new(r.min.x + 2.0, r.center().y), Align::Min, n, 2.0, pal().ink2);
            crate::font::ptext_fit(ui.painter(), Pos2::new(r.min.x + 20.0, r.center().y), Align::Min, text, 2.0, r.width() - 24.0, pal().ink);
        };
        step(ui, "1", "Style");
        let sc = crate::font::ui_scale();
        let gap = 16.0 * sc;
        // as many to a row as fit at a readable size (a narrow page: two rows, never cut off at the side)
        let styles = [(0, "Classic"), (STYLE_STREAMING, "Streaming"), (STYLE_AMBIENT, "Ambient Color"), (STYLE_HARDWARE, "Hardware"), (STYLE_STUDIO, "Studio")];
        let room = ui.available_width() - 8.0;
        let per = (((room + gap) / (120.0 * sc + gap)).floor() as usize).clamp(1, styles.len());
        let w = ((room - (per - 1) as f32 * gap) / per as f32).min(230.0 * sc);
        for (row, chunk) in styles.chunks(per).enumerate() {
            if row > 0 {
                ui.add_space(10.0 * sc);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.add_space(3.0);
                for &(k, name) in chunk {
                    let on = st == k;
                    if crate::styles::style_card(ui, k, name, w, on) && !on {
                        acts.push(match k {
                            0 => Action::Classic,
                            STYLE_AMBIENT => Action::Ambient,
                            STYLE_STREAMING => Action::Style(false),
                            STYLE_STUDIO => Action::Studio,
                            _ => Action::Style(true),
                        });
                    }
                }
            });
        }
        ui.add_space(14.0);
        let name = match st {
            STYLE_STREAMING => "Streaming's colors",
            STYLE_AMBIENT => "Ambient Color's colors",
            STYLE_HARDWARE => "Hardware's colors",
            STYLE_STUDIO => "Studio's screens",
            _ => "Classic's colors",
        };
        step(ui, "2", name);
        ui.add_space(4.0);
        match st {
            STYLE_STREAMING => {
                let mut items: Vec<(&str, Color32, Color32)> = crate::skin::STREAM_ACCENTS.iter().map(|(n, c)| (*n, *c, Color32::from_rgb(18, 18, 18))).collect();
                items.push((crate::skin::OWN, crate::skin::rgb(&crate::skin::STREAM_OWN), Color32::from_rgb(18, 18, 18)));
                if let Some(i) = crate::styles::swatches(ui, &items, crate::skin::STREAM_ACC.load(Ordering::Relaxed) as usize, false) {
                    acts.push(if i + 1 == items.len() { Action::EditLook } else { Action::StyleColor(0, i as u8) });
                }
            }
            STYLE_HARDWARE => {
                let mut items: Vec<(&str, Color32, Color32)> = crate::skin::HW_SCREENS.iter().map(|(n, f, b)| (*n, *f, *b)).collect();
                items.push((crate::skin::OWN, crate::skin::rgb(&crate::skin::HW_OWN[0]), crate::skin::rgb(&crate::skin::HW_OWN[1])));
                if let Some(i) = crate::styles::swatches(ui, &items, crate::skin::HW_SCREEN.load(Ordering::Relaxed) as usize, true) {
                    acts.push(if i + 1 == items.len() { Action::EditLook } else { Action::StyleColor(1, i as u8) });
                }
                // (the face its screens write in)
                ui.add_space(6.0);
                crate::views::label(ui, "SCREEN TYPE", 160.0);
                let tips = ["Chunky retro type with scanlines".to_string(), "An old computer terminal's type".to_string()];
                if let Some(k) = crate::widgets::segments_tips(ui, &crate::skin::HW_TYPES, crate::skin::HW_TYPE.load(Ordering::Relaxed) as usize, &tips) {
                    acts.push(Action::StyleColor(6, k as u8));
                }
            }
            STYLE_STUDIO => {
                let mut items: Vec<(&str, Color32, Color32)> = crate::skin::STUDIO_SCREENS.iter().map(|(n, glass, _, ink, _)| (*n, *ink, *glass)).collect();
                items.push((crate::skin::OWN, crate::skin::rgb(&crate::skin::STUDIO_OWN[1]), crate::skin::rgb(&crate::skin::STUDIO_OWN[0])));
                if let Some(i) = crate::styles::swatches(ui, &items, crate::skin::STUDIO_SCREEN.load(Ordering::Relaxed) as usize, false) {
                    acts.push(if i + 1 == items.len() { Action::EditLook } else { Action::StyleColor(4, i as u8) });
                }
            }
            STYLE_AMBIENT => {
                crate::views::label(ui, "FEEL", 80.0);
                let feel = crate::skin::AMB_FEEL.load(Ordering::Relaxed) as usize;
                let tips: Vec<String> = ["Dark album colors", "Rich album colors", "Pale colors, dark text"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                if let Some(k) = crate::widgets::segments_tips(ui, &crate::skin::AMB_FEELS, feel, &tips) {
                    acts.push(Action::StyleColor(2, k as u8));
                }
                ui.add_space(6.0);
                crate::views::label(ui, "FADE BETWEEN SONGS", 200.0);
                let fade = crate::skin::AMB_FADE.load(Ordering::Relaxed) as usize;
                let names: Vec<&str> = crate::skin::AMB_FADES.iter().map(|f| f.0).collect();
                if let Some(k) = crate::widgets::segments(ui, &names, fade) {
                    acts.push(Action::StyleColor(3, k as u8));
                }
            }
            _ => {
                let tips = ["Built-in looks and custom colors".to_string(), "Winamp skins".to_string()];
                if let Some(k) = crate::widgets::segments_tips(ui, &["Backline", "Winamp"], self.skins_side as usize, &tips) {
                    self.skins_side = k as u8;
                    if k == 1 && self.wa_list.is_empty() && !self.wa_busy {
                        acts.push(Action::WaSearch);
                    }
                }
                ui.add_space(8.0);
                if self.skins_side == 1 {
                    self.winamp_view(ui, acts);
                } else {
                    self.looks_view(ui, acts);
                }
            }
        }
    }

    /// Backline's looks, each as its own deck, in groups (dark, light, high contrast), then your own colors. A click
    /// wears one.
    pub(crate) fn looks_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let sc = crate::font::ui_scale();
        let worn = self.wa_worn.clone();
        let custom = crate::custom_worn(worn.as_ref());
        let ours = crate::backline_look(worn.as_ref()) || worn.is_none();
        let cur = SKIN.load(Ordering::Relaxed) % LOOKS.len();
        para(
            ui,
            if ours { "Built-in looks." } else { "A Winamp skin is on. Pick a look to switch." },
            pal().ink2,
        );
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // cards as wide as the row allows, 200 at least
            let gap = 16.0 * sc;
            let seen = (ui.clip_rect().max.x - ui.cursor().min.x).min(ui.available_width()) - 4.0;
            let per_row = ((seen + gap) / (200.0 * sc + gap)).floor().max(1.0) as usize;
            let cw = ((seen - gap * (per_row - 1) as f32) / per_row as f32).min(330.0 * sc);
            let high = |n: usize| LOOKS[n].name.starts_with("HIGH CONTRAST");
            let light = |n: usize| crate::winamp::lum(LOOKS[n].panel) > 0.45;
            let groups: [(&str, Vec<usize>); 3] = [
                ("DARK", (0..LOOKS.len()).filter(|&n| !high(n) && !light(n)).collect()),
                ("LIGHT", (0..LOOKS.len()).filter(|&n| !high(n) && light(n)).collect()),
                ("HIGH CONTRAST", (0..LOOKS.len()).filter(|&n| high(n)).collect()),
            ];
            for (head, looks) in groups {
                dim_line(ui, head, 1.0, pal().ink2);
                ui.add_space(4.0);
                for row in looks.chunks(per_row) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &n in row {
                            let on = ours && !custom && worn.as_ref().is_some_and(|w| w.0 == crate::looks::LOOK_MD5) && n == cur;
                            let tex = crate::looks::look_deck(ui.ctx(), n);
                            let name = crate::winamp_ui::display_case(SKIN_NAMES[n]);
                            if look_card(ui, tex, LOOKS[n].panel, &name, cw, on, &name) && !on {
                                acts.push(Action::Look(n));
                            }
                        }
                    });
                    ui.add_space(gap * 0.75);
                }
                ui.add_space(4.0);
            }
            dim_line(ui, "YOUR OWN", 1.0, pal().ink2);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let tex = crate::looks::custom_deck(ui.ctx(), &self.custom);
                let tip = "Custom colors";
                if look_card(ui, tex, self.custom.background, "Custom", cw, custom, tip) {
                    acts.push(Action::EditLook);
                }
                ui.vertical(|ui| {
                    ui.set_width((seen - cw - gap).within(0.0, 360.0 * sc));
                    para(ui, "Pick a background and accent. The rest follows.", pal().ink2);
                    if retro_btn(ui, "Choose Colors", false).tip(tip).clicked() {
                        acts.push(Action::EditLook);
                    }
                });
            });
            ui.add_space(20.0);
        });
    }

    /// Winamp skins from the Skin Museum: the one you wear (keep it, or back to Backline's look), then BROWSE (search
    /// the museum, its best when nothing's typed, more as you scroll), FAVORITES and RECENT, each a grid of
    /// screenshots. A click shows the skin big first (`wa_preview_panel`); WEAR IT puts it on.
    pub(crate) fn winamp_view(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let sc = crate::font::ui_scale();
        para(ui, "Winamp skins from the Winamp Skin Museum.", pal().ink2);
        self.wa_wearing(ui, acts);
        ui.add_space(8.0);
        let tabs = [
            "Browse".to_string(),
            format!("Favorites  {}", self.wa_favs.len()),
            format!("Recent  {}", self.wa_recent.len()),
        ];
        let tabs: Vec<&str> = tabs.iter().map(|t| t.as_str()).collect();
        if let Some(k) = crate::segments(ui, &tabs, self.wa_tab as usize) {
            self.wa_tab = k as u8;
        }
        ui.add_space(8.0);
        if self.wa_tab == 0 {
            self.wa_search_row(ui, acts);
            ui.add_space(4.0);
        }
        let q = self.wa_q.trim().to_string();
        let caption = match self.wa_tab {
            1 => "Your favorite skins. Click one to preview it.".to_string(),
            2 => "The skins you wore lately, newest first.".to_string(),
            _ if q.is_empty() => "The museum's best. More load as you scroll.".to_string(),
            _ => format!("Skins matching \"{}\".", q),
        };
        crate::views::dim_line(ui, &caption, 1.0, pal().ink2);
        ui.add_space(6.0);
        let list = self.wa_tab_list();
        let worn = self.wa_worn.as_ref().map(|w| w.0.clone());
        let tab = self.wa_tab;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // cards as wide as the row allows (no gap left at the right), 150 at least
            let gap = 16.0 * sc;
            let seen = (ui.clip_rect().max.x - ui.cursor().min.x).min(ui.available_width()) - 4.0;
            let per_row = ((seen + gap) / (150.0 * sc + gap)).floor().max(1.0) as usize;
            let cw = ((seen - gap * (per_row - 1) as f32) / per_row as f32).min(260.0 * sc);
            for row in list.chunks(per_row) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for s in row {
                        self.wa_card(ui, acts, s, cw, worn.as_deref() == Some(s.md5.as_str()), tab);
                    }
                });
                ui.add_space(gap);
            }
            match tab {
                1 if list.is_empty() => para(ui, "No favorites yet. Star a skin to add it.", pal().ink2),
                2 if list.is_empty() => para(ui, "No recent skins yet.", pal().ink2),
                0 if self.wa_busy => para(ui, "Loading skins...", pal().ink2),
                0 if list.is_empty() => para(ui, "No skins found. Clear the search for top skins.", pal().ink2),
                0 if !self.wa_end => {
                    // the end of the grid in sight: the next page comes
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    if ui.is_rect_visible(r) {
                        acts.push(Action::WaMore);
                    }
                }
                _ => {}
            }
            ui.add_space(20.0);
        });
    }

    /// The skins the tab shows: the museum's (BROWSE), your favorites, or the ones worn lately.
    pub(crate) fn wa_tab_list(&self) -> Vec<crate::winamp::WaSkin> {
        let kept = |l: &[(String, String)]| -> Vec<crate::winamp::WaSkin> {
            l.iter()
                .map(|(md5, name)| crate::winamp::WaSkin {
                    md5: md5.clone(),
                    name: name.clone(),
                    shot: crate::winamp::shot_url(md5),
                    download: String::new(),
                })
                .collect()
        };
        match self.wa_tab {
            1 => kept(&self.wa_favs),
            2 => kept(&self.wa_recent),
            _ => self.wa_list.clone(),
        }
    }

    /// WEARING: the museum skin on now (its picture and name), a star to keep it, and the way back to Backline's
    /// own look. Its buttons wrap under it when the page is narrow, never off the edge.
    pub(crate) fn wa_wearing(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let Some((md5, name)) = self.wa_worn.clone().filter(|w| !w.0.starts_with("gen:")) else { return };
        let sc = crate::font::ui_scale();
        let fav = self.wa_favs.iter().any(|f| f.0 == md5);
        ui.add_space(4.0);
        egui::Frame::none()
            .fill(pal().row_alt)
            .stroke(Stroke::new(1.0_f32, pal().groove))
            .rounding(6.0)
            .inner_margin(egui::Margin::symmetric(14.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(14.0, 8.0);
                    let th = 64.0 * sc;
                    let (r, _) = ui.allocate_exact_size(Vec2::new(th * 275.0 / 348.0, th), Sense::hover());
                    match self.images.get(&crate::winamp::shot_url(&md5)) {
                        Some(id) => {
                            egui::Image::new(egui::load::SizedTexture::new(id, r.size())).paint_at(ui, r);
                        }
                        None => {
                            ui.painter().rect_filled(r, 3.0, pal().display);
                        }
                    }
                    let nw = (crate::font::text_w(&name, 2.4) + 10.0).clamp(140.0, 360.0);
                    // (its size asked for first: on a narrow page it goes to the next row whole)
                    let nw = nw.min(ui.max_rect().width().max(140.0));
                    ui.allocate_ui_with_layout(Vec2::new(nw, 26.0 * sc + 24.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(nw);
                        crate::views::dim_line(ui, "WEARING", 1.0, pal().ink2);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(nw, 26.0 * sc), Sense::hover());
                        crate::font::ptext_fit(ui.painter(), Pos2::new(r.min.x + 4.0, r.center().y), Align::Min, &name, 2.4, nw - 8.0, pal().ink);
                    });
                    if retro_btn(ui, if fav { "In Favorites" } else { "Add to Favorites" }, fav)
                        .tip(if fav { "Remove from favorites" } else { "Add to favorites" })
                        .clicked()
                    {
                        acts.push(Action::WaFav(md5.clone(), name.clone()));
                    }
                    if retro_btn(ui, "Backline Look", false).tip("Switch back to the Backline look").clicked() {
                        acts.push(if self.look_custom {
                            Action::EditLook
                        } else {
                            Action::Look(crate::skin::SKIN.load(std::sync::atomic::Ordering::Relaxed))
                        });
                    }
                });
            });
        ui.add_space(4.0);
    }

    /// BROWSE's search: a box you can see (a round edge and a magnifier), Enter to search, x to clear (back to the
    /// museum's best).
    pub(crate) fn wa_search_row(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        let sc = crate::font::ui_scale();
        let h = bh() + 6.0 * sc;
        let w = (ui.clip_rect().max.x - ui.cursor().min.x).min(ui.available_width()) - 6.0;
        let (pill, _) = ui.allocate_exact_size(Vec2::new(w.max(160.0), h), Sense::hover());
        let p = ui.painter();
        p.rect_filled(pill, crate::corner(), pal().display);
        let focused = self.ed.id == crate::tools::F_WINAMP;
        p.rect_stroke(pill, crate::corner(), Stroke::new(1.0_f32, if focused { pal().ink2 } else { pal().groove.gamma_multiply(1.6) }));
        let ir = Rect::from_center_size(Pos2::new(pill.min.x + 18.0 * sc, pill.center().y), Vec2::splat(16.0 * sc));
        crate::vicon::named(p, ir, "search", pal().ink2);
        let clear_w = if self.wa_q.is_empty() { 0.0 } else { 30.0 * sc };
        let fr = Rect::from_min_max(
            Pos2::new(ir.max.x + 4.0, pill.center().y - bh() / 2.0),
            Pos2::new(pill.max.x - 12.0 - clear_w, pill.center().y + bh() / 2.0),
        );
        let o = crate::views::field_bare(ui, &mut self.ed, crate::tools::F_WINAMP, &mut self.wa_q, fr, "Search the museum (zelda, metal, anime)");
        if o.enter {
            acts.push(Action::WaSearch);
        }
        if clear_w > 0.0 {
            let cr = Rect::from_center_size(Pos2::new(pill.max.x - 12.0 - clear_w / 2.0, pill.center().y), Vec2::splat(22.0 * sc));
            let x = ui.interact(cr, ui.id().with("wa_clear"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("Clear search");
            crate::vicon::named(ui.painter(), cr.shrink(4.0 * sc), "close", if x.hovered() { pal().ink } else { pal().ink2 });
            if x.clicked() {
                self.wa_q.clear();
                self.ed.id = 0;
                acts.push(Action::WaSearch);
            }
        }
    }

    /// One skin in the grid: its screenshot and name. The one you wear has a lit ring and a WEARING tag; the
    /// pointer over it shows a star (always shown, filled, on a favorite). A click shows it big; right-click for
    /// the rest.
    pub(crate) fn wa_card(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>, s: &crate::winamp::WaSkin, cw: f32, on: bool, tab: u8) {
        let sc = crate::font::ui_scale();
        let ch = cw * 348.0 / 275.0;
        let name_h = 26.0 * sc;
        let (cell, r) = ui.allocate_exact_size(Vec2::new(cw, ch + name_h), Sense::click());
        if !ui.is_rect_visible(cell) {
            return;
        }
        let shot = Rect::from_min_size(cell.min, Vec2::new(cw, ch));
        let fav = self.wa_favs.iter().any(|f| f.0 == s.md5);
        let p = ui.painter().clone();
        match self.images.get(&s.shot) {
            Some(id) => {
                egui::Image::new(egui::load::SizedTexture::new(id, shot.size())).paint_at(ui, shot);
            }
            None => {
                p.rect_filled(shot, 4.0, pal().display);
            }
        }
        let hover = r.hovered();
        if on {
            p.rect_stroke(shot.expand(2.0), 4.0, Stroke::new(2.0_f32, pal().bar_txt));
            p.rect_stroke(shot.expand(5.0), 6.0, Stroke::new(3.0_f32, pal().bar_txt.gamma_multiply(0.25)));
        } else if hover {
            p.rect_stroke(shot.expand(1.5), 4.0, Stroke::new(1.5_f32, pal().ink2));
        }
        if on {
            tag(&p, Pos2::new(shot.min.x + 8.0, shot.max.y - 8.0), "Wearing", pal().bar_txt, pal().display);
        }
        if self.wa_loading.as_deref() == Some(s.name.as_str()) {
            p.rect_filled(shot, 4.0, Color32::from_black_alpha(140));
            tag(&p, Pos2::new(shot.min.x + 8.0, shot.max.y - 8.0), "Putting it on...", pal().ink, pal().display);
        }
        // the star: on the pointer, or always on a favorite
        let star = Rect::from_min_size(Pos2::new(shot.max.x - 34.0 * sc, shot.min.y + 6.0 * sc), Vec2::splat(28.0 * sc));
        let sr = ui.interact(star, ui.id().with(("wa_star", &s.md5)), Sense::click());
        if hover || fav || sr.hovered() {
            p.circle_filled(star.center(), star.width() / 2.0, Color32::from_black_alpha(200));
            star_mark(&p, star.center(), 8.5 * sc, if fav { Some(pal().bar_txt) } else { None }, if fav { pal().bar_txt } else { Color32::from_gray(235) });
        }
        let sr = sr.on_hover_cursor(egui::CursorIcon::PointingHand).tip(if fav { "Remove from favorites" } else { "Add to favorites" });
        if sr.clicked() {
            acts.push(Action::WaFav(s.md5.clone(), s.name.clone()));
        }
        let label = crate::font::fit(&s.name, 1.5, cw);
        crate::font::ptext(&p, Pos2::new(cell.min.x + 2.0, cell.max.y - name_h / 2.0 + 2.0), Align::Min, &label, 1.5, if on { pal().ink } else { pal().ink2 });
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(&s.name);
        if r.clicked() && !sr.hovered() {
            self.wa_preview = Some(s.clone());
        }
        r.context_menu(|ui| {
            if menu_item(ui, "Wear It") {
                acts.push(Action::WaApply(s.clone()));
                ui.close_menu();
            }
            if menu_item(ui, if fav { "Remove from Favorites" } else { "Add to Favorites" }) {
                acts.push(Action::WaFav(s.md5.clone(), s.name.clone()));
                ui.close_menu();
            }
            if tab == 2 && menu_item(ui, "Remove from This List") {
                acts.push(Action::WaForget(s.md5.clone()));
                ui.close_menu();
            }
        });
    }

    /// A skin seen big before it goes on: its screenshot drawn twice size or as big as fits (crisp pixels), WEAR IT
    /// (Enter), the star, PREVIOUS / NEXT through the grid it came from (the arrow keys), CLOSE (Esc).
    pub(crate) fn wa_preview_panel(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        let Some(s) = self.wa_preview.clone() else { return };
        let list = self.wa_tab_list();
        let at = list.iter().position(|x| x.md5 == s.md5);
        let (mut wear, mut close, mut step) = ctx.input(|i| {
            let step = if i.key_pressed(egui::Key::ArrowLeft) {
                -1
            } else if i.key_pressed(egui::Key::ArrowRight) {
                1
            } else {
                0
            };
            (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape), step)
        });
        let fav = self.wa_favs.iter().any(|f| f.0 == s.md5);
        let worn = self.wa_worn.as_ref().is_some_and(|w| w.0 == s.md5);
        let screen = ctx.screen_rect();
        // twice the museum's picture, or as big as the window lets it be
        let h = (348.0_f32 * 2.0).min(screen.height() - 240.0).max(240.0);
        let w = h * 275.0 / 348.0;
        let tex = self.images.get(&s.shot);
        crate::credits::panel(ctx, "wa_preview", w + 24.0, |ui| {
            title_line(ui, &crate::font::as_label(&s.name), 3.0, pal().ink);
            ui.add_space(6.0);
            {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                match tex {
                    Some(id) => {
                        egui::Image::new(egui::load::SizedTexture::new(id, r.size())).paint_at(ui, r);
                    }
                    None => {
                        ui.painter().rect_filled(r, 4.0, pal().display);
                        crate::font::ptext(ui.painter(), r.center(), Align::Center, "Loading the picture...", 1.5, pal().ink2);
                    }
                }
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if retro_btn(ui, if worn { "WEARING IT" } else { "WEAR IT" }, true).tip("Wear skin  (Enter)").clicked() {
                    wear = true;
                }
                if retro_btn(ui, if fav { "In Favorites" } else { "Add to Favorites" }, fav).clicked() {
                    acts.push(Action::WaFav(s.md5.clone(), s.name.clone()));
                }
                if at.is_some_and(|k| k > 0) && retro_btn(ui, "Previous", false).tip("Previous skin  (Left)").clicked() {
                    step = -1;
                }
                if at.is_some_and(|k| k + 1 < list.len()) && retro_btn(ui, "Next", false).tip("Next skin  (Right)").clicked() {
                    step = 1;
                }
                if retro_btn(ui, "Close", false).tip("Close  (Esc)").clicked() {
                    close = true;
                }
            });
        });
        if wear {
            if !worn {
                acts.push(Action::WaApply(s.clone()));
            }
            self.wa_preview = None;
        } else if close {
            self.wa_preview = None;
        } else if step != 0 {
            if let Some(k) = at.map(|k| k as i64 + step).filter(|k| *k >= 0 && (*k as usize) < list.len()) {
                self.wa_preview = Some(list[k as usize].clone());
            }
        }
    }
}
