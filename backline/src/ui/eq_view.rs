//! The equalizer: its page, the curve cards (presets and your own) and the EQ docked under the player.
//! Declared in library_win.rs.

use super::*;

impl App {
    /// The presets as little cards, each with a preview of its curve - Backline's, then yours (right-click one of
    /// yours to delete it), then a + card to keep the curve you have as your own (it asks for a name). The cards
    /// narrow to fit, and the row scrolls past that. True when one was picked.
    pub(crate) fn eq_presets(&mut self, ui: &mut egui::Ui, card_h: f32) -> bool {
        let mut changed = false;
        let all: Vec<(String, [f32; 10])> =
            EQ_PRESETS.iter().map(|(n, g)| (n.to_string(), *g)).chain(self.eq_mine.iter().cloned()).collect();
        let row_w = ui.available_width().max(120.0);
        // as wide as fits, from 96 down to 60, then the row scrolls
        let card_w = ((row_w - 8.0) / (all.len() + 1) as f32 - 6.0).clamp(60.0, 96.0);
        let mut drop: Option<usize> = None;
        let mut plus: Option<egui::Response> = None;
        ui.allocate_ui(Vec2::new(row_w, card_h + 14.0), |ui| {
            egui::ScrollArea::horizontal().id_salt("eq_presets").max_width(row_w).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (k, (name, g)) in all.iter().enumerate() {
                        let r = self.eq_card(ui, name, g, card_w, card_h);
                        if r.clicked() {
                            self.eq_gains = *g;
                            self.eq_on = true;
                            changed = true;
                        }
                        if let Some(i) = k.checked_sub(EQ_PRESETS.len()) {
                            r.context_menu(|ui| {
                                if menu_item(ui, "Delete Preset") {
                                    drop = Some(i);
                                    ui.close_menu();
                                }
                            });
                        }
                    }
                    // + : save the curve you have
                    let (card, r) = ui.allocate_exact_size(Vec2::new(card_h, card_h), Sense::click());
                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Save as preset");
                    inset(ui.painter(), card, if r.hovered() || self.eq_naming { pal().sel } else { pal().display });
                    let c = card.center();
                    let st = Stroke::new(2.0_f32, pal().ink);
                    ui.painter().line_segment([c - Vec2::new(7.0, 0.0), c + Vec2::new(7.0, 0.0)], st);
                    ui.painter().line_segment([c - Vec2::new(0.0, 7.0), c + Vec2::new(0.0, 7.0)], st);
                    plus = Some(r);
                });
            });
        });
        if let Some(i) = drop {
            let name = self.eq_mine.remove(i).0;
            self.set_note(&format!("EQUALIZER PRESET {} DELETED", name));
            self.dirty = true;
        }
        let Some(plus) = plus else { return changed };
        let pop = ui.id().with("eq_name_pop");
        if plus.clicked() {
            self.eq_naming = !self.eq_naming;
            if self.eq_naming {
                ui.memory_mut(|m| m.open_popup(pop));
                // the name box takes the keyboard at once
                self.ed.id = crate::tools::F_EQ_NAME;
                self.ed.anchor = None;
                self.ed.cur = self.eq_name.chars().count();
            } else {
                ui.memory_mut(|m| m.close_popup());
            }
        }
        if !ui.memory(|m| m.is_popup_open(pop)) {
            self.eq_naming = false;
        }
        let mut save = false;
        egui::popup::popup_above_or_below_widget(
            ui,
            pop,
            &plus,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(260.0);
                crate::para(ui, "PRESET NAME", pal().ink2);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(170.0, bh()), Sense::hover());
                    let o = crate::views::field(
                        ui,
                        &mut self.ed,
                        crate::tools::F_EQ_NAME,
                        &mut self.eq_name,
                        rect,
                        "My preset",
                        false,
                    );
                    save = o.enter || retro_btn_w(ui, "SAVE", 70.0, false).clicked();
                });
            },
        );
        if save {
            let name = if self.eq_name.trim().is_empty() {
                format!("MY EQ {}", self.eq_mine.len() + 1)
            } else {
                self.eq_name.trim().to_uppercase()
            };
            // the same name again: that curve is replaced
            match self.eq_mine.iter_mut().find(|m| m.0 == name) {
                Some(m) => m.1 = self.eq_gains,
                None => self.eq_mine.push((name.clone(), self.eq_gains)),
            }
            self.eq_name.clear();
            self.eq_naming = false;
            self.ed.id = 0;
            ui.memory_mut(|m| m.close_popup());
            self.dirty = true;
            self.set_note(&format!("EQUALIZER PRESET {} SAVED", name));
        }
        changed
    }

    /// One preset card, `w` wide: its name and a preview of its curve, lit when it is the curve on.
    pub(crate) fn eq_card(&self, ui: &mut egui::Ui, name: &str, g: &[f32; 10], w: f32, h: f32) -> egui::Response {
        let (card, r) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("{} preset", name));
        let on = self.eq_on && self.eq_gains == *g;
        inset(ui.painter(), card, if on || r.hovered() { pal().sel } else { pal().display });
        crate::ui_text(ui.painter(), Pos2::new(card.min.x + 6.0, card.min.y + 8.0), Align::Min, name, 1.0, w - 12.0, pal().ink);
        let gr = Rect::from_min_max(Pos2::new(card.min.x + 6.0, card.min.y + 15.0), card.max - Vec2::new(6.0, 5.0));
        let pts: Vec<Pos2> = (0..10)
            .map(|i| Pos2::new(gr.min.x + gr.width() * i as f32 / 9.0, gr.center().y - g[i] / 12.0 * gr.height() * 0.5))
            .collect();
        // (a low card: just its name)
        if gr.height() >= 6.0 {
            // (Studio's screen has one ink)
            let col = if crate::studio::on() { pal().ink } else { pal().red };
            ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5_f32, col)));
        }
        r
    }

    /// The equalizer, docked under the player (as Winamp stacks it): the skin's own with a skin on, the
    /// preset cards under it; Backline's otherwise. X (or the skin's close button) puts it away.
    pub(crate) fn eq_dock(&mut self, ui: &mut egui::Ui) {
        let inner = ui.max_rect();
        window_deco(ui, inner, "EQUALIZER");
        // the close button, in the title strip
        // (drawn to the slot's height: a full-size button would stand taller than the strip's band)
        // (Backline's looks: the small close button every title bar has)
        let flat = crate::winamp_ui::flat_frame().is_some();
        let size = crate::winamp_ui::bar_btn(crate::title_band(inner).1);
        let xr = if flat {
            crate::title_slot(inner, crate::title_right(inner), size, size)
        } else {
            crate::title_slot(inner, crate::title_right(inner), 30.0, 22.0)
        };
        let xb = ui
            .interact(xr, ui.id().with("eq_close"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip("Close");
        if flat {
            crate::winamp_ui::bar_button(ui.painter(), xr, true, xb.is_pointer_button_down_on());
        } else {
            raised_h(ui.painter(), xr, xb.is_pointer_button_down_on(), xb.hovered());
            crate::winamp_ui::as_title(|| ui_text(ui.painter(), xr.center(), Align::Center, "X", 2.0, xr.width() - 6.0, pal().ink));
        }
        if xb.clicked() {
            self.show_eq = false;
        }
        // the page, clear of the frame all round
        let mut page = crate::page_ui(ui, inner);
        let ui = &mut page;
        if self.wa_art.is_some() {
            let full = ui.available_rect_before_wrap();
            // the preset cards under it give way as you size the equalizer up (as the cover beside the player
            // does): lower, then gone; they come back as it gets smaller
            let strip_h = match self.eq_zoom {
                Some(z) => (full.height() - crate::winamp_ui::eq_art_h(z) - 6.0).clamp(0.0, 56.0),
                None => 56.0,
            };
            let strip_h = if strip_h < 30.0 { 0.0 } else { strip_h };
            let eq_area =
                Rect::from_min_max(full.min, Pos2::new(full.max.x, full.max.y - strip_h - if strip_h > 0.0 { 4.0 } else { 0.0 }));
            self.winamp_eq(ui, eq_area);
            let mut changed = false;
            if strip_h > 0.0 {
                let strip = Rect::from_min_max(Pos2::new(full.min.x, full.max.y - strip_h), full.max);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(strip), |ui| {
                    ui.horizontal(|ui| {
                        changed = self.eq_presets(ui, strip_h - 14.0);
                    });
                });
            }
            if changed {
                self.apply_eq();
                self.eq_remember();
                self.dirty = true;
            }
        } else {
            self.eq_view(ui);
        }
    }

    pub(crate) fn eq_view(&mut self, ui: &mut egui::Ui) {
        const LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];
        ui.add_space(6.0);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            if retro_btn_w(ui, if self.eq_on { "EQ ON" } else { "EQ OFF" }, 84.0, self.eq_on).clicked() {
                self.eq_on = !self.eq_on;
                changed = true;
            }
            if retro_btn_w(ui, "AUTO", 64.0, self.eq_auto)
                .tip("Remember EQ per song")
                .clicked()
            {
                self.eq_auto = !self.eq_auto;
                self.dirty = true;
            }
            ui.add_space(8.0);
            changed |= self.eq_presets(ui, 40.0);
        });
        ui.add_space(8.0);
        // Winamp-style: the response curve on a little screen, then the sliders, each filled green to red
        // from the middle line to its knob
        let studio_ink = crate::studio::on().then(crate::studio::ink);
        let heat = move |g: f32| -> Color32 {
            // -12 dB green, 0 yellow-green, +12 red (Studio: all in its ink)
            if let Some(c) = studio_ink {
                return c;
            }
            let f = ((g + 12.0) / 24.0).clamp(0.0, 1.0);
            let (r, gr) = if f < 0.5 { (f * 2.0 * 230.0, 210.0) } else { (230.0, 210.0 - (f - 0.5) * 2.0 * 170.0) };
            Color32::from_rgb(r as u8, gr as u8, 40)
        };
        let eq_on = self.eq_on;
        let col_on = move |c: Color32| if eq_on { c } else { c.gamma_multiply(0.35) };
        let area = ui.available_rect_before_wrap();
        let scale_w = 40.0;
        // the curve
        let (graph, _) = ui.allocate_exact_size(Vec2::new(area.width(), 46.0), Sense::hover());
        inset(ui.painter(), graph, pal().display);
        let gi = graph.shrink2(Vec2::new(10.0, 6.0));
        let gx = |i: usize| gi.min.x + scale_w + (gi.width() - scale_w) * (i as f32 + 0.5) / 10.0;
        let gy = |g: f32| gi.center().y - g / 12.0 * gi.height() * 0.5;
        ui.painter().line_segment(
            [Pos2::new(gi.min.x + scale_w, gi.center().y), Pos2::new(gi.max.x, gi.center().y)],
            Stroke::new(1.0_f32, pal().dim.gamma_multiply(0.6)),
        );
        // a smooth line through the ten bands (each piece coloured by its height)
        let pts: Vec<(f32, f32)> = (0..10).map(|i| (gx(i), self.eq_gains[i])).collect();
        for w in 0..9 {
            let (x0, g0) = pts[w];
            let (x1, g1) = pts[w + 1];
            for s in 0..8 {
                let (u0, u1) = (s as f32 / 8.0, (s + 1) as f32 / 8.0);
                let ease = |u: f32| u * u * (3.0 - 2.0 * u);
                let ga = g0 + (g1 - g0) * ease(u0);
                let gb = g0 + (g1 - g0) * ease(u1);
                ui.painter().line_segment(
                    [Pos2::new(x0 + (x1 - x0) * u0, gy(ga)), Pos2::new(x0 + (x1 - x0) * u1, gy(gb))],
                    Stroke::new(2.0_f32, col_on(heat((ga + gb) / 2.0))),
                );
            }
        }
        ptext(ui.painter(), Pos2::new(gi.min.x, gi.center().y), Align::Min, "CURVE", 1.0, pal().ink2);
        ui.add_space(8.0);

        let area = ui.available_rect_before_wrap();
        let h = (area.height() - 34.0).clamp(80.0, 220.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(area.width(), h), Sense::hover());
        let bands = Rect::from_min_max(Pos2::new(rect.min.x + scale_w, rect.min.y), rect.max);
        let col_w = bands.width() / 10.0;
        let (top, bot) = (rect.min.y + 18.0, rect.max.y - 18.0);
        let p = ui.painter().clone();
        let y0 = top + (bot - top) * 0.5;
        // the dB scale
        for (g, s) in [(12.0f32, "+12"), (0.0, "0 DB"), (-12.0, "-12")] {
            let y = top + (bot - top) * (0.5 - g / 24.0);
            ptext(&p, Pos2::new(rect.min.x + scale_w - 8.0, y), Align::Max, s, 1.0, pal().ink2);
        }
        fill_rect(&p, Rect::from_min_max(Pos2::new(bands.min.x + 4.0, y0), Pos2::new(bands.max.x - 4.0, y0 + 1.0)), pal().dim);
        for i in 0..10 {
            let cx = bands.min.x + col_w * (i as f32 + 0.5);
            let col = Rect::from_min_max(Pos2::new(cx - col_w / 2.0, rect.min.y), Pos2::new(cx + col_w / 2.0, rect.max.y));
            let r = ui.interact(col, ui.id().with(("eq_band", i)), Sense::click_and_drag()).tip("Drag to set · Double-click to reset");
            if r.dragged() || r.clicked() {
                if let Some(pp) = r.interact_pointer_pos() {
                    let f = ((pp.y - top) / (bot - top)).clamp(0.0, 1.0);
                    let mut g = ((12.0 - 24.0 * f) * 2.0).round() / 2.0;
                    if g.abs() < 0.75 {
                        g = 0.0;
                    }
                    self.eq_gains[i] = g;
                    self.eq_on = true;
                    changed = true;
                }
            }
            if r.double_clicked() {
                self.eq_gains[i] = 0.0;
                changed = true;
            }
            let g = self.eq_gains[i];
            let tw = (col_w * 0.28).clamp(6.0, 12.0);
            inset(&p, Rect::from_min_max(Pos2::new(cx - tw / 2.0, top), Pos2::new(cx + tw / 2.0, bot)), pal().groove);
            let y = top + (bot - top) * (0.5 - g / 24.0);
            // the fill: from the middle line to the knob, in the colour of how far it is pushed
            let (fy0, fy1) = if y < y0 { (y, y0) } else { (y0, y) };
            if fy1 - fy0 > 1.0 {
                fill_rect(
                    &p,
                    Rect::from_min_max(Pos2::new(cx - tw / 2.0 + 2.0, fy0), Pos2::new(cx + tw / 2.0 - 2.0, fy1)),
                    col_on(heat(g)),
                );
            }
            raised(&p, Rect::from_center_size(Pos2::new(cx, y), Vec2::new((col_w - 10.0).clamp(12.0, 22.0), 8.0)), r.dragged());
            let gt = if g.abs() < 0.05 { "0".to_string() } else { format!("{:+}", g.round() as i32) };
            ptext(&p, Pos2::new(cx, rect.min.y + 8.0), Align::Center, &gt, 1.0, if self.eq_on { pal().ink } else { pal().dim });
            ptext(&p, Pos2::new(cx, rect.max.y - 8.0), Align::Center, LABELS[i], 1.0, pal().ink2);
        }
        ui.add_space(4.0);
        // (only where a whole line fits: a docked one too short shows it on the sliders' tips)
        if ui.available_height().min(ui.clip_rect().max.y - ui.cursor().min.y) >= 44.0 * crate::font::ui_scale() {
            para(ui, "Drag a slider, or double-click it to reset. The range is +/- 12 dB.", pal().dim);
        }
        if changed {
            self.apply_eq();
            self.eq_remember();
            self.dirty = true;
        }
    }
}
