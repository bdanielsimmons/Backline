//! Audio engine on its own thread (rodio + symphonia: FLAC / AAC / MP3 decode in pure Rust).
//! Also taps the decoded samples so the UI can draw a real spectrum analyzer.

use crate::api::log;
use crate::decode::SymSource;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::source::SeekError;
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A stage of the sound's chain: the channels, rate and length passed on from the source it wraps; `frame` gives its
/// frame length (`None`, or the inner one's), `seek` what else it does on a seek (`me` is the stage, `pos` where to).
macro_rules! passes_on {
    ($t:ident, frame |$f:ident| $fl:expr, seek |$s:ident, $pos:ident| $seek:block) => {
        impl<S: Source<Item = i16>> Source for $t<S> {
            fn current_frame_len(&self) -> Option<usize> {
                let $f = self;
                $fl
            }
            fn channels(&self) -> u16 {
                self.inner.channels()
            }
            fn sample_rate(&self) -> u32 {
                self.inner.sample_rate()
            }
            fn total_duration(&self) -> Option<Duration> {
                self.inner.total_duration()
            }
            fn try_seek(&mut self, $pos: Duration) -> Result<(), SeekError> {
                let $s = self;
                $seek
            }
        }
    };
}

pub enum Cmd {
    Play(Vec<u8>),
    /// replace the audio with another version of the same track (stem mix): keep the position,
    /// no count-in. (bytes, position in s, paused)
    Swap(Vec<u8>, f32, bool),
    /// play these bytes as the next song, crossfading over `secs` from the one playing (it fades out on its own as
    /// this one comes in)
    PlayFade(Vec<u8>, f32),
    /// gapless: these bytes lined up to follow the song playing, with no gap (the app hears when it starts:
    /// `Shared::advanced`)
    Queue(Vec<u8>),
    /// the song lined up to follow is called off (the queue changed, a loop or repeat came on)
    Unqueue,
    Pause,
    Resume,
    Seek(f32),
    Volume(f32),
    /// the metronome's own volume (0..1): apart from the main volume
    MetroVolume(f32),
    /// A side sound on its own sink (slot 0 metronome, 1 band): `lead` plays once, then `body` repeats
    /// forever. An empty body switches the slot off. (slot, lead, body, gain)
    Pcm(u8, Vec<i16>, Vec<i16>, f32),
    /// a short sound played once over everything (a chord to hear)
    Once(Vec<i16>, f32),
    /// stop every Once sound still playing
    StopOnce,
    /// a sound made as it plays, on its own sink, until it ends by itself (EAR > EAR AND VOICE's drone fades out when
    /// told to); StopOnce leaves it ringing
    #[allow(dead_code)]
    Drone(Box<dyn rodio::Source<Item = f32> + Send>, f32),
    /// cut every Drone sound off now
    #[allow(dead_code)]
    StopDrone,
    /// short three-note chime (focus timer, only when you switch it on; My Plan's blocks), at its own volume (0 to 1)
    Chime(f32),
    Stop,
    /// play through this output (None = the system's default). What was playing stops; the app plays it again.
    Device(Option<String>),
    /// the output opened again after the system took it away (an iPhone stops the app's sound for a call or another
    /// app): the song carries on from where it was, paused if it was, and the metronome with it
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    Revive,
}

#[derive(Default)]
pub struct Shared {
    pub pos: f32,
    pub ended: bool,
    /// the song lined up to follow (`Cmd::Queue`) has started
    pub advanced: bool,
    pub rate: u32,
    pub error: Option<String>,
    /// Set if the audio device could not be opened at all (playback is impossible).
    pub dead: Option<String>,
}

/// Most recent samples (-1..1), newest last: the last channel of each frame (the only one in mono), and the first
/// (the same in mono). Read by the UI for the spectrum and the visuals.
#[derive(Default)]
pub struct Viz {
    pub samples: Vec<f32>,
    pub first: Vec<f32>,
    pub rate: u32,
    /// how many frames have come through in all (the classic visuals take the ones they haven't had yet)
    pub total: u64,
    /// the song being played (a number that changes with it, and its file), for reading it ahead of what is heard
    pub song: Option<(u64, Arc<Vec<u8>>)>,
}

/// A song read ahead of what is heard (visuals that react a moment early): its own decoder over the same file, kept
/// going just past where it was last asked to read.
#[derive(Default)]
pub struct Ahead {
    song: u64,
    dec: Option<SymSource>,
    ch: usize,
    rate: u32,
    /// decoded frames (interleaved) from frame `start` on
    buf: Vec<i16>,
    start: u64,
}

impl Ahead {
    /// `secs` seconds of `song` from `at` on (song seconds): its last channel and its first (the same in mono), -1..1,
    /// zeros past its end; and its rate. None when the file can't be decoded or read there.
    pub fn read(&mut self, song: &(u64, Arc<Vec<u8>>), at: f64, secs: f64) -> Option<(Vec<f32>, Vec<f32>, u32)> {
        // (a song that can't be decoded or read ahead is not tried again)
        if self.song != song.0 {
            self.song = song.0;
            self.dec = SymSource::shared(song.1.clone()).ok();
            self.buf.clear();
            self.start = 0;
            let d = self.dec.as_ref()?;
            self.ch = d.channels().max(1) as usize;
            self.rate = d.sample_rate().max(1);
        }
        let ch = self.ch;
        let from = (at.max(0.0) * self.rate as f64) as u64;
        let n = (secs * self.rate as f64).ceil() as usize + 1;
        let dec = self.dec.as_mut()?;
        if dec.total_duration().is_some_and(|d| from as f64 >= d.as_secs_f64() * self.rate as f64) {
            return Some((vec![0.0; n], vec![0.0; n], self.rate));
        }
        // a jump back, or more than a second on: read from there
        let end = self.start + (self.buf.len() / ch) as u64;
        if from < self.start || from > end + self.rate as u64 {
            if dec.try_seek(Duration::from_secs_f64(from as f64 / self.rate as f64)).is_err() {
                self.dec = None;
                return None;
            }
            self.buf.clear();
            self.start = from;
        }
        while self.start + ((self.buf.len() / ch) as u64) < from + n as u64 {
            match dec.next() {
                Some(s) => self.buf.push(s),
                None => break,
            }
        }
        // what is behind the window is not needed again
        let behind = ((from - self.start) as usize * ch).min(self.buf.len() / ch * ch);
        self.buf.drain(..behind);
        self.start += (behind / ch) as u64;
        let (mut last, mut first) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            let at = ((from - self.start) as usize + i) * ch;
            match self.buf.get(at..at + ch) {
                Some(f) => {
                    last.push(f[ch - 1] as f32 / 32768.0);
                    first.push(f[0] as f32 / 32768.0);
                }
                None => {
                    last.push(0.0);
                    first.push(0.0);
                }
            }
        }
        Some((last, first, self.rate))
    }
}

/// Run when a song ends (or gives no sound), so the app moves on at once even while it is drawing only now and then.
static WAKE: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

/// What to run when a song ends: the app's "draw again now".
/// The song's bytes opened for playing, on a thread of its own (a damaged file can't hang or crash the player).
fn open_song(bytes: Arc<Vec<u8>>) -> Result<SymSource, String> {
    let (dtx, drx) = channel::<Result<SymSource, String>>();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| SymSource::shared(bytes)));
        let _ = dtx.send(match r {
            Ok(x) => x,
            Err(_) => Err("decoder panicked".to_string()),
        });
    });
    match drx.recv_timeout(Duration::from_secs(15)) {
        Ok(r) => r,
        Err(_) => Err("decoder timed out".to_string()),
    }
}

pub fn on_end(f: impl Fn() + Send + Sync + 'static) {
    let _ = WAKE.set(Box::new(f));
}

pub struct Player {
    tx: Sender<Cmd>,
    pub shared: Arc<Mutex<Shared>>,
    pub viz: Arc<Mutex<Viz>>,
    pub eq: Arc<EqShared>,
    pub ctl: Arc<Ctl>,
}

// ------------------------------------------------------- practice controls
/// A-B loop, playback speed and the exact play position. Shared between the UI and the
/// audio thread. Everything here is purely local: nothing is ever reported to Tidal.
pub struct Ctl {
    loop_on: AtomicBool,
    a_ms: AtomicU32,
    b_ms: AtomicU32,
    speed: AtomicU32,
    pos_fr: AtomicU64,
    /// the song playing (each new one gets the next number): during a crossfade only it moves the position, loops and
    /// clicks; the one going out just plays out
    song: AtomicU64,
    /// bumped as a song lined up to follow starts
    began: AtomicU32,
    rate: AtomicU32,
    /// transpose in cents (100 = one semitone)
    semis: AtomicI32,
    chan: AtomicU32,
    /// left / right balance, -100 (left only) to 100 (right only)
    balance: AtomicI32,
    wraps: AtomicU32,
    count_in: AtomicU32,
    bpm10: AtomicU32,
    /// clicks on the song's own beats, mixed into the song itself (so they can never drift from it); None: off
    clicks: Mutex<Option<Arc<SongClicks>>>,
    /// bumped whenever `clicks` changes, so the audio side picks the new ones up without locking every sample
    clicks_gen: AtomicU32,
    /// how loud the in-song clicks are against the song (f32 bits): the metronome's volume over the song's, so they
    /// keep the metronome's own level as the song is turned up or down
    click_lvl: AtomicU32,
}

/// Clicks laid on a song's beats: each beat's time (song seconds), whether it is the accented one, the two click
/// sounds (mono, at the song's rate is not needed: they are short and played sample by sample), and how loud.
pub struct SongClicks {
    pub beats: Vec<f64>,
    pub accent: Vec<bool>,
    pub hi: Vec<f32>,
    pub lo: Vec<f32>,
    pub gain: f32,
}

