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

    pub fn has_any(&self) -> bool {
        !self.lines.is_empty() || !self.plain.is_empty()
    }
}

pub fn normalize_track_artist(title: &str, artist: &str) -> (String, String) {
    let mut clean_artist = artist.trim().to_string();
    for suffix in [" - Topic", " – Topic", " VEVO", "VEVO", " Official"] {
        if let Some(stripped) = clean_artist.strip_suffix(suffix) {
            clean_artist = stripped.trim().to_string();
        }
    }

    let mut clean_title = title.trim().to_string();
    if clean_artist.is_empty() {
        if let Some((left, right)) = clean_title.split_once(" - ") {
            if !left.trim().is_empty() && !right.trim().is_empty() {
                clean_artist = left.trim().to_string();
                clean_title = right.trim().to_string();
            }
        }
    }

    fn strip_brackets(mut s: String, open: char, close: char) -> String {
        loop {
            let Some(start) = s.find(open) else { break };
            let Some(rel_end) = s[start..].find(close) else { break };
            let inner = s[start + 1..start + rel_end].to_ascii_lowercase();
            let noisy = inner.contains("official")
                || inner.contains("lyric")
                || inner.contains("video")
                || inner.contains("audio")
                || inner.contains("visualizer")
                || inner.contains("feat")
                || inner.contains("ft.")
                || inner.contains("remaster")
                || inner.contains("hd")
                || inner.contains("4k")
                || inner.contains("explicit")
                || inner.contains("clean")
                || inner.contains("topic");
            if noisy {
                s.replace_range(start..start + rel_end + 1, " ");
            } else {
                break;
            }
        }
        s
    }

    clean_title = strip_brackets(clean_title, '(', ')');
    clean_title = strip_brackets(clean_title, '[', ']');
    for sep in [" - Official", " – Official", " | ", " // "] {
        if let Some((head, _)) = clean_title.split_once(sep) {
            clean_title = head.trim().to_string();
        }
    }
    let clean_title = clean_title.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean_artist = clean_artist
        .split([',', '&', '×'])
        .next()
        .unwrap_or(&clean_artist)
        .trim()
        .to_string();
    (clean_title, clean_artist)
}

fn fetch_lrclib_best(
    clean_title: &str,
    clean_artist: &str,
    dur_ms: i64,
) -> Result<(Vec<LyricLine>, Vec<String>), String> {
    let mut urls = Vec::new();
    let q_t = url_encode(clean_title);
    let q_a = url_encode(clean_artist);
    if !clean_artist.is_empty() {
        urls.push(format!(
            "https://lrclib.net/api/search?track_name={}&artist_name={}",
            q_t, q_a
        ));
        urls.push(format!(
            "https://lrclib.net/api/search?q={}",
            url_encode(&format!("{} {}", clean_title, clean_artist))
        ));
    }
    urls.push(format!("https://lrclib.net/api/search?track_name={}", q_t));

    let target_sec = if dur_ms > 0 { Some(dur_ms as f64 / 1000.0) } else { None };
    let artist_low = clean_artist.to_ascii_lowercase();
    let mut best_plain: Vec<String> = Vec::new();
    let mut any_network_ok = false;
    let mut last_err = String::from("Lyrics not available");

    for url in urls {
        match http_get(&url, &[]) {
            Ok((200, body)) => {
                any_network_ok = true;
                if let Ok(val) = json::parse(&body) {
                    if let Some(arr) = val.as_array() {
                        let mut best_synced: Option<(i32, Vec<LyricLine>, Vec<String>)> = None;
                        for item in arr {
                            let synced_str = item.get_str("syncedLyrics").unwrap_or("").trim();
                            let plain_str = item.get_str("plainLyrics").unwrap_or("").trim();
                            let p_vec: Vec<String> = plain_str
                                .lines()
                                .map(|l| l.trim().to_string())
                                .filter(|l| !l.is_empty())
                                .collect();
                            if best_plain.is_empty() && !p_vec.is_empty() {
                                best_plain = p_vec.clone();
                            }
                            if synced_str.is_empty() {
                                continue;
                            }
                            let parsed = parse_lrc(synced_str);
                            if parsed.is_empty() {
                                continue;
                            }
                            let mut score = 10_000;
                            if !artist_low.is_empty() {
                                let ia = item.get_str("artistName").unwrap_or("").to_ascii_lowercase();
                                if ia == artist_low {
                                    score += 600;
                                } else if ia.contains(&artist_low) || artist_low.contains(&ia) {
                                    score += 250;
                                }
                            }
                            if let Some(t_sec) = target_sec {
                                if let Some(d) = item.get("duration").and_then(|v| v.as_f64()) {
                                    let diff = (d - t_sec).abs();
                                    score -= (diff * 20.0) as i32;
                                }
                            }
                            if best_synced.as_ref().map(|b| score > b.0).unwrap_or(true) {
                                best_synced = Some((score, parsed, p_vec));
                            }
                        }
                        if let Some((_, lines, p_vec)) = best_synced {
                            return Ok((lines, p_vec));
                        }
                    }
                }
            }
            Ok((code, _)) => {
                last_err = format!("Lyrics server ({})", code);
            }
            Err(e) => {
                last_err = e;
            }
        }
    }

    if !best_plain.is_empty() {
        let total_ms = if dur_ms > 20_000 { dur_ms - 8_000 } else { 180_000 };
        let n = best_plain.len().max(1) as i64;
        let syn: Vec<LyricLine> = best_plain
            .iter()
            .enumerate()
            .map(|(i, text)| LyricLine {
                time_ms: 4_000 + (i as i64 * total_ms) / n,
                text: text.clone(),
            })
            .collect();
        return Ok((syn, best_plain));
    }

    Err(if any_network_ok {
        "Lyrics not available".to_string()
    } else {
        last_err
    })
}

