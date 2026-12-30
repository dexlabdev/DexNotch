use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::{data_dir, safe_write};
use crate::pomo::today_yyyymmdd;

#[derive(Debug, Clone)]
pub struct TaskItem {
    pub id: u64,
    pub title: String,
    pub date: String, // "" = today, "daily", or "YYYY-MM-DD"
    pub time: String, // "" or "HH:MM"
    pub done: bool,
    pub snooze_until: Option<Instant>,
    pub notified_start: bool,
    pub notified_end: bool,
}

pub struct TodoStore {
    pub tasks: Vec<TaskItem>,
    pub next_id: u64,
    pub today_key: String,
    pub done_week: [u32; 7], // Sun..Sat or Mon..Sun rolling 7 days
    pub active_alert: Option<(u64, String, String)>, // (id, heading, title)
    pub alert_until: Option<Instant>,
}

impl TodoStore {
    pub fn load() -> Self {
        let mut store = Self {
            tasks: Vec::new(),
            next_id: 1,
            today_key: today_yyyymmdd(),
            done_week: [0; 7],
            active_alert: None,
            alert_until: None,
        };
        let path = data_dir().join("tasks.txt");
        if let Ok(content) = std::fs::read_to_string(&path) {
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#day\t") {
                    if rest.trim() != store.today_key {
                        // Roll over: daily tasks uncheck, old done non-daily tasks kept or archived
                    }
                    continue;
                }
                if let Some(rest) = line.strip_prefix("#week\t") {
                    for (i, tok) in rest.split(',').enumerate() {
                        if i < 7 {
                            store.done_week[i] = tok.trim().parse().unwrap_or(0);
                        }
                    }
                    continue;
                }
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 4 {
                    let done = parts[0] == "1";
                    let date = parts[1].to_string();
                    let time = parts[2].to_string();
                    let title = parts[3..].join(" ");
                    let id = store.next_id;
                    store.next_id += 1;
                    store.tasks.push(TaskItem {
                        id,
                        title,
                        date,
                        time,
                        done,
                        snooze_until: None,
                        notified_start: false,
                        notified_end: false,
                    });
                }
            }
        }
        store
    }

    pub fn save(&self) {
        let mut out = format!("#day\t{}\n", self.today_key);
        let wk: Vec<String> = self.done_week.iter().map(|v| v.to_string()).collect();
        out.push_str(&format!("#week\t{}\n", wk.join(",")));
        for t in &self.tasks {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                if t.done { 1 } else { 0 },
                t.date.replace('\t', " "),
                t.time.replace('\t', " "),
                t.title.replace(['\t', '\n', '\r'], " ")
            ));
        }
        let _ = safe_write(&data_dir().join("tasks.txt"), out.as_bytes());
    }

    pub fn add_task(&mut self, title: String, date: String, time: String) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.tasks.push(TaskItem {
            id,
            title: title.trim().to_string(),
            date: date.trim().to_string(),
            time: time.trim().to_string(),
            done: false,
            snooze_until: None,
            notified_start: false,
            notified_end: false,
        });
        self.save();
        id
    }

    pub fn toggle_done(&mut self, id: u64) {
        if let Some(t) = self.tasks.iter_mut().find(|x| x.id == id) {
            t.done = !t.done;
            let dow = local_dow();
            if t.done {
                self.done_week[dow] = self.done_week[dow].saturating_add(1);
            } else {
                self.done_week[dow] = self.done_week[dow].saturating_sub(1);
            }
            self.save();
        }
    }

    pub fn remove_task(&mut self, id: u64) {
        self.tasks.retain(|x| x.id != id);
        self.save();
    }

    pub fn move_task(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx < self.tasks.len() && to_idx < self.tasks.len() && from_idx != to_idx {
            let item = self.tasks.remove(from_idx);
            self.tasks.insert(to_idx, item);
            self.save();
        }
    }

    pub fn snooze_active(&mut self, mins: i32) {
        if let Some((id, _, _)) = self.active_alert.take() {
            if let Some(t) = self.tasks.iter_mut().find(|x| x.id == id) {
                t.snooze_until = Some(Instant::now() + Duration::from_secs((mins.max(1) as u64) * 60));
            }
        }
        self.alert_until = None;
    }

    pub fn today_tasks(&self) -> Vec<&TaskItem> {
        let today_dash = today_yyyy_mm_dd();
        self.tasks
            .iter()
            .filter(|t| t.date.is_empty() || t.date == "daily" || t.date == today_dash)
            .collect()
    }

    pub fn done_today_count(&self) -> usize {
        self.today_tasks().iter().filter(|t| t.done).count()
    }

    pub fn pending_today_count(&self) -> usize {
        self.today_tasks().iter().filter(|t| !t.done).count()
    }

    pub fn tick_reminders(&mut self, remind_start: bool) -> Option<String> {
        let day = today_yyyymmdd();
        if day != self.today_key {
            self.today_key = day;
            for t in &mut self.tasks {
                if t.date == "daily" {
                    t.done = false;
                }
                t.notified_start = false;
                t.notified_end = false;
            }
            self.save();
        }

        if let Some(until) = self.alert_until {
            if Instant::now() >= until {
                self.active_alert = None;
                self.alert_until = None;
            }
        }

        if !remind_start {
            return None;
        }
        let st = unsafe { GetLocalTime() };
        let hhmm = format!("{:02}:{:02}", st.wHour, st.wMinute);
        let today_dash = today_yyyy_mm_dd();

        for t in &mut self.tasks {
            if t.done || t.time.is_empty() {
                continue;
            }
            if !(t.date.is_empty() || t.date == "daily" || t.date == today_dash) {
                continue;
            }
            if let Some(snz) = t.snooze_until {
                if Instant::now() >= snz {
                    t.snooze_until = None;
                    let msg = format!("Reminder: {}", t.title);
                    self.active_alert = Some((t.id, "Task Time!".into(), t.title.clone()));
                    self.alert_until = Some(Instant::now() + Duration::from_secs(12));
                    return Some(msg);
                }
                continue;
            }
            if !t.notified_start && t.time == hhmm {
                t.notified_start = true;
                let msg = format!("Task Time: {}", t.title);
                self.active_alert = Some((t.id, "Task Time!".into(), t.title.clone()));
                self.alert_until = Some(Instant::now() + Duration::from_secs(12));
                return Some(msg);
            }
        }
        None
    }
}

pub fn today_yyyy_mm_dd() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
}

pub fn local_dow() -> usize {
    let st = unsafe { GetLocalTime() };
    (st.wDayOfWeek as usize).min(6)
}
