//! Our own symphonia-based decoder. rodio 0.19's built-in one panics on MP4/AAC
//! ("Seek errors should not occur during initialization") because it never tells
//! symphonia how long the in-memory file is, so the MP4 reader can't seek to the index.
//! Here the byte length is known, so it works.

use rodio::source::SeekError;
use rodio::Source;
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecType, Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SErr;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, Track};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

/// The file's bytes, which other decoders of the same song may share.
struct Bytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

struct MemSrc {
    cur: Cursor<Bytes>,
    len: u64,
}

impl Read for MemSrc {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.cur.read(b)
    }
}

impl Seek for MemSrc {
    fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
        self.cur.seek(p)
    }
}

impl MediaSource for MemSrc {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// A file's own number for its sound track picks: its length and its first 64 KiB, hashed (the same file found
/// again under another name, moved, or downloaded again keeps its pick).
pub fn fingerprint(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ b.len() as u64;
    for x in &b[..b.len().min(65536)] {
        h = (h ^ *x as u64).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Which of a file's sound tracks plays (a video with more than one: OBS's mix, call and microphone, or two
/// languages), by the file's `fingerprint`: the number of the track among its sound tracks. Every decoder of the
/// file (the player, the waveform, stems, EXPORT) takes the same one. Saved in settings (`sound_picks`).
static PICKS: Mutex<Option<HashMap<u64, usize>>> = Mutex::new(None);

pub fn set_pick(fp: u64, k: usize) {
    let mut g = PICKS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if k == 0 {
        m.remove(&fp);
    } else {
        m.insert(fp, k);
    }
}

pub fn picks() -> HashMap<u64, usize> {
    PICKS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

fn pick_of(fp: u64) -> usize {
    PICKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&fp).copied()).unwrap_or(0)
}

/// The tracks of a file that hold sound (a video's picture track and any track symphonia doesn't know left out).
fn sound_of(format: &dyn FormatReader) -> Vec<Track> {
    format.tracks().iter().filter(|t| t.codec_params.codec != CODEC_TYPE_NULL).cloned().collect()
}

pub fn can_decode(t: &Track) -> bool {
    symphonia::default::get_codecs().get_codec(t.codec_params.codec).is_some()
}

/// A sound's kind by name, for messages and the track list.
fn codec_name(c: CodecType) -> String {
    use symphonia::core::codecs::*;
    let known = [
        (CODEC_TYPE_AAC, "AAC"),
        (CODEC_TYPE_MP3, "MP3"),
        (CODEC_TYPE_FLAC, "FLAC"),
        (CODEC_TYPE_ALAC, "ALAC"),
        (CODEC_TYPE_VORBIS, "Vorbis"),
        (CODEC_TYPE_OPUS, "Opus"),
        (CODEC_TYPE_EAC3, "E-AC-3"),
        (CODEC_TYPE_WMA, "WMA"),
        (CODEC_TYPE_SPEEX, "Speex"),
        (CODEC_TYPE_MP2, "MP2"),
        (CODEC_TYPE_MP1, "MP1"),
    ];
    if let Some((_, n)) = known.iter().find(|(k, _)| *k == c) {
        return n.to_string();
    }
    match symphonia::default::get_codecs().get_codec(c) {
        Some(d) if d.short_name.starts_with("pcm") => "PCM".to_string(),
        Some(d) => d.short_name.to_uppercase(),
        None => "an unknown kind".to_string(),
    }
}

/// How a sound track is named in the list: "Track 2 · English · AAC stereo".
fn track_label(k: usize, t: &Track) -> String {
    let lang = t.language.as_deref().filter(|l| !l.is_empty() && *l != "und").map(|l| {
        let names = [
            ("eng", "English"), ("en", "English"), ("spa", "Spanish"), ("es", "Spanish"), ("fra", "French"),
            ("fre", "French"), ("fr", "French"), ("deu", "German"), ("ger", "German"), ("de", "German"),
            ("ita", "Italian"), ("it", "Italian"), ("por", "Portuguese"), ("pt", "Portuguese"), ("jpn", "Japanese"),
            ("ja", "Japanese"), ("kor", "Korean"), ("ko", "Korean"), ("zho", "Chinese"), ("chi", "Chinese"),
            ("zh", "Chinese"), ("rus", "Russian"), ("ru", "Russian"),
        ];
        names.iter().find(|(c, _)| c.eq_ignore_ascii_case(l)).map_or(l.to_uppercase(), |(_, n)| n.to_string())
    });
    let ch = match t.codec_params.channels.map(|c| c.count()) {
        Some(1) => " mono",
        Some(2) => " stereo",
        Some(6) => " 5.1",
        Some(8) => " 7.1",
        Some(_) => " surround",
        None => "",
    };
    let mut parts = vec![format!("Track {}", k + 1)];
    parts.extend(lang);
    parts.push(format!("{}{}", codec_name(t.codec_params.codec), ch));
    parts.join(" \u{00B7} ")
}

/// A file's sound tracks by name and the one that plays (`set_pick`), with its `fingerprint`; None when it can't
/// be read.
pub fn sound_tracks(bytes: Arc<Vec<u8>>) -> Option<(u64, Vec<String>, usize)> {
    let fp = fingerprint(&bytes);
    let len = bytes.len() as u64;
    let mss = MediaSourceStream::new(Box::new(MemSrc { cur: Cursor::new(Bytes(bytes)), len }), Default::default());
    let probed = symphonia::default::get_probe().format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default()).ok()?;
    let sound = sound_of(probed.format.as_ref());
    let labels: Vec<String> = sound.iter().enumerate().map(|(k, t)| track_label(k, t)).collect();
    let at = chosen(&sound, fp)?;
    Some((fp, labels, at))
}

/// The sound track that plays: the one picked for this file when it can be decoded, else the first that can.
fn chosen(sound: &[Track], fp: u64) -> Option<usize> {
    let want = pick_of(fp);
    if sound.get(want).is_some_and(can_decode) {
        return Some(want);
    }
    sound.iter().position(can_decode)
}

/// Sound in more than two channels (a video's 5.1) folded down to stereo, the centre and the surrounds in both
/// sides (L R C LFE Ls Rs, symphonia's order; others: their first two).
pub fn fold(samples: Vec<i16>, ch: usize) -> Vec<i16> {
    if ch <= 2 {
        return samples;
    }
    let mut out = Vec::with_capacity(samples.len() / ch * 2);
    for f in samples.chunks_exact(ch) {
        let (l, r) = if ch >= 6 {
            let c = f[2] as f32 * 0.707;
            (f[0] as f32 + c + f[4] as f32 * 0.707, f[1] as f32 + c + f[5] as f32 * 0.707)
        } else {
            (f[0] as f32, f[1] as f32)
        };
        let k = if ch >= 6 { 0.586 } else { 1.0 };
        out.push((l * k).clamp(-32768.0, 32767.0) as i16);
        out.push((r * k).clamp(-32768.0, 32767.0) as i16);
    }
    out
}

pub struct SymSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    /// the file's own channels (more than two are folded to stereo: `fold`)
    src_ch: usize,
    buf: Vec<i16>,
    idx: usize,
    rate: u32,
    channels: u16,
    dur: Option<Duration>,
    tb: Option<TimeBase>,
    /// samples still to discard after a coarse seek, so seeks land on the exact frame
    skip: usize,
    /// packets that wouldn't decode (heard as silence): in all, and in a row just now
    pub bad: u32,
    bad_run: u32,
}

