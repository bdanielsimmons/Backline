#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]
#![recursion_limit = "512"]

// Folders: audio/ = playback and sound analysis, data/ = Tidal, files, library and updates, ui/ = everything drawn.
// The modules keep flat names (crate::player, crate::views...) so the folders are purely for reading.
// app/ = what the app does, nothing drawn: its state (state.rs, `App`), the frame (frame.rs, `update`), what you
// ask for (actions.rs, `Action`), what comes back from the background (messages.rs, `Msg`), playing and the queue
// (playback.rs), and one file a topic for the rest. Here: the module list, the small enums everything speaks in
// (`Sec`, `Side`, `Tab`...) and `main`. docs/ARCHITECTURE.md maps the rest.

#[path = "app/actions.rs"]
mod actions;
#[path = "app/band_ops.rs"]
mod band_ops;
#[path = "app/controls.rs"]
mod controls;
#[path = "app/export.rs"]
mod export;
#[path = "app/files.rs"]
mod files;
#[path = "app/keep.rs"]
mod keep;
#[path = "app/practice_log.rs"]
mod practice_log;
#[path = "app/resume.rs"]
mod resume;
#[path = "app/frame.rs"]
mod frame;
#[path = "app/library_load.rs"]
mod library_load;
#[path = "app/playback.rs"]
mod playback;
#[path = "app/status.rs"]
mod status;
#[path = "app/viz_feed.rs"]
mod viz_feed;
#[path = "app/song_start.rs"]
mod song_start;
#[path = "app/state.rs"]
mod state;
#[path = "app/stem_ops.rs"]
mod stem_ops;
#[path = "app/takes.rs"]
mod takes;
#[path = "app/tune_ops.rs"]
mod tune_ops;
#[path = "app/shared_ops.rs"]
mod shared_ops;
#[path = "app/messages.rs"]
mod messages;
#[path = "app/settings.rs"]
mod settings;
#[path = "app/test_hooks.rs"]
mod test_hooks;

#[path = "audio/band.rs"]
mod band;
#[path = "audio/beats.rs"]
mod beats;
#[path = "audio/metro.rs"]
mod metro;
#[path = "audio/decode.rs"]
mod decode;
#[path = "audio/encode.rs"]
mod encode;
#[path = "audio/m4a.rs"]
mod m4a;
#[path = "audio/soundcopy.rs"]
mod soundcopy;
#[path = "data/dropbox.rs"]
mod dropbox;
#[path = "ui/dropbox_ui.rs"]
mod dropbox_ui;
#[path = "audio/intro.rs"]
mod intro;
#[path = "audio/media.rs"]
mod media;
#[path = "audio/notes.rs"]
mod notes;
#[path = "audio/player.rs"]
mod player;
#[path = "audio/record.rs"]
mod record;
#[path = "audio/stems.rs"]
mod stems;
#[path = "audio/pitch.rs"]
mod pitch;
#[path = "audio/tuner.rs"]
mod tuner;
#[path = "audio/esp_sound.rs"]
mod esp_sound;
#[path = "audio/tour_song.rs"]
mod tour_song;
#[path = "audio/tuning.rs"]
mod tuning;

#[path = "data/api.rs"]
mod api;
#[path = "data/cache.rs"]
mod cache;
#[path = "data/canon.rs"]
mod canon;
#[path = "data/crashes.rs"]
mod crashes;
#[path = "data/chord_book.rs"]
mod chord_book;
#[path = "data/study.rs"]
mod study;
#[path = "data/chart.rs"]
mod chart;
#[path = "data/music_app.rs"]
mod music_app;
#[path = "data/genskin.rs"]
mod genskin;
#[path = "data/lines.rs"]
mod lines;
#[path = "data/instrument.rs"]
mod instrument;
#[path = "data/lyrics_known.rs"]
mod lyrics_known;
#[path = "data/meta.rs"]
mod meta;
#[path = "data/pack.rs"]
mod pack;
#[path = "data/links.rs"]
mod links;
#[path = "data/playlist_link.rs"]
mod playlist_link;
#[path = "data/search.rs"]
mod search;
#[path = "data/sources.rs"]
mod sources;
#[path = "data/rng.rs"]
mod rng;
#[path = "data/chosen.rs"]
mod chosen;
#[path = "data/store.rs"]
mod store;
#[path = "data/sync.rs"]
mod sync;
#[path = "data/relay.rs"]
mod relay;
#[path = "data/shared.rs"]
mod shared;
#[path = "data/theory.rs"]
mod theory;
#[path = "data/update.rs"]
mod update;
#[path = "data/winamp.rs"]
mod winamp;

