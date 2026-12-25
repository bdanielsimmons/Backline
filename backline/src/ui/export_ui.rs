//! EXPORT's pill in the practice window's title strip and its panel (what to save, where); the saving is in
//! app/export.rs. Declared in tools.rs and shares its helpers.

use super::*;

impl App {
    // --------------------------------------------------------------- EXPORT
    /// EXPORT as a small pill in the practice window's title strip: opens the panel that saves the song or a loop.
    pub(crate) fn export_pill(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        self.tm.export_pill = Some((ui.ctx().cumulative_pass_nr(), r));
        let rr = ui
            .interact(r, ui.id().with("export_pill"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip("Export audio");
        let p = ui.painter().clone();
        pill_face(&p, r, self.export_open, rr.hovered());
        let icon = Rect::from_center_size(Pos2::new(r.min.x + r.height() * 0.5 + 3.0, r.center().y), Vec2::splat(r.height() * 0.5));
        crate::vicon::named(&p, icon, "wave", if rr.hovered() { pal().ink } else { pal().ink2 });
        let words = Rect::from_min_max(Pos2::new(icon.max.x + 2.0, r.min.y), r.max);
        pill_words(&p, words, if self.exporting { "SAVING..." } else { "EXPORT" }, "", pal().ink);
        if rr.clicked() {
            acts.push(Action::ExportPanel);
        }
    }

    /// The EXPORT panel: what to save (the current loop with its times, or the whole song), which version (as you
    /// hear it, full, no vocals, or one stem), the file's type (WAV, FLAC, MP3, M4A: those this computer can make),
    /// its name and folder, and SAVE. One file a save.
    pub(crate) fn export_box(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        float_panel(ui, "EXPORT", |ui| {
            let sc = crate::font::ui_scale();
            ui.set_width(400.0 * sc);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            // title, close
            ui.horizontal(|ui| {
                let (tr, _) = ui.allocate_exact_size(Vec2::new(160.0, bh()), Sense::hover());
                panel_title(ui.painter(), tr, "EXPORT");
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ibutton(ui, "close", "Close", false).clicked() {
                        acts.push(Action::ExportPanel);
                    }
                });
            });
            let col = 52.0;
            // SAVE: the loop set now, with its times, or the whole song
            let lp = self.export_loop();
            let whole = self.export_whole || lp.is_none();
            ui.horizontal(|ui| {
                label(ui, "SAVE", col);
                let words = match lp {
                    Some((a, b)) => format!("CURRENT LOOP {}-{}", short_t(a), short_t(b)),
                    None => "NO LOOP SET".to_string(),
                };
                let r = ui.add_enabled_ui(lp.is_some(), |ui| retro_btn_w(ui, &words, 0.0, !whole)).inner;
                if r.tip(if lp.is_some() { "Current A-B loop" } else { "Set an A-B loop first" }).clicked() {
                    self.export_whole = false;
                }
                if retro_btn_w(ui, "WHOLE SONG", 0.0, whole).clicked() && lp.is_some() {
                    self.export_whole = true;
                }
            });
            // AS: one version (a song not split has only "as you hear it"; the guitar and piano ones need a song split
            // in six)
            let parts = self.export_parts();
            let split = parts > 0;
            let six_at = crate::EXPORT_SIX;
            let pick = match parts {
                0 => 0,
                6 => self.export_pick,
                _ if self.export_pick >= six_at => 0,
                _ => self.export_pick,
            };
            let tips = [
                "Current speed, pitch, EQ and stems",
                "Full mix",
                "Without vocals",
                "Drums only",
                "Bass only",
                if parts == 6 { "Everything else: horns, organ, synths (no vocals, bass, drums, guitar or piano)" } else { "Guitars, keys, horns (no vocals, bass or drums)" },
                "Vocals only",
                "Without guitar",
                "Guitar only",
                "Piano only",
            ];
            let mut choose = |ui: &mut egui::Ui, i: usize| {
                if retro_btn_w(ui, crate::EXPORT_AS[i].0, 0.0, pick == i).tip(tips[i]).clicked() && split {
                    self.export_pick = i;
                    self.dirty = true;
                }
            };
            ui.horizontal_wrapped(|ui| {
                label(ui, "AS", col);
                let n = if split { 3 } else { 1 };
                (0..n).for_each(|i| choose(ui, i));
            });
            if split {
                ui.horizontal_wrapped(|ui| {
                    label(ui, "", col);
                    (3..six_at).for_each(|i| choose(ui, i));
                });
                if parts == 6 {
                    ui.horizontal_wrapped(|ui| {
                        label(ui, "", col);
                        (six_at..crate::EXPORT_AS.len()).for_each(|i| choose(ui, i));
                    });
                }
            } else {
                dim_line(ui, "Split this song in Stems to save it without vocals, or one stem at a time.", 1.0, pal().dim);
            }
            // TYPE: the kinds of file this computer can make
            let kind = self.export_kind();
            ui.horizontal_wrapped(|ui| {
                label(ui, "TYPE", col);
                for k in crate::encode::offered() {
                    let tip = match k {
                        crate::encode::Kind::Wav => "Lossless, for any app",
                        crate::encode::Kind::Flac => "Lossless, half the size",
                        crate::encode::Kind::Mp3 => "Small, plays anywhere",
                        crate::encode::Kind::M4a => "Small, for phones and Apple apps",
                    };
                    if retro_btn_w(ui, k.name(), 0.0, kind == k).tip(tip).clicked() {
                        self.export_type = k.index();
                        self.dirty = true;
                    }
                }
            });
            // the file and where it goes
            let plan = self.export_plan();
            ui.horizontal(|ui| {
                label(ui, "FILE", col);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), bh()), Sense::hover());
                let (text, c) = match &plan {
                    Ok(p) => (p.name.clone(), pal().ink),
                    Err(e) => (e.to_string(), pal().dim),
                };
                crate::ui_text(ui.painter(), Pos2::new(r.min.x + 2.0, r.center().y), Align::Min, &text, 1.5, r.width() - 4.0, c);
            });
            ui.horizontal(|ui| {
                label(ui, "INTO", col);
                let dir = self.export_folder();
                let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| dir.display().to_string());
                let room = (ui.available_width() - 190.0 * sc).max(60.0);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(room, bh()), Sense::hover());
                resp.tip(dir.display().to_string());
                crate::ui_text(ui.painter(), Pos2::new(r.min.x + 2.0, r.center().y), Align::Min, &name, 1.5, r.width() - 4.0, pal().ink);
                if retro_btn_w(ui, "OPEN", 0.0, false).tip("Show in folder").clicked() {
                    self.export_show();
                }
                if retro_btn_w(ui, "CHANGE", 0.0, false).tip("Change folder").clicked() {
                    acts.push(Action::ExportFolder);
                }
            });
            // save
            ui.vertical_centered(|ui| {
                let save = format!("SAVE {}", kind.name());
                let text = if self.exporting { "SAVING..." } else { save.as_str() };
                let r = ui.add_enabled_ui(plan.is_ok() && !self.exporting, |ui| retro_btn_w(ui, text, 180.0, false)).inner;
                if r.tip("Save with current speed, pitch and EQ").clicked() {
                    acts.push(Action::Export);
                }
            });
        });
    }
}
