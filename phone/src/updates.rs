//! A new version of the phone app: looked for once a day on Backline's site (its latest.json has the newest phone
//! app's version, read from inside the file when the site is made: .github/publish_site.py), offered along the top of
//! the screens (UPDATE / LATER) and in Settings > UPDATES. On Android the new version is downloaded, checked against
//! its SHA-256 and handed to Android's installer: it's signed with the same key, so it installs over this one and your
//! songs, loops and settings stay. On an iPhone SideStore installs it (`sidestore://install`), or the site opens.
//! A test copy looks at another site, named in a file UPDATE_FROM in the app's outside folder (or PHONE_UPDATE_FROM).

use crate::*;
use std::path::PathBuf;
use std::sync::Arc;

const SITE: &str = "https://bdanielsimmons.github.io/Backline";
#[cfg(target_os = "ios")]
const FILE: &str = "backline-iphone.ipa";
#[cfg(not(target_os = "ios"))]
const FILE: &str = "backline-phone.apk";

/// This copy's version, as the build scripts stamp it (phone/build_apk.sh, phone/ios/build_ios.sh); 0: a copy built
/// by hand, which doesn't look for new versions.
pub(crate) fn own() -> u64 {
    option_env!("PHONE_VERSION").and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// The day this copy was built ("Dec 11, 2026"), as the build scripts say it.
fn built() -> Option<&'static str> {
    option_env!("PHONE_DATE").filter(|d| !d.is_empty())
}

/// The newest version on the site: its version, where it is (from the site's top), its SHA-256 and size.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub(crate) struct Offer {
    pub version: u64,
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// Kept between runs (update.json): the newest version the site had, and when LATER was pressed (seconds since 1970).
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub(crate) struct Kept {
    pub offer: Option<Offer>,
    pub later: u64,
}

#[derive(PartialEq, Debug)]
pub(crate) enum Step {
    Idle,
    /// being downloaded (Android)
    Getting,
    /// Android's settings screen open, for your OK to let Backline install apps
    Allowing,
    /// Android's installer open
    Installing,
    Failed(String),
}

pub(crate) struct Upd {
    pub kept: Kept,
    pub step: Step,
    /// how far the download is (0-100)
    pub pct: Arc<AtomicU32>,
    /// the download in, checked (Android: files/update.apk)
    pub got: bool,
    /// looking now (Settings), and what the last look you asked for found
    pub looking: bool,
    pub said: String,
    /// (a test copy's offer, PHONE_UPDATE: shown though this copy has no version; UPDATE pressed on the first frame)
    pub test: bool,
    pub go_soon: bool,
}

impl Upd {
    pub(crate) fn load() -> Upd {
        Upd { kept: load_json("update.json"), step: Step::Idle, pct: Default::default(), got: false, looking: false, said: String::new(), test: false, go_soon: false }
    }

    fn save(&self) {
        save_json("update.json", &self.kept);
    }

    /// A newer version than this one is on the site.
    pub(crate) fn ready(&self) -> bool {
        self.kept.offer.as_ref().is_some_and(|o| (own() > 0 || self.test) && o.version > own())
    }
}

