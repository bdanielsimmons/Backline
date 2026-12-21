//! Sound copies: the sound of a video kept on its own, small, so a long recording isn't read whole into memory to be
//! played (Backline plays from memory: a 5 GB OBS recording would take 5 GB). Every sound track is kept as it is
//! (`m4a`: AAC frames copied, nothing decoded or lost), so Sound Track still offers each. Sound that isn't AAC (PCM
//! from a camera) is decoded and kept as FLAC instead: lossless, one track.
//!
//! - A big video on this computer (`wanted`): its copy is made the first time it plays (`file_bytes`) and kept in
//!   Backline's data folder, sound/, known by the file's path, size and time (changed file, new copy).
//! - A video in Dropbox (`dropbox`): `plan_mp4` finds where an MP4 / MOV keeps its sound, only those parts are
//!   downloaded (`fetch_parts`), and `copy` reads them through `Sparse` (the rest of the file reads as zeros, never
//!   asked for) - an hour of 4K comes down as about 90 MB of sound.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_AAC, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SErr;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Videos whose sound is copied out when they're big.
pub const VIDEO_EXT: [&str; 4] = ["mp4", "m4v", "mov", "mkv"];
/// Bigger than this, a video plays from its sound copy.
const BIG: u64 = 64 << 20;

fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// A video big enough to play from a sound copy.
pub fn wanted(p: &Path) -> bool {
    VIDEO_EXT.contains(&ext_of(p).as_str()) && std::fs::metadata(p).is_ok_and(|m| m.len() > BIG)
}

fn dir() -> PathBuf {
    crate::api::config_dir().join("sound")
}

/// Where this file's copy goes, without its ending (.m4a or .flac): the file's path, size and time, hashed.
fn base_for(p: &Path) -> Option<PathBuf> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in p.to_string_lossy().to_lowercase().bytes().chain(m.len().to_le_bytes()).chain(t.to_le_bytes()) {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    Some(dir().join(format!("{:016x}", h)))
}

/// The copy already made for this file, if there is one.
pub fn ready(p: &Path) -> Option<PathBuf> {
    let b = base_for(p)?;
    ["m4a", "flac"].iter().map(|e| b.with_extension(e)).find(|c| c.is_file())
}

/// The bytes a song file plays from: a big video's sound copy (made now, the first time), else the file itself.
pub fn file_bytes(p: &Path) -> Result<Vec<u8>, String> {
    if !wanted(p) {
        return std::fs::read(p).map_err(|e| format!("can't open {}: {}", p.display(), e));
    }
    let c = match ready(p) {
        Some(c) => c,
        None => {
            let t0 = std::time::Instant::now();
            let base = base_for(p).ok_or("the file is gone")?;
            let _ = std::fs::create_dir_all(dir());
            let f = std::fs::File::open(p).map_err(|e| format!("can't open {}: {}", p.display(), e))?;
            let c = copy(Box::new(f), Some(&ext_of(p)), &base, &|_| {})?;
            crate::api::log(&format!("sound copy of {}: {} in {:.1} s", p.display(), c.display(), t0.elapsed().as_secs_f32()));
            c
        }
    };
    std::fs::read(&c).map_err(|e| format!("can't open the sound of {}: {}", p.display(), e))
}

/// Like `file_bytes`, but only what's at hand now (for the screen's own thread: a big video not played yet gives
/// nothing rather than a wait).
pub fn file_bytes_now(p: &Path) -> Option<Vec<u8>> {
    if wanted(p) {
        ready(p).and_then(|c| std::fs::read(c).ok())
    } else {
        std::fs::read(p).ok()
    }
}

