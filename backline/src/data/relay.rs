//! The relay for links shared on a phone away from home (Share > Backline): the phone drops each link, sealed with the
//! key it shares with the computer, on a free message service (ntfy.sh) under a name made from that key; the computer
//! listens there while syncing is on and adds what comes (sync.rs `Engine::relay`). The service sees only the sealed
//! text and the made-up name, and keeps a message 12 hours, so the phone sends the same links again over Wi-Fi once
//! it's home, and the computer drops the ones it already had (each shared link has its own number). Shared by the
//! computer and the phone (phone/src/lib.rs).

use std::hash::Hasher;
use std::time::Duration;

/// The longest link that goes over the relay (the service takes a message of up to 4 KB; longer ones wait for Wi-Fi).
#[allow(dead_code)]
pub const LONGEST: usize = 1500;

/// Where the relay is (a test copy: BACKLINE_RELAY, another).
pub fn base() -> String {
    let b = std::env::var("BACKLINE_RELAY").ok().filter(|s| s.starts_with("http"));
    b.unwrap_or_else(|| "https://ntfy.sh".to_string()).trim_end_matches('/').to_string()
}

/// As sync.rs's: the parts under the key, each with its length first.
#[allow(deprecated)]
fn mac(key: [u64; 2], parts: &[&[u8]]) -> u64 {
    let mut h = std::hash::SipHasher::new_with_keys(key[0], key[1]);
    for p in parts {
        h.write(&(p.len() as u64).to_le_bytes());
        h.write(p);
    }
    h.finish()
}

/// The name a phone's links go under, made from its key alone (32 hex digits).
pub fn topic(key: [u64; 2]) -> String {
    format!("{:016x}{:016x}", mac(key, &[b"relay topic", b"a"]), mac(key, &[b"relay topic", b"b"]))
}

/// Hidden or shown again (the same both ways): each 8 bytes against the key's own for this message and place.
fn hide(key: [u64; 2], nonce: &[u8], data: &mut [u8]) {
    for (i, chunk) in data.chunks_mut(8).enumerate() {
        let pad = mac(key, &[b"relay pad", nonce, &(i as u64).to_le_bytes()]).to_le_bytes();
        for (b, p) in chunk.iter_mut().zip(pad) {
            *b ^= p;
        }
    }
}

/// A shared link sealed: "1", a fresh number, the link's own number and the link hidden, and the signature (hex).
pub fn seal(key: [u64; 2], nonce: u64, id: u64, link: &str) -> String {
    let n = nonce.to_le_bytes();
    let mut body = format!("{:016x} {}", id, link).into_bytes();
    hide(key, &n, &mut body);
    let tag = mac(key, &[b"relay tag", &n, &body]);
    let hex: String = body.iter().map(|b| format!("{:02x}", b)).collect();
    format!("1{:016x}{}{:016x}", nonce, hex, tag)
}

/// The shared link's number and the link in a sealed message (None: not sealed with this key, or changed on the way).
pub fn open(key: [u64; 2], msg: &str) -> Option<(u64, String)> {
    let body = msg.trim().strip_prefix('1')?;
    if body.len() < 32 || body.len() % 2 != 0 || !body.is_ascii() {
        return None;
    }
    let nonce = u64::from_str_radix(&body[..16], 16).ok()?;
    let tag = u64::from_str_radix(&body[body.len() - 16..], 16).ok()?;
    let hex = &body[16..body.len() - 16];
    let mut data: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16)).collect::<Result<_, _>>().ok()?;
    let n = nonce.to_le_bytes();
    if mac(key, &[b"relay tag", &n, &data]) != tag {
        return None;
    }
    hide(key, &n, &mut data);
    let text = String::from_utf8(data).ok()?;
    let (id, link) = text.split_once(' ')?;
    Some((u64::from_str_radix(id, 16).ok()?, link.to_string()))
}

/// A shared link dropped on the relay for the computer: Ok once the service has it (the phone's side).
#[allow(dead_code)]
pub fn publish(key: [u64; 2], nonce: u64, id: u64, link: &str) -> Result<(), String> {
    if link.len() > LONGEST {
        return Err("too long for the relay".to_string());
    }
    let client = reqwest::blocking::Client::builder().user_agent("Backline").timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let r = client.post(format!("{}/{}", base(), topic(key))).body(seal(key, nonce, id, link)).send().map_err(|e| e.without_url().to_string())?;
    if r.status().is_success() {
        Ok(())
    } else {
        Err(format!("the relay said {}", r.status()))
    }
}

/// Where the computer listens: its phones' names, from `since` (the last message's number, or "12h": all the service
/// keeps). The answer is a line per event, kept open.
pub fn listen_url(topics: &[String], since: &str) -> String {
    format!("{}/{}/json?since={}", base(), topics.join(","), since)
}

/// One line of what the service sends: a message's number, the name it came under, and its text (None: the service
/// keeping the line open, and the like).
pub fn event(line: &str) -> Option<(String, String, String)> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v["event"] != "message" {
        return None;
    }
    Some((v["id"].as_str()?.to_string(), v["topic"].as_str()?.to_string(), v["message"].as_str()?.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_link_opens_only_with_its_key_and_unchanged() {
        let key = [0x0123_4567_89ab_cdef, 0x0fed_cba9_8765_4321];
        let link = "https://www.instagram.com/share/ExDxeBrLj";
        let m = seal(key, 77, 5, link);
        assert!(m.starts_with('1') && !m.contains("instagram"));
        assert_eq!(open(key, &m), Some((5, link.to_string())));
        // another key, or a letter changed: nothing
        assert_eq!(open([1, 2], &m), None);
        let mut bad = m.clone().into_bytes();
        bad[20] = if bad[20] == b'0' { b'1' } else { b'0' };
        assert_eq!(open(key, &String::from_utf8(bad).unwrap()), None);
        assert_eq!(open(key, "hello"), None);
        // the same link sealed again looks different (a fresh number)
        assert_ne!(seal(key, 78, 5, link), m);
        // the phone's name: 32 hex digits, the same for the same key
        let t = topic(key);
        assert_eq!((t.len(), t.chars().all(|c| c.is_ascii_hexdigit())), (32, true));
        assert_eq!(t, topic(key));
        assert_ne!(t, topic([1, 2]));
        // (pinned: the phone and the computer must agree, whatever builds them)
        assert_eq!(topic([1, 2]), "7b767cc24756ff0eb9eed8f432d0e1ea");
        assert_eq!(seal([1, 2], 3, 4, "x"), "100000000000000034d57aa1c8e26456b78f0e920d3e748b1ad4baef987d2c98b0d4c");
    }

    #[test]
    fn the_services_lines_read() {
        let m = r#"{"id":"abc","time":1,"event":"message","topic":"t1","message":"1xyz"}"#;
        assert_eq!(event(m), Some(("abc".to_string(), "t1".to_string(), "1xyz".to_string())));
        assert_eq!(event(r#"{"id":"k","time":1,"event":"keepalive","topic":"t1"}"#), None);
        assert_eq!(event("not json"), None);
        assert_eq!(listen_url(&["a".into(), "b".into()], "12h").rsplit_once('/').unwrap().1, "json?since=12h");
    }
}
