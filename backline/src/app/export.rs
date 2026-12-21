//! Saving a song, a loop or its parts as files (EXPORT): what to save, where, under which name, of which type
//! (WAV, FLAC, MP3, M4A: `encode::Kind`).

use super::*;

/// An exported file's name: the song, which loop and where, and which version (`tag`, e.g. "no vocals"; empty for
/// the song as you hear it), ending in `ext` - e.g. "Average White Band - Cut the Cake - FUNKY RIFF (0m05s-0m12s).wav".
/// Nothing in it that a file name can't hold.
pub(crate) fn export_file_name(artist: &str, title: &str, what: &str, a: f32, b: f32, tag: &str, ext: &str) -> String {
    let t = |x: f32| format!("{}m{:02}s", x as u32 / 60, x as u32 % 60);
    let song = if artist.trim().is_empty() { title.to_string() } else { format!("{} - {}", artist, title) };
    let tag = if tag.is_empty() { String::new() } else { format!(" - {}", tag) };
    let raw = format!("{} - {} ({}-{}){}.{}", song, what, t(a), t(b), tag, ext);
    // tidy: no doubled spaces, no trailing dots (Windows drops them)
    let clean = safe_name(&raw).split_whitespace().collect::<Vec<_>>().join(" ");
    clean.replace(&format!(". .{}", ext), &format!(".{}", ext))
}

/// `name` in `dir`, or "name (2).wav" and on when that's taken: a new save never covers an old one.
pub(crate) fn free_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s, format!(".{}", e)),
        None => (name, String::new()),
    };
    (2..).map(|n| dir.join(format!("{} ({}){}", stem, n, ext))).find(|p| !p.exists()).unwrap_or(first)
}

pub(crate) fn safe_name(s: &str) -> String {
    s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect::<String>().trim().to_string()
}

/// Which stems a saved file leaves out, for its name: "no vocals", "no vocals bass drums", "no guitar".
pub(crate) fn stem_tag(on: stems::On) -> String {
    let off: Vec<String> = (0..6).rev().filter(|i| !on[*i]).map(|i| stems::NAMES[i].to_lowercase()).collect();
    if off.is_empty() {
        String::new()
    } else {
        format!("no {}", off.join(" "))
    }
}

/// EXPORT's versions, one file each: the name on its button, the tag in the file's name, and the stems in it (drums,
/// bass, other, vocals, guitar, piano). None: as you hear it (the stems you have on, or the song itself); all on: the
/// song itself. The last three (EXPORT_SIX on) only for a song split in six.
pub(crate) const EXPORT_AS: [(&str, &str, Option<stems::On>); 10] = [
    ("AS YOU HEAR IT", "", None),
    ("FULL", "full", Some(stems::ALL)),
    ("NO VOCALS", "no vocals", Some([true, true, true, false, true, true])),
    ("DRUMS", "drums", Some([true, false, false, false, false, false])),
    ("BASS", "bass", Some([false, true, false, false, false, false])),
    ("OTHER", "other", Some([false, false, true, false, false, false])),
    ("VOCALS", "vocals", Some([false, false, false, true, false, false])),
    ("NO GUITAR", "no guitar", Some([true, true, true, true, false, true])),
    ("GUITAR", "guitar", Some([false, false, false, false, true, false])),
    ("PIANO", "piano", Some([false, false, false, false, false, true])),
];

/// Where EXPORT_AS's versions for a song split in six start.
pub(crate) const EXPORT_SIX: usize = 7;

/// The file EXPORT makes for version `pick` of a song split into `parts` stems (0: not split): its name tag and the
/// stems in it (None: the song itself). None when the version needs stems the song doesn't have.
pub(crate) fn export_job(pick: usize, on: stems::On, parts: usize) -> Option<(String, Option<stems::On>)> {
    let (_, tag, want) = EXPORT_AS.get(pick).copied().unwrap_or(EXPORT_AS[0]);
    let on = stems::fit(on, parts);
    match want {
        // as you hear it: the stems that are on, when some are off; else the song itself
        None if parts > 0 && on.iter().any(|x| !x) => Some((stem_tag(on), Some(on))),
        None => Some((String::new(), None)),
        Some(_) if parts == 0 || (pick >= EXPORT_SIX && parts < 6) => None,
        Some(s) if s == stems::ALL => Some((tag.to_string(), None)),
        Some(s) => Some((tag.to_string(), Some(s))),
    }
}

/// What EXPORT saves with the panel's choices: the song, from `a` to `b` (both 0: all of it), the file's name, the
/// stems in it (None: the song itself).
pub(crate) struct ExportPlan {
    pub id: i64,
    pub a: f32,
    pub b: f32,
    pub name: String,
    pub stems: Option<stems::On>,
}

