use std::sync::{Arc, Mutex};
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::{data_dir, safe_write};
use crate::json;
use crate::system::http_get;

pub const WIDGET_CATALOG: &[(&str, &str)] = &[
    ("weather", "Weather"),
    ("battery", "Battery"),
    ("world_clock", "World clock"),
    ("this_week", "This week"),
    ("focus_today", "Focus today"),
    ("water", "Water"),
    ("moon", "Moon"),
    ("countdown", "Countdown"),
    ("next_prayer", "Next prayer"),
];

#[derive(Debug, Clone)]
pub struct WeatherState {
    pub temp_c: Option<f64>,
    pub condition: String,
    pub symbol_code: String,
    pub error: Option<String>,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self {
            temp_c: None,
            condition: "Loading".into(),
            symbol_code: "clearsky_day".into(),
            error: None,
        }
    }
}

pub fn load_cached_weather(state: &Arc<Mutex<WeatherState>>) {
    let path = data_dir().join("weather.txt");
    if let Ok(txt) = std::fs::read_to_string(&path) {
        let mut temp = None;
        let mut sym = String::new();
        for line in txt.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "temp" => temp = v.trim().parse().ok(),
                    "symbol" => sym = v.trim().to_string(),
                    _ => {}
                }
            }
        }
        if temp.is_some() {
            if let Ok(mut st) = state.lock() {
                st.temp_c = temp;
                st.symbol_code = sym.clone();
                st.condition = describe_metno_symbol(&sym);
            }
        }
    }
}

pub fn refresh_weather_async(state: Arc<Mutex<WeatherState>>, lat: f64, lon: f64) {
    load_cached_weather(&state);
    std::thread::spawn(move || {
        let url = format!(
            "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={:.4}&lon={:.4}",
            lat, lon
        );
        match http_get(&url, &[]) {
            Ok((200, body)) => {
                if let Ok(val) = json::parse(&body) {
                    if let Some(ts) = val
                        .get("properties")
                        .and_then(|p| p.get("timeseries"))
                        .and_then(|t| t.as_array())
                        .and_then(|a| a.first())
                    {
                        let data = ts.get("data");
                        let temp = data
                            .and_then(|d| d.get("instant"))
                            .and_then(|i| i.get("details"))
                            .and_then(|det| det.get_f64("air_temperature"));
                        let sym = data
                            .and_then(|d| d.get("next_1_hours").or_else(|| d.get("next_6_hours")))
                            .and_then(|n| n.get("summary"))
                            .and_then(|s| s.get_str("symbol_code"))
                            .unwrap_or("cloudy")
                            .to_string();
                        if let Some(t) = temp {
                            let _ = safe_write(
                                &data_dir().join("weather.txt"),
                                format!("temp={}\nsymbol={}\n", t, sym).as_bytes(),
                            );
                        }
                        if let Ok(mut st) = state.lock() {
                            st.temp_c = temp;
                            st.condition = describe_metno_symbol(&sym);
                            st.symbol_code = sym;
                            st.error = None;
                        }
                    }
                }
            }
            Ok((203, _)) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some("Weather service updated".into());
                }
            }
            _ => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some("Unavailable right now".into());
                }
            }
        }
    });
}

pub fn describe_metno_symbol(code: &str) -> String {
    let c = code.to_ascii_lowercase();
    if c.contains("thunder") {
        "Thunderstorm".into()
    } else if c.contains("snow") {
        "Snow".into()
    } else if c.contains("sleet") {
        "Sleet".into()
    } else if c.contains("heavyrain") {
        "Heavy rain".into()
    } else if c.contains("lightrain") {
        "Light rain".into()
    } else if c.contains("rain") {
        "Rain".into()
    } else if c.contains("fog") {
        "Fog".into()
    } else if c.contains("clearsky_night") {
        "Clear night".into()
    } else if c.contains("clearsky") {
        "Sunny".into()
    } else if c.contains("fair") {
        "Mostly sunny".into()
    } else if c.contains("partlycloudy") {
        "Partly cloudy".into()
    } else {
        "Cloudy".into()
    }
}

