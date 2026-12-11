//! RECORD: recording yourself over the song, keeping or dropping a take, playing takes back.

use super::*;

impl App {
    /// RECORD: a take starts (the player keeps what it plays, the input comes in) or stops - then you alone and you
    /// over what played are written as WAVs under takes/, and added to the tune as recordings.
    pub(crate) fn rec_toggle(&mut self) {
        if self.rec_buf.is_none() {
            // the last take not listened to yet: ask first
            if self.rec_last.is_some_and(|l| !l.1) && !self.rec_ask {
                self.rec_ask = true;
                return;
            }
            self.rec_ask = false;
            crate::player::rec_start_heard();
            self.rec_buf = Some(crate::record::start(self.rec_dev.clone()));
            self.rec_t0 = Some(Instant::now());
            if self.rec_band && !self.band_on {
                if let Some(i) = (self.rec_tune as usize).checked_sub(1) {
                    self.chart_pick = Some(i);
                }
                self.band_start();
            }
            return;
        }
        crate::record::stop();
        let buf = self.rec_buf.take();
        let t0 = self.rec_t0.take().unwrap_or_else(Instant::now);
        let secs = t0.elapsed().as_secs_f64();
        let kept = crate::player::rec_take();
        if self.rec_band && self.band_on {
            self.band_stop();
        }
        let (rate, samples, started) = match buf.as_ref().map(|b| b.lock().unwrap_or_else(|e| e.into_inner())) {
            Some(b) => (b.rate, b.samples.clone(), b.started),
            None => (44100, Vec::new(), None),
        };
        api::log(&format!("take stopped: {:.1} s, {} samples in at {} Hz", secs, samples.len(), rate));
        if samples.len() < rate as usize / 2 {
            self.set_note("NOTHING RECORDED. CHECK THE INPUT");
            return;
        }
        let you = crate::record::resample(&samples, rate, 44100);
        let back = kept.map(|r| crate::tour::mix(&r, t0, secs)).unwrap_or_default();
        let offset = started.map(|s| (s.saturating_duration_since(t0).as_secs_f64() * 44100.0) as i64).unwrap_or(0);
        let mixed = crate::record::over(&you, &back, offset);
        // the files, named by when and what
        let tune_i = (self.rec_tune as usize).checked_sub(1).filter(|i| *i < self.store.tunes.len());
        let tune_name = tune_i.map(|i| self.store.tunes[i].name.clone()).unwrap_or_else(|| "Free play".to_string());
        let (y, mo, d, h, mi, _) = crate::store::now_local();
        let stamp = format!("{:04}-{:02}-{:02} {:02}{:02}", y, mo, d, h, mi);
        let dir = api::config_dir().join("takes");
        let _ = std::fs::create_dir_all(&dir);
        let safe: String = tune_name.chars().map(|c| if c.is_alphanumeric() || c == ' ' { c } else { '-' }).collect();
        let p_mix = dir.join(format!("{} {}.wav", stamp, safe));
        let p_you = dir.join(format!("{} {} (you alone).wav", stamp, safe));
        if let Err(e) = std::fs::write(&p_mix, crate::band::wav_of(&mixed, 44100, 2))
            .and_then(|_| std::fs::write(&p_you, crate::band::wav_of(&you, 44100, 1)))
        {
            self.set_note(&format!("COULDN'T SAVE THE TAKE: {}", e));
            return;
        }
        // kept on its own list (not among the tune's recordings)
        let path = p_mix.to_string_lossy().to_string();
        let id = store::hash_id(&format!("file:{}", path));
        self.store.takes.push(store::Take {
            id,
            path,
            dry: p_you.to_string_lossy().to_string(),
            tune: tune_i.map(|_| tune_name.clone()).unwrap_or_default(),
            stamp,
            secs: you.len() as f32 / 44100.0,
            tag: String::new(),
        });
        self.store_dirty = true;
        self.rec_last = Some((id, false));
        api::log(&format!("take kept: {}", p_mix.display()));
        self.set_note(&format!("TAKE SAVED: {}", tune_name.to_uppercase()));
    }

    /// The last take, kept or deleted, then the new take starts.
    pub(crate) fn rec_last(&mut self, keep: bool) {
        if let (false, Some((id, _))) = (keep, self.rec_last) {
            self.take_delete(id);
        }
        self.rec_last = None;
        self.rec_ask = false;
        self.rec_toggle();
    }

    /// A take and its two files, gone (the player lets go of it first if it is playing).
    pub(crate) fn take_delete(&mut self, id: i64) {
        let Some(i) = self.store.takes.iter().position(|t| t.id == id) else { return };
        let t = self.store.takes.remove(i);
        if self.cur_track().map(|c| c.id) == Some(id) {
            self.player.send(Cmd::Stop);
        }
        for p in [&t.path, &t.dry] {
            let _ = std::fs::remove_file(p);
        }
        self.take_ask = None;
        self.store_dirty = true;
    }

    /// A take played back, with the practice tools.
    pub(crate) fn take_play(&mut self, id: i64, dry: bool) {
        let Some(t) = self.store.takes.iter().find(|t| t.id == id).cloned() else { return };
        if let Some(l) = self.rec_last.as_mut().filter(|l| l.0 == id) {
            l.1 = true;
        }
        let v = t.version(dry);
        self.register(&v);
        self.play_saved(&v, None);
    }
}
