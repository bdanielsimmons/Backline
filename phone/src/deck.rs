//! NOW PLAYING, two ways: a slim strip over the other screens (the cover, the song, the time, play / pause and next;
//! a tap on it opens the whole view), and the whole view, a tab of its own (the cover big, the song, how it's playing,
//! the time in LCD digits, how far in, the bars, big keys: previous, back 5 seconds, play / pause, on 5 seconds, next;
//! SHUF, REP and the metronome; the volume). Drawn with the desktop's Studio kit.

use crate::studio::marquee;
use crate::studio::*;
use crate::*;

impl App {
    /// The play / pause key: a song paused or stopped plays (none yet: the first of your songs), one playing pauses.
    pub(crate) fn toggle_play(&mut self) {
        if self.cur.is_none() {
            if let Some(s) = self.songs.first().cloned() {
                self.load(s, true);
            }
            return;
        }
        if self.stopped || self.paused {
            self.want_play = true;
        }
        self.play_pause();
    }

    /// Whether a song is playing now (not paused, stopped or missing).
    fn is_playing(&self) -> bool {
        self.cur.is_some() && !self.stopped && !self.paused
    }

    /// The labels under the song: where it comes from, and the practice settings that are on (lit).
    fn deck_labels(&self) -> Vec<(String, bool)> {
        let Some(cur) = self.cur.as_ref() else {
            return Vec::new();
        };
        let cur = Some(cur);
        let file = cur.is_some_and(|c| crate::device::is_file(&c.vid));
        let mut v = vec![((if file { "PHONE" } else { "YOUTUBE" }).to_string(), false)];
        if cur.is_some_and(|c| !file && saved(&c.vid)) {
            v.push(("SAVED".to_string(), false));
        }
        if self.loading {
            v.push(("LOADING".to_string(), true));
        }
        v.push((format!("SPEED {}%", self.speed), self.speed != 100));
        if self.cents != 0 {
            v.push((format!("PITCH {:+.1}", self.cents as f32 / 100.0), true));
        }
        v.push(("LOOP".to_string(), self.loop_on && self.loop_a.is_some() && self.loop_b.is_some()));
        v
    }

    /// The song as one line: who and the song, YouTube's clutter off, as the desktop's deck shows it.
    fn song_line(&self) -> (String, String) {
        match &self.cur {
            Some(c) => {
                let (who, name) = parts(c);
                (name.to_uppercase(), who.to_uppercase())
            }
            None => ("PICK A SONG".to_string(), String::new()),
        }
    }