/// The site looked at: Backline's, or a test copy's own (UPDATE_FROM).
fn base() -> (String, bool) {
    let file = std::env::var_os("BACKLINE_FILES").map(|d| PathBuf::from(d).join("UPDATE_FROM"));
    let test = file.and_then(|f| std::fs::read_to_string(f).ok()).or_else(|| std::env::var("PHONE_UPDATE_FROM").ok());
    match test.map(|t| t.trim().trim_end_matches('/').to_string()).filter(|t| t.starts_with("http")) {
        Some(t) => (t, true),
        None => (SITE.to_string(), false),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// When the site was last looked at (the file's time).
fn mark() -> PathBuf {
    crate::api::config_dir().join(".update_checked")
}

/// The download, while it comes and once it's in (Android's installer reads it from there: phone/java/.../UpdateFile).
fn apk() -> PathBuf {
    crate::api::config_dir().join("update.apk")
}

/// Time to look again: once a day (a test copy every time it starts).
pub(crate) fn due() -> bool {
    let (_, test) = base();
    if own() == 0 && !test {
        return false;
    }
    test || std::fs::metadata(mark()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e.as_secs() > 20 * 3600)
}

fn http(secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder().user_agent("Backline").timeout(Duration::from_secs(secs)).build().map_err(|e| e.to_string())
}

/// The site's newest version of this app (none: the site doesn't say one).
pub(crate) fn look() -> Result<Option<Offer>, String> {
    let (base, _) = base();
    let text = http(30)?.get(format!("{}/latest.json", base)).send().and_then(|r| r.error_for_status()).and_then(|r| r.text()).map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("the site's list didn't read ({})", e))?;
    let _ = std::fs::write(mark(), now_secs().to_string());
    let f = &v["files"][FILE];
    let offer = Offer {
        version: f["version"].as_u64().unwrap_or(0),
        path: f["path"].as_str().unwrap_or("").to_string(),
        sha256: f["sha256"].as_str().unwrap_or("").to_lowercase(),
        size: f["size"].as_u64().unwrap_or(0),
    };
    crate::api::log(&format!("update: this is {}, the site has {}", own(), offer.version));
    Ok((offer.version > 0 && !offer.path.is_empty()).then_some(offer))
}

/// The new version downloaded and checked against its SHA-256 (Android: files/update.apk).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn download(o: Offer, pct: Arc<AtomicU32>) -> Result<(), String> {
    use std::io::{Read, Write};
    let (base, _) = base();
    let _busy = crate::bridge::busy("Getting the new version of Backline");
    let mut r = http(600)?.get(format!("{}/{}", base, o.path)).send().and_then(|r| r.error_for_status()).map_err(|e| {
        crate::api::log(&format!("update: {}", e));
        "Couldn't reach Backline's site".to_string()
    })?;
    let part = apk().with_extension("part");
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut sha = ring::digest::Context::new(&ring::digest::SHA256);
    let (mut got, mut buf) = (0u64, vec![0u8; 1 << 16]);
    loop {
        let n = r.read(&mut buf).map_err(|e| {
            crate::api::log(&format!("update: {}", e));
            "The download stopped".to_string()
        })?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if o.size > 0 {
            pct.store((got * 100 / o.size).min(100) as u32, Ordering::Relaxed);
        }
    }
    drop(out);
    let hex: String = sha.finish().as_ref().iter().map(|b| format!("{:02x}", b)).collect();
    if (o.size > 0 && got != o.size) || (!o.sha256.is_empty() && hex != o.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err("It didn't come through whole".to_string());
    }
    std::fs::rename(&part, apk()).map_err(|e| e.to_string())?;
    crate::api::log(&format!("update: version {} downloaded ({} bytes)", o.version, got));
    Ok(())
}

/// A link's part (a query's value) with what would break it written out as %XX.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn escaped(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

impl App {
    /// At start: a download left from before cleared away, and the site looked at when it's time.
    pub(crate) fn update_start(&mut self) {
        let _ = std::fs::remove_file(apk());
        let _ = std::fs::remove_file(apk().with_extension("part"));
        if due() {
            self.update_look(false);
        }
    }

    /// Back in the app: Android's OK to install apps given meanwhile (the installer opens now), or time to look again
    /// (the app can stay open for days).
    pub(crate) fn update_back(&mut self) {
        #[cfg(target_os = "android")]
        if self.upd.step == Step::Allowing && crate::bridge::install_allowed() {
            self.update_install();
            return;
        }
        if !self.upd.looking && due() {
            self.update_look(false);
        }
    }

    /// Look at the site (`asked`: from Settings, which then says what it found).
    pub(crate) fn update_look(&mut self, asked: bool) {
        if self.upd.looking {
            return;
        }
        self.upd.looking = true;
        if asked {
            self.upd.said.clear();
        }
        self.spawn(move || Msg::UpdateLooked(look(), asked));
    }

    pub(crate) fn update_looked(&mut self, r: Result<Option<Offer>, String>, asked: bool) {
        self.upd.looking = false;
        // (a test copy's made-up offer stays)
        if self.upd.test {
            return;
        }
        match r {
            Ok(offer) => {
                if offer != self.upd.kept.offer {
                    self.upd.kept.offer = offer;
                    self.upd.got = false;
                    self.upd.save();
                }
                if asked {
                    self.upd.said = if self.upd.ready() { String::new() } else { "This is the newest version.".to_string() };
                }
            }
            Err(e) => {
                crate::api::log(&format!("update: couldn't look ({})", e));
                if asked {
                    self.upd.said = format!("Couldn't look: {}", e);
                }
            }
        }
    }

