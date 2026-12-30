use std::sync::{Arc, Mutex};
use crate::json;
use crate::system::http_get;

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_ms: i64,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct LyricsState {
    pub key: String,
    pub loading: bool,
    pub error: Option<String>,
    pub lines: Vec<LyricLine>,
    pub plain: Vec<String>,
}

impl LyricsState {
    pub fn current_line(&self, pos_ms: i64, earlier_ms: i32) -> Option<(usize, &str)> {
        if self.lines.is_empty() {
            return None;
        }
        let adj = pos_ms + earlier_ms as i64;
        let mut idx = None;
        for (i, line) in self.lines.iter().enumerate() {
            if line.time_ms <= adj {
                idx = Some(i);
            } else {
                break;
            }
        }
        idx.map(|i| (i, self.lines[i].text.as_str()))
    }
}

pub fn request_lyrics(state: Arc<Mutex<LyricsState>>, title: String, artist: String) {
    let key = format!("{}|{}", title, artist);
    if title.trim().is_empty() {
        if let Ok(mut st) = state.lock() {
            *st = LyricsState::default();
        }
        return;
    }
    {
        let Ok(mut st) = state.lock() else { return };
        if st.key == key {
            return;
        }
        st.key = key.clone();
        st.loading = true;
        st.error = None;
        st.lines.clear();
        st.plain.clear();
    }

    std::thread::spawn(move || {
        let q_title = url_encode(&title);
        let q_artist = url_encode(&artist);
        let url = format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            q_title, q_artist
        );

        let res = http_get(&url, &[]);
        let mut lines = Vec::new();
        let mut plain = Vec::new();
        let mut err = None;

        match res {
            Ok((200, body)) => match json::parse(&body) {
                Ok(val) => {
                    if let Some(arr) = val.as_array() {
                        // Prefer item with syncedLyrics
                        let chosen = arr
                            .iter()
                            .find(|item| {
                                item.get_str("syncedLyrics")
                                    .map(|s| !s.trim().is_empty())
                                    .unwrap_or(false)
                            })
                            .or_else(|| arr.first());

                        if let Some(item) = chosen {
                            if let Some(synced) = item.get_str("syncedLyrics") {
                                lines = parse_lrc(synced);
                            }
                            if let Some(p) = item.get_str("plainLyrics") {
                                plain = p
                                    .lines()
                                    .map(|l| l.trim().to_string())
                                    .filter(|l| !l.is_empty())
                                    .collect();
                            }
                        }
                        if lines.is_empty() && plain.is_empty() {
                            err = Some("Lyrics not available".into());
                        }
                    } else {
                        err = Some("Lyrics not available".into());
                    }
                }
                Err(_) => err = Some("Lyrics are unavailable right now".into()),
            },
            Ok(_) => err = Some("Lyrics are unavailable right now".into()),
            Err(_) => err = Some("No internet access".into()),
        }

        if let Ok(mut st) = state.lock() {
            if st.key == key {
                st.loading = false;
                st.lines = lines;
                st.plain = plain;
                st.error = err;
            }
        }
    });
}

pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            if let Some(end) = rest.find(']') {
                let tag = &rest[1..end];
                if let Some(ms) = parse_lrc_time(tag) {
                    timestamps.push(ms);
                }
                rest = rest[end + 1..].trim_start();
            } else {
                break;
            }
        }
        if timestamps.is_empty() {
            continue;
        }
        let text = rest.trim().to_string();
        for t in timestamps {
            out.push(LyricLine {
                time_ms: t,
                text: if text.is_empty() { "♪".into() } else { text.clone() },
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn parse_lrc_time(tag: &str) -> Option<i64> {
    let (mm, ss_part) = tag.split_once(':')?;
    let mins: i64 = mm.trim().parse().ok()?;
    let (sec_str, frac_str) = match ss_part.split_once('.') {
        Some((s, f)) => (s, f),
        None => (ss_part, "0"),
    };
    let secs: i64 = sec_str.trim().parse().ok()?;
    let frac_ms: i64 = match frac_str.len() {
        0 => 0,
        1 => frac_str.parse::<i64>().ok()? * 100,
        2 => frac_str.parse::<i64>().ok()? * 10,
        _ => frac_str[..3].parse::<i64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1000 + frac_ms)
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_timestamps() {
        let sample = "[00:12.50]First line\n[01:02.00][01:30.00]Chorus\n";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time_ms, 12_500);
        assert_eq!(lines[0].text, "First line");
        assert_eq!(lines[1].time_ms, 62_000);
        assert_eq!(lines[2].time_ms, 90_000);
    }
}
