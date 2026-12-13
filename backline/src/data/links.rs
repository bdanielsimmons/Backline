//! Links without their trackers (the owner: none, anywhere): what a pasted, opened, copied or kept link carries to
//! say who shared it and from where is dropped, what the page needs to show the right thing stays.

/// Sites whose links never need what follows `?`: all of it goes (a post, a track, a playlist).
const BARE: [&str; 8] = ["instagram.com", "tiktok.com", "open.spotify.com", "soundcloud.com", "x.com", "twitter.com", "threads.net", "tidal.com"];

/// What a link to these sites keeps (the rest is trackers): YouTube which video, list and moment; Facebook which video,
/// post or photo; Apple Music which song of an album.
const KEEP: [(&str, &[&str]); 5] = [
    ("youtube.com", &["v", "list", "t", "start", "index"]),
    ("youtu.be", &["list", "t", "start", "index"]),
    ("facebook.com", &["v", "story_fbid", "id", "fbid", "set"]),
    ("fb.watch", &[]),
    ("music.apple.com", &["i"]),
];

/// Trackers any site's link may carry (beside every `utm_...`).
const TRACKERS: [&str; 34] = [
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "li_fat_id", "igsh", "igshid",
    "mibextid", "rdid", "share_url", "sfnsn", "si", "mc_cid", "mc_eid", "_hsenc", "_hsmi", "mkt_tok", "srsltid", "ref_src", "ref_url",
    "oly_enc_id", "oly_anon_id", "vero_id", "_openstat", "__cft__", "__tn__", "_rdr", "s_cid",
];

/// The site a link is on, lowercase, without "www." or "m." (None: not a web link).
fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let host = host.rsplit('@').next().unwrap_or(&host).split(':').next().unwrap_or("").to_string();
    Some(host.trim_start_matches("www.").trim_start_matches("m.").to_string())
}

/// Whether `host` is `site` or one of its own (music.youtube.com is youtube.com's).
fn on(host: &str, site: &str) -> bool {
    host == site || host.ends_with(&format!(".{}", site))
}

/// A link without its trackers; anything that isn't a web link stays as it is. What follows `#` stays (it never leaves
/// your computer: a moment in a SoundCloud track, a place on a page).
pub fn untrack(url: &str) -> String {
    let url = url.trim();
    let Some(host) = host_of(url) else { return url.to_string() };
    let (head, hash) = match url.find('#') {
        Some(i) => url.split_at(i),
        None => (url, ""),
    };
    let Some((base, query)) = head.split_once('?') else { return url.to_string() };
    let keep: Vec<&str> = if BARE.iter().any(|s| on(&host, s)) {
        Vec::new()
    } else if let Some((_, names)) = KEEP.iter().find(|(s, _)| on(&host, s)) {
        query.split('&').filter(|kv| names.contains(&kv.split('=').next().unwrap_or(""))).collect()
    } else {
        query
            .split('&')
            .filter(|kv| {
                // (a name may end in "[0]")
                let name = kv.split(['=', '[']).next().unwrap_or("").to_ascii_lowercase();
                !kv.is_empty() && !name.starts_with("utm_") && !TRACKERS.contains(&name.as_str())
            })
            .collect()
    };
    if keep.is_empty() {
        format!("{}{}", base, hash)
    } else {
        format!("{}?{}{}", base, keep.join("&"), hash)
    }
}

/// Text with every web link in it untracked (what's pasted into any box).
pub fn untrack_text(text: &str) -> String {
    if !text.contains("http") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.starts_with("http://") || word.starts_with("https://") {
            // (a link ends before what closes the sentence it's in)
            let end = word.trim_end_matches(['.', ',', ';', ':', ')', ']', '>', '"', '\'']).len();
            out.push_str(&untrack(&word[..end]));
            out.push_str(&word[end..]);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_whitespace() || c == '(' || c == '<' || c == '[' {
            flush(&mut word, &mut out);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::{untrack, untrack_text};

    #[test]
    fn links_lose_their_trackers_and_keep_what_they_need() {
        // the share links of each site
        assert_eq!(untrack("https://www.facebook.com/share/v/1FGwa3JV5K/?mibextid=wwXIfr&rdid=abc"), "https://www.facebook.com/share/v/1FGwa3JV5K/");
        assert_eq!(untrack("https://m.facebook.com/watch/?v=943540425459705&_rdr"), "https://m.facebook.com/watch/?v=943540425459705");
        assert_eq!(
            untrack("https://www.facebook.com/permalink.php?story_fbid=123&id=456&__cft__[0]=AZX&__tn__=-R"),
            "https://www.facebook.com/permalink.php?story_fbid=123&id=456"
        );
        assert_eq!(untrack("https://www.instagram.com/reel/Chunk8-jurw/?igsh=MWQ1ZGUxMzBkMA=="), "https://www.instagram.com/reel/Chunk8-jurw/");
        assert_eq!(untrack("https://www.tiktok.com/@a/video/74123?is_from_webapp=1&sender_device=pc"), "https://www.tiktok.com/@a/video/74123");
        assert_eq!(untrack("https://youtu.be/dQw4w9WgXcQ?si=abc&t=42"), "https://youtu.be/dQw4w9WgXcQ?t=42");
        assert_eq!(
            untrack("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLx&pp=iAQB&si=zz&feature=shared"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLx"
        );
        assert_eq!(untrack("https://music.youtube.com/watch?v=abc&si=q"), "https://music.youtube.com/watch?v=abc");
        assert_eq!(
            untrack("https://soundcloud.com/a/b?si=1f2e&utm_source=clipboard&utm_medium=text&utm_campaign=social_sharing#t=1:02"),
            "https://soundcloud.com/a/b#t=1:02"
        );
        assert_eq!(untrack("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC?si=a1b2"), "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC");
        assert_eq!(untrack("https://x.com/someone/status/1?s=20&t=abc"), "https://x.com/someone/status/1");
        assert_eq!(untrack("https://music.apple.com/us/album/kind-of-blue/268443092?i=268443097&ls=1"), "https://music.apple.com/us/album/kind-of-blue/268443092?i=268443097");
        assert_eq!(untrack("https://example.com/p?__cft__[0]=AZ&n=1"), "https://example.com/p?n=1");
        // any other site: its own words stay, only trackers go
        assert_eq!(
            untrack("https://example.com/page?id=5&utm_source=news&fbclid=IwAR0x&q=jazz"),
            "https://example.com/page?id=5&q=jazz"
        );
        assert_eq!(untrack("https://example.com/a?utm_medium=x"), "https://example.com/a");
        assert_eq!(untrack("https://example.com/a?b=1"), "https://example.com/a?b=1");
        // not web links: as they are
        for same in ["reel guitar", "spotify:playlist:37i9", "", "notes?x=1"] {
            assert_eq!(untrack(same), same);
        }
    }

    #[test]
    fn pasted_text_loses_the_trackers_of_every_link_in_it() {
        assert_eq!(
            untrack_text("Misha (https://www.facebook.com/share/v/1FG/?mibextid=w) and https://youtu.be/x?si=a."),
            "Misha (https://www.facebook.com/share/v/1FG/) and https://youtu.be/x."
        );
        assert_eq!(untrack_text("no links here?si=1"), "no links here?si=1");
        assert_eq!(untrack_text("line\nhttps://example.com/?utm_source=a\n"), "line\nhttps://example.com/\n");
    }
}
