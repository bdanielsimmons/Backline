//! YouTube search's results as a page of videos (the YouTube page's box, words instead of a link): a grid of cards
//! like YouTube's own, each the video's picture with its length on it, its name over two lines and its channel. A
//! click keeps it in My Clips and plays it, as the phone does; right-click has the song's menu. A narrow page (the
//! styles' library column) lists them as rows, the picture at the left.

use crate::font::{ptext, text_w};
use crate::store::Ext;
use crate::{fmt_time, menu_item, pal, retro_btn, title_line, Action, App, Tip};
use eframe::egui::{self, Align, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashSet;

/// The picture YouTube makes of a video at 16:9 (its 4:3 one has black bands above and below).
fn wide_pic(e: &Ext) -> String {
    format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", e.src)
}

/// How wide words come out in a row, as `row_text` draws them (the skin's smooth font, or the pixel font).
fn words_w(p: &egui::Painter, s: &str) -> f32 {
    if crate::winamp_ui::chrome_on() {
        let font = egui::FontId::proportional((crate::ROW_H * 0.62 * crate::font::ui_scale()).max(11.0));
        p.layout_no_wrap(s.to_string(), font, Color32::WHITE).size().x
    } else {
        text_w(s, 2.0)
    }
}

/// A name over two lines at most: as many words as fit on the first, the rest on the second (cut short there).
fn two_lines(p: &egui::Painter, s: &str, w: f32) -> (String, String) {
    let words: Vec<&str> = s.split_whitespace().collect();
    let (mut first, mut k) = (String::new(), 0);
    for (i, wd) in words.iter().enumerate() {
        let next = if first.is_empty() { wd.to_string() } else { format!("{} {}", first, wd) };
        if !first.is_empty() && words_w(p, &next) > w {
            break;
        }
        (first, k) = (next, i + 1);
    }
    (first, words[k..].join(" "))
}

/// A small dark label on a video's picture (its length, PLAYING, IN MY CLIPS), its right or left end at `at`.
fn badge(p: &egui::Painter, at: Pos2, align: Align, text: &str, col: Color32) {
    let w = text_w(text, 1.3) + 10.0;
    let x0 = if align == Align::Max { at.x - w } else { at.x };
    let r = Rect::from_min_size(Pos2::new(x0, at.y - 9.0), Vec2::new(w, 18.0));
    p.rect_filled(r, 3.0, Color32::from_black_alpha(200));
    ptext(p, Pos2::new(r.min.x + 5.0, r.center().y), Align::Min, text, 1.3, col);
}

impl App {
    /// A YouTube search's videos: back to the YouTube page, what was searched, the videos (cards, or rows when
    /// narrow), and MORE RESULTS at the foot.
    pub(crate) fn yt_results_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        ui.add_space(6.0);
        if crate::ibtn(ui, &crate::IC_BACK, "YOUTUBE", false).tip("Back to YouTube").clicked() {
            self.yt_browse = false;
            return;
        }
        ui.add_space(4.0);
        title_line(ui, &self.yt_q.clone(), 3.0, pal().ink);
        let n = self.yt_found.len();
        title_line(ui, &format!("{} video{}", n, if n == 1 { "" } else { "s" }), 2.0, pal().ink2);
        ui.add_space(8.0);
        let list = self.yt_found.clone();
        let playing = self.cur_track().map(|t| t.id);
        let mine: HashSet<i64> = self.store.yt.iter().map(|e| e.id).collect();
        let w = ui.available_width();
        let gap = 14.0;
        if w < 330.0 {
            // ---- narrow: a row each, the picture at the left
            for e in &list {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 74.0), Sense::hover());
                if ui.is_rect_visible(r) {
                    let pic = Rect::from_min_size(Pos2::new(r.min.x, r.min.y + 4.0), Vec2::new(118.0, 66.0));
                    self.video(ui, acts, e, r, pic, playing == Some(e.id), mine.contains(&e.id));
                }
            }
        } else {
            // ---- cards, as many across as fit
            let cols = ((w + gap) / (210.0 + gap)).floor().max(1.0) as usize;
            let cw = (w - gap * (cols - 1) as f32) / cols as f32;
            let ch = cw * 9.0 / 16.0 + 64.0;
            for chunk in list.chunks(cols) {
                let (row, _) = ui.allocate_exact_size(Vec2::new(w, ch), Sense::hover());
                if ui.is_rect_visible(row) {
                    for (k, e) in chunk.iter().enumerate() {
                        let r = Rect::from_min_size(Pos2::new(row.min.x + k as f32 * (cw + gap), row.min.y), Vec2::new(cw, ch));
                        let pic = Rect::from_min_size(r.min, Vec2::new(cw, cw * 9.0 / 16.0));
                        self.video(ui, acts, e, r, pic, playing == Some(e.id), mine.contains(&e.id));
                    }
                }
                ui.add_space(gap);
            }
        }
        // (more of the same search, up to a hundred)
        if n >= self.yt_n && self.yt_n < 96 {
            ui.add_space(6.0);
            if retro_btn(ui, if self.yt_busy { "SEARCHING..." } else { "MORE RESULTS" }, false).tip("Show more videos").clicked() {
                acts.push(Action::YtSearch(self.yt_n + 24));
            }
        }
    }

    /// One video in `r`, its picture in `pic` and its words beside or under it: a click keeps it in My Clips and plays
    /// it; right-click, the song's menu.
    #[allow(clippy::too_many_arguments)]
    fn video(&self, ui: &mut egui::Ui, acts: &mut Vec<Action>, e: &Ext, r: Rect, pic: Rect, now: bool, mine: bool) {
        let h = ui
            .interact(r.expand(4.0), ui.id().with(("yt_found", e.id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .tip(if mine { "Play · In My Clips · Right-click for more" } else { "Play and add to My Clips · Right-click for more" });
        let p = ui.painter().clone();
        if h.hovered() {
            p.rect_filled(r.expand(4.0), 5.0, pal().ink.gamma_multiply(0.08));
        }
        crate::row_cover(ui, pic, &wide_pic(e));
        if now {
            p.rect_stroke(pic.expand(1.0), 3.0, Stroke::new(2.0_f32, pal().accent));
        }
        if e.dur > 0.0 {
            badge(&p, Pos2::new(pic.max.x - 4.0, pic.max.y - 13.0), Align::Max, &fmt_time(e.dur), Color32::WHITE);
        }
        if now {
            badge(&p, Pos2::new(pic.min.x + 4.0, pic.min.y + 13.0), Align::Min, "PLAYING", Color32::WHITE);
        } else if mine {
            badge(&p, Pos2::new(pic.min.x + 4.0, pic.min.y + 13.0), Align::Min, "IN MY CLIPS", Color32::from_gray(210));
        }
        // the name over two lines, the channel under it (beside the picture in a row, under it on a card)
        let beside = pic.max.x + 10.0 < r.max.x - 40.0 && pic.height() < r.height() - 4.0;
        let (x, y0) = if beside { (pic.max.x + 10.0, r.min.y + 6.0) } else { (r.min.x + 2.0, pic.max.y + 6.0) };
        let tw = r.max.x - x - 2.0;
        let (l1, l2) = two_lines(&p, &e.title, tw);
        crate::row_text(&p, Pos2::new(x, y0 + 9.0), Align::Min, &l1, tw, pal().ink);
        if !l2.is_empty() {
            crate::row_text(&p, Pos2::new(x, y0 + 28.0), Align::Min, &l2, tw, pal().ink);
        }
        crate::row_text(&p, Pos2::new(x, y0 + 48.0), Align::Min, &e.artist, tw, pal().ink2);
        if h.clicked() {
            acts.push(Action::YtPick(e.id));
        }
        let liked = self.liked.contains(&e.id);
        h.context_menu(|ui| {
            crate::song_items(ui, acts, &e.to_track(), liked, false);
            crate::link_item(ui, acts, crate::track_link(&e.to_track(), Some(e)));
            if !mine && menu_item(ui, "Save to My Clips") {
                acts.push(Action::YtKeep(e.id));
                ui.close_menu();
            }
        });
    }
}
