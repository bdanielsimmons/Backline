//! Splitting a song into its parts (stems): asking, the queue of splits, the mix of parts heard.

use super::*;

impl App {
    /// Play the mix of the stems that are switched on, from the same spot.
    /// A split asked for (`add`: guitar and piano taken out of a song split in four): started now, or put in line
    /// when one is going on (they run one after another: two at once would take as long, and slow the PC).
    pub(crate) fn stem_ask(&mut self, t: Track, add: bool) {
        let id = t.id;
        if self.is_demo(id) {
            self.set_note("NOT DURING THE TOUR");
        } else if !stems::tool_ready() && self.stem_busy != 1 {
            self.set_note("GET THE STEMS TOOL FIRST: PRACTICE > STEMS");
        } else if self.stem_job.as_ref().is_some_and(|j| j.0.id == id) {
            self.set_note("SPLITTING IT NOW");
        } else if self.stem_line.iter().any(|j| j.0.id == id) {
            self.set_note("IT'S IN THE SPLIT LINE ALREADY");
        } else if !add && stems::have_stems(id) {
            self.set_note("IT'S SPLIT ALREADY");
        } else if self.stem_busy != 0 {
            self.stem_line.push((t, add));
            let n = self.stem_line.len();
            self.set_note(&format!("IN THE SPLIT LINE: {} WAITING", n));
        } else {
            self.stem_start(t, add, false);
        }
    }

    /// A split started (`quiet`: the next in line, the note about the last one left showing).
    pub(crate) fn stem_start(&mut self, t: Track, add: bool, quiet: bool) {
        let id = t.id;
        self.stem_busy = 2;
        self.stem_job = Some((t.clone(), add));
        if add {
            if !quiet {
                self.set_note("TAKING GUITAR AND PIANO OUT OF OTHER. KEEP PRACTICING, IT TAKES A FEW MINUTES");
            }
            self.bg(move |_| {
                let r = stems::add_guitar_piano(id);
                api::log(&format!("stems: guitar and piano for {} -> {:?}", id, r));
                Msg::Stems(id, r)
            });
            return;
        }
        if !quiet {
            self.set_note("SPLITTING. KEEP PRACTICING, IT TAKES A FEW MINUTES");
        }
        // the stored copy, or (not stored: storing tracks is off, or it never finished) the track fetched again for
        // the split
        let src = self.srcmap.get(&id).cloned();
        let (lossless, api, six) = (self.prefer_lossless, self.api.clone(), stems::uses_six());
        self.bg(move |_| {
            api::log(&format!("stems: split {} asked for ({} parts)", id, if six { 6 } else { 4 }));
            let r = crate::fetch_audio(&api, id, lossless, false, src).and_then(|b| {
                api::log(&format!("stems: {} bytes of audio, splitting", b.len()));
                stems::separate(b, id, six)
            });
            api::log(&format!("stems: {} -> {:?}", id, r));
            Msg::Stems(id, r)
        });
    }

    /// The next song in the split line started, when nothing is splitting (one split meanwhile is passed over).
    pub(crate) fn stem_next(&mut self) {
        while self.stem_busy == 0 && !self.stem_line.is_empty() {
            let (t, add) = self.stem_line.remove(0);
            if add || !stems::have_stems(t.id) {
                self.stem_start(t, add, true);
            }
        }
    }

    pub(crate) fn apply_mix(&mut self, on: stems::On) {
        let Some(t) = self.cur_track() else { return };
        if self.stopped || self.buffering {
            self.set_note("PLAY THE TRACK FIRST");
            return;
        }
        if !stems::have_stems(t.id) || self.is_demo(t.id) {
            self.set_note("SPLIT THIS TRACK FIRST");
            return;
        }
        // the stems are read, mixed and let go: only the mix being played stays in memory
        match stems::load(t.id) {
            Ok(s) => {
                let on = stems::fit(on, s.data.len());
                let bytes = stems::mix_wav(&s, on);
                drop(s);
                self.player.send(Cmd::Swap(bytes, self.pos(), self.paused));
                self.stem_on = on;
            }
            Err(e) => self.set_err(format!("STEMS: {}", e)),
        }
    }
}
