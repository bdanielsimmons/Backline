//! Our own symphonia-based decoder. rodio 0.19's built-in one panics on MP4/AAC
//! ("Seek errors should not occur during initialization") because it never tells
//! symphonia how long the in-memory file is, so the MP4 reader can't seek to the index.
//! Here the byte length is known, so it works.

use rodio::source::SeekError;
use rodio::Source;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SErr;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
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

pub struct SymSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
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
        let len = bytes.len() as u64;
        let mss = MediaSourceStream::new(Box::new(MemSrc { cur: Cursor::new(Bytes(bytes)), len }), Default::default());
        let hint = Hint::new();
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| format!("unrecognized format: {}", e))?;
        let mut format = probed.format;
        let (track_id, params) = {
            let t = format
                .tracks()
                .iter()
                .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
                .ok_or_else(|| "no playable audio track".to_string())?;
            (t.id, t.codec_params.clone())
        };
        let dur = params.time_base.zip(params.n_frames).map(|(tb, n)| {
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
                    break (spec.rate, spec.channels.count() as u16, sb.samples().to_vec());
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
            buf: first,
            idx: 0,
            rate,
            channels: channels.max(1),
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
                    self.buf = samples;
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