impl SymSource {
    pub fn new(bytes: Vec<u8>) -> Result<SymSource, String> {
        SymSource::shared(Arc::new(bytes))
    }

    /// A decoder over a file other decoders may be reading too.
    pub fn shared(bytes: Arc<Vec<u8>>) -> Result<SymSource, String> {
        let fp = fingerprint(&bytes);
        let len = bytes.len() as u64;
        let mss = MediaSourceStream::new(Box::new(MemSrc { cur: Cursor::new(Bytes(bytes)), len }), Default::default());
        let hint = Hint::new();
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| format!("unrecognized format: {}", e))?;
        let mut format = probed.format;
        let (track_id, params) = {
            let sound = sound_of(format.as_ref());
            let k = chosen(&sound, fp).ok_or_else(|| match sound.first() {
                Some(t) => format!("its sound is {}, which Backline can't play", codec_name(t.codec_params.codec)),
                None => "it has no sound Backline can play (Opus, AC-3 and DTS can't be played)".to_string(),
            })?;
            (sound[k].id, sound[k].codec_params.clone())
        };
        // (a header saying 0 means not known: a sound in pieces, see `sources::media_duration`)
        let dur = params.time_base.zip(params.n_frames.filter(|&n| n > 0)).map(|(tb, n)| {
            let t = tb.calc_time(n);
            Duration::from_secs_f64(t.seconds as f64 + t.frac)
        });
        let mut decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| format!("codec not supported: {}", e))?;

        // Decode the first packet so we know the real rate / channel count.
        let mut errors = 0;
        let (rate, channels, first) = loop {
            let pkt = format.next_packet().map_err(|e| format!("read: {}", e))?;
            if pkt.track_id() != track_id {
                continue;
            }
            match decoder.decode(&pkt) {
                Ok(d) => {
                    let spec = *d.spec();
                    let mut sb = SampleBuffer::<i16>::new(d.capacity() as u64, spec);
                    sb.copy_interleaved_ref(d);
                    let ch = spec.channels.count();
                    break (spec.rate, ch, fold(sb.samples().to_vec(), ch));
                }
                Err(SErr::DecodeError(_)) => {
                    errors += 1;
                    if errors > 50 {
                        return Err("too many decode errors".to_string());
                    }
                }
                Err(e) => return Err(format!("decode: {}", e)),
            }
        };
        Ok(SymSource {
            format,
            decoder,
            track_id,
            src_ch: channels,
            buf: first,
            idx: 0,
            rate,
            channels: channels.clamp(1, 2) as u16,
            dur,
            tb: params.time_base,
            skip: 0,
            bad: 0,
            bad_run: 0,
        })
    }
}