/// The sound of `src` written to `base`.m4a (every AAC track, copied) or `base`.flac (the first track decoded, when
/// none is AAC); returns the file. `ext` helps tell what `src` is. `progress` gets 0..1 as it goes.
pub fn copy(src: Box<dyn MediaSource>, ext: Option<&str>, base: &Path, progress: &dyn Fn(f32)) -> Result<PathBuf, String> {
    let mss = MediaSourceStream::new(src, Default::default());
    let mut hint = Hint::new();
    if let Some(e) = ext {
        hint.with_extension(e);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("not a video Backline can read ({})", e))?;
    let mut format = probed.format;
    let sound: Vec<_> = format.tracks().iter().filter(|t| t.codec_params.codec != CODEC_TYPE_NULL).cloned().collect();
    if sound.is_empty() {
        return Err("it has no sound".into());
    }
    let aac: Vec<_> = sound.iter().filter(|t| t.codec_params.codec == CODEC_TYPE_AAC && t.codec_params.sample_rate.is_some()).collect();
    // how far along: the first track's time against its length
    let lead = sound[0].id;
    let total = sound[0].codec_params.n_frames.unwrap_or(0).max(1) as f32;
    if !aac.is_empty() {
        let ids: Vec<u32> = aac.iter().map(|t| t.id).collect();
        let tracks = aac
            .iter()
            .map(|t| {
                let p = &t.codec_params;
                crate::m4a::Track::aac(
                    p.sample_rate.unwrap_or(48000),
                    p.channels.map(|c| c.count() as u16).unwrap_or(2),
                    p.extra_data.as_deref(),
                    t.language.as_deref(),
                )
            })
            .collect();
        let part = base.with_extension("m4a.part");
        let mut w = crate::m4a::Writer::create(&part, tracks).map_err(|e| format!("can't write the sound ({})", e))?;
        let mut n = 0u64;
        loop {
            let pk = match format.next_packet() {
                Ok(p) => p,
                Err(SErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(SErr::ResetRequired) => break,
                // (OBS's MKV leaves its length open: symphonia trips on what's after the last frame - the end)
                Err(SErr::DecodeError(_)) if n > 0 => break,
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("the video is damaged ({})", e));
                }
            };
            if let Some(k) = ids.iter().position(|&i| i == pk.track_id()) {
                w.push(k, &pk.data).map_err(|e| format!("can't write the sound ({})", e))?;
                n += 1;
                if pk.track_id() == lead && n.is_multiple_of(256) {
                    progress((pk.ts() as f32 / total).min(1.0));
                }
            }
        }
        w.finish().map_err(|e| format!("can't write the sound ({})", e))?;
        let out = base.with_extension("m4a");
        std::fs::rename(&part, &out).map_err(|e| format!("can't keep the sound ({})", e))?;
        return Ok(out);
    }
    // not AAC: the first track Backline can decode, as FLAC
    let t = sound.iter().find(|t| crate::decode::can_decode(t)).ok_or("its sound is a kind Backline can't play")?;
    let (id, rate) = (t.id, t.codec_params.sample_rate.unwrap_or(48000));
    let mut dec = symphonia::default::get_codecs().make(&t.codec_params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
    let mut data: Vec<i16> = Vec::new();
    let mut ch_out = 2u16;
    loop {
        let pk = match format.next_packet() {
            Ok(p) => p,
            Err(SErr::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SErr::ResetRequired) => break,
            Err(SErr::DecodeError(_)) if !data.is_empty() => break,
            Err(e) => return Err(format!("the video is damaged ({})", e)),
        };
        if pk.track_id() != id {
            continue;
        }
        let Ok(buf) = dec.decode(&pk) else { continue };
        let spec = *buf.spec();
        let ch = spec.channels.count();
        let mut sb = SampleBuffer::<i16>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        let s = crate::decode::fold(sb.samples().to_vec(), ch);
        ch_out = ch.min(2) as u16;
        data.extend_from_slice(&s);
        if data.len() % (1 << 20) < s.len() {
            progress((pk.ts() as f32 / total).min(1.0));
        }
    }
    if data.is_empty() {
        return Err("its sound wouldn't decode".into());
    }
    let out = base.with_extension("flac");
    std::fs::write(&out, crate::encode::flac(&data, ch_out, rate)).map_err(|e| format!("can't keep the sound ({})", e))?;
    Ok(out)
}