#[path = "ui/frame_win.rs"]
mod frame_win;
#[path = "ui/fretboard.rs"]
mod fretboard;
#[path = "ui/widgets.rs"]
mod widgets;
#[path = "ui/winamp_draw.rs"]
mod winamp_draw;
#[allow(unused_imports)]
pub(crate) use widgets::*;
#[path = "ui/album_view.rs"]
mod album_view;
#[path = "ui/hw_amp.rs"]
mod hw_amp;
#[path = "ui/hw_deck.rs"]
mod hw_deck;
#[path = "ui/studio.rs"]
mod studio;
#[path = "ui/studio_app.rs"]
mod studio_app;
#[path = "ui/app_look.rs"]
mod app_look;
#[path = "ui/arpeggios.rs"]
mod arpeggios;
#[path = "ui/atonal.rs"]
mod atonal;
#[path = "ui/atonal_core.rs"]
mod atonal_core;
#[path = "ui/chrome.rs"]
mod chrome;
#[path = "ui/chords.rs"]
mod chords;
#[path = "ui/clusters.rs"]
mod clusters;
#[path = "ui/chord_book.rs"]
mod chord_book_ui;
#[path = "ui/credits.rs"]
mod credits;
#[path = "ui/peer_files.rs"]
mod peer_files;
#[path = "ui/yt_browse.rs"]
mod yt_browse;
#[path = "ui/new_playlist.rs"]
mod new_playlist;
#[path = "ui/ear.rs"]
mod ear;
#[path = "ui/neck_notes.rs"]
mod neck_notes;
#[path = "ui/esp_core.rs"]
mod esp_core;
#[path = "ui/esp_draw.rs"]
mod esp_draw;
#[path = "ui/esperanto.rs"]
mod esperanto;
#[path = "ui/font.rs"]
mod font;
#[path = "data/gp.rs"]
#[allow(dead_code)]
mod gp;
#[path = "ui/harmony.rs"]
mod harmony;
#[path = "ui/lab.rs"]
mod lab;
#[path = "ui/help.rs"]
mod help;
#[path = "ui/history.rs"]
mod history;
#[path = "ui/icons.rs"]
mod icons;
#[path = "ui/images.rs"]
mod images;
#[path = "ui/cover_pick.rs"]
mod cover_pick;
#[path = "ui/improv.rs"]
mod improv;
#[path = "ui/layout.rs"]
mod layout;
#[path = "ui/library_win.rs"]
mod library_win;
#[path = "ui/lines.rs"]
mod lines_ui;
#[path = "ui/styles.rs"]
mod styles;
#[path = "ui/looks.rs"]
mod looks;
#[cfg(target_os = "macos")]
#[path = "ui/macmenu.rs"]
mod macmenu;
#[path = "ui/melodies.rs"]
mod melodies;
#[path = "ui/music_data.rs"]
mod music_data;
#[path = "ui/onscreen.rs"]
mod onscreen;
#[path = "ui/palette.rs"]
mod palette;
#[path = "ui/plan.rs"]
mod plan;
#[path = "ui/player_win.rs"]
mod player_win;
#[path = "ui/popout.rs"]
mod popout;
#[path = "ui/prefs.rs"]
mod prefs;
#[path = "ui/reading.rs"]
mod reading;
#[path = "ui/record.rs"]
mod record_ui;
#[path = "ui/routine.rs"]
mod routine;
#[path = "ui/si_core.rs"]
mod si_core;
#[path = "ui/tp_core.rs"]
mod tp_core;
#[path = "ui/notes_fmt.rs"]
mod notes_fmt;
#[path = "ui/pairs.rs"]
mod pairs;
#[path = "ui/skin.rs"]
mod skin;
#[path = "ui/staff.rs"]
mod staff;
#[path = "ui/tools.rs"]
mod tools;
#[path = "ui/tracks.rs"]
mod tracks;
#[path = "ui/tour.rs"]
mod tour;
#[path = "data/transcription.rs"]
mod transcription;
#[path = "ui/triad_core.rs"]
mod triad_core;
#[path = "ui/triads.rs"]
mod triads;
#[path = "ui/vicon.rs"]
mod vicon;
#[path = "ui/views.rs"]
mod views;
#[path = "ui/visuals.rs"]
mod visuals;
#[path = "ui/retro.rs"]
mod retro;
#[path = "ui/vis_browse.rs"]
mod vis_browse;
#[path = "ui/terrain.rs"]
mod terrain;
#[path = "ui/spec3d.rs"]
mod spec3d;
#[path = "ui/wave.rs"]
mod wave;
#[path = "ui/viz.rs"]
mod viz;
#[path = "ui/winamp_ui.rs"]
mod winamp_ui;

