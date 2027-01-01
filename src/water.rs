use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::{data_dir, safe_write};
use crate::pomo::today_yyyymmdd;

pub struct WaterTracker {
    pub bottle_ml: i32,
    pub goal_ml: i32,
    pub start_min: i32, // e.g. 480 (08:00)
    pub end_min: i32,   // e.g. 1020 (17:00)
    pub day: String,
    pub taken_ml: i32,
    pub in_bottle_ml: i32,
    pub hours: [i32; 24],
    pub enabled: bool,
    pub snooze_until: Option<Instant>,
    pub last_reminder_slot: i32,
    pub alert_msg: Option<(String, Instant)>,
}

impl WaterTracker {
    pub fn load() -> Self {
        let mut w = Self {
            bottle_ml: 600,
            goal_ml: 2000,
            start_min: 480,
            end_min: 1020,
            day: today_yyyymmdd(),
            taken_ml: 0,
            in_bottle_ml: 600,
            hours: [0; 24],
            enabled: true,
            snooze_until: None,
            last_reminder_slot: -1,
            alert_msg: None,
        };
        let path = data_dir().join("water.txt");
        if let Ok(txt) = std::fs::read_to_string(&path) {
            let mut file_day = String::new();
            for line in txt.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let v = v.trim();
                    match k.trim() {
                        "bottle" => if let Ok(n) = v.parse::<i32>() { w.bottle_ml = n.clamp(200, 3000); },
                        "goal" => if let Ok(n) = v.parse::<i32>() { w.goal_ml = n.clamp(500, 6000); },
                        "start" => if let Ok(n) = v.parse::<i32>() { w.start_min = n.clamp(0, 1439); },
                        "end" => if let Ok(n) = v.parse::<i32>() { w.end_min = n.clamp(0, 1439); },
                        "day" => file_day = v.to_string(),
                        "taken" => if let Ok(n) = v.parse::<i32>() { w.taken_ml = n.max(0); },
                        "inb" => if let Ok(n) = v.parse::<i32>() { w.in_bottle_ml = n.max(0); },
                        "on" => w.enabled = v == "1",
                        "hours" => {
                            for (i, tok) in v.split(',').enumerate() {
                                if i < 24 {
                                    w.hours[i] = tok.trim().parse::<i32>().unwrap_or(0);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if !file_day.is_empty() && file_day != w.day {
                w.taken_ml = 0;
                w.in_bottle_ml = w.bottle_ml;
                w.hours = [0; 24];
                w.save();
            }
        }
        w
    }

    pub fn save(&self) {
        let hrs: Vec<String> = self.hours.iter().map(|h| h.to_string()).collect();
        let out = format!(
            "bottle={}\ngoal={}\nstart={}\nend={}\nday={}\ntaken={}\ninb={}\nhours={}\non={}\n",
            self.bottle_ml,
            self.goal_ml,
            self.start_min,
            self.end_min,
            self.day,
            self.taken_ml,
            self.in_bottle_ml,
            hrs.join(","),
            if self.enabled { 1 } else { 0 }
        );
        let _ = safe_write(&data_dir().join("water.txt"), out.as_bytes());
    }

    pub fn drink(&mut self, ml: i32) {
        self.check_day();
        self.taken_ml += ml;
        self.in_bottle_ml = (self.in_bottle_ml - ml).max(0);
        let st = unsafe { GetLocalTime() };
        let hr = (st.wHour as usize).min(23);
        self.hours[hr] += ml;
        self.alert_msg = None;
        self.save();
    }

    pub fn refill(&mut self) {
        self.in_bottle_ml = self.bottle_ml;
        self.alert_msg = None;
        self.save();
    }

    pub fn reset_today(&mut self) {
        self.check_day();
        self.taken_ml = 0;
        self.in_bottle_ml = self.bottle_ml;
        self.hours = [0; 24];
        self.alert_msg = None;
        self.save();
    }

    pub fn snooze(&mut self, mins: i32) {
        self.snooze_until = Some(Instant::now() + Duration::from_secs((mins.max(1) as u64) * 60));
        self.alert_msg = None;
    }

    pub fn progress(&self) -> f32 {
        (self.taken_ml as f32 / self.goal_ml.max(1) as f32).clamp(0.0, 1.0)
    }

    pub fn tick(&mut self) -> Option<String> {
        self.check_day();
        if let Some((_, until)) = &self.alert_msg {
            if Instant::now() >= *until {
                self.alert_msg = None;
            }
        }
        if !self.enabled || self.taken_ml >= self.goal_ml {
            return None;
        }
        if let Some(snz) = self.snooze_until {
            if Instant::now() < snz {
                return None;
            }
            self.snooze_until = None;
            let msg: String = if self.in_bottle_ml <= 50 {
                "Your bottle is probably empty — Time to Refill!".into()
            } else {
                "Stay hydrated! Time to Drink".into()
            };
            self.alert_msg = Some((msg.clone(), Instant::now() + Duration::from_secs(10)));
            return Some(msg);
        }

        let st = unsafe { GetLocalTime() };
        let now_min = st.wHour as i32 * 60 + st.wMinute as i32;
        if now_min < self.start_min || now_min > self.end_min {
            return None;
        }
        // Spread reminders every 90 minutes inside active window
        let slot = (now_min - self.start_min) / 90;
        if slot > 0 && slot != self.last_reminder_slot && (now_min - self.start_min) % 90 == 0 {
            self.last_reminder_slot = slot;
            let msg: String = if self.in_bottle_ml <= 50 {
                "Your bottle is probably empty — Time to Refill!".into()
            } else {
                "Stay hydrated! Time to Drink".into()
            };
            self.alert_msg = Some((msg.clone(), Instant::now() + Duration::from_secs(10)));
            return Some(msg);
        }
        None
    }

    fn check_day(&mut self) {
        let today = today_yyyymmdd();
        if today != self.day {
            self.day = today;
            self.taken_ml = 0;
            self.in_bottle_ml = self.bottle_ml;
            self.hours = [0; 24];
            self.last_reminder_slot = -1;
            self.save();
        }
    }
}
