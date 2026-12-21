//! An M4A writer for sound taken out of a video as it is (no decoding, nothing lost): the AAC frames of one or more
//! sound tracks go into one file, every track kept, so a recording with several (OBS: you, the call, the room) still
//! offers each in Sound Track. Used by `soundcopy` (a big video on this computer, a video in Dropbox).
//!
//! The file: ftyp, then mdat (the frames, written as they come), then moov (where each frame is) at the end. Each
//! frame is its own chunk, so the tables stay simple.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

/// One sound track going in.
pub struct Track {
    pub rate: u32,
    pub channels: u16,
    /// AAC's AudioSpecificConfig (the codec's own two or more bytes; made up from the rate and channels if the
    /// source didn't carry it)
    pub asc: Vec<u8>,
    /// the language, three letters ("eng"), or "und"
    pub lang: [u8; 3],
    sizes: Vec<u32>,
    offsets: Vec<u64>,
}

impl Track {
    pub fn aac(rate: u32, channels: u16, asc: Option<&[u8]>, lang: Option<&str>) -> Track {
        let asc = match asc {
            Some(a) if a.len() >= 2 => a.to_vec(),
            _ => made_asc(rate, channels),
        };
        let mut l = *b"und";
        if let Some(s) = lang.filter(|s| s.len() == 3 && s.bytes().all(|c| c.is_ascii_lowercase())) {
            l.copy_from_slice(s.as_bytes());
        }
        Track { rate, channels, asc, lang: l, sizes: Vec::new(), offsets: Vec::new() }
    }

    /// Samples per channel in the track (AAC: 1024 a frame).
    fn frames(&self) -> u64 {
        self.sizes.len() as u64 * 1024
    }
}

/// An AudioSpecificConfig for AAC-LC at this rate and channel count.
fn made_asc(rate: u32, channels: u16) -> Vec<u8> {
    const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
    let fi = RATES.iter().position(|&r| r == rate).unwrap_or(4) as u8;
    let ch = channels.clamp(1, 7) as u8;
    vec![(2 << 3) | (fi >> 1), ((fi & 1) << 7) | (ch << 3)]
}

pub struct Writer {
    out: BufWriter<File>,
    pos: u64,
    mdat_at: u64,
    pub tracks: Vec<Track>,
}

impl Writer {
    pub fn create(path: &Path, tracks: Vec<Track>) -> std::io::Result<Writer> {
        let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
        let ftyp = bx(b"ftyp", &[b"M4A ".as_slice(), &0u32.to_be_bytes(), b"M4A mp42isom"].concat());
        out.write_all(&ftyp)?;
        let mdat_at = ftyp.len() as u64;
        // mdat with a 64-bit size, filled in at the end
        out.write_all(&1u32.to_be_bytes())?;
        out.write_all(b"mdat")?;
        out.write_all(&0u64.to_be_bytes())?;
        Ok(Writer { out, pos: mdat_at + 16, mdat_at, tracks })
    }

    /// One frame of track `k`.
    pub fn push(&mut self, k: usize, frame: &[u8]) -> std::io::Result<()> {
        self.out.write_all(frame)?;
        let t = &mut self.tracks[k];
        t.offsets.push(self.pos);
        t.sizes.push(frame.len() as u32);
        self.pos += frame.len() as u64;
        Ok(())
    }

    /// The tables written after the frames; the file is done. Tracks that got no frames are left out.
    pub fn finish(mut self) -> std::io::Result<()> {
        let end = self.pos;
        self.tracks.retain(|t| !t.sizes.is_empty());
        let moov = moov(&self.tracks);
        self.out.write_all(&moov)?;
        self.out.flush()?;
        let mut f = self.out.into_inner().map_err(|e| e.into_error())?;
        f.seek(SeekFrom::Start(self.mdat_at + 8))?;
        f.write_all(&(end - self.mdat_at).to_be_bytes())?;
        f.sync_all()
    }
}

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(8 + body.len());
    v.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

fn full(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(4 + body.len());
    b.push(version);
    b.extend_from_slice(&flags.to_be_bytes()[1..]);
    b.extend_from_slice(body);
    bx(kind, &b)
}

/// An MPEG-4 descriptor (esds' insides): tag, length in four 7-bit bytes, body.
fn desc(tag: u8, body: &[u8]) -> Vec<u8> {
    let n = body.len() as u32;
    let mut v = vec![tag, 0x80 | ((n >> 21) & 0x7f) as u8, 0x80 | ((n >> 14) & 0x7f) as u8, 0x80 | ((n >> 7) & 0x7f) as u8, (n & 0x7f) as u8];
    v.extend_from_slice(body);
    v
}

const MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

