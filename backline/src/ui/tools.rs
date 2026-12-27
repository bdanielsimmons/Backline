//! Floating tools and the typed number boxes (`F_*`, `entry`, `num_step`), with the helpers their files share:
//! focus_timer.rs, metro_ui.rs, tuner_ui.rs, export_ui.rs and lead_sheet.rs (CHART) are declared here.

use crate::Within;
use crate::band;
use crate::chart;
use crate::{Knob, Opt};
use crate::font::{ptext, ptext_fit, text_w};
use crate::views::{dim_line, field, label, F_CHART, F_IREAL};
use crate::{bh, check_box, fill_rect, inset, lcd_box, outline, pal, para, retro_btn, retro_btn_fit, retro_btn_w, Action, App, Tip};
use eframe::egui::{self, Align, Color32, Pos2, Rect, Sense, Vec2};
use std::time::{Duration, Instant};

#[path = "focus_timer.rs"]
mod focus_timer;
#[path = "export_ui.rs"]
mod export_ui;
#[path = "metro_ui.rs"]
mod metro_ui;
#[path = "tuner_ui.rs"]
mod tuner_ui;
pub(crate) use tuner_ui::Tuner;
#[path = "lead_sheet.rs"]
mod lead_sheet;

/// Playback speed presets, in percent (any other speed can be typed).
pub(crate) const SPEEDS: [u32; 7] = [50, 75, 100, 125, 150, 200, 250];

/// "1X", "1.25X", "0.5X"
pub(crate) fn speed_label(pct: u32) -> String {
    let s = format!("{:.2}", pct as f32 / 100.0);
    format!("{}X", s.trim_end_matches('0').trim_end_matches('.'))
}

/// The next preset up, wrapping round to the slowest.
pub(crate) fn next_speed(pct: u32) -> u32 {
    SPEEDS.iter().copied().find(|&s| s > pct).unwrap_or(SPEEDS[0])
}

// text-field ids for the boxes below (the lists use 1..13)
/// The boxes that hold a number (tempo, beats, times...): no cut/copy/paste menu on them.
pub fn is_number_field(id: u32) -> bool {
    matches!(
        id,
        F_FOCUS..=F_SPEED
            | F_TR_LOOPS
            | F_TR_STEP
            | F_BAND_BPM
            | F_UNIT
            | F_INFO_KEY
            | F_INFO_BPM
            | F_T_YEAR
            | F_LN_BPM
            | F_LN_SUB
            | F_RD_BPM
            | F_PR_BPM
            | F_COUNT_IN
            | F_PITCH
            | F_PITCH_FINE
            | F_LONG_EVERY
            | F_LONG_MINS
    )
}