// ------------------------------------------------------------------ an MP4's sound, from far away

/// Where an MP4 / MOV keeps its sound: the file's start (ftyp and what's around it), the moov (the tables) and the
/// sound's byte ranges, merged where they nearly touch.
#[derive(Default)]
pub struct Plan {
    pub parts: Vec<(u64, Vec<u8>)>,
    pub ranges: Vec<(u64, u64)>,
    /// what's left to download: the sound's ranges
    pub sound_bytes: u64,
    /// the sound's kind, as its sample description names it ("mp4a" AAC, "lpcm" / "sowt" / "twos"... uncompressed)
    pub codec: String,
    /// the sound alone (what `sound_bytes` would be with no picture brought along), and in how many pieces
    pub pure: u64,
    pub pieces: usize,
    /// how long it plays, in seconds (its movie header's; 0 not known)
    pub length: f64,
}

impl Plan {
    /// Sound kept as it was recorded (a camera's or a screen recorder's, like a WAV): big, and nothing to do about
    /// that but bring it; kept as FLAC once it's here (about half).
    pub fn uncompressed(&self) -> bool {
        matches!(self.codec.as_str(), "lpcm" | "sowt" | "twos" | "in24" | "in32" | "fl32" | "fl64" | "raw " | "ipcm" | "fpcm")
    }

    /// The whole file (`size` bytes, in 8 MB pieces) comes down cheaper than its sound alone: a short clip whose
    /// sound is most of it, or in so many pieces that asking for each takes longer than the lot.
    /// About how long it takes, in seconds.
    pub fn secs(&self) -> f64 {
        secs(self.ranges.len(), self.total())
    }

    /// So does one whose "sound" is most of the file anyway (the picture between its pieces brought along), or more
    /// than 768 MB: the whole file goes to disk as it comes, the sound's pieces are held in memory.
    pub fn whole_better(&self, size: u64) -> bool {
        self.total() as f64 > size as f64 * 0.6
            || self.total() > 768 << 20
            || cost(size.div_ceil(8 << 20) as usize, size) < cost(self.ranges.len(), self.total())
    }

    /// Everything that comes down for this file: the tables already in hand and the sound still to fetch.
    pub fn total(&self) -> u64 {
        self.parts.iter().map(|p| p.1.len() as u64).sum::<u64>() + self.sound_bytes
    }
}

fn be32(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}

fn be64(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i + 8).map(|x| u64::from_be_bytes(x.try_into().unwrap()))
}

/// A box's children: (type, body).
fn kids(b: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 8 <= b.len() {
        let mut size = be32(b, i).unwrap_or(0) as u64;
        let kind: [u8; 4] = b[i + 4..i + 8].try_into().unwrap();
        let mut head = 8;
        if size == 1 {
            size = be64(b, i + 8).unwrap_or(0);
            head = 16;
        } else if size == 0 {
            size = (b.len() - i) as u64;
        }
        if size < head as u64 || i as u64 + size > b.len() as u64 {
            break;
        }
        out.push((kind, &b[i + head..i + size as usize]));
        i += size as usize;
    }
    out
}

fn kid<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    kids(b).into_iter().find(|(k, _)| k == kind).map(|(_, v)| v)
}