    /// UPDATE: Android downloads it (once) and opens its installer; an iPhone hands it to SideStore.
    pub(crate) fn update_go(&mut self) {
        let Some(o) = self.upd.kept.offer.clone() else { return };
        #[cfg(target_os = "android")]
        {
            if self.upd.got && apk().exists() {
                self.update_install();
            } else if self.upd.step != Step::Getting {
                self.upd.step = Step::Getting;
                self.upd.pct.store(0, Ordering::Relaxed);
                let pct = self.upd.pct.clone();
                self.spawn(move || Msg::UpdateGot(download(o, pct)));
            }
        }
        #[cfg(target_os = "ios")]
        {
            let (base, _) = base();
            let link = format!("sidestore://install?url={}", escaped(&format!("{}/{}", base, o.path)));
            if !crate::ios::open_url(&link, true) {
                crate::ios::open_url(&format!("{}/", SITE), false);
                self.set_note("Get the new version from the download page, then install it with SideStore");
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = o;
            self.set_note("The phone gets the new version here");
        }
    }

    pub(crate) fn update_got(&mut self, r: Result<(), String>) {
        match r {
            Ok(()) => {
                self.upd.got = true;
                self.update_install();
            }
            Err(e) => {
                crate::api::log(&format!("update: couldn't get it ({})", e));
                self.upd.step = Step::Failed(e);
            }
        }
    }

    /// The download to Android's installer (or first to Android's settings, for your OK).
    fn update_install(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.upd.step = match crate::bridge::install_update() {
                2 => Step::Installing,
                1 => Step::Allowing,
                _ => Step::Failed("Android's installer didn't open".to_string()),
            };
        }
        #[cfg(not(target_os = "android"))]
        {
            self.upd.step = Step::Idle;
        }
    }

    /// LATER: put away till tomorrow (Settings still has it).
    fn update_later(&mut self) {
        self.upd.kept.later = now_secs();
        if self.upd.step != Step::Getting {
            self.upd.step = Step::Idle;
        }
        self.upd.save();
    }

    /// The offer shows along the top: a newer version, not put off today (or on its way already).
    fn update_shown(&self) -> bool {
        self.upd.ready() && (self.upd.step != Step::Idle || now_secs().saturating_sub(self.upd.kept.later) > 20 * 3600)
    }