impl Ctl {
    fn new() -> Ctl {
        Ctl {
            loop_on: AtomicBool::new(false),
            a_ms: AtomicU32::new(0),
            b_ms: AtomicU32::new(0),
            speed: AtomicU32::new(100),
            pos_fr: AtomicU64::new(0),
            song: AtomicU64::new(0),
            began: AtomicU32::new(0),
            rate: AtomicU32::new(44100),
            semis: AtomicI32::new(0),
            chan: AtomicU32::new(0),
            balance: AtomicI32::new(0),
            wraps: AtomicU32::new(0),
            count_in: AtomicU32::new(0),
            bpm10: AtomicU32::new(0),
            clicks: Mutex::new(None),
            clicks_gen: AtomicU32::new(0),
            click_lvl: AtomicU32::new(1.25f32.to_bits()),
        }
    }

    fn set_click_level(&self, metro: f32, song: f32) {
        self.click_lvl.store((metro / song.max(0.05)).min(4.0).to_bits(), Ordering::Relaxed);
    }


    /// Clicks mixed into the song on its own beats (None: off).
    pub fn set_song_clicks(&self, c: Option<SongClicks>) {
        if let Ok(mut g) = self.clicks.lock() {
            if c.is_none() && g.is_none() {
                return;
            }
            *g = c.map(Arc::new);
        }
        self.clicks_gen.fetch_add(1, Ordering::Release);
    }

    /// Transpose in cents, 100 per semitone (speed is unaffected).
    pub fn set_semis(&self, cents: i32) {
        self.semis.store(cents.clamp(-1200, 1200), Ordering::Relaxed);
    }

    /// 0 stereo, 1 left, 2 right, 3 mono, 4 center-cancel, 5 bass only
    pub fn set_chan(&self, m: u32) {
        self.chan.store(m, Ordering::Relaxed);
    }

    /// Left / right balance, -100 to 100 (0 = as recorded).
    pub fn set_balance(&self, b: i32) {
        self.balance.store(b.clamp(-100, 100), Ordering::Relaxed);
    }

    /// Clicks before each loop pass (0 = off) at this tempo (of the original recording).
    pub fn set_count_in(&self, beats: u32, bpm: f32) {
        self.count_in.store(beats, Ordering::Relaxed);
        self.bpm10.store((bpm.clamp(0.0, 400.0) * 10.0) as u32, Ordering::Relaxed);
    }

    /// How many times the loop has wrapped around so far.
    pub fn wraps(&self) -> u32 {
        self.wraps.load(Ordering::Relaxed)
    }

    pub fn set_loop(&self, on: bool, a: f32, b: f32) {
        self.a_ms.store((a.max(0.0) * 1000.0) as u32, Ordering::Relaxed);
        self.b_ms.store((b.max(0.0) * 1000.0) as u32, Ordering::Relaxed);
        self.loop_on.store(on && b > a + 0.05, Ordering::Relaxed);
    }

    /// The A-B loop (seconds) while it is on.
    pub fn ab(&self) -> Option<(f32, f32)> {
        self.loop_on.load(Ordering::Relaxed).then(|| {
            (self.a_ms.load(Ordering::Relaxed) as f32 / 1000.0, self.b_ms.load(Ordering::Relaxed) as f32 / 1000.0)
        })
    }

    /// Playback speed (1 = as recorded).
    pub fn speed(&self) -> f32 {
        self.speed.load(Ordering::Relaxed) as f32 / 100.0
    }

    /// Playback speed in percent (pitch is preserved).
    pub fn set_speed(&self, pct: u32) {
        self.speed.store(pct.clamp(25, 250), Ordering::Relaxed);
    }

    /// Current position in seconds (of the original recording, regardless of speed).
    pub fn pos(&self) -> f32 {
        let r = self.rate.load(Ordering::Relaxed).max(1) as f64;
        (self.pos_fr.load(Ordering::Relaxed) as f64 / r) as f32
    }
}

/// Wraps the decoder: counts frames (exact position) and jumps from B back to A.
struct Looper<S: Source<Item = i16>> {
    inner: S,
    ctl: Arc<Ctl>,
    ch: u16,
    rate: u32,
    frame: u64,
    sub: u16,
    /// the song's clicks as last seen, the generation they came with, the next beat to sound and the click sounding
    clicks: Option<Arc<SongClicks>>,
    clicks_gen: u32,
    next_beat: usize,
    sounding: Option<(bool, usize)>,
    click_val: f32,
    /// its song's number (`Ctl::song`; 0: lined up to follow, not started yet)
    song: u64,
    /// (lined up to follow) called off: it ends before it begins
    cancel: Option<Arc<AtomicBool>>,
    /// the loop ended with a count-off to come: frames of silence left (the player counts you in and seeks back to A;
    /// if it never does, paused right then, back to A by itself when they run out)
    held: u64,
}

impl<S: Source<Item = i16>> Looper<S> {
    fn new(inner: S, ctl: Arc<Ctl>) -> Looper<S> {
        let ch = inner.channels().max(1);
        let rate = inner.sample_rate().max(1);
        ctl.rate.store(rate, Ordering::Relaxed);
        ctl.pos_fr.store(0, Ordering::Relaxed);
        let song = ctl.song.fetch_add(1, Ordering::Relaxed) + 1;
        Looper { inner, ctl, ch, rate, frame: 0, sub: 0, clicks: None, clicks_gen: u32::MAX, next_beat: 0, sounding: None, click_val: 0.0, song, cancel: None, held: 0 }
    }

    /// A song lined up to follow the one playing: it becomes the song playing as its first sample is asked for.
    fn queued(inner: S, ctl: Arc<Ctl>, cancel: Arc<AtomicBool>) -> Looper<S> {
        let ch = inner.channels().max(1);
        let rate = inner.sample_rate().max(1);
        Looper { inner, ctl, ch, rate, frame: 0, sub: 0, clicks: None, clicks_gen: u32::MAX, next_beat: 0, sounding: None, click_val: 0.0, song: 0, cancel: Some(cancel), held: 0 }
    }

    /// The first beat at or after the current frame (after a seek, a loop jump or new clicks).
    fn find_next_beat(&mut self) {
        let now = self.frame as f64 / self.rate as f64;
        self.next_beat = self.clicks.as_ref().map_or(0, |c| c.beats.partition_point(|b| *b < now - 0.0005));
        self.sounding = None;
    }

    /// Once per frame: new clicks picked up, a beat reached starts its click, the click sounding steps on.
    fn click_frame(&mut self) {
        let g = self.ctl.clicks_gen.load(Ordering::Acquire);
        if g != self.clicks_gen {
            self.clicks_gen = g;
            self.clicks = self.ctl.clicks.lock().ok().and_then(|c| c.clone());
            self.find_next_beat();
        }
        self.click_val = 0.0;
        let Some(c) = self.clicks.clone() else { return };
        let now = self.frame as f64 / self.rate as f64;
        if let Some(b) = c.beats.get(self.next_beat) {
            if now >= *b {
                self.sounding = Some((c.accent.get(self.next_beat).copied().unwrap_or(false), 0));
                self.next_beat += 1;
            }
        }
        if let Some((hi, k)) = self.sounding {
            // the click's sound was made at 44.1 kHz: stepped at the song's rate
            let at = (k as f64 * 44100.0 / self.rate as f64) as usize;
            let snd = if hi { &c.hi } else { &c.lo };
            match snd.get(at) {
                Some(v) => {
                    self.click_val = v * c.gain * f32::from_bits(self.ctl.click_lvl.load(Ordering::Relaxed));
                    self.sounding = Some((hi, k + 1));
                }
                None => self.sounding = None,
            }
        }
    }

    fn jump_to_a(&mut self) -> bool {
        let ok = self.back_to_a();
        if ok {
            self.ctl.wraps.fetch_add(1, Ordering::Relaxed);
        }
        ok
    }

    /// Back to the loop's start (not counted as a pass: `jump_to_a` does that).
    fn back_to_a(&mut self) -> bool {
        let a_ms = self.ctl.a_ms.load(Ordering::Relaxed) as u64;
        if self.inner.try_seek(Duration::from_millis(a_ms)).is_ok() {
            self.frame = a_ms * self.rate as u64 / 1000;
            self.sub = 0;
            self.find_next_beat();
            true
        } else {
            false
        }
    }

    /// A count-off comes before each pass of the loop (its beats and a tempo set).
    fn counts_off(&self) -> bool {
        self.ctl.count_in.load(Ordering::Relaxed) > 0 && self.ctl.bpm10.load(Ordering::Relaxed) > 0
    }

    /// The loop's end with a count-off to come: silence from here, not the loop's start (the player hears the wrap,
    /// lets the loop's end play out, counts you in and seeks back to A). Two seconds of it at most.
    fn hold(&mut self) {
        self.held = 2 * self.rate as u64;
        self.sub = 0;
        self.sounding = None;
        self.ctl.wraps.fetch_add(1, Ordering::Relaxed);
    }
}