/// The byte ranges of one sound track's chunks, from its sample tables.
fn chunks(stbl: &[u8]) -> Option<Vec<(u64, u64)>> {
    let stsz = kid(stbl, b"stsz")?;
    let fixed = be32(stsz, 4)?;
    let count = be32(stsz, 8)? as usize;
    let size = |i: usize| -> u64 { if fixed != 0 { fixed as u64 } else { be32(stsz, 12 + 4 * i).unwrap_or(0) as u64 } };
    let stsc = kid(stbl, b"stsc")?;
    let runs: Vec<(u32, u32)> = (0..be32(stsc, 4)? as usize).filter_map(|i| Some((be32(stsc, 8 + 12 * i)?, be32(stsc, 12 + 12 * i)?))).collect();
    let offsets: Vec<u64> = if let Some(co) = kid(stbl, b"stco") {
        (0..be32(co, 4)? as usize).filter_map(|i| be32(co, 8 + 4 * i).map(|v| v as u64)).collect()
    } else {
        let co = kid(stbl, b"co64")?;
        (0..be32(co, 4)? as usize).filter_map(|i| be64(co, 8 + 8 * i)).collect()
    };
    let mut out = Vec::with_capacity(offsets.len());
    let mut sample = 0usize;
    for (c, &off) in offsets.iter().enumerate() {
        let per = runs.iter().rev().find(|r| r.0 as usize <= c + 1).map(|r| r.1).unwrap_or(1) as usize;
        let len: u64 = (sample..(sample + per).min(count)).map(size).sum();
        sample += per;
        if len > 0 {
            out.push((off, off + len));
        }
    }
    Some(out)
}

/// Where an MP4 / MOV of `size` bytes keeps its sound, read through `read` (a byte range, end not included). None:
/// not a file this can plan (not MP4, fragmented, no sound): download it whole.
pub fn plan_mp4(read: &dyn Fn(u64, u64) -> Result<Vec<u8>, String>, size: u64) -> Result<Option<Plan>, String> {
    let head = read(0, size.min(64 << 10))?;
    let mut parts = vec![(0u64, head.clone())];
    let mut pos = 0u64;
    let mut moov: Option<Vec<u8>> = None;
    while pos + 8 <= size {
        let hdr = if pos + 16 <= head.len() as u64 { head[pos as usize..pos as usize + 16].to_vec() } else { read(pos, (pos + 16).min(size))? };
        let mut bsize = be32(&hdr, 0).unwrap_or(0) as u64;
        let kind = &hdr[4..8];
        if bsize == 1 {
            bsize = be64(&hdr, 8).unwrap_or(0);
        } else if bsize == 0 {
            bsize = size - pos;
        }
        if bsize < 8 || !kind.iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
            return Ok(None);
        }
        match kind {
            b"moov" => {
                let b = if pos + bsize <= head.len() as u64 { head[pos as usize..(pos + bsize) as usize].to_vec() } else { read(pos, pos + bsize)? };
                parts.push((pos, b.clone()));
                moov = Some(b);
                break;
            }
            b"moof" => return Ok(None),
            _ => {}
        }
        pos += bsize;
    }
    let Some(moov) = moov else { return Ok(None) };
    let body = &moov[if be32(&moov, 0) == Some(1) { 16 } else { 8 }..];
    if kid(body, b"mvex").is_some() {
        return Ok(None);
    }
    // (how long it plays: the movie header's duration over its timescale)
    let length = kid(body, b"mvhd")
        .and_then(|m| {
            let (ts, dur) = if m.first() == Some(&1) { (be32(m, 20)?, be64(m, 24)?) } else { (be32(m, 12)?, be32(m, 16)? as u64) };
            (ts > 0).then(|| dur as f64 / ts as f64)
        })
        .unwrap_or(0.0);
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let mut codec = String::new();
    for (k, trak) in kids(body) {
        if &k != b"trak" {
            continue;
        }
        let Some(mdia) = kid(trak, b"mdia") else { continue };
        if kid(mdia, b"hdlr").and_then(|h| h.get(8..12)) != Some(b"soun".as_slice()) {
            continue;
        }
        let Some(stbl) = kid(mdia, b"minf").and_then(|m| kid(m, b"stbl")) else { continue };
        if codec.is_empty() {
            codec = kid(stbl, b"stsd").and_then(|d| d.get(12..16)).map(|t| String::from_utf8_lossy(t).to_string()).unwrap_or_default();
        }
        ranges.extend(chunks(stbl).unwrap_or_default());
    }
    if ranges.is_empty() {
        return Ok(None);
    }
    // the sound sits in hundreds or thousands of small pieces between the picture's: pieces a little apart come
    // down as one ask when that's cheaper (`cost`), never so far apart that the picture comes along
    ranges.sort();
    let (pure, pieces) = (span(&merge(&ranges, 0)), ranges.len());
    let merged = [32u64 << 10, 128 << 10, 512 << 10, 1 << 20, 2 << 20, 4 << 20]
        .iter()
        .map(|&g| merge(&ranges, g))
        .min_by(|a, b| cost(a.len(), span(a)).total_cmp(&cost(b.len(), span(b))))
        .unwrap_or_default();
    let sound_bytes = span(&merged);
    Ok(Some(Plan { parts, ranges: merged, sound_bytes, codec, pure, pieces, length }))
}