    /// What the offer says now: its title, the words under it, and its keys (none while it downloads).
    fn update_words(&self) -> (&'static str, String, &'static [&'static str]) {
        const KEYS: &[&str] = &["UPDATE", "LATER"];
        let size = self.upd.kept.offer.as_ref().map(|o| fmt_size(o.size)).unwrap_or_default();
        match &self.upd.step {
            Step::Getting => ("GETTING THE NEW VERSION", format!("{}% of {}. You can keep using the app.", self.upd.pct.load(Ordering::Relaxed), size), &[]),
            Step::Allowing => ("ONE MORE STEP", "Android asks first: turn on Allow from this source, then come back here.".to_string(), KEYS),
            Step::Installing => (
                "A NEW VERSION IS READY",
                "Tap Update on Android's screen. If Play Protect asks, tap More details, then Install without scanning. Closed it? Tap UPDATE here again.".to_string(),
                KEYS,
            ),
            Step::Failed(e) => ("COULDN'T GET THE NEW VERSION", format!("{}. Check your connection, then try again.", e), &["TRY AGAIN", "LATER"]),
            Step::Idle => (
                "A NEW VERSION IS READY",
                if cfg!(target_os = "ios") {
                    "Tap UPDATE and SideStore installs it. Your songs, loops and settings stay.".to_string()
                } else {
                    format!("Tap UPDATE, then Update when Android asks ({}). Your songs, loops and settings stay.", size)
                },
                KEYS,
            ),
        }
    }

    /// The offer, along the top of `r` when there is one: returns how tall it is (0: none).
    pub(crate) fn update_banner(&mut self, ui: &mut egui::Ui, r: Rect) -> f32 {
        if !self.update_shown() {
            return 0.0;
        }
        if std::mem::take(&mut self.upd.go_soon) {
            self.update_go();
        }
        let (title, words, keys) = self.update_words();
        let inner_w = r.width() - 32.0;
        let lines = wrap(&words, 1.3, inner_w - 8.0);
        let bar = self.upd.step == Step::Getting;
        // (the frame's top and foot, the title, each line, the bar, the keys: as the rows below lay them out)
        let h = 14.0 + 26.0 + lines.len() as f32 * 22.0 + if bar { 20.0 } else { 0.0 } + if keys.is_empty() { 0.0 } else { 44.0 } + 16.0;
        let fr = Rect::from_min_size(r.min, Vec2::new(r.width(), h));
        studio::frame(ui.painter(), fr, "Update");
        let inner = fr.shrink2(Vec2::new(16.0, 14.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(Align::Min)));
        c.set_clip_rect(inner.expand(2.0));
        c.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        let (tr, _) = c.allocate_exact_size(Vec2::new(c.available_width(), 22.0), Sense::hover());
        studio::px(c.painter(), tr.left_center(), egui::Align2::LEFT_CENTER, title, 13.0, studio::ink());
        crate::mine::hint(&mut c, &words);
        if bar {
            let (br, _) = c.allocate_exact_size(Vec2::new(c.available_width(), 16.0), Sense::hover());
            let br = br.shrink2(Vec2::new(2.0, 3.0));
            let f = self.upd.pct.load(Ordering::Relaxed) as f32 / 100.0;
            c.painter().rect_filled(br, 0.0, studio::scr());
            c.painter().rect_filled(Rect::from_min_size(br.min, Vec2::new(br.width() * f, br.height())), 0.0, studio::ink());
            c.painter().rect_stroke(br, 0.0, Stroke::new(1.0_f32, studio::RIM));
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        if !keys.is_empty() {
            c.add_space(4.0);
            let items: Vec<(&str, bool)> = keys.iter().enumerate().map(|(i, k)| (*k, i == 0)).collect();
            match word_keys(&mut c, "update_keys", &items) {
                Some(0) => self.update_go(),
                Some(_) => self.update_later(),
                None => {}
            }
        }
        h + 12.0
    }

    /// Settings > UPDATES: this version's day, a newer one to get, or a look for one.
    pub(crate) fn update_settings(&mut self, ui: &mut egui::Ui) {
        section_header(ui, "UPDATES");
        if own() == 0 && !base().1 && !self.upd.test {
            crate::mine::hint(ui, "A test copy: it doesn't look for new versions.");
            return;
        }
        if let Some(d) = built() {
            crate::mine::hint(ui, &format!("This version is from {}.", d));
        }
        if self.upd.ready() {
            crate::mine::hint(ui, "A new version is ready. Your songs, loops and settings stay.");
            if self.upd.step == Step::Getting {
                crate::mine::hint(ui, &format!("Getting it: {}%", self.upd.pct.load(Ordering::Relaxed)));
            } else if retro_btn(ui, "UPDATE", true).clicked() {
                self.update_go();
            }
        } else {
            if retro_btn(ui, if self.upd.looking { "LOOKING..." } else { "LOOK FOR A NEW VERSION" }, false).clicked() {
                self.update_look(true);
            }
            if !self.upd.said.is_empty() {
                crate::mine::hint(ui, &self.upd.said.clone());
            }
        }
    }

    /// (a test copy on the PC or an iPhone simulator, PHONE_UPDATE=<version>[,getting|allowing|installing|failed|go]: a
    /// newer version offered; go: UPDATE pressed)
    #[cfg(not(target_os = "android"))]
    pub(crate) fn update_hook(&mut self, v: &str) {
        let mut it = v.split(',');
        let version = it.next().and_then(|n| n.parse().ok()).unwrap_or(own() + 1);
        self.upd.test = true;
        self.upd.kept = Kept { offer: Some(Offer { version, path: format!("builds/0/{}", FILE), sha256: String::new(), size: 24_626_329 }), later: 0 };
        self.upd.step = match it.next() {
            Some("getting") => {
                self.upd.pct.store(45, Ordering::Relaxed);
                Step::Getting
            }
            Some("allowing") => Step::Allowing,
            Some("installing") => Step::Installing,
            Some("failed") => Step::Failed("The download stopped".to_string()),
            Some("go") => {
                self.upd.go_soon = true;
                Step::Idle
            }
            _ => Step::Idle,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_inside_links_are_escaped() {
        assert_eq!(escaped("https://a.io/b/c.ipa?x=1"), "https%3A%2F%2Fa.io%2Fb%2Fc.ipa%3Fx%3D1");
    }
}