pub const F_FOCUS: u32 = 30;
pub const F_REST: u32 = 31;
pub const F_BLOCKS: u32 = 32;
pub const F_BPM: u32 = 33;
pub const F_BEATS: u32 = 34;
pub const F_GAP_PLAY: u32 = 35;
pub const F_GAP_MUTE: u32 = 36;
pub const F_RAMP_BARS: u32 = 37;
pub const F_RAMP_BPM: u32 = 38;
pub const F_SHIFT: u32 = 39;
pub const F_LOOP_A: u32 = 40;
pub const F_LOOP_B: u32 = 41;
pub const F_SPEED: u32 = 42;
pub const F_TR_LOOPS: u32 = 43;
pub const F_TR_STEP: u32 = 44;
pub const F_CHART_Q: u32 = 45;
pub const F_BAND_BPM: u32 = 46;
pub const F_UNIT: u32 = 47;
pub const F_LOOK: u32 = 49;
pub const F_WINAMP: u32 = 50;
pub const F_BAR: u32 = 51;
pub const F_CHORD: u32 = 52;
pub const F_INFO_TITLE: u32 = 53;
pub const F_INFO_ARTIST: u32 = 54;
pub const F_CL_CHANGES: u32 = 55;
pub const F_T_WRITER: u32 = 56;
pub const F_T_YEAR: u32 = 59;
pub const F_T_FROM: u32 = 60;
pub const F_T_STYLE: u32 = 61;
pub const F_PROG_NEW: u32 = 62;
pub const F_LN_BPM: u32 = 66;
pub const F_LN_SUB: u32 = 67;
pub const F_CB_NAME: u32 = 68;
pub const F_CLIP_NAME: u32 = 69;
pub const F_CLIP_NOTE: u32 = 70;
pub const F_TR_PROG: u32 = 71;
pub const F_RD_BPM: u32 = 72;
pub const F_TIDAL_PL: u32 = 73;
pub const F_GRIP_NAME: u32 = 74;
pub const F_CLIP_GROUP: u32 = 75;
pub const F_GROUP_NAME: u32 = 76;
/// the filter over your Tidal library (MY TRACKS, PLAYLISTS, ALBUMS, ARTISTS)
pub const F_LIB_FILTER: u32 = 77;
/// the song's tempo in practice (next to the count-off)
pub const F_PR_BPM: u32 = 78;
/// the name for an equalizer curve you save
pub const F_EQ_NAME: u32 = 79;
/// the Tidal search box
pub const F_SEARCH: u32 = 80;
/// the filter over your saved loops
pub const F_LOOPS_FILTER: u32 = 81;
/// the pitch, typed (semitones like +0.25, or cents like -30c)
pub const F_PITCH: u32 = 82;
pub const F_INFO_KEY: u32 = 57;
pub const F_INFO_ALBUM: u32 = 90;
pub const F_INFO_FILE: u32 = 91;
/// the tag of each take (plus its index)
pub const F_TAKE_TAG: u32 = 2000;
pub const F_INFO_BPM: u32 = 58;
/// the focus timer's long rest: after how many blocks, and how long
pub const F_LONG_EVERY: u32 = 96;
pub const F_LONG_MINS: u32 = 97;
/// MY PLAN: a new keeper
pub const F_PLAN_KEEPER: u32 = 98;
/// (the same box again, in the fun block's "A keeper?", on the same page)
pub const F_PLAN_KEEPER_FUN: u32 = 99;
/// DIARY: practice added by hand (what, minutes)
pub const F_DIARY_ADD_NAME: u32 = 101;
pub const F_DIARY_ADD_MIN: u32 = 102;
/// PREFERENCES > SYNC: the other computer's code
pub const F_SYNC_CODE: u32 = 103;
/// DIARY: the day's notes
pub const F_DIARY_NOTE: u32 = 104;
/// DIARY > ALL NOTES: the search
pub const F_NOTES_SEARCH: u32 = 105;
/// the box that finds a playlist to put a song in (ADD TO PLAYLIST)
pub const F_PL_FIND: u32 = 106;
/// PITCH: the A the record is tuned to, and the A you play at (Hz)
pub const F_REC_A: u32 = 107;
pub const F_MY_A: u32 = 108;
/// PROGRESSION LAB: the progression's name
pub const F_LAB_NAME: u32 = 109;
/// PROGRESSION LAB: a chord's own name (CALL IT > CUSTOM)
pub const F_LAB_CUSTOM: u32 = 110;
/// the count-off before each pass of the loop (beats, or bars typed)
pub const F_COUNT_IN: u32 = 111;
/// PITCH: the fine tuning, in cents (the key is F_PITCH, in half steps)
pub const F_PITCH_FINE: u32 = 112;
/// TUNER: the A you tune to (the same A as PITCH's)
pub const F_TUNER_A: u32 = 113;
/// the visualizer browser's find box
pub const F_VIS_FIND: u32 = 114;
/// shared playlists: a friend's code, a song link, your name
pub const F_SHARE_JOIN: u32 = 115;
pub const F_SHARE_LINK: u32 = 116;
pub const F_SHARE_NAME: u32 = 117;

