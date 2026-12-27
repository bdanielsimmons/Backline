//! Studio's deck and Now Playing on the desktop (the kit they draw with, shared with the phone app, is `ui/studio.rs`).

use super::*;
use crate::studio::*;
use crate::studio::marquee;

/// As a style goes on: Studio's typewriter face first for the reading while it's worn, the others' fonts otherwise
/// (the fonts set again only when that changes).
pub(crate) fn fonts_for_style(ctx: &egui::Context) {
    let mut fonts = crate::app_look::fonts_now();
    let first = fonts.families.get(&egui::FontFamily::Proportional).and_then(|f| f.first().cloned()).unwrap_or_default();
    if (first == "studio_mono") == on() && fonts.font_data.contains_key("studio_mono") {
        return;
    }
    add_fonts(&mut fonts);
    crate::set_fonts(ctx, fonts);
}

/// The song as the deck scrolls it: who, what, how long, and the key and tempo once they're known.
fn song_line(tr: &Track) -> String {
    let info = crate::meta::get(tr.id).unwrap_or_default();
    let album = if tr.album.is_empty() { String::new() } else { format!(" · {}", tr.album.to_uppercase()) };
    let mut s = format!("{} - {}{} ({})", tr.artists_text().to_uppercase(), tr.title.to_uppercase(), album, fmt_time(tr.duration));
    if info.key.is_some() {
        s += &format!("  * KEY {}", crate::meta::key_text(&info));
    }
    if let Some(b) = info.bpm {
        s += &format!("  * {} BPM", b);
    }
    s
}