impl<S: Source<Item = i16>> Iterator for Looper<S> {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        // lined up to follow, and its turn now: called off, it ends at once; else it is the song playing
        if self.song == 0 {
            if self.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
                return None;
            }
            self.song = self.ctl.song.fetch_add(1, Ordering::Relaxed) + 1;
            self.ctl.rate.store(self.rate, Ordering::Relaxed);
            self.ctl.pos_fr.store(0, Ordering::Relaxed);
            self.ctl.began.fetch_add(1, Ordering::Relaxed);
        }
        // the song going out in a crossfade: it just plays out (the one coming in has the position, loop and clicks)
        if self.ctl.song.load(Ordering::Relaxed) != self.song {
            return self.inner.next();
        }
        if self.held > 0 {
            // waiting for the count-off: silence (and, never counted in, back to A by itself without another count)
            self.sub += 1;
            if self.sub >= self.ch {
                self.sub = 0;
                self.held -= 1;
                if self.held == 0 {
                    self.back_to_a();
                }
            }
            return Some(0);
        }
        if self.sub == 0 && self.ctl.loop_on.load(Ordering::Relaxed) {
            let b = self.ctl.b_ms.load(Ordering::Relaxed) as u64 * self.rate as u64 / 1000;
            if self.frame == b {
                if self.counts_off() {
                    self.hold();
                    return self.next();
                }
                self.jump_to_a();
            }
        }
        let s = match self.inner.next() {
            Some(s) => s,
            None => {
                // the loop end is at (or past) the end of the file
                if self.ctl.loop_on.load(Ordering::Relaxed) && self.counts_off() {
                    self.hold();
                    return self.next();
                }
                if self.ctl.loop_on.load(Ordering::Relaxed) && self.jump_to_a() {
                    self.inner.next()?
                } else {
                    return None;
                }
            }
        };
        if self.sub == 0 {
            self.click_frame();
        }
        // the click, mixed into every channel of the song
        let s = if self.click_val != 0.0 { (s as f32 + self.click_val * 32767.0).clamp(-32768.0, 32767.0) as i16 } else { s };
        self.sub += 1;
        if self.sub >= self.ch {
            self.sub = 0;
            self.frame += 1;
            self.ctl.pos_fr.store(self.frame, Ordering::Relaxed);
        }
        Some(s)
    }
}

passes_on!(Looper, frame |_me| None, seek |me, pos| {
    me.inner.try_seek(pos)?;
    me.frame = (pos.as_secs_f64() * me.rate as f64) as u64;
    me.sub = 0;
    me.held = 0;
    me.ctl.pos_fr.store(me.frame, Ordering::Relaxed);
    me.find_next_beat();
    Ok(())
});

// ----------------------------------------------------------- slow-down (WSOLA)
const SN: usize = 2048; // window length (frames)
const SH: usize = 1024; // output hop
const SD: usize = 384; // search tolerance

/// Pitch-preserving time stretch (waveform-similarity overlap-add). At 100% it is a pure
/// pass-through and costs nothing.
struct Stretch<S: Source<Item = i16>> {
    inner: S,
    ctl: Arc<Ctl>,
    ch: usize,
    win: Vec<f32>,
    inb: Vec<f32>,
    in_base: usize,
    eof: bool,
    nat: Option<usize>,
    pos_f: f64,
    tail: Vec<f32>,
    out: Vec<i16>,
    oi: usize,
    raw_s: usize,
    stretching: bool,
}

impl<S: Source<Item = i16>> Stretch<S> {
    fn new(inner: S, ctl: Arc<Ctl>) -> Stretch<S> {
        let ch = inner.channels().max(1) as usize;
        let win = (0..SN).map(|j| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * j as f32 / SN as f32).cos()).collect();
        Stretch {
            inner,
            ctl,
            ch,
            win,
            inb: Vec::new(),
            in_base: 0,
            eof: false,
            nat: None,
            pos_f: 0.0,
            tail: vec![0.0; (SN - SH) * ch],
            out: Vec::new(),
            oi: 0,
            raw_s: 0,
            stretching: false,
        }
    }

    fn reset(&mut self) {
        self.inb.clear();
        self.in_base = 0;
        self.raw_s = 0;
        self.eof = false;
        self.nat = None;
        self.pos_f = 0.0;
        for t in self.tail.iter_mut() {
            *t = 0.0;
        }
        self.out.clear();
        self.oi = 0;
    }

    fn get(&self, frame: usize, k: usize) -> f32 {
        if frame < self.in_base {
            return 0.0;
        }
        let i = (frame - self.in_base) * self.ch + k;
        self.inb.get(i).copied().unwrap_or(0.0)
    }

    fn fill(&mut self, need_end: usize) {
        while !self.eof && self.in_base + self.inb.len() / self.ch < need_end {
            for _ in 0..(1024 * self.ch) {
                match self.inner.next() {
                    Some(s) => {
                        self.inb.push(s as f32 / 32768.0);
                        self.raw_s += 1;
                    }
                    None => {
                        self.eof = true;
                        break;
                    }
                }
            }
        }
    }

    /// Candidate start (within +-SD of `ideal`) whose waveform best continues the previous window.
    fn best(&self, nat: usize, ideal: usize) -> usize {
        const L: usize = 512;
        let lo = ideal.saturating_sub(SD).max(self.in_base);
        let hi = ideal + SD;
        let mut best_c = ideal.max(self.in_base);
        let mut best_s = f32::MIN;
        let mut c = lo;
        while c <= hi {
            let mut dot = 0.0f32;
            let mut e = 1e-3f32;
            let mut j = 0;
            while j < L {
                let r = self.get(nat + j, 0);
                let x = self.get(c + j, 0);
                dot += r * x;
                e += x * x;
                j += 4;
            }
            let sc = dot / e.sqrt();
            if sc > best_s {
                best_s = sc;
                best_c = c;
            }
            c += 1;
        }
        best_c
    }

    /// Produce the next SH frames into `out`. Returns false at the end of the stream.
    fn step(&mut self, speed: f64) -> bool {
        let ch = self.ch;
        let ideal = self.pos_f.max(self.in_base as f64) as usize;
        let mut need_end = ideal + SD + SN + 8;
        if let Some(n) = self.nat {
            need_end = need_end.max(n + SN);
        }
        self.fill(need_end);
        let avail_end = self.in_base + self.inb.len() / ch;
        if self.eof && ideal >= avail_end {
            return false;
        }
        let c = match self.nat {
            None => ideal,
            Some(n) => self.best(n, ideal),
        };
        self.out.clear();
        self.oi = 0;
        for j in 0..SH {
            for k in 0..ch {
                let v = self.get(c + j, k) * self.win[j] + self.tail[j * ch + k];
                self.out.push((v * 32768.0).clamp(-32768.0, 32767.0) as i16);
            }
        }
        for j in 0..(SN - SH) {
            for k in 0..ch {
                self.tail[j * ch + k] = self.get(c + SH + j, k) * self.win[SH + j];
            }
        }
        self.nat = Some(c + SH);
        self.pos_f += SH as f64 * speed;
        // drop input that can no longer be used
        let keep = (self.pos_f as usize).saturating_sub(SD).min(c + SH);
        if keep > self.in_base {
            let n = ((keep - self.in_base) * ch).min(self.inb.len());
            self.inb.drain(0..n);
            self.in_base += n / ch;
        }
        true
    }
}

impl<S: Source<Item = i16>> Iterator for Stretch<S> {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        if self.oi < self.out.len() {
            let s = self.out[self.oi];
            self.oi += 1;
            return Some(s);
        }
        let pct = self.ctl.speed.load(Ordering::Relaxed);
        let semis = self.ctl.semis.load(Ordering::Relaxed);
        let plain = pct == 100 && semis == 0;
        if plain && self.stretching {
            // leaving slow-down: hand over the already-buffered audio so nothing is skipped
            self.stretching = false;
            if let Some(n) = self.nat {
                let ch = self.ch;
                self.out.clear();
                self.oi = 0;
                for j in 0..SH {
                    for k in 0..ch {
                        let v = self.get(n + j, k) * self.win[j] + self.tail[j * ch + k];
                        self.out.push((v * 32768.0).clamp(-32768.0, 32767.0) as i16);
                    }
                }
                let skip = (n + SH).saturating_sub(self.in_base) * ch;
                let rest: Vec<i16> = self.inb.iter().skip(skip).map(|v| (v * 32768.0).clamp(-32768.0, 32767.0) as i16).collect();
                self.out.extend(rest);
                self.inb.clear();
                self.nat = None;
                return self.next();
            }
        }
        if plain || (!self.stretching && !self.raw_s.is_multiple_of(self.ch)) {
            self.stretching = false;
            let s = self.inner.next()?;
            self.raw_s += 1;
            return Some(s);
        }
        if !self.stretching {
            // switch from pass-through to stretching, continuing from the current input position
            self.stretching = true;
            self.inb.clear();
            self.in_base = self.raw_s / self.ch;
            self.eof = false;
            self.nat = None;
            self.pos_f = self.in_base as f64;
            for t in self.tail.iter_mut() {
                *t = 0.0;
            }
        }
        let tempo = pct as f64 / 100.0 / 2f64.powf(semis as f64 / 1200.0);
        if !self.step(tempo) {
            return None;
        }
        self.oi = 1;
        Some(self.out[0])
    }
}

passes_on!(Stretch, frame |_me| None, seek |me, pos| {
    me.inner.try_seek(pos)?;
    me.reset();
    Ok(())
});

/// Transpose: resamples the (tempo-corrected) audio so the pitch moves by `semis` cents.
struct Resample<S: Source<Item = i16>> {
    inner: S,
    ctl: Arc<Ctl>,
    ch: usize,
    a: Vec<f32>,
    b: Vec<f32>,
    t: f64,
    ready: bool,
    eof: bool,
    done: bool,
    out: Vec<i16>,
    oi: usize,
}

impl<S: Source<Item = i16>> Resample<S> {
    fn new(inner: S, ctl: Arc<Ctl>) -> Resample<S> {
        let ch = inner.channels().max(1) as usize;
        Resample {
            inner,
            ctl,
            ch,
            a: Vec::new(),
            b: Vec::new(),
            t: 0.0,
            ready: false,
            eof: false,
            done: false,
            out: Vec::new(),
            oi: 0,
        }
    }

