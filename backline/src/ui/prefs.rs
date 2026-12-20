//! Preferences: how updates behave and which keys do what. Opened with the PREFS button (or from Help).
//! Key bindings live in `App::binds` (one slot per entry of CMDS, None = unbound) and are saved with the settings.

use crate::{check_box, pal, para, retro_btn, retro_btn_w, section_header, title_line, Action, App, Tip, practice_tools};
use eframe::egui::{self, Key};

#[derive(Clone, Copy, PartialEq)]
pub enum Cmd {
    ModeLibrary,
    ModePlayer,
    ModeAlbum,
    ModeMini,
    PlayPause,
    SeekBack,
    SeekFwd,
    Prev,
    Play,
    Pause,
    Stop,
    Next,
    Like,
    Mini,
    Art,
    Lyrics,
    Fullscreen,
    Practice,
    MarkA,
    MarkB,
    LoopToggle,
    Back2,
    ToA,
    SpeedUp,
    SpeedDown,
    Bookmark,
    Visuals,
}

pub struct CmdDef {
    pub cmd: Cmd,
    pub id: &'static str,
    pub label: &'static str,
    pub def: Key,
    pub group: u8, // 0 playing, 1 album view, 2 practice
}

pub const CMDS: &[CmdDef] = &[
    CmdDef { cmd: Cmd::ModeLibrary, id: "mode1", label: "Mode: library", def: Key::Num1, group: 0 },
    CmdDef { cmd: Cmd::ModePlayer, id: "mode2", label: "Mode: player only", def: Key::Num2, group: 0 },
    CmdDef { cmd: Cmd::ModeAlbum, id: "mode3", label: "Mode: now playing", def: Key::Num3, group: 0 },
    CmdDef { cmd: Cmd::ModeMini, id: "mode4", label: "Mode: mini player", def: Key::Num4, group: 0 },
    CmdDef { cmd: Cmd::PlayPause, id: "toggle", label: "Play / pause", def: Key::Space, group: 0 },
    CmdDef { cmd: Cmd::SeekBack, id: "back5", label: "Back 5 seconds", def: Key::ArrowLeft, group: 0 },
    CmdDef { cmd: Cmd::SeekFwd, id: "fwd5", label: "Forward 5 seconds", def: Key::ArrowRight, group: 0 },
    CmdDef { cmd: Cmd::Prev, id: "prev", label: "Previous song", def: Key::Z, group: 0 },
    CmdDef { cmd: Cmd::Play, id: "play", label: "Play", def: Key::X, group: 0 },
    CmdDef { cmd: Cmd::Pause, id: "pause", label: "Pause", def: Key::C, group: 0 },
    CmdDef { cmd: Cmd::Stop, id: "stop", label: "Stop", def: Key::V, group: 0 },
    CmdDef { cmd: Cmd::Next, id: "next", label: "Next song", def: Key::B, group: 0 },
    CmdDef { cmd: Cmd::Like, id: "like", label: "Like the current song", def: Key::H, group: 0 },
    CmdDef { cmd: Cmd::Mini, id: "mini", label: "Mini player", def: Key::M, group: 0 },
    CmdDef { cmd: Cmd::Art, id: "art", label: "Now Playing on / off", def: Key::A, group: 1 },
    CmdDef { cmd: Cmd::Lyrics, id: "lyrics", label: "Lyrics", def: Key::L, group: 1 },
    CmdDef { cmd: Cmd::Fullscreen, id: "full", label: "Fullscreen", def: Key::F, group: 0 },
    CmdDef { cmd: Cmd::Practice, id: "practice", label: "Practice mode on / off", def: Key::P, group: 2 },
    CmdDef { cmd: Cmd::MarkA, id: "mark_a", label: "Set loop start (A)", def: Key::OpenBracket, group: 2 },
    CmdDef { cmd: Cmd::MarkB, id: "mark_b", label: "Set loop end (B)", def: Key::CloseBracket, group: 2 },
    CmdDef { cmd: Cmd::LoopToggle, id: "loop", label: "Loop on / off", def: Key::Backslash, group: 2 },
    CmdDef { cmd: Cmd::Back2, id: "back2", label: "Back 2 seconds", def: Key::Comma, group: 2 },
    CmdDef { cmd: Cmd::ToA, id: "to_a", label: "Jump to loop start", def: Key::Period, group: 2 },
    CmdDef { cmd: Cmd::SpeedUp, id: "speed_up", label: "Speed up 5 percent", def: Key::ArrowUp, group: 0 },
    CmdDef { cmd: Cmd::SpeedDown, id: "speed_down", label: "Slow down 5 percent", def: Key::ArrowDown, group: 0 },
    CmdDef { cmd: Cmd::Bookmark, id: "bookmark", label: "Add bookmark", def: Key::K, group: 2 },
    CmdDef { cmd: Cmd::Visuals, id: "visuals", label: "Visuals full screen", def: Key::G, group: 0 },
];