impl App {
    /// Studio's deck: the cover, the time in LCD digits (a click: the time left), the song scrolling by in dot type
    /// with its key and tempo, the stream's details as little lit labels, the visualizer, how far in, the transport
    /// and Open, the volume; Shuffle, Repeat, EQ and PL with their lights, the balance.
    pub(crate) fn studio_deck(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        let p = ui.painter().clone();
        let id = ui.id().with("studio_deck");
        let tr = self.cur_track();
        let (bands, peaks, _) = self.viz_data(0);
        let s = sc();
        // ---- the cover, the time, the song, the stream
        let cs = (r.height() * 0.32).clamp(56.0 * s, 92.0 * s);
        let cover = Rect::from_min_size(r.min, Vec2::splat(cs));
        self.studio_cover(ui, cover, "studio_deck", 320);
        let ch = ui.interact(cover, id.with("cover"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(self.bound_tip("Now Playing", &[crate::prefs::Cmd::Art]));
        if ch.clicked() {
            acts.push(Action::ToggleArt);
        }
        self.cur_song_menu(&ch, acts);
        let tx = cover.max.x + 10.0;
        let th = (cs * 0.42).clamp(24.0, 38.0);
        let time = self.deck_time();
        let shown = if time.starts_with('-') { time.clone() } else { format!(" {}", time) };
        let dur_now = tr.as_ref().map_or(0.0, |t| t.duration);
        let tw = time_digits(&p, Pos2::new(tx, r.min.y + th / 2.0 + 2.0), th, &shown, dur_now);
        let time_r = Rect::from_min_size(Pos2::new(tx, r.min.y), Vec2::new(tw + 6.0, th + 4.0));
        if ui.interact(time_r, id.with("time"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("Elapsed / remaining").clicked() {
            self.time_left = !self.time_left;
            self.dirty = true;
        }
        let mq = Rect::from_min_max(Pos2::new(tx, time_r.max.y + 2.0), Pos2::new(r.max.x, time_r.max.y + 20.0 * s));
        if let Some(tr) = &tr {
            // (while the seek bar is pointed at: where it would go, as Winamp says it)
            marquee(ui, mq, &crate::widgets::seek_said(ui.ctx()).unwrap_or_else(|| song_line(tr)), 15.0, ink());
        }
        // the stream's details, each a little label; Stereo (or Mono) lit
        let info = self.deck_info();
        let mut x = tx;
        let ly = mq.max.y + 10.0 * s;
        for part in info.split(" · ").filter(|t| !t.is_empty()) {
            let t = part.to_uppercase();
            let lit = t == "STEREO" || t == "MONO";
            let w = p.ctx().fonts(|f| f.layout_no_wrap(t.clone(), egui::FontId::new(8.5 * s, egui::FontFamily::Name("studio_px".into())), Color32::WHITE).size().x) + 8.0;
            if x + w > r.max.x {
                break;
            }
            let lr = Rect::from_min_size(Pos2::new(x, ly - 7.0 * s), Vec2::new(w, 14.0 * s));
            if lit {
                p.rect_filled(lr, 0.0, ink());
            }
            p.rect_stroke(lr, 0.0, Stroke::new(1.0_f32, if lit { ink() } else { dim() }));
            px(&p, lr.center() + Vec2::new(0.0, 0.5), egui::Align2::CENTER_CENTER, &t, 8.5, if lit { scr() } else { dim() });
            x = lr.max.x + 5.0;
        }
        // ---- the visualizer, how far in
        let mut y = cover.max.y.max(ly + 8.0 * s) + 8.0;
        if self.mini_viz {
            // (as tall as the room left over: what's under it takes 26 + 46 rows)
            let vh = (r.max.y - y - 8.0 - (26.0 * s + 46.0 * s)).clamp(24.0, 400.0);
            let vr = Rect::from_min_max(Pos2::new(r.min.x, y), Pos2::new(r.max.x, y + vh));
            let b32 = crate::viz::resample(&bands, 32, 1.0);
            bars(&p, vr, &b32, &crate::viz::resample(&peaks, 32, 1.0), 2.0, 3.0);
            if self.cur.is_some() && !self.stopped && !self.paused {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            }
            y = vr.max.y + 8.0;
        }
        let seek = Rect::from_min_max(Pos2::new(r.min.x, y), Pos2::new(r.max.x, y + 11.0));
        let dur = tr.as_ref().map_or(0.0, |t| t.duration);
        let pos = if self.cur.is_some() { self.pos() } else { 0.0 };
        let h = ui.interact(seek.expand2(Vec2::new(0.0, 4.0)), id.with("seek"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if (h.clicked() || h.dragged()) && dur > 0.0 {
            if let Some(pp) = h.interact_pointer_pos() {
                acts.push(Action::Seek(((pp.x - seek.min.x) / seek.width()).clamp(0.0, 1.0) * dur));
            }
        }
        if dur > 0.0 {
            crate::widgets::seek_label(ui, &h, seek, dur, |x| ((x - seek.min.x) / seek.width()).clamp(0.0, 1.0) * dur);
        }
        blocks(&p, seek, if dur > 0.0 { pos / dur } else { 0.0 });
        y = seek.max.y + 9.0;
        // ---- the transport, Open, the volume
        let playing = self.cur.is_some() && !self.stopped && !self.paused;
        let keys = [
            ("prev", Action::Prev, "Previous", false),
            ("play", Action::PlayBtn, "Play", playing),
            ("pause", Action::PauseBtn, "Pause", self.paused),
            ("stop", Action::StopBtn, "Stop", false),
            ("skip", Action::Next, "Next", false),
            ("folder", Action::AddFiles, "Add files to My Files", false),
        ];
        let kh = 24.0 * s;
        let kw = 30.0 * s;
        for (n, (icon, a, tip, lit)) in keys.into_iter().enumerate() {
            let kr = Rect::from_min_size(Pos2::new(r.min.x + n as f32 * (kw + 3.0), y), Vec2::new(kw, kh));
            let h = ui.interact(kr, id.with(("key", n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
            key(&p, kr, lit, h.is_pointer_button_down_on(), h.hovered());
            crate::vicon::named(&p, Rect::from_center_size(kr.center(), Vec2::splat(13.0 * s)), icon, key_fg(lit));
            if h.clicked() {
                acts.push(a);
            }
        }
        let vx = r.min.x + 6.0 * (kw + 3.0) + 8.0;
        px(&p, Pos2::new(vx, y + kh / 2.0), egui::Align2::LEFT_CENTER, "VOL", 8.5, dim());
        let vol = Rect::from_min_max(Pos2::new(vx + 24.0 * s, y + kh / 2.0 - 5.0), Pos2::new(r.max.x, y + kh / 2.0 + 5.0));
        let vh = ui.interact(vol.expand2(Vec2::new(0.0, 5.0)), id.with("vol"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Volume {}%", (self.volume * 100.0).round()));
        if vh.clicked() || vh.dragged() {
            if let Some(pp) = vh.interact_pointer_pos() {
                acts.push(Action::Volume(((pp.x - vol.min.x) / vol.width()).clamp(0.0, 1.0)));
            }
        }
        if vh.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                acts.push(Action::Volume((self.volume + wheel * 0.002).clamp(0.0, 1.0)));
            }
        }
        // (right-click: where the sound goes, as Classic's volume has it)
        vh.context_menu(|ui| self.output_menu(ui, acts));
        if vol.width() > 20.0 {
            blocks(&p, vol, self.volume);
        }
        y += kh + 6.0;
        // ---- Shuffle, Repeat, EQ, PL with their lights; the balance
        let rep_on = !matches!(self.repeat, crate::Repeat::Off);
        let toggles = [("SHUF", self.shuffle, "Shuffle"), ("REP", rep_on, crate::widgets::rep_tip(self.repeat)), ("EQ", self.show_eq, "Equalizer"), ("PL", !self.queue_hidden, if self.queue_hidden { "Show queue" } else { "Hide queue" })];
        let mut x = r.min.x;
        for (n, (name, on, tip)) in toggles.into_iter().enumerate() {
            let w = p.ctx().fonts(|f| f.layout_no_wrap(name.to_string(), egui::FontId::new(10.0 * s, egui::FontFamily::Name("studio_mono".into())), Color32::WHITE).size().x) + 22.0;
            let kr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 22.0 * s));
            x = kr.max.x + 4.0;
            let h = ui.interact(kr, id.with(("tg", n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
            key(&p, kr, false, h.is_pointer_button_down_on(), h.hovered());
            light(&p, Pos2::new(kr.min.x + 8.0, kr.center().y), on, ink());
            p.text(Pos2::new(kr.min.x + 15.0, kr.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::new(10.0 * s, egui::FontFamily::Name("studio_mono".into())), ink());
            // (repeat one: a small 1 in the key's top right corner, as the other looks mark their repeat icon)
            if n == 1 && self.repeat == crate::Repeat::One {
                p.text(Pos2::new(kr.max.x - 3.0, kr.min.y + 2.0), egui::Align2::RIGHT_TOP, "1", egui::FontId::new(7.5 * s, egui::FontFamily::Name("studio_mono".into())), ink());
            }
            if h.clicked() {
                match n {
                    0 => acts.push(Action::Shuffle),
                    1 => acts.push(Action::Repeat),
                    2 => acts.push(Action::ToggleEq),
                    _ => {
                        self.queue_hidden = !self.queue_hidden;
                        self.dirty = true;
                    }
                }
            }
        }
        let bx = x + 8.0;
        px(&p, Pos2::new(bx, y + 11.0 * s), egui::Align2::LEFT_CENTER, "BAL", 8.5, dim());
        let bal = Rect::from_min_max(Pos2::new(bx + 24.0 * s, y + 11.0 * s - 5.0), Pos2::new(r.max.x, y + 11.0 * s + 5.0));
        if bal.width() > 24.0 {
            let bh = ui.interact(bal.expand2(Vec2::new(0.0, 5.0)), id.with("bal"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("Balance · Double-click to center");
            if bh.double_clicked() {
                acts.push(Action::Balance(0));
            } else if bh.clicked() || bh.dragged() {
                if let Some(pp) = bh.interact_pointer_pos() {
                    let b = (((pp.x - bal.min.x) / bal.width()).clamp(0.0, 1.0) * 200.0 - 100.0) as i32;
                    acts.push(Action::Balance(if b.abs() < 8 { 0 } else { b }));
                }
            }
            p.rect_filled(bal.shrink(2.0), 0.0, ghost());
            p.rect_stroke(bal, 0.0, Stroke::new(1.0_f32, ink()));
            let x = bal.min.x + bal.width() * ((self.balance as f32 + 100.0) / 200.0);
            p.rect_filled(Rect::from_center_size(Pos2::new(x, bal.center().y), Vec2::new(3.0, bal.height() + 4.0)), 0.0, ink());
        }
    }

    /// A cover in Studio: in its own colours, or (picked on the Skins page) printed in the screen's ink.
    pub(crate) fn studio_cover(&mut self, ui: &egui::Ui, r: Rect, slot: &'static str, size: u32) {
        let p = ui.painter().clone();
        let tr = self.cur_track();
        let ink_cover = crate::skin::STUDIO_COVER.load(std::sync::atomic::Ordering::Relaxed) == 1;
        let now = ui.input(|i| i.time);
        // (just switched between color and ink: the one switched to fades in over the other)
        let sw = ((now - self.studio_cover_at) / 0.35).clamp(0.0, 1.0) as f32;
        if sw < 1.0 {
            ui.ctx().request_repaint();
        }
        let quad = |id: egui::TextureId, a: f32| {
            let mut m = egui::Mesh::with_texture(id);
            m.add_rect_with_uv(r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_white_alpha((a * 255.0) as u8));
            p.add(m);
        };
        if let Some(t) = tr.as_ref() {
            crate::cover_names(&t.title, &t.artist, &t.album);
        }
        // (a picture that isn't there - a file with none in it - is the drawn cover, in color or in ink, as one with
        // no picture at all)
        let cover = tr.as_ref().map(|t| t.cover.clone()).filter(|c| !c.is_empty());
        let missing = cover.as_ref().is_none_or(|c| {
            let url = crate::cover_url(c, size);
            self.images.get(&url);
            self.images.failed(&url)
        });
        match cover.filter(|_| !missing) {
            Some(c) => {
                let url = crate::cover_url(&c, size);
                // (dotted at the size it's shown: a dot to a screen pixel)
                let dith = if ink_cover || sw < 1.0 {
                    let px = (r.width() * ui.ctx().pixels_per_point()).round().clamp(32.0, 1280.0) as usize;
                    self.studio_dither(ui.ctx(), slot, &c, px)
                } else {
                    None
                };
                if sw >= 1.0 && !ink_cover {
                    crate::paint_held(ui, &mut self.images, slot, &url, r, false);
                } else if sw >= 1.0 {
                    match dith {
                        Some(id) => quad(id, 1.0),
                        None => {
                            p.rect_filled(r, 0.0, ghost());
                        }
                    }
                } else {
                    let color = self.images.held(slot, &url, false, now).0;
                    let (under, over) = if ink_cover { (color, dith) } else { (dith, color) };
                    p.rect_filled(r, 0.0, ghost());
                    if let Some(id) = under {
                        quad(id, 1.0);
                    }
                    if let Some(id) = over {
                        quad(id, sw);
                    }
                }
            }
            // in the screen's ink: its shading in dots, the names in ink ringed with the glass
            None if ink_cover => {
                let names = crate::take_names();
                let px = (r.width() * ui.ctx().pixels_per_point()).round().clamp(32.0, 1280.0) as usize;
                if let Some(id) = self.studio_dither(ui.ctx(), slot, DRAWN, px) {
                    quad(id, 1.0);
                }
                if let Some(n) = names.as_ref() {
                    crate::paint_drawn_words(&p, r, n, ink(), Some(scr()));
                }
            }
            None => crate::paint_drawn(&p, r, crate::take_names().as_ref(), false),
        }
        p.rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.0_f32, ink()));
    }

    /// The cover printed in the screen's ink for one place (`slot`), `px` screen pixels across (`DRAWN`: the drawn
    /// cover's shading): the whole cover dotted
    /// in the ink, a dot to a pixel (made off the frame, again when the size or the screen colour changes; meanwhile
    /// the last one of the same cover shows).
    fn studio_dither(&mut self, ctx: &egui::Context, slot: &'static str, cover: &str, px: usize) -> Option<egui::TextureId> {
        let drawn = cover == DRAWN;
        let url = if drawn { String::new() } else { crate::api::cover_url(cover, if px > 640 { 1280 } else { 640 }) };
        // (the colours it's printed in now - Night's too - so one printed at Night isn't kept once it's over)
        let (glass, inkc) = (scr(), ink());
        let same = format!("{}|{:?}{:?}", cover, glass, inkc);
        let key = format!("{}|{}", same, px);
        // (a new cover dissolving in over the last: a step of it every frame)
        if let Some((old, new, t0)) = self.studio_dith_anim.get(slot).cloned() {
            let t = (((ctx.input(|i| i.time) - t0) / 0.5) as f32).clamp(0.0, 1.0);
            if let Some(h) = self.studio_dith.get_mut(slot) {
                if t >= 1.0 || old.size != new.size {
                    h.2.set((*new).clone(), egui::TextureOptions::NEAREST);
                    self.studio_dith_anim.remove(slot);
                } else {
                    h.2.set(dissolve(&old, &new, t * t * (3.0 - 2.0 * t)), egui::TextureOptions::NEAREST);
                    ctx.request_repaint();
                }
            }
        }
        // (the one this place last had stays up, even another song's, until the new one is made and dissolves in)
        let held = self.studio_dith.get(slot).map(|h| (h.0 == same && h.1 == key, h.2.id()));
        if let Some((true, id)) = held {
            return Some(id);
        }
        let now = ctx.input(|i| i.time);
        let wait = match self.studio_dith_busy.get(slot) {
            Some((k, _)) if *k == key => true,
            // (resized: the one being made finishes first, unless it's taking a while)
            Some((k, t)) => k.starts_with(&format!("{}|", same)) && now - t < 0.5,
            None => false,
        };
        if !wait {
            self.studio_dith_busy.insert(slot, (key.clone(), now));
            let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), ctx.clone());
            let inkc = ink();
            // (a screen whose ink is lighter than its glass - Amber, Blue - prints the picture's light parts in ink, so
            // it isn't a negative)
            let lum = |c: Color32| 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
            // (the drawn cover's dots gather in the same corner on every screen)
            let light = lum(inkc) > lum(scr()) && !drawn;
            std::thread::spawn(move || {
                let img = if drawn { Some(drawn_tone(256)) } else { crate::picture(&api, &url) };
                let Some(img) = img else { return };
                let _ = tx.send(Msg::StudioDither(slot, key, dither(&img, inkc, px, light)));
                ctx.request_repaint();
            });
        }
        held.map(|h| h.1)
    }

    /// Studio's Now Playing: one big screen with tabs on its frame. With none picked: the cover, the song in big dot
    /// type, who plays it and the album, key, tempo, tuning and loops in little boxes, what's next, the spectrum.
    /// Lyrics: the cover, song and time small at the left, the words in dot type, the line being sung inverted. Up
    /// Next, About and Loops as the other styles have them. Visuals: drawn in the ink (bars, a scope, the
    /// terrain). Practising: the waveform big, its keys, the practice tabs under it.
    pub(crate) fn np_studio(&mut self, ui: &mut egui::Ui, area: Rect, dt: f32, acts: &mut Vec<Action>) {
        let p = ui.painter().clone();
        let prac = practice_tools() && self.practice;
        let r = area.shrink2(Vec2::new(4.0, 10.0));
        // (the terrain at Night: the screen dark while it's in sight, its frame, keys and card too)
        let night = |s: &Self| !prac && s.studio_np == 5 && s.studio_vis == 2 && s.studio_terr_land & land::NIGHT != 0;
        crate::studio::NIGHT.store(night(self), std::sync::atomic::Ordering::Relaxed);
        frame(&p, r, if prac { "Practice" } else { "Now Playing" });
        if prac {
            self.studio_practice(ui, r.shrink(14.0), acts);
            return;
        }
        let tabs = [
            ("Lyrics", self.studio_np == 1, "Lyrics"),
            ("Up Next", self.studio_np == 2, "Up next"),
            ("About", self.studio_np == 3, "About this song"),
            ("Loops", self.studio_np == 4, "Loops and bookmarks"),
            ("Visuals", self.studio_np == 5, "Visuals"),
        ];
        if let Some(i) = frame_tabs(ui, r, &tabs, "studio_np_tab") {
            let v = i as u8 + 1;
            if v == 2 && (self.studio_np != 2 || !self.q_cur_seen) {
                // Up Next opened, or clicked again with the song playing out of sight: the list goes to it
                self.studio_np = 2;
                self.q_jump = true;
            } else {
                self.studio_np = if self.studio_np == v { 0 } else { v };
            }
            self.dirty = true;
            // (a tab clicked off the terrain: the page it opens drawn in the day's colours from this frame on)
            crate::studio::NIGHT.store(night(self), std::sync::atomic::Ordering::Relaxed);
        }
        let inner = r.shrink(18.0);
        match self.studio_np {
            1 => self.studio_lyrics(ui, inner, dt, acts),
            2 => self.style_queue(ui, inner, acts),
            3 => self.np_about(ui, &p, inner, ink()),
            4 => self.np_loops(ui, &p, inner, acts, ink()),
            5 => self.studio_visuals(ui, inner),
            _ => self.studio_np_main(ui, inner, acts),
        }
        crate::studio::NIGHT.store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// The main view: the cover, the song big, the rest small.
    fn studio_np_main(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        let p = ui.painter().clone();
        let s = sc();
        let cs = r.height().min(r.width() * 0.44).max(80.0);
        let cover = Rect::from_min_size(Pos2::new(r.min.x, r.center().y - cs / 2.0), Vec2::splat(cs));
        self.studio_cover(ui, cover, "studio_np", 640);
        cover_switch(ui, cover, acts, "np");
        let x0 = cover.max.x + 26.0;
        let right = Rect::from_min_max(Pos2::new(x0, r.min.y), r.max);
        let Some(tr) = self.cur_track() else {
            dot(&p, right.left_center(), egui::Align2::LEFT_CENTER, "NOTHING PLAYING", 30.0, dim());
            return;
        };
        let big = (right.height() / 10.0).clamp(22.0, 44.0) / s;
        let line = Rect::from_min_max(Pos2::new(x0, r.min.y + 4.0), Pos2::new(r.max.x, r.min.y + 4.0 + big * s * 1.3));
        marquee(ui, line, &format!("{} - {}", tr.title.to_uppercase(), tr.artists_text().to_uppercase()), big, ink());
        let mut y = line.max.y + 10.0;
        let who = tr.artist_album();
        let wr = px(&p, Pos2::new(x0, y), egui::Align2::LEFT_CENTER, &who.to_uppercase(), 10.0, dim());
        self.album_link(ui, wr.expand2(Vec2::new(0.0, 2.0)), "studio_np", ink(), acts);
        y += 22.0 * s;
        // what's known of it, each in a little box
        // (key, tempo and loops always have a box, dim dashes while unknown, like an unlit readout; the tuning only
        // when it's been measured)
        let info = crate::meta::get(tr.id).unwrap_or_default();
        let mut boxes: Vec<(String, bool)> = Vec::new();
        boxes.push(match info.key {
            Some(_) => (format!("KEY {}", crate::meta::key_text(&info)), true),
            None => ("KEY --".into(), false),
        });
        boxes.push(match info.bpm {
            Some(b) => (format!("{} BPM", b), true),
            None => ("--- BPM".into(), false),
        });
        if let Some(a) = info.a4 {
            boxes.push((format!("A = {:.0}", a), true));
        }
        let nl = self.store.sections.get(&tr.id).map_or(0, |l| l.len());
        boxes.push((format!("{} LOOP{}", nl, if nl == 1 { "" } else { "S" }), nl > 0));
        let mono = egui::FontId::new(12.0 * s, egui::FontFamily::Name("studio_mono".into()));
        let mut x = x0;
        for (b, known) in &boxes {
            let col = if *known { ink() } else { dim() };
            let w = p.ctx().fonts(|f| f.layout_no_wrap(b.clone(), mono.clone(), Color32::WHITE).size().x) + 16.0;
            let br = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 24.0 * s));
            p.rect_stroke(br, 0.0, Stroke::new(1.0_f32, col));
            p.text(br.center(), egui::Align2::CENTER_CENTER, b, mono.clone(), col);
            x = br.max.x + 8.0;
        }
        y += 40.0 * s;
        // up next: the whole queue as every look's Up Next has it (the ones played dim, the one playing inverted), as
        // many as there's room for; it opens on the song playing with the one before it above, the wheel scrolls back
        // and on, a click plays one
        let bars_top = r.max.y - (right.height() * 0.3).clamp(52.0 * s, 200.0);
        let all = self.queue.len();
        if all > 0 {
            p.line_segment([Pos2::new(x0, y), Pos2::new(r.max.x, y)], Stroke::new(1.0_f32, ink()));
            px(&p, Pos2::new(x0, y + 12.0 * s), egui::Align2::LEFT_CENTER, "UP NEXT", 9.0, dim());
            let list = Rect::from_min_max(Pos2::new(x0, y + 22.0 * s), Pos2::new(r.max.x, bars_top - 8.0 * s));
            if list.height() > 24.0 * s {
                let rh = 26.0 * s;
                let cur = self.cur;
                // (a new song: back to it)
                let seen_id = egui::Id::new("studio_next_on");
                let on = cur.map_or(0, |c| c + 1);
                let jump = ui.ctx().data(|d| d.get_temp::<usize>(seen_id)) != Some(on);
                if jump {
                    ui.ctx().data_mut(|d| d.insert_temp(seen_id, on));
                }
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::Min)));
                // (no gap between rows: `show_rows` spaces them by the row and this gap, so with one the jump below
                // fell short by a gap a row, far up among the ones played in a long queue - owner, 2026-12-27)
                c.spacing_mut().item_spacing = Vec2::ZERO;
                let mut area = egui::ScrollArea::vertical().id_salt("studio_next").auto_shrink([false, false]);
                if jump {
                    area = area.vertical_scroll_offset(cur.map_or(0, |c| c.saturating_sub(1)) as f32 * rh);
                }
                area.show_rows(&mut c, rh, all, |ui, rows| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for i in rows {
                        let Some(n) = self.queue.get(i) else { continue };
                        let (row, h) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rh), Sense::click());
                        let h = h.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Play");
                        let now = cur == Some(i);
                        let played = cur.is_some_and(|c| i < c);
                        if now {
                            ui.painter().rect_filled(row, 0.0, ink());
                        } else if h.hovered() {
                            ui.painter().rect_filled(row, 0.0, key_col());
                        }
                        let col = if now { scr() } else if played { ink().gamma_multiply(0.42) } else { ink() };
                        let mut nr = Rect::from_min_max(Pos2::new(row.min.x + 4.0, row.min.y), Pos2::new(row.max.x - 64.0 * s, row.max.y));
                        let song = format!("{} · {}", n.title.to_uppercase(), n.artist_album().to_uppercase());
                        // (a song with lyrics: a small microphone after it, as in every song list; at the end of
                        // its room when the song scrolls)
                        if crate::lyrics_known::shown(n.id) {
                            let mh = crate::MIC_H * s;
                            let mw = crate::mic_w(mh);
                            let tw = crate::studio::dot_w(ui.ctx(), &song, 15.0);
                            let x = if tw + mw <= nr.width() { nr.min.x + tw } else { nr.max.x - mw };
                            nr.max.x = nr.max.x.min(x);
                            crate::mic_mark(ui, ui.painter(), x, row.center().y, mh, col.gamma_multiply(0.7), ui.id().with(("np_mic", i)));
                        }
                        marquee(ui, nr, &song, 15.0, col);
                        dot(ui.painter(), Pos2::new(row.max.x - 4.0, row.center().y), egui::Align2::RIGHT_CENTER, &fmt_time(n.duration), 15.0, col);
                        if h.clicked() {
                            acts.push(Action::PlayIndex(i));
                        }
                        self.queue_row_menu(&h, acts, i, &n.clone());
                    }
                });
            }
        }
        // the spectrum along the foot
        let (bands, peaks, _) = self.viz_data(1);
        let br = Rect::from_min_max(Pos2::new(x0, bars_top), r.max);
        bars(&p, br, &crate::viz::resample(&bands, 32, 1.0), &crate::viz::resample(&peaks, 32, 1.0), 3.0, 3.0);
        if self.cur.is_some() && !self.stopped && !self.paused {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// The lyrics: the cover, the song and the time small at the left; the words in dot type, all one size, the line
    /// being sung inverted; the wheel scrolls them a while, a click on a line jumps there.
    fn studio_lyrics(&mut self, ui: &mut egui::Ui, r: Rect, dt: f32, acts: &mut Vec<Action>) {
        let p = ui.painter().clone();
        let s = sc();
        let lw = (r.width() * 0.26).clamp(150.0, 240.0);
        let cover = Rect::from_min_size(r.min, Vec2::splat(lw));
        self.studio_cover(ui, cover, "studio_np", 640);
        cover_switch(ui, cover, acts, "np");
        if let Some(tr) = self.cur_track() {
            let mq = Rect::from_min_size(Pos2::new(r.min.x, cover.max.y + 14.0), Vec2::new(lw, 22.0 * s));
            marquee(ui, mq, &format!("{} - {}", tr.title.to_uppercase(), tr.artist_album().to_uppercase()), 16.0, ink());
            let time = self.deck_time();
            let shown = if time.starts_with('-') { time } else { format!(" {}", time) };
            time_digits(&p, Pos2::new(r.min.x, mq.max.y + 26.0 * s), 34.0 * s, &shown, tr.duration);
        }
        let lr = Rect::from_min_max(Pos2::new(r.min.x + lw + 30.0, r.min.y), r.max);
        let cp = p.with_clip_rect(lr);
        let size = 22.0;
        let lh = size * s * 1.6;
        let cy = lr.center().y;
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|pp| lr.contains(*pp));
        let wheel = if hover.is_some() { ui.input(|i| i.raw_scroll_delta.y) } else { 0.0 };
        let track_id = self.cur_track().map(|t| t.id);
        let pos = self.pos();
        let msg = match &self.lyrics {
            None => Some("LYRICS SHOW HERE"),
            Some(l) if track_id != Some(l.id) || l.status == 0 => Some("LOADING LYRICS..."),
            Some(l) if l.status == 2 || l.lines.is_empty() => Some("NO LYRICS FOR THIS SONG"),
            _ => None,
        };
        if let Some(m) = msg {
            dot(&cp, Pos2::new(lr.min.x, cy), egui::Align2::LEFT_CENTER, m, size, dim());
            return;
        }
        let Some(l) = self.lyrics.as_ref() else { return };
        let n = l.lines.len();
        let idx: Option<usize> = if l.synced { l.lines.iter().rposition(|(tt, _)| *tt <= pos + 0.25) } else { None };
        self.lyric_free = (self.lyric_free - dt).max(0.0);
        let mut scroll = self.lyric_scroll;
        if wheel != 0.0 {
            scroll = (scroll - wheel / lh).within(0.0, (n.max(1) - 1) as f32);
            self.lyric_free = 4.0;
        } else if l.synced && self.lyric_free <= 0.0 {
            scroll += (idx.unwrap_or(0) as f32 - scroll) * (1.0 - (-dt * 7.0).exp());
        }
        let mut hover_i = None;
        if let (true, Some(pp)) = (l.synced, hover) {
            let k = (scroll + (pp.y - cy) / lh).round();
            if k >= 0.0 && (k as usize) < n && !l.lines[k as usize].1.is_empty() {
                hover_i = Some(k as usize);
            }
        }
        let resp = ui.interact(lr, ui.id().with("studio_lyrics"), Sense::click());
        if hover_i.is_some() {
            resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        if let (true, Some(i)) = (resp.clicked(), hover_i) {
            acts.push(Action::Seek(l.lines[i].0));
            self.lyric_free = 0.0;
        }
        for (i, (_, txt)) in l.lines.iter().enumerate() {
            if txt.is_empty() {
                continue;
            }
            let y = cy + (i as f32 - scroll) * lh;
            if y < lr.min.y - lh || y > lr.max.y + lh {
                continue;
            }
            let now = idx == Some(i);
            if now {
                cp.rect_filled(Rect::from_min_max(Pos2::new(lr.min.x, y - lh / 2.0 + 3.0), Pos2::new(lr.max.x, y + lh / 2.0 - 3.0)), 0.0, ink());
            } else if hover_i == Some(i) {
                cp.rect_filled(Rect::from_min_max(Pos2::new(lr.min.x, y - lh / 2.0 + 3.0), Pos2::new(lr.max.x, y + lh / 2.0 - 3.0)), 0.0, ghost());
            }
            let col = if now { scr() } else if l.synced { dim() } else { ink() };
            dot(&cp, Pos2::new(lr.min.x + 12.0, y), egui::Align2::LEFT_CENTER, txt, size, col);
        }
        self.lyric_scroll = scroll;
    }

    /// The visuals in the screen's ink: LCD bars, or a scope (the sound's own wave, steadied on a rising edge so it
    /// stands still), or the terrain, the last few seconds of the spectrum as a wire grid running
    /// away from you. Three small keys at the top right pick.
    fn studio_visuals(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let s = sc();
        let names = ["Bars", "Scope", "Terrain", "3D"];
        let cur = (self.studio_vis as usize).min(names.len() - 1);
        let mut x = r.max.x;
        for (i, n) in names.iter().enumerate().rev() {
            let w = p.ctx().fonts(|f| f.layout_no_wrap(n.to_uppercase(), egui::FontId::new(10.0 * s, egui::FontFamily::Name("studio_mono".into())), Color32::WHITE).size().x) + 16.0;
            let kr = Rect::from_min_size(Pos2::new(x - w, r.min.y), Vec2::new(w, 22.0 * s));
            x = kr.min.x - 4.0;
            let h = ui.interact(kr, ui.id().with(("studio_vis", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            key(&p, kr, i == cur, h.is_pointer_button_down_on(), h.hovered());
            p.text(kr.center(), egui::Align2::CENTER_CENTER, n.to_uppercase(), egui::FontId::new(10.0 * s, egui::FontFamily::Name("studio_mono".into())), key_fg(i == cur));
            if h.clicked() {
                self.studio_vis = i as u8;
                self.dirty = true;
            }
        }
        let body = Rect::from_min_max(Pos2::new(r.min.x, r.min.y + 34.0 * s), r.max);
        let playing = self.cur.is_some() && !self.stopped && !self.paused;
        // (the terrain keeps its own pace)
        if playing && cur != 2 {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        match cur {
            1 => {
                // the scope: the newest moment of sound, both sides mixed, started where it rises through zero
                let wave: Vec<f32> = match self.player.viz.lock() {
                    Ok(v) if playing => {
                        let n = v.samples.len().min(v.first.len());
                        (0..n).map(|i| (v.samples[v.samples.len() - n + i] + v.first[v.first.len() - n + i]) * 0.5).collect()
                    }
                    _ => Vec::new(),
                };
                let mid = body.center().y;
                p.line_segment([Pos2::new(body.min.x, mid), Pos2::new(body.max.x, mid)], Stroke::new(1.0_f32, ghost()));
                let show = 900usize;
                if wave.len() > show + 2 {
                    let search = wave.len() - show - 1;
                    let start = (search.saturating_sub(1200)..search).rev().find(|&i| wave[i] <= 0.0 && wave[i + 1] > 0.0).unwrap_or(search);
                    let peak = wave[start..start + show].iter().fold(0.02f32, |m, v| m.max(v.abs()));
                    let gain = (0.42 / peak).min(6.0);
                    let pts: Vec<Pos2> = (0..show)
                        .step_by(2)
                        .map(|i| Pos2::new(body.min.x + body.width() * i as f32 / show as f32, mid - wave[start + i] * gain * body.height()))
                        .collect();
                    p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, ink())));
                }
            }
            2 => {
                let resp = ui.interact(body, ui.id().with("studio_terr_menu"), Sense::click());
                // (no tip once the mouse plays with it: it would sit over the ripples)
                let resp = if self.studio_terr_mouse == 0 { resp.on_hover_text("Right-click for terrain settings") } else { resp };
                self.studio_terrain(&p, body, resp.hover_pos(), resp.clicked());
                // (right-click: Visualizer Settings, its settings in a pop-up with the terrain drawn small in them,
                // `studio_terr_panel`)
                resp.context_menu(|ui| {
                    if crate::menu_item(ui, "Visualizer Settings...") {
                        self.studio_terr_panel = true;
                        ui.close_menu();
                    }
                });
            }
            3 => {
                // the 3D visuals, as the other looks show them (right-click: pick another)
                self.vis_paint(ui, body, 1);
                ui.interact(body, ui.id().with("studio_3d"), Sense::click()).context_menu(|ui| self.vis_menu(ui));
            }
            _ => {
                let (bands, peaks, _) = self.viz_data(1);
                bars(&p, body, &crate::viz::resample(&bands, 32, 1.0), &crate::viz::resample(&peaks, 32, 1.0), 6.0, 6.0);
            }
        }
        // the song in a card at the bottom left while the mouse moves, as every look shows it over its visuals
        self.studio_vis_card(ui, body);
    }

    /// The terrain's settings (right-click it), with the terrain itself drawn small at their top so each change shows
    /// at once: the camera, the mouse, the land, and how fine it's drawn. Esc or Close shuts them.
    pub(crate) fn studio_terr_panel(&mut self, ctx: &egui::Context) {
        if !self.studio_terr_panel {
            return;
        }
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        crate::credits::panel(ctx, "studio_terr_panel", 780.0, |ui| {
            // (Close first, from the right: a heading takes all the room it's given)
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if retro_btn(ui, "CLOSE  (ESC)", false).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        crate::widgets::title_line(ui, "TERRAIN", 3.0, crate::pal().ink);
                    });
                });
            });
            ui.add_space(6.0);
            // the preview: the terrain as it's drawn behind, with the same music and motion
            let (pv, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 260.0), Sense::hover());
            ui.painter().rect_filled(pv, 0.0, scr());
            ui.painter().rect_stroke(pv, 0.0, Stroke::new(1.0_f32, ink()));
            self.studio_terrain(&ui.painter().with_clip_rect(pv.shrink(1.0)), pv.shrink(1.0), None, false);
            ui.add_space(8.0);
            let row = |ui: &mut egui::Ui, what: &str, names: &[(&str, bool, &str)]| -> Option<usize> {
                let mut out = None;
                ui.horizontal_wrapped(|ui| {
                    crate::views::label(ui, what, 150.0);
                    for (i, (n, on, tip)) in names.iter().enumerate() {
                        let b = retro_btn(ui, n, *on);
                        let b = if tip.is_empty() { b } else { b.tip(*tip) };
                        if b.clicked() {
                            out = Some(i);
                        }
                    }
                });
                out
            };
            let cam = self.studio_terr_cam;
            if let Some(i) = row(ui, "CAMERA", &[("STILL", cam == 0, ""), ("SWAY", cam == 1, ""), ("CHANGE ANGLES", cam == 2, "")]) {
                self.studio_terr_cam = i as u8;
                self.dirty = true;
            }
            let m = self.studio_terr_mouse;
            let mouse = [
                ("NOTHING", m == 0, ""),
                ("RIPPLES", m == 1, "The land ripples where the mouse moves; click for a big one"),
                ("LOOK AROUND", m == 2, "The view leans toward the mouse"),
                ("BOTH", m == 3, "Ripples and look around"),
            ];
            if let Some(i) = row(ui, "MOUSE", &mouse) {
                self.studio_terr_mouse = i as u8;
                self.studio_terr_waves.clear();
                self.dirty = true;
            }
            // the land: each a switch
            let lb = self.studio_terr_land;
            let mut land: Vec<(&str, bool, &str)> = vec![
                ("ROLLING GROUND", self.studio_terr_swell, "The ground rolls in slow waves"),
                ("WIDER LAND", lb & land::WIDE != 0, "Land out to the sides, past the music"),
                ("WALLS", lb & land::WALLS != 0, "Cliffs rising on both sides"),
                ("HORIZON", lb & land::SKY != 0, "Far hills and a sun past the land"),
            ];
            // (Night only for a light screen: a dark one is already)
            if crate::studio::light_screen() {
                land.push(("NIGHT", lb & land::NIGHT != 0, "The screen dark, the land drawn light"));
            }
            if let Some(i) = row(ui, "LAND", &land) {
                match i {
                    0 => self.studio_terr_swell = !self.studio_terr_swell,
                    1 => self.studio_terr_land ^= land::WIDE,
                    2 => self.studio_terr_land ^= land::WALLS,
                    3 => self.studio_terr_land ^= land::SKY,
                    _ => self.studio_terr_land ^= land::NIGHT,
                }
                self.dirty = true;
            }
            // how fine it's drawn
            const ACROSS: [usize; 4] = [48, 96, 160, 200];
            const DEEP: [usize; 4] = [64, 96, 160, 200];
            let words = |l: [usize; 4]| l.map(|k| k.to_string());
            let (aw, dw) = (words(ACROSS), words(DEEP));
            let across: Vec<(&str, bool, &str)> = ACROSS.iter().zip(&aw).map(|(k, t)| (t.as_str(), self.studio_terr_n == *k, "")).collect();
            if let Some(i) = row(ui, "BANDS ACROSS", &across) {
                self.studio_terr_n = ACROSS[i];
                self.studio_terr.clear();
                self.dirty = true;
            }
            let deep: Vec<(&str, bool, &str)> = DEEP.iter().zip(&dw).map(|(k, t)| (t.as_str(), self.studio_terr_rows == *k, "")).collect();
            if let Some(i) = row(ui, "ROWS DEEP", &deep) {
                self.studio_terr_rows = DEEP[i];
                self.studio_terr.clear();
                self.dirty = true;
            }
        });
        if close {
            self.studio_terr_panel = false;
        }
    }

    /// The terrain: each moment's spectrum a row, the newest at the front, rows running back into
    /// the distance; drawn back to front, each row hiding what's behind it, as a wire grid in the ink. The camera can
    /// sway or glide between angles, the ground roll in slow waves, and the mouse ripple it or turn the view
    /// (`hover`: where the mouse is over it; `clicked`: a big ripple there).
    fn studio_terrain(&mut self, p: &egui::Painter, r: Rect, hover: Option<Pos2>, clicked: bool) {
        let started = std::time::Instant::now();
        // (many rows close together, each sliding back a little every frame, and many points across: the wave smooth
        // and moving gently, the owner's ask)
        // (straight from the analysis, as fine as it's asked for here, not through the visualizer's bar count)
        let n_rows: usize = self.studio_terr_rows.clamp(16, 200);
        let n_cols: usize = self.studio_terr_n.clamp(16, 200);
        // (a new row every 30 ms: the rows close together, a few seconds deep)
        const EVERY: f64 = 0.03;
        let k = self.viz[1].gain / self.viz[0].gain.max(self.viz[1].gain);
        let now = crate::viz::resample(&self.bands, n_cols, k);
        let t = p.ctx().input(|i| i.time);
        // (rows keep coming in when the music pauses or stops: the land flows on, flattening out; the owner's ask)
        if t - self.studio_terr_at > EVERY || self.studio_terr.is_empty() {
            // (a little of the last row in the new one, so a moment's flicker doesn't jump)
            let row: Vec<f32> = match self.studio_terr.first() {
                Some(prev) if prev.len() == n_cols => now.iter().zip(prev).map(|(a, b)| a * 0.6 + b * 0.4).collect(),
                _ => now,
            };
            self.studio_terr_at = if t - self.studio_terr_at > EVERY * 3.0 { t } else { self.studio_terr_at + EVERY };
            self.studio_terr.insert(0, row);
            self.studio_terr.truncate(n_rows + 1);
            self.studio_terr_pushed += 1;
        }
        // (how far the rows have slid since the newest came in)
        let frac = ((t - self.studio_terr_at) / EVERY).clamp(0.0, 1.0) as f32;
        let slid = self.studio_terr_pushed as f64 + frac as f64;

        // the motion's own clock (a long gap - the page out of sight - doesn't jump it)
        let dt = (t - self.studio_terr_last).clamp(0.0, 0.1) as f32;
        self.studio_terr_last = t;
        self.studio_terr_clock += dt as f64;
        let mc = self.studio_terr_clock as f32;
        let mut cam = match self.studio_terr_cam {
            1 => TerrCam {
                pan: 0.05 * (0.11 * mc).sin() + 0.02 * (0.29 * mc + 1.0).sin(),
                hz: 0.18 + 0.06 * (0.07 * mc).sin(),
                roll: 0.05 * (0.09 * mc + 0.5).sin(),
                turn: 0.4 * (0.13 * mc + 1.0).sin(),
                lift: 1.0 + 0.12 * (0.05 * mc).sin(),
                spread: 1.08,
            },
            2 => TerrCam::shot(mc),
            _ => TerrCam::REST,
        };
        // the view leaning toward the mouse (back to rest when it leaves), eased so it glides
        let look_on = matches!(self.studio_terr_mouse, 2 | 3);
        let aim = match hover.filter(|_| look_on) {
            Some(h) => [((h.x - r.center().x) / r.width()).clamp(-0.5, 0.5), ((h.y - r.center().y) / r.height()).clamp(-0.5, 0.5)],
            None => [0.0, 0.0],
        };
        let ease = 1.0 - (-dt * 3.0).exp();
        for a in 0..2 {
            self.studio_terr_look[a] += (aim[a] - self.studio_terr_look[a]) * ease;
        }
        let [lx, ly] = self.studio_terr_look;
        cam.pan += lx * 0.12;
        cam.turn -= lx * 0.9;
        cam.roll += lx * 0.06;
        cam.hz = (cam.hz - ly * 0.22).clamp(0.0, 0.5);
        cam.lift *= 1.0 + ly * 0.4;
        let opt = self.studio_terr_land;
        if opt & land::SKY != 0 {
            // (Horizon: a little more sky for its hills)
            cam.hz += SKY_HZ;
        }

        let c = r.center();
        let (sn, cs) = cam.roll.sin_cos();
        let rot = |q: Pos2, s: f32| {
            let v = q - c;
            Pos2::new(c.x + v.x * cs - v.y * s, c.y + v.x * s + v.y * cs)
        };
        // a spot on the land, before the roll: u across (-0.5 the left edge, 0.5 the right), d rows deep, v its height
        let flat = |u: f32, d: f32, v: f32| {
            let z = (1.0 - d / (n_rows - 1) as f32).max(0.0);
            let persp = 0.28 + 0.72 * z;
            let x = c.x + (u - cam.pan) * r.width() * 1.05 * cam.spread * persp + cam.turn * (1.0 - z) * r.width() * 0.3;
            let base = r.min.y + r.height() * (cam.hz + (0.96 - cam.hz) * z);
            Pos2::new(x, base - v * r.height() * 0.42 * persp * cam.lift)
        };

        // the mouse rippling the land: small ripples as it moves, a big one on a click, where it points on the ground
        let rip_on = matches!(self.studio_terr_mouse, 1 | 3);
        if let Some(h) = hover.filter(|_| rip_on) {
            let moved = (h - self.studio_terr_mouse_at.0).length();
            if clicked || (moved > 60.0 && t - self.studio_terr_mouse_at.1 > 0.3) {
                let q = rot(h, -sn);
                let z = (((q.y - r.min.y) / r.height() - cam.hz) / (0.96 - cam.hz)).clamp(0.0, 1.0);
                let persp = 0.28 + 0.72 * z;
                let u = (q.x - c.x - cam.turn * (1.0 - z) * r.width() * 0.3) / (r.width() * 1.05 * cam.spread * persp) + cam.pan;
                let big = if clicked { 0.3 } else { 0.07 };
                self.studio_terr_waves.push((u, (1.0 - z) * (n_rows - 1) as f32, slid, t, big));
                self.studio_terr_mouse_at = (h, t);
            }
        }
        self.studio_terr_waves.retain(|w| t - w.3 < 2.5);
        if self.studio_terr_waves.len() > 8 {
            let extra = self.studio_terr_waves.len() - 8;
            self.studio_terr_waves.drain(..extra);
        }
        // (each ripple rides back with the rows it fell on, as a stone's rings drift down a river)
        let waves: Vec<(f32, f32, f32, f32)> = self
            .studio_terr_waves
            .iter()
            .map(|w| (w.0, w.1 + (slid - w.2) as f32, (t - w.3) as f32, w.4))
            .filter(|w| w.1 < n_rows as f32 + 40.0)
            .collect();
        let deep = 1.6 / (n_rows - 1) as f32;
        let swell = self.studio_terr_swell;
        let height = |u: f32, d: f32, v: f32| {
            let mut v = v;
            if swell {
                // (two slow swells crossing, running away from you)
                let zf = d / (n_rows - 1) as f32;
                v += 0.075 * (0.6 * (7.0 * u + 9.0 * zf - 1.3 * mc).sin() + 0.4 * (-4.5 * u + 5.0 * zf - 0.8 * mc + 1.0).sin());
            }
            for &(wu, wd, age, amp) in &waves {
                let dist = ((u - wu).powi(2) + ((d - wd) * deep).powi(2)).sqrt();
                let off = dist - 0.22 * age;
                if off.abs() < 0.1 {
                    v += amp * (-(off / 0.035).powi(2)).exp() * (off * 70.0).cos() * (-age * 1.6).exp() / (1.0 + 5.0 * dist);
                }
            }
            v
        };

        // (with the camera moving, the land runs on past its edges - the spectrum mirrored - so its sides stay out of
        // sight)
        let moving = self.studio_terr_cam != 0 || lx.abs() + ly.abs() > 0.002;
        let (wide, walls) = (opt & land::WIDE != 0, opt & land::WALLS != 0);
        let n = n_cols as i32;
        // (how far past the music's edges the land runs, of its width: Wider Land out to the screen's sides at the back,
        // Walls to their tops, a moving camera a third; the music mirrored there - Wider Land's foothills and the
        // Walls' floor quieter, the farther out the quieter)
        let reach = if wide { 1.5 } else if walls { 0.4 } else if moving { 0.34 } else { 0.0 };
        let ext = (reach * (n - 1) as f32).ceil() as i32;
        let cols: Vec<(f32, usize, f32)> = (-ext..n + ext)
            .map(|i| {
                let u = i as f32 / (n - 1) as f32 - 0.5;
                let over = (u.abs() - 0.5).max(0.0);
                let k = if wide {
                    0.08 + 0.55 * (-0.9 * over).exp() + 0.37 * (-10.0 * over).exp()
                } else if walls {
                    0.25 + 0.75 * (-10.0 * over).exp()
                } else {
                    1.0
                };
                (u, mirror(i, n), k)
            })
            .collect();
        // Walls: cliffs rising on both sides, each row its own height, so they run back with the land
        let pushed = self.studio_terr_pushed;
        let (w0, w1) = if wide { (1.0, 1.5) } else { (0.47, 0.88) };
        let wall = |u: f32, j: usize| -> f32 {
            let s = ((u.abs() - w0) / (w1 - w0)).clamp(0.0, 1.0);
            if !walls || s <= 0.0 {
                return 0.0;
            }
            let id = (pushed.saturating_sub(j as u64) % 1_000_000) as f32;
            let side = if u < 0.0 { 0.0 } else { 500.0 };
            s * s * (3.0 - 2.0 * s) * (1.05 + 0.35 * vnoise(id * 0.08 + side) + 0.08 * vnoise(id * 0.6 + u * 6.0))
        };
        let margin = 0.25 * (r.width() + r.height());
        let cp = p.with_clip_rect(r);
        let rows = &self.studio_terr;
        let feather = 1.0 / p.ctx().pixels_per_point().max(0.1);
        let last = cols.len() - 1;
        // every row's points first, front to back, before the roll: (how deep, the columns drawn, their points)
        let mut land: Vec<(f32, Vec<usize>, Vec<Pos2>)> = Vec::with_capacity(rows.len());
        for (j, row) in rows.iter().enumerate() {
            let d = j as f32 + frac;
            if d > (n_rows - 1) as f32 {
                break;
            }
            // (far rows are narrow on the screen: where their points come closer than a pixel and a half, every 2nd
            // or 4th, so a row looks the same as it moves back - thinned by depth alone, peaks you could see dropped
            // out and the waves changed shape as they went back; always the ends, and every 8th from the land's own
            // edge, where the lines run back)
            let z = 1.0 - d / (n_rows - 1) as f32;
            let span = r.width() * 1.05 * cam.spread * (0.28 + 0.72 * z);
            let gap = span / (n - 1) as f32 / feather;
            let step = if gap * 4.0 <= 1.5 { 4 } else if gap * 2.0 <= 1.5 { 2 } else { 1 };
            // (only the columns on the screen, with room for the roll: wide land runs far past its sides near the front)
            let toff = cam.turn * (1.0 - z) * r.width() * 0.3;
            let u_lo = (r.min.x - margin - c.x - toff) / span + cam.pan;
            let u_hi = (r.max.x + margin - c.x - toff) / span + cam.pan;
            let a = cols.partition_point(|q| q.0 < u_lo).saturating_sub(1);
            let b = cols.partition_point(|q| q.0 <= u_hi).min(last);
            let idx: Vec<usize> = (a..=b).filter(|&i| a < b && (i == a || i == b || (i as i32 - ext).rem_euclid(step) == 0)).collect();
            let flats: Vec<Pos2> = idx
                .iter()
                .map(|&i| {
                    let (u, s, k) = cols[i];
                    flat(u, d, height(u, d, row.get(s).copied().unwrap_or(0.0) * k) + wall(u, j))
                })
                .collect();
            land.push((d, idx, flats));
        }
        // (drawn front to back, each line only where it shows above the rows in front of it - the highest they reach
        // kept for each pixel across, a skyline - so nothing hidden is drawn and no ground is filled in under the rows:
        // half the triangles, kinder to a laptop with no graphics card of its own; the skyline before the roll, wide
        // enough for the turned corners)
        let mut sky = Sky::new(r.min.x - margin, r.max.x + margin, feather);
        // (room for it all at once: grown a bit at a time, the mesh was copied over and over)
        let pts_n: usize = land.iter().map(|l| l.2.len()).sum();
        let mut m = egui::Mesh::default();
        m.vertices.reserve(pts_n * 4);
        m.indices.reserve(pts_n * 18);
        let mut runs: Vec<Vec<Pos2>> = Vec::new();
        let line = |m: &mut egui::Mesh, runs: &mut Vec<Vec<Pos2>>, w: f32, col: Color32| {
            for mut run in runs.drain(..) {
                if sn != 0.0 {
                    for q in run.iter_mut() {
                        *q = rot(*q, sn);
                    }
                }
                soft_line(m, &run, w, col, feather);
            }
        };
        for (j, (d, idx, flats)) in land.iter().enumerate() {
            let near = 1.0 - d / n_rows as f32;
            // (the last rows fade into the distance, so the one at the back goes gently instead of blinking out)
            let fade = ((n_rows - 1) as f32 - d).clamp(0.0, 8.0) / 8.0;
            sky.clip(flats, true, &mut runs);
            line(&mut m, &mut runs, 0.5 + 1.3 * near, ink().gamma_multiply((0.45 + 0.55 * near) * fade));
            // (the lines running back, to the row behind, every eighth point)
            if let Some((_, idx2, flats2)) = land.get(j + 1) {
                for (k, &i) in idx.iter().enumerate() {
                    if (i as i32 - ext).rem_euclid(8) == 0 {
                        if let Ok(k2) = idx2.binary_search(&i) {
                            sky.clip(&[flats[k], flats2[k2]], false, &mut runs);
                        }
                    }
                }
                line(&mut m, &mut runs, 0.5, ink().gamma_multiply(0.45 * fade));
            }
            // (this row now hides what's behind it)
            sky.settle();
        }
        // Horizon: two ranges of far hills and a striped sun past the land, drifting slowly; drawn after it, only where
        // they show above it (the near range hides the far one, both hide the sun). They're far off: they keep their
        // size whatever the camera does (sized by the screen, as much sky as the camera at rest shows, not by how much
        // shows now: they grew and shrank as it moved, the owner's complaint) and ride with the horizon, sliding
        // sideways less the farther off they are, the sun least: a gentle parallax
        let band = r.height() * cam.hz;
        if opt & land::SKY != 0 && band > 0.0 {
            let hy = r.min.y + band;
            let bh = r.height() * (TerrCam::REST.hz + SKY_HZ);
            // (looking down from high, the sky a thin strip: they fade into the haze rather than show cut off at the top)
            let k = ((band / r.height() - 0.1) / 0.1).clamp(0.0, 1.0);
            let haze = k * k * (3.0 - 2.0 * k);
            let sky_ink = || ink().gamma_multiply(haze);
            let shift = (cam.turn - cam.pan) * r.width() * 0.3;
            let (x0, x1) = (r.min.x - margin, r.max.x + margin);
            // (the horizon itself, faintly, for the hills to stand on)
            sky.clip(&[Pos2::new(x0, hy), Pos2::new(x1, hy)], false, &mut runs);
            line(&mut m, &mut runs, 0.8, sky_ink().gamma_multiply(0.3));
            // (the near range lower, the far one taller and paler; the low ground between their hills on the horizon;
            // neither ever up to the sun: at most HILLS of the band, `vnoise` topping out at 1)
            for (k, low, amp, drift, a, par) in [(1.0f32, 0.0f32, 0.36f32, 0.008f32, 0.65f32, 0.8f32), (0.0, 0.06, 0.42, 0.004, 0.4, 0.55)] {
                let pts: Vec<Pos2> = (0..=((x1 - x0) / 4.0) as i32)
                    .map(|i| {
                        let x = x0 + i as f32 * 4.0;
                        let u = (x - shift * par - r.min.x) / r.width() + mc * drift;
                        let n = 0.7 * vnoise(u * 6.0 + k * 9.0) + 0.3 * vnoise(u * 19.0 + k * 3.0);
                        let n = ((n - 0.38) / 0.5).max(0.0);
                        Pos2::new(x, hy - bh * (low * n.sqrt() + amp * n))
                    })
                    .collect();
                sky.clip(&pts, true, &mut runs);
                line(&mut m, &mut runs, 1.0, sky_ink().gamma_multiply(a));
                // (a few strokes down the slopes)
                for (i, q) in pts.iter().enumerate().step_by(3) {
                    let len = ((hy - q.y) * 0.5).min(bh * 0.12) * (0.5 + vnoise(i as f32 * 0.7 + k * 20.0));
                    sky.clip(&[*q + Vec2::new(0.0, 2.0), *q + Vec2::new(-3.0, 2.0 + len)], false, &mut runs);
                }
                line(&mut m, &mut runs, 0.7, sky_ink().gamma_multiply(a * 0.45));
                sky.settle();
            }
            // the sun, high at the right, its stripes closer at the top: always whole, over the hills and inside the
            // screen; when the camera looks down so far that there's no room for it, it fades out instead of showing cut
            // off (it went off the top, and the hills hid its foot)
            let sr = bh * 0.16;
            let top = r.min.y + sr + 3.0;
            let y = (hy - bh * 0.78).max(top);
            let room = (hy - bh * HILLS) - (y + sr);
            let sun_k = (room / (0.25 * sr) + 1.0).clamp(0.0, 1.0);
            let o = Pos2::new(r.min.x + r.width() * 0.8 + shift * 0.3, y);
            let sky_ink = || ink().gamma_multiply(haze * sun_k);
            let (mut y, mut i) = (o.y - sr, 0.0f32);
            while y < o.y + sr {
                let hw = (sr * sr - (y - o.y).powi(2)).max(0.0).sqrt();
                sky.clip(&[Pos2::new(o.x - hw, y), Pos2::new(o.x + hw, y)], false, &mut runs);
                y += (sr * (0.05 + 0.013 * i)).max(1.5);
                i += 1.0;
            }
            line(&mut m, &mut runs, 0.8, sky_ink().gamma_multiply(0.7));
            let ring: Vec<Pos2> = (0..=64).map(|i| o + Vec2::angled(i as f32 / 64.0 * std::f32::consts::TAU) * sr).collect();
            sky.clip(&ring, false, &mut runs);
            line(&mut m, &mut runs, 1.0, sky_ink().gamma_multiply(0.75));
        }
        cp.add(m);
        // (at most 60 frames a second, paused or playing; a computer slow to work it out draws fewer, down to 30, each
        // frame three times what working it out took, so it never takes all its time; egui takes a frame's time
        // (16 ms) off any wait asked for - 16 ms became none, and it drew as fast as the screen goes, 144 times a
        // second on a fast one - so that's put back; the next frame a little early, so a 60 Hz screen never waits a
        // whole extra one)
        let took = started.elapsed().as_secs_f32();
        self.studio_terr_cost += (took - self.studio_terr_cost) * 0.05;
        let every = (3.0 * self.studio_terr_cost).clamp(1.0 / 60.0, 1.0 / 30.0) as f64;
        let pd = p.ctx().input(|i| i.predicted_dt) as f64;
        let wait = (every - 0.003 - started.elapsed().as_secs_f64()).max(0.0) + pd;
        p.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }

    /// Over the visuals, while the mouse moves (and a few seconds after): the song in a card at the bottom left, its
    /// cover, title and artist, as the other looks show it over theirs.
    fn studio_vis_card(&mut self, ui: &mut egui::Ui, r: Rect) {
        let Some(tr) = self.cur_track() else { return };
        let idle = (ui.input(|i| i.time) - self.np_move_at) as f32;
        let show = (1.0 - (idle - 3.0) / 0.6).clamp(0.0, 1.0);
        if show <= 0.0 {
            return;
        }
        let s = sc();
        let card = Rect::from_min_size(Pos2::new(r.min.x + 6.0, r.max.y - 104.0 * s), Vec2::new((440.0 * s).min(r.width() * 0.6), 96.0 * s));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card));
        c.set_opacity(show);
        let p = c.painter().clone();
        p.rect_filled(card, 0.0, scr());
        p.rect_stroke(card, 0.0, Stroke::new(1.0_f32, ink()));
        let cs = card.height() - 20.0;
        let cr = Rect::from_min_size(card.min + Vec2::splat(10.0), Vec2::splat(cs));
        self.studio_cover(&c, cr, "studio_vis_card", 160);
        let tx = cr.max.x + 14.0;
        let room = (card.max.x - tx - 10.0).max(20.0);
        marquee(&c, Rect::from_min_max(Pos2::new(tx, card.center().y - 26.0 * s), Pos2::new(tx + room, card.center().y - 2.0 * s)), &tr.title.to_uppercase(), 16.0, ink());
        let line2 = Rect::from_min_max(Pos2::new(tx, card.center().y + 6.0 * s), Pos2::new(tx + room, card.center().y + 22.0 * s));
        crate::studio::marquee_px(&c, line2, &tr.artist_album().to_uppercase(), 9.0, dim());
    }

    /// Practising in Now Playing: the cover, the song in dot type and the time in digits, then the practice layout every
    /// style shares (`practice_stack`).
    fn studio_practice(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Action>) {
        let p = ui.painter().clone();
        let s = sc();
        // the cover small, the song, what's known of it
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), 56.0 * s));
        let cover = Rect::from_min_size(head.min, Vec2::splat(head.height()));
        self.studio_cover(ui, cover, "studio_np", 160);
        cover_switch(ui, cover, acts, "np");
        if let Some(tr) = self.cur_track() {
            let mq = Rect::from_min_max(Pos2::new(cover.max.x + 14.0, head.min.y), Pos2::new(head.max.x - 230.0 * s, head.min.y + 24.0 * s));
            marquee(ui, mq, &format!("{} - {}", tr.title.to_uppercase(), tr.artist_album().to_uppercase()), 18.0, ink());
            let info = crate::meta::get(tr.id).unwrap_or_default();
            let mut parts: Vec<String> = Vec::new();
            if info.key.is_some() {
                parts.push(format!("KEY {}", crate::meta::key_text(&info)));
            }
            if let Some(b) = info.bpm {
                parts.push(format!("{} BPM", b));
            }
            if let Some(a) = info.a4 {
                parts.push(format!("A = {:.0}", a));
            }
            px(&p, Pos2::new(mq.min.x, head.max.y - 10.0 * s), egui::Align2::LEFT_CENTER, &parts.join("  ·  "), 9.5, dim());
            let time = self.deck_time();
            let shown = if time.starts_with('-') { time } else { format!(" {}", time) };
            let tw = time_digits(&p, Pos2::new(head.max.x - 220.0 * s, head.center().y), 40.0 * s, &shown, tr.duration);
            let tr_r = Rect::from_min_size(Pos2::new(head.max.x - 220.0 * s, head.min.y), Vec2::new(tw + 6.0, head.height()));
            if ui.interact(tr_r, ui.id().with("studio_prac_time"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("Elapsed / remaining").clicked() {
                self.time_left = !self.time_left;
                self.dirty = true;
            }
        }
        // the waveform (the whole song above it), then the practice tabs and their tools: the same in every style
        let body = Rect::from_min_max(Pos2::new(r.min.x, head.max.y + 12.0), r.max);
        self.practice_stack(ui, body, acts, true);
    }
}

