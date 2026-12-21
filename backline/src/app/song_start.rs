//! What happens when a song starts: its tempo, beats, waveform and notes worked out in the background.

use super::*;

impl App {
    // ----------------------------------------------------------- track events
    /// A new track is about to start: restore its loop and tempo, reset per-track practice state.
    pub(crate) fn on_track_change(&mut self, t: &Track) {
        self.flush_practice();
        // equalizer AUTO: this song's own EQ, if one was kept (never for the tour's demo song)
        if self.eq_auto && !self.is_demo(t.id) {
            if let Some(g) = self.eq_songs.get(&t.id).copied() {
                self.eq_gains = g;
                self.eq_on = true;
                self.apply_eq();
            }
        }
        // a song with loops or bookmarks saved before songs were remembered: remember it now
        let marked = self.store.marks.get(&t.id).is_some_and(|l| !l.is_empty());
        if (self.store.sections.contains_key(&t.id) || marked || stems::is_split(t.id)) && !self.is_demo(t.id) {
            self.remember_song(t);
        }
        // a song starts without a loop: only one picked on the LOOPS page starts it looping, and the same song again
        // (on repeat) keeps the one it had - never a loop left on it some other time, while you're just listening
        // through a list
        let asked = self.loop_next.take().filter(|(id, _)| *id == t.id && !self.is_demo(t.id)).map(|(_, ab)| ab);
        match asked {
            Some((a, b)) => {
                self.loop_a = Some(a);
                self.loop_b = Some(b);
                self.loop_on = self.practice;
            }
            None if self.wave.0 == t.id => {}
            None => {
                self.loop_a = None;
                self.loop_b = None;
                self.loop_on = false;
            }
        }
        self.new_current_loop();
        // the lead sheet follows the player (unless LOCKED): the new song's tune, or its changes looked up
        if !self.chart_lock {
            self.chart_follow(t.id);
        }
        self.semis = 0;
        // a different song starts at its own speed (the same one again, as on repeat, keeps yours)
        if self.wave.0 != t.id {
            self.speed = 100;
        }
        self.stem_on = stems::ALL;
        // a new song shows whole
        self.wv_zoom = 1.0;
        self.wv_start = 0.0;
        self.passes = 0;
        self.pending_seek = None;
        self.sel_anchor = None;
        self.last_wraps = self.player.ctl.wraps();
        // the tempo you set for it, or its tune's, or the one Tidal gave or Backline heard
        self.bpm = self
            .store
            .bpm
            .get(&t.id)
            .copied()
            .or_else(|| self.store.tune_of(t.id).and_then(|i| self.tune_bpm(i)))
            .or_else(|| crate::meta::get(t.id).and_then(|m| m.bpm).map(u32::from))
            .unwrap_or(0);
        // (the same song again - repeat one, back to its start - keeps its outline: not worked out again)
        if self.wave.0 != t.id {
            self.wave = (t.id, None);
            self.wave_fine = (t.id, None);
        }
        self.sync_loop();
    }

    /// The audio was handed to the player.
    pub(crate) fn after_play(&mut self) {
        if let Some(t) = self.pending_seek.take() {
            self.player.send(Cmd::Seek(t));
        }
        self.last_wraps = self.player.ctl.wraps();
    }

    /// Tempo and key for a track Tidal told us nothing about: listened for once, then remembered.
    pub(crate) fn start_meta(&mut self, id: i64, bytes: &[u8]) {
        if !crate::meta::claim(id) {
            return;
        }
        let bytes = bytes.to_vec();
        self.bg(move |_| Msg::Meta(id, crate::meta::detect(id, bytes)));
    }

    /// The song's beat, worked out in the background as it starts (from the audio already here, streamed or not),
    /// so FIND BEAT answers at once for any song.
    pub(crate) fn start_beats(&mut self, id: i64, bytes: &[u8]) {
        if self.beat_known.contains_key(&id) || self.is_demo(id) {
            return;
        }
        let bytes = bytes.to_vec();
        self.bg(move |_| Msg::BeatsBg(id, band::detect_beats(bytes)));
    }

