//! EXPORT's file types (TYPE in its panel): WAV; FLAC, written here (lossless, about half a WAV's size); MP3 and
//! M4A (AAC), made by the computer's own encoders: Windows' Media Foundation, and on a Mac `afconvert` for M4A
//! (macOS has no MP3 encoder, so a Mac offers WAV, FLAC and M4A). Nothing third-party, no licence to carry. 16-bit
//! samples in, interleaved.

use std::borrow::Cow;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Wav,
    Flac,
    Mp3,
    M4a,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Wav, Kind::Flac, Kind::Mp3, Kind::M4a];

    pub fn ext(self) -> &'static str {
        match self {
            Kind::Wav => "wav",
            Kind::Flac => "flac",
            Kind::Mp3 => "mp3",
            Kind::M4a => "m4a",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Wav => "WAV",
            Kind::Flac => "FLAC",
            Kind::Mp3 => "MP3",
            Kind::M4a => "M4A",
        }
    }

    /// Whether this computer can make it.
    pub fn here(self) -> bool {
        match self {
            Kind::Mp3 => cfg!(windows),
            Kind::M4a => cfg!(any(windows, target_os = "macos")),
            _ => true,
        }
    }

    /// The kind saved in settings as its place in ALL (one this computer can't make: WAV).
    pub fn of(i: usize) -> Kind {
        Kind::ALL.get(i).copied().filter(|k| k.here()).unwrap_or(Kind::Wav)
    }

    pub fn index(self) -> usize {
        Kind::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }
}

/// The kinds this computer can make, in order.
pub fn offered() -> Vec<Kind> {
    Kind::ALL.into_iter().filter(|k| k.here()).collect()
}