/// Studio's terrain's land switches (`studio_terr_land`; 8 was Closer, taken out: the owner didn't want it).
pub(crate) mod land {
    pub(crate) const WIDE: u8 = 1;
    pub(crate) const WALLS: u8 = 2;
    pub(crate) const SKY: u8 = 4;
    pub(crate) const NIGHT: u8 = 16;
}

/// Horizon lowers the land's far edge this much (of the screen's height), for more sky.
const SKY_HZ: f32 = 0.07;
/// Horizon's hills reach at most this much of its band above the horizon; the sun sits over that.
const HILLS: f32 = 0.59;

/// Column `i` of the land from a spectrum of `n`: past either edge, mirrored back (and back again, wide land).
fn mirror(i: i32, n: i32) -> usize {
    let p = 2 * (n - 1).max(1);
    let m = i.rem_euclid(p);
    (if m >= n { p - m } else { m }).clamp(0, n - 1) as usize
}

/// Smooth noise along a line, 0 to 1 (the Walls' heights, the Horizon's hills).
fn vnoise(x: f32) -> f32 {
    let h = |i: f32| {
        let mut z = (i as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z ^= z >> 29;
        z = z.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z ^= z >> 32;
        (z >> 40) as f32 / (1u64 << 24) as f32
    };
    let (i, f) = (x.floor(), x - x.floor());
    let u = f * f * (3.0 - 2.0 * f);
    h(i) * (1.0 - u) + h(i + 1.0) * u
}

/// Where the terrain's camera stands: `pan` sideways (the land's widths), `hz` how far down the far rows sit (of the
/// screen's height), `roll` its lean (radians), `turn` the far rows swung aside (of the width), `lift` the hills'
/// height, `spread` the land's width.
#[derive(Clone, Copy)]
struct TerrCam {
    pan: f32,
    hz: f32,
    roll: f32,
    turn: f32,
    lift: f32,
    spread: f32,
}

impl TerrCam {
    const REST: TerrCam = TerrCam { pan: 0.0, hz: 0.18, roll: 0.0, turn: 0.0, lift: 1.0, spread: 1.0 };
    /// The angles Change Angles glides between: as it starts, low and wide, high above, banking, close in.
    const SHOTS: [TerrCam; 5] = [
        TerrCam::REST,
        TerrCam { pan: -0.05, hz: 0.32, roll: -0.04, turn: 0.35, lift: 1.35, spread: 1.25 },
        TerrCam { pan: 0.05, hz: 0.03, roll: 0.05, turn: -0.25, lift: 0.75, spread: 0.95 },
        TerrCam { pan: -0.06, hz: 0.15, roll: 0.11, turn: 0.6, lift: 1.1, spread: 1.15 },
        TerrCam { pan: 0.06, hz: 0.26, roll: -0.08, turn: -0.55, lift: 1.4, spread: 1.5 },
    ];

    fn mix(a: TerrCam, b: TerrCam, k: f32) -> TerrCam {
        let m = |x: f32, y: f32| x + (y - x) * k;
        TerrCam {
            pan: m(a.pan, b.pan),
            hz: m(a.hz, b.hz),
            roll: m(a.roll, b.roll),
            turn: m(a.turn, b.turn),
            lift: m(a.lift, b.lift),
            spread: m(a.spread, b.spread),
        }
    }

    /// Change Angles, `t` seconds in: each angle held a while, then a slow glide to the next, never the same twice
    /// running; drifting a little while it holds.
    fn shot(t: f32) -> TerrCam {
        const ORDER: [usize; 10] = [0, 1, 3, 2, 4, 1, 2, 0, 3, 4];
        const HOLD: f32 = 12.0;
        const GLIDE: f32 = 5.0;
        let n = (t / HOLD).floor().max(0.0) as usize;
        let to = TerrCam::SHOTS[ORDER[n % ORDER.len()]];
        let from = if n == 0 { to } else { TerrCam::SHOTS[ORDER[(n - 1) % ORDER.len()]] };
        let k = ((t - n as f32 * HOLD) / GLIDE).clamp(0.0, 1.0);
        let mut c = TerrCam::mix(from, to, k * k * (3.0 - 2.0 * k));
        c.pan += 0.02 * (0.2 * t).sin();
        c.roll += 0.012 * (0.3 * t + 1.0).sin();
        c.turn += 0.08 * (0.17 * t).sin();
        c
    }
}

/// `studio_dither`'s name for the drawn cover (a song with no picture) printed in ink.
const DRAWN: &str = "drawn:";

/// The drawn cover's shading for a screen's ink, `n` across: white where the glass shows, darker where the ink's dots
/// gather - thick in the top right corner, thinning out toward the bottom left, where the song's name is (a light
/// dusting of them even there, so it reads as a printed cover).
fn drawn_tone(n: usize) -> egui::ColorImage {
    let pixels = (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
            let d = ((1.0 - x).powi(2) + y.powi(2)).sqrt() / 1.15;
            Color32::from_gray(((0.18 + 0.64 * d.clamp(0.0, 1.0).powf(0.8)) * 255.0) as u8)
        })
        .collect();
    egui::ColorImage { size: [n, n], pixels }
}