/// What a cancelled download says (`fetch_parts`, Dropbox's `import`): taken as no error at all.
pub const STOPPED: &str = "stopped";

/// Asks at once (`fetch_parts`).
pub const AT_ONCE: usize = 12;

/// What bringing `bytes` down in `asks` asks costs, reckoned in seconds: each round of asks 0.4 s (the time Dropbox
/// took to answer one, measured; 12 at once, all Dropbox allows Backline in all), each 10 MB a second, and the bytes counted twice (data is dear: a 3.9 GB video's
/// sound is a few hundred MB of it, and that's what should come).
fn cost(asks: usize, bytes: u64) -> f64 {
    ask_time(asks) + 2.0 * bytes as f64 / 10e6
}

/// Asks a second, at most, everything together: Dropbox shuts an account out for minutes when it's asked harder.
pub const PER_SEC: f64 = 10.0;

/// How long `asks` asks take: rounds of AT_ONCE, but never faster than PER_SEC.
fn ask_time(asks: usize) -> f64 {
    (asks.div_ceil(AT_ONCE) as f64 * 0.4).max(asks as f64 / PER_SEC)
}

/// About how long bringing it down takes, in seconds (the same reckoning, the bytes counted once).
pub fn secs(asks: usize, bytes: u64) -> f64 {
    ask_time(asks) + bytes as f64 / 10e6
}

fn span(r: &[(u64, u64)]) -> u64 {
    r.iter().map(|r| r.1 - r.0).sum()
}