    /// The slim strip over the other screens: the cover, the song and the time, play / pause and next at its end. A
    /// tap anywhere else on it opens NOW PLAYING.
    pub(crate) fn mini_player(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let id = ui.id().with("mini");
        let ks = r.height();
        let next_r = Rect::from_min_size(Pos2::new(r.max.x - ks, r.min.y), Vec2::splat(ks));
        let play_r = Rect::from_min_size(Pos2::new(next_r.min.x - 6.0 - ks * 1.2, r.min.y), Vec2::new(ks * 1.2, ks));
        let body = Rect::from_min_max(r.min, Pos2::new(play_r.min.x - 6.0, r.max.y));
        let open = ui.interact(body, id.with("open"), Sense::click());
        // ---- the cover, the song, the time and how far in
        let cover = Rect::from_min_size(r.min, Vec2::splat(ks));
        match self.cur.clone().and_then(|c| self.thumb(&c)) {
            Some(t) => {
                p.image(t, cover, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.rect_filled(cover, 0.0, ghost());
                crate::vicon::named(&p, cover.shrink(ks * 0.25), "note", dim());
            }
        }
        p.rect_stroke(cover, 0.0, Stroke::new(1.0_f32, ink()));
        let tx = cover.max.x + 10.0;
        let (name, who) = self.song_line();
        let line = if who.is_empty() { name } else { format!("{} - {}", who, name) };
        let mq = Rect::from_min_max(Pos2::new(tx, r.min.y + 2.0), Pos2::new(body.max.x, r.min.y + 2.0 + 18.0));
        if self.cur.is_some() {
            marquee(ui, mq, &line, 15.0, ink());
        } else {
            dot(&p, Pos2::new(mq.min.x, mq.center().y), egui::Align2::LEFT_CENTER, "PICK A SONG BELOW", 15.0, dim());
        }
        let pos = if self.cur.is_some() && !self.stopped { self.pos() } else { 0.0 };
        if self.cur.is_some() {
            let t = if self.loading { "LOADING...".to_string() } else { format!("{} / {}", fmt_time(pos), fmt_time(self.dur)) };
            px(&p, Pos2::new(tx, r.min.y + 30.0), egui::Align2::LEFT_CENTER, &t, 10.0, ink());
            let bar = Rect::from_min_max(Pos2::new(tx, r.max.y - 9.0), Pos2::new(body.max.x, r.max.y - 1.0));
            blocks(&p, bar, if self.dur > 0.0 { pos / self.dur } else { 0.0 });
        }
        if open.clicked() {
            self.show(4);
        }
        // ---- play / pause, next
        let playing = self.is_playing();
        let h = ui.interact(play_r, id.with("play"), Sense::click());
        key(&p, play_r, playing, h.is_pointer_button_down_on(), false);
        crate::vicon::named(&p, Rect::from_center_size(play_r.center(), Vec2::splat(20.0)), if playing { "pause" } else { "play" }, key_fg(playing));
        if h.clicked() {
            self.toggle_play();
        }
        let h = ui.interact(next_r, id.with("next"), Sense::click());
        key(&p, next_r, false, h.is_pointer_button_down_on(), false);
        crate::vicon::named(&p, Rect::from_center_size(next_r.center(), Vec2::splat(18.0)), "skip", key_fg(false));
        if h.clicked() {
            self.step_song(1);
        }
    }

    /// NOW PLAYING, the whole view: everything big, top to bottom.
    pub(crate) fn now_playing(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let id = ui.id().with("np");
        let w = r.width();
        // (the cover takes what the rest leaves)
        let cs = (r.height() - 395.0).clamp(96.0, w * 0.86).floor();
        // (a tall phone: what's left over goes above and below, a little more below)
        let mut y = r.min.y + ((r.height() - 395.0 - cs) * 0.4).max(0.0).floor();
        // ---- the cover
        let cover = Rect::from_min_size(Pos2::new(r.center().x - cs / 2.0, y), Vec2::splat(cs));
        match self.cur.clone().and_then(|c| self.thumb(&c)) {
            Some(t) => {
                p.image(t, cover, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.rect_filled(cover, 0.0, ghost());
                crate::vicon::named(&p, cover.shrink(cs * 0.3), "note", dim());
            }
        }
        p.rect_stroke(cover, 0.0, Stroke::new(1.0_f32, ink()));
        // (no song yet: the cover is the way to find one)
        if self.cur.is_none() && ui.interact(cover, id.with("find"), Sense::click()).clicked() {
            self.show(0);
        }
        y = cover.max.y + 14.0;
        // ---- the song, who, how it's playing
        let (name, who) = self.song_line();
        let mq = Rect::from_min_max(Pos2::new(r.min.x, y), Pos2::new(r.max.x, y + 24.0));
        if self.cur.is_some() && dot_w(ui.ctx(), &name, 20.0) > w {
            marquee(ui, mq, &name, 20.0, ink());
        } else {
            dot(&p, mq.center(), egui::Align2::CENTER_CENTER, &name, 20.0, if self.cur.is_some() { ink() } else { dim() });
        }
        y = mq.max.y + 4.0;
        if !who.is_empty() {
            dot(&p, Pos2::new(r.center().x, y + 9.0), egui::Align2::CENTER_CENTER, &fit_dot(ui.ctx(), &who, 14.0, w), 14.0, ink());
        } else if self.cur.is_none() {
            px(&p, Pos2::new(r.center().x, y + 9.0), egui::Align2::CENTER_CENTER, "ON THE SONGS TAB OR IN MY TRACKS", 10.0, dim());
        }
        y += 26.0;
        let labels = self.deck_labels();
        let lw = |t: &str| p.ctx().fonts(|f| f.layout_no_wrap(t.to_string(), egui::FontId::new(8.5 * sc(), egui::FontFamily::Name("studio_px".into())), Color32::WHITE).size().x) + 8.0;
        let total: f32 = labels.iter().map(|(t, _)| lw(t) + 5.0).sum::<f32>() - 5.0;
        let mut x = r.center().x - total.min(w) / 2.0;
        for (t, lit) in &labels {
            let tw = lw(t);
            if x + tw > r.max.x {
                break;
            }
            let lr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(tw, 15.0 * sc()));
            if *lit {
                p.rect_filled(lr, 0.0, ink());
            }
            p.rect_stroke(lr, 0.0, Stroke::new(1.0_f32, if *lit { ink() } else { dim() }));
            px(&p, lr.center() + Vec2::new(0.0, 0.5), egui::Align2::CENTER_CENTER, t, 8.5, if *lit { scr() } else { dim() });
            x = lr.max.x + 5.0;
        }
        y += 15.0 * sc() + 14.0;
        // ---- the time, centred (measured first, then drawn)
        let pos = if self.cur.is_some() && !self.stopped { self.pos() } else { 0.0 };
        let shown = format!(" {}", fmt_time(pos));
        let th = 40.0;
        let tw = time_digits(&p.with_clip_rect(Rect::NOTHING), Pos2::ZERO, th, &shown, self.dur);
        time_digits(&p, Pos2::new(r.center().x - tw / 2.0, y + th / 2.0), th, &shown, self.dur);
        y += th + 12.0;
        // ---- how far in: drag or tap along it
        let seek = Rect::from_min_max(Pos2::new(r.min.x, y), Pos2::new(r.max.x, y + 16.0));
        let dur = self.dur;
        let h = ui.interact(seek.expand2(Vec2::new(0.0, 12.0)), id.with("seek"), Sense::click_and_drag());
        if (h.dragged() || h.drag_started()) && dur > 0.0 {
            if let Some(pp) = h.interact_pointer_pos() {
                self.seek_drag = Some(((pp.x - seek.min.x) / seek.width()).clamp(0.0, 1.0) * dur);
            }
        }
        if h.drag_stopped() || h.clicked() {
            let t = h.interact_pointer_pos().map(|pp| ((pp.x - seek.min.x) / seek.width()).clamp(0.0, 1.0) * dur).or(self.seek_drag);
            self.seek_drag = None;
            if let (Some(t), true) = (t, dur > 0.0) {
                self.seek(t);
            }
        }
        let shown_pos = self.seek_drag.unwrap_or(pos);
        blocks(&p, seek, if dur > 0.0 { shown_pos / dur } else { 0.0 });
        y = seek.max.y + 14.0;
        // ---- the bars
        let vr = Rect::from_min_max(Pos2::new(r.min.x, y), Pos2::new(r.max.x, y + 40.0));
        bars(&p, vr, &self.bands, &self.peaks, 2.0, 3.0);
        y = vr.max.y + 14.0;
        // ---- the big keys: previous, back 5 seconds, play / pause (widest), on 5 seconds, next
        let kh = 58.0;
        let gap = 6.0;
        let unit = (w - gap * 4.0) / 6.4;
        let widths = [unit, unit, unit * 2.4, unit, unit];
        let playing = self.is_playing();
        let mut kx = r.min.x;
        for (n, kw) in widths.into_iter().enumerate() {
            let kr = Rect::from_min_size(Pos2::new(kx, y), Vec2::new(kw, kh));
            kx = kr.max.x + gap;
            let lit = n == 2 && playing;
            let h = ui.interact(kr, id.with(("key", n)), Sense::click());
            key(&p, kr, lit, h.is_pointer_button_down_on(), false);
            let fg = key_fg(lit);
            match n {
                0 => crate::vicon::named(&p, Rect::from_center_size(kr.center(), Vec2::splat(20.0)), "prev", fg),
                1 | 3 => {
                    let t = if n == 1 { "-5" } else { "+5" };
                    winamp_ui::as_title(|| ptext_fit(&p, kr.center() - Vec2::new(0.0, 7.0), Align::Center, t, 2.2, kr.width() - 6.0, fg));
                    px(&p, Pos2::new(kr.center().x, kr.max.y - 12.0), egui::Align2::CENTER_CENTER, "SEC", 9.0, fg);
                }
                2 => crate::vicon::named(&p, Rect::from_center_size(kr.center(), Vec2::splat(28.0)), if playing { "pause" } else { "play" }, fg),
                _ => crate::vicon::named(&p, Rect::from_center_size(kr.center(), Vec2::splat(20.0)), "skip", fg),
            }
            if h.clicked() {
                match n {
                    0 => self.step_song(-1),
                    1 => self.seek((self.pos() - 5.0).max(0.0)),
                    2 => self.toggle_play(),
                    3 => self.seek((self.pos() + 5.0).min((self.dur - 0.5).max(0.0))),
                    _ => self.step_song(1),
                }
            }
        }
        y += kh + 12.0;
        // ---- SHUF and REP with their lights, then the metronome: start / stop, and its key (the tempo and meter,
        // its light on the beat; it opens the metronome in Practice)
        let tg = 42.0;
        let font = egui::FontId::new(11.0 * sc(), egui::FontFamily::Name("studio_mono".into()));
        let rep = ["REP", "REP ALL", "REP 1"][self.repeat.min(2) as usize];
        let mt_label = format!("METRO {} {}/{}", self.mt_bpm, self.mt.beats, self.mt.unit);
        let tw = |t: &str| p.ctx().fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x);
        let sw = (tw("SHUF") + 28.0).max(unit * 1.2);
        let rw = (tw("REP ALL") + 28.0).max(unit * 1.2);
        let gw = tg * 1.2;
        let mw = r.max.x - (r.min.x + sw + rw + gw + gap * 3.0);
        let rects = [
            Rect::from_min_size(Pos2::new(r.min.x, y), Vec2::new(sw, tg)),
            Rect::from_min_size(Pos2::new(r.min.x + sw + gap, y), Vec2::new(rw, tg)),
            Rect::from_min_size(Pos2::new(r.min.x + sw + rw + gap * 2.0, y), Vec2::new(gw, tg)),
            Rect::from_min_size(Pos2::new(r.max.x - mw, y), Vec2::new(mw, tg)),
        ];
        let open = self.view == 1 && self.mt_open;
        let (_, frac, muted) = self.metro_pos();
        for (n, kr) in rects.into_iter().enumerate() {
            let h = ui.interact(kr, id.with(("tg", n)), Sense::click());
            let lit = (n == 2 && self.mt.on) || (n == 3 && open);
            key(&p, kr, lit, h.is_pointer_button_down_on(), false);
            match n {
                0 | 1 => {
                    let (name, on) = if n == 0 { ("SHUF", self.shuffle) } else { (rep, self.repeat > 0) };
                    light(&p, Pos2::new(kr.min.x + 10.0, kr.center().y), on, ink());
                    p.text(Pos2::new(kr.min.x + 19.0, kr.center().y), egui::Align2::LEFT_CENTER, name, font.clone(), ink());
                }
                2 => {
                    // (the metronome's own picture, lit while it ticks: not to be taken for the song's play key)
                    let (iw, ih) = (IC_METRO[0].len() as f32 * 2.0, IC_METRO.len() as f32 * 2.0);
                    pixmap(&p, Pos2::new((kr.center().x - iw / 2.0).round(), (kr.center().y - ih / 2.0).round()), 2.0, &IC_METRO, key_fg(lit));
                }
                _ => {
                    light(&p, Pos2::new(kr.min.x + 10.0, kr.center().y), self.mt.on && !muted && frac < 0.3, key_fg(lit));
                    let t = if tw(&mt_label) + 26.0 > kr.width() { format!("{} {}/{}", self.mt_bpm, self.mt.beats, self.mt.unit) } else { mt_label.clone() };
                    p.text(Pos2::new(kr.min.x + 19.0, kr.center().y), egui::Align2::LEFT_CENTER, &t, font.clone(), key_fg(lit));
                }
            }
            if h.clicked() {
                match n {
                    0 => self.toggle_shuffle(),
                    1 => self.cycle_repeat(),
                    2 => self.metro_toggle(),
                    _ => {
                        self.mt_open = true;
                        self.tn_open = false;
                        self.show(1);
                    }
                }
            }
        }
        y += tg + 14.0;
        // ---- the volume
        if y + 14.0 <= r.max.y + 4.0 {
            px(&p, Pos2::new(r.min.x, y + 7.0), egui::Align2::LEFT_CENTER, "VOL", 10.0, dim());
            let vol = Rect::from_min_max(Pos2::new(r.min.x + 34.0, y + 1.0), Pos2::new(r.max.x, y + 13.0));
            let vh = ui.interact(vol.expand2(Vec2::new(0.0, 12.0)), id.with("vol"), Sense::click_and_drag());
            if vh.clicked() || vh.dragged() {
                if let Some(pp) = vh.interact_pointer_pos() {
                    self.set_volume(((pp.x - vol.min.x) / vol.width()).clamp(0.0, 1.0));
                }
            }
            if vh.drag_stopped() || vh.clicked() {
                self.save_settings();
            }
            blocks(&p, vol, self.volume);
        }
    }
}

/// Words in dot type cut with "..." to fit `w`.
fn fit_dot(ctx: &egui::Context, text: &str, size: f32, w: f32) -> String {
    if dot_w(ctx, text, size) <= w {
        return text.to_string();
    }
    let mut s: Vec<char> = text.chars().collect();
    while !s.is_empty() && dot_w(ctx, &format!("{}...", s.iter().collect::<String>()), size) > w {
        s.pop();
    }
    format!("{}...", s.iter().collect::<String>())
}