/// `data` (`ch` channels at `rate`) saved at `path` as `kind`. A file that couldn't be finished is removed.
pub fn write(path: &Path, kind: Kind, ch: u16, rate: u32, data: &[i16]) -> Result<(), String> {
    if data.is_empty() {
        return Err("nothing to export".to_string());
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let r = match kind {
        Kind::Wav => std::fs::write(path, crate::band::wav_of(data, rate, ch)).map_err(|e| e.to_string()),
        Kind::Flac => std::fs::write(path, flac(data, ch, rate)).map_err(|e| e.to_string()),
        Kind::Mp3 | Kind::M4a => {
            // (both encoders take one or two channels at 44.1 or 48 kHz)
            let (data, ch) = stereo(data, ch);
            let (data, rate) = lossy_rate(&data, ch, rate);
            lossy(path, kind, ch, rate, &data)
        }
    };
    if r.is_err() {
        let _ = std::fs::remove_file(path);
    }
    r
}

/// At most two channels (the decoder already folds a video's 5.1; anything else keeps its first two).
fn stereo(data: &[i16], ch: u16) -> (Cow<'_, [i16]>, u16) {
    if ch <= 2 {
        return (Cow::Borrowed(data), ch.max(1));
    }
    let ch = ch as usize;
    (Cow::Owned(data.chunks_exact(ch).flat_map(|f| [f[0], f[1]]).collect()), 2)
}

/// The rate the lossy encoders take: 44.1 or 48 kHz as it is, else whichever of the two it divides into better.
fn lossy_rate(data: &[i16], ch: u16, rate: u32) -> (Cow<'_, [i16]>, u32) {
    if rate == 44100 || rate == 48000 {
        return (Cow::Borrowed(data), rate);
    }
    let to = if rate.is_multiple_of(8000) { 48000 } else { 44100 };
    (Cow::Owned(resample(data, ch as usize, rate, to)), to)
}

/// `data` (`ch` channels) from `from` Hz to `to` Hz: a windowed sinc (Blackman, 16 zero crossings), its cut-off
/// under the lower rate's half so nothing folds back.
pub fn resample(data: &[i16], ch: usize, from: u32, to: u32) -> Vec<i16> {
    let ch = ch.max(1);
    let frames = data.len() / ch;
    if from == to || frames == 0 {
        return data.to_vec();
    }
    let ratio = to as f64 / from as f64;
    let cut = ratio.min(1.0) * 0.94;
    let half = (16.0 / cut).ceil() as isize;
    let w = (2 * half + 1) as usize;
    const PHASES: usize = 256;
    // the filter at PHASES + 1 fractional offsets, each scaled to pass DC unchanged
    let mut table = vec![0f32; (PHASES + 1) * w];
    for p in 0..=PHASES {
        let frac = p as f64 / PHASES as f64;
        let row = &mut table[p * w..(p + 1) * w];
        let mut sum = 0.0f64;
        for (j, k) in (-half..=half).enumerate() {
            let x = k as f64 - frac;
            let t = x / (half as f64 + 1.0);
            let win = if t.abs() >= 1.0 { 0.0 } else { 0.42 + 0.5 * (std::f64::consts::PI * t).cos() + 0.08 * (2.0 * std::f64::consts::PI * t).cos() };
            let y = x * cut * std::f64::consts::PI;
            let sinc = if y.abs() < 1e-9 { 1.0 } else { y.sin() / y };
            let v = sinc * win;
            row[j] = v as f32;
            sum += v;
        }
        row.iter_mut().for_each(|v| *v = (*v as f64 / sum) as f32);
    }
    let n_out = (frames as f64 * ratio).round() as usize;
    let mut out = vec![0i16; n_out * ch];
    let mut acc = vec![0f32; ch];
    for i in 0..n_out {
        let pos = i as f64 / ratio;
        let base = pos.floor() as isize;
        let pf = (pos - base as f64) * PHASES as f64;
        let p0 = (pf as usize).min(PHASES - 1);
        let a = (pf - p0 as f64) as f32;
        let (t0, t1) = (&table[p0 * w..(p0 + 1) * w], &table[(p0 + 1) * w..(p0 + 2) * w]);
        acc.iter_mut().for_each(|v| *v = 0.0);
        for j in 0..w {
            let at = base + j as isize - half;
            if at < 0 || at as usize >= frames {
                continue;
            }
            let h = t0[j] + (t1[j] - t0[j]) * a;
            let f = &data[at as usize * ch..at as usize * ch + ch];
            for c in 0..ch {
                acc[c] += f[c] as f32 * h;
            }
        }
        for c in 0..ch {
            out[i * ch + c] = acc[c].round().clamp(-32768.0, 32767.0) as i16;
        }
    }
    out
}

// ------------------------------------------------------------------ MP3 / M4A
/// MP3 at 320 kbps or M4A (AAC-LC) at 192 kbps through Windows' Media Foundation (its sink writer picks the file's
/// container by the name's ending).
#[cfg(windows)]
fn lossy(path: &Path, kind: Kind, ch: u16, rate: u32, data: &[i16]) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    let mp3 = kind == Kind::Mp3;
    let ch32 = ch as u32;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup((MF_SDK_VERSION << 16) | MF_API_VERSION, MFSTARTUP_LITE).map_err(|e| format!("Windows' encoders didn't start: {}", e.message()))?;
        let r = (|| -> windows::core::Result<()> {
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFByteStream>, None::<&IMFAttributes>)?;
            let out = MFCreateMediaType()?;
            out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            out.SetGUID(&MF_MT_SUBTYPE, if mp3 { &MFAudioFormat_MP3 } else { &MFAudioFormat_AAC })?;
            out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch32)?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, if mp3 { 40000 } else { 24000 })?;
            if !mp3 {
                out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            }
            let s = w.AddStream(&out)?;
            let inp = MFCreateMediaType()?;
            inp.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            inp.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            inp.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            inp.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch32)?;
            inp.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            inp.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2 * ch32)?;
            inp.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 2 * ch32)?;
            inp.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            w.SetInputMediaType(s, &inp, None::<&IMFAttributes>)?;
            w.BeginWriting()?;
            let per = 8192 * ch as usize;
            let mut done = 0u64;
            for chunk in data.chunks(per) {
                let bytes = (chunk.len() * 2) as u32;
                let buf = MFCreateMemoryBuffer(bytes)?;
                let mut p: *mut u8 = std::ptr::null_mut();
                buf.Lock(&mut p, None, None)?;
                std::ptr::copy_nonoverlapping(chunk.as_ptr() as *const u8, p, bytes as usize);
                buf.Unlock()?;
                buf.SetCurrentLength(bytes)?;
                let smp = MFCreateSample()?;
                smp.AddBuffer(&buf)?;
                // (times in 100 ns, from the frames so far so they never drift)
                let frames = (chunk.len() / ch as usize) as u64;
                let t0 = (done * 10_000_000 / rate as u64) as i64;
                let t1 = ((done + frames) * 10_000_000 / rate as u64) as i64;
                smp.SetSampleTime(t0)?;
                smp.SetSampleDuration(t1 - t0)?;
                w.WriteSample(s, &smp)?;
                done += frames;
            }
            w.Finalize()
        })();
        let _ = MFShutdown();
        r.map_err(|e| format!("Windows couldn't make the {} ({})", kind.name(), e.message()))
    }
}