    fn read_frame(&mut self) -> Option<Vec<f32>> {
        let mut f = Vec::with_capacity(self.ch);
        for k in 0..self.ch {
            match self.inner.next() {
                Some(s) => f.push(s as f32),
                None => {
                    if k == 0 {
                        return None;
                    }
                    f.push(0.0);
                }
            }
        }
        Some(f)
    }

    fn reset(&mut self) {
        self.ready = false;
        self.eof = false;
        self.done = false;
        self.out.clear();
        self.oi = 0;
    }
}

impl<S: Source<Item = i16>> Iterator for Resample<S> {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        if self.oi < self.out.len() {
            let s = self.out[self.oi];
            self.oi += 1;
            return Some(s);
        }
        let semis = self.ctl.semis.load(Ordering::Relaxed);
        if semis == 0 {
            self.ready = false;
            self.done = false;
            self.eof = false;
            return self.inner.next();
        }
        if self.done {
            return None;
        }
        let r = 2f64.powf(semis as f64 / 1200.0);
        if !self.ready {
            self.a = self.read_frame()?;
            self.b = self.read_frame().unwrap_or_else(|| self.a.clone());
            self.t = 0.0;
            self.ready = true;
            self.eof = false;
        }
        self.out.clear();
        self.oi = 0;
        let t = self.t as f32;
        for k in 0..self.ch {
            let v = self.a[k] + (self.b[k] - self.a[k]) * t;
            self.out.push(v.clamp(-32768.0, 32767.0) as i16);
        }
        self.t += r;
        while self.t >= 1.0 {
            self.a = std::mem::take(&mut self.b);
            match self.read_frame() {
                Some(f) => self.b = f,
                None => {
                    if self.eof {
                        self.done = true;
                    }
                    self.eof = true;
                    self.b = self.a.clone();
                }
            }
            self.t -= 1.0;
        }
        self.oi = 1;
        Some(self.out[0])
    }
}

passes_on!(Resample, frame |_me| None, seek |me, pos| {
    me.inner.try_seek(pos)?;
    me.reset();
    Ok(())
});

/// Channel tools for hearing a part: left only, right only, mono, vocals/center removed, bass only.
struct Chan<S: Source<Item = i16>> {
    inner: S,
    ctl: Arc<Ctl>,
    ch: usize,
    mode: u32,
    bal: i32,
    tick: u32,
    pend: Option<i16>,
    lp: [Biquad; 2],
    z: [[f32; 2]; 2],
}

impl<S: Source<Item = i16>> Chan<S> {
    fn new(inner: S, ctl: Arc<Ctl>) -> Chan<S> {
        let ch = inner.channels().max(1) as usize;
        let rate = inner.sample_rate().max(8000) as f32;
        // 4th-order low-pass (two cascaded RBJ biquads) at 320 Hz
        let f0 = 320.0f32.min(rate * 0.4);
        let w0 = 2.0 * std::f32::consts::PI * f0 / rate;
        let (sw, cw) = (w0.sin(), w0.cos());
        let alpha = sw / (2.0 * 0.707);
        let a0 = 1.0 + alpha;
        let bq = Biquad {
            b0: (1.0 - cw) / 2.0 / a0,
            b1: (1.0 - cw) / a0,
            b2: (1.0 - cw) / 2.0 / a0,
            a1: -2.0 * cw / a0,
            a2: (1.0 - alpha) / a0,
        };
        let (mode, bal) = (ctl.chan.load(Ordering::Relaxed), ctl.balance.load(Ordering::Relaxed));
        Chan { inner, ctl, ch, mode, bal, tick: 0, pend: None, lp: [bq, bq], z: [[0.0; 2]; 2] }
    }

    fn filt(&mut self, x: f32) -> f32 {
        let mut x = x;
        for i in 0..2 {
            let k = self.lp[i];
            let z = &mut self.z[i];
            let y = k.b0 * x + z[0];
            z[0] = k.b1 * x - k.a1 * y + z[1];
            z[1] = k.b2 * x - k.a2 * y;
            x = y;
        }
        x
    }
}

impl<S: Source<Item = i16>> Iterator for Chan<S> {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        if let Some(s) = self.pend.take() {
            return Some(s);
        }
        self.tick = self.tick.wrapping_add(1);
        if self.tick.is_multiple_of(256) {
            self.mode = self.ctl.chan.load(Ordering::Relaxed);
            self.bal = self.ctl.balance.load(Ordering::Relaxed);
        }
        if (self.mode == 0 && self.bal == 0) || self.ch != 2 {
            return self.inner.next();
        }
        let l = self.inner.next()? as f32;
        let r = self.inner.next().map(|v| v as f32).unwrap_or(l);
        let (ol, or) = match self.mode {
            1 => (l, l),
            2 => (r, r),
            3 => {
                let m = (l + r) * 0.5;
                (m, m)
            }
            4 => {
                let sd = (l - r) * 0.7;
                (sd, sd)
            }
            5 => {
                let y = self.filt((l + r) * 0.5) * 1.6;
                (y, y)
            }
            _ => (l, r),
        };
        // balance: turn down the side you pan away from
        let b = self.bal as f32 / 100.0;
        let (ol, or) = (ol * (1.0 - b.max(0.0)), or * (1.0 + b.min(0.0)));
        self.pend = Some(or.clamp(-32768.0, 32767.0) as i16);
        Some(ol.clamp(-32768.0, 32767.0) as i16)
    }
}

passes_on!(Chan, frame |_me| None, seek |me, pos| {
    me.pend = None;
    me.z = [[0.0; 2]; 2];
    me.inner.try_seek(pos)
});

/// Click track: `beats` clicks `interval` seconds apart (first one accented), mono 44.1 kHz.
fn click_buf(beats: u32, interval: f32) -> Vec<i16> {
    let rate = 44100.0f32;
    let step = (interval * rate) as usize;
    let total = step * beats as usize;
    let mut v = vec![0i16; total.max(1)];
    for b in 0..beats as usize {
        let f = if b == 0 { 1600.0 } else { 1100.0 };
        let start = b * step;
        for i in 0..(rate * 0.03) as usize {
            if start + i >= v.len() {
                break;
            }
            let t = i as f32 / rate;
            let s = (2.0 * std::f32::consts::PI * f * t).sin() * (-t * 140.0).exp();
            v[start + i] = (s * 14000.0) as i16;
        }
    }
    v
}

// ------------------------------------------------------------- equalizer
pub const EQ_FREQS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

/// Gains (dB per band) and on/off switch, shared between the UI and the audio thread.
pub struct EqShared {
    gains: Mutex<[f32; 10]>,
    /// the preamp in dB (as f32 bits): a plain gain before the bands, as in Winamp
    pre: AtomicU32,
    on: AtomicBool,
    version: AtomicU32,
}

impl EqShared {
    fn new() -> EqShared {
        EqShared {
            gains: Mutex::new([0.0; 10]),
            pre: AtomicU32::new(0f32.to_bits()),
            on: AtomicBool::new(false),
            version: AtomicU32::new(1),
        }
    }