pub fn moon_phase_info() -> (&'static str, u32, u32) {
    // Synodic month = 29.53058867 days; reference new moon 2000-01-06 18:14 UTC
    let st = unsafe { GetLocalTime() };
    let y = st.wYear as i32;
    let m = st.wMonth as i32;
    let d = st.wDay as i32;
    let days = days_since_2000(y, m, d) as f64 - 5.76;
    let synodic = 29.53058867;
    let age = days.rem_euclid(synodic);
    let phase = age / synodic; // 0..1
    let illum = ((1.0 - (2.0 * std::f64::consts::PI * phase).cos()) * 50.0).round() as u32;
    let days_to_full = if phase <= 0.5 {
        ((0.5 - phase) * synodic).round() as u32
    } else {
        ((1.5 - phase) * synodic).round() as u32
    };
    let name = if phase < 0.03 || phase > 0.97 {
        "New Moon"
    } else if phase < 0.22 {
        "Waxing Crescent"
    } else if phase < 0.28 {
        "First Quarter"
    } else if phase < 0.47 {
        "Waxing Gibbous"
    } else if phase < 0.53 {
        "Full Moon"
    } else if phase < 0.72 {
        "Waning Gibbous"
    } else if phase < 0.78 {
        "Last Quarter"
    } else {
        "Waning Crescent"
    };
    (name, illum.min(100), days_to_full)
}

pub fn world_clock_time(city: &str) -> String {
    let offset_min = match city.to_ascii_lowercase().as_str() {
        c if c.contains("jakarta") || c.contains("bangkok") || c.contains("hanoi") => 7 * 60,
        c if c.contains("singapore") || c.contains("kuala") || c.contains("beijing") || c.contains("taipei") => 8 * 60,
        c if c.contains("tokyo") || c.contains("seoul") => 9 * 60,
        c if c.contains("sydney") => 10 * 60,
        c if c.contains("mumbai") || c.contains("delhi") => 5 * 60 + 30,
        c if c.contains("dubai") => 4 * 60,
        c if c.contains("mecca") || c.contains("istanbul") || c.contains("riyadh") => 3 * 60,
        c if c.contains("cairo") => 2 * 60,
        c if c.contains("paris") || c.contains("berlin") => 1 * 60,
        c if c.contains("london") => 0,
        c if c.contains("new york") => -5 * 60,
        c if c.contains("los angeles") => -8 * 60,
        _ => 0,
    };
    let sys = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    let utc_min = sys.wHour as i32 * 60 + sys.wMinute as i32;
    let local_min = (utc_min + offset_min).rem_euclid(1440);
    format!("{:02}:{:02}", local_min / 60, local_min % 60)
}

pub fn countdown_days(event_name: &str, custom_date: &str) -> (String, i32) {
    let st = unsafe { GetLocalTime() };
    let today_days = days_since_2000(st.wYear as i32, st.wMonth as i32, st.wDay as i32);
    let y = st.wYear as i32;

    let (target_y, target_m, target_d, label) = match event_name {
        "New Year" => (y + 1, 1, 1, "New Year".to_string()),
        "Christmas" => {
            let ty = if st.wMonth == 12 && st.wDay > 25 { y + 1 } else { y };
            (ty, 12, 25, "Christmas".to_string())
        }
        "Independence Day" => {
            let ty = if (st.wMonth, st.wDay) > (8, 17) { y + 1 } else { y };
            (ty, 8, 17, "Independence Day".to_string())
        }
        "Ramadan" => (2027, 2, 8, "Ramadan (est.)".to_string()),
        "Eid al-Fitr" => (2027, 3, 10, "Eid al-Fitr (est.)".to_string()),
        "Eid al-Adha" => (2027, 5, 17, "Eid al-Adha (est.)".to_string()),
        _ => {
            let parts: Vec<i32> = custom_date.split('-').filter_map(|p| p.parse().ok()).collect();
            if parts.len() == 3 {
                (parts[0], parts[1], parts[2], event_name.to_string())
            } else {
                (y + 1, 1, 1, event_name.to_string())
            }
        }
    };
    let target_days = days_since_2000(target_y, target_m, target_d);
    (label, (target_days - today_days).max(0))
}

fn days_since_2000(y: i32, m: i32, d: i32) -> i32 {
    let mut yy = y;
    let mut mm = m;
    if mm <= 2 {
        yy -= 1;
        mm += 12;
    }
    let a = 365 * yy + yy / 4 - yy / 100 + yy / 400 + (153 * (mm - 3) + 2) / 5 + d - 1;
    let base = 365 * 1999 + 1999 / 4 - 1999 / 100 + 1999 / 400 + (153 * (13 - 3) + 2) / 5;
    a - base
}