/// M4A (AAC at 192 kbps) through macOS's own `afconvert`, from a WAV made for it.
#[cfg(target_os = "macos")]
fn lossy(path: &Path, kind: Kind, ch: u16, rate: u32, data: &[i16]) -> Result<(), String> {
    if kind != Kind::M4a {
        return Err(format!("{} can't be made on a Mac", kind.name()));
    }
    let tmp = std::env::temp_dir().join(format!("backline-export-{}.wav", std::process::id()));
    std::fs::write(&tmp, crate::band::wav_of(data, rate, ch)).map_err(|e| e.to_string())?;
    let st = std::process::Command::new("/usr/bin/afconvert")
        .args(["-f", "m4af", "-d", "aac", "-b", "192000"])
        .arg(&tmp)
        .arg(path)
        .output();
    let _ = std::fs::remove_file(&tmp);
    match st {
        Ok(o) if o.status.success() && path.exists() => Ok(()),
        Ok(o) => Err(format!("afconvert couldn't make the M4A: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Err(e) => Err(format!("afconvert didn't run: {}", e)),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn lossy(_path: &Path, kind: Kind, _ch: u16, _rate: u32, _data: &[i16]) -> Result<(), String> {
    Err(format!("{} can't be made on this computer", kind.name()))
}

// ------------------------------------------------------------------ FLAC
/// Bits written high bit first.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u64, bits: u32) {
        if bits == 0 {
            return;
        }
        debug_assert!(bits <= 32);
        self.acc = (self.acc << bits) | (v & ((1u64 << bits) - 1));
        self.n += bits;
        while self.n >= 8 {
            self.n -= 8;
            self.out.push((self.acc >> self.n) as u8);
        }
        self.acc &= (1u64 << self.n) - 1;
    }

    /// `q` zeros, then a one.
    fn unary(&mut self, mut q: u32) {
        while q >= 32 {
            self.put(0, 32);
            q -= 32;
        }
        self.put(1, q + 1);
    }

    fn signed(&mut self, v: i64, bits: u32) {
        self.put(v as u64, bits);
    }

    fn align(&mut self) {
        if self.n > 0 {
            self.put(0, 8 - self.n);
        }
    }
}

fn crc8(b: &[u8]) -> u8 {
    let mut c = 0u8;
    for x in b {
        c ^= x;
        for _ in 0..8 {
            c = if c & 0x80 != 0 { (c << 1) ^ 0x07 } else { c << 1 };
        }
    }
    c
}

fn crc16(b: &[u8]) -> u16 {
    let mut c = 0u16;
    for x in b {
        c ^= (*x as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x8005 } else { c << 1 };
        }
    }
    c
}

const BLOCK: usize = 4096;