use api::{cover_url, Api, Card, GoTo, Kind, Page, Track};
use eframe::egui::{self, Align, Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use font::{ptext, ptext_fit, spx, text_w, thick, wrap};
use icons::*;
use app_look::*;
use chrome::*;
use images::*;
use looks::{ambient_worn, backline_look, custom_worn};
use settings::*;
use test_hooks::*;
use search::*;
use tracks::*;
use player::{Cmd, Player};
use skin::*;
use sources::Src;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use viz::viz_draw;
use winamp_ui::skin_menu;
use actions::Action;
use controls::*;
use frame::*;
use messages::Msg;
use playback::*;
use state::*;
use viz_feed::*;
use export::*;
use files::*;
use keep::*;
use tune_ops::*;

/// `clamp` that can't crash: std's panics when the low end comes out above the high end (a rounding hair when both
/// ends are worked out, as a layout's are; an empty list's "len - 1"). Here the high end wins then. Use it whenever
/// an end isn't a fixed number.
pub(crate) trait Within: Sized {
    fn within(self, lo: Self, hi: Self) -> Self;
}

macro_rules! within_ord {
    ($($t:ty),*) => {$(
        impl Within for $t {
            fn within(self, lo: $t, hi: $t) -> $t {
                self.max(lo).min(hi)
            }
        }
    )*};
}
within_ord!(f32, f64, i16, i32, i64, u8, u16, u32, u64, usize);

const EQ_PRESETS: [(&str, [f32; 10]); 4] = [
    ("FLAT", [0.0; 10]),
    ("BASS", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("TREBLE", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0]),
    ("ROCK", [4.0, 3.0, 2.0, 0.0, -1.0, -1.0, 1.0, 3.0, 4.0, 5.0]),
];

/// Shown in the player and the log so you can tell which build you are running.
fn version() -> &'static str {
    if practice_tools() {
        "v9 STUDIO"
    } else {
        "v9"
    }
}
/// SIMPLE (in PREFERENCES): just the player, the practice tools (files, tunes, diary, loops, timer) hidden. Nothing
/// is deleted, so turning it off brings them back as they were. A copy built with `--no-default-features` (the old
/// simple edition) starts with it on, and keeps it on through every update after.
pub(crate) static SIMPLE: AtomicBool = AtomicBool::new(!cfg!(feature = "practice"));
/// The practice tools are showing (SIMPLE is off).
pub(crate) fn practice_tools() -> bool {
    !SIMPLE.load(Ordering::Relaxed)
}

/// Points in the waveform visualizer.
const WAVE_N: usize = 128;

const ROW_H: f32 = 24.0;
/// The space between things on a page, a skin worn (the rows of a table stay flush).
const GAP: f32 = 8.0;
const HEAD_H: f32 = 18.0;

/// A page of Backline's own, shown over the library (one at a time; going anywhere in the library leaves it).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    /// BACKLINE: skins and settings
    Backline,
    /// the Winamp skins
    Skins,
    /// the log
    Log,
}

/// Which list the library shows.
#[derive(PartialEq, Clone, Copy, Debug)]
enum Sec {
    Tidal,
    Files,
    Yt,
    /// SOCIAL > INSTAGRAM: Instagram reels and posts (kept with the YouTube clips, shown apart)
    Insta,
    /// SOCIAL > TIKTOK: TikTok videos (the same)
    Tiktok,
    /// SOCIAL > FACEBOOK: Facebook videos and reels (the same)
    Facebook,
    Sc,
    Tunes,
    Diary,
    Loops,
    Reading,
    Chords,
    Lines,
    Lists,
    /// MY TRACKS: every song you liked, from every source
    Mine,
    /// CHORD MELODIES: transcriptions (SONGS) and the moves in them (MOVES)
    Melodies,
    /// EAR: ear training drills
    Ear,
    /// CHART: the lead sheet (the tune open, or the song playing) and the band, a page of its own
    Chart,
}

impl Sec {
    /// A PRACTICE page (the rest are music: the sources and your lists).
    pub(crate) fn practice(self) -> bool {
        matches!(
            self,
            Sec::Tunes | Sec::Diary | Sec::Loops | Sec::Reading | Sec::Chords | Sec::Lines | Sec::Melodies | Sec::Ear | Sec::Chart
        )
    }

    /// SOCIAL's tabs, in order (`soc_k`: 0 Instagram, 1 TikTok, 2 Facebook, as `sources::social_k` says a link's).
    pub(crate) const SOCIAL: [Sec; 3] = [Sec::Insta, Sec::Tiktok, Sec::Facebook];