    pub fn set(&self, gains: [f32; 10], pre: f32, on: bool) {
        if let Ok(mut g) = self.gains.lock() {
            *g = gains;
        }
        self.pre.store(pre.to_bits(), Ordering::Relaxed);
        self.on.store(on, Ordering::Relaxed);
        self.version.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

/// 10-band peaking equalizer (RBJ biquads). Passes audio through untouched when switched off or flat.
struct Equalizer<S: Source<Item = i16>> {
    inner: S,
    sh: Arc<EqShared>,
    chans: usize,
    rate: f32,
    coef: [Biquad; 10],
    active: [bool; 10],
    z: Vec<[[f32; 2]; 10]>,
    ver: u32,
    enabled: bool,
    any: bool,
    /// the preamp as a multiplier (1 = none)
    pre_k: f32,
    tick: u32,
    idx: usize,
}

impl<S: Source<Item = i16>> Equalizer<S> {
    fn new(inner: S, sh: Arc<EqShared>) -> Equalizer<S> {
        let chans = inner.channels().max(1) as usize;
        let rate = inner.sample_rate() as f32;
        let mut e = Equalizer {
            inner,
            sh,
            chans,
            rate,
            coef: [Biquad::default(); 10],
            active: [false; 10],
            z: vec![[[0.0; 2]; 10]; chans],
            ver: 0,
            enabled: false,
            any: false,
            pre_k: 1.0,
            tick: 0,
            idx: 0,
        };
        e.refresh();
        e
    }

    fn refresh(&mut self) {
        self.enabled = self.sh.on.load(Ordering::Relaxed);
        let v = self.sh.version.load(Ordering::Relaxed);
        if v == self.ver {
            return;
        }
        self.ver = v;
        let gains = self.sh.gains.lock().map(|g| *g).unwrap_or([0.0; 10]);
        let pre = f32::from_bits(self.sh.pre.load(Ordering::Relaxed));
        self.pre_k = if pre.abs() > 0.05 { 10f32.powf(pre / 20.0) } else { 1.0 };
        for b in 0..10 {
            let f = EQ_FREQS[b];
            let g = gains[b];
            self.active[b] = g.abs() > 0.05 && f < self.rate * 0.45;
            if self.active[b] {
                let a = 10f32.powf(g / 40.0);
                let w0 = 2.0 * std::f32::consts::PI * f / self.rate;
                let alpha = w0.sin() / (2.0 * 1.4);
                let cw = w0.cos();
                let a0 = 1.0 + alpha / a;
                self.coef[b] = Biquad {
                    b0: (1.0 + alpha * a) / a0,
                    b1: (-2.0 * cw) / a0,
                    b2: (1.0 - alpha * a) / a0,
                    a1: (-2.0 * cw) / a0,
                    a2: (1.0 - alpha / a) / a0,
                };
            }
        }
        self.any = self.active.iter().any(|x| *x) || self.pre_k != 1.0;
    }
}

impl<S: Source<Item = i16>> Iterator for Equalizer<S> {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        let s = self.inner.next()?;
        self.tick += 1;
        if self.tick >= 512 {
            self.tick = 0;
            self.refresh();
        }
        let c = self.idx;
        self.idx = (self.idx + 1) % self.chans;
        if !self.enabled || !self.any {
            return Some(s);
        }
        let mut x = s as f32 * self.pre_k;
        for b in 0..10 {
            if self.active[b] {
                let k = self.coef[b];
                let z = &mut self.z[c][b];
                let y = k.b0 * x + z[0];
                z[0] = k.b1 * x - k.a1 * y + z[1];
                z[1] = k.b2 * x - k.a2 * y;
                x = y;
            }
        }
        Some(x.clamp(-32768.0, 32767.0) as i16)
    }
}

passes_on!(Equalizer, frame |me| me.inner.current_frame_len(), seek |me, pos| {
    for ch in me.z.iter_mut() {
    *ch = [[0.0; 2]; 10];
    }
    me.inner.try_seek(pos)
});

// ------------------------------------------------------------------ demo recording
/// Recording a demo: the main track's samples are kept as they leave the effects (before the volume), and every
/// sink plays silently, so nothing is heard and nothing else on the computer is recorded.
pub static REC_ON: AtomicBool = AtomicBool::new(false);
pub static MUTED: AtomicBool = AtomicBool::new(false);
static REC: Mutex<Option<RecBuf>> = Mutex::new(None);

/// One sound a demo recording kept, with when it started: a piece of the song, a strummed chord, a played line, the
/// band (its lead-in, then its body round and round until `until`).
pub struct Piece {
    pub at: std::time::Instant,
    pub rate: u32,
    pub channels: u16,
    pub gain: f32,
    pub data: Vec<i16>,
    pub body: Vec<i16>,
    pub until: Option<std::time::Instant>,
    slot: Option<usize>,
    /// a piece of the song playing (not a chord, a line or the band)
    pub song: bool,
}

/// What a demo recording kept: every sound, each with its time.
pub struct RecBuf {
    pub pieces: Vec<Piece>,
}

/// Start keeping the sound (and mute the speakers).
pub fn rec_start() {
    MUTED.store(true, Ordering::Relaxed);
    rec_start_heard();
}

/// Start keeping the sound, still heard (recording yourself over it).
pub fn rec_start_heard() {
    *REC.lock().unwrap_or_else(|e| e.into_inner()) = Some(RecBuf { pieces: Vec::new() });
    REC_ON.store(true, Ordering::Relaxed);
}

/// Stop keeping the sound and hand over what was kept (anything still going on ends now).
pub fn rec_take() -> Option<RecBuf> {
    REC_ON.store(false, Ordering::Relaxed);
    let mut r = REC.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    let now = std::time::Instant::now();
    for p in r.pieces.iter_mut().filter(|p| !p.body.is_empty() && p.until.is_none()) {
        p.until = Some(now);
    }
    Some(r)
}

/// Keep a mono 44.1 kHz sound that starts now (a chord, a line, the chime); with a `body` that repeats from `slot`.
fn rec_sound(data: &[i16], body: &[i16], gain: f32, slot: Option<usize>) {
    if !REC_ON.load(Ordering::Relaxed) {
        return;
    }
    if let Some(r) = REC.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        r.pieces.push(Piece {
            at: std::time::Instant::now(),
            rate: 44100,
            channels: 1,
            gain,
            data: data.to_vec(),
            body: body.to_vec(),
            until: None,
            slot,
            song: false,
        });
    }
}

/// A repeating sound in `slot` stops now.
fn rec_slot_end(slot: usize) {
    if let Some(r) = REC.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let now = std::time::Instant::now();
        for p in r.pieces.iter_mut().filter(|p| p.slot == Some(slot) && p.until.is_none()) {
            p.until = Some(now);
        }
    }
}

/// A sink's volume, or silence while a demo records.
fn out(v: f32) -> f32 {
    if MUTED.load(Ordering::Relaxed) {
        0.0
    } else {
        v
    }
}

/// Pass-through source that copies the last and the first channel of samples into `Viz`.
struct Tap<S: Source<Item = i16>> {
    inner: S,
    viz: Arc<Mutex<Viz>>,
    scratch: Vec<f32>,
    scratch_first: Vec<f32>,
    first: f32,
    ch: u16,
    phase: u16,
    /// samples kept for a demo recording, handed over in batches
    rec: Vec<i16>,
}

impl<S: Source<Item = i16>> Tap<S> {
    fn new(inner: S, viz: Arc<Mutex<Viz>>) -> Tap<S> {
        let ch = inner.channels().max(1);
        Tap { inner, viz, scratch: Vec::with_capacity(256), scratch_first: Vec::with_capacity(256), first: 0.0, ch, phase: 0, rec: Vec::new() }
    }

    fn flush(&mut self) {
        if let Ok(mut guard) = self.viz.lock() {
            let v = &mut *guard;
            v.total += self.scratch.len() as u64;
            v.samples.append(&mut self.scratch);
            v.first.append(&mut self.scratch_first);
            for buf in [&mut v.samples, &mut v.first] {
                let len = buf.len();
                if len > 4096 {
                    buf.drain(0..len - 4096);
                }
            }
        } else {
            self.scratch.clear();
            self.scratch_first.clear();
        }
    }
}

impl<S: Source<Item = i16>> Iterator for Tap<S> {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        let s = self.inner.next()?;
        if REC_ON.load(Ordering::Relaxed) {
            self.rec.push(s);
            if self.rec.len() >= 4096 {
                // the piece just played: it started as long ago as it lasts
                let (rate, ch) = (self.inner.sample_rate().max(1), self.inner.channels().max(1));
                let secs = self.rec.len() as f64 / (rate as f64 * ch as f64);
                let at = std::time::Instant::now() - Duration::from_secs_f64(secs);
                if let Some(r) = REC.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    r.pieces.push(Piece {
                        at,
                        rate,
                        channels: ch,
                        gain: 1.0,
                        data: std::mem::take(&mut self.rec),
                        body: Vec::new(),
                        until: None,
                        slot: None,
                        song: true,
                    });
                }
                self.rec.clear();
            }
        }
        if self.phase == 0 {
            self.first = s as f32 / 32768.0;
        }
        self.phase += 1;
        if self.phase >= self.ch {
            self.phase = 0;
            self.scratch.push(s as f32 / 32768.0);
            self.scratch_first.push(self.first);
            if self.scratch.len() >= 256 {
                self.flush();
            }
        }
        Some(s)
    }
}

passes_on!(Tap, frame |me| me.inner.current_frame_len(), seek |me, pos| {
    me.inner.try_seek(pos)
});

/// Three soft rising notes.
fn chime_buf() -> Vec<i16> {
    let mut v = Vec::new();
    for (f, len) in [(659.3f32, 0.16f32), (784.0, 0.16), (1046.5, 0.5)] {
        let n = (len * 44100.0) as usize;
        for i in 0..n {
            let t = i as f32 / 44100.0;
            let env = (1.0 - i as f32 / n as f32).powi(2) * (i.min(200) as f32 / 200.0);
            v.push(((t * f * std::f32::consts::TAU).sin() * env * 9000.0) as i16);
        }
    }
    v
}

/// Play a count-in on its own sink and wait for it to finish.
fn play_clicks(handle: &OutputStreamHandle, beats: u32, interval: f32, vol: f32) {
    if let Ok(c) = Sink::try_new(handle) {
        c.set_volume(out((vol * 1.2).min(1.0)));
        c.append(rodio::buffer::SamplesBuffer::new(1, 44100, click_buf(beats, interval.clamp(0.15, 4.0))));
        c.sleep_until_end();
    }
}

/// Open the default output device; if that fails, try every device the system lists.
/// The sound outputs this computer has (speakers, headphones, paired Bluetooth devices...), by name.
#[cfg(not(windows))]
fn output_devices() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Ok(devs) = rodio::cpal::default_host().output_devices() {
        for d in devs {
            if let Ok(n) = d.name() {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}

/// The sound outputs, by name, and whether each is Bluetooth (Windows says which ones hang off the Bluetooth bus).
/// Asked of Windows directly: quick enough to look every second or so.
#[cfg(windows)]
pub fn outputs() -> Vec<(String, bool)> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{eRender, IDeviceTopology, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    let mut out = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return out;
        };
        let Ok(devs) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        for i in 0..devs.GetCount().unwrap_or(0) {
            let Ok(dev) = devs.Item(i) else { continue };
            let Some(name) =
                dev.OpenPropertyStore(STGM_READ).ok().and_then(|ps| ps.GetValue(&PKEY_Device_FriendlyName).ok()).and_then(|v| {
                    let p = v.Anonymous.Anonymous.Anonymous.pwszVal;
                    (!p.is_null()).then(|| p.to_string().unwrap_or_default())
                })
            else {
                continue;
            };
            // what the output is wired to: a Bluetooth one's path names the Bluetooth bus
            let wired = dev
                .Activate::<IDeviceTopology>(CLSCTX_ALL, None)
                .and_then(|t| t.GetConnector(0))
                .and_then(|c| c.GetDeviceIdConnectedTo())
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s.to_ascii_lowercase()
                })
                .unwrap_or_default();
            let bt = wired.contains("bthenum")
                || wired.contains("bthhfenum")
                || wired.contains("bthledevice")
                || looks_bluetooth(&name);
            if !out.iter().any(|o: &(String, bool)| o.0 == name) {
                out.push((name, bt));
            }
        }
    }
    out
}