/// Between two covers dotted in ink, `t` of the way (0..1): each dot the new cover's once a hash of its place falls
/// under `t`, so the new cover sparkles in over the old one.
fn dissolve(old: &egui::ColorImage, new: &egui::ColorImage, t: f32) -> egui::ColorImage {
    let pixels = old
        .pixels
        .iter()
        .zip(&new.pixels)
        .enumerate()
        .map(|(i, (a, b))| {
            // (a well-mixed hash of the dot's place: no pattern in which dots go first)
            let mut x = i as u32;
            x ^= x >> 16;
            x = x.wrapping_mul(0x7feb_352d);
            x ^= x >> 15;
            x = x.wrapping_mul(0x846c_a68b);
            x ^= x >> 16;
            if ((x >> 8) as f32 / 16_777_216.0) < t {
                *b
            } else {
                *a
            }
        })
        .collect();
    egui::ColorImage { size: new.size, pixels }
}

/// A click on a cover (Now Playing's, the player bar's) switches every Studio cover between its own colors and the
/// screen's ink.
pub(crate) fn cover_switch(ui: &egui::Ui, r: Rect, acts: &mut Vec<Action>, salt: &str) {
    let ink = crate::skin::STUDIO_COVER.load(std::sync::atomic::Ordering::Relaxed) == 1;
    let tip = if ink { "Show cover in color" } else { "Show cover in screen ink" };
    let h = ui.interact(r, ui.id().with(("studio_cover_switch", salt)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip(tip);
    if h.clicked() {
        acts.push(Action::StyleColor(5, if ink { 0 } else { 1 }));
    }
}

/// A picture (the whole of it, framed as the color cover shows it) dotted in `ink` on clear, `n` dots across, each dot one of four shades of the ink (as
/// an old four-shade LCD): its brightness spread by error diffusion (Floyd-Steinberg, the rows in turn left to right and
/// back), so faces and lettering stay recognizable.
pub(crate) fn dither(img: &egui::ColorImage, ink: Color32, n: usize, light_ink: bool) -> egui::ColorImage {
    let n = n.max(1);
    let [w, h] = img.size;
    let gray = image::GrayImage::from_fn(w.max(1) as u32, h.max(1) as u32, |x, y| {
        let c = img.pixels.get(y as usize * w + x as usize).copied().unwrap_or(Color32::WHITE);
        image::Luma([(0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) as u8])
    });
    let small = image::imageops::resize(&gray, n as u32, n as u32, image::imageops::FilterType::CatmullRom);
    // (brightness lifted a little, so the mid-greys keep their detail)
    let mut v: Vec<f32> = small.pixels().map(|p| (p.0[0] as f32 / 255.0).powf(0.9)).map(|g| if light_ink { 1.0 - g } else { g }).collect();
    let mut px = vec![Color32::TRANSPARENT; n * n];
    for y in 0..n {
        let right = y % 2 == 0;
        // the next dot along the row, and the one before it
        let ahead = |x: usize| if right { (x + 1 < n).then_some(x + 1) } else { x.checked_sub(1) };
        let behind = |x: usize| if right { x.checked_sub(1) } else { (x + 1 < n).then_some(x + 1) };
        for i in 0..n {
            let x = if right { i } else { n - 1 - i };
            let k = y * n + x;
            // (the nearest of the four shades: clear, light, dark, the ink itself)
            let q = (v[k].clamp(0.0, 1.0) * 3.0).round() / 3.0;
            if q < 1.0 {
                let a = ((1.0 - q) * 255.0).round() as u8;
                px[k] = Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), a);
            }
            let err = v[k] - q;
            if let Some(a) = ahead(x) {
                v[y * n + a] += err * 7.0 / 16.0;
            }
            if y + 1 < n {
                if let Some(b) = behind(x) {
                    v[(y + 1) * n + b] += err * 3.0 / 16.0;
                }
                v[(y + 1) * n + x] += err * 5.0 / 16.0;
                if let Some(a) = ahead(x) {
                    v[(y + 1) * n + a] += err / 16.0;
                }
            }
        }
    }
    egui::ColorImage { size: [n, n], pixels: px }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_hides_what_is_behind() {
        let mut sky = Sky::new(0.0, 100.0, 1.0);
        let mut runs = Vec::new();
        // a line in front, level across the middle
        sky.clip(&[Pos2::new(20.0, 50.0), Pos2::new(80.0, 50.0)], true, &mut runs);
        assert_eq!(runs.len(), 1);
        sky.settle();
        runs.clear();
        // one behind, rising to the left: above the front line until x 50, hidden behind it to x 80, then out past
        // its end
        sky.clip(&[Pos2::new(0.0, 40.0), Pos2::new(100.0, 60.0)], true, &mut runs);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0][0], Pos2::new(0.0, 40.0));
        assert!((runs[0].last().unwrap().x - 50.0).abs() < 1.01);
        assert!((runs[1][0].x - 80.5).abs() < 0.6);
        assert_eq!(*runs[1].last().unwrap(), Pos2::new(100.0, 60.0));
        // its own line doesn't hide itself, and lines running back don't hide anything
        runs.clear();
        sky.clip(&[Pos2::new(90.0, 10.0), Pos2::new(90.0, 70.0)], false, &mut runs);
        assert_eq!(runs.len(), 1);
    }

    #[test]
    fn dither_keeps_the_tone() {
        // a mid grey comes out about half inked, white clear, black all ink, at the size asked
        let grey = |g: u8| egui::ColorImage::new([40, 30], Color32::from_gray(g));
        let ink = Color32::BLACK;
        let inked = |img: &egui::ColorImage| img.pixels.iter().map(|c| c.a() as f32 / 255.0).sum::<f32>() / img.pixels.len() as f32;
        let d = dither(&grey(128), ink, 64, false);
        assert_eq!(d.size, [64, 64]);
        let f = inked(&d);
        assert!((0.38..0.56).contains(&f), "{}", f);
        assert_eq!(inked(&dither(&grey(255), ink, 32, false)), 0.0);
        assert_eq!(inked(&dither(&grey(0), ink, 32, false)), 1.0);
        // (light ink on dark glass: white is all ink, black none, so the picture isn't a negative)
        assert_eq!(inked(&dither(&grey(255), ink, 32, true)), 1.0);
        assert_eq!(inked(&dither(&grey(0), ink, 32, true)), 0.0);
    }
}

