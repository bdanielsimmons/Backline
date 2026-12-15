//! The status line: errors (said plainly), notes and toasts.

use super::*;

impl App {
    pub(crate) fn set_err(&mut self, e: String) {
        api::log(&format!("ERROR: {}", e));
        // no internet: say so plainly, not the network library's words (and keep trying until it is back)
        let raw = crate::api::no_internet(&e) && e.chars().any(|c| c.is_lowercase()) && !self.go_offline;
        if raw && self.auth == Auth::In && !self.offline && !self.net_down {
            let _ = self.tx.send(Msg::NoInternet);
        }
        let e = if raw { "NO INTERNET, AND THAT NEEDS IT. SONGS KEPT ON THIS COMPUTER STILL PLAY".to_string() } else { e };
        self.status = e;
        self.status_err = true;
    }

    pub(crate) fn set_note(&mut self, s: &str) {
        self.status = s.to_string();
        self.status_err = false;
    }

    /// A note that also shows for a moment over the library, where you are (for what you'd otherwise not see
    /// happen: a song put in a playlist).
    pub(crate) fn toast(&mut self, s: &str) {
        self.set_note(&s.to_uppercase());
        self.toast = Some((s.to_string(), self.ctx.input(|i| i.time)));
        self.ctx.request_repaint();
    }

    /// Each frame: the next link waiting (from your phone, or BACKLINE_SOC_ADD) added once nothing's being read in,
    /// as pasting it does: a post under SOCIAL (`like`: hearted once it's in), a YouTube video under YOUTUBE. Anything
    /// else is only written to the log.
    pub(crate) fn link_tick(&mut self) {
        if self.soc_busy || self.yt_busy {
            return;
        }
        let Some((link, like)) = self.link_line.pop_front() else { return };
        if let Some(url) = sources::social_link(&link).or_else(|| sources::social_unknown(&link)) {
            let k = sources::social_k(&url);
            self.soc_in[k as usize] = link;
            self.soc_like = like;
            self.apply(Action::AddSoc(k));
            // (not read in after all: yt-dlp missing, say)
            if !self.soc_busy {
                self.soc_like = false;
            }
        } else if sources::yt_video_id(&link).is_some() {
            self.yt_in = link;
            self.apply(Action::AddYt);
        } else {
            api::log(&format!("links: not a video's or a post's link: {:?}", link));
        }
        self.ctx.request_repaint();
    }
}