/// Make the files: the stems asked for (or the song itself, fetched if it isn't on this computer), from `a` to `b`
/// (all of it when b is 0), the player's effects over them and a short fade at each end. Gives where they went.
pub(crate) fn write_exports(
    jobs: &[(PathBuf, Option<stems::On>)],
    kind: crate::encode::Kind,
    id: i64,
    a: f32,
    b: f32,
    fx: &crate::player::Fx,
    fetch: impl Fn() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let stems = if jobs.iter().any(|j| j.1.is_some()) { Some(stems::load(id)?.data) } else { None };
    for (path, on) in jobs {
        let (data, ch, rate) = match (on, &stems) {
            (Some(on), Some(data)) => (sources::mix_stems_span(data, *on, a, b), 2u16, 44100u32),
            _ => sources::decode_span(fetch()?, a, b)?,
        };
        let (mut out, ch, rate) = crate::player::render(rodio::buffer::SamplesBuffer::new(ch, rate, data), fx);
        sources::fade_ends(&mut out, ch, rate);
        crate::encode::write(path, kind, ch, rate, &out)?;
    }
    Ok(())
}

impl App {
    /// The A-B loop, when one is set.
    pub(crate) fn export_loop(&self) -> Option<(f32, f32)> {
        match (self.loop_a, self.loop_b) {
            (Some(a), Some(b)) if b > a => Some((a, b)),
            _ => None,
        }
    }

    /// How many stems the playing song is split into (0: not split).
    pub(crate) fn export_parts(&self) -> usize {
        self.cur_track().filter(|t| stems::have_stems(t.id)).map_or(0, |t| stems::count(t.id))
    }