impl Iterator for SymSource {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        loop {
            if self.idx < self.buf.len() {
                let s = self.buf[self.idx];
                self.idx += 1;
                return Some(s);
            }
            let pkt = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return None,
            };
            if pkt.track_id() != self.track_id {
                continue;
            }
            // a panic inside the codec must not kill the audio thread silently
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.decoder.decode(&pkt).map(|d| {
                    let spec = *d.spec();
                    let mut sb = SampleBuffer::<i16>::new(d.capacity() as u64, spec);
                    sb.copy_interleaved_ref(d);
                    sb.samples().to_vec()
                })
            }));
            match res {
                Ok(Ok(samples)) => {
                    self.bad_run = 0;
                    self.buf = fold(samples, self.src_ch);
                }
                // a damaged stretch (a download that went wrong): heard as silence its length, so the song's time
                // stays true and it plays on past it; only a file damaged from here on (some 10 s of nothing but
                // bad packets) ends the song
                _ => {
                    self.bad += 1;
                    self.bad_run += 1;
                    if self.bad_run > 430 {
                        return None;
                    }
                    self.decoder.reset();
                    let frames = self.tb.map_or(0.0, |tb| {
                        let t = tb.calc_time(pkt.dur());
                        (t.seconds as f64 + t.frac) * self.rate as f64
                    });
                    let n = (frames.round() as usize).min(self.rate as usize) * self.channels as usize;
                    if n == 0 {
                        continue;
                    }
                    self.buf = vec![0; n];
                }
            }
            self.idx = 0;
            if self.skip > 0 {
                let n = self.skip.min(self.buf.len());
                self.idx = n;
                self.skip -= n;
            }
        }
    }
}