impl App {
    /// A box you can type into. Shows `shown`; returns the typed text when you press Enter or click away.
    pub(crate) fn entry(&mut self, ui: &mut egui::Ui, id: u32, w: f32, shown: &str) -> Option<String> {
        // never narrower than what it shows
        let w = (w * crate::font::ui_scale()).max(crate::text_w(shown, 2.0) + 18.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, bh()), Sense::hover());
        // (in a strip, `- value +`: the value between the keys, no box of its own)
        crate::strip_well(ui.painter(), rect);
        let editing = self.ed.id == id;
        if editing && self.ebuf_id != id {
            self.ebuf = shown.to_string();
            self.ebuf_id = id;
        }
        let out = if editing {
            field(ui, &mut self.ed, id, &mut self.ebuf, rect, "", false)
        } else {
            let mut tmp = shown.to_string();
            field(ui, &mut self.ed, id, &mut tmp, rect, "", false)
        };
        if self.ebuf_id == id && (out.enter || self.ed.id != id) {
            if out.enter {
                self.ed.id = 0;
            }
            self.ebuf_id = 0;
            return Some(std::mem::take(&mut self.ebuf));
        }
        None
    }

    /// `-  [typed number]  +`
    pub(crate) fn num_step(
        &mut self,
        ui: &mut egui::Ui,
        acts: &mut Vec<Action>,
        id: u32,
        w: f32,
        k: Knob,
        shown: String,
        tip: &str,
    ) {
        // (one strip: the owner's pick on style sheet 13)
        crate::strip(ui, |ui| {
            if retro_btn_w(ui, "-", 28.0, false).tip(tip).clicked() {
                acts.push(Action::Knob(k, -1));
            }
            let typed = ui.scope(|ui| self.entry(ui, id, w, &shown));
            typed.response.tip(tip);
            if let Some(t) = typed.inner {
                acts.push(Action::SetKnob(k, t));
            }
            if retro_btn_w(ui, "+", 28.0, false).tip(tip).clicked() {
                acts.push(Action::Knob(k, 1));
            }
        });
        // (a little room after it, unless it's part of a bigger strip)
        if !crate::in_strip() {
            ui.add_space(6.0);
        }
    }

    /// The speed presets and a box for any speed (25 to 250 percent), for a speed button's right-click menu.
    pub(crate) fn speed_menu(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Action>) {
        for s in SPEEDS {
            let mark = if self.speed == s { "> " } else { "   " };
            if crate::menu_item(ui, &format!("{}{}", mark, speed_label(s))) {
                acts.push(Action::Speed(s));
                ui.close_menu();
            }
        }
        ui.horizontal(|ui| {
            self.num_step(
                ui,
                acts,
                F_SPEED,
                64.0,
                Knob::Speed,
                format!("{}%", self.speed),
                "Speed, 25 to 250%",
            );
        });
    }

    // ---------------------------------------------------------------- TIMER
    /// Flash border, the focus timer, the metronome and the tuner (each opens from its pill; one big panel at a time).
    pub(crate) fn floating_tools(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        // (the tuner lets go of the mic and its note when it can't be seen, so before anything)
        self.tuner_tick(ctx);
        if !crate::practice_tools() {
            return;
        }
        self.timer_logic(acts);
        let flash = self.pomo_flash.is_some_and(|t| self.pomo == 3 || t.elapsed().as_secs() < 6);
        let blink = flash && ((ctx.input(|i| i.time) * 2.5) as u32).is_multiple_of(2);
        if flash {
            ctx.request_repaint_after(Duration::from_millis(200));
            if blink {
                let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("flash")));
                outline(&p, ctx.screen_rect(), 6.0, pal().ink);
            }
        }
        // one big panel open at a time (timer, metronome, export, tuner): the one opened last stays
        let mut open = [self.timer_open, self.metro_open, self.export_open, self.tuner_open];
        if open.iter().filter(|o| **o).count() > 1 {
            for (o, was) in open.iter_mut().zip(self.tm.was_open) {
                *o &= !was;
            }
            // (opened together: the first)
            if let Some(k) = open.iter().position(|o| *o) {
                open.iter_mut().skip(k + 1).for_each(|o| *o = false);
            }
            [self.timer_open, self.metro_open, self.export_open, self.tuner_open] = open;
        }
        self.tm.was_open = open;
        // the pills drawn this frame or the last (the practice window's title strip)
        let fr = ctx.cumulative_pass_nr();
        let fresh = |p: Option<(u64, Rect)>| p.filter(|(f, _)| *f + 1 >= fr).map(|x| x.1);
        let tpill = fresh(self.tm.timer_pill);
        let mpill = fresh(self.tm.metro_pill);
        let epill = fresh(self.tm.export_pill);
        let npill = fresh(self.tn.pill);
        let screen = ctx.screen_rect();
        // no pill on show (the practice window shut): a running timer keeps a pill in the corner
        let corner = if tpill.is_none() && (self.pomo != 0 || self.timer_open) {
            let size = Vec2::new(200.0, 26.0);
            let at = Pos2::new(screen.max.x - 10.0 - size.x, screen.max.y - 10.0 - size.y);
            egui::Area::new(egui::Id::new("timer_corner")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                self.draw_timer_pill(ui, r, acts);
            });
            Some(Rect::from_min_size(at, size))
        } else {
            None
        };
        let place = |area: egui::Area, pill: Option<Rect>| match (pill, corner) {
            (Some(p), _) => area.pivot(egui::Align2::RIGHT_TOP).fixed_pos(Pos2::new(p.max.x, p.max.y + 6.0)),
            (None, Some(c)) => area.pivot(egui::Align2::RIGHT_BOTTOM).fixed_pos(Pos2::new(c.max.x, c.min.y - 6.0)),
            _ => area.anchor(egui::Align2::RIGHT_BOTTOM, [-10.0, -10.0]),
        };
        let mut panel: Option<Rect> = None;
        if self.timer_open {
            let area = place(egui::Area::new(egui::Id::new("timer")).order(egui::Order::Foreground).constrain(true), tpill);
            panel = Some(area.show(ctx, |ui| self.timer_box(ui, acts, blink)).response.rect);
        } else if self.metro_open {
            let area = place(egui::Area::new(egui::Id::new("metro")).order(egui::Order::Foreground).constrain(true), mpill);
            panel = Some(area.show(ctx, |ui| self.metro_box(ui, acts)).response.rect);
        } else if self.tuner_open {
            let area = place(egui::Area::new(egui::Id::new("tuner")).order(egui::Order::Foreground).constrain(true), npill);
            panel = Some(area.show(ctx, |ui| self.tuner_box(ui, acts)).response.rect);
        } else if let Some(ep) = epill.filter(|_| self.export_open) {
            // (export only under its pill: it saves from the practice window)
            let area = place(egui::Area::new(egui::Id::new("export")).order(egui::Order::Foreground).constrain(true), Some(ep));
            panel = Some(area.show(ctx, |ui| self.export_box(ui, acts)).response.rect);
        }
        // Esc shuts the open panel (a click elsewhere leaves it open: you play along with it; its X and its pill close it)
        if panel.is_some() {
            let _ = (tpill, mpill, corner);
            let esc = self.ed.id == 0 && !self.panel_open() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if esc {
                acts.push(if self.timer_open {
                    Action::TimerPanel
                } else if self.metro_open {
                    Action::MetroPanel
                } else if self.tuner_open {
                    Action::TunerPanel
                } else {
                    Action::ExportPanel
                });
            }
        }
    }

    /// `-  [typed number]  +` for a whole number kept here; returns the new value.
    #[allow(clippy::too_many_arguments)]
    fn step_u32(
        &mut self,
        ui: &mut egui::Ui,
        id: u32,
        v: u32,
        lo: u32,
        hi: u32,
        w: f32,
        shown: String,
        tip: &str,
    ) -> Option<u32> {
        let mut out = None;
        if retro_btn_w(ui, "-", 28.0, false).tip(tip).clicked() {
            out = Some(v.saturating_sub(1).max(lo));
        }
        let typed = ui.scope(|ui| self.entry(ui, id, w, &shown));
        typed.response.tip(tip);
        if let Some(t) = typed.inner {
            let t = t.trim();
            if let Ok(n) = t.parse::<u32>() {
                out = Some(n.within(lo, hi));
            } else if t.eq_ignore_ascii_case("off") {
                out = Some(lo);
            }
        }
        if retro_btn_w(ui, "+", 28.0, false).tip(tip).clicked() {
            out = Some((v + 1).min(hi));
        }
        ui.add_space(6.0);
        out
    }

}