/// The sound outputs, by name, and whether each is Bluetooth (guessed from the name here).
#[cfg(not(windows))]
pub fn outputs() -> Vec<(String, bool)> {
    output_devices().into_iter().map(|n| (n.clone(), looks_bluetooth(&n))).collect()
}

/// A name only a Bluetooth output has?
fn looks_bluetooth(name: &str) -> bool {
    let n = name.to_lowercase();
    ["bluetooth", "hands-free", "handsfree", "airpods", "a2dp"].iter().any(|w| n.contains(w))
}

/// Open the output with this name; if it is gone (unplugged, Bluetooth off), the default one.
pub(crate) fn open_named(name: Option<&str>) -> Result<(OutputStream, OutputStreamHandle), String> {
    if let Some(want) = name {
        if let Ok(devs) = rodio::cpal::default_host().output_devices() {
            for d in devs {
                if d.name().ok().as_deref() == Some(want) {
                    match OutputStream::try_from_device(&d) {
                        Ok(x) => {
                            log(&format!("audio: opened chosen device '{}'", want));
                            return Ok(x);
                        }
                        Err(e) => log(&format!("audio: chosen device '{}' failed: {}", want, e)),
                    }
                }
            }
        }
        log(&format!("audio: '{}' not available, using the default", want));
    }
    open_output()
}

fn open_output() -> Result<(OutputStream, OutputStreamHandle), String> {
    let why = match OutputStream::try_default() {
        Ok(x) => {
            log("audio: default output device opened");
            return Ok(x);
        }
        Err(e) => format!("default device failed: {}", e),
    };
    log(&format!("audio: {}", why));
    let host = rodio::cpal::default_host();
    if let Ok(devs) = host.output_devices() {
        for d in devs {
            let name = d.name().unwrap_or_else(|_| "?".to_string());
            match OutputStream::try_from_device(&d) {
                Ok(x) => {
                    log(&format!("audio: opened device '{}'", name));
                    return Ok(x);
                }
                Err(e) => log(&format!("audio: device '{}' failed: {}", name, e)),
            }
        }
    }
    Err(why)
}