fn be(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn moov(tracks: &[Track]) -> Vec<u8> {
    let ms = |t: &Track| t.frames() * 1000 / t.rate.max(1) as u64;
    let longest = tracks.iter().map(ms).max().unwrap_or(0);
    let matrix: Vec<u8> = MATRIX.iter().flat_map(|m| m.to_be_bytes()).collect();
    let mvhd = full(
        b"mvhd",
        0,
        0,
        &be(&[
            &[0u8; 8],
            &1000u32.to_be_bytes(),
            &(longest.min(u32::MAX as u64) as u32).to_be_bytes(),
            &0x0001_0000u32.to_be_bytes(),
            &0x0100u16.to_be_bytes(),
            &[0u8; 10],
            &matrix,
            &[0u8; 24],
            &(tracks.len() as u32 + 1).to_be_bytes(),
        ]),
    );
    let mut body = mvhd;
    for (i, t) in tracks.iter().enumerate() {
        body.extend(trak(t, i as u32 + 1, ms(t), &matrix, i == 0));
    }
    bx(b"moov", &body)
}

fn trak(t: &Track, id: u32, ms: u64, matrix: &[u8], first: bool) -> Vec<u8> {
    // the first track on, the rest its alternatives (one group): players play one at a time
    let tkhd = full(
        b"tkhd",
        0,
        if first { 7 } else { 6 },
        &be(&[
            &[0u8; 8],
            &id.to_be_bytes(),
            &[0u8; 4],
            &(ms.min(u32::MAX as u64) as u32).to_be_bytes(),
            &[0u8; 8],
            &0u16.to_be_bytes(),
            &1u16.to_be_bytes(),
            &0x0100u16.to_be_bytes(),
            &[0u8; 2],
            matrix,
            &[0u8; 8],
        ]),
    );
    let frames = t.frames();
    let lang = t.lang.iter().fold(0u16, |a, &c| (a << 5) | (c.saturating_sub(0x60) as u16 & 0x1f));
    let mdhd = if frames > u32::MAX as u64 {
        full(b"mdhd", 1, 0, &be(&[&[0u8; 16], &t.rate.to_be_bytes(), &frames.to_be_bytes(), &lang.to_be_bytes(), &[0u8; 2]]))
    } else {
        full(b"mdhd", 0, 0, &be(&[&[0u8; 8], &t.rate.to_be_bytes(), &(frames as u32).to_be_bytes(), &lang.to_be_bytes(), &[0u8; 2]]))
    };
    let hdlr = full(b"hdlr", 0, 0, &be(&[&[0u8; 4], b"soun", &[0u8; 12], b"SoundHandler\0"]));
    let smhd = full(b"smhd", 0, 0, &[0u8; 4]);
    let dinf = bx(b"dinf", &full(b"dref", 0, 0, &be(&[&1u32.to_be_bytes(), &full(b"url ", 0, 1, &[])])));
    let secs = (frames as f64 / t.rate.max(1) as f64).max(0.001);
    let bytes: u64 = t.sizes.iter().map(|&s| s as u64).sum();
    let rate = ((bytes as f64 * 8.0 / secs) as u32).max(1);
    let esds = full(
        b"esds",
        0,
        0,
        &desc(
            0x03,
            &be(&[
                &0u16.to_be_bytes(),
                &[0],
                &desc(0x04, &be(&[&[0x40, 0x15, 0, 0, 0], &rate.to_be_bytes(), &rate.to_be_bytes(), &desc(0x05, &t.asc)])),
                &desc(0x06, &[0x02]),
            ]),
        ),
    );
    let mp4a = bx(
        b"mp4a",
        &be(&[
            &[0u8; 6],
            &1u16.to_be_bytes(),
            &[0u8; 8],
            &t.channels.to_be_bytes(),
            &16u16.to_be_bytes(),
            &[0u8; 4],
            &(t.rate.min(65535) << 16).to_be_bytes(),
            &esds,
        ]),
    );
    let stsd = full(b"stsd", 0, 0, &be(&[&1u32.to_be_bytes(), &mp4a]));
    let n = t.sizes.len() as u32;
    let stts = full(b"stts", 0, 0, &be(&[&1u32.to_be_bytes(), &n.to_be_bytes(), &1024u32.to_be_bytes()]));
    let stsc = full(b"stsc", 0, 0, &be(&[&1u32.to_be_bytes(), &1u32.to_be_bytes(), &1u32.to_be_bytes(), &1u32.to_be_bytes()]));
    let mut sz = Vec::with_capacity(8 + 4 * t.sizes.len());
    sz.extend_from_slice(&0u32.to_be_bytes());
    sz.extend_from_slice(&n.to_be_bytes());
    for s in &t.sizes {
        sz.extend_from_slice(&s.to_be_bytes());
    }
    let stsz = full(b"stsz", 0, 0, &sz);
    let big = t.offsets.last().is_some_and(|&o| o > u32::MAX as u64);
    let mut co = Vec::with_capacity(4 + 8 * t.offsets.len());
    co.extend_from_slice(&n.to_be_bytes());
    for &o in &t.offsets {
        if big {
            co.extend_from_slice(&o.to_be_bytes());
        } else {
            co.extend_from_slice(&(o as u32).to_be_bytes());
        }
    }
    let stco = if big { full(b"co64", 0, 0, &co) } else { full(b"stco", 0, 0, &co) };
    let stbl = bx(b"stbl", &be(&[&stsd, &stts, &stsc, &stsz, &stco]));
    let minf = bx(b"minf", &be(&[&smhd, &dinf, &stbl]));
    let mdia = bx(b"mdia", &be(&[&mdhd, &hdlr, &minf]));
    bx(b"trak", &be(&[&tkhd, &mdia]))
}