pub fn default_binds() -> Vec<Option<Key>> {
    CMDS.iter().map(|c| Some(c.def)).collect()
}

/// Keys that always keep their meaning, so they can't be given away.
fn reserved(k: Key) -> bool {
    matches!(k, Key::Escape | Key::F1 | Key::F11 | Key::Tab | Key::Enter)
}

pub fn key_label(k: Key) -> String {
    match k {
        Key::ArrowLeft => "LEFT".into(),
        Key::ArrowRight => "RIGHT".into(),
        Key::ArrowUp => "UP".into(),
        Key::ArrowDown => "DOWN".into(),
        Key::OpenBracket => "[".into(),
        Key::CloseBracket => "]".into(),
        Key::Backslash => "\\".into(),
        Key::Comma => ",".into(),
        Key::Period => ".".into(),
        Key::Minus => "-".into(),
        Key::Plus | Key::Equals => "=".into(),
        Key::Semicolon => ";".into(),
        Key::Slash => "/".into(),
        Key::Backtick => "`".into(),
        Key::Quote => "'".into(),
        Key::Num0 => "0".into(),
        Key::Num1 => "1".into(),
        Key::Num2 => "2".into(),
        Key::Num3 => "3".into(),
        Key::Num4 => "4".into(),
        Key::Num5 => "5".into(),
        Key::Num6 => "6".into(),
        Key::Num7 => "7".into(),
        Key::Num8 => "8".into(),
        Key::Num9 => "9".into(),
        other => other.name().to_uppercase(),
    }
}

/// A key as a tip names it: "Left", "Space", "K", "[".
pub fn tip_key(k: Key) -> String {
    match k {
        Key::ArrowLeft => "Left".into(),
        Key::ArrowRight => "Right".into(),
        Key::ArrowUp => "Up".into(),
        Key::ArrowDown => "Down".into(),
        _ => {
            let s = key_label(k);
            if s.chars().count() == 1 {
                s
            } else {
                k.name().to_string()
            }
        }
    }
}

pub fn binds_to_json(b: &[Option<Key>]) -> serde_json::Value {
    let mut m = serde_json::Map::new();
    for (i, c) in CMDS.iter().enumerate() {
        let v = match b.get(i).copied().flatten() {
            Some(k) => serde_json::Value::String(k.name().to_string()),
            None => serde_json::Value::Null,
        };
        m.insert(c.id.to_string(), v);
    }
    serde_json::Value::Object(m)
}

/// Missing entries keep their default; null means the user cleared that key.
pub fn binds_from_json(v: &serde_json::Value) -> Vec<Option<Key>> {
    let mut out = default_binds();
    let Some(m) = v.as_object() else { return out };
    for (i, c) in CMDS.iter().enumerate() {
        if let Some(x) = m.get(c.id) {
            out[i] = x.as_str().and_then(Key::from_name).filter(|k| !reserved(*k));
        }
    }
    // a saved file could hold the same key twice: keep the first
    for i in 0..out.len() {
        for j in 0..i {
            if out[i].is_some() && out[i] == out[j] {
                out[i] = None;
            }
        }
    }
    out
}

impl App {
    /// Which command (if any) a key press means right now.
    pub(crate) fn key_commands(&self, ctx: &egui::Context) -> Vec<Cmd> {
        let mut out = Vec::new();
        for (i, c) in CMDS.iter().enumerate() {
            if let Some(k) = self.binds.get(i).copied().flatten() {
                if ctx.input(|inp| inp.key_pressed(k)) {
                    out.push(c.cmd);
                }
            }
        }
        out
    }