    /// Play sound track `k` of the song's file from here on (and every time it plays): the player takes it where it
    /// is, and the waveform and beat are worked out again from it.
    pub(crate) fn pick_sound(&mut self, id: i64, k: usize) {
        let Some((sid, fp, names, _)) = self.sound.clone() else { return };
        if sid != id || k >= names.len() {
            return;
        }
        crate::decode::set_pick(fp, k);
        self.sound = Some((sid, fp, names, k));
        self.dirty = true;
        self.set_note(&format!("PLAYING SOUND TRACK {}", k + 1));
        let bytes: Option<Vec<u8>> = self.playing_bytes(id).map(|b| (*b).clone()).or_else(|| match self.srcmap.get(&id) {
            Some(Src::File(p)) => crate::soundcopy::file_bytes_now(p),
            _ => cache::get(id),
        });
        let Some(bytes) = bytes else { return };
        if self.cur_track().is_some_and(|t| t.id == id) && !self.stopped {
            self.player.send(Cmd::Swap(bytes.clone(), self.pos(), self.paused));
        }
        let _ = std::fs::remove_file(wave_path(id));
        self.wave = (0, None);
        self.wave_fine = (0, None);
        self.start_wave(id, &bytes);
        self.beat_known.remove(&id);
        self.start_beats(id, &bytes);
    }

    pub(crate) fn start_wave(&mut self, id: i64, bytes: &[u8]) {
        if self.wave.0 == id && self.wave.1.is_some() && self.wave_fine.0 == id && self.wave_fine.1.is_some() {
            return;
        }
        self.wave = (id, None);
        self.wave_fine = (id, None);
        self.wave_tone.clear();
        // the envelope is kept on disk; the fine outline (for zooming in) is worked out again each time
        let mut cached = false;
        if let Ok(b) = std::fs::read(wave_path(id)) {
            if b.len() > 50 {
                self.wave = (id, Some(b));
                cached = true;
            }
        }
        let bytes = std::sync::Arc::new(bytes.to_vec());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // (and its sound tracks, for a video with more than one: the song's menu offers them)
            let _ = tx.send(Msg::SoundTracks(id, crate::decode::sound_tracks(bytes.clone())));
            let d = sources::wave_data_shared(bytes);
            if !cached {
                let w = d.as_ref().map(|d| d.0.clone());
                if let Some(w) = &w {
                    let p = wave_path(id);
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(&p, w);
                }
                let _ = tx.send(Msg::Wave(id, w));
            }
            if let Some((_, f, tone)) = d {
                let _ = tx.send(Msg::WaveFine(id, f, tone));
            }
            ctx.request_repaint();
        });
    }

    /// The note view for the song playing: from the stems switched on when it's split, else the whole song (read
    /// again in the background). Made once per song and set of stems.
    pub(crate) fn start_notes(&mut self, id: i64) {
        let split = stems::have_stems(id) && !self.is_demo(id);
        let on = self.stem_on;
        let mask = if split { on.iter().enumerate().fold(0u8, |m, (i, o)| m | ((*o as u8) << i)) } else { 0 };
        if self.notes.0 == id && self.notes.1 == mask && (self.notes_busy || self.notes.2.is_some()) {
            return;
        }
        // (tried already and couldn't: not again, every frame)
        if self.notes_tried == (id, mask) {
            return;
        }
        self.notes_tried = (id, mask);
        self.notes = (id, mask, None);
        self.notes_tex.clear();
        if split && mask == 0 {
            return;
        }
        self.notes_busy = true;
        let src = self.srcmap.get(&id).cloned();
        let have = self.playing_bytes(id);
        let (lossless, api, tx, ctx) = (self.prefer_lossless, self.api.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let m = if split {
                stems::load(id).ok().map(|s| crate::notes::from_stems(&s, on))
            } else {
                let bytes = match have {
                    Some(b) => Ok(b.to_vec()),
                    None => crate::fetch_audio(&api, id, lossless, false, src),
                };
                bytes.ok().and_then(crate::notes::from_bytes)
            };
            let _ = tx.send(Msg::Notes(id, mask, m));
            ctx.request_repaint();
        });
    }

    /// The song's file, selected in the file manager: a file of yours, or a Tidal song stored here.
    /// The playing song's names for the next cover painted (its drawn cover, when it has no picture).
    pub(crate) fn names_now(&self) {
        if let Some(t) = self.cur_track() {
            crate::cover_names(&t.title, &t.artist, &t.album);
        }
    }
}