/// The focus timer's extra settings (kept in settings.json) and what it keeps track of between frames.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct TimerMore {
    /// the next focus block starts by itself when a rest ends
    pub auto_next: bool,
    /// the music pauses when a block ends and plays on when the next one starts
    pub rest_pause: bool,
    /// a finished block counts as practice in the diary
    pub log_diary: bool,
    /// a long rest after every this many blocks (0 = never), of this many minutes
    pub long_every: u32,
    pub long_mins: u32,
    #[serde(skip)]
    pub last: u8,
    /// the length of this block or rest, in seconds (with +5 MIN and skips)
    #[serde(skip)]
    pub total: u64,
    /// the diary's seconds for today when the block began
    #[serde(skip)]
    pub base: u32,
    #[serde(skip)]
    pub was_playing: bool,
    #[serde(skip)]
    pub paused_by_us: bool,
    #[serde(skip)]
    pub show_set: bool,
    #[serde(skip)]
    pub was_open: [bool; 4],
    /// where the pills were drawn, and in which frame
    #[serde(skip)]
    pub timer_pill: Option<(u64, Rect)>,
    #[serde(skip)]
    pub metro_pill: Option<(u64, Rect)>,
    /// (the export pill, likewise)
    #[serde(skip)]
    pub export_pill: Option<(u64, Rect)>,
}