pub fn request_lyrics(state: Arc<Mutex<LyricsState>>, title: String, artist: String) {
    request_lyrics_with_dur(state, title, artist, 0);
}

pub fn request_lyrics_with_dur(
    state: Arc<Mutex<LyricsState>>,
    title: String,
    artist: String,
    dur_ms: i64,
) {
    static RETRY_GATE: std::sync::Mutex<Option<(String, std::time::Instant, u8)>> =
        std::sync::Mutex::new(None);

    let key = format!("{}|{}", title, artist);
    if title.trim().is_empty() {
        if let Ok(mut st) = state.lock() {
            *st = LyricsState::default();
        }
        return;
    }

    let (should_fetch, prev_attempts) = {
        let Ok(mut st) = state.lock() else { return };
        if st.key == key {
            if st.loading || st.has_any() {
                return;
            }
            // Retry transiently failed fetches after 3.5s (up to 4 retries) instead of locking forever.
            if let Ok(rg) = RETRY_GATE.lock() {
                if let Some((rk, at, att)) = rg.as_ref() {
                    if rk == &key && (*att >= 4 || at.elapsed() < std::time::Duration::from_secs(3)) {
                        return;
                    }
                    (true, att + 1)
                } else {
                    (true, 1)
                }
            } else {
                return;
            }
        } else {
            st.key = key.clone();
            st.loading = true;
            st.error = None;
            st.lines.clear();
            st.plain.clear();
            (true, 0)
        }
    };
    if !should_fetch {
        return;
    }
    if let Ok(mut rg) = RETRY_GATE.lock() {
        *rg = Some((key.clone(), std::time::Instant::now(), prev_attempts));
    }
    if let Ok(mut st) = state.lock() {
        if st.key == key {
            st.loading = true;
            st.error = None;
        }
    }

    std::thread::spawn(move || {
        let (clean_t, clean_a) = normalize_track_artist(&title, &artist);
        let search_t = if clean_t.is_empty() { title.trim().to_string() } else { clean_t };
        let res = fetch_lrclib_best(&search_t, &clean_a, dur_ms);
        let (lines, plain, err) = match res {
            Ok((l, p)) => (l, p, None),
            Err(e) => (Vec::new(), Vec::new(), Some(e)),
        };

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

    #[test]
    fn normalizes_noisy_track_and_artist() {
        let (t, a) = normalize_track_artist("Hurts So Good (Official Video)", "Astrid S - Topic");
        assert_eq!(t, "Hurts So Good");
        assert_eq!(a, "Astrid S");

        let (t2, a2) = normalize_track_artist("Astrid S - Hurts So Good [Lyrics]", "");
        assert_eq!(t2, "Hurts So Good");
        assert_eq!(a2, "Astrid S");
    }

    #[test]
    fn handles_intro_and_synced_line_lookup() {
        let mut st = LyricsState::default();
        st.lines = parse_lrc("[00:10.68] You're fighting me off like a firefighter\n[00:14.20] So tell me why you still get burned\n");
        assert!(st.current_line(4_000, 0).is_none());
        assert_eq!(
            st.current_line(11_000, 0),
            Some((0, "You're fighting me off like a firefighter"))
        );
        assert_eq!(
            st.current_line(14_200, 0),
            Some((1, "So tell me why you still get burned"))
        );
    }
}