    pub(crate) fn run_cmd(&mut self, cmd: Cmd, acts: &mut Vec<Action>) {
        match cmd {
            Cmd::ModeLibrary => acts.push(Action::SetMode(0)),
            Cmd::ModePlayer => acts.push(Action::SetMode(1)),
            Cmd::ModeAlbum => acts.push(Action::SetMode(2)),
            Cmd::ModeMini => acts.push(Action::SetMode(3)),
            Cmd::PlayPause => acts.push(Action::Toggle),
            Cmd::SeekBack => acts.push(Action::SeekRel(-5.0)),
            Cmd::SeekFwd => acts.push(Action::SeekRel(5.0)),
            Cmd::Prev => acts.push(Action::Prev),
            Cmd::Play => acts.push(Action::PlayBtn),
            Cmd::Pause => acts.push(Action::PauseBtn),
            Cmd::Stop => acts.push(Action::StopBtn),
            Cmd::Next => acts.push(Action::Next),
            Cmd::Like => {
                if let Some(t) = self.cur_track() {
                    acts.push(Action::ToggleLike(t));
                }
            }
            Cmd::Mini => acts.push(Action::ToggleMini),
            Cmd::Art => acts.push(Action::ToggleArt),
            Cmd::Lyrics => acts.push(Action::ToggleLyrics),
            Cmd::Fullscreen => acts.push(Action::ToggleFullscreen),
            Cmd::Practice => acts.push(Action::TogglePractice),
            Cmd::MarkA => acts.push(Action::SetAAt(self.pos())),
            Cmd::MarkB => acts.push(Action::SetBAt(self.pos())),
            Cmd::LoopToggle => acts.push(Action::LoopToggle),
            Cmd::Back2 => acts.push(Action::SeekRel(-2.0)),
            Cmd::ToA => acts.push(Action::Seek(self.loop_a.unwrap_or(0.0))),
            Cmd::SpeedUp => acts.push(Action::Speed(self.speed + 5)),
            Cmd::SpeedDown => acts.push(Action::Speed(self.speed.saturating_sub(5))),
            Cmd::Bookmark => acts.push(Action::Bookmark),
            Cmd::Visuals => acts.push(Action::Visuals),
        }
    }

    /// The key currently bound to a command, as text (for help and tooltips).
    pub(crate) fn key_text(&self, cmd: Cmd) -> String {
        let i = CMDS.iter().position(|c| c.cmd == cmd).unwrap_or(0);
        self.binds.get(i).copied().flatten().map_or("(none)".to_string(), key_label)
    }

    /// A tip with the keys bound to `cmds` (Preferences can change them): "Words  (Key)" or "Words  (Up/Down)", just
    /// the words when none is bound.
    pub(crate) fn bound_tip(&self, words: &str, cmds: &[Cmd]) -> String {
        let keys: Vec<String> = cmds
            .iter()
            .filter_map(|c| CMDS.iter().position(|d| d.cmd == *c).and_then(|i| self.binds.get(i).copied().flatten()))
            .map(tip_key)
            .collect();
        if keys.is_empty() {
            words.to_string()
        } else {
            format!("{}  ({})", words, keys.join("/"))
        }
    }