impl Default for TimerMore {
    fn default() -> Self {
        TimerMore {
            auto_next: false,
            rest_pause: true,
            log_diary: true,
            long_every: 0,
            long_mins: 15,
            last: 0,
            total: 0,
            base: 0,
            was_playing: false,
            paused_by_us: false,
            show_set: false,
            was_open: [false; 4],
            timer_pill: None,
            metro_pill: None,
            export_pill: None,
        }
    }
}

/// A time as minutes and seconds, "1:29".
fn short_t(s: f32) -> String {
    let s = s.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// A floating panel and what's in it (Studio: a screen with `name` on its frame, `float_frame`).
fn float_panel<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let chrome = crate::winamp_ui::chrome_on();
    let other = egui::Frame::none()
        .fill(pal().app_bg)
        .stroke(egui::Stroke::new(if chrome { 1.0_f32 } else { 2.0 }, pal().edge))
        .rounding(if chrome { 6.0 } else { 0.0 })
        .inner_margin(14.0);
    crate::widgets::float_frame(ui, name, other, add)
}

/// A panel's name, top left (Studio: none, it's on the panel's frame).
fn panel_title(p: &egui::Painter, r: Rect, text: &str) {
    if crate::studio::on() {
        return;
    }
    if crate::winamp_ui::chrome_on() {
        crate::spaced_caps(p, Pos2::new(r.min.x + 2.0, r.center().y - 6.0), text, 1.4, pal().ink);
    } else {
        ptext(p, Pos2::new(r.min.x + 2.0, r.center().y), Align::Min, text, 2.0, pal().ink);
    }
}

/// The face of a pill: flat with small corners with a skin worn, a raised button without.
fn pill_face(p: &egui::Painter, r: Rect, open: bool, hot: bool) {
    if crate::winamp_ui::chrome_on() {
        // (the calm look: no box; a soft shade under the pointer, deeper while its panel is open)
        crate::quiet_h(p, r, open, hot);
    } else {
        crate::raised_h(p, r, open, hot);
    }
}

/// The words of a pill, and a small dot before what follows them.
fn pill_words(p: &egui::Painter, r: Rect, main: &str, tail: &str, col: Color32) {
    let px = if r.height() >= 20.0 { 2.0 } else { 1.5 };
    let x = r.min.x + 4.0;
    let room = r.max.x - x - 10.0;
    let mw = text_w(main, px);
    crate::winamp_ui::as_title(|| crate::ui_text(p, Pos2::new(x, r.center().y), Align::Min, main, px, room, col));
    if !tail.is_empty() && mw + 14.0 + text_w(tail, px) <= room {
        let dx = x + mw + 7.0;
        p.circle_filled(Pos2::new(dx, r.center().y), 1.6, pal().ink2);
        crate::winamp_ui::as_title(|| {
            crate::ui_text(p, Pos2::new(dx + 7.0, r.center().y), Align::Min, tail, px, r.max.x - dx - 14.0, pal().ink2)
        });
    }
}

/// A square button with a line icon (`crate::vicon::named`); its name on hover. `lit` shows it on.
pub(crate) fn ibutton(ui: &mut egui::Ui, icon: &str, tip: &str, lit: bool) -> egui::Response {
    let s = bh();
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(s), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = resp.hovered();
    let p = ui.painter();
    let col = if crate::winamp_ui::chrome_on() {
        if lit {
            p.circle_filled(r.center(), s / 2.0, pal().display);
        } else if hot {
            p.circle_filled(r.center(), s / 2.0, Color32::from_white_alpha(14));
        }
        if lit {
            pal().bar_txt
        } else if hot {
            pal().ink
        } else {
            pal().ink2
        }
    } else {
        crate::raised_h(p, r, lit || resp.is_pointer_button_down_on(), hot);
        pal().ink
    };
    crate::vicon::named(p, r.shrink(s * 0.27), icon, col);
    resp.tip(tip)
}