    /// Which of SOCIAL's tabs this page is, if one.
    pub(crate) fn soc_k(self) -> Option<u8> {
        Sec::SOCIAL.iter().position(|s| *s == self).map(|k| k as u8)
    }
}

/// The sources Backline plays from: (key, name). A song's source is "tidal" for Tidal, otherwise its kind
/// ("file", "sc", "yt"; an Instagram, TikTok or Facebook clip, kept as "yt", is "ig" / "tt" / "fb": `tracks::ext_kind`).
/// Adding a source is one more line here.
pub(crate) const SOURCES: [(&str, &str); 8] = [
    ("tidal", "TIDAL"),
    ("file", "FILES"),
    ("dbx", "DROPBOX"),
    ("sc", "SOUNDCLOUD"),
    ("yt", "YOUTUBE"),
    ("ig", "INSTAGRAM"),
    ("tt", "TIKTOK"),
    ("fb", "FACEBOOK"),
];

/// Which text field has the keyboard (0 = none), where its caret is, and where a selection starts (it runs from
/// there to the caret).
#[derive(Default)]
struct Ed {
    id: u32,
    cur: usize,
    anchor: Option<usize>,
    /// picked from the box's right-click menu (cut, copy, paste): done as if typed, the next frame
    menu: Option<egui::Event>,
    /// a notes box whose tools (or tag suggestions) were under the pointer last frame: a press on them leaves it being
    /// written in; and this frame's, set while they're drawn
    hold: u32,
    hold_next: u32,
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Tracks,
    /// what you played lately in Backline (cached songs too, which Tidal never hears about)
    Recent,
    Lists,
    Albums,
    Artists,
}

#[derive(PartialEq, Clone, Copy)]
enum Auth {
    LoggedOut,
    LoggingIn,
    In,
}

#[derive(PartialEq, Clone, Copy)]
enum Repeat {
    Off,
    All,
    One,
}

#[derive(PartialEq, Clone, Copy)]
enum RowState {
    Normal,
    Playing,
    Played,
}