/// A FLAC file of 16-bit `data`: frames of 4096, each channel (or the stereo pair as left/side, side/right or
/// mid/side, whichever is smallest) as the best of FLAC's fixed predictors with partitioned Rice codes, or as
/// it is when that's smaller.
pub fn flac(data: &[i16], ch: u16, rate: u32) -> Vec<u8> {
    let chn = (ch as usize).clamp(1, 8);
    let frames = data.len() / chn;
    let mut b = Bits { out: Vec::with_capacity(data.len()), acc: 0, n: 0 };
    b.out.extend_from_slice(b"fLaC");
    // STREAMINFO, the only (and so last) metadata block
    b.put(0x80, 8);
    b.put(34, 24);
    let bs = if frames >= BLOCK { BLOCK } else { frames.max(16) } as u64;
    b.put(bs, 16);
    b.put(bs, 16);
    b.put(0, 24);
    b.put(0, 24);
    b.put(rate as u64, 20);
    b.put(chn as u64 - 1, 3);
    b.put(15, 5);
    b.put((frames as u64) >> 32, 4);
    b.put(frames as u64 & 0xFFFF_FFFF, 32);
    for _ in 0..4 {
        b.put(0, 32); // MD5 not worked out (allowed: all zeros)
    }
    let mut chans: Vec<Vec<i32>> = vec![Vec::with_capacity(BLOCK); chn];
    for (num, start) in (0..frames).step_by(BLOCK).enumerate() {
        let n = BLOCK.min(frames - start);
        for (c, v) in chans.iter_mut().enumerate() {
            v.clear();
            v.extend((0..n).map(|i| data[(start + i) * chn + c] as i32));
        }
        frame(&mut b, &chans, num as u64);
    }
    b.out
}

fn frame(b: &mut Bits, chans: &[Vec<i32>], num: u64) {
    let n = chans[0].len();
    let at = b.out.len();
    // how the channels go in: each as it is, or a stereo pair as one side and the difference
    let (assign, subs): (u64, Vec<(Vec<i32>, u32)>) = if chans.len() == 2 {
        let (l, r) = (&chans[0], &chans[1]);
        let side: Vec<i32> = l.iter().zip(r).map(|(a, b)| a - b).collect();
        let mid: Vec<i32> = l.iter().zip(r).map(|(a, b)| (a + b) >> 1).collect();
        let (cl, cr, cs, cm) = (cost(l), cost(r), cost(&side), cost(&mid));
        let best = [cl + cr, cl + cs, cs + cr, cm + cs];
        match (0..4).min_by_key(|i| best[*i]).unwrap_or(0) {
            1 => (8, vec![(l.clone(), 16), (side, 17)]),
            2 => (9, vec![(side, 17), (r.clone(), 16)]),
            3 => (10, vec![(mid, 16), (side, 17)]),
            _ => (1, vec![(l.clone(), 16), (r.clone(), 16)]),
        }
    } else {
        (chans.len() as u64 - 1, chans.iter().map(|c| (c.clone(), 16)).collect())
    };
    // the header: sync, fixed blocks; the block size; the rate from STREAMINFO; channels; 16 bits a sample
    b.put(0xFFF8, 16);
    let code = if n == BLOCK { 12 } else { 7 };
    b.put(code, 4);
    b.put(0, 4);
    b.put(assign, 4);
    b.put(4, 3);
    b.put(0, 1);
    utf8(b, num);
    if code == 7 {
        b.put(n as u64 - 1, 16);
    }
    let c8 = crc8(&b.out[at..]);
    b.put(c8 as u64, 8);
    for (x, bps) in &subs {
        subframe(b, x, *bps);
    }
    b.align();
    let c16 = crc16(&b.out[at..]);
    b.put(c16 as u64, 16);
}

/// The frame number, coded as UTF-8 is.
fn utf8(b: &mut Bits, v: u64) {
    if v < 0x80 {
        b.put(v, 8);
        return;
    }
    let len = match v {
        0..=0x7FF => 2,
        0x800..=0xFFFF => 3,
        0x1_0000..=0x1F_FFFF => 4,
        0x20_0000..=0x3FF_FFFF => 5,
        _ => 6,
    };
    let lead = (0xFF00u64 >> len) & 0xFF;
    b.put(lead | (v >> (6 * (len - 1))), 8);
    for i in (0..len - 1).rev() {
        b.put(0x80 | ((v >> (6 * i)) & 0x3F), 8);
    }
}

/// The fixed predictors' leftovers, orders 0 to 4.
fn residual(x: &[i32], order: usize) -> Vec<i32> {
    (order..x.len())
        .map(|i| {
            let x = |k: usize| x[i - k] as i64;
            let r = match order {
                0 => x(0),
                1 => x(0) - x(1),
                2 => x(0) - 2 * x(1) + x(2),
                3 => x(0) - 3 * x(1) + 3 * x(2) - x(3),
                _ => x(0) - 4 * x(1) + 6 * x(2) - 4 * x(3) + x(4),
            };
            r as i32
        })
        .collect()
}

