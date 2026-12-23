//! What practice is counted: time practised per song for the diary, loops played, the speed trainer,
//! the last session to pick up again, the focus timer.

use super::*;
use crate::store::Last;

impl App {
    pub(crate) fn practice_label(&self) -> String {
        match self.cur_tune() {
            Some(i) => self.store.tunes[i].name.clone(),
            None => "Free practice".to_string(),
        }
    }

    // ------------------------------------------------- per-frame bookkeeping
    pub(crate) fn tick_practice(&mut self) {
        let dt = self.acc_at.elapsed().as_secs_f32().min(1.0);
        self.acc_at = Instant::now();
        let playing = self.cur.is_some() && !self.stopped && !self.paused && !self.buffering;
        // only real loop work counts: a loop that keeps going round - not practice mode left open, nor a loop
        // switched on that never comes back
        let w = self.player.ctl.wraps();
        if w > self.last_wraps && self.practice && playing {
            self.on_loops(w - self.last_wraps);
            self.last_wrap_at = Some(Instant::now());
        }
        let span = match (self.loop_a, self.loop_b) {
            (Some(a), Some(b)) if self.loop_on => Some((b - a).abs()),
            _ => None,
        };
        let repeating = span.is_some_and(|s| {
            self.last_wrap_at.is_some_and(|t| t.elapsed().as_secs_f32() < s * 100.0 / self.speed.max(25) as f32 + 3.0)
        });
        if self.practice && playing && repeating {
            self.acc += dt;
        }
        self.last_wraps = w;
        if self.acc >= 5.0 {
            self.flush_practice();
        }
        // (TAP TIMING and PLAY in the Progression Lab use the metronome's sound for their clicks meanwhile)
        self.lab_frame();
        if !self.lab_clicks {
            self.update_metro(playing);
        }
        self.pomo_tick();
        self.plan_tick();
        if playing && self.last_cap.elapsed() > Duration::from_secs(60) {
            self.capture_last();
        }
        // no internet: try Tidal again now and then, less often each time (never in offline mode)
        if self.net_down && !self.go_offline && self.net_try.elapsed() > Duration::from_secs(self.net_wait) {
            self.net_try = Instant::now();
            let (api, tx, ctx) = (self.api.clone(), self.tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let _ = match api.refresh_info() {
                    Ok(()) => tx.send(crate::Msg::LoggedIn),
                    Err(e) if crate::api::no_internet(&e) => tx.send(crate::Msg::NoInternet),
                    Err(e) => tx.send(crate::Msg::NeedLogin(e)),
                };
                ctx.request_repaint();
            });
        }
        if self.store_dirty && self.store_saved.elapsed() > Duration::from_secs(3) {
            self.store.save();
            self.store_dirty = false;
            self.store_saved = Instant::now();
            // something new may have come in: keep it too
            self.keep_sweep = true;
        }
        crate::KEEP_ON.store(self.keep_cache, std::sync::atomic::Ordering::Relaxed);
        if self.keep_sweep {
            self.keep_sweep = false;
            self.keep_everything();
        }
    }

    /// Move whole seconds of practice into today's diary.
    pub(crate) fn flush_practice(&mut self) {
        let secs = self.acc as u32;
        if secs == 0 {
            return;
        }
        // the tour's demo song is not practice
        if self.demo_playing() {
            self.acc = 0.0;
            return;
        }
        self.acc -= secs as f32;
        let label = self.practice_label();
        let song = self.cur_track();
        let lp = self.loop_now();
        let date = store::today_str();
        let d = self.store.day_mut(&date);
        *d.secs.entry(label).or_insert(0) += secs;
        // and on which song, so free practice still says what you worked on
        if let Some(t) = song.as_ref() {
            *d.songs.entry(t.id).or_insert(0) += secs;
        }
        // and on which loop of it
        if let Some(k) = lp {
            d.loop_time.entry(k).or_insert((0, 0)).0 += secs;
        }
        if let Some(t) = song {
            self.remember_song(&t);
        }
        self.store_dirty = true;
    }

    /// The loop being practised now (the song and its A-B), as a day keeps it; None when no loop is on. It is the
    /// current loop until it is cleared or another is picked: its ends moved, today's time on it goes with them
    /// (adjusting a loop doesn't make a new one).
    pub(crate) fn loop_now(&mut self) -> Option<String> {
        if !(self.practice && self.loop_on) {
            return None;
        }
        let (a, b) = self.loop_a.zip(self.loop_b)?;
        let k = store::loop_key(self.cur_track()?.id, a, b);
        if let Some(old) = self.loop_ident.clone().filter(|o| *o != k) {
            let same_song = old.split(':').next() == k.split(':').next();
            if same_song {
                self.store.day_mut(&store::today_str()).move_loop(&old, &k);
                self.store_dirty = true;
            }
        }
        self.loop_ident = Some(k.clone());
        Some(k)
    }

    /// A loop picked (or the song changed, or the loop cleared): a new current loop - one of the song's saved loops
    /// when its ends are one's, so editing it moves that saved loop too.
    pub(crate) fn new_current_loop(&mut self) {
        self.loop_ident = None;
        self.loop_saved = None;
        let Some(t) = self.cur_track() else { return };
        let Some((a, b)) = self.loop_a.zip(self.loop_b) else { return };
        if let Some(i) =
            self.store.sections.get(&t.id).and_then(|l| l.iter().position(|s| (s.a - a).abs() < 0.01 && (s.b - b).abs() < 0.01))
        {
            self.loop_saved = Some((t.id, i));
        }
    }

    pub(crate) fn on_loops(&mut self, n: u32) {
        if self.demo_playing() {
            return;
        }
        let date = store::today_str();
        let key = self.loop_now();
        let d = self.store.day_mut(&date);
        d.loops += n;
        if let Some(k) = key {
            d.loop_time.entry(k).or_insert((0, 0)).1 += n;
        }
        self.store_dirty = true;
        if self.trainer {
            self.passes += n;
            self.check_trainer();
        }
    }

    pub(crate) fn check_trainer(&mut self) {
        if self.passes < self.trainer_n {
            return;
        }
        self.passes = 0;
        if self.trainer_keys {
            // up a 4th each time, kept within half an octave either way; the cycle comes home after 12
            if self.keys_done == 0 {
                self.keys_home = self.semis;
            }
            self.keys_done += 1;
            if self.keys_done >= 12 {
                self.keys_done = 0;
                self.trainer = false;
                self.semis = self.keys_home;
                self.sync_loop();
                self.set_note("ALL 12 KEYS DONE. NICE WORK");
            } else {
                let mut s = self.semis + 500;
                if s > 600 {
                    s -= 1200;
                }
                self.semis = s;
                self.sync_loop();
                self.set_note(&format!("UP A 4TH: KEY {} OF 12", self.keys_done + 1));
            }
            return;
        }
        if self.speed < 100 {
            self.speed = (self.speed + self.trainer_step).min(100);
            self.sync_loop();
            if self.speed >= 100 {
                self.set_note("FULL SPEED. NICE WORK");
            } else {
                self.set_note(&format!("SPEED UP: {}%", self.speed));
            }
        }
    }

    /// UP A 4TH stopped part way (the trainer off, or FASTER picked): the song back in the key it started in.
    pub(crate) fn keys_home_again(&mut self) {
        if self.keys_done > 0 {
            self.semis = self.keys_home;
            self.sync_loop();
        }
        self.keys_done = 0;
    }

    pub(crate) fn capture_last(&mut self) {
        if self.stopped {
            return;
        }
        if let Some(t) = self.cur_track() {
            let v = self.version_of(&t);
            // (the same queue as last time: its songs as they were kept, not made again one by one)
            let qp = Arc::as_ptr(&self.queue) as usize;
            let queue: Vec<_> = match self.store.last.take() {
                Some(l) if self.last_q == qp && l.queue.len() == self.queue.len() => l.queue,
                _ => self.queue.iter().map(|q| self.version_of(q)).collect(),
            };
            self.last_q = qp;
            let index = self.cur.unwrap_or(0);
            self.store.last = Some(Last { version: v, pos: self.pos(), speed: self.speed, queue, index });
            self.store_dirty = true;
            self.last_cap = Instant::now();
        }
    }

    /// Focus -> rest -> wait for you. No sound: the window just flashes.
    pub(crate) fn pomo_tick(&mut self) {
        let Some(end) = self.pomo_end else { return };
        if Instant::now() < end {
            return;
        }
        self.pomo_flash = Some(Instant::now());
        self.dirty = true;
        if self.pomo_sound {
            self.player.send(Cmd::Chime(self.chime_vol));
        }
        self.ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        if self.pomo == 1 {
            let date = store::today_str();
            self.store.day_mut(&date).pomos += 1;
            self.store_dirty = true;
            if self.cur.is_some() && !self.stopped && !self.paused {
                self.apply(Action::PauseBtn);
            }
            if self.pomo_n >= self.pomo_cycles {
                self.pomo = 0;
                self.pomo_end = None;
                self.set_note(&format!("ALL {} FOCUS BLOCKS DONE. GOOD WORK", self.pomo_cycles));
            } else {
                self.pomo = 2;
                self.pomo_end = Some(Instant::now() + Duration::from_secs(self.pomo_break as u64 * 60));
                self.set_note(&format!("BREAK: {} MIN. STRETCH AND HAVE SOME WATER", self.pomo_break));
            }
        } else {
            self.pomo = 3;
            self.pomo_end = None;
            self.set_note(&format!("BREAK OVER. START FOCUS {} OF {} WHEN READY", self.pomo_n + 1, self.pomo_cycles));
        }
    }
}
