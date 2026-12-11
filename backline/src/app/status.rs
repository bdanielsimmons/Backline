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
}
