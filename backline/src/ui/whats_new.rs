//! WHAT'S NEW over the dimmed app: this version's notes and the few before it, one line a change with its area
//! as a tag (`NEWS_AREAS`). Declared in views.rs.

use super::*;

/// The parts of the app a note can be about: a note written "Area: what changed" shows its area as a tag.
pub(crate) const NEWS_AREAS: [&str; 25] = [
    "App", "Library", "Player", "Playlist", "Queue", "Practice", "Chart", "Now Playing", "Visuals", "Skins", "Looks", "Window",
    "Tunes", "Loops", "Diary", "Lines", "Chords", "Ear Training", "Reading", "Settings", "Sync", "Files", "Tidal",
    "Mac", "Mini Player",
];

/// A release's notes as What's New shows them: one line a change, (area, words), from the notes written for GitHub
/// (the details under each, the headings and the download instructions left out).
pub(crate) fn news_lines(body: &str) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    for line in body.lines() {
        if line.trim().trim_start_matches('#').trim().eq_ignore_ascii_case("downloads") {
            break;
        }
        if line.trim_start().starts_with('#') || (line.starts_with(char::is_whitespace) && line.trim_start().starts_with("- ")) {
            continue;
        }
        let l = line.trim().replace(['`'], "").replace("**", "");
        if l.is_empty() || l.starts_with("Full Changelog") || l.starts_with("<!--") {
            continue;
        }
        let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).unwrap_or(&l).trim();
        let l = l.strip_prefix("New: ").unwrap_or(l);
        let area = NEWS_AREAS.iter().find(|a| l.strip_prefix(**a).is_some_and(|r| r.starts_with(": ")));
        match area {
            Some(a) => out.push((Some(a.to_string()), l[a.len() + 2..].to_string())),
            None => out.push((None, l.to_string())),
        }
    }
    out
}

/// The size of an area's tag in What's New.
pub(crate) const NEWS_TAG_PX: f32 = 1.25;

/// One change in What's New: its area as a tag in a column `tag_w` wide (so the words line up), then the words.
pub(crate) fn news_line(ui: &mut egui::Ui, area: Option<&str>, text: &str, tag_w: f32) {
    // (each change starts with a capital, whatever its note)
    let mut cs = text.chars();
    let text = cs.next().map(|c| c.to_uppercase().chain(cs).collect::<String>()).unwrap_or_default();
    ui.horizontal_top(|ui| {
        if tag_w > 0.0 {
            let (r, _) = ui.allocate_exact_size(Vec2::new(tag_w, 24.0), Sense::hover());
            if let Some(a) = area {
                let w = crate::font::text_w(&a.to_uppercase(), NEWS_TAG_PX) + 14.0;
                let pill = Rect::from_min_size(Pos2::new(r.min.x, r.min.y + 3.0), Vec2::new(w, 19.0));
                // (small square corners, as the app's tags are; Studio: a box in the screen's ink, as its KEY and BPM)
                let ink = if crate::studio::on() {
                    ui.painter().rect_stroke(pill, 0.0, egui::Stroke::new(1.0_f32, crate::studio::ink()));
                    crate::studio::ink()
                } else {
                    ui.painter().rect_filled(pill, crate::corner(), pal().display.lerp_to_gamma(pal().accent, 0.22));
                    pal().ink
                };
                crate::font::keep_caps(|| ptext_fit(ui.painter(), pill.center(), Align::Center, &a.to_uppercase(), NEWS_TAG_PX, w - 8.0, ink));
            }
        }
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            crate::wrapped(ui, &text, pal().ink2);
        });
    });
}

impl App {
    /// WHAT'S NEW, over the dimmed app: the notes of this version and the few before it, newest first.
    pub(crate) fn news_panel(&mut self, ctx: &egui::Context) {
        let Some(notes) = self.news.clone() else { return };
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("news_dim"))).rect_filled(
            screen,
            0.0,
            egui::Color32::from_black_alpha(170),
        );
        let me = crate::update::build();
        let mut close = false;
        let mut go_on = false;
        // (what was playing before the update: carried on from here, as the Continue bar behind this would)
        let resume = self
            .store
            .last
            .as_ref()
            .filter(|_| crate::practice_tools() && (self.cur.is_none() || self.stopped))
            .map(|l| (l.version.title.clone(), l.version.artist.clone(), crate::fmt_time(l.pos)));
        egui::Area::new(egui::Id::new("news_panel"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                crate::widgets::float_frame(
                    ui, "", egui::Frame::none().fill(pal().panel).stroke(egui::Stroke::new(2.0_f32, pal().edge)).inner_margin(16.0),
                    |ui| {
                        let w = 560.0_f32.min(screen.width() - 40.0);
                        ui.set_width(w);
                        title_line(ui, "WHAT'S NEW", 3.0, pal().ink);
                        egui::ScrollArea::vertical().max_height((screen.height() * 0.45).max(160.0)).show(ui, |ui| {
                            ui.set_width(w - 16.0);
                            // the areas' tags in one column, as wide as the widest shown, so the words line up
                            let all: Vec<(&String, Vec<(Option<String>, String)>)> =
                                notes.iter().map(|(t, b)| (t, news_lines(b))).collect();
                            let tag_w = all
                                .iter()
                                .flat_map(|(_, l)| l.iter().filter_map(|(a, _)| a.as_ref()))
                                .map(|a| crate::font::text_w(&a.to_uppercase(), NEWS_TAG_PX) + 16.0)
                                .fold(0.0_f32, f32::max);
                            for (tag, lines) in all {
                                // a version that changed nothing you'd notice isn't listed
                                if lines.is_empty() {
                                    continue;
                                }
                                let this = tag.rsplit('.').next().and_then(|n| n.parse::<u64>().ok()) == Some(me);
                                section_header(
                                    ui,
                                    &format!("{}{}", tag.to_uppercase(), if this { "  (THIS VERSION)" } else { "" }),
                                );
                                for (area, text) in &lines {
                                    news_line(ui, area.as_deref(), text, tag_w);
                                }
                                ui.add_space(6.0);
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if let Some((title, artist, at)) = &resume {
                                let who = if artist.is_empty() { String::new() } else { format!(" by {}", artist) };
                                // (a long title shortened to the box's width, whole in the tip: the box never
                                // stretches to fit it)
                                let whole = format!("Continue: {}{}", title, who);
                                let label = crate::font::fit(&whole, 2.0, w - 20.0);
                                if retro_btn(ui, &label, true)
                                    .tip(format!("{} · From {}", whole, at))
                                    .clicked()
                                {
                                    go_on = true;
                                }
                            }
                            if retro_btn(ui, "GOT IT", resume.is_none()).clicked() {
                                close = true;
                            }
                        });
                    },
                );
            });
        if go_on || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.news = None;
            self.seen_build = crate::update::build();
            self.dirty = true;
        }
        if go_on {
            self.apply(Action::Continue);
        }
    }
}