impl Player {
    pub fn new() -> Player {
        let (tx, rx) = channel::<Cmd>();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let viz = Arc::new(Mutex::new(Viz::default()));
        let sh = shared.clone();
        let vz = viz.clone();
        let eq = Arc::new(EqShared::new());
        let eq_t = eq.clone();
        let ctl = Arc::new(Ctl::new());
        let ctl_t = ctl.clone();

        std::thread::spawn(move || {
            let (mut _stream, mut handle) = match open_output() {
                Ok(x) => x,
                Err(e) => {
                    let msg = format!("NO AUDIO OUTPUT: {}", e);
                    log(&msg);
                    let mut g = sh.lock().unwrap();
                    g.error = Some(msg.clone());
                    g.dead = Some(msg);
                    return;
                }
            };
            let mut sink: Option<Sink> = None;
            let mut vol = 0.64f32;
            let mut metro_vol = 0.8f32;
            let mut slots: [Option<(Sink, f32)>; 2] = [None, None];
            let mut once: Vec<Sink> = Vec::new();
            let mut drones: Vec<Sink> = Vec::new();
            let mut user_paused = false;
            let mut last_wraps = 0u32;
            let mut song_no = 0u64;
            // a crossfade: the song going out (its sink, when it began, how long, its volume) and the one coming in
            let mut fading: Option<(Sink, std::time::Instant, f32, f32)> = None;
            let mut fade_in: Option<(std::time::Instant, f32)> = None;
            // gapless: the song lined up to follow (its call-off switch, its bytes and rate), and starts seen so far
            let mut armed: Option<(Arc<AtomicBool>, Arc<Vec<u8>>, u32)> = None;
            let mut last_began = ctl_t.began.load(Ordering::Relaxed);
            // (a command the thread gives itself: the song again after `Revive`)
            let mut pending: Option<Cmd> = None;
            // the metronome's sounds as last sent, for `Revive`
            let mut slot_src: [Option<(Vec<i16>, Vec<i16>, f32)>; 2] = [None, None];

            loop {
                let wait = if fading.is_some() || fade_in.is_some() { 15 } else { 50 };
                match pending.take().map(Ok).unwrap_or_else(|| rx.recv_timeout(Duration::from_millis(wait))) {
                    Ok(cmd @ (Cmd::Play(_) | Cmd::Swap(..) | Cmd::PlayFade(..))) => {
                        let (bytes, swap, fade) = match cmd {
                            Cmd::Play(b) => (b, None, 0.0),
                            Cmd::Swap(b, p, paused) => (b, Some((p, paused)), 0.0),
                            Cmd::PlayFade(b, secs) => (b, None, secs),
                            _ => continue,
                        };
                        log(&format!("player: received {} bytes{}", bytes.len(), if fade > 0.0 { " (crossfade)" } else { "" }));
                        if let Some((c, ..)) = armed.take() {
                            c.store(true, Ordering::Relaxed);
                        }
                        if let Some((f, ..)) = fading.take() {
                            f.stop();
                        }
                        fade_in = None;
                        if let Some(s) = sink.take() {
                            // crossfading: the song going out keeps playing, turned down as the new one comes in
                            if fade > 0.0 && !user_paused {
                                fading = Some((s, std::time::Instant::now(), fade, out(vol)));
                            } else {
                                s.stop();
                            }
                        }
                        let sink_res = Sink::try_new(&handle);
                        let bytes = Arc::new(bytes);
                        let dec_res = open_song(bytes.clone());
                        match (sink_res, dec_res) {
                            (Ok(s), Ok(dec)) => {
                                let rate = dec.sample_rate();
                                log(&format!("decoder ok: {} Hz, {} ch", rate, dec.channels()));
                                s.set_volume(out(vol));
                                {
                                    let mut v = vz.lock().unwrap();
                                    v.samples.clear();
                                    v.first.clear();
                                    v.rate = rate;
                                    song_no += 1;
                                    v.song = Some((song_no, bytes));
                                }
                                let chain =
                                    Resample::new(Stretch::new(Looper::new(dec, ctl_t.clone()), ctl_t.clone()), ctl_t.clone());
                                let chain = Chan::new(chain, ctl_t.clone());
                                let beats = ctl_t.count_in.load(Ordering::Relaxed);
                                let bpm = ctl_t.bpm10.load(Ordering::Relaxed) as f32 / 10.0;
                                let counting = swap.is_none() && fade == 0.0 && beats > 0 && bpm > 0.0;
                                if fading.is_some() {
                                    s.set_volume(0.0);
                                    fade_in = Some((std::time::Instant::now(), fade));
                                }
                                if counting {
                                    s.pause();
                                }
                                s.append(Tap::new(Equalizer::new(chain, eq_t.clone()), vz.clone()));
                                last_wraps = ctl_t.wraps.load(Ordering::Relaxed);
                                user_paused = false;
                                if counting {
                                    let iv = 60.0 / bpm * 100.0 / ctl_t.speed.load(Ordering::Relaxed).max(25) as f32;
                                    play_clicks(&handle, beats, iv, vol);
                                    s.play();
                                }
                                if let Some((p, paused)) = swap {
                                    let d = Duration::try_from_secs_f32(p.max(0.0)).unwrap_or_default();
                                    let _ = s.try_seek(d);
                                    if paused {
                                        s.pause();
                                        user_paused = true;
                                    }
                                }
                                sink = Some(s);
                                let mut g = sh.lock().unwrap();
                                g.ended = false;
                                g.error = None;
                                g.pos = 0.0;
                                g.rate = rate;
                            }
                            (_, Err(e)) => {
                                let m = format!("DECODE: can't decode audio ({})", e);
                                log(&m);
                                vz.lock().unwrap().song = None;
                                sh.lock().unwrap().error = Some(m);
                            }
                            (Err(e), _) => {
                                let m = format!("Audio device error: {}", e);
                                log(&m);
                                sh.lock().unwrap().error = Some(m);
                            }
                        }
                    }
                    Ok(Cmd::Revive) => match open_output() {
                        Ok((s, h)) => {
                            let at = sh.lock().unwrap().pos;
                            let song = vz.lock().unwrap().song.as_ref().map(|(_, b)| b.clone());
                            let had = sink.take();
                            if let Some(old) = &had {
                                old.stop();
                            }
                            if let Some((f, ..)) = fading.take() {
                                f.stop();
                            }
                            fade_in = None;
                            for slot in slots.iter_mut() {
                                if let Some((m, _)) = slot.take() {
                                    m.stop();
                                }
                            }
                            _stream = s;
                            handle = h;
                            log("player: the output opened again");
                            // the metronome clicking again (from its first beat)
                            for (i, src) in slot_src.iter().enumerate() {
                                if let Some((lead, body, gain)) = src {
                                    if let Ok(m) = Sink::try_new(&handle) {
                                        m.set_volume(out(if i == 0 { metro_vol } else { (vol * gain).min(1.0) }));
                                        let _ = lead;
                                        m.append(rodio::buffer::SamplesBuffer::new(1, 44100, body.clone()).repeat_infinite());
                                        slots[i] = Some((m, *gain));
                                    }
                                }
                            }
                            if let (Some(_), Some(b)) = (had, song) {
                                pending = Some(Cmd::Swap((*b).clone(), at, user_paused));
                            }
                        }
                        Err(e) => log(&format!("player: the output couldn't be opened again: {}", e)),
                    },
                    Ok(Cmd::Device(name)) => match open_named(name.as_deref()) {
                        Ok((s, h)) => {
                            // nothing can move to the new output: stop it all, the app starts the song again there
                            if let Some(old) = sink.take() {
                                old.stop();
                            }
                            if let Some((f, ..)) = fading.take() {
                                f.stop();
                            }
                            fade_in = None;
                            if let Some((c, ..)) = armed.take() {
                                c.store(true, Ordering::Relaxed);
                            }
                            for slot in slots.iter_mut() {
                                if let Some((m, _)) = slot.take() {
                                    m.stop();
                                }
                            }
                            _stream = s;
                            handle = h;
                        }
                        Err(e) => {
                            let m = format!("Audio device error: {}", e);
                            log(&m);
                            sh.lock().unwrap().error = Some(m);
                        }
                    },
                    Ok(Cmd::Pause) => {
                        user_paused = true;
                        // (a crossfade ends at once: the song coming in at its own volume)
                        if let Some((f, ..)) = fading.take() {
                            f.stop();
                        }
                        if fade_in.take().is_some() {
                            if let Some(s) = &sink {
                                s.set_volume(out(vol));
                            }
                        }
                        if let Some(s) = &sink {
                            s.pause();
                        }
                    }
                    Ok(Cmd::Resume) => {
                        user_paused = false;
                        if let Some(s) = &sink {
                            // with a count-off on, it counts you back in
                            let beats = ctl_t.count_in.load(Ordering::Relaxed);
                            let bpm = ctl_t.bpm10.load(Ordering::Relaxed) as f32 / 10.0;
                            if beats > 0 && bpm > 0.0 {
                                let spd = ctl_t.speed.load(Ordering::Relaxed).max(25) as f32;
                                play_clicks(&handle, beats, 60.0 / bpm * 100.0 / spd, vol);
                            }
                            s.play();
                        }
                    }
                    Ok(Cmd::Seek(t)) => {
                        if let Some(s) = &sink {
                            let d = Duration::try_from_secs_f32(t.max(0.0)).unwrap_or_default();
                            let _ = s.try_seek(d);
                        }
                    }
                    Ok(Cmd::Volume(v)) => {
                        vol = v;
                        ctl_t.set_click_level(metro_vol, vol);
                        if let Some(s) = &sink {
                            s.set_volume(out(v));
                        }
                        // the band follows the main volume; the metronome (slot 0) has its own
                        if let Some((m, g)) = &slots[1] {
                            m.set_volume(out((v * g).min(1.0)));
                        }
                    }
                    Ok(Cmd::MetroVolume(v)) => {
                        metro_vol = v.clamp(0.0, 1.0);
                        ctl_t.set_click_level(metro_vol, vol);
                        if let Some((m, _)) = &slots[0] {
                            m.set_volume(out(metro_vol));
                        }
                    }
                    Ok(Cmd::Pcm(slot, lead, body, gain)) => {
                        let slot = (slot as usize).min(1);
                        if let Some((m, _)) = slots[slot].take() {
                            m.stop();
                        }
                        rec_slot_end(slot);
                        slot_src[slot] = (!body.is_empty() && cfg!(target_os = "ios")).then(|| (lead.clone(), body.clone(), gain));
                        if !body.is_empty() {
                            rec_sound(&lead, &body, gain, Some(slot));
                            if let Ok(m) = Sink::try_new(&handle) {
                                m.set_volume(out(if slot == 0 { metro_vol } else { (vol * gain).min(1.0) }));
                                if !lead.is_empty() {
                                    m.append(rodio::buffer::SamplesBuffer::new(1, 44100, lead));
                                }
                                m.append(rodio::buffer::SamplesBuffer::new(1, 44100, body).repeat_infinite());
                                slots[slot] = Some((m, gain));
                            }
                        }
                    }
                    Ok(Cmd::Once(pcm, gain)) => {
                        once.retain(|s| !s.empty());
                        rec_sound(&pcm, &[], gain, None);
                        if let Ok(c) = Sink::try_new(&handle) {
                            c.set_volume(out((vol * gain).clamp(0.2, 1.0)));
                            c.append(rodio::buffer::SamplesBuffer::new(1, 44100, pcm));
                            once.push(c);
                        }
                    }
                    Ok(Cmd::StopOnce) => {
                        for s in once.drain(..) {
                            s.stop();
                        }
                    }
                    Ok(Cmd::Drone(src, gain)) => {
                        drones.retain(|s| !s.empty());
                        if let Ok(c) = Sink::try_new(&handle) {
                            c.set_volume(out((vol * gain).clamp(0.2, 1.0)));
                            c.append(src);
                            drones.push(c);
                        }
                    }
                    Ok(Cmd::StopDrone) => {
                        for s in drones.drain(..) {
                            s.stop();
                        }
                    }
                    Ok(Cmd::Chime(v)) => {
                        if let Ok(c) = Sink::try_new(&handle) {
                            // (its own volume, whatever the music's)
                            c.set_volume(out(v.clamp(0.0, 1.0)));
                            c.append(rodio::buffer::SamplesBuffer::new(1, 44100, chime_buf()));
                            c.detach();
                        }
                    }
                    Ok(Cmd::Queue(bytes)) => {
                        if let Some((c, ..)) = armed.take() {
                            c.store(true, Ordering::Relaxed);
                        }
                        let bytes = Arc::new(bytes);
                        match (&sink, open_song(bytes.clone())) {
                            (Some(s), Ok(dec)) => {
                                let rate = dec.sample_rate();
                                let cancel = Arc::new(AtomicBool::new(false));
                                let chain = Resample::new(
                                    Stretch::new(Looper::queued(dec, ctl_t.clone(), cancel.clone()), ctl_t.clone()),
                                    ctl_t.clone(),
                                );
                                s.append(Tap::new(Equalizer::new(Chan::new(chain, ctl_t.clone()), eq_t.clone()), vz.clone()));
                                log(&format!("player: lined up {} bytes to follow", bytes.len()));
                                armed = Some((cancel, bytes, rate));
                            }
                            (_, Err(e)) => log(&format!("player: couldn't line up the next song ({})", e)),
                            _ => {}
                        }
                    }
                    Ok(Cmd::Unqueue) => {
                        if let Some((c, ..)) = armed.take() {
                            c.store(true, Ordering::Relaxed);
                        }
                    }
                    Ok(Cmd::Stop) => {
                        user_paused = false;
                        if let Some((c, ..)) = armed.take() {
                            c.store(true, Ordering::Relaxed);
                        }
                        if let Some((f, ..)) = fading.take() {
                            f.stop();
                        }
                        fade_in = None;
                        if let Some(s) = sink.take() {
                            s.stop();
                        }
                        ctl_t.pos_fr.store(0, Ordering::Relaxed);
                        {
                            let mut v = vz.lock().unwrap();
                            v.samples.clear();
                            v.first.clear();
                            v.song = None;
                        }
                        let mut g = sh.lock().unwrap();
                        g.ended = false;
                        g.pos = 0.0;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }

                // the song lined up to follow has started: it is the one playing now (the app is told)
                let b = ctl_t.began.load(Ordering::Relaxed);
                if b != last_began {
                    last_began = b;
                    let rate = armed.as_ref().map_or(44100, |a| a.2);
                    if let Some((_, bytes, rate)) = armed.take() {
                        let mut v = vz.lock().unwrap();
                        v.samples.clear();
                        v.first.clear();
                        v.rate = rate;
                        song_no += 1;
                        v.song = Some((song_no, bytes));
                    }
                    log("player: the next song began, no gap");
                    {
                        let mut g = sh.lock().unwrap();
                        g.advanced = true;
                        g.pos = 0.0;
                        g.rate = rate;
                    }
                    if let Some(wake) = WAKE.get() {
                        wake();
                    }
                }
                // a crossfade going on: equal power (the sum stays as loud), out with a cosine, in with a sine
                if let Some((f, t0, secs, v0)) = fading.take() {
                    let k = (t0.elapsed().as_secs_f32() / secs.max(0.05)).min(1.0);
                    if k >= 1.0 || f.empty() {
                        f.stop();
                    } else {
                        f.set_volume(v0 * (k * std::f32::consts::FRAC_PI_2).cos());
                        fading = Some((f, t0, secs, v0));
                    }
                }
                if let Some((t0, secs)) = fade_in {
                    let k = (t0.elapsed().as_secs_f32() / secs.max(0.05)).min(1.0);
                    if let Some(s) = &sink {
                        s.set_volume(out(vol) * (k * std::f32::consts::FRAC_PI_2).sin());
                    }
                    if k >= 1.0 {
                        fade_in = None;
                    }
                }
                let w = ctl_t.wraps.load(Ordering::Relaxed);
                if w != last_wraps {
                    last_wraps = w;
                    let beats = ctl_t.count_in.load(Ordering::Relaxed);
                    let bpm = ctl_t.bpm10.load(Ordering::Relaxed) as f32 / 10.0;
                    if beats > 0 && bpm > 0.0 && !user_paused {
                        if let Some(s) = &sink {
                            let spd = ctl_t.speed.load(Ordering::Relaxed).max(25) as f32;
                            let rate = ctl_t.rate.load(Ordering::Relaxed).max(1) as f32;
                            // let the audio that is already buffered ahead of the wrap play out first
                            let wait = 3500.0 * 100.0 / spd / rate * 1000.0 + 60.0;
                            std::thread::sleep(Duration::from_millis(wait as u64));
                            s.pause();
                            play_clicks(&handle, beats, 60.0 / bpm * 100.0 / spd, vol);
                            let a = ctl_t.a_ms.load(Ordering::Relaxed) as u64;
                            let _ = s.try_seek(Duration::from_millis(a));
                            s.play();
                            last_wraps = ctl_t.wraps.load(Ordering::Relaxed);
                        }
                    }
                }
                let pos = if sink.is_some() { ctl_t.pos() } else { 0.0 };
                let finished = sink.as_ref().map(|s| s.empty()).unwrap_or(false);
                if finished {
                    sink = None;
                }
                let mut g = sh.lock().unwrap();
                g.pos = pos;
                if finished {
                    if pos < 1.0 {
                        // The decoder gave us (almost) nothing: don't treat that as "track finished",
                        // or the whole queue would race by in silence.
                        log("decoder produced no audio");
                        g.error = Some("DECODE: decoder produced no audio".to_string());
                    } else {
                        g.ended = true;
                    }
                    drop(g);
                    if let Some(wake) = WAKE.get() {
                        wake();
                    }
                }
            }
        });

        Player { tx, shared, viz, eq, ctl }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    /// The way to the player for a part that runs apart from the app's frame (the phone's media controls).
    #[allow(dead_code)]
    pub fn sender(&self) -> Sender<Cmd> {
        self.tx.clone()
    }
}

/// How the song is being heard, for EXPORT WAV: speed, pitch (cents), ear mode, balance and the equalizer.
pub struct Fx {
    pub speed: u32,
    pub cents: i32,
    pub chan: u32,
    pub balance: i32,
    pub eq: ([f32; 10], f32, bool),
}

/// The player's own chain (speed, pitch, ear mode, balance, equalizer) run off-line over `src`, so a file saved
/// sounds the way the song is playing. Returns the samples, channels and rate.
pub fn render<S: Source<Item = i16>>(src: S, fx: &Fx) -> (Vec<i16>, u16, u32) {
    let ctl = Arc::new(Ctl::new());
    ctl.rate.store(src.sample_rate(), Ordering::Relaxed);
    ctl.set_speed(fx.speed);
    ctl.set_semis(fx.cents);
    ctl.set_chan(fx.chan);
    ctl.set_balance(fx.balance);
    let eq = Arc::new(EqShared::new());
    eq.set(fx.eq.0, fx.eq.1, fx.eq.2);
    let chain = Equalizer::new(Chan::new(Resample::new(Stretch::new(src, ctl.clone()), ctl.clone()), ctl), eq);
    let (ch, rate) = (chain.channels(), chain.sample_rate());
    (chain.collect(), ch, rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ahead_at_the_exact_frame() {
        // a 3 s 44.1 kHz stereo WAV whose left channel counts frames and whose right is the left turned over
        let n = 44100 * 3;
        let mut wav = Vec::new();
        for (tag, v) in [("RIFF", 36 + n as u32 * 4), ("WAVE", 0), ("fmt ", 16)] {
            wav.extend_from_slice(tag.as_bytes());
            if v > 0 {
                wav.extend_from_slice(&v.to_le_bytes());
            }
        }
        for v in [1u16, 2] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&(44100u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(n as u32 * 4).to_le_bytes());
        let at = |i: usize| (i % 30000) as i16;
        for i in 0..n {
            wav.extend_from_slice(&at(i).to_le_bytes());
            wav.extend_from_slice(&(-at(i)).to_le_bytes());
        }
        let song = (1, Arc::new(wav));
        let mut a = Ahead::default();
        // from the start, far on, a jump back, a little on, far on again; then past the end
        let len = (0.01f64 * 44100.0).ceil() as usize + 1;
        for (t, first) in [(0.0, 0), (1.5, 66150), (0.25, 11025), (0.5, 22050), (2.5, 110250)] {
            let (last, left, rate) = a.read(&song, t, 0.01).unwrap();
            assert_eq!(rate, 44100);
            assert_eq!(left.len(), len);
            for i in [0, 1, len - 1] {
                assert_eq!(left[i], at(first + i) as f32 / 32768.0, "at {} s, frame {}", t, i);
                assert_eq!(last[i], -left[i]);
            }
        }
        let (last, _, _) = a.read(&song, 3.5, 0.01).unwrap();
        assert!(last.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn song_clicks_land_on_their_beats_after_seeks_and_loops() {
        // a silent 48 kHz stereo song, clicks at 0.5 s, 1.25 s and 2.0 s: each starts on its exact frame, in both
        // channels, after a seek and after the loop jumps back
        let silent = rodio::buffer::SamplesBuffer::new(2, 48000, vec![0i16; 48000 * 2 * 3]);
        let ctl = Arc::new(Ctl::new());
        let one = vec![0.5f32; 100];
        ctl.set_song_clicks(Some(SongClicks { beats: vec![0.5, 1.25, 2.0], accent: vec![true, false, false], hi: one.clone(), lo: one, gain: 1.0 }));
        let mut l = Looper::new(silent, ctl.clone());
        // the source frame the next click starts on
        let first_on = |l: &mut Looper<_>| -> u64 {
            // (past the end of a click still sounding)
            while l.sounding.is_some() {
                l.next();
                l.next();
            }
            loop {
                let f = l.frame;
                let a = l.next().unwrap();
                let b = l.next().unwrap();
                if a != 0 {
                    assert_eq!(a, b, "both channels");
                    return f;
                }
            }
        };
        assert_eq!(first_on(&mut l), 24000);
        assert_eq!(first_on(&mut l), 60000);
        l.try_seek(Duration::from_millis(1900)).unwrap();
        assert_eq!(first_on(&mut l), 96000);
        // a loop from 1.2 s to 1.5 s: the 1.25 s click comes on again each time round
        ctl.set_loop(true, 1.2, 1.5);
        l.try_seek(Duration::from_millis(1300)).unwrap();
        for _ in 0..3 {
            assert_eq!(first_on(&mut l), 60000);
        }
        assert!(ctl.wraps() >= 2);
    }

    #[test]
    fn a_count_off_comes_after_the_loop_ends_not_after_its_start_plays() {
        // a steady 48 kHz stereo song, looped from 0.5 s to 1 s with a 4-beat count-off: at B silence (one pass
        // counted), never the loop's start; the player's seek back to A brings the song in again
        let song = rodio::buffer::SamplesBuffer::new(2, 48000, vec![1000i16; 48000 * 2 * 3]);
        let ctl = Arc::new(Ctl::new());
        let mut l = Looper::new(song, ctl.clone());
        ctl.set_loop(true, 0.5, 1.0);
        ctl.set_count_in(4, 120.0);
        l.try_seek(Duration::from_millis(500)).unwrap();
        let w0 = ctl.wraps();
        let heard: Vec<i16> = (0..48000 * 2).map(|_| l.next().unwrap()).collect();
        assert!(heard[..24000 * 2].iter().all(|v| *v == 1000), "the loop plays to B");
        assert!(heard[24000 * 2..].iter().all(|v| *v == 0), "then silence, not A again");
        assert_eq!(ctl.wraps(), w0 + 1);
        l.try_seek(Duration::from_millis(500)).unwrap();
        assert_eq!(l.next(), Some(1000));
        // never counted in (paused right at B): back to A by itself after two seconds, not counted again
        for _ in 0..(24000 - 1) * 2 + 1 {
            l.next();
        }
        let w1 = ctl.wraps();
        let gap = (0..2 * 48000 * 2).filter(|_| l.next() == Some(0)).count();
        assert_eq!(gap, 2 * 48000 * 2);
        assert_eq!(l.next(), Some(1000));
        assert_eq!(ctl.wraps(), w1 + 1);
        // no count-off: straight round from B to A, as before
        ctl.set_count_in(0, 120.0);
        l.try_seek(Duration::from_millis(990)).unwrap();
        assert!((0..48000).all(|_| l.next() == Some(1000)));
    }

    fn tone(secs: f32) -> rodio::buffer::SamplesBuffer<i16> {
        let n = (secs * 44100.0) as usize;
        let v: Vec<i16> = (0..n)
            .flat_map(|i| {
                let s = ((i as f32 * 440.0 * std::f32::consts::TAU / 44100.0).sin() * 8000.0) as i16;
                [s, s]
            })
            .collect();
        rodio::buffer::SamplesBuffer::new(2, 44100, v)
    }

    #[test]
    fn render_keeps_length_and_follows_speed() {
        let plain = Fx { speed: 100, cents: 0, chan: 0, balance: 0, eq: ([0.0; 10], 0.0, false) };
        let (a, ch, rate) = render(tone(2.0), &plain);
        assert_eq!((ch, rate), (2, 44100));
        let secs = a.len() as f32 / 2.0 / 44100.0;
        assert!((secs - 2.0).abs() < 0.2, "as it is: {} s", secs);
        let half = Fx { speed: 50, ..plain };
        let (b, _, _) = render(tone(2.0), &half);
        let secs = b.len() as f32 / 2.0 / 44100.0;
        assert!((secs - 4.0).abs() < 0.4, "half speed is twice as long: {} s", secs);
    }

    fn stereo(b: i32) -> Vec<i16> {
        let ctl = Arc::new(Ctl::new());
        ctl.set_balance(b);
        let src = rodio::buffer::SamplesBuffer::new(2, 44100, vec![1000i16; 2000]);
        Chan::new(src, ctl).collect()
    }

    #[test]
    fn balance_pans() {
        let mid = stereo(0);
        assert!(mid.iter().all(|&s| s == 1000), "centre: as recorded");
        let right = stereo(100);
        assert!(right.chunks(2).all(|f| f[0] == 0 && f[1] == 1000), "full right: the left side is silent");
        let left = stereo(-50);
        assert!(left.chunks(2).all(|f| f[0] == 1000 && f[1] == 500), "half left: the right side at half");
    }
}