/// A button with a line icon and a word: filled in when `on` (a skin worn), pressed in without.
fn icon_pill(ui: &mut egui::Ui, icon: &str, text: &str, w: f32, on: bool) -> egui::Response {
    let h = bh();
    let w = (w * crate::font::ui_scale()).max(text_w(text, 2.0) + h + 22.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let p = ui.painter();
    let fg = if crate::winamp_ui::chrome_on() {
        // (the calm look: no box; softly filled while on)
        crate::quiet_h(p, r, on || resp.is_pointer_button_down_on(), resp.hovered());
        if on || resp.hovered() {
            pal().ink
        } else {
            pal().ink2
        }
    } else {
        crate::raised_h(p, r, on || resp.is_pointer_button_down_on(), resp.hovered());
        pal().ink
    };
    let ic = Rect::from_center_size(Pos2::new(r.min.x + 12.0 + h * 0.2, r.center().y), Vec2::splat(h * 0.42));
    crate::vicon::named(p, ic, icon, fg);
    let tx = ic.max.x + 8.0;
    crate::winamp_ui::as_title(|| crate::ui_text(p, Pos2::new(tx, r.center().y), Align::Min, text, 2.0, r.max.x - tx - 8.0, fg));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A box with a small heading, `w` wide.
fn group_box(ui: &mut egui::Ui, title: &str, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    let chrome = crate::winamp_ui::chrome_on();
    egui::Frame::none()
        .stroke(egui::Stroke::new(1.0_f32, pal().groove))
        .rounding(if chrome { 6.0 } else { 0.0 })
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(w - 22.0);
            let (hr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
            if chrome {
                crate::spaced_caps(ui.painter(), Pos2::new(hr.min.x + 2.0, hr.min.y + 2.0), title, 1.2, pal().ink2);
            } else {
                ptext(ui.painter(), Pos2::new(hr.min.x + 2.0, hr.center().y), Align::Min, title, 2.0, pal().ink);
            }
            add(ui);
        });
}

/// A small panel that `anchor` opens and shuts, kept inside the window (`ui`'s clip rect): above the anchor when
/// `up`, else below. `add` returns true to shut it (a choice made). A click outside or Esc shuts it too.
fn popup(ui: &mut egui::Ui, id: &str, anchor: &egui::Response, w: f32, up: bool, add: impl FnOnce(&mut egui::Ui) -> bool) {
    let key = egui::Id::new(("tools_pop", id));
    let ctx = ui.ctx().clone();
    let mut open = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    if anchor.clicked() {
        open = !open;
    }
    if !open {
        ctx.data_mut(|d| d.insert_temp(key, false));
        return;
    }
    let clip = ui.clip_rect();
    let hkey = key.with("h");
    let h = ctx.data(|d| d.get_temp::<f32>(hkey)).unwrap_or(120.0);
    let x = (anchor.rect.max.x - w).min(clip.max.x - w - 4.0).max(clip.min.x + 4.0);
    let y = if up { anchor.rect.min.y - 6.0 - h } else { anchor.rect.max.y + 6.0 };
    let y = y.min(clip.max.y - h - 4.0).max(clip.min.y + 4.0);
    let chrome = crate::winamp_ui::chrome_on();
    let mut shut = false;
    let area = egui::Area::new(key.with("area")).order(egui::Order::Foreground).fixed_pos(Pos2::new(x, y)).constrain(false).show(
        &ctx,
        |ui| {
            ui.set_clip_rect(clip);
            egui::Frame::none()
                .fill(pal().panel_lt)
                .stroke(egui::Stroke::new(if chrome { 1.0_f32 } else { 2.0 }, pal().edge))
                .rounding(if chrome { 6.0 } else { 0.0 })
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(w - 24.0);
                    shut = add(ui);
                });
        },
    );
    let pr = area.response.rect;
    ctx.data_mut(|d| d.insert_temp(hkey, pr.height()));
    let out = ctx.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !pr.contains(q) && !anchor.rect.contains(q))
    });
    if shut || out || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    ctx.data_mut(|d| d.insert_temp(key, open));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_names_and_steps() {
        assert_eq!(speed_label(100), "1X");
        assert_eq!(speed_label(125), "1.25X");
        assert_eq!(speed_label(50), "0.5X");
        assert_eq!(speed_label(250), "2.5X");
        assert_eq!(speed_label(87), "0.87X");
        // clicking walks up the presets and wraps to the slowest
        assert_eq!(next_speed(100), 125);
        assert_eq!(next_speed(87), 100, "a typed speed goes to the next preset up");
        assert_eq!(next_speed(250), 50);
        assert!(SPEEDS.windows(2).all(|w| w[0] < w[1]) && SPEEDS.contains(&100));
    }
}