/// The best fixed order for `x` and its leftovers' size (summed magnitudes).
fn best_order(x: &[i32]) -> (usize, u64) {
    let mut sums = [0u64; 5];
    for i in 4..x.len() {
        let (a, b, c, d, e) = (x[i] as i64, x[i - 1] as i64, x[i - 2] as i64, x[i - 3] as i64, x[i - 4] as i64);
        let r1 = a - b;
        let r2 = r1 - (b - c);
        let r3 = r2 - ((b - c) - (c - d));
        let r4 = r3 - (((b - c) - (c - d)) - ((c - d) - (d - e)));
        sums[0] += a.unsigned_abs();
        sums[1] += r1.unsigned_abs();
        sums[2] += r2.unsigned_abs();
        sums[3] += r3.unsigned_abs();
        sums[4] += r4.unsigned_abs();
    }
    let o = if x.len() <= 4 { 0 } else { (0..5).min_by_key(|o| sums[*o]).unwrap_or(0) };
    (o, sums[o])
}

fn cost(x: &[i32]) -> u64 {
    best_order(x).1
}

fn zig(r: i32) -> u32 {
    ((r << 1) ^ (r >> 31)) as u32
}

/// A partition's best Rice parameter and its size in bits (worked out from its sum, close enough to choose by).
fn rice_param(sum: u64, n: usize) -> (u32, u64) {
    (0..=30u32).map(|k| (k, n as u64 * (k as u64 + 1) + (sum >> k))).min_by_key(|(_, bits)| *bits).unwrap_or((0, 0))
}