/// A line through `pts`, `w` wide, into `m` as the painter draws one, smoothed over a pixel (`f`, in points) on each
/// side: a line thinner than that, a pixel wide and fainter, one row of points down its middle. A plain strip of
/// triangles, far cheaper to make every frame than the painter's own lines.
fn soft_line(m: &mut egui::Mesh, pts: &[Pos2], w: f32, col: Color32, f: f32) {
    if pts.len() < 2 {
        return;
    }
    let thin = w <= f;
    let (inner, outer, col) = if thin { (0.0, f, col.gamma_multiply(w / f)) } else { (0.5 * (w - f), 0.5 * (w + f), col) };
    let across: u32 = if thin { 3 } else { 4 };
    let base = m.vertices.len() as u32;
    let last = pts.len() - 1;
    // (each corner's push the two segments' own across-directions met, lengthened so a steep segment keeps its width,
    // at most four times: the painter's mitred joins)
    let seg = |i: usize| {
        let d = (pts[i + 1] - pts[i]).normalized();
        Vec2::new(-d.y, d.x)
    };
    // (each segment's across-direction worked out once, carried on to the next corner)
    let mut before = seg(0);
    for i in 0..pts.len() {
        let n = if i == 0 || i == last {
            before
        } else {
            let (a, b) = (before, seg(i));
            before = b;
            let mid = a + b;
            let len = mid.length();
            if len < 1e-3 {
                a
            } else {
                let mid = mid / len;
                mid / mid.dot(a).max(0.25)
            }
        };
        m.colored_vertex(pts[i] + n * outer, Color32::TRANSPARENT);
        if thin {
            m.colored_vertex(pts[i], col);
        } else {
            m.colored_vertex(pts[i] + n * inner, col);
            m.colored_vertex(pts[i] - n * inner, col);
        }
        m.colored_vertex(pts[i] - n * outer, Color32::TRANSPARENT);
    }
    for i in 0..last as u32 {
        let a = base + across * i;
        let b = a + across;
        for k in 0..across - 1 {
            m.indices.extend_from_slice(&[a + k, a + k + 1, b + k, a + k + 1, b + k + 1, b + k]);
        }
    }
}