/// A count with commas between the thousands: 5,428.
pub(crate) fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The calls that led to a panic, Backline's and egui's only, nearest first ("ui::layout::Layout::place
/// (ui\layout.rs:325)"), from a backtrace's text. Empty from a build without line tables (the released ones): its
/// frames have no names.
fn panic_trail(bt: &str) -> Vec<String> {
    let mut frames: Vec<(String, String)> = Vec::new();
    for l in bt.lines().map(str::trim) {
        if let Some(at) = l.strip_prefix("at ") {
            if let Some(f) = frames.last_mut() {
                if f.1.is_empty() {
                    let short = at.rsplit_once("\\src\\").or_else(|| at.rsplit_once("/src/")).map_or(at, |(_, s)| s);
                    f.1 = short.to_string();
                }
            }
        } else if let Some((n, name)) = l.split_once(": ") {
            if n.chars().all(|c| c.is_ascii_digit()) {
                frames.push((name.to_string(), String::new()));
            }
        }
    }
    let ours = |s: &str| {
        let s = s.trim_start_matches('<');
        s.starts_with("backline::") || s.starts_with("egui::") || s.starts_with("emath::")
    };
    frames
        .into_iter()
        .filter(|(name, _)| ours(name))
        .take(12)
        .map(|(name, at)| {
            let name = name.strip_prefix("backline::").unwrap_or(&name).to_string();
            if at.is_empty() {
                name
            } else {
                format!("{} ({})", name, at)
            }
        })
        .collect()
}

#[cfg(test)]
mod crash_guard_tests {
    use super::*;

    #[test]
    fn within_never_panics() {
        // the crash of 2026-11-19: both ends worked out, the low one a hair above the high one
        assert_eq!(87.0f32.within(87.912155, 87.91211), 87.91211);
        assert_eq!(5.0f32.within(0.0, 10.0), 5.0);
        assert_eq!(f32::NAN.within(0.0, 1.0), 0.0);
        assert_eq!(3usize.within(1, 0), 0);
        assert_eq!((-3i32).within(0, -1), -1);
    }

    #[test]
    fn trail_keeps_backlines_calls() {
        let bt = "   0: std::backtrace::Backtrace::create\n             at /rustc/x/library\\std\\src\\backtrace.rs:331\n  14: backline::layout::Layout::place\n             at C:\\Users\\x\\backline\\src\\ui\\layout.rs:325\n  15: <backline::App as eframe::epi::App>::update\n  16: egui::context::Context::run\n             at C:\\x\\egui-0.29.1\\src\\context.rs:800\n  17: <unknown>\n";
        assert_eq!(
            panic_trail(bt),
            vec![
                "layout::Layout::place (ui\\layout.rs:325)",
                "<backline::App as eframe::epi::App>::update",
                "egui::context::Context::run (context.rs:800)"
            ]
        );
        assert!(panic_trail("   0: <unknown>\n   1: <unknown>\n").is_empty());
    }
}

fn main() -> eframe::Result<()> {
    std::panic::set_hook(Box::new(|info| {
        let loc = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "?".to_string()
        };
        crate::api::log(&format!("PANIC at {}: {}", loc, msg));
        for l in panic_trail(&std::backtrace::Backtrace::force_capture().to_string()) {
            crate::api::log(&format!("  from {}", l));
        }
    }));
    // an update downloaded last time is installed before anything opens
    if update::apply_staged_at_start() {
        return Ok(());
    }
    // crashes Windows saw since the last look (ones the log above can't hear of), into the log
    crashes::note_new();
    // opened in the background (BACKLINE_QUIET=1, as when a new build is put in while you're busy): behind your other
    // windows, never taking the keyboard (and not handed on to programs this one starts)
    let quiet = std::env::var_os("BACKLINE_QUIET").is_some_and(|v| !v.is_empty());
    // (a swap's start, or an update's: back on the page you were on, the song going on: app/resume.rs)
    if quiet || std::env::var_os("BACKLINE_RESUME").is_some() {
        std::env::remove_var("BACKLINE_RESUME");
        resume::RESTART.store(true, Ordering::Relaxed);
    }
    if quiet {
        std::env::remove_var("BACKLINE_QUIET");
        frame_win::quiet_start();
        crate::api::log("start: in the background (behind your windows, the keyboard left where it was)");
    }
    let mut viewport =
        egui::ViewportBuilder::default().with_title("Backline").with_icon(Arc::new(app_icon())).with_min_inner_size(min_inner());
    // its size: 1280 x 820, or less on a screen without the room (a laptop's, scaled up), in the middle of it then so
    // nothing at its bottom (the tour's card, the player) is past the edge
    let size = Vec2::new(1280.0, 820.0);
    match frame_win::work_area() {
        Some(wa) if size.x > wa.width() - SCREEN_KEEP.x || size.y > wa.height() - SCREEN_KEEP.y => {
            let size = size.min(wa.size() - SCREEN_KEEP);
            viewport = viewport.with_inner_size(size).with_position(wa.min + (wa.size() - size - Vec2::new(0.0, SCREEN_KEEP.y)) / 2.0);
            crate::api::log(&format!("start: a small screen ({:.0}x{:.0}): the window opens at {:.0}x{:.0}", wa.width(), wa.height(), size.x, size.y));
        }
        _ => viewport = viewport.with_inner_size(size),
    }
    // recording a demo: a fixed size, away to the side, never taking the keyboard from what you are doing
    if tour::demo_kind().is_some() {
        viewport = viewport
            .with_inner_size([1600.0, 900.0])
            .with_resizable(false)
            .with_position([-1700.0, 40.0])
            .with_active(false)
            .with_taskbar(false);
    } else if hidden_test_copy() {
        // a test copy (a test profile): out of sight, never in front of what you are doing or taking the keyboard
        // (far to the left of every screen: just to the left of one can be on a second screen there)
        // (BACKLINE_SIZE=WxH: its size, for pictures of a set size)
        viewport = viewport.with_position([-12000.0, 40.0]).with_active(false).with_taskbar(false);
        let size = std::env::var("BACKLINE_SIZE").ok().and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])
        });
        if let Some(sz) = size {
            viewport = viewport.with_inner_size(sz).with_min_inner_size(sz).with_resizable(false);
        }
    } else if quiet {
        viewport = viewport.with_active(false);
    }
    // a skin worn last time (Windows): the window opens without the system title bar, so it never shows and then
    // goes (the skin's own bars are the app's; "gen:0" is Backline's plain look, which keeps the system's)
    if cfg!(windows) {
        let st: serde_json::Value = std::fs::read_to_string(crate::api::config_dir().join("settings.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if st["winamp"][0].as_str() != Some("gen:0") {
            viewport = viewport.with_decorations(false);
        }
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    crate::api::log(&format!("start: build {}", update::version_text()));
    // the graphics can turn the window down for a moment (a laptop woken in the middle of a restart for an update:
    // the driver isn't up yet), so try again a few times, a couple of seconds apart, before saying so; only while
    // Backline itself hasn't started (tried by failing the first two on purpose: the third opened and ran)
    static STARTED: AtomicBool = AtomicBool::new(false);
    const TRIES: u32 = 6;
    let mut tried = 1;
    let r = loop {
        let r = eframe::run_native(
            "Backline",
            options.clone(),
            Box::new(|cc| {
                STARTED.store(true, Ordering::Relaxed);
                Ok(Box::new(App::new(cc)))
            }),
        );
        match &r {
            Err(e) if tried < TRIES && !STARTED.load(Ordering::Relaxed) => {
                crate::api::log(&format!("start: the window could not open (try {} of {}), trying again: {}", tried, TRIES, e));
                tried += 1;
                std::thread::sleep(Duration::from_secs(2));
            }
            _ => break r,
        }
    };
    // the window couldn't open (graphics, often after sleep or a driver update): say so, don't just vanish
    if let Err(e) = &r {
        crate::api::log(&format!("start: the window could not open: {}", e));
        rfd::MessageDialog::new()
            .set_title("Backline")
            .set_level(rfd::MessageLevel::Error)
            .set_description(format!(
                "Backline couldn't open its window.\n\n{}\n\nTry again in a moment. If it keeps happening, restarting the computer or updating the graphics driver usually fixes it. Details are in log.txt in %APPDATA%\\backline.",
                e
            ))
            .show();
    }
    // the stems runtime on a Mac crashes while the program winds down ("quit unexpectedly"), after everything is
    // saved: once it has been used, leave without that wind-down
    #[cfg(target_os = "macos")]
    if stems::LOADED.load(Ordering::Relaxed) {
        extern "C" {
            fn _exit(code: i32) -> !;
        }
        unsafe { _exit(if r.is_ok() { 0 } else { 1 }) }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tune_typed_short_finds_its_proper_title() {
        let found = [
            "Incompatibilidade de Gênios",
            "João Bosco & Aldir Blanc - Incompatibilidade de Gênios",
            "Incompatibilidade de Gênios (Ao Vivo)",
            "Incompatibilidade De Genios",
            "O Bêbado e a Equilibrista",
        ];
        let known: Vec<&str> = canon::SESSION_TUNES.iter().flat_map(|k| k.1.iter().map(|t| t.0)).collect();
        // short, or without its accents: the name the recordings go by
        for typed in ["Incompatibilidade de", "incompatibilidade de genios", "Incompatibilidad de Genios"] {
            assert_eq!(likely_title(typed, &found, &known).as_deref(), Some("Incompatibilidade de Gênios"), "{}", typed);
        }
        // already right (capitals aside): nothing to suggest
        assert_eq!(likely_title("Incompatibilidade de Gênios", &found, &known), None);
        assert_eq!(likely_title("incompatibilidade de gênios", &found, &known), None);
        // nothing like it
        assert_eq!(likely_title("Stablemates", &found, &[]), None);
        // offline: the known tunes alone
        assert_eq!(likely_title("Autum Leaves", &[], &known).as_deref(), Some("Autumn Leaves"));
        assert_eq!(likely_title("Stella by", &[], &known).as_deref(), Some("Stella by Starlight"));
    }

    #[test]
    fn library_filter_forgives() {
        let monk = ["Monk's Dream (Take 8)", "Thelonious Monk", "Monk's Dream"];
        assert!(matches_filter("monk dream", &monk));
        assert!(matches_filter("monks", &monk));
        assert!(matches_filter("thelonius", &monk), "a missing letter");
        assert!(matches_filter("dreem", &monk), "a typo");
        assert!(matches_filter("theloni", &monk), "the start of a word");
        assert!(matches_filter("shoga", &["Shōga", "Pat Metheny", "Moondial"]), "accents aside");
        assert!(!matches_filter("coltrane", &monk));
        assert!(!matches_filter("dog", &monk), "short words must be right");
        // the closest first: as typed, before a typo
        assert!(filter_score("monk", &monk) < filter_score("monc", &monk));
    }

    fn track(id: i64) -> Track {
        Track { id, title: format!("t{}", id), ..Default::default() }
    }

    #[test]
    fn times() {
        assert_eq!(fmt_time(0.0), "0:00");
        assert_eq!(fmt_time(83.9), "1:23");
        assert_eq!(fmt_time(-5.0), "0:00");
        assert_eq!(fmt_t(83.44), "1:23.4");
        assert_eq!(fmt_t(5.0), "0:05.0");
        assert_eq!(fmt_t(59.96), "1:00.0", "tenths round up into the next minute");
        assert_eq!(fmt_t(-1.0), "0:00.0");
        assert_eq!(fmt_long(59.0), "0:59");
        assert_eq!(fmt_long(3725.0), "1:02:05");
        // what fmt_t shows, the loop-time box reads back
        for s in [0.0, 1.5, 59.9, 83.4, 600.1] {
            assert!((crate::parse_time(&fmt_t(s)).unwrap() - s).abs() < 0.051, "{}", s);
        }
    }

    #[test]
    fn shuffle_keeps_the_chosen_track_first() {
        let list: Vec<Track> = (1..=20).map(track).collect();
        for first in [0, 7, 19, 99] {
            let s = shuffled_from(&list, first);
            assert_eq!(s.len(), 20);
            assert_eq!(s[0].id, list[first.min(19)].id);
            let mut ids: Vec<i64> = s.iter().map(|t| t.id).collect();
            ids.sort();
            assert_eq!(ids, (1..=20).collect::<Vec<_>>(), "every track exactly once");
        }
        assert!(shuffled_from(&[], 0).is_empty());
    }

    #[test]
    fn lcd_digits() {
        // segments a-g; an 8 lights them all, a 1 only the right side
        assert_eq!(seg_mask(8), [1; 7]);
        assert_eq!(seg_mask(1), [0, 1, 1, 0, 0, 0, 0]);
        let lit: Vec<usize> = (0..10).map(|d| seg_mask(d).iter().filter(|&&s| s == 1).count()).collect();
        assert_eq!(lit, vec![6, 2, 5, 5, 4, 5, 6, 3, 7, 6]);
    }

    #[test]
    fn tone_strength() {
        let rate = 8000.0;
        let x: Vec<f32> = (0..4000).map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate).sin()).collect();
        assert!((goertzel(&x, 440.0, rate) - 1.0).abs() < 0.05, "a full-scale 440 Hz tone reads about 1");
        assert!(goertzel(&x, 1000.0, rate) < 0.05, "and nothing at 1 kHz");
    }

    #[test]
    fn control_click_opens_the_right_click_menu() {
        let ev = |pressed: bool, ctrl: bool, cmd: bool| egui::Event::PointerButton {
            pos: Pos2::ZERO,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers { ctrl, mac_cmd: cmd, command: cmd, ..Default::default() },
        };
        let button = |e: &egui::Event| match e {
            egui::Event::PointerButton { button, .. } => *button,
            _ => unreachable!(),
        };
        let mut held = false;
        // a Control-click, let go after Control is: both ends on the right button
        let mut evs = vec![ev(true, true, false), ev(false, false, false)];
        ctrl_click_is_right_click(&mut evs, &mut held);
        assert_eq!(evs.iter().map(button).collect::<Vec<_>>(), [egui::PointerButton::Secondary; 2]);
        assert!(!held);
        // a plain click, and a Command-click, stay clicks
        let mut evs = vec![ev(true, false, false), ev(false, false, false), ev(true, true, true), ev(false, true, true)];
        ctrl_click_is_right_click(&mut evs, &mut held);
        assert!(evs.iter().all(|e| button(e) == egui::PointerButton::Primary));
        // the press in one frame, the release in the next
        let mut a = vec![ev(true, true, false)];
        ctrl_click_is_right_click(&mut a, &mut held);
        let mut b = vec![ev(false, false, false)];
        ctrl_click_is_right_click(&mut b, &mut held);
        assert_eq!(button(&b[0]), egui::PointerButton::Secondary);
    }

    #[test]
    fn how_long_ago() {
        let now = 1_000_000_000u64;
        assert_eq!(ago_text(now - 20, now), "just now");
        assert_eq!(ago_text(now - 60, now), "1 min ago");
        assert_eq!(ago_text(now - 150, now), "2 mins ago");
        assert_eq!(ago_text(now - 3600, now), "1 hr ago");
        assert_eq!(ago_text(now - 6 * 3600 + 5, now), "5 hrs ago");
        assert_eq!(ago_text(now - 2 * 86400, now), "2 days ago");
    }

    #[test]
    fn songs_liked_elsewhere_come_in_without_a_reload() {
        let songs = |ids: &[i64]| ids.iter().map(|&i| track(i)).collect::<Vec<_>>();
        let ids = |v: &[Track]| v.iter().map(|t| t.id).collect::<Vec<_>>();
        // the library, newest first (the look sees the newest two)
        let old = songs(&[5, 4, 3, 2, 1]);
        // nothing new
        let (v, n) = liked_top(&old, 5, &songs(&[5, 4]), 5).unwrap();
        assert_eq!((ids(&v), n), (vec![5, 4, 3, 2, 1], 0));
        // two liked on the phone: on top
        let (v, n) = liked_top(&old, 5, &songs(&[9, 8]), 7).unwrap();
        assert_eq!((ids(&v), n), (vec![9, 8, 5, 4, 3, 2, 1], 2));
        // the first song ever liked, taken out and liked again: on top, and only there (not twice)
        let (v, n) = liked_top(&old, 5, &songs(&[1, 5]), 5).unwrap();
        assert_eq!((ids(&v), n), (vec![1, 5, 4, 3, 2], 0));
        // liked again and a new one together: both on top in Tidal's order
        let (v, n) = liked_top(&old, 5, &songs(&[9, 1]), 6).unwrap();
        assert_eq!((ids(&v), n), (vec![9, 1, 5, 4, 3, 2], 1));
        // one taken out (the count doesn't add up): read again whole
        assert!(liked_top(&old, 5, &songs(&[9, 5]), 5).is_none());
        // more new than the look sees: read again whole
        assert!(liked_top(&old, 5, &songs(&[9, 8]), 8).is_none());
    }

    #[test]
    fn column_widths_fill_the_space() {
        let saved = COLS.load(Ordering::Relaxed);
        for bits in [0b0000, 0b0001, 0b0010, 0b0011] {
            COLS.store(bits, Ordering::Relaxed);
            let w = col_widths(600.0);
            assert!((w.iter().sum::<f32>() - 600.0).abs() < 0.01, "{:b}", bits);
            assert_eq!(w[1] > 0.0, bits & 1 == 1);
            assert_eq!(w[2] > 0.0, bits & 2 == 2);
        }
        COLS.store(0b1000, Ordering::Relaxed);
        let wide = row_fit(900.0, true, true);
        assert_eq!(wide.right, 80.0 + HEART_W + KB_W, "room for the heart and KEY / BPM when shown");
        assert!(wide.kb && wide.art && wide.avail == 900.0 - 10.0 - wide.right - (8.0 + 44.0 + ART_W));
        // a narrow list: KEY / BPM give way first, then the covers, so the names stay readable
        let mid = row_fit(335.0, true, true);
        assert!(!mid.kb && mid.art && mid.avail >= 110.0, "{:?}", mid);
        let thin = row_fit(260.0, true, true);
        assert!(!thin.kb && !thin.art && thin.num && thin.heart && thin.avail >= 90.0, "{:?}", thin);
        // a very narrow one: the numbers and the hearts go too
        let tiny = row_fit(150.0, true, true);
        assert!(!tiny.num && !tiny.heart && tiny.avail >= 50.0, "{:?}", tiny);
        assert!(row_fit(100.0, true, false).avail >= 40.0, "never less than a sliver");
        COLS.store(saved, Ordering::Relaxed);
    }

    #[test]
    fn links_to_share() {
        assert_eq!(track_link(&track(42), None).as_deref(), Some("https://tidal.com/browse/track/42"));
        let yt = store::Ext { kind: "yt".into(), src: "dQw4w9WgXcQ".into(), ..Default::default() };
        assert_eq!(track_link(&track(-1), Some(&yt)).as_deref(), Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        let sc = store::Ext { kind: "yt".into(), src: "https://soundcloud.com/a/b".into(), ..Default::default() };
        assert_eq!(track_link(&track(-2), Some(&sc)).as_deref(), Some("https://soundcloud.com/a/b"));
        let file = store::Ext { kind: "file".into(), src: "C:/a.mp3".into(), ..Default::default() };
        assert_eq!(track_link(&track(-3), Some(&file)), None);
        assert_eq!(track_link(&track(-4), None), None);
    }

    #[test]
    fn key_and_tempo_cell() {
        meta::from_tidal(888001, Some(120), Some(12 + 9));
        assert!(track_cells(888001, "T", "A", "B", "tidal").ends_with("\tAm|120\tTidal"));
        meta::set_detected(888002, meta::Info { bpm: Some(95), key: Some(0), ..Default::default() });
        assert!(track_cells(888002, "T", "A", "B", "sc").ends_with("\tC?|95\tSoundCloud"), "detected keys carry a ?");
        assert!(track_cells(888003, "T", "A", "", "file").ends_with("\t|\tFile"), "unknown: empty cell");
    }

    #[test]
    fn source_of_a_track() {
        let mut src = HashMap::new();
        src.insert(-5, Src::File(std::path::PathBuf::from("C:/a.mp3")));
        src.insert(-6, Src::Yt("dQw4w9WgXcQ".into()));
        src.insert(-7, Src::Yt("https://soundcloud.com/a/b".into()));
        assert_eq!(track_kind(&src, 42), "tidal");
        assert_eq!(track_kind(&src, -5), "file");
        assert_eq!(track_kind(&src, -6), "yt");
        assert_eq!(track_kind(&src, -7), "sc");
        assert_eq!(track_kind(&src, -8), "", "not on Tidal, not known: nothing said");
    }
}

