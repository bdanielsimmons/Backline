//! The visualizer browser (the visuals' right-click: Browse Visualizers..., or a click on their name full screen):
//! every one by family down the side, a picture of each (ui/retro.rs makes the classic ones' once, on this
//! computer), the one pointed at drawn live with the music at the top, starred ones and the last few shown kept to
//! hand, and a box that finds them by name. A click shows one and the browser stays open to try the next.

use crate::visuals::{self, PRESETS};
use crate::widgets::Tip;
use crate::{pal, retro_btn, App};
use eframe::egui::{self, Align, Color32, Layout, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashMap;

/// What the list at the side has picked.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Place {
    Starred,
    Recent,
    /// one of Backline's own groups ("3D", "Screensavers")
    Group(&'static str),
    /// a classic family
    Family(&'static str),
}

/// The browser, while it's open.
pub(crate) struct VisBrowse {
    place: Place,
    /// what's typed in the find box
    find: String,
    /// the one drawn live at the top and everywhere the visuals show: the one being tried, else the one showing
    look: usize,
    /// the one clicked to try and since when: it goes back to the one showing after `TRY_SECS` unless it's kept
    /// (double-click or KEEP IT)
    trial: Option<(usize, f64)>,
    /// the pictures loaded (None: not made yet), and `retro::thumbs_made()` when they were looked for
    tex: HashMap<usize, Option<egui::TextureHandle>>,
    made: u64,
    /// `retro::thumbs_swapped()` when they were loaded (the ready-made ones came in over some made here: all again)
    swapped: u64,
    /// just opened: the side and the grid scrolled to the one showing
    fresh: bool,
}

/// How many shown last are kept in RECENT.
const RECENT: usize = 12;

/// How long one clicked is tried before the one showing comes back (unless it's kept).
const TRY_SECS: f64 = 3.0;

/// Where preset `i` is in the list at the side.
fn place_of(i: usize) -> Place {
    match visuals::retro_of(i) {
        Some(k) => Place::Family(crate::retro::list()[k].group),
        None => Place::Group(PRESETS[i.min(PRESETS.len() - 1)].group),
    }
}

/// The presets saved by these names (gone ones left out).
fn by_names(names: &[String]) -> Vec<usize> {
    names.iter().map(|n| visuals::find(n)).zip(names).filter(|(i, n)| visuals::save_name(*i) == **n && !visuals::hidden(*i)).map(|(i, _)| i).collect()
}

/// A preset's own name, and its group's or family's.
fn names(i: usize) -> (&'static str, &'static str) {
    match visuals::retro_of(i).map(|k| &crate::retro::list()[k]) {
        Some(e) => (e.name, e.group),
        None => {
            let p = &PRESETS[i.min(PRESETS.len() - 1)];
            (p.name, p.group)
        }
    }
}

impl App {
    /// Opens the browser on the family of what's showing.
    pub(crate) fn vis_browse_open(&mut self) {
        let cur = visuals::offered(self.vis_preset);
        self.vis_browse =
            Some(VisBrowse { place: place_of(cur), find: String::new(), look: cur, trial: None, tex: HashMap::new(), made: u64::MAX, swapped: 0, fresh: true });
        self.ed.id = crate::tools::F_VIS_FIND;
    }

    /// (test hook) words typed in the find box.
    pub(crate) fn vis_browse_find(&mut self, words: &str) {
        if let Some(b) = self.vis_browse.as_mut() {
            b.find = words.to_string();
        }
    }

    /// What the visuals show: the one being tried in the browser while it's open, else the one picked.
    pub(crate) fn vis_shown(&self) -> usize {
        self.vis_browse.as_ref().map_or(self.vis_preset, |b| b.look)
    }

    /// Shows preset `i` from now on (kept among the last few shown).
    pub(crate) fn vis_pick(&mut self, i: usize) {
        self.vis_preset = i;
        let n = visuals::save_name(i);
        self.vis_recent.retain(|r| *r != n);
        self.vis_recent.insert(0, n);
        self.vis_recent.truncate(RECENT);
        self.dirty = true;
    }

    fn vis_starred(&self, i: usize) -> bool {
        let n = visuals::save_name(i);
        self.vis_faves.contains(&n)
    }

    fn vis_star(&mut self, i: usize) {
        let n = visuals::save_name(i);
        if self.vis_faves.contains(&n) {
            self.vis_faves.retain(|f| *f != n);
        } else {
            self.vis_faves.push(n);
        }
        self.dirty = true;
    }

    /// The presets the grid shows: those the find box matches (every word, in the name or its family), else the
    /// place picked at the side.
    fn vis_items(&self, b: &VisBrowse) -> Vec<usize> {
        let words: Vec<String> = b.find.to_lowercase().split_whitespace().map(String::from).collect();
        if !words.is_empty() {
            return (0..visuals::count())
                .filter(|&i| !visuals::hidden(i))
                .filter(|&i| {
                    let (n, g) = names(i);
                    let s = format!("{} {}", g, n).to_lowercase();
                    words.iter().all(|w| s.contains(w.as_str()))
                })
                .collect();
        }
        match b.place {
            Place::Starred => by_names(&self.vis_faves),
            Place::Recent => by_names(&self.vis_recent),
            Place::Group(g) => (0..PRESETS.len()).filter(|&i| PRESETS[i].group == g && !visuals::hidden(i)).collect(),
            Place::Family(f) => {
                let l = crate::retro::list();
                (0..l.len()).filter(|&k| l[k].group == f).map(|k| PRESETS.len() + k).collect()
            }
        }
    }

    /// The visualizer browser, while it's open: Esc or Close shuts it, keeping the one kept (not one being tried).
    pub(crate) fn vis_browser(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.vis_browse.take() else { return };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut pick: Option<usize> = None;
        let mut star: Option<usize> = None;
        let mut try_one: Option<usize> = None;
        let mut holding = false;
        let now = ctx.input(|i| i.time);
        let k = crate::font::ui_scale();
        let screen_h = ctx.screen_rect().height();
        let playing = self.cur.is_some() && !self.paused && !self.stopped;
        // the classic ones' library (downloaded the first time), and their pictures, the family shown first
        if !crate::retro::list().is_empty() {
            crate::retro::start(&self.player.viz);
            crate::retro::want_thumbs(match b.place {
                Place::Family(f) if b.find.trim().is_empty() => f,
                _ => "",
            });
        }
        if b.made != crate::retro::thumbs_made() {
            b.made = crate::retro::thumbs_made();
            b.tex.retain(|_, t| t.is_some());
        }
        if b.swapped != crate::retro::thumbs_swapped() {
            b.swapped = crate::retro::thumbs_swapped();
            b.tex.clear();
        }
        crate::credits::panel(ctx, "vis_browse", 1060.0, |ui| {
            let mut enter = false;
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if retro_btn(ui, "CLOSE  (ESC)", false).clicked() {
                        close = true;
                    }
                    ui.add_space(8.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(250.0 * k, crate::bh()), Sense::hover());
                    enter = crate::views::field(ui, &mut self.ed, crate::tools::F_VIS_FIND, &mut b.find, rect, "Find by name", false).enter;
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        crate::widgets::title_line(ui, "VISUALIZERS", 3.0, pal().ink);
                    });
                });
            });
            ui.add_space(6.0);
            let items = self.vis_items(&b);
            if enter {
                pick = items.first().copied();
            }
            let room = (screen_h - 170.0).clamp(320.0, 940.0);
            ui.horizontal_top(|ui| {
                // ---- the side: starred, recent, Backline's own, then the classic families
                let side_w = 210.0 * k;
                ui.allocate_ui_with_layout(Vec2::new(side_w, room), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(side_w);
                    egui::ScrollArea::vertical()
                        .id_salt("vb_side")
                        .max_height(room)
                        .min_scrolled_height(room)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let searching = !b.find.trim().is_empty();
                            let row = |ui: &mut egui::Ui, b: &mut VisBrowse, text: &str, n: usize, at: Place| {
                                let on = !searching && b.place == at;
                                let r = side_row(ui, text, n, on);
                                if on && b.fresh {
                                    r.scroll_to_me(Some(Align::Center));
                                }
                                if r.clicked() {
                                    b.place = at;
                                    b.find.clear();
                                }
                            };
                            let (nf, nr) = (by_names(&self.vis_faves).len(), by_names(&self.vis_recent).len());
                            if nf > 0 {
                                row(ui, &mut b, "STARRED", nf, Place::Starred);
                            }
                            if nr > 0 {
                                row(ui, &mut b, "RECENT", nr, Place::Recent);
                            }
                            for g in visuals::GROUPS {
                                let n = (0..PRESETS.len()).filter(|&i| PRESETS[i].group == *g && !visuals::hidden(i)).count();
                                row(ui, &mut b, &g.to_uppercase(), n, Place::Group(g));
                            }
                            if !crate::retro::list().is_empty() {
                                ui.add_space(6.0);
                                crate::views::dim_line(ui, "Retro, ported by Ryan Circelli", 1.0, pal().ink2);
                                for f in crate::retro::families() {
                                    let n = crate::retro::list().iter().filter(|e| e.group == f).count();
                                    row(ui, &mut b, f, n, Place::Family(f));
                                }
                            }
                        });
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    let rw = ui.available_width();
                    // ---- the one looked at, live, and what to do with it
                    let pw = (rw * 0.55).round();
                    let ph = (pw * 9.0 / 16.0).round();
                    ui.horizontal_top(|ui| {
                        let (pv, _) = ui.allocate_exact_size(Vec2::new(pw, ph), Sense::hover());
                        self.vis_preview(ui, pv, &mut b, playing);
                        // (how long the one being tried has left, draining along the preview's foot)
                        if let Some((_, t)) = b.trial {
                            let left = (1.0 - (now - t) / TRY_SECS).clamp(0.0, 1.0) as f32;
                            let bar = Rect::from_min_size(Pos2::new(pv.left(), pv.bottom() - 3.0), Vec2::new(pv.width() * left, 3.0));
                            ui.painter().rect_filled(bar, 0.0, pal().ink);
                        }
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            let (name, group) = names(b.look);
                            crate::views::dim_line(ui, &group.to_uppercase(), 1.0, pal().ink2);
                            crate::widgets::title_line(ui, name, 2.0, pal().ink);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let on = b.look == self.vis_preset;
                                let tip = if on { "It's showing now" } else { "Keep showing this one" };
                                let keep = retro_btn(ui, if on { "SHOWING" } else { "KEEP IT" }, on).tip(tip);
                                holding = keep.hovered() && !on;
                                if keep.clicked() && !on {
                                    pick = Some(b.look);
                                }
                                let starred = self.vis_starred(b.look);
                                let tip = if starred { "Take it out of STARRED" } else { "Keep it in STARRED, at the top of the list" };
                                if retro_btn(ui, if starred { "STARRED" } else { "STAR" }, starred).tip(tip).clicked() {
                                    star = Some(b.look);
                                }
                            });
                            ui.add_space(6.0);
                            crate::views::dim_line(ui, "CLICK ONE TO TRY IT FOR A FEW SECONDS. DOUBLE-CLICK TO KEEP IT.", 1.0, pal().dim);
                            if !playing {
                                crate::views::dim_line(ui, "PLAY A SONG TO SEE THEM MOVE.", 1.0, pal().dim);
                            }
                            // (the classic ones' library: what it's doing while one waits on it, or the download)
                            let status = crate::retro::status();
                            let says = visuals::retro_of(b.look).is_some() || status.contains("DOWNLOAD");
                            if says && !status.is_empty() {
                                crate::views::dim_line(ui, &status, 1.0, pal().ink2);
                            } else if let Some((have, total)) = crate::retro::thumbs_making() {
                                crate::views::dim_line(ui, &format!("MAKING PICTURES (ONCE): {} OF {}", have, total), 1.0, pal().ink2);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    // ---- the grid: a picture and name each
                    let gh = (room - ph - 10.0).max(120.0);
                    let key = match b.place {
                        _ if !b.find.trim().is_empty() => "find".to_string(),
                        Place::Starred => "starred".to_string(),
                        Place::Recent => "recent".to_string(),
                        Place::Group(g) | Place::Family(g) => g.to_string(),
                    };
                    egui::ScrollArea::vertical()
                        .id_salt(("vb_grid", key))
                        .max_height(gh)
                        .min_scrolled_height(gh)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if items.is_empty() {
                                crate::views::dim_line(ui, "NONE MATCH.", 1.0, pal().dim);
                                return;
                            }
                            let gap = 10.0;
                            let avail = ui.available_width() - 4.0;
                            let cols = ((avail + gap) / (168.0 * k + gap)).floor().max(1.0) as usize;
                            let tw = ((avail - gap * (cols - 1) as f32) / cols as f32).floor();
                            let th = (tw * 9.0 / 16.0).round() + 20.0 * k;
                            for line in items.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for &i in line {
                                        let (r, resp) = ui.allocate_exact_size(Vec2::new(tw, th), Sense::click());
                                        if ui.is_rect_visible(r) {
                                            let tex = self.vis_thumb(ui.ctx(), &mut b, i);
                                            let starred = self.vis_starred(i);
                                            let trying = b.trial.is_some_and(|(t, _)| t == i);
                                            tile(ui.painter(), r, i, tex.as_ref(), trying, i == self.vis_preset, starred);
                                        }
                                        if b.fresh && i == self.vis_preset {
                                            resp.scroll_to_me(Some(Align::Center));
                                        }
                                        if resp.clicked() {
                                            try_one = Some(i);
                                        }
                                        if resp.double_clicked() {
                                            pick = Some(i);
                                            close = true;
                                        }
                                        let starred = self.vis_starred(i);
                                        let resp = resp.tip(names(i).0);
                                        resp.context_menu(|ui| {
                                            if crate::menu_item(ui, "Keep It") {
                                                pick = Some(i);
                                                ui.close_menu();
                                            }
                                            if crate::menu_item(ui, if starred { "Unstar" } else { "Star" }) {
                                                star = Some(i);
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                });
                                ui.add_space(gap);
                            }
                        });
                });
            });
        });
        b.fresh = false;
        if let Some(i) = star {
            self.vis_star(i);
        }
        // one clicked is tried for a few seconds (held while the pointer is on KEEP IT), then the one showing is back
        if let Some(i) = try_one {
            b.trial = Some((i, now));
        }
        if let Some((i, t)) = b.trial {
            if holding {
                b.trial = Some((i, now));
            }
            if now - b.trial.map_or(t, |x| x.1) > TRY_SECS {
                b.trial = None;
                b.look = self.vis_preset;
            } else {
                b.look = i;
                ctx.request_repaint();
            }
        }
        if let Some(i) = pick {
            b.look = i;
            b.trial = None;
            self.vis_pick(i);
        }
        if close {
            if self.ed.id == crate::tools::F_VIS_FIND {
                self.ed.id = 0;
            }
        } else {
            self.vis_browse = Some(b);
        }
    }

    /// The one looked at, live with the music (a classic one's picture while nothing plays: it only moves to
    /// music, and the last one shown would be left standing).
    fn vis_preview(&mut self, ui: &mut egui::Ui, pv: Rect, b: &mut VisBrowse, playing: bool) {
        ui.painter().rect_filled(pv, 0.0, Color32::BLACK);
        if visuals::retro_of(b.look).is_some() && !playing {
            if let Some(t) = self.vis_thumb(ui.ctx(), b, b.look) {
                ui.painter().image(t.id(), pv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        } else {
            self.retro_feed(b.look);
            let (f, dt) = self.vis_frame(ui.ctx());
            let p = ui.painter().with_clip_rect(pv.intersect(ui.clip_rect()));
            let t = ui.ctx().input(|i| i.time);
            let song = self.cur_track().map_or(0, |t| t.id as u64);
            let (viz, ctl) = (&self.player.viz, &self.player.ctl);
            let (pipes, stars) = (&mut self.vis_pipes, &mut self.vis_stars);
            let slot = crate::terrain::PREVIEW_SLOT;
            visuals::paint_preset(&p, pv, slot, b.look, f, dt, &self.vis_gl, pipes, stars, viz, || visuals::hear(viz, ctl, song, t));
            ui.ctx().request_repaint();
        }
        ui.painter().rect_stroke(pv, 0.0, Stroke::new(1.0_f32, pal().edge));
    }

    /// A classic preset's picture, loaded the first time it's on screen (None until it's made).
    fn vis_thumb(&self, ctx: &egui::Context, b: &mut VisBrowse, i: usize) -> Option<egui::TextureHandle> {
        let k = visuals::retro_of(i)?;
        b.tex
            .entry(i)
            .or_insert_with(|| {
                let img = image::open(crate::retro::thumb_path(k)?).ok()?.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                Some(ctx.load_texture(format!("vis picture {}", i), ci, egui::TextureOptions::LINEAR))
            })
            .clone()
    }
}

/// A place in the browser's side list: its name, how many it holds at the right.
fn side_row(ui: &mut egui::Ui, text: &str, n: usize, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), crate::bh()), Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(r, 0.0, pal().row_sel);
    } else if resp.hovered() {
        p.rect_filled(r, 0.0, pal().panel_hover);
    }
    let col = if on { pal().ink } else { pal().ink2 };
    let count = n.to_string();
    let cw = crate::text_w(&count, 2.0);
    crate::ptext(p, Pos2::new(r.max.x - 6.0, r.center().y), Align::Max, &count, 2.0, pal().dim);
    crate::ptext_fit(p, Pos2::new(r.min.x + 6.0, r.center().y), Align::Min, text, 2.0, r.width() - cw - 18.0, col);
    resp
}