    pub(crate) fn prefs_overlay(&mut self, ctx: &egui::Context, acts: &mut Vec<Action>) {
        if !self.show_prefs {
            return;
        }
        // listening for a new key?
        if let Some(slot) = self.rebinding {
            let pressed: Option<Key> = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(*key),
                    _ => None,
                })
            });
            if let Some(k) = pressed {
                self.rebinding = None;
                if k == Key::Escape {
                    self.bind_note = String::new();
                } else if reserved(k) {
                    self.bind_note = format!("{} is reserved (ESC, F1, F11, TAB, ENTER).", key_label(k));
                } else {
                    let mut note = String::new();
                    for j in 0..self.binds.len() {
                        if j != slot && self.binds[j] == Some(k) {
                            self.binds[j] = None;
                            note = format!("{} was used by \"{}\", which now has no key.", key_label(k), CMDS[j].label);
                        }
                    }
                    self.binds[slot] = Some(k);
                    self.bind_note = note;
                    self.dirty = true;
                }
            }
        } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_prefs = false;
            return;
        }

        crate::credits::block_behind(ctx, "prefs");
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("prefs_dim")));
        p.rect_filled(ctx.screen_rect(), 0.0, egui::Color32::from_black_alpha(150));
        let size = egui::vec2(640.0_f32.min(ctx.screen_rect().width() - 40.0), 540.0_f32.min(ctx.screen_rect().height() - 40.0));
        egui::Area::new(egui::Id::new("prefs_area"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let frame = egui::Frame::none()
                    .fill(pal().panel)
                    .stroke(egui::Stroke::new(2.0_f32, pal().edge))
                    .rounding(0.0)
                    .inner_margin(12.0);
                frame.show(ui, |ui| {
                    ui.set_width(size.x - 24.0);
                    ui.set_height(size.y - 24.0);
                    title_line(ui, "PREFERENCES", 3.0, pal().ink);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(size.y - 90.0).show(ui, |ui| {
                        section_header(ui, "SIMPLE");
                        if check_box(ui, "HIDE THE PRACTICE TOOLS", !practice_tools())
                            .tip("Plain music player · Nothing is deleted")
                            .clicked()
                        {
                            acts.push(Action::ToggleSimple);
                        }

                        section_header(ui, "INSTRUMENT");
                        para(ui, "Music is written in its key, clef and range. The guitar's neck and tab show only for guitar.", pal().ink2);
                        let names: Vec<&str> = crate::instrument::ALL.iter().map(|i| i.name).collect();
                        if let Some(i) = crate::choice_line(ui, "instrument", "YOU PLAY", &names, crate::instrument::index(), 220.0) {
                            crate::instrument::set(i);
                            self.chart_tr = crate::instrument::cur().chart();
                            self.dirty = true;
                        }

                        section_header(ui, "STORAGE");
                        if self.cache_at.elapsed() > std::time::Duration::from_secs(1) {
                            self.cache_stats = crate::cache::stats();
                            self.cache_at = std::time::Instant::now();
                        }
                        let (n, bytes) = self.cache_stats;
                        para(
                            ui,
                            "With SAVING on, played songs are kept on this computer. They start instantly and play offline. Your clips (YouTube, Instagram, TikTok, Facebook, SoundCloud) are always kept, from when you add them: a post can be taken down.",
                            pal().ink2,
                        );
                        ui.horizontal_wrapped(|ui| {
                            if retro_btn(ui, if self.keep_cache { "SAVING: ON" } else { "SAVING: OFF" }, self.keep_cache).clicked() {
                                acts.push(Action::ToggleKeep);
                            }
                            if retro_btn(ui, "OPEN FOLDER", false).clicked() {
                                acts.push(Action::OpenCache);
                            }
                            if retro_btn(ui, "CLEAR SAVED SONGS", false).tip("Delete the saved songs (your clips stay)").clicked() {
                                acts.push(Action::ClearCache);
                            }
                            if retro_btn(ui, "CLEAR STEMS", false).tip("Delete all stems").clicked() {
                                acts.push(Action::StemClear);
                            }
                        });
                        para(
                            ui,
                            &format!(
                                "{} songs saved, {} used. Separated stems: {}.",
                                n,
                                crate::cache::fmt_size(bytes),
                                crate::cache::fmt_size(crate::stems::stems_size())
                            ),
                            pal().ink,
                        );
                        // where they're saved: the usual folder or one picked on this computer
                        let picked = crate::cache::chosen();
                        let away = picked.as_ref().is_some_and(|d| !d.is_dir());
                        para(
                            ui,
                            &match picked.as_ref().filter(|_| away) {
                                Some(d) => format!("Saved songs: {} isn't there (an unplugged drive?), so songs save in {} until it's back", d.display(), crate::cache::dir().display()),
                                None => format!("Saved songs: {}", crate::cache::dir().display()),
                            },
                            pal().dim,
                        );
                        if crate::cache::moving() {
                            let (done, all) = (crate::cache::MOVED.0.load(std::sync::atomic::Ordering::Relaxed), crate::cache::MOVED.1.load(std::sync::atomic::Ordering::Relaxed));
                            para(ui, &format!("Moving your saved songs: {} of {}", done, all), pal().ink);
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                if retro_btn(ui, "BROWSE...", false).tip("Pick the folder songs save in on this computer (the songs saved so far move there)").clicked() {
                                    acts.push(Action::SongsFolder(true));
                                }
                                if picked.is_some() && retro_btn(ui, "DEFAULT FOLDER", false).tip("Save songs in Backline's own folder again").clicked() {
                                    acts.push(Action::SongsFolder(false));
                                }
                            });
                        }
                        para(ui, &format!("Settings and library: {}", crate::api::config_dir().display()), pal().dim);

                        section_header(ui, "DIARY");
                        para(ui, "Practice after midnight counts toward the previous day until this hour.", pal().ink2);
                        const ENDS: [&str; 7] = ["MIDNIGHT", "1 AM", "2 AM", "3 AM", "4 AM", "5 AM", "6 AM"];
                        let now = crate::store::DAY_ENDS.load(std::sync::atomic::Ordering::Relaxed) as usize;
                        if let Some(i) = crate::choice_line(ui, "day_ends", "YOUR DAY ENDS AT", &ENDS, now.min(6), 200.0) {
                            crate::store::DAY_ENDS.store(i as u8, std::sync::atomic::Ordering::Relaxed);
                            self.dirty = true;
                        }

                        section_header(ui, "LINKED DEVICES (SYNC)");
                        let sv = crate::sync::view();
                        para(ui, "Keep plan, progress, loops and lists the same on your computers on this network (song files stay put), and copy your playlists to your phone.", pal().ink2);
                        ui.horizontal_wrapped(|ui| {
                            if retro_btn(ui, if sv.on { "SYNC: ON" } else { "SYNC: OFF" }, sv.on)
                                .tip(if sv.on { "Turn sync off" } else { "Turn sync on · Allow network access if Windows asks" })
                                .clicked()
                            {
                                crate::sync::set_on(!sv.on);
                            }
                            if sv.on && sv.peer.is_some() {
                                if retro_btn(ui, "SYNC NOW", false).clicked() {
                                    crate::sync::sync_now();
                                }
                                if retro_btn(ui, "UNLINK", false).tip("Stop syncing with the other computer").clicked() {
                                    crate::sync::unlink();
                                }
                            }
                        });
                        if sv.on {
                            if sv.peer.is_some() {
                                para(ui, &sv.linked_line(), pal().ink);
                                // song files stay on their computer; one of yours that's on the other: what to do
                                para(ui, "Song files aren't synced; copy them in FILES. When a playlist song is on the other computer:", pal().ink2);
                                ui.horizontal_wrapped(|ui| {
                                    for (k, name) in ["ASK", "PLAY FROM THERE", "SAVE A COPY HERE"].iter().enumerate() {
                                        if retro_btn(ui, name, self.peer_play == k as u8).clicked() {
                                            self.peer_play = k as u8;
                                            self.dirty = true;
                                        }
                                    }
                                });
                            } else {
                                para(ui, &format!("This computer's code: {}", sv.code_shown()), pal().ink);
                                para(ui, "Enter this code on the other computer to copy this one's plan, progress and lists there (its own are backed up). Or enter its code here:", pal().ink2);
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, crate::bh()), egui::Sense::hover());
                                    let o = crate::views::field(ui, &mut self.ed, crate::tools::F_SYNC_CODE, &mut self.sync_in, rect, "Code", false);
                                    let ready = self.sync_in.chars().filter(|c| c.is_ascii_digit()).count() == 6;
                                    if (retro_btn(ui, if sv.joining { "LINKING..." } else { "LINK" }, sv.joining).clicked() || o.enter) && ready {
                                        crate::sync::link(&self.sync_in);
                                        self.sync_in.clear();
                                    }
                                });
                            }
                            // a phone copies your playlists with this computer's code, linked with a computer or not
                            let linked = if sv.phones.is_empty() { String::new() } else { format!(" Linked: {}.", sv.phones.join(", ")) };
                            para(ui, &format!("Your phone: in Backline on the phone, open SETTINGS > YOUR COMPUTER and type {}. The phone picks which playlists to copy.{}", sv.code_shown(), linked), pal().ink);
                            if !sv.phones.is_empty() && retro_btn(ui, "UNLINK PHONES", false).tip("Each phone types the code again to copy from here").clicked() {
                                crate::sync::unlink_phones();
                            }
                            if !sv.note.is_empty() {
                                para(ui, &sv.note, pal().dim);
                            }
                            // (what it says changes on its own)
                            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                        }

                        section_header(ui, "SHARE WITH A FRIEND");
                        para(ui, "Bundle plan, books, lines, chord melodies and loops into one file to share. Progress and diary are never included.", pal().ink2);
                        let have = crate::pack::available();
                        if have.is_empty() {
                            para(ui, "Nothing to share yet besides loops and playlists.", pal().dim);
                        }
                        ui.horizontal_wrapped(|ui| {
                            for (key, name) in &have {
                                let on = !self.pack_off.iter().any(|k| k == key);
                                if crate::check_box(ui, name, on).clicked() {
                                    if on {
                                        self.pack_off.push(key.to_string());
                                    } else {
                                        self.pack_off.retain(|k| k != key);
                                    }
                                }
                            }
                            if crate::check_box(ui, "LOOPS & PLAYLISTS", self.pack_loops).clicked() {
                                self.pack_loops = !self.pack_loops;
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if retro_btn(ui, "MAKE A PACK...", false).tip("Save checked parts to a file").clicked() {
                                acts.push(Action::PackMake);
                            }
                            if retro_btn(ui, "OPEN A PACK...", false).tip("Open a pack file · Or drop it on the window").clicked() {
                                acts.push(Action::PackOpen(false));
                            }
                            if retro_btn(ui, "OPEN A FOLDER...", false)
                                .tip("Open an unzipped pack folder")
                                .clicked()
                            {
                                acts.push(Action::PackOpen(true));
                            }
                        });

                        section_header(ui, "UPDATES");
                        let status = match self.upd_state {
                            1 => "Downloading an update...".to_string(),
                            2 => format!(
                                "{} is downloaded. Restart to install it, or it installs the next time you open Backline.",
                                self.upd.as_ref().map_or("An update".to_string(), |u| u.tag.clone())
                            ),
                            3 => "The last check or download failed. It will try again later.".to_string(),
                            _ => format!("You are up to date (build {}).", crate::update::build()),
                        };
                        para(ui, &status, pal().ink2);
                        if self.upd_state == 2
                            && retro_btn(ui, "Restart and Update", false)
                                .tip("Restart on the new version")
                                .clicked()
                        {
                            acts.push(Action::ApplyUpdate);
                        }
                        if !self.upd_note.is_empty() {
                            para(ui, &self.upd_note.clone(), pal().ink2);
                        } else if self.upd_at > 0 && self.upd_state == 0 {
                            // how long ago it looked (kept up to date while this shows)
                            let ago = crate::ago_text(self.upd_at, crate::unix_now());
                            para(ui, &format!("Checked {}. You're up to date.", ago), pal().ink2);
                            ui.ctx().request_repaint_after(std::time::Duration::from_secs(30));
                        }
                        if check_box(ui, "RESTART TO UPDATE WHEN IDLE", self.auto_restart)
                            .tip("After 5 idle minutes with nothing playing")
                            .clicked()
                        {
                            self.auto_restart = !self.auto_restart;
                            self.dirty = true;
                        }
                        para(
                            ui,
                            "Checks for updates at startup and every 6 hours.",
                            pal().ink2,
                        );
                        if matches!(self.upd_state, 0 | 3) && retro_btn(ui, "CHECK NOW", false).clicked() {
                            self.start_update_check();
                        }

                        section_header(ui, "SOUND OUTPUT");
                        para(
                            ui,
                            "Choose where sound plays. Bluetooth devices show here once paired in system settings.",
                            pal().ink2,
                        );
                        ui.horizontal_wrapped(|ui| {
                            if retro_btn(ui, "SYSTEM DEFAULT", self.out_device.is_none()).clicked() && self.out_device.is_some() {
                                acts.push(Action::SetDevice(None));
                            }
                            for name in self.out_list.clone() {
                                let on = self.out_device.as_deref() == Some(name.as_str());
                                if retro_btn(ui, &crate::font::as_label(&name), on).clicked() && !on {
                                    acts.push(Action::SetDevice(Some(name)));
                                }
                            }
                        });

                        section_header(ui, "CROSSFADE");
                        para(ui, "One song fades into the next as it ends.", pal().ink2);
                        ui.horizontal_wrapped(|ui| {
                            for s in [0u8, 2, 4, 6, 8, 12] {
                                let label = if s == 0 { "OFF".to_string() } else { format!("{} SEC", s) };
                                if retro_btn(ui, &label, self.xfade == s).clicked() {
                                    self.xfade = s;
                                    self.dirty = true;
                                }
                            }
                        });

                        section_header(ui, "QUEUE");
                        if check_box(ui, "REMOVE QUEUED SONGS AFTER THEY PLAY", self.q_drop)
                            .tip("Play Next and Add to Queue songs only")
                            .clicked()
                        {
                            self.q_drop = !self.q_drop;
                            self.dirty = true;
                        }

                        section_header(ui, "STARTUP SOUND");
                        para(ui, "The selected sound plays at startup. Pick one to preview it.", pal().ink2);
                        ui.horizontal_wrapped(|ui| {
                            for (m, name) in [(0u8, "OFF"), (1, "BACKLINE'S"), (2, "MY FILE")] {
                                let ok = m != 2 || self.intro_file.is_some();
                                if retro_btn(ui, name, self.intro == m).clicked() {
                                    acts.push(Action::Intro(if ok { m } else { 3 }));
                                }
                            }
                            if retro_btn(ui, "CHOOSE FILE...", false).clicked() {
                                acts.push(Action::Intro(3));
                            }
                            if retro_btn(ui, "PLAY", false).tip("Preview").clicked() {
                                acts.push(Action::Intro(4));
                            }
                        });
                        // Backline's own sounds: click one to choose it and hear it
                        if self.intro == 1 {
                            ui.horizontal_wrapped(|ui| {
                                for (i, name) in crate::intro::SOUNDS.iter().enumerate() {
                                    if retro_btn(ui, &name.to_uppercase(), self.intro_sound as usize == i)
                                        .tip("Select and preview")
                                        .clicked()
                                    {
                                        self.intro_sound = i as u8;
                                        self.dirty = true;
                                        acts.push(Action::Intro(4));
                                    }
                                }
                            });
                        }
                        if let Some(f) = &self.intro_file {
                            let name = std::path::Path::new(f).file_name().map_or(f.clone(), |n| n.to_string_lossy().to_string());
                            para(ui, &format!("Your file: {}", name), pal().dim);
                        }

                        section_header(ui, "ACCESSIBILITY");
                        let safe = crate::skin::LOOP_SAFE.load(std::sync::atomic::Ordering::Relaxed);
                        if check_box(ui, "COLOR-BLIND SAFE LOOPS", safe)
                            .tip("Orange loops and A/B markers")
                            .clicked()
                        {
                            crate::skin::LOOP_SAFE.store(!safe, std::sync::atomic::Ordering::Relaxed);
                            self.dirty = true;
                        }
                        if check_box(ui, "SHOW ICON LABELS", self.icon_names)
                            .tip("Labels under the sidebar's top icons")
                            .clicked()
                        {
                            self.icon_names = !self.icon_names;
                            self.dirty = true;
                        }
                        let calm = crate::skin::calm();
                        if check_box(ui, "REDUCE MOTION", calm)
                            .tip("No spinning record, tilting cover or scrolling titles")
                            .clicked()
                        {
                            crate::skin::CALM.store(!calm, std::sync::atomic::Ordering::Relaxed);
                            self.dirty = true;
                        }
                        para(
                            ui,
                            "HIGH CONTRAST skins and ZOOM help too.",
                            pal().ink2,
                        );

                        section_header(ui, "CHORDS");
                        para(ui, "Strength of the faint rings that show the rest of a chord on the neck.", pal().ink2);
                        ui.horizontal_wrapped(|ui| {
                            for (lab, a) in [("SUBTLE", 0.3f32), ("MEDIUM", 0.55), ("STRONG", 0.8), ("FULL", 1.0)] {
                                if retro_btn(ui, lab, (self.ghost_alpha - a).abs() < 0.05).clicked() {
                                    self.ghost_alpha = a;
                                    self.dirty = true;
                                }
                            }
                        });

                        section_header(ui, "ZOOM");
                        para(ui, "Button and text size. Shortcut: CTRL + or - (CMD on a Mac).", pal().ink2);
                        ui.horizontal_wrapped(|ui| {
                            let now = (ctx.zoom_factor() * 100.0).round() as i32;
                            for pct in [90, 100, 115, 130, 150, 175] {
                                if retro_btn_w(ui, &format!("{}%", pct), 64.0, now == pct).clicked() {
                                    ctx.set_zoom_factor(pct as f32 / 100.0);
                                    self.dirty = true;
                                }
                            }
                        });

                        section_header(ui, "KEYBOARD SHORTCUTS");
                        para(ui, "CTRL+K (CMD+K on a Mac) opens the command palette.", pal().ink2);
                        para(ui, "Click a key, then press the new one. Reusing a key clears its old shortcut.", pal().ink2);
                        if !self.bind_note.is_empty() {
                            para(ui, &self.bind_note.clone(), pal().ink);
                        }
                        let groups = ["PLAYING", "NOW PLAYING", "PRACTICE"];
                        for (g, gname) in groups.iter().enumerate() {
                            if g == 2 && !practice_tools() {
                                continue;
                            }
                            ui.add_space(4.0);
                            para(ui, gname, pal().ink);
                            for (i, c) in CMDS.iter().enumerate() {
                                if c.group as usize != g {
                                    continue;
                                }
                                ui.horizontal(|ui| {
                                    ui.set_min_width(size.x - 60.0);
                                    let listening = self.rebinding == Some(i);
                                    let txt = if listening {
                                        "PRESS A KEY...".to_string()
                                    } else {
                                        self.binds[i].map_or("(NONE)".to_string(), key_label)
                                    };
                                    if retro_btn(ui, &txt, listening).clicked() {
                                        self.rebinding = if listening { None } else { Some(i) };
                                        self.bind_note.clear();
                                    }
                                    para(ui, c.label, pal().ink);
                                });
                            }
                        }
                        ui.add_space(8.0);
                        if retro_btn(ui, "RESET SHORTCUTS TO DEFAULT", false).clicked() {
                            self.binds = default_binds();
                            self.rebinding = None;
                            self.bind_note.clear();
                            self.dirty = true;
                        }
                        para(ui, "ESC, F1 (help) and F11 (fullscreen) can't be changed.", pal().ink2);
                    });
                    ui.add_space(6.0);
                    if retro_btn(ui, "CLOSE  (ESC)", false).clicked() {
                        acts.push(Action::TogglePrefs);
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keys_are_usable() {
        let d = default_binds();
        for (i, k) in d.iter().enumerate() {
            let k = k.unwrap();
            assert!(!reserved(k), "{} uses a reserved key", CMDS[i].id);
            for j in 0..i {
                assert_ne!(d[j], Some(k), "{} and {} share {:?}", CMDS[j].id, CMDS[i].id, k);
            }
        }
        // ids are what settings.json stores: they must be unique
        for (i, c) in CMDS.iter().enumerate() {
            assert!(CMDS[..i].iter().all(|o| o.id != c.id), "duplicate id {}", c.id);
        }
    }

    #[test]
    fn keys_round_trip_through_settings() {
        let mut b = default_binds();
        b[0] = Some(Key::Q);
        b[1] = None;
        assert_eq!(binds_from_json(&binds_to_json(&b)), b);
    }

    #[test]
    fn bad_settings_are_cleaned_up() {
        // missing entries keep defaults; a reserved or doubled key is dropped
        let v = serde_json::json!({ CMDS[0].id: "Escape", CMDS[2].id: CMDS[1].def.name(), "unknown": "Q" });
        let b = binds_from_json(&v);
        assert_eq!(b[0], None, "Escape can't be taken");
        assert_eq!(b[1], Some(CMDS[1].def));
        assert_eq!(b[2], None, "same key as the command before it");
        assert_eq!(b[3], Some(CMDS[3].def));
        assert_eq!(binds_from_json(&serde_json::json!("nonsense")), default_binds());
    }

    #[test]
    fn key_names() {
        assert_eq!(key_label(Key::ArrowLeft), "LEFT");
        assert_eq!(key_label(Key::Num3), "3");
        assert_eq!(key_label(Key::OpenBracket), "[");
        assert_eq!(key_label(Key::Backslash), "\\");
        assert_eq!(key_label(Key::Space), "SPACE");
        assert_eq!(key_label(Key::P), "P");
    }
}