    /// What EXPORT would save now (the current loop or the whole song, in the version picked), or why it can't.
    pub(crate) fn export_plan(&self) -> Result<ExportPlan, &'static str> {
        let t = self.cur_track().filter(|t| !self.is_demo(t.id)).ok_or("PLAY ONE OF YOUR SONGS FIRST")?;
        let lp = self.export_loop().filter(|_| !self.export_whole);
        let parts = self.export_parts();
        // (a song not split has only "as you hear it"; one split in four not the versions with guitar or piano)
        let pick = match parts {
            0 => 0,
            6 => self.export_pick.min(EXPORT_AS.len() - 1),
            _ if self.export_pick >= EXPORT_SIX => 0,
            _ => self.export_pick,
        };
        if parts > 0 && EXPORT_AS[pick].2.is_none() && !self.stem_on[..parts].iter().any(|on| *on) {
            return Err("ALL STEMS ARE OFF");
        }
        let (tag, stems) = export_job(pick, self.stem_on, parts).ok_or("SPLIT THIS SONG FIRST")?;
        // the loop's name when it is a saved one
        let what = match lp {
            Some((a, b)) => self
                .store
                .sections
                .get(&t.id)
                .and_then(|l| l.iter().find(|s| (s.a - a).abs() < 0.05 && (s.b - b).abs() < 0.05))
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "loop".to_string()),
            None => "whole song".to_string(),
        };
        let (a, b) = lp.unwrap_or((0.0, 0.0));
        let (fa, fb) = if lp.is_some() { (a, b) } else { (0.0, t.duration) };
        let ext = self.export_kind().ext();
        Ok(ExportPlan { id: t.id, a, b, name: export_file_name(&t.artist, &t.title, &what, fa, fb, &tag, ext), stems })
    }

    /// The file type EXPORT saves (TYPE; one this computer can't make: WAV).
    pub(crate) fn export_kind(&self) -> crate::encode::Kind {
        crate::encode::Kind::of(self.export_type)
    }

    /// Where EXPORT puts its files: the folder picked, else Saved loops next to Backline (or in Music).
    pub(crate) fn export_folder(&self) -> PathBuf {
        if let Some(d) = self.export_dir.as_ref().filter(|d| d.is_dir()) {
            return d.clone();
        }
        let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("Saved loops")));
        match beside {
            Some(d) if d.is_dir() || std::fs::create_dir_all(&d).is_ok() => d,
            _ => dirs::audio_dir().unwrap_or_else(api::config_dir).join("Saved loops"),
        }
    }

    /// EXPORT: one file with the panel's choices, of the type picked, straight into its folder (no save window), as
    /// you hear it: speed, pitch, ear mode and the equalizer.
    pub(crate) fn export_save(&mut self) {
        if self.exporting {
            return;
        }
        let plan = match self.export_plan() {
            Ok(p) => p,
            Err(e) => {
                self.set_note(e);
                return;
            }
        };
        let fx = crate::player::Fx {
            speed: self.speed,
            cents: if self.practice { self.semis } else { 0 },
            chan: if self.practice { self.chan } else { 0 },
            balance: self.balance,
            eq: (self.eq_gains, self.eq_pre, self.eq_on),
        };
        let (api, lossless, src) = (self.api.clone(), self.prefer_lossless, self.srcmap.get(&plan.id).cloned());
        let dir = self.export_folder();
        let _ = std::fs::create_dir_all(&dir);
        let path = free_path(&dir, &plan.name);
        let kind = self.export_kind();
        self.exporting = true;
        self.bg(move |_| {
            let fetch = || crate::fetch_audio(&api, plan.id, lossless, false, src.clone());
            let r = write_exports(&[(path.clone(), plan.stems)], kind, plan.id, plan.a, plan.b, &fx, fetch)
                .map(|_| path.display().to_string());
            Msg::Exported(r)
        });
    }

    /// EXPORT's OPEN FOLDER: the last file saved there, picked out, or the folder.
    pub(crate) fn export_show(&self) {
        let dir = self.export_folder();
        match self.export_last.as_ref().filter(|p| p.exists() && p.parent() == Some(dir.as_path())) {
            Some(p) => {
                let _ = sources::reveal(&p.to_string_lossy());
            }
            None => stems::open_path(&dir),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe() {
        assert_eq!(safe_name("AC/DC: Back in Black?"), "AC_DC_ Back in Black_");
        assert_eq!(safe_name(" a<b>c|d*e \"f\" "), "a_b_c_d_e _f_");
        assert_eq!(safe_name("ok - name (1s-2s).wav"), "ok - name (1s-2s).wav");
        assert_eq!(
            export_file_name("Average White Band", "Cut the Cake (Single Edit)", "FUNKY RIFF", 5.2, 12.9, "", "wav"),
            "Average White Band - Cut the Cake (Single Edit) - FUNKY RIFF (0m05s-0m12s).wav"
        );
        assert_eq!(
            export_file_name("AC/DC", "What?: \"Yes\"", "loop", 61.0, 70.0, "no vocals", "wav"),
            "AC_DC - What__ _Yes_ - loop (1m01s-1m10s) - no vocals.wav"
        );
    }

    #[test]
    fn a_new_export_never_covers_an_old_one() {
        let dir = std::env::temp_dir().join(format!("backline_free_path_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert_eq!(free_path(&dir, "a - loop.wav"), dir.join("a - loop.wav"));
        std::fs::write(dir.join("a - loop.wav"), b"x").unwrap();
        assert_eq!(free_path(&dir, "a - loop.wav"), dir.join("a - loop (2).wav"));
        std::fs::write(dir.join("a - loop (2).wav"), b"x").unwrap();
        assert_eq!(free_path(&dir, "a - loop.wav"), dir.join("a - loop (3).wav"));
        // (any type: the number goes before its ending)
        std::fs::write(dir.join("a - loop.flac"), b"x").unwrap();
        assert_eq!(free_path(&dir, "a - loop.flac"), dir.join("a - loop (2).flac"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_makes_the_version_picked() {
        let job = |pick, on, parts| export_job(pick, on, parts);
        // as you hear it: the song itself, or the stems that are on
        assert_eq!(job(0, stems::ALL, 4), Some((String::new(), None)));
        assert_eq!(job(0, [false, true, true, true, true, true], 0), Some((String::new(), None)));
        assert_eq!(
            job(0, [false, true, true, false, true, true], 4),
            Some(("no vocals drums".to_string(), Some([false, true, true, false, true, true])))
        );
        // (a song in four: the two it hasn't got count as on)
        assert_eq!(
            job(0, [false, true, true, true, false, false], 4),
            Some(("no drums".to_string(), Some([false, true, true, true, true, true])))
        );
        // full is the song itself; no vocals leaves the vocals out
        assert_eq!(job(1, [false; 6], 4), Some(("full".to_string(), None)));
        assert_eq!(job(2, stems::ALL, 4), Some(("no vocals".to_string(), Some([true, true, true, false, true, true]))));
        // each stem on its own
        for (i, name) in ["drums", "bass", "other", "vocals"].iter().enumerate() {
            let (tag, on) = job(3 + i, stems::ALL, 4).unwrap();
            assert_eq!(&tag, name);
            assert!(on.unwrap().iter().enumerate().all(|(k, x)| *x == (k == i)));
        }
        // a song in six: without the guitar, the guitar, the piano; as you hear it with the guitar off
        assert_eq!(job(7, stems::ALL, 6), Some(("no guitar".to_string(), Some([true, true, true, true, false, true]))));
        assert_eq!(job(8, stems::ALL, 6).unwrap().0, "guitar");
        assert_eq!(job(9, stems::ALL, 6).unwrap().0, "piano");
        assert_eq!(
            job(0, [true, true, true, true, false, true], 6),
            Some(("no guitar".to_string(), Some([true, true, true, true, false, true])))
        );
        // ...which a song in four hasn't got
        assert_eq!(job(7, stems::ALL, 4), None);
        assert_eq!(job(8, stems::ALL, 4), None);
        // a song not split has only "as you hear it"
        assert_eq!(job(2, stems::ALL, 0), None);
        assert_eq!(job(1, stems::ALL, 0), None);
    }
}