impl Source for SymSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.dur
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let t = Time::new(pos.as_secs(), pos.subsec_nanos() as f64 / 1e9);
        match self.format.seek(SeekMode::Coarse, SeekTo::Time { time: t, track_id: Some(self.track_id) }) {
            Ok(to) => {
                self.decoder.reset();
                self.buf.clear();
                self.idx = 0;
                self.skip = 0;
                if let Some(tb) = self.tb {
                    let diff = to.required_ts.saturating_sub(to.actual_ts);
                    let d = tb.calc_time(diff);
                    let frames = (d.seconds as f64 + d.frac) * self.rate as f64;
                    self.skip = frames.round() as usize * self.channels as usize;
                }
                Ok(())
            }
            Err(_) => Err(SeekError::NotSupported { underlying_source: "symphonia" }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording's sound tracks, and how loud the first 10 seconds of each are (run by hand:
    /// BACKLINE_TRACKS=<an MKV / MP4 / MOV>): checks a file with several tracks reads each one.
    #[test]
    #[ignore]
    fn lists_and_plays_each_sound_track() {
        let Ok(path) = std::env::var("BACKLINE_TRACKS") else { return };
        let bytes = Arc::new(std::fs::read(&path).unwrap());
        let (fp, names, at) = sound_tracks(bytes.clone()).expect("no sound tracks");
        println!("{} sound tracks (playing {}): {:?}", names.len(), at + 1, names);
        for k in 0..names.len() {
            set_pick(fp, k);
            let mut s = SymSource::shared(bytes.clone()).unwrap();
            let (rate, ch) = (s.sample_rate(), s.channels());
            let n = (rate as usize) * (ch as usize) * 10;
            let got: Vec<i16> = s.by_ref().take(n).collect();
            let rms = (got.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / got.len().max(1) as f64).sqrt();
            println!("  track {}: {} Hz, {} ch, {} samples, loudness {:.0}, bad packets {}", k + 1, rate, ch, got.len(), rms, s.bad);
            assert!(!got.is_empty());
        }
        set_pick(fp, 0);
    }

    /// Songs from the cache decoded start to end (run by hand: BACKLINE_DECODE=<a song, a folder, or a .txt listing
    /// songs one a line>): how far each gets, and how many packets wouldn't decode (a damaged download).
    #[test]
    #[ignore]
    fn decodes_a_cached_song() {
        let Ok(path) = std::env::var("BACKLINE_DECODE") else { return };
        let path = std::path::PathBuf::from(path);
        let files: Vec<std::path::PathBuf> = if path.extension().is_some_and(|x| x == "txt") {
            std::fs::read_to_string(&path).unwrap().lines().filter(|l| !l.trim().is_empty()).map(|l| l.trim().into()).collect()
        } else if path.is_dir() {
            let mut v: Vec<_> = std::fs::read_dir(&path).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "m4a" || x == "mp3" || x == "flac")).collect();
            v.sort();
            v
        } else {
            vec![path]
        };
        for f in files {
            let Ok(mut s) = SymSource::new(std::fs::read(&f).unwrap()) else {
                eprintln!("{}: won't open", f.display());
                continue;
            };
            let (rate, ch) = (s.sample_rate() as f64, s.channels() as f64);
            let dur = s.total_duration().map_or(0.0, |d| d.as_secs_f64());
            let mut n = 0u64;
            while s.next().is_some() {
                n += 1;
            }
            let got = n as f64 / rate / ch;
            let flag = if s.bad > 0 || got < dur - 2.0 { "  <-- DAMAGED" } else { "" };
            eprintln!("{}: decoded {:.1} s of {:.1} s, {} bad packets{}", f.display(), got, dur, s.bad, flag);
        }
    }

    /// A damaged stretch in the middle of a song (bytes overwritten, as two downloads into one file left it) plays as
    /// silence its length: the song still runs its whole time (run by hand: BACKLINE_DECODE_SONG=<a good m4a>).
    #[test]
    #[ignore]
    fn plays_on_past_a_damaged_stretch() {
        let Ok(path) = std::env::var("BACKLINE_DECODE_SONG") else { return };
        let song = std::fs::read(path).unwrap();
        let mut whole = SymSource::new(song.clone()).unwrap();
        let (rate, ch) = (whole.sample_rate() as f64, whole.channels() as f64);
        let mut n_whole = 0u64;
        while whole.next().is_some() {
            n_whole += 1;
        }
        let mut hurt = song;
        let (a, b) = (hurt.len() * 2 / 5, hurt.len() * 2 / 5 + 40_000);
        for (i, x) in hurt[a..b].iter_mut().enumerate() {
            *x = (i as u32).wrapping_mul(2_654_435_761).to_le_bytes()[1];
        }
        let mut s = SymSource::new(hurt).unwrap();
        let mut n = 0u64;
        while s.next().is_some() {
            n += 1;
        }
        let (got, want) = (n as f64 / rate / ch, n_whole as f64 / rate / ch);
        assert!(s.bad > 0, "the damage was noticed");
        assert!((got - want).abs() < 1.0, "played {:.1} s of {:.1} s", got, want);
    }
}