/// A tile in the grid: the preset's picture (Backline's own drawn), its name under it; the one showing ringed in
/// the accent, a star on starred ones.
fn tile(p: &egui::Painter, r: Rect, i: usize, tex: Option<&egui::TextureHandle>, trying: bool, showing: bool, starred: bool) {
    let img = Rect::from_min_size(r.min, Vec2::new(r.width(), (r.width() * 9.0 / 16.0).round()));
    p.rect_filled(img, 0.0, Color32::BLACK);
    match (tex, visuals::retro_of(i)) {
        (Some(t), _) => {
            p.image(t.id(), img, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        (None, None) => own_picture(p, img, i),
        (None, Some(_)) => {}
    }
    let (name, _) = names(i);
    let col = if trying || showing { pal().ink } else { pal().ink2 };
    crate::ptext_fit(p, Pos2::new(r.min.x + 2.0, img.max.y + (r.max.y - img.max.y) * 0.5), Align::Min, name, 1.6, r.width() - 4.0, col);
    if showing {
        p.rect_stroke(img.expand(1.0), 0.0, Stroke::new(2.0_f32, pal().accent));
    } else if trying {
        p.rect_stroke(img, 0.0, Stroke::new(1.0_f32, pal().ink));
    } else {
        p.rect_stroke(img, 0.0, Stroke::new(1.0_f32, pal().edge));
    }
    if starred {
        let c = Pos2::new(img.max.x - 11.0, img.min.y + 11.0);
        p.circle_filled(c, 8.0, Color32::from_black_alpha(170));
        star_shape(p, c, 6.0, pal().accent);
    }
}

/// A five-pointed star around `c`.
fn star_shape(p: &egui::Painter, c: Pos2, rad: f32, col: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            let r = if k % 2 == 0 { rad } else { rad * 0.45 };
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect();
    // (drawn as triangles from the middle: the shape isn't convex)
    for k in 0..10 {
        p.add(egui::Shape::convex_polygon(vec![c, pts[k], pts[(k + 1) % 10]], col, Stroke::NONE));
    }
}

/// Backline's own visuals' tiles, drawn: the Terrain's first scene (its sky over its land), pipes, stars.
fn own_picture(p: &egui::Painter, r: Rect, i: usize) {
    let at = |x: f32, y: f32| Pos2::new(r.min.x + r.width() * x, r.min.y + r.height() * y);
    match PRESETS[i.min(PRESETS.len() - 1)].kind {
        visuals::Kind::Terrain | visuals::Kind::Wave => {
            let Some(sc) = crate::terrain::scenes().into_iter().next() else { return };
            let col = |c: [f32; 3]| Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
            let split = r.min.y + r.height() * 0.45;
            p.rect_filled(Rect::from_min_max(r.min, Pos2::new(r.max.x, split)), 0.0, col(sc.sky));
            // the land in bands to the front, a ridge of hills on each
            let n = sc.land.len();
            for (k, c) in sc.land.iter().enumerate() {
                let y0 = split + (r.max.y - split) * k as f32 / n as f32;
                let pts: Vec<Pos2> = (0..=24)
                    .map(|s| {
                        let x = s as f32 / 24.0;
                        let h = ((x * 9.0 + k as f32 * 1.7).sin() * 0.5 + (x * 23.0 + k as f32).sin() * 0.25).abs();
                        Pos2::new(r.min.x + r.width() * x, y0 - h * r.height() * 0.06 * (1.0 + k as f32 * 0.3))
                    })
                    .chain([Pos2::new(r.max.x, r.max.y), Pos2::new(r.min.x, r.max.y)])
                    .collect();
                p.add(egui::Shape::Path(egui::epaint::PathShape { points: pts, closed: true, fill: col(*c), stroke: Stroke::NONE.into() }));
            }
            p.line_segment([Pos2::new(r.min.x, split), Pos2::new(r.max.x, split)], Stroke::new(2.0_f32, col(sc.glow)));
        }
        visuals::Kind::Pipes => {
            let pipes: [(Color32, [(f32, f32); 4]); 3] = [
                (Color32::from_rgb(200, 60, 50), [(0.1, 0.8), (0.1, 0.3), (0.55, 0.3), (0.55, 0.1)]),
                (Color32::from_rgb(60, 150, 220), [(0.3, 0.95), (0.3, 0.6), (0.85, 0.6), (0.85, 0.2)]),
                (Color32::from_rgb(220, 190, 60), [(0.95, 0.85), (0.65, 0.85), (0.65, 0.45), (0.4, 0.45)]),
            ];
            let w = r.height() * 0.07;
            for (c, pts) in pipes {
                let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
                for s in pts.windows(2) {
                    p.line_segment([s[0], s[1]], Stroke::new(w, c));
                }
                for q in &pts[1..pts.len() - 1] {
                    p.circle_filled(*q, w * 0.75, c);
                }
            }
        }
        visuals::Kind::Stars => {
            let mut seed = 7u32;
            for _ in 0..60 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let x = (seed >> 8) as f32 / (1u32 << 24) as f32;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let y = (seed >> 8) as f32 / (1u32 << 24) as f32;
                let near = ((x - 0.5).abs() + (y - 0.5).abs()).min(1.0);
                p.circle_filled(at(x, y), 0.6 + near * 1.8, Color32::from_white_alpha((90.0 + near * 160.0) as u8));
            }
        }
    }
}