/// Sorted ranges up to `gap` apart joined, up to 8 MB each.
fn merge(ranges: &[(u64, u64)], gap: u64) -> Vec<(u64, u64)> {
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for &(a, b) in ranges {
        match merged.last_mut() {
            Some(m) if a <= m.1 + gap && b - m.0 <= 8 << 20 => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// The plan's ranges downloaded, several at once; `done` counts the bytes as they come.
pub fn fetch_parts(
    plan: Plan,
    read: Arc<dyn Fn(u64, u64) -> Result<Vec<u8>, String> + Send + Sync>,
    done: &AtomicU64,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<BTreeMap<u64, Vec<u8>>, String> {
    let mut have: BTreeMap<u64, Vec<u8>> = plan.parts.into_iter().collect();
    let todo = Mutex::new(plan.ranges.into_iter().rev().collect::<Vec<_>>());
    let got = Mutex::new(Vec::new());
    let failed: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE {
            s.spawn(|| loop {
                if failed.lock().unwrap().is_some() {
                    return;
                }
                // (cancelled: the rest left)
                if stop.load(Ordering::Relaxed) {
                    *failed.lock().unwrap() = Some(STOPPED.into());
                    return;
                }
                let Some((a, b)) = todo.lock().unwrap().pop() else { return };
                // (a dropped connection: once more)
                match read(a, b).or_else(|_| read(a, b)) {
                    Ok(v) => {
                        done.fetch_add(v.len() as u64, Ordering::Relaxed);
                        got.lock().unwrap().push((a, v));
                    }
                    Err(e) => {
                        *failed.lock().unwrap() = Some(e);
                        return;
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    have.extend(got.into_inner().unwrap());
    Ok(have)
}

/// A file of which only some parts are here (the rest reads as zeros): what `copy` reads a far MP4's sound from.
pub struct Sparse {
    parts: BTreeMap<u64, Vec<u8>>,
    len: u64,
    pos: u64,
}

impl Sparse {
    pub fn new(parts: BTreeMap<u64, Vec<u8>>, len: u64) -> Sparse {
        Sparse { parts, len, pos: 0 }
    }
}

impl Read for Sparse {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let want = (buf.len() as u64).min(self.len - self.pos) as usize;
        // in a part: copy from it; between parts: zeros up to the next one
        if let Some((&at, v)) = self.parts.range(..=self.pos).next_back() {
            let off = (self.pos - at) as usize;
            if off < v.len() {
                let n = want.min(v.len() - off);
                buf[..n].copy_from_slice(&v[off..off + n]);
                self.pos += n as u64;
                return Ok(n);
            }
        }
        let next = self.parts.range(self.pos + 1..).next().map(|(&a, _)| a).unwrap_or(self.len);
        let n = want.min((next - self.pos) as usize);
        buf[..n].fill(0);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Sparse {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => self.len as i64 + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if p < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "before the start"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

impl MediaSource for Sparse {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long video's sound, in thousands of small pieces between the picture's, comes alone; a short clip whose
    /// sound is most of it comes whole.
    #[test]
    fn long_videos_bring_only_their_sound() {
        let best = |ranges: &[(u64, u64)]| {
            [32u64 << 10, 128 << 10, 512 << 10, 1 << 20, 2 << 20, 4 << 20]
                .iter()
                .map(|&g| merge(ranges, g))
                .min_by(|a, b| cost(a.len(), span(a)).total_cmp(&cost(b.len(), span(b))))
                .unwrap()
        };
        // 2 hours, 3.9 GB, the sound in 1,000 runs of 150 KB: the sound alone
        let ranges: Vec<(u64, u64)> = (0..1_000u64).map(|k| (k * 3_900_000, k * 3_900_000 + 150_000)).collect();
        let b = best(&ranges);
        let plan = Plan { sound_bytes: span(&b), ranges: b, ..Default::default() };
        assert!(plan.total() < 300 << 20, "{} MB", plan.total() >> 20);
        assert!(!plan.whole_better(3_900_000_000));
        // 3 hours, 3.9 GB, 16 KB of sound every 360 KB: 10,800 asks at Dropbox's pace take longer than the lot
        let ranges: Vec<(u64, u64)> = (0..10_800u64).map(|k| (k * 360_000, k * 360_000 + 16_000)).collect();
        let b = best(&ranges);
        let plan = Plan { sound_bytes: span(&b), ranges: b, ..Default::default() };
        assert!(plan.whole_better(3_900_000_000));
        // a 30 MB clip with 2 MB of sound in 600 pieces: either way is fine, but never more than the file
        let ranges: Vec<(u64, u64)> = (0..600u64).map(|k| (k * 50_000, k * 50_000 + 3_500)).collect();
        let plan = Plan { sound_bytes: span(&merge(&ranges, 32 << 10)), ranges: merge(&ranges, 32 << 10), ..Default::default() };
        assert!(plan.total() <= 30_000_000);
        // a clip in so many pieces that asking for each takes longer than the lot: whole
        let plan = Plan { sound_bytes: 4_000_000, ranges: vec![(0, 1); 4000], ..Default::default() };
        assert!(plan.whole_better(10_000_000));
    }

    /// An MP4's sound brought "from far away" (run by hand: BACKLINE_FAR=<an MP4 video>): only the planned parts read
    /// from the file, as Dropbox would send them, then copied out through Sparse; checked against a copy of the whole.
    #[test]
    #[ignore]
    fn copies_an_mp4s_sound_from_parts() {
        let Ok(p) = std::env::var("BACKLINE_FAR") else { return };
        let all = std::fs::read(&p).unwrap();
        let size = all.len() as u64;
        let asks = AtomicU64::new(0);
        let read = |a: u64, b: u64| -> Result<Vec<u8>, String> {
            asks.fetch_add(1, Ordering::Relaxed);
            Ok(all[a as usize..b.min(size) as usize].to_vec())
        };
        let plan = plan_mp4(&read, size).unwrap().expect("no plan");
        println!("{} MB file: {} ranges, {:.2} MB to fetch, sound {:?}", size >> 20, plan.ranges.len(), plan.total() as f64 / 1048576.0, plan.codec);
        let all2 = Arc::new(all.clone());
        let read2: Arc<dyn Fn(u64, u64) -> Result<Vec<u8>, String> + Send + Sync> =
            Arc::new(move |a, b| Ok(all2[a as usize..b.min(all2.len() as u64) as usize].to_vec()));
        let done = AtomicU64::new(0);
        let parts = fetch_parts(plan, read2, &done, &Default::default()).unwrap();
        let base = std::env::temp_dir().join("backline_far_test");
        let far = copy(Box::new(Sparse::new(parts, size)), Some("mp4"), &base, &|_| {}).unwrap();
        let near = copy(Box::new(std::io::Cursor::new(all)), Some("mp4"), &std::env::temp_dir().join("backline_near_test"), &|_| {}).unwrap();
        let (f, n) = (std::fs::read(&far).unwrap(), std::fs::read(&near).unwrap());
        println!("from parts {} bytes, from the whole {} bytes, same: {}", f.len(), n.len(), f == n);
        assert_eq!(f, n);
        let got: Vec<i16> = crate::decode::SymSource::new(f).unwrap().take(44100 * 2 * 3).collect();
        assert!(got.iter().any(|&v| v != 0));
        let _ = (std::fs::remove_file(far), std::fs::remove_file(near));
    }

    /// A recording's sound copied out (run by hand: BACKLINE_COPY=<a video>): how long it took, its size against the
    /// video's, and that each track of the copy plays.
    #[test]
    #[ignore]
    fn copies_a_videos_sound() {
        let Ok(p) = std::env::var("BACKLINE_COPY") else { return };
        let p = PathBuf::from(p);
        let base = std::env::temp_dir().join("backline_soundcopy_test");
        let t0 = std::time::Instant::now();
        let out = copy(Box::new(std::fs::File::open(&p).unwrap()), Some(&ext_of(&p)), &base, &|_| {}).unwrap();
        let (a, b) = (std::fs::metadata(&p).unwrap().len(), std::fs::metadata(&out).unwrap().len());
        println!("{} -> {} in {:.1} s: {} MB -> {:.1} MB", p.display(), out.display(), t0.elapsed().as_secs_f32(), a >> 20, b as f64 / 1048576.0);
        let bytes = Arc::new(std::fs::read(&out).unwrap());
        let (fp, names, _) = crate::decode::sound_tracks(bytes.clone()).unwrap();
        println!("tracks in the copy: {:?}", names);
        for k in 0..names.len() {
            crate::decode::set_pick(fp, k);
            let s = crate::decode::SymSource::shared(bytes.clone()).unwrap();
            let got: Vec<i16> = s.take(48000 * 2 * 5).collect();
            let rms = (got.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / got.len().max(1) as f64).sqrt();
            println!("  track {}: {} samples, loudness {:.0}", k + 1, got.len(), rms);
            assert!(got.len() > 48000);
        }
        crate::decode::set_pick(fp, 0);
        let _ = std::fs::remove_file(out);
    }
}