/// The terrain drawn front to back: for each cell across (about a pixel wide, from `x0`), the highest any line in
/// front has reached there (the smallest y), so a line behind is drawn only where it shows above them.
struct Sky {
    x0: f32,
    cell: f32,
    high: Vec<f32>,
    // (the row being drawn: its own heights, which go into `high` once it and its lines running back are drawn)
    mine: Vec<f32>,
    lo: usize,
    hi: usize,
}

impl Sky {
    fn new(x0: f32, x1: f32, cell: f32) -> Sky {
        let n = (((x1 - x0) / cell.max(0.01)).ceil() as usize).clamp(1, 20_000);
        Sky { x0, cell: (x1 - x0).max(1.0) / n as f32, high: vec![f32::INFINITY; n], mine: vec![f32::INFINITY; n], lo: n, hi: 0 }
    }

    /// The parts of the line through `pts` that show above the sky, into `out` as runs of points (off the sky's ends:
    /// not drawn); `own`: the line's heights kept, to hide what's behind it once `settle`d.
    fn clip(&mut self, pts: &[Pos2], own: bool, out: &mut Vec<Vec<Pos2>>) {
        let (x0, cell, n) = (self.x0, self.cell, self.high.len() as i64);
        let add = |run: &mut Vec<Pos2>, q: Pos2| {
            if run.last().is_none_or(|l| (*l - q).length_sq() > 1e-6) {
                run.push(q);
            }
        };
        let end = |run: &mut Vec<Pos2>, out: &mut Vec<Vec<Pos2>>| {
            if run.len() >= 2 {
                out.push(std::mem::take(run));
            } else {
                run.clear();
            }
        };
        let mut run: Vec<Pos2> = Vec::new();
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let at = |x: f32| ((x - x0) / cell).floor() as i64;
            let (ca, cb) = (at(a.x), at(b.x));
            let dir: i64 = if cb >= ca { 1 } else { -1 };
            let span = (cb - ca).abs();
            let pt = |t: f32| a + (b - a) * t;
            let per = if span > 0 { 1.0 / (b.x - a.x) } else { 0.0 };
            // (the segment a cell at a time: the sky is level across each)
            let mut t0 = 0.0f32;
            for k in 0..=span {
                let c = ca + dir * k;
                let t1 = if k == span {
                    1.0
                } else {
                    let edge = x0 + (if dir > 0 { c + 1 } else { c }) as f32 * cell;
                    ((edge - a.x) * per).clamp(t0, 1.0)
                };
                let (ya, yb) = (a.y + (b.y - a.y) * t0, a.y + (b.y - a.y) * t1);
                let s = if (0..n).contains(&c) {
                    let c = c as usize;
                    if own {
                        self.mine[c] = self.mine[c].min(ya.min(yb));
                        self.lo = self.lo.min(c);
                        self.hi = self.hi.max(c);
                    }
                    self.high[c]
                } else {
                    f32::NEG_INFINITY
                };
                let (va, vb) = (ya < s, yb < s);
                if va {
                    if run.is_empty() {
                        add(&mut run, pt(t0));
                    }
                } else if !run.is_empty() {
                    // (the sky stepped up at the cell's edge)
                    add(&mut run, pt(t0));
                    end(&mut run, out);
                }
                if va != vb {
                    // (it crosses the sky in this cell)
                    add(&mut run, pt(t0 + (t1 - t0) * ((s - ya) / (yb - ya)).clamp(0.0, 1.0)));
                    if va {
                        end(&mut run, out);
                    }
                }
                t0 = t1;
            }
            if !run.is_empty() {
                add(&mut run, b);
            }
        }
        end(&mut run, out);
    }

    /// The row just drawn, now part of the sky.
    fn settle(&mut self) {
        if self.lo <= self.hi {
            for c in self.lo..=self.hi {
                self.high[c] = self.high[c].min(self.mine[c]);
                self.mine[c] = f32::INFINITY;
            }
        }
        self.lo = self.high.len();
        self.hi = 0;
    }
}