fn subframe(b: &mut Bits, x: &[i32], bps: u32) {
    let n = x.len();
    if x.iter().all(|v| *v == x[0]) {
        b.put(0, 8); // constant
        b.signed(x[0] as i64, bps);
        return;
    }
    let (order, _) = best_order(x);
    let res = residual(x, order);
    let u: Vec<u32> = res.iter().map(|r| zig(*r)).collect();
    // partition order: as fine as the block divides into and pays for (each partition longer than the order)
    let mut most = 0;
    while most < 8 && n.is_multiple_of(2 << most) && (n >> (most + 1)) > order {
        most += 1;
    }
    let mut best: Option<(u64, u32, Vec<u32>)> = None;
    for p in 0..=most {
        let parts = 1usize << p;
        let len = n >> p;
        let mut bits = 0u64;
        let mut ks = Vec::with_capacity(parts);
        let mut from = 0;
        for i in 0..parts {
            let cnt = if i == 0 { len - order } else { len };
            let sum: u64 = u[from..from + cnt].iter().map(|v| *v as u64).sum();
            let (k, sz) = rice_param(sum, cnt);
            bits += sz + 5;
            ks.push(k);
            from += cnt;
        }
        if best.as_ref().is_none_or(|(b0, _, _)| bits < *b0) {
            best = Some((bits, p, ks));
        }
    }
    let (bits, p, ks) = best.unwrap_or((u64::MAX, 0, vec![0]));
    let verbatim = n as u64 * bps as u64;
    if bits + order as u64 * bps as u64 >= verbatim {
        b.put(1 << 1, 8); // verbatim
        x.iter().for_each(|v| b.signed(*v as i64, bps));
        return;
    }
    b.put((0b001000 | order as u64) << 1, 8);
    x[..order].iter().for_each(|v| b.signed(*v as i64, bps));
    // RICE (4-bit parameters), or RICE2 (5-bit) when one needs more than 14
    let wide = ks.iter().any(|k| *k > 14);
    b.put(wide as u64, 2);
    b.put(p as u64, 4);
    let len = n >> p;
    let mut from = 0;
    for (i, k) in ks.iter().enumerate() {
        let cnt = if i == 0 { len - order } else { len };
        b.put(*k as u64, if wide { 5 } else { 4 });
        for v in &u[from..from + cnt] {
            b.unary(v >> k);
            b.put(*v as u64, *k);
        }
        from += cnt;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::SymSource;
    use rodio::Source;

    /// A test signal: a chord, a little noise, a stretch of silence and a click, `secs` long.
    fn signal(ch: usize, rate: u32, secs: f32) -> Vec<i16> {
        let n = (rate as f32 * secs) as usize;
        let mut seed = 12345u32;
        let mut out = Vec::with_capacity(n * ch);
        for i in 0..n {
            let t = i as f32 / rate as f32;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 16) as f32 / 65536.0 - 0.5) * 600.0;
            for c in 0..ch {
                let quiet = (1.0..1.3).contains(&t);
                let v = if quiet {
                    0.0
                } else {
                    8000.0 * (t * 220.0 * (c + 1) as f32 * std::f32::consts::TAU).sin() + 5000.0 * (t * 277.2 * std::f32::consts::TAU).sin() + noise
                };
                out.push(if i == n / 2 { 32767 } else { v as i16 });
            }
        }
        out
    }

    #[test]
    fn flac_decodes_back_exactly() {
        for (ch, rate, secs) in [(2usize, 44100u32, 2.37f32), (1, 48000, 1.01), (2, 96000, 0.5), (2, 44100, 0.05)] {
            let x = signal(ch, rate, secs);
            let f = flac(&x, ch as u16, rate);
            assert!(f.len() < x.len() * 2, "FLAC should be smaller than the samples ({} vs {})", f.len(), x.len() * 2);
            let s = SymSource::new(f).expect("FLAC opens");
            assert_eq!((s.channels() as usize, s.sample_rate()), (ch, rate));
            let back: Vec<i16> = s.collect();
            assert_eq!(back.len(), x.len(), "{} ch {} Hz", ch, rate);
            assert!(back == x, "{} ch {} Hz: samples differ", ch, rate);
        }
    }

    #[test]
    fn resampling_keeps_a_tone() {
        // 1 kHz at 96 kHz to 48 kHz: half the samples, the same tone, as loud
        let x: Vec<i16> = (0..96000).map(|i| (10000.0 * (i as f32 / 96000.0 * 1000.0 * std::f32::consts::TAU).sin()) as i16).collect();
        let y = resample(&x, 1, 96000, 48000);
        assert_eq!(y.len(), 48000);
        let peak = y[1000..47000].iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
        assert!((9700..=10300).contains(&peak), "peak {}", peak);
        // a zero crossing every 24 samples
        let crossings = y[1000..47000].windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
        assert!((1900..=1934).contains(&crossings), "crossings {}", crossings);
    }

    #[cfg(windows)]
    #[test]
    fn windows_makes_mp3_and_m4a() {
        let dir = std::env::temp_dir().join(format!("backline-enc-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let x = signal(2, 44100, 3.0);
        for kind in [Kind::Mp3, Kind::M4a] {
            let p = dir.join(format!("t.{}", kind.ext()));
            write(&p, kind, 2, 44100, &x).unwrap_or_else(|e| panic!("{}: {}", kind.name(), e));
            let s = SymSource::new(std::fs::read(&p).unwrap()).unwrap_or_else(|e| panic!("{} opens: {}", kind.name(), e));
            assert_eq!(s.channels(), 2);
            let n = s.collect::<Vec<i16>>().len() / 2;
            assert!((44100 * 29 / 10..44100 * 32 / 10).contains(&n), "{}: {} frames", kind.name(), n);
        }
        // a video with two sound tracks (a 440 Hz one, then 880 Hz): the first plays, until the second is picked
        let p = dir.join("two.mp4");
        let tone = |f: f32| -> Vec<i16> { (0..44100 * 2).flat_map(|i| { let v = (9000.0 * (i as f32 / 44100.0 * f * std::f32::consts::TAU).sin()) as i16; [v, v] }).collect() };
        two_tracks(&p, &[tone(440.0), tone(880.0)]);
        let bytes = std::fs::read(&p).unwrap();
        let (fp, names, at) = crate::decode::sound_tracks(std::sync::Arc::new(bytes.clone())).expect("tracks");
        assert_eq!((names.len(), at), (2, 0), "{:?}", names);
        assert!(names[1].starts_with("Track 2") && names[1].contains("AAC"), "{:?}", names);
        let crossings = |b: Vec<u8>| {
            let s: Vec<i16> = SymSource::new(b).unwrap().step_by(2).skip(22050).take(22050).collect();
            s.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count()
        };
        assert!((420..470).contains(&crossings(bytes.clone())), "track 1 is 440 Hz");
        crate::decode::set_pick(fp, 1);
        assert_eq!(crate::decode::sound_tracks(std::sync::Arc::new(bytes.clone())).unwrap().2, 1);
        assert!((850..910).contains(&crossings(bytes.clone())), "track 2 is 880 Hz");
        crate::decode::set_pick(fp, 0);
        // a 22.05 kHz mono clip (Instagram's sound) comes out at 44.1 kHz
        let y = signal(1, 22050, 1.0);
        let p = dir.join("m.m4a");
        write(&p, Kind::M4a, 1, 22050, &y).unwrap();
        assert_eq!(SymSource::new(std::fs::read(&p).unwrap()).unwrap().sample_rate(), 44100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A two-track video for pictures of the Sound Track menu (run by hand: BACKLINE_TWO_TRACKS=<where>.mp4).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn two_track_video_for_pictures() {
        let Ok(p) = std::env::var("BACKLINE_TWO_TRACKS") else { return };
        let tone = |f: f32| -> Vec<i16> { (0..44100 * 20).flat_map(|i| { let v = (9000.0 * (i as f32 / 44100.0 * f * std::f32::consts::TAU).sin()) as i16; [v, v] }).collect() };
        two_tracks(Path::new(&p), &[tone(440.0), tone(880.0), tone(660.0)]);
    }

    /// An MP4 with one AAC sound track per tone given (stereo, 44.1 kHz), as a recording with several tracks is.
    #[cfg(windows)]
    fn two_tracks(path: &Path, tracks: &[Vec<i16>]) {
        use windows::core::HSTRING;
        use windows::Win32::Media::MediaFoundation::*;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup((MF_SDK_VERSION << 16) | MF_API_VERSION, MFSTARTUP_LITE).unwrap();
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFByteStream>, None::<&IMFAttributes>).unwrap();
            let mut streams = Vec::new();
            for _ in tracks {
                let out = MFCreateMediaType().unwrap();
                out.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).unwrap();
                out.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC).unwrap();
                out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 44100).unwrap();
                out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).unwrap();
                out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).unwrap();
                out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24000).unwrap();
                let s = w.AddStream(&out).unwrap();
                let inp = MFCreateMediaType().unwrap();
                inp.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).unwrap();
                inp.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).unwrap();
                inp.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 44100).unwrap();
                inp.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).unwrap();
                inp.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).unwrap();
                inp.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4).unwrap();
                inp.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 44100 * 4).unwrap();
                w.SetInputMediaType(s, &inp, None::<&IMFAttributes>).unwrap();
                streams.push(s);
            }
            w.BeginWriting().unwrap();
            for (s, data) in streams.iter().zip(tracks) {
                let mut done = 0u64;
                for chunk in data.chunks(8192) {
                    let bytes = (chunk.len() * 2) as u32;
                    let buf = MFCreateMemoryBuffer(bytes).unwrap();
                    let mut p: *mut u8 = std::ptr::null_mut();
                    buf.Lock(&mut p, None, None).unwrap();
                    std::ptr::copy_nonoverlapping(chunk.as_ptr() as *const u8, p, bytes as usize);
                    buf.Unlock().unwrap();
                    buf.SetCurrentLength(bytes).unwrap();
                    let smp = MFCreateSample().unwrap();
                    smp.AddBuffer(&buf).unwrap();
                    let frames = (chunk.len() / 2) as u64;
                    smp.SetSampleTime((done * 10_000_000 / 44100) as i64).unwrap();
                    smp.SetSampleDuration((frames * 10_000_000 / 44100) as i64).unwrap();
                    w.WriteSample(*s, &smp).unwrap();
                    done += frames;
                }
            }
            w.Finalize().unwrap();
            let _ = MFShutdown();
        }
    }
}
