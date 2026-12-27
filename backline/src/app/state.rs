//! The app's state (`App`) and how it's made and put away.

use super::*;

// -------------------------------------------------------------------- lyrics
pub(crate) struct Lyrics {
    pub(crate) id: i64,
    /// 0 = loading, 1 = ready, 2 = none available
    pub(crate) status: u8,
    pub(crate) lines: Vec<(f32, String)>,
    pub(crate) synced: bool,
}

// ----------------------------------------------------------------------- app
/// The app's state, each field with what it starts as (`= value`; none: its type's default - `false`, `0`, `None`,
/// empty), so a field is written once; `App::start` makes it, given the six things `App::new` builds first.
macro_rules! app_state {
    (($($arg:ident: $aty:ty),*) $( $(#[$m:meta])* $f:ident: $t:ty $(= $v:expr)? ),* $(,)?) => {
        pub(crate) struct App {
            $( $(#[$m])* pub(crate) $f: $t, )*
        }
        impl App {
            #[allow(clippy::too_many_arguments)]
            pub(crate) fn start($($arg: $aty),*) -> App {
                App { $( $f: app_state!(@v $($v)?), )* }
            }
        }
    };
    (@v) => { Default::default() };
    (@v $v:expr) => { $v };
}

app_state! {
    (api: Api, tx: Sender<Msg>, rx: Receiver<Msg>, ctx: egui::Context, images: Images, font_tex: egui::TextureHandle)
    api: Api = api,
    tx: Sender<Msg> = tx,
    rx: Receiver<Msg> = rx,
    ctx: egui::Context = ctx,
    images: Images = images,
    _font_tex: egui::TextureHandle = font_tex,

    auth: Auth = Auth::LoggedOut,
    login_code: Option<(String, String)>,
    login_err: String,

    page: Option<Arc<Page>>,
    /// your library as last loaded: MY LIBRARY shows it at once (REFRESH loads it again)
    lib_page: Option<Arc<Page>>,
    /// when the library was last loaded or looked over, and a look going on (it's looked over again, quietly, when
    /// you come back to it after a while: see `library_look`)
    lib_at: Option<Instant>,
    lib_looking: bool,
    /// songs being kept for practice (a download each, once)
    keeping: HashSet<i64>,
    /// MY TRACKS' songs as last made, and what they were made from (made again when that changes)
    #[allow(clippy::type_complexity)]
    mine_cache: Option<((usize, usize, u64, (bool, bool, bool), String, String), Arc<(Vec<Track>, usize, bool, usize)>)>,
    /// the window had the keyboard last frame (coming back to it looks the library over)
    was_focused: bool = true,
    /// a Winamp skin being fetched and put on (its name), for the little "putting it on" panel
    wa_loading: Option<String>,
    /// the picture being looked at big (link, title, an artist's?)
    art_preview: Option<(String, String, bool)>,
    back: Vec<Arc<Page>>,
    /// pages left with Back, for Forward (cleared when you open something new)
    fwd: Vec<Arc<Page>>,
    /// the credits panel: which track, and its credits once they arrive
    credits: Option<(String, Option<Result<Vec<(String, String)>, String>>)>,
    /// the "which artist?" panel
    artist_pick: Option<Vec<(i64, String)>>,
    serial: u64,
    lib_gen: u64,
    lib_tab: Tab = Tab::Tracks,
    loading: bool,
    search: String,
    search_focus: bool,
    /// the search box shown at the top of the page (Search in the side list; owner, 2026-11-24: not in the path's row)
    search_bar: bool,
    /// the playlist being checked against its original link
    pl_updating: Option<usize>,
    status: String,
    status_err: bool,

    queue: Arc<Vec<Track>> = Arc::new(Vec::new()),
    /// Original (un-shuffled) order, kept while shuffle is on so it can be restored.
    orig_queue: Option<Vec<Track>>,
    cur: Option<usize>,
    q_scroll: bool,
    play_gen: u64,
    buffering: bool,
    paused: bool,
    stopped: bool = true,
    prefer_lossless: bool = true,
    kbps: u32,
    prefetched: Option<(i64, Vec<u8>)>,
    /// crossfade: seconds one song fades into the next as it ends (0: off)
    xfade: u8,
    /// the next song to play comes in over this many seconds (set as the crossfade starts it)
    fade_next: f32,
    /// gapless: the song lined up in the player to follow this one with no gap (0: none)
    armed: i64,
    /// the next song to play is already playing (it followed with no gap): `play_index` only catches up
    gapless_next: bool,
    prefetching: i64,
    player: Player = Player::new(),
    // (a first run starts well below full: the tour's song is the first thing heard)
    volume: f32 = 0.6,
    shuffle: bool,
    repeat: Repeat = Repeat::Off,
    seek_drag: Option<f32>,
    /// the practice waveform's zoom (1 = the whole song) and the second its view starts at
    wv_zoom: f32 = 1.0,
    wv_start: f32,
    /// you looked away from the playhead (the strip, the scrollbar, FIT): the view stays there a while, then follows again
    wv_free: bool,
    /// when you last moved the view away (`ui` time; held while paused)
    wv_free_t: f64,
    /// the practice waveform's height (1 = normal; you drag it), kept with your settings
    wv_h: f32 = 1.0,
    /// zoomed in, the view slides along with the song (the playhead a third of the way across); FOLLOW turns it off
    wv_follow: bool = true,
    /// how the song is drawn: 0 bars, 1 coloured by sound (warm lows, cool highs), 2 LCD blocks
    wv_draw: u8,
    /// The waveform shows the song by pitch (the note view) instead of loudness.
    wv_notes: bool,
    /// The note view's map: the song, the stems it was made from (0: the whole song), the map once made.
    notes: (i64, u8, Option<Arc<notes::NoteMap>>) = (0, 0, None),
    notes_busy: bool,
    /// The map as pictures, 2048 columns each (made when first drawn).
    notes_tex: Vec<egui::TextureHandle>,
    bands: Vec<f32> = vec![0.0; 32],
    peaks: Vec<f32> = vec![0.0; 32],
    audio_err_shown: bool,

    art_view: bool,
    show_spec: bool = true,
    // ---- visuals (ui/visuals.rs)
    vis_gl: Arc<Mutex<visuals::Gl>> = Arc::new(Mutex::new(visuals::Gl::default())),
    vis_preset: usize = visuals::find("3D: Terrain"),
    /// The classic visuals' frames a second (0: WMP's own pace), ui/retro.rs.
    vis_fps: u8 = 60,
    /// The family folded open in the visuals' Retro list ("": none; None: the one showing)
    retro_fam: Option<&'static str>,
    /// Visuals in Now Playing, in place of the cover.
    vis_np: bool,
    /// Automatic gain and beats for the visuals.
    vis_agc: visuals::Agc,
    vis_full: bool,
    vis_saver: bool,
    vis_was_fs: bool,
    vis_shown_at: f64,
    vis_ui_at: f64,
    /// the visuals' name last shown in Now Playing (a change shows it again)
    vis_seen: String,
    /// Minutes idle (music playing) before the screensaver; 0 off.
    vis_idle: u32 = 5,
    vis_idle_since: Instant = Instant::now(),
    /// The Terrain's land options picked (bits of `terrain::land`).
    vis_land: u8 = 0,
    /// The Terrain's own settings (its scenes, how it takes the music), and whether they're open (right-click it:
    /// Visualizer Settings...).
    vis_tune: crate::terrain::Tune = crate::terrain::Tune::MADE,
    vis_terr_panel: bool,
    /// The visualizer browser, while it's open (ui/vis_browse.rs); the starred visuals and the last few shown, by
    /// their saved names.
    vis_browse: Option<crate::vis_browse::VisBrowse>,
    vis_faves: Vec<String>,
    vis_recent: Vec<String>,
    vis_last: f64,
    vis_cache: Option<(u64, visuals::Frame, f32)>,
    vis_pipes: visuals::Pipes,
    vis_stars: visuals::Stars,
    /// The visuals in a window of their own (ui/popout.rs), while it is open: what it shares with the app
    pop: Option<Arc<Mutex<popout::Pop>>>,
    /// where that window was last (screen pixels: left, top, width, height), and whether it stays on top of other
    /// windows
    pop_px: Option<[i32; 4]>,
    pop_pin: bool = true,
    spec_op: f32 = 0.2,
    spec_h: f32 = 0.42,
    spec_w: f32 = 0.6,
    /// the album view's visualizer in a box: 0 none, 1 a themed box, 2 a thin line
    spec_frame: u8 = 1,
    /// with lyrics up, the visualizer stays as wide as the whole view (0: only under the cover, 1: full width)
    spec_lyr: u8,
    /// the visualizer settings panel, open on 0 (the player's screen) or 1 (the album view)
    viz_panel: Option<usize>,
    /// the Winamp skin browser: open, what was searched, the skins found, still loading, no more to load,
    /// and the skin being worn (md5, name)
    /// the BACKLINE page (skins, preferences, help, storage, the log, signing out)
    /// a page of Backline's own over the library, when one is open (the BACKLINE page, Winamp skins, the log)
    side: Option<Side>,
    /// where you have been in the library, for back / forward (see history.rs)
    hist_back: Vec<history::Spot>,
    hist_fwd: Vec<history::Spot>,
    hist_at: Option<history::Spot>,
    wa_q: String,
    wa_list: Vec<winamp::WaSkin>,
    wa_busy: bool,
    wa_end: bool,
    wa_worn: Option<(String, String)>,
    /// Winamp skins worn lately (md5, name), newest first, to go back to one in a click
    wa_recent: Vec<(String, String)>,
    /// your favourite Winamp skins (md5, name), kept until you remove them (their files stay on disk)
    wa_favs: Vec<(String, String)>,
    /// the skins page's tab: 0 browse the museum, 1 favorites, 2 worn lately
    wa_tab: u8,
    /// a skin shown big, before it goes on
    wa_preview: Option<winamp::WaSkin>,
    /// the worn Winamp skin's own pictures, drawn for the player and the equalizer
    wa_art: Option<winamp_ui::WaTex>,
    /// the album view cover's border (right-click the cover): 0 none, 1 subtle, 2 the skin's colour
    art_border: u8 = 1,
    /// art view caption: size (0 small, 1 medium, 2 large) and soft black text on a light plate instead of soft white
    cap_size: u8 = 1,
    cap_dark: bool,
    /// what Now Playing shows of the song: 0 art and info, 1 info only, 2 nothing
    cap_show: u8,
    /// the song Now Playing's card last showed (a new one brings the card up); when the choice was changed
    cap_song: i64,
    /// the album view's background colours as shown, easing toward the new cover's
    bg_now: Option<[Color32; 2]>,
    /// the sound output chosen in Preferences (None = the system default), and the outputs last found
    out_device: Option<String>,
    /// the system's default output when last looked at (Backline follows it unless you picked one)
    sys_output: String,
    out_list: Vec<String>,
    /// the outputs that are Bluetooth (one of these going away pauses the music)
    out_bt: Vec<String>,
    /// the queue panel open over the album view
    art_queue: bool,
    /// visualizer settings: [0] the small one in the player, [1] the one in the album view
    viz: [viz::VizCfg; 2] = [viz::VizCfg::player(), viz::VizCfg::art()],
    viz_wave: Vec<f32> = vec![0.0; WAVE_N],
    show_lyrics: bool = true,
    /// Now Playing: when the mouse last moved (its controls fade a few seconds after), the side panel's tab (0 lyrics,
    /// 1 up next, 2 about, 3 loops), the blurred cover behind it (and the cover it was made from), Hardware's VU levels
    np_move_at: f64,
    np_tab: u8,
    np_blur: Option<egui::TextureHandle>,
    np_blur_for: String,
    vu: [f32; 2] = [0.0; 2],
    /// Hardware's Now Playing (an amp): what shows under its panel (0 meters, 1 the analyzer as light, 2 lyrics), the
    /// stereo correlation and K-weighted loudness its meters
    /// read (eased), its three small meters' needles, until when each peak light stays lit, its tolex and cloth
    hw_show: u8,
    /// Hardware's close-up on the cover and the deck: wanted, and how far in the view is (eased)
    hw_big: bool,
    hw_big_t: f32,
    /// (a test copy holding the view part of the way in, for pictures)
    hw_big_hold: bool,
    /// Hardware's Up Next screen scrolled: the first song shown (after the playing one) wanted and as shown, eased;
    /// the place it was for (a new song starts it over)
    hw_q_want: f32,
    hw_q_at: f32,
    hw_q_from: usize,
    /// the same for its credits and loops screens
    hw_c_want: f32,
    hw_c_at: f32,
    hw_l_want: f32,
    hw_l_at: f32,
    /// Tidal's credits for Hardware's CREDITS screen: the song's id, then what came back (None while loading)
    hw_credits: Option<(i64, Option<Result<Vec<(String, String)>, String>>)>,
    /// Hardware's reel deck (hw_deck.rs): where its tape is shown (0..1 of the song), how fast it moves (of the song
    /// a second), each reel's turn, the song it's for, the pinch roller's lift (0 pressed .. 1 away)
    hw_tape: f32,
    hw_tape_v: f32,
    hw_reel: [f32; 2],
    hw_tape_for: i64,
    hw_pinch: f32,
    /// (when the deck was last drawn: opened again after a while, its tape starts where the song is)
    hw_tape_t: f64,
    hw_corr: f32 = 1.0,
    hw_ms: f32,
    hw_need: [f32; 3] = [0.0, -1.2, -40.0],
    hw_peak: [f64; 2] = [0.0; 2],
    /// (the song's level so far, for 0 VU: its id, the sum of its loud moments' mean squares, how many)
    hw_ref: (i64, f64, u32) = (0, 0.0, 0),
    hw_tex: Option<[egui::TextureHandle; 2]>,
    /// Studio's Now Playing: what's on its screen (0 the cover and song, 1 lyrics, 2 up next, 3 about, 4 loops, 5
    /// visuals), which visuals (0 bars, 1 scope, 2 terrain), its cover printed in ink (the cover it's of, the picture,
    /// the one being made), the terrain's rows (newest first) and when the last was taken
    studio_np: u8,
    studio_vis: u8,
    studio_dith: HashMap<&'static str, (String, String, egui::TextureHandle, std::sync::Arc<egui::ColorImage>)>,
    /// a new cover dissolving in over the last in a Studio place: the two, and when it began
    studio_dith_anim: HashMap<&'static str, (std::sync::Arc<egui::ColorImage>, std::sync::Arc<egui::ColorImage>, f64)>,
    /// when Studio's covers were last switched between color and ink (the switch fades)
    studio_cover_at: f64 = -10.0,
    /// Up Next goes to the song playing on its next frame (opened, or its tab clicked again)
    q_jump: bool,
    /// how wide Now Playing's keys at the foot's right came out (the transport keeps clear of them)
    np_row_w: f32 = 330.0,
    /// the song playing was in sight in Up Next on its last frame
    q_cur_seen: bool = true,
    /// when the last frame was drawn (clock time): a long gap (the computer asleep) goes in the log
    last_frame_wall: Option<std::time::SystemTime>,
    studio_dith_busy: HashMap<&'static str, (String, f64)>,
    studio_terr: Vec<Vec<f32>>,
    studio_terr_at: f64,
    /// Studio's terrain: bands across and rows deep (right-click it)
    studio_terr_n: usize = 160,
    studio_terr_rows: usize = 160,
    /// Studio's terrain, right-click: the camera (0 still, 1 sway, 2 change angles), the mouse (0 nothing, 1 ripples,
    /// 2 look around, 3 both), and the ground rolling in slow waves
    studio_terr_cam: u8,
    studio_terr_mouse: u8,
    studio_terr_swell: bool,
    /// Studio's terrain, right-click: Wider Land, Walls, Horizon, Night (`studio_app::land` bits)
    studio_terr_land: u8,
    /// Studio's terrain's settings open (right-click it), with the terrain drawn small in them
    studio_terr_panel: bool,
    /// the terrain's motion: its own clock (runs while the song plays), when its last frame was, rows slid in so far,
    /// the view's lean toward the mouse, the ripples in the ground (across, rows deep, rows slid in then, born, height),
    /// and where and when the mouse last made one
    studio_terr_clock: f64,
    studio_terr_last: f64,
    // (how long the terrain takes to work out, seconds, smoothed: a slow computer draws it fewer times a second)
    studio_terr_cost: f32,
    studio_terr_pushed: u64,
    studio_terr_look: [f32; 2] = [0.0; 2],
    studio_terr_waves: Vec<(f32, f32, f64, f64, f32)>,
    studio_terr_mouse_at: (Pos2, f64) = (Pos2::ZERO, 0.0),
    /// the styles' right column, dragged wider or narrower (0: its own width), listening and practising
    style_col_w: f32,
    /// the styles' deck (Now Playing at the top of the column), dragged taller or shorter (0: its own height)
    style_deck_h: f32,
    style_prac_col_w: f32,
    fullscreen: bool,
    /// fullscreen was turned on inside the album view, so leaving the view also leaves fullscreen
    fs_by_art: bool,
    art_tilt: Vec2 = Vec2::ZERO,
    lyrics: Option<Lyrics>,
    lyric_scroll: f32,
    lyric_free: f32,

    liked: HashSet<i64>,
    q_drag: Option<usize>,
    /// how many songs right after the one playing you queued yourself (Play next / Add to queue): they play before
    /// the rest of the album, playlist or radio (staying next in line when you start another), and new ones you add
    /// go after them
    q_manual: usize,
    /// the copies you added (PLAY NEXT / ADD TO QUEUE), by their own number: they leave the queue once playing
    /// moves on past them; the last number given out
    q_added: HashSet<u64>,
    q_next: u64,
    /// a song you queued leaves the queue once playing moves on past it (Preferences)
    q_drop: bool = true,
    /// MY TRACKS: the sources turned off (by SOURCES key)
    mine_off: Vec<String>,
    /// MY TRACKS shows the songs split into stems instead of the liked ones
    mine_stems: bool,
    /// the metronome's own volume (0..1), apart from the main volume
    mt_vol: f32 = 0.8,
    sleep_at: Option<Instant>,
    sleep_mins: u32,
    mini: bool,
    /// the mini window's size, asked for again a moment after going mini (the title bar coming off can change it)
    mini_size_at: Option<(Instant, Vec2)>,
    /// when the linked computer was last asked for a newer Backline (SYNC)
    linked_upd_at: Option<Instant>,
    /// the full window's equalizer and playlist (show_eq, queue_hidden) while the mini player is on: the mini starts
    /// with both closed and opens its own, and leaving it brings these back
    mini_saved: (bool, bool) = (false, false),
    /// the skin stack the mini window was last sized for: (equalizer, playlist) under the deck
    mini_stack: (bool, bool) = (false, false),
    pinned: bool,
    saved_size: Vec2 = Vec2::ZERO,
    /// the window was maximized when the mini player came on
    saved_max: bool,
    /// the song is changing because the last one finished or was skipped (a queued copy then leaves the queue)
    advancing: bool,
    show_eq: bool,
    eq_gains: [f32; 10] = [0.0; 10],
    /// the equalizer's preamp, in dB (-12 to +12)
    eq_pre: f32,
    eq_on: bool,
    dirty: bool,
    last_save: Instant = Instant::now(),
    last_title: String,

    practice: bool,
    loop_a: Option<f32>,
    loop_b: Option<f32>,
    loop_on: bool,
    speed: u32 = 100,
    loops: HashMap<i64, (f32, f32)>,
    /// a loop asked for on the song about to start (one picked on the LOOPS page): the only way a song starts
    /// looping; otherwise it starts without one, even with a loop left on it last time
    loop_next: Option<(i64, (f32, f32))>,
    menu_t: f32,
    /// the colour new bookmarks get: None for a random one each time
    mark_col: Option<[u8; 3]>,
    // tracks are streamed, not kept; saving them to disk is switched on by hand
    keep_cache: bool,
    /// look over your YouTube and SoundCloud songs for ones to keep (at start, and after anything is added)
    keep_sweep: bool = true,
    cache_stats: (usize, u64) = (0, 0),
    cache_at: Instant = Instant::now(),

    // ---- sources, tunes, diary (see app/tune_ops.rs, ui/views.rs)
    store: store::Store = store::Store::load(),
    store_dirty: bool,
    store_saved: Instant = Instant::now(),
    /// SYNC: the code typed to link with another computer; songs brought in here this run (while linked, only these
    /// are kept on their own: ones that came in the sync download when they're played)
    sync_in: String,
    here: HashSet<i64>,
    /// DIARY: the notes being written, and the day they're for
    diary_note: (String, String) = (String::new(), String::new()),
    srcmap: HashMap<i64, Src>,
    sec: Sec = Sec::Tidal,
    /// the list last open in each group (MUSIC / PRACTICE), to come back to it
    last_music: Sec = Sec::Tidal,
    last_practice: Sec = Sec::Tunes,
    ed: Ed = Ed::default(),
    files_busy: bool,
    yt_busy: bool,
    yt_msg: String,
    yt_in: String,
    /// SOCIAL (0 Instagram, 1 TikTok, 2 Facebook): reading a link, what each page said, each page's link box
    soc_busy: bool,
    /// links to add, one at a time (YouTube's or SOCIAL's, as pasting each does): ones shared on your phone, and
    /// BACKLINE_SOC_ADD's (a post of those hearted once it's in)
    link_line: std::collections::VecDeque<(String, bool)>,
    /// the post being read in gets a heart once it's in (BACKLINE_SOC_ADD)
    soc_like: bool,
    soc_msg: [String; 3],
    soc_in: [String; 3],
    /// SOCIAL's tab you were on last (0 Instagram, 1 TikTok, 2 Facebook): where the side list's Social and the SOCIAL tab
    /// go back to
    soc_k: u8,
    sc_in: String,
    marker_drag: u8,
    /// Now Playing's seek bar: the loop end being dragged there (1: A, 2: B)
    bar_drag: u8,
    pan_off: f32,
    pan_len: f32,
    sc_msg: String,
    sc_busy: bool,
    sc_results: Vec<store::Ext>,
    sc_sets: Vec<(String, String)>,
    sc_cur: Option<String>,
    /// a playlist (by its link) asked about before it is taken off your playlists
    list_ask: Option<String>,
    upd: Option<update::Info>,
    upd_note: String,
    /// when the last update check found you up to date (seconds since 1970; 0: not yet), for "Checked 2 mins ago"
    upd_at: u64,
    upd_state: u8,
    last_active: Instant = Instant::now(),
    show_help: bool,
    palette_open: bool,
    palette_q: String,
    /// the palette's text selected whole (Ctrl+A): typing replaces it
    palette_all: bool,
    /// the diary's song opened (the day, the song): the loops worked on, how long
    diary_song: Option<(String, i64)>,
    /// the diary's summary under the day: 0 the week, 1 the month, 2 the year
    diary_span: u8,
    /// reading time counts in the diary's charts and totals
    diary_reading: bool = true,
    /// the saved loops: the words they're filtered by, how they're sorted (0 newest, 1 name, 2 time spent, 3 song),
    /// and only the starred ones
    loops_filter: String,
    loops_sort: u8,
    palette_sel: usize,
    palette_frame: u32,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    menu_keep: Option<Box<dyn std::any::Any>>,
    fs_cmd_at: Option<Instant>,
    art_op: f32 = 0.9,
    show_prefs: bool,
    auto_restart: bool,
    /// the opening sound: 0 off, 1 Backline's chime, 2 the file below
    intro: u8 = 1,
    intro_file: Option<String>,
    /// which of Backline's opening sounds (intro::SOUNDS)
    intro_sound: u8,
    binds: Vec<Option<egui::Key>> = prefs::default_binds(),
    rebinding: Option<usize>,
    bind_note: String,
    /// the running tour: (0 general / 1 practice, step)
    tour: Option<(u8, usize)>,
    /// what was showing when the tour began (album view, practice mode, MORE and its tab), put back after
    tour_restore: Option<(bool, bool, bool, u8)>,
    /// what was playing before the tour (it plays its own song), put back when it ends
    tour_play: Option<tour::TourPlay>,
    /// recording a demo of a tour (BACKLINE_DEMO), and the tour's song, the demo library's only track
    demo_rec: Option<tour::DemoRec> = tour::demo_kind().map(tour::DemoRec::new),
    demo_track: Option<Track>,
    /// Windows' media controls, showing the song and whether it plays
    media: Option<media::Controls>,
    /// previous / play-pause / next under the taskbar thumbnail (put on a moment after start, once its button exists)
    thumb: Option<media::ThumbBar>,
    thumb_tried: bool,
    tour_seen: bool,
    /// the names under the window icons at the top of the side list
    icon_names: bool,
    /// the very first run: Backline's sleek look goes on once the window is up
    first_look: bool,
    /// the library's own zoom (ctrl + wheel or ctrl +/- over it)
    lib_zoom: f32 = 1.0,
    /// where the library is (ctrl +/- over it zoom it, not the app)
    lib_rect: Rect = Rect::NOTHING,
    help_tab: usize,
    /// (track id, cents from A440, confidence) from the tuning check
    tuning: Option<(i64, i32, f32)>,
    tuning_busy: bool,
    upd_checked: Option<Instant>,
    new_pl: String,
    /// LISTS > PLAYLISTS: a playlist link pasted in, and whether one is being read
    pl_link: String,
    /// shared playlists (app/shared_ops.rs): the name you go by in them, the last message heard (seconds since
    /// 1970), when they were last looked at for changes, when this side last said what it has in each (by code),
    /// a friend's code being typed, a song link being pasted, and whether one is being read
    shared_name: String,
    shared_since: i64,
    shared_looked: f64,
    shared_hellos: std::collections::HashMap<String, f64>,
    shared_join: String,
    shared_link: String,
    shared_adding: bool,
    pl_importing: bool,
    /// your playlists from Apple's Music app (a Mac): being brought in; offered once (the offer showing now)
    music_importing: bool,
    music_offered: bool,
    music_offer: bool,
    pl_open: Option<usize>,
    /// what the queue was started from (a page's name, as a radio's), to name a playlist made of it
    queue_from: String,
    /// a short message over the library ("Added to ..."), and when it came
    toast: Option<(String, f64)>,
    /// a song about to go in a playlist it's in already: asked about first
    pl_dupe: Option<new_playlist::PlDupe>,
    /// a whole long list about to go in the queue (its name, its songs, next or at the end): asked about first
    queue_ask: Option<(String, Vec<Track>, bool)>,
    /// saving the queue as a playlist when it holds songs you added and a list you were playing: which one
    queue_save: Option<new_playlist::QueueSave>,
    /// ADD TO PLAYLIST, while it's open; what's typed to find a playlist; the side picked last (Tidal or Backline)
    pl_picker: Option<new_playlist::Picker>,
    pl_find: String,
    pl_last_tidal: bool = true,
    /// songs from the other computer: the copying, its list as shown here, a song whose file is there (asked about),
    /// what to do with such a song (0 ask, 1 play from there, 2 save a copy), whether ALWAYS is ticked, how many files
    /// were last shared with it, whether the last copy was only to play now, and FILES' sources (this computer's
    /// songs, that computer's: either or both)
    copying: Arc<peer_files::Copying> = Arc::new(peer_files::Copying::default()),
    peer: peer_files::PeerView = peer_files::PeerView::default(),
    peer_ask: Option<(Track, String)>,
    peer_play: u8,
    peer_always: bool,
    shared_n: usize = usize::MAX,
    copying_last_for_now: bool,
    files_there: bool,
    files_here: bool = true,
    /// your own Tidal playlists (None until asked for), and whether they are being fetched
    tidal_lists: Option<Vec<(String, String)>>,
    /// the New Playlist panel, while open
    new_pl_dlg: Option<new_playlist::NewPl>,
    tidal_lists_busy: bool,
    /// the name typed for a new Tidal playlist (MY LIBRARY > LISTS)
    tidal_new_name: String,
    /// the words your Tidal library is filtered by (empty: all of it)
    lib_filter: String,
    yt_results: Vec<store::Ext>,
    /// the opened playlist's name, and whether its songs are shown (it starts folded up)
    yt_title: String,
    yt_cur: Option<String>,
    /// YouTube search (the YouTube page's box): what was searched, how many videos were asked for, the ones found,
    /// and whether their page is open (a grid of videos, `yt_browse::results_page`)
    yt_q: String,
    yt_n: usize,
    yt_found: Vec<store::Ext>,
    yt_browse: bool,
    /// a new search's results: their page shown from the top
    yt_scroll_top: bool,
    offline: bool,
    new_tune: String,
    tune_open: Option<usize>,
    /// STUDY on a tune's page (only with THE CHORD BOOK; data/study.rs, ui/study.rs; what you set there is kept with
    /// the tune, `Tune.study`): the tab the page shows (0 TUNE, 1 STUDY), the chord on the neck and the tune it's for;
    /// PLAY THROUGH while it plays, when the tab was last drawn (leaving it stops it), and the band under it as last
    /// rendered (for which chart, tempo, style and levels)
    tune_tab: u8,
    study_sel: usize,
    study_for: String,
    study_play: Option<crate::views::study_tab::StudyPlay>,
    study_seen: Instant = Instant::now(),
    study_band: Option<(u64, std::sync::Arc<Vec<i16>>)>,
    edit_ver: Option<usize>,
    del_arm: bool,
    pick: Option<Track>,
    look_busy: bool,
    look_for: String,
    look_tracks: Vec<(Track, u32)>,
    /// the tune's proper name, guessed from what LOOK UP found: (for which name, how many found, the guess)
    name_guess: (String, usize, Option<String>) = (String::new(), 0, None),
    /// tunes whose guessed name you said KEEP to (their names as kept)
    name_kept: Vec<String>,
    f_tune: String,
    f_mins: String,
    f_bpm: String,
    f_note: String,
    show_form: bool,

    // ---- practice tools
    wave: (i64, Option<Vec<u8>>) = (0, None),
    /// The playing song's fine outline (a low and high per millisecond), held only while it plays.
    wave_fine: (i64, Option<Vec<[i8; 2]>>) = (0, None),
    /// how bright the song sounds, 50 times a second (`sources::wave_data`), for the waveform's coloured drawing
    wave_tone: Vec<u8>,
    /// the library hidden: just the player's column (with a skin, the window narrowed to it)
    lib_hidden: bool,
    /// the window's width (and whether it filled the screen) before the library was hidden, to come back to
    lib_shown_w: Option<(f32, bool)>,
    more: bool,
    /// stems: 0 idle, 1 downloading the tool, 2 splitting a track
    stem_busy: u8,
    /// the split going on: the song, and whether it's guitar and piano taken out of its four
    stem_job: Option<(Track, bool)>,
    /// the songs waiting to split after it (the same), first in line first
    stem_line: Vec<(Track, bool)>,
    stem_on: stems::On = stems::ALL,
    /// focus timer: 0 idle, 1 focus block, 2 break, 3 break over, 4 held (paused, or brought back after a restart)
    pomo: u8,
    /// held: the seconds left and which part it was (1 focus, 2 break)
    pomo_left: u64,
    pomo_was: u8 = 1,
    pomo_end: Option<Instant>,
    pomo_focus: u32 = 25,
    pomo_break: u32 = 5,
    pomo_cycles: u32 = 4,
    pomo_n: u32 = 1,
    pomo_flash: Option<Instant>,
    timer_open: bool,
    metro_open: bool,
    /// the tuner's panel, and the tuner as it runs (the mic, the note held)
    tuner_open: bool,
    tn: tools::Tuner,
    bpm: u32,
    count_in: u32,
    taps: Vec<Instant>,
    trainer: bool,
    trainer_step: u32 = 5,
    trainer_n: u32 = 4,
    passes: u32,
    last_wraps: u32,
    /// when the loop last went round (practice time counts only while it keeps doing so)
    last_wrap_at: Option<Instant>,
    /// pitch shift in cents (100 = a semitone)
    semis: i32,
    /// the pitch as typed in its box
    pitch_text: String,
    /// PITCH: the fine tuning as typed (cents, or an A like 445hz)
    pitch_fine_text: String,
    /// the A you play at (Hz: 440, 442, 432...), and what's typed for it and for the record's A
    my_a: f32 = 440.0,
    my_a_text: String,
    rec_a_text: String,
    chan: u32,
    acc: f32,
    acc_at: Instant = Instant::now(),
    last_cap: Instant = Instant::now(),
    /// the queue kept with where you are last time (its address: the same queue isn't made again)
    last_q: usize,
    /// the song and stems NOTES last tried (one that couldn't be read isn't tried again each frame)
    notes_tried: (i64, u8) = (0, 0),
    sec_name: String,
    pending_seek: Option<f32>,
    /// a Tidal page to open again once the library is in, after a restart for a new build (app/resume.rs)
    resume_card: Option<Card>,
    /// LOOPS shows every song with a loop (else just this week's)
    loops_all: bool,
    /// LOOPS grouped under their songs (else every loop on its own, newest first)
    /// LOOPS shows: 0 loops and bookmarks, 1 loops, 2 bookmarks
    loops_show: u8,
    /// the song open on the LOOPS page (None: the one playing, else the first)
    loops_pick: Option<i64>,
    /// the loop being renamed / noted in LOOPS (song id, which), and what is typed
    clip_edit: Option<(i64, usize)>,
    /// a bookmark being renamed or given a note on the LOOPS page: (song, which one); its words in clip_name/clip_note
    mark_edit: Option<(i64, usize)>,
    /// where that loop's or bookmark's editor is open: the practice panel (true) or the LOOPS page
    edit_in_practice: bool,
    clip_name: String,
    clip_note: String,
    clip_group: String,
    /// a loop waiting to be deleted from the practice panel (song, which), asked first
    loop_ask: Option<(i64, usize)>,
    /// LOOPS > GROUPS: the group being renamed (and the name typed), the one asked to delete, a new one's name
    grp_edit: Option<String>,
    grp_name: String,
    grp_ask: Option<String>,
    grp_new: String,
    /// LOOPS: shown as each loop (0), by song (1) or by group (2); the new group name box open
    loops_mode: u8,
    /// export / import waiting in its preview panel: (importing, the file's contents)
    share_view: Option<(bool, store::Share)>,
    /// what's ticked in that preview: songs (their loops) and playlists (by name); None until the panel opens
    share_pick: Option<(HashSet<i64>, HashSet<String>)>,
    /// PREFERENCES > SHARE WITH A FRIEND: the pieces left out of a pack (all in to begin with), and loops and playlists in it
    pack_off: Vec<String>,
    pack_loops: bool = true,
    /// a pack being opened: its pieces, ticked or not
    pack_in: Option<pack::Opened>,
    /// the WHAT'S NEW panel's notes (open while Some), and the last version you saw them for
    news: Option<Vec<(String, String)>>,
    seen_build: u64,
    grp_adding: bool,
    /// LOOPS > GROUPS: the group whose page is open ("" for the loops in no group)
    grp_open: Option<String>,
    sel_anchor: Option<f32>,
    exporting: bool,
    /// EXPORT's panel open; what it saves (EXPORT_AS), the whole song rather than the loop, the folder (None: Saved
    /// loops), the last file saved; the file type (`encode::Kind::ALL`'s place)
    export_open: bool,
    export_pick: usize,
    export_type: usize,
    /// the playing song's sound tracks when its file has more than one (a video: OBS's mix, call and microphone,
    /// or two languages): its id, the file's fingerprint, their names, the one playing (`decode::set_pick`)
    sound: Option<(i64, u64, Vec<String>, usize)>,
    /// Files > + ADD > From Dropbox: the box's state (`dropbox_ui`)
    dbx: crate::dropbox_ui::Dbx,
    export_whole: bool,
    export_dir: Option<std::path::PathBuf>,
    export_last: Option<std::path::PathBuf>,

    // ---- lead sheet
    rtab: u8,
    chart_tr: i32,
    /// bars picked on the lead sheet by dragging across them: the band loops just these (first, last)
    chart_sel: Option<(usize, usize)>,
    /// the bar a drag across the lead sheet started on
    chart_drag: Option<usize>,
    chart_edit: bool,
    /// the CHORDS tab: which side (find / name), the chord typed, the notes clicked on the neck and the piano,
    /// and guitar shapes already worked out
    chords_tab: u8,
    /// THE CHORD BOOK in a window of its own (popped out), where that window is (x, y, width, height, in points), and
    /// whether it's being drawn there this frame
    cb_pop: bool,
    cb_pop_rect: Option<[f32; 4]>,
    cb_in_window: bool,
    /// this frame, the page's path ("Chords › Shapes › Chord Book") is shown over the page: CHORDS and LINES leave out
    /// their own rows of tabs (the path does their work)
    path_on: bool,
    /// how far the side list is scrolled (a window too short for all its places)
    nav_off: f32,
    /// the page's own name, as its path ends (Streaming writes it big under the path)
    path_title: String,
    /// the chord stepped to in WALK THE CHANGES
    vc_step: usize,
    /// the chord finder's funnel: the root and the kind of chord picked
    cf_root: Option<i32>,
    cf_fam: Option<usize>,
    /// BUILD YOUR OWN cluster: how many notes, each step (true = a semitone), the note it starts on
    cb_size: u8 = 3,
    cb_steps: [bool; 4] = [true, false, true, false],
    cb_lo: i32,
    chord_q: String = "Dm7".to_string(),
    an_frets: [Option<u8>; 6] = [None; 6],
    /// your grip waiting to be deleted (chord key, which), asked to confirm first
    grip_ask: Option<(String, usize)>,
    /// laying down a grip for this chord (key, name as shown), from the finder
    grip_for: Option<(String, String)>,
    /// the analyzer's SAVE GRIP AS panel: open, the name, and the funnel's root / kind / type
    gs_open: bool,
    gs_name: String,
    gs_pick: (usize, usize, usize) = (0, 2, 0),
    /// how chord names are written, the details panel, the neck's size, how strong the hover rings are
    chord_sp: theory::Spelling = theory::Spelling { slash: true, ..theory::Spelling::default() },
    chord_details: bool,
    /// the CLUSTERS tab: key, parent scale, notes in the cluster, string set, the degree on show
    cl_key: i32,
    cl_scale: usize,
    cl_view: u8,
    cl_semi: bool = true,
    cl_low: i32 = 11,
    cl_bass: i32,
    /// FIXED CLUSTER's own bass, and FIXED BASS's own cluster (its lower note), so walking one tab leaves the other be
    fc_bass: i32,
    fb_low: i32 = 11,
    cl_changes: String = "Dm7b5 G7 Cmaj7 Gbm7b5 Fm7 Em7 Ebdim7 Dm7 G7 Cmaj7".to_string(),
    cl_chord: usize,
    /// CLUSTERS: the mode on show in SCALES; the voicing on the neck in BUILD and its name
    cl_mode: usize,
    /// TRIADS / MOVES: the page, key, triad quality, strings (3 and 4 note), the shape picked, start position,
    /// typed changes, the bass under a triad; the move, its dip, mode and stack; a move playing (start, step times)
    tr_page: u8,
    tr_root: i32,
    tr_q: usize,
    tr_set: usize,
    tr_set4: usize,
    tr_sel: usize,
    /// TRIADS > MAP: every note of the triad lit on the whole neck, under the shapes
    tr_whole: bool = true,
    tr_pos: u8 = 1,
    tr_prog: String = "1 4 5 1".to_string(),
    tr_bass: i32 = 2,
    mv_page: u8,
    mv_move: usize,
    mv_dip: bool,
    mv_parent: usize,
    mv_mode: usize = 1,
    mv_stack: u8,
    mv_motion: u8,
    mv_pedal: bool = true,
    mv_play: Option<(Instant, Vec<f32>)>,
    /// PROGRESSION LAB: the chord picked, SNAP (0 off, 1 8ths, 2 16ths, 3 triplets), TAP TIMING running, a line
    /// about it, playing (start, chord times), an edge being dragged (chord, its beats then, where the drag began,
    /// a beat's width), the Lab holding the metronome's sound for its clicks, the metronome on, and how a linked loop
    /// is heard (on its own, or the record's loop)
    lab_sel: usize,
    lab_snap: u8 = 2,
    lab_run: Option<lab::LabRun>,
    lab_note: String,
    lab_play: Option<(Instant, Vec<f32>)>,
    lab_drag: Option<(usize, f32, f32, f32)>,
    lab_clicks: bool,
    lab_metro: bool = true,
    lab_with_loop: bool,
    /// PLAY over the linked loop: the record plays and the page follows it
    lab_loop_play: bool,
    lab_repeat: bool,
    /// TAP TEMPO's taps so far
    lab_tempo_taps: Vec<Instant>,
    /// the tab open: 0 Chords, 1 Timing, 2 Written Out
    lab_tab: u8,
    /// over the record, PLAY or TAP TIMING waiting for the song to get going (since when; then the metronome's four
    /// clicks before the first chord), and LINE UP being dragged (where the first chord was, where the drag began)
    lab_count: Option<Instant>,
    /// HEAR MY CHORDS over the record: on, when the pass laid down last starts (its first chord), and where the song
    /// was last frame (to notice a jump)
    lab_loop_chords: bool = true,
    /// MY CHORDS' volume (0..1; the song keeps the player's)
    lab_vol: f32 = 1.0,
    /// THE CHORD BOOK (CHORDS > SHAPES, only when chord_book.txt is in Backline's folder): the book once read (None:
    /// no file), whether it has been read, and the string set and family open
    cb_book: Option<std::sync::Arc<crate::chord_book::Book>>,
    cb_tried: bool,
    cb_set: usize,
    cb_fam: usize,
    /// CARDS or WALK; in WALK the voicing shown (its place in his order), the slide to it under way (since when,
    /// from which grip), AUTO walking on (since the last step), and hearing each voicing as you walk to it
    cb_view: u8,
    cb_at: usize,
    cb_anim: Option<(Instant, [Option<u8>; 6])>,
    cb_auto: Option<Instant>,
    cb_sound: bool = true,
    /// WALK hides the note names and degrees (a quiz: play it, say them, then show), and the step shown anyway
    cb_hide: bool,
    cb_shown: Option<usize>,
    /// WALK's order in a family that starts from its stations: 0 the lesson's (the stations first, each again where
    /// the walk turns to it), 1 by station (each once, the chords built from it after it)
    cb_order: u8,
    /// a rule tried on the neck: (the step, the rule)
    cb_try: Option<(usize, usize)>,
    /// HOW IT WORKS: the step of his chain on the neck
    cb_demo: usize,
    /// RULES shows all of them (else the core ones)
    cb_more_rules: bool,
    /// the voicings you starred (chord_book_stars.json, read when first needed; None again when SYNC brings it)
    cb_stars: Option<Vec<String>>,
    /// 2-5-1: the key (a pitch class; None = the set's own), minor (ii-V-i), the grip the 2 starts on, the other
    /// choices taken for the 5 and the 1 (0 = the nearest), and the chord on the neck
    cb_cad_key: Option<i32>,
    cb_cad_minor: bool,
    cb_cad_start: usize,
    cb_cad_pick: [usize; 2] = [0, 0],
    cb_cad_step: usize,
    /// TYPES: the chord type (in chord_book::CHORD_TYPES; m7b5 to start) and the root its grips are moved to; the
    /// place in the other walk (WALK's while TYPES is open, and the other way round); after OPEN on another string set,
    /// the notes of the chord to land on there
    cb_type: usize = 5,
    cb_type_root: i32,
    cb_type_at: usize,
    cb_type_want: Option<Vec<i32>>,
    lab_pass: Option<Instant>,
    lab_last_pos: Option<(Instant, f32)>,
    lab_line_drag: Option<(f32, f32)>,
    /// when the Lab's page was last drawn (its clicks and TAP TIMING stop when you go elsewhere)
    lab_seen: Option<Instant>,
    /// UNDO: the bench as it was before each change (newest last), and as it was after the last frame
    lab_undo: Vec<store::LabProg>,
    lab_was: Option<store::LabProg>,
    /// VOICINGS: SHAPES or WALK THE CHANGES
    vc_page: u8,
    /// READING: key, position, rhythm level, bars, time (0 4/4, 1 3/4), tempo, the helps shown, the line, and a
    /// play-through (start, note times, only clicks?, length)
    rd_key: usize,
    rd_pos: usize = 1,
    rd_level: usize,
    rd_bars: usize = 1,
    rd_time: usize,
    rd_bpm: u32 = 70,
    rd_tab: bool,
    rd_names: bool,
    rd_map: bool,
    rd_line: Option<crate::reading::Reading>,
    /// the instrument the made-up line was made for
    rd_for: &'static str,
    rd_play: Option<(Instant, Vec<(f32, usize)>, bool, f32)>,
    /// reading time: when you last started or finished a line (pauses up to two minutes between lines count), and
    /// the part of a second not yet written to the diary
    rd_active: Option<Instant>,
    rd_acc: f32,
    /// READING > THE BOOK: which tab, the book (read once), what could not be read, the lesson, piece and part on
    /// show, and which piece the tempo was set for
    rd_mode: u8,
    rd_book_loaded: bool,
    rd_book: Vec<crate::reading::Lesson>,
    rd_errs: Vec<String>,
    rd_lesson: usize,
    rd_piece: usize,
    rd_part: usize,
    rd_tempo_for: (usize, usize) = (usize::MAX, 0),
    /// what is playing, to carry on at a new tempo: (part, other part, only clicks, from beat, count-in length, secs a beat)
    rd_ctx: Option<(crate::reading::Reading, Option<crate::reading::Reading>, bool, f32, f32, f32)>,
    rd_bpm_text: String,
    /// a duet shown as both staves
    rd_both: bool = true,
    /// how far the music is magnified
    rd_zoom: f32 = 1.0,
    /// which reading guide is open
    rd_guide: u8,
    /// the book's markings on the music (fingers, strings, pick strokes...)
    rd_marks: bool = true,
    /// made-up lines: the position's fingering written over the notes
    rd_fingering: bool = true,
    cb_frets: [Option<u8>; 6] = [None; 6],
    cb_name: String,
    vc_family: u8 = 4,
    vc_root: i32,
    vc_type: usize,
    vc_set: usize,
    pass_pair: usize,
    /// LINES: which tab, the Slonimsky division / kind / pattern / first note / direction / octave up
    ln_tab: u8,
    /// PENTATONICS: key, major or minor, the box shown (5 = the whole neck), the blue note and in-between notes,
    /// labels (degrees, notes, fingers), the exercise, its string, and what it is played over
    pn_root: i32 = 9,
    pn_box: u8,
    pn_blue: bool,
    pn_between: bool,
    pn_label: u8,
    pn_ex: u8,
    pn_string: u8 = 5,
    /// which box counts as box 1 (0: the one with its root on the 6th string, first finger)
    /// NUMBERING, kept for each tab by where position 1's root sits (empty: the usual one)
    pn_num: String,
    /// SCALES: the family the scale list shows (empty: the scale's own)
    pf_fam: String,
    /// SCALES, playing a position: all of it (0), or 1 or 2 octaves from its lowest root
    pf_range: u8,
    pf_num: String,
    ar_num: String,
    /// PENTATONICS & MORE: the family (0 pentatonic, 1 hexatonic, 2 diminished), the scale in it, notes per string
    pn_fam: u8,
    pn_scale: u8,
    pn_nps: u8 = 2,
    /// SUPERIMPOSE: the chord (root, quality), suggestions or any shape, the suggestion picked, the shape and its
    /// root (from the chord's root), and what the line is played over
    si_root: i32,
    /// SUPERIMPOSE: the chord's kind and which chord (as in FIND A CHORD), and the scale it is heard in
    si_fam: u8,
    si_chord: u8 = 4,
    si_scale: u8,
    /// what a line is played over (LINES and SCALE HARMONY): nothing, a drone, the chord, the band
    ln_over: u8 = 3,
    // G melodic minor, its Bb maj7#5 picked
    hm_parent: u8 = 1,
    hm_key: i32 = 7,
    hm_stack: u8 = 1,
    hm_deg: u8 = 2,
    hm_solo: u8,
    hm_vamp: Vec<u8>,
    /// EAR: the drill, the question, this session
    ear: ear::Ear,
    /// EAR > NOTES ON THE NECK as it runs; and whether My Plan's block on now has it in it
    nn: neck_notes::NeckDrill,
    nn_inline: bool,
    /// EAR > EAR AND VOICE's three drills as they run (the question, the mic, the drone...)
    esp: esperanto::Esp,
    /// LINES > ATONAL: your lines (from the private file) or generated ones, the note being fixed, the generator's
    /// choices
    at: atonal::AtState,
    /// DIARY > MY PLAN: your own plan (from the private file), the week looked at, today's session timer
    plan: plan::PlanState,
    si_any: bool,
    si_pick: u8,
    si_kind: u8,
    si_kroot: u8 = 7,
    /// TRIAD PAIRS: over a chord or through changes; a suggested pair or any two triads; the suggestion picked;
    /// the two triads picked (root, kind); where (0 in a position, 1 on a string set, 2 anywhere); the position
    /// (numbered as SCALE FINGERINGS numbers them; their count = every one in turn); the string set (from the top
    /// down); the exercise; the changes (0 the open tune when there is one, then the set ones) and their key
    tp_mode: u8,
    tp_any: bool,
    tp_pick: u8,
    tp_a: (i32, u8) = (2, 0),
    tp_b: (i32, u8) = (4, 1),
    tp_where: u8,
    tp_pos: u8,
    tp_strings: u8,
    tp_ex: u8,
    tp_prog: u8,
    tp_key: i32,
    /// SCALE FINGERINGS: the scale (by name), key, system (0 five positions, else notes a string), the position
    /// shown (its count = the whole neck), labels, which shape is position 1 (255: the one rooted on the 5th
    /// string), the starred scales, and shifting through them all
    pf_scale: String = "Ionian (Major)".to_string(),
    pf_root: i32,
    pf_sys: u8,
    pf_pos: u8,
    pf_label: u8,
    pf_stars: Vec<String>,
    /// what SCALES plays: 0 this position up and down, 1 every position in turn, 2.. a pattern (3rds, 4ths...)
    pf_play: u8,
    /// CHORD MELODIES: SONGS or MOVES; the transcriptions listed; the moves kept (and read yet); the tune open and
    /// read; its tempo; what is shown (chord names, grips, staff, tab, note names); playing (since, from, to in
    /// quarter notes); looping; the bars to play; the beat picked (and the one shift-clicked); the moves' filters
    /// and their key
    cm_tab: u8,
    cm_list: Option<Vec<(std::path::PathBuf, String)>>,
    /// when the transcriptions folder was last read
    cm_list_at: Instant = Instant::now(),
    cm_moves: Vec<transcription::Move>,
    cm_moves_read: bool,
    cm_file: Option<std::path::PathBuf>,
    cm_loaded: Option<(std::path::PathBuf, Arc<transcription::Tune>)>,
    /// the moves spotted in the tune open (worked out once per tune)
    cm_found: Option<(std::path::PathBuf, Vec<(usize, (usize, usize), (usize, usize))>)>,
    cm_bpm: u32 = 90,
    cm_show: [bool; 5] = [true; 5],
    cm_play: Option<(Instant, f32, f32)>,
    cm_loop: bool,
    cm_from: usize,
    cm_to: usize = usize::MAX,
    cm_sel: Option<(usize, usize)>,
    cm_sel2: Option<(usize, usize)>,
    cm_kind: u8,
    cm_star_only: bool,
    cm_shift: i32,
    /// the move open under the list
    cm_open: Option<usize>,
    /// the moves spotted, marked over the bars (all kinds, or one); the one clicked
    cm_marks: bool = true,
    cm_mark_kind: u8,
    cm_mark: Option<usize>,
    /// CHORD MELODIES: the beats being dragged over (from, to); the tune open has its chord names worked out
    cm_drag: Option<((usize, usize), (usize, usize))>,
    cm_named: bool,
    /// COLTRANE CELLS THROUGH A TUNE: which cell
    ct_cell: u8,
    /// the current loop: the diary key it was last kept under (its ends move with it until it is cleared or another is
    /// picked), and the saved loop it is (song, which), if one
    loop_ident: Option<String>,
    loop_saved: Option<(i64, usize)>,
    /// CHORD MELODIES: the spotted moves you removed
    cm_hidden: Vec<transcription::Hidden>,
    /// MOVES: a move playing (since, seconds a beat, which)
    cm_mplay: Option<(Instant, f32, usize)>,
    /// the panel's step cursor: (what is looked at (its first beat, the saved move), the beat)
    cm_cursor: Option<(((usize, usize), Option<usize>), (usize, usize))>,
    /// ARPEGGIOS: from a scale's chords or any chord; the key (or root); the scale; its degree; the chord kind; the
    /// position shown; what is played; what it is played over; the line through a tune
    ar_src: u8,
    ar_root: i32,
    ar_scale: u8,
    ar_deg: u8 = 1,
    ar_q: u8,
    ar_pos: u8,
    ar_ex: u8,
    ar_tune: u8,
    /// the grip clicked in the panel (the panel's first beat, which grip)
    cm_step: Option<((usize, usize), usize)>,
    /// a line played over something (0 nothing, 1 drone, 2 chord, 3 band) and that chord's notes; None for plain lines
    ln_backing: Option<(u8, Vec<i32>)>,
    /// a line over changes (TRIAD PAIRS): the chart the band plays (its text, its bars in play order), and each
    /// chord in turn - its notes, voiced low, and how many beats it lasts - for the drone and the strummed chord
    ln_prog: Option<(String, Vec<usize>, Vec<(Vec<i32>, f32)>)>,
    /// SLONIMSKY'S DIARY: the book's pattern open, the note it starts on (0 = C, as written), played backwards
    ln_at: usize,
    ln_root: i32,
    ln_back: bool,
    /// what SHUFFLE picks from: 0 the whole book, 1 this chapter, 2 favorites
    ln_shuffle: u8,
    /// the tempo and notes-a-beat being typed
    ln_bpm_text: String,
    ln_sub_text: String,
    /// the ABOUT THIS PATTERN panel open
    ln_about: bool,
    /// the HOW THESE PATTERNS WORK panel open
    ln_how: bool,
    /// with no pattern book: the octave division, the way notes are added, the pattern
    sl_div: usize,
    sl_kind: usize,
    sl_pat: usize,
    /// tempo, notes to a beat, round and round, and the line being played (for the diary's count)
    ln_bpm: u32 = 80,
    ln_sub: u8 = 2,
    ln_loop: bool = true,
    ln_playing: String,
    /// SCALES: the range and direction of its patterns
    sc_oct: usize = 2,
    sc_dir: usize = 2,
    /// the last sequence played, to go round again
    seq_last: Option<Vec<Vec<i32>>>,
    /// CHORDS > PROGRESSIONS: the family shown, key, minor, 7th chords, all twelve keys, one being typed
    prog_fam: usize,
    prog_key: i32,
    prog_minor: bool,
    prog_7: bool = true,
    /// the progression clicked, asking whether it goes on the lead sheet (group, row)
    prog_ask: Option<(usize, usize)>,
    prog_new: String,
    /// a practice progression on the lead sheet instead of a tune: (title, chart)
    prac_chart: Option<(String, String)>,
    /// a chord sequence playing: (started, seconds a chord, which list, chords)
    seq_play: Option<(Instant, f32, String, usize)>,
    /// the song whose info is being edited: its id, the title and the artist as typed
    edit_info: Option<(i64, String, String)>,
    /// EDIT INFO for a song of yours (a file, YouTube, SoundCloud): its album, and a file's name (renamed on disk when
    /// changed)
    edit_extra: (String, String) = (String::new(), String::new()),
    /// CHOOSE A COVER open for a file of yours
    cover_pick: Option<crate::cover_pick::CoverPick>,
    /// DIARY: which page (0 diary, 1 routine, 2 listening, 3 masters); LISTENING on gospel
    diary_tab: u8,
    /// TUNES: yours (0) or the recommended ones (1), jazz or gospel; a recommended tune being looked at (its chart
    /// goes on the lead sheet without becoming one of yours)
    tunes_tab: u8,
    tunes_gospel: bool,
    /// LISTENING: guitarists only
    listen_guitar: bool,
    preview_tune: Option<String>,
    listen_gospel: bool,
    /// TRAINER: after the passes, up a 4th (through 12 keys) rather than faster; keys done so far; the pitch it
    /// started from (put back when it stops)
    trainer_keys: bool,
    keys_done: u32,
    keys_home: i32,
    /// ALL TAKES open; a take asked about before it is deleted
    takes_open: bool,
    take_ask: Option<i64>,
    /// key and BPM being typed in the edit info panel
    edit_kb: (String, String) = (String::new(), String::new()),
    /// the Skins page's side: 0 Backline's own looks, 1 Winamp skins
    skins_side: u8,
    neck_zoom: f32 = 1.0,
    ghost_alpha: f32 = 0.7,
    /// the analyzer's reading: the one picked (click), the one hovered
    an_pick: Option<String>,
    an_hover: Option<String>,
    shape_cache: HashMap<String, Vec<[Option<u8>; 6]>>,
    /// the bar being edited by click in the chart: which bar, and its chords as typed
    bar_edit: Option<(usize, String)>,
    chart_busy: bool,
    chart_sugg: Vec<String>,
    chart_q: String,
    live_q: String,
    live: Option<(String, String, String)>,
    chart_live: bool,
    chart_pick: Option<usize>,
    mtab: u8,
    /// RECORD: the sound coming in while a take runs, when it started, the input picked, the inputs found
    rec_buf: Option<Arc<std::sync::Mutex<record::InBuf>>>,
    rec_t0: Option<Instant>,
    rec_dev: Option<String>,
    rec_devs: Vec<String>,
    /// the tune the take goes with (0 = free play, else the tune's index + 1); the band starts with it
    rec_tune: u32,
    rec_band: bool = true,
    /// the last take (its mixed version's id) and whether it has been listened to; KEEP / DELETE asked
    rec_last: Option<(i64, bool)>,
    rec_ask: bool,
    /// Diary: month shown (year, month; 0 = this month) and the day picked (days since 1970; 0 = today)
    diary_ym: (i32, u32) = (0, 0),
    diary_sel: i64,
    /// DIARY: the picked day's times can be changed, and practice added by hand (what, minutes)
    diary_edit: bool,
    /// DIARY: ALL NOTES open, and how many days' notes it shows (0 = the day's notes box)
    diary_all: usize,
    /// ALL NOTES: the search; the filter ("*" the starred days, or a #tag); a year, a month or a day at a time (0, 1,
    /// 2) and a day inside the one shown (0: today); all the tags shown (not only the five used most); the calendar
    /// page turning (when, which way, the page before)
    notes_q: String,
    notes_filter: Option<String>,
    notes_mode: u8 = 1,
    notes_tags_all: bool,
    notes_flip: Option<(f64, i8, [String; 3])>,
    /// the diary calendar's page turning to another month: when, which way, the page it turns from
    diary_cal_flip: Option<(f64, i8, [String; 3])>,
    /// how many days fit the search and the filter (for ALL NOTES' heading)
    notes_fit: usize,
    /// DIARY: the notes box sliding to another day (when it started, whether to a later day, the old day's words)
    diary_flip: Option<(f64, bool, String)>,
    diary_add: (String, String) = (String::new(), String::new()),
    /// DIARY: the journal entry being changed (its place in the store's entries)
    entry_edit: Option<usize>,
    mt: band::Metro = band::Metro::default(),
    mt_bpm: u32 = 100,
    mt_add: f32,
    mt_step_at: Instant = Instant::now(),
    mt_sig: u64,
    mt_group: usize,
    vol_before: f32 = 0.7,
    look_style: u8,
    last_ppp: f32,
    last_size: Vec2 = Vec2::ZERO,
    frames: u32,
    mt_vis: Option<(Instant, f32, usize)>,
    beat_failed: HashSet<i64>,
    /// each played song's beat, worked out as it starts (None: no steady beat), and the song FIND BEAT waits on
    beat_known: HashMap<i64, Option<band::BeatInfo>>,
    beat_wait: Option<i64>,
    mt_gen: u32,
    mt_pos: (f32, Instant) = (0.0, Instant::now()),
    mt_sync_at: Instant = Instant::now(),
    /// locked to a song's beats: the song time its laid-out clicks run to (rebuilt before then)
    mt_lead_end: f32,
    beat: Option<(i64, f32, f32)>,
    /// every beat of that song through it (followed as the band drifts), and its usual beat length
    beat_grid: Option<(i64, std::sync::Arc<Vec<f32>>, f32)>,
    beat_busy: bool,
    band_on: bool,
    band_style: u8,
    band_parts: [bool; 3] = [true; 3],
    /// how loud each part plays (bass, chords, drums), 0 to 1.5
    band_lv: [f32; 3] = [1.0; 3],
    /// times through the chart before the band stops (0 = until you stop it)
    band_loops: u32,
    /// the band's parts as last rendered (for which chart, tempo and style), so a level change only remixes
    band_stems: Option<(u64, std::sync::Arc<[Vec<f32>; 3]>)>,
    band_t0: Instant = Instant::now(),
    band_lead: f32,
    band_bar: f32 = 2.0,
    /// seconds a beat, and where each bar of band_order starts (in beats, the total last)
    band_beat: f32 = 0.5,
    band_starts: Vec<f32>,
    band_order: Vec<usize>,
    band_sig: u64,
    band_chart: String,
    pomo_sound: bool,
    /// the chime's own volume (0 to 1): the focus timer's and My Plan's
    chime_vol: f32 = 0.7,
    /// the focus timer's extras (auto-start, long rest, music, diary) and its pills
    tm: tools::TimerMore,
    lib_frac: f32 = 0.34,
    /// the chord finder's voicing group on show (drop 2, drop 3...)
    voicing_tab: u8,
    /// the stack's width with a skin worn, dragged (0: as wide as fits at a whole-pixel size)
    stack_w: f32,
    /// the same while practicing (0: the deck about a quarter of the window tall)
    prac_stack_w: f32,
    /// the places' list down the library's side, dragged (0: its own width)
    nav_w: f32,
    stack_frac: f32 = 1.0,
    /// the Winamp stack's size: points per skin pixel (a whole number of screen pixels)
    stack_k: f32 = 2.0,
    /// the practice panel's height (drag the edge above it)
    prac_h: f32,
    /// Tidal can't be reached (no internet): when it was last tried (it is tried again now and then)
    net_down: bool,
    net_try: Instant = Instant::now(),
    /// the wait before the next try after the internet went: longer each time it fails (30 s up to 10 min)
    net_wait: u64 = 30,
    /// offline mode: you chose it - nothing goes out, only what is on this computer shows and plays
    go_offline: bool,
    /// how many liked songs were last kept on disk
    lib_saved_n: usize,
    /// how many liked songs are in, and since when (they are kept once the count stops changing)
    lib_seen: (usize, Instant) = (0, Instant::now()),
    /// the equalizer's height, dragged (None: it follows the player's size)
    eq_h_user: Option<f32>,
    /// the skinned deck's size in the player window (skin pixels to screen points; None: as large as fits)
    deck_zoom: Option<f32>,
    /// the skinned equalizer's size in its window (None: as large as fits)
    eq_zoom: Option<f32>,
    /// the player was sized in this session (until then, the cover beside it always shows)
    deck_free: bool,
    /// the box for naming a new equalizer curve is open
    eq_naming: bool,
    /// until when the skinned deck shows where its buttons are (just after a skin is put on)
    wa_map_until: f64,
    /// the skinned deck's guide (each button outlined and named) stays on
    wa_guide: bool,
    /// thin outlines round a skin's real buttons while the pointer is over the player (off: the skin as drawn)
    wa_outline: bool,
    /// your Custom look's colors, and whether it's the look you wore last
    custom: skin::CustomLook = skin::CustomLook::default(),
    /// Ambient Color's colours now (from the last cover worked out), and the cover they were asked for
    ambient: skin::CustomLook = skin::CustomLook::default(),
    amb_for: String,
    /// Ambient Color's backdrop: the cover's colours at its four corners
    amb_tint: [Color32; 4] = [Color32::from_rgb(60, 40, 30), Color32::from_rgb(70, 30, 50), Color32::from_rgb(40, 30, 40), Color32::from_rgb(60, 20, 50)],
    /// Streaming: the queue (the playlist) shown beside the library; off, the library has the whole window
    stream_queue: bool,
    /// the styles' mini players show a small visualizer (its switch at the mini player's top)
    mini_viz: bool = true,
    /// the styles' decks show the time left rather than the time in (a click on the time)
    time_left: bool,
    /// the Classic look or Winamp skin worn last (id, name), to go back to from a style
    classic_worn: Option<(String, String)>,
    /// Ambient Color's backdrop fading from these colours, and when the fade began
    amb_from: [Color32; 4] = [Color32::from_rgb(60, 40, 30); 4],
    amb_t0: f64,
    look_custom: bool,
    /// the Custom look's editor, while open
    look_edit: Option<looks::LookEdit>,
    /// your own colours for the style worn, being picked (`style_panel`)
    style_edit: Option<looks::StyleEdit>,
    /// whether the system's title bar is on (None: not set yet this window state; see `app_bar`)
    deco_now: Option<bool>,
    /// the queue hidden (the PL button), the player taking the whole column
    queue_hidden: bool,
    /// where each floating window sits (outer rectangle), by name
    /// the first row shown in the Winamp playlist (a fraction while scrolling)
    wa_pl_top: f32,
    /// the playlist font picked (index into winamp_ui::PL_FONTS; 0 = the skin's own)
    pl_font: usize,
    /// equalizer AUTO: remember an EQ per song, and the ones remembered
    eq_auto: bool,
    eq_songs: HashMap<i64, [f32; 10]>,
    /// your own equalizer curves, by name
    eq_mine: Vec<(String, [f32; 10])>,
    /// the name typed for the curve about to be saved
    eq_name: String,
    /// left / right balance, -100 to 100
    balance: i32,
    ebuf: String,
    ebuf_id: u32,
    chart_tried: std::collections::HashSet<String>,
    /// tunes whose writer and year were looked up this session
    details_tried: std::collections::HashSet<String>,
    chart_rn: bool = true,
    /// the lead sheet stays put (LOCKED) instead of following the song playing (the default)
    chart_lock: bool,
    ireal_in: String,
    /// a tune's page: its written-by / year / from / style boxes open
    tune_more: bool,
    look_q: String,
    chart_cache: (String, chart::Chart) = (String::new(), chart::Chart::default()),
}

impl App {
    pub(crate) fn new(cc: &eframe::CreationContext<'_>) -> App {
        // which graphics this computer draws with (when the screen goes wrong, the log says on what)
        if let Some(gl) = cc.gl.as_ref() {
            use eframe::glow::HasContext;
            let (vendor, renderer, version) = unsafe {
                (
                    gl.get_parameter_string(eframe::glow::VENDOR),
                    gl.get_parameter_string(eframe::glow::RENDERER),
                    gl.get_parameter_string(eframe::glow::VERSION),
                )
            };
            crate::api::log(&format!("graphics: {} / {} / OpenGL {}", vendor, renderer, version));
        }
        let st = load_settings();
        // the look worn last, by its name (the one worn, or the one kept); an older version's number: where it went
        let worn_look = st["winamp"][1].as_str().filter(|_| st["winamp"][0].as_str() == Some(looks::LOOK_MD5));
        let look = worn_look
            .and_then(look_named)
            .or_else(|| st["look_name"].as_str().and_then(look_named))
            .or_else(|| st["look"].as_u64().map(|n| skin::look_from_356(n as usize)))
            .or_else(|| st["skin"].as_u64().map(|old| look_from_old(old as usize)))
            .unwrap_or(FIRST_LOOK);
        SKIN.store(look, Ordering::Relaxed);
        font::set_ppp(cc.egui_ctx.pixels_per_point());
        let font_tex = font::init(&cc.egui_ctx);
        // the installed-font list (Winamp skins name their font) is read in the background, never on screen
        std::thread::spawn(winamp_ui::warm_fonts);
        // one stems model kept: the old 4-part one goes once the 6-part one is here
        std::thread::spawn(stems::tidy_models);
        // smooth text (the sleek skins, tooltips) in Chakra Petch: retro and techy without being pixel text
        // (SIL Open Font License, see assets/ChakraPetch-OFL.txt)
        set_fonts(&cc.egui_ctx, smooth_fonts(None));
        setup_style(&cc.egui_ctx);
        let api = Api::new();
        let (tx, rx) = channel();
        let ctx = cc.egui_ctx.clone();
        let req = spawn_image_pool(api.clone(), tx.clone(), ctx.clone());
        let thumbs = spawn_thumb_pool(api.clone(), tx.clone(), ctx.clone());
        let images = Images { map: HashMap::new(), requested: HashSet::new(), req, thumbs, avg: HashMap::new(), hold: HashMap::new() };
        let mut app = App::start(api, tx, rx, ctx, images, font_tex);
        meta::load(&app.store.meta);
        app.init_store();
        app.liked.extend(app.store.hearts.iter().map(|e| e.id));
        // songs played from the other computer last time were only for then
        std::thread::spawn(|| {
            let _ = std::fs::remove_dir_all(peer_files::for_now_dir());
        });
        // SYNC with your other computer, when it's on: what comes in arrives as messages
        {
            let (tx, ctx) = (app.tx.clone(), app.ctx.clone());
            sync::start(Box::new(move |inc| {
                let _ = tx.send(match inc {
                    sync::Incoming::Files(v) => Msg::SyncFiles(v),
                    sync::Incoming::Library(v) => Msg::SyncLibrary(v),
                    sync::Incoming::PhoneMarks(v) => Msg::PhoneMarks(v),
                    sync::Incoming::Links(v) => Msg::PhoneLinks(v),
                });
                ctx.request_repaint();
            }));
        }
        app.restore_settings(&st);
        cache::scan();
        // (saved copies of YouTube and SoundCloud songs nothing has any more, left from before: deleted)
        app.drop_unused_copies(&cache::ids());
        // (your clips not on this computer yet: saved, once Backline is up)
        app.save_clips(Duration::from_secs(20));
        // every stored song gets its details in its own tags (from the liked list, the lists you made and the songs
        // played lately), in the background; offline, the songs are listed from those tags
        let mut known: Vec<Track> = crate::api::load_liked();
        known.extend(app.store.recent.iter().filter(|(v, _)| v.kind != "file").map(|(v, _)| v.to_track()));
        for pl in &app.store.playlists {
            known.extend(pl.items.iter().filter(|v| v.kind != "file").map(|v| v.to_track()));
        }
        known.extend(app.store.yt.iter().chain(app.store.sc.iter()).map(|e| e.to_track()));
        // (the names list an earlier version kept, folded in once)
        let old = api::config_dir().join("saved_names.json");
        if old.exists() {
            known.extend(crate::api::load_tracks_file("saved_names.json"));
            let _ = std::fs::remove_file(old);
        }
        cache::know(&known);
        cache::start_tagging(|t| {
            if t.cover.is_empty() {
                return None;
            }
            [640, 320, 1280, 160, 80]
                .iter()
                .find_map(|s| std::fs::read(cover_path(&api::cover_url(&t.cover, *s))).ok().filter(|b| b.len() > 100))
        });
        app.player.send(Cmd::Volume(app.volume * app.volume));
        app.apply_eq();
        // the skin's bars as the window's title bar, to Windows
        frame_win::install(cc);
        // Windows' media controls (not while recording a demo, which plays in the background); the hotkeys only
        // when they can't be had
        if tour::demo_kind().is_none() {
            app.media = media::controls(cc, app.tx.clone(), app.ctx.clone());
            if app.media.is_none() {
                media::spawn(app.tx.clone(), app.ctx.clone());
            }
        }
        // a song's end is seen at once, even while the window is out of sight and drawn only now and then
        let wake = app.ctx.clone();
        player::on_end(move || wake.request_repaint());
        // the queue from last time, ready to play (CONTINUE picks up the song where it was)
        if let Some(l) = app.store.last.clone().filter(|l| !l.queue.is_empty()) {
            for v in &l.queue {
                app.register(v);
            }
            app.queue = Arc::new(l.queue.iter().map(|v| v.to_track()).collect());
            app.cur = Some(l.index.min(l.queue.len() - 1));
        }
        crate::api::log(&format!("backline {} started (token saved: {})", version(), app.api.has_token()));
        // a test copy (a test profile, BACKLINE_OPEN or BACKLINE_MUTE) makes no sound - not even the opening chime:
        // it plays, but nothing reaches the speakers
        // (BACKLINE_SHOW: a test copy put in front of you to try - with sound)
        let showing = std::env::var_os("BACKLINE_SHOW").is_some();
        // (BACKLINE_MUTE keeps even a shown one silent)
        if std::env::var_os("BACKLINE_MUTE").is_some()
            || (!showing && ["BACKLINE_HOME", "BACKLINE_OPEN"].iter().any(|v| std::env::var_os(v).is_some()))
        {
            crate::player::MUTED.store(true, Ordering::Relaxed);
        }
        // (after a restart for a new build: the page and the song as they were, and no opening sound)
        if !app.resume_after_restart() {
            app.play_intro();
        }
        if app.api.has_token() {
            // the app opens straight away; the saved session is checked behind it (the library shows LOADING
            // meanwhile), and only an expired one brings up the sign-in screen
            app.auth = Auth::In;
            app.loading = true;
            let (api, tx, ctx) = (app.api.clone(), app.tx.clone(), app.ctx.clone());
            std::thread::spawn(move || {
                match api.refresh_info() {
                    Ok(()) => {
                        let _ = tx.send(Msg::LoggedIn);
                    }
                    // no internet (or offline mode) is not a logged-out session: open as usual with what is here
                    Err(e) if crate::api::no_internet(&e) || e == crate::api::OFFLINE_MSG => {
                        let _ = tx.send(Msg::NoInternet);
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::NeedLogin(e));
                    }
                }
                ctx.request_repaint();
            });
        }
        app.measure_lengths();
        app.open_for_test();
        app
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.flush_practice();
        self.resume_note();
        self.capture_last();
        self.store.save();
    }
}
