use std::sync::{Arc, Mutex};
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::{data_dir, safe_write};
use crate::system::{http_get, load_secret, save_secret};

#[derive(Debug, Clone)]
pub struct CalEvent {
    pub summary: String,
    pub date: String,       // YYYY-MM-DD
    pub time_label: String, // "All day" or "HH:MM"
    pub rrule: String,
}

#[derive(Debug, Default)]
pub struct GcalState {
    pub connected: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub events: Vec<CalEvent>,
}

impl GcalState {
    pub fn load_cached(&mut self) {
        self.connected = load_secret("calendar_url").is_some();
        let path = data_dir().join("calendar.txt");
        if let Ok(txt) = std::fs::read_to_string(&path) {
            self.events = parse_ics(&txt);
        }
    }

    pub fn events_for_date(&self, yyyy_mm_dd: &str) -> Vec<&CalEvent> {
        self.events
            .iter()
            .filter(|e| event_occurs_on(e, yyyy_mm_dd))
            .collect()
    }
}

pub fn connect_and_sync(state: Arc<Mutex<GcalState>>, url: String) {
    let trimmed = url.trim().to_string();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        || (!trimmed.contains(".ics") && !trimmed.contains("ical"))
    {
        if let Ok(mut st) = state.lock() {
            st.error = Some("That link isn't an iCal calendar. Copy the Secret address in iCal format.".into());
        }
        return;
    }
    let _ = save_secret("calendar_url", &trimmed);
    sync_now(state);
}

pub fn sync_now(state: Arc<Mutex<GcalState>>) {
    let Some(url) = load_secret("calendar_url") else {
        return;
    };
    {
        let Ok(mut st) = state.lock() else { return };
        st.loading = true;
        st.error = None;
        st.connected = true;
    }
    std::thread::spawn(move || {
        let res = http_get(&url, &[]);
        let mut parsed = Vec::new();
        let mut err = None;
        match res {
            Ok((200, body)) => {
                if body.contains("BEGIN:VCALENDAR") {
                    let _ = safe_write(&data_dir().join("calendar.txt"), body.as_bytes());
                    parsed = parse_ics(&body);
                } else {
                    err = Some("That link isn't an iCal calendar.".into());
                }
            }
            Ok((code, _)) => err = Some(format!("Calendar HTTP {}", code)),
            Err(_) => err = Some("Couldn't reach your calendar. DexNotch will try again.".into()),
        }
        if let Ok(mut st) = state.lock() {
            st.loading = false;
            if err.is_none() {
                st.events = parsed;
            }
            st.error = err;
        }
    });
}

pub fn parse_ics(raw: &str) -> Vec<CalEvent> {
    // Unfold RFC 5545 folded lines
    let unfolded = raw.replace("\r\n ", "").replace("\r\n\t", "").replace("\n ", "");
    let mut events = Vec::new();
    let mut in_event = false;
    let mut summary = String::new();
    let mut dtstart = String::new();
    let mut rrule = String::new();
    let mut cancelled = false;

    for line in unfolded.lines() {
        let line = line.trim();
        if line == "BEGIN:VEVENT" {
            in_event = true;
            summary.clear();
            dtstart.clear();
            rrule.clear();
            cancelled = false;
        } else if line == "END:VEVENT" {
            if in_event && !cancelled && !summary.is_empty() && !dtstart.is_empty() {
                if let Some((date, time_label)) = parse_ics_dt(&dtstart) {
                    events.push(CalEvent {
                        summary: unescape_ics(&summary),
                        date,
                        time_label,
                        rrule: rrule.clone(),
                    });
                }
            }
            in_event = false;
        } else if in_event {
            if let Some((key, val)) = line.split_once(':') {
                let k_base = key.split(';').next().unwrap_or(key);
                match k_base {
                    "SUMMARY" => summary = val.to_string(),
                    "DTSTART" => dtstart = val.to_string(),
                    "RRULE" => rrule = val.to_string(),
                    "STATUS" if val.eq_ignore_ascii_case("CANCELLED") => cancelled = true,
                    _ => {}
                }
            }
        }
    }
    events
}

fn unescape_ics(s: &str) -> String {
    s.replace("\\n", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

fn parse_ics_dt(v: &str) -> Option<(String, String)> {
    let clean = v.trim();
    if clean.len() < 8 {
        return None;
    }
    let y = &clean[0..4];
    let m = &clean[4..6];
    let d = &clean[6..8];
    let date = format!("{}-{}-{}", y, m, d);
    if let Some(t_pos) = clean.find('T') {
        let t = &clean[t_pos + 1..];
        if t.len() >= 4 {
            return Some((date, format!("{}:{}", &t[0..2], &t[2..4])));
        }
    }
    Some((date, "All day".into()))
}

fn event_occurs_on(ev: &CalEvent, target: &str) -> bool {
    if ev.date == target {
        return true;
    }
    if ev.rrule.is_empty() || target < ev.date.as_str() {
        return false;
    }
    // Check UNTIL if present
    for part in ev.rrule.split(';') {
        if let Some(until) = part.strip_prefix("UNTIL=") {
            if let Some((u_date, _)) = parse_ics_dt(until) {
                if target > u_date.as_str() {
                    return false;
                }
            }
        }
    }
    if ev.rrule.contains("FREQ=DAILY") {
        return true;
    }
    if ev.rrule.contains("FREQ=WEEKLY") {
        if let (Some(d1), Some(d2)) = (parse_ymd(&ev.date), parse_ymd(target)) {
            return weekday_of(d1.0, d1.1, d1.2) == weekday_of(d2.0, d2.1, d2.2);
        }
    }
    if ev.rrule.contains("FREQ=MONTHLY") {
        return ev.date.get(8..10) == target.get(8..10);
    }
    if ev.rrule.contains("FREQ=YEARLY") {
        return ev.date.get(5..10) == target.get(5..10);
    }
    false
}

fn parse_ymd(s: &str) -> Option<(i32, i32, i32)> {
    let mut it = s.split('-');
    let y = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let d = it.next()?.parse().ok()?;
    Some((y, m, d))
}

/// 0=Sun..6=Sat (Sakamoto algorithm)
pub fn weekday_of(mut y: i32, m: i32, d: i32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    if m < 3 {
        y -= 1;
    }
    (y + y / 4 - y / 100 + y / 400 + T[(m - 1).clamp(0, 11) as usize] + d) % 7
}

pub fn local_today_ymd() -> (i32, i32, i32) {
    let st = unsafe { GetLocalTime() };
    (st.wYear as i32, st.wMonth as i32, st.wDay as i32)
}
