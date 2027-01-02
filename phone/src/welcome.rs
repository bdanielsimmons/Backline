//! WELCOME, shown once (the first run, and once after the update that brought it): each tab along the bottom with
//! its picture and what it's for, in plain words, and GOT IT. A tab tapped meanwhile puts it away too.

use crate::*;

/// The tabs as the welcome tells them: the picture, the name, what it's for.
const LINES: [(&str, &str, &str); 5] = [
    ("search", "SONGS", "Find a song on YouTube: type its name and tap GO. Music already on your phone: MY FILES."),
    ("play", "PLAYING", "The song playing, big, with big keys. The strip at the top of the other screens opens it too."),
    ("wave", "PRACTICE", "Loop the hard part, slow it down, change its pitch, count yourself in. A metronome and a tuner too."),
    ("headphones", "MY TRACKS", "Songs you've hearted or saved, your playlists, your loops, your phone's music."),
    ("gear", "SETTINGS", "Bigger text, and your playlists from Backline on your computer."),
];

impl App {
    /// The welcome, filling `r` (the room above the tabs).
    pub(crate) fn welcome_ui(&mut self, ui: &mut egui::Ui, r: Rect) {
        studio::frame(ui.painter(), r, "Welcome");
        let inner = r.shrink2(Vec2::new(16.0, 18.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(Align::Min)));
        c.set_clip_rect(inner.expand(2.0));
        egui::ScrollArea::vertical().id_salt("welcome").auto_shrink([false, false]).show(&mut c, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let (hr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
            studio::dot(ui.painter(), hr.left_center(), egui::Align2::LEFT_CENTER, "BACKLINE", 22.0, studio::ink());
            // (an iPhone has no Back button)
            crate::mine::hint(
                ui,
                if cfg!(target_os = "ios") {
                    "Practise with any song. The tabs along the bottom take you everywhere."
                } else {
                    "Practise with any song. The tabs along the bottom take you everywhere, and Back always takes you back."
                },
            );
            ui.add_space(8.0);
            for (icon, name, what) in LINES {
                let w = ui.available_width();
                let tx = 52.0;
                let lines = wrap(what, 1.3, w - tx - 6.0);
                let h = (24.0 + lines.len() as f32 * 18.0).max(48.0);
                let (row, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                let p = ui.painter();
                let box_r = Rect::from_min_size(row.min + Vec2::new(0.0, 2.0), Vec2::splat(42.0));
                studio::key(p, box_r, false, false, false);
                crate::vicon::named(p, box_r.shrink(11.0), icon, studio::ink());
                studio::px(p, Pos2::new(row.min.x + tx, row.min.y + 10.0), egui::Align2::LEFT_CENTER, name, 12.0, studio::ink());
                for (i, l) in lines.iter().enumerate() {
                    ptext(p, Pos2::new(row.min.x + tx, row.min.y + 30.0 + i as f32 * 18.0), Align::Min, l, 1.3, pal().ink2);
                }
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
            if word_keys(ui, "welcome_ok", &[("GOT IT", true)]).is_some() {
                self.welcomed = true;
                self.save_settings();
            }
            ui.add_space(12.0);
        });
    }
}
