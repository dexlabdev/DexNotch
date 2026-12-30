use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::{data_dir, safe_write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomoPhase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl PomoPhase {
    pub fn label(&self) -> &'static str {
        match self {
            PomoPhase::Focus => "Focus",
            PomoPhase::ShortBreak => "Short break",
            PomoPhase::LongBreak => "Long break",
        }
    }
}

pub struct Pomodoro {
    pub phase: PomoPhase,
    pub running: bool,
    pub round: u32, // 1..=4
    pub remaining: Duration,
    pub total: Duration,
    last_tick: Instant,
    pub today_sessions: u32,
    pub today_minutes: u32,
    pub today_key: String,
    pub alert_msg: Option<(String, Instant)>,
}

impl Pomodoro {
    pub fn new(focus_min: i32) -> Self {
        let dur = Duration::from_secs((focus_min.max(1) as u64) * 60);
        let mut p = Self {
            phase: PomoPhase::Focus,
            running: false,
            round: 1,
            remaining: dur,
            total: dur,
            last_tick: Instant::now(),
            today_sessions: 0,
            today_minutes: 0,
            today_key: today_yyyymmdd(),
            alert_msg: None,
        };
        p.load_focus();
        p
    }

    pub fn start_or_resume(&mut self) {
        self.running = true;
        self.last_tick = Instant::now();
    }

    pub fn pause(&mut self) {
        self.tick_internal(25, 5, 15);
        self.running = false;
    }

    pub fn reset(&mut self, focus_min: i32, short_min: i32, long_min: i32) {
        self.running = false;
        let mins = match self.phase {
            PomoPhase::Focus => focus_min,
            PomoPhase::ShortBreak => short_min,
            PomoPhase::LongBreak => long_min,
        };
        let dur = Duration::from_secs((mins.max(1) as u64) * 60);
        self.total = dur;
        self.remaining = dur;
    }

    pub fn skip_phase(&mut self, focus_min: i32, short_min: i32, long_min: i32) {
        self.running = false;
        self.advance_phase(focus_min, short_min, long_min, false);
    }

    /// Returns Some(alert_text) if a phase just finished!
    pub fn tick(&mut self, focus_min: i32, short_min: i32, long_min: i32) -> Option<String> {
        self.check_day_rollover();
        self.tick_internal(focus_min, short_min, long_min)
    }

    fn tick_internal(&mut self, focus_min: i32, short_min: i32, long_min: i32) -> Option<String> {
        if !self.running {
            self.last_tick = Instant::now();
            return None;
        }
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;

        if dt >= self.remaining {
            self.remaining = Duration::ZERO;
            self.running = false;
            let completed_phase = self.phase;
            if completed_phase == PomoPhase::Focus {
                self.today_sessions += 1;
                self.today_minutes += (self.total.as_secs() / 60).max(1) as u32;
                self.save_focus();
            }
            self.advance_phase(focus_min, short_min, long_min, true);
            let msg = match completed_phase {
                PomoPhase::Focus => {
                    if self.phase == PomoPhase::LongBreak {
                        format!("Long break — {} min, you earned it!", long_min)
                    } else {
                        format!("Time for a {} min break!", short_min)
                    }
                }
                PomoPhase::ShortBreak | PomoPhase::LongBreak => "Break over — back to focus!".into(),
            };
            self.alert_msg = Some((msg.clone(), Instant::now() + Duration::from_secs(6)));
            Some(msg)
        } else {
            self.remaining -= dt;
            None
        }
    }

    fn advance_phase(&mut self, focus_min: i32, short_min: i32, long_min: i32, _completed: bool) {
        match self.phase {
            PomoPhase::Focus => {
                if self.round >= 4 {
                    self.phase = PomoPhase::LongBreak;
                    self.round = 1;
                    let d = Duration::from_secs((long_min.max(1) as u64) * 60);
                    self.total = d;
                    self.remaining = d;
                } else {
                    self.phase = PomoPhase::ShortBreak;
                    self.round += 1;
                    let d = Duration::from_secs((short_min.max(1) as u64) * 60);
                    self.total = d;
                    self.remaining = d;
                }
            }
            PomoPhase::ShortBreak | PomoPhase::LongBreak => {
                self.phase = PomoPhase::Focus;
                let d = Duration::from_secs((focus_min.max(1) as u64) * 60);
                self.total = d;
                self.remaining = d;
            }
        }
    }

    pub fn progress(&self) -> f32 {
        let tot = self.total.as_secs_f32().max(1.0);
        let rem = self.remaining.as_secs_f32();
        (1.0 - rem / tot).clamp(0.0, 1.0)
    }

    pub fn formatted_remaining(&self) -> String {
        let secs = self.remaining.as_secs();
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    fn check_day_rollover(&mut self) {
        let today = today_yyyymmdd();
        if today != self.today_key {
            self.today_key = today;
            self.today_sessions = 0;
            self.today_minutes = 0;
            self.save_focus();
        }
    }

    fn load_focus(&mut self) {
        let path = data_dir().join("focus.txt");
        if let Ok(txt) = std::fs::read_to_string(&path) {
            for line in txt.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "day" if v.trim() != self.today_key => return,
                        "sessions" => if let Ok(n) = v.trim().parse() { self.today_sessions = n; },
                        "minutes" => if let Ok(n) = v.trim().parse() { self.today_minutes = n; },
                        _ => {}
                    }
                }
            }
        }
    }

    fn save_focus(&self) {
        let s = format!(
            "day={}\nsessions={}\nminutes={}\n",
            self.today_key, self.today_sessions, self.today_minutes
        );
        let _ = safe_write(&data_dir().join("focus.txt"), s.as_bytes());
    }
}

pub fn today_yyyymmdd() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:04}{:02}{:02}", st.wYear, st.wMonth, st.wDay)
}
