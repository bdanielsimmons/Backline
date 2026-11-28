//! The iPhone's in-app yt-dlp (src/pyrun.rs) tried on the PC with the computer's Python: BACKLINE_HOME=<folder>.
fn main() {
    #[cfg(windows)]
    backline_phone::pyrun_check();
}
