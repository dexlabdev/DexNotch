use std::sync::{Arc, Mutex};
use windows::Devices::Geolocation::Geolocator;
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::{data_dir, safe_write};

#[derive(Debug, Clone, Copy)]
pub struct PrayerMethod {
    pub name: &'static str,
    pub region: &'static str,
    pub fajr_angle: f64,
    pub isha_angle: f64,
    pub isha_min: Option<f64>,
    pub hanafi: bool,
}

pub const PRAYER_METHODS: &[PrayerMethod] = &[
    PrayerMethod { name: "Kemenag RI", region: "Indonesia", fajr_angle: 20.0, isha_angle: 18.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "JAKIM", region: "Malaysia", fajr_angle: 20.0, isha_angle: 18.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "MUIS", region: "Singapore, Brunei", fajr_angle: 20.0, isha_angle: 18.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "Umm al-Qura", region: "Saudi Arabia", fajr_angle: 18.5, isha_angle: 0.0, isha_min: Some(90.0), hanafi: false },
    PrayerMethod { name: "Gulf", region: "Qatar, Kuwait, Bahrain, Oman", fajr_angle: 19.5, isha_angle: 0.0, isha_min: Some(90.0), hanafi: false },
    PrayerMethod { name: "Dubai", region: "United Arab Emirates", fajr_angle: 18.2, isha_angle: 18.2, isha_min: None, hanafi: false },
    PrayerMethod { name: "Egyptian", region: "Egypt, Middle East", fajr_angle: 19.5, isha_angle: 17.5, isha_min: None, hanafi: false },
    PrayerMethod { name: "Diyanet", region: "Türkiye", fajr_angle: 18.0, isha_angle: 17.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "Karachi (Hanafi)", region: "Pakistan, India, Bangladesh", fajr_angle: 18.0, isha_angle: 18.0, isha_min: None, hanafi: true },
    PrayerMethod { name: "Karachi (Shafi'i)", region: "South Asia, Shafi'i Asr", fajr_angle: 18.0, isha_angle: 18.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "ISNA", region: "North America", fajr_angle: 15.0, isha_angle: 15.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "Muslim World League", region: "Europe, other countries", fajr_angle: 18.0, isha_angle: 17.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "UOIF France", region: "France", fajr_angle: 12.0, isha_angle: 12.0, isha_min: None, hanafi: false },
    PrayerMethod { name: "Tehran", region: "Iran", fajr_angle: 17.7, isha_angle: 14.0, isha_min: None, hanafi: false },
];

#[derive(Debug, Clone, Copy)]
pub struct CityCoord {
    pub name: &'static str,
    pub lat: f64,
    pub lon: f64,
    pub tz: f64,
}

pub const CITIES: &[CityCoord] = &[
    CityCoord { name: "Jakarta", lat: -6.2088, lon: 106.8456, tz: 7.0 },
    CityCoord { name: "Bandung", lat: -6.9175, lon: 107.6191, tz: 7.0 },
    CityCoord { name: "Surabaya", lat: -7.2575, lon: 112.7521, tz: 7.0 },
    CityCoord { name: "Yogyakarta", lat: -7.7956, lon: 110.3695, tz: 7.0 },
    CityCoord { name: "Medan", lat: 3.5952, lon: 98.6722, tz: 7.0 },
    CityCoord { name: "Semarang", lat: -6.9667, lon: 110.4167, tz: 7.0 },
    CityCoord { name: "Makassar", lat: -5.1477, lon: 119.4327, tz: 8.0 },
    CityCoord { name: "Denpasar", lat: -8.6705, lon: 115.2126, tz: 8.0 },
    CityCoord { name: "Balikpapan", lat: -1.2379, lon: 116.8529, tz: 8.0 },
    CityCoord { name: "Jayapura", lat: -2.5916, lon: 140.6690, tz: 9.0 },
    CityCoord { name: "Singapore", lat: 1.3521, lon: 103.8198, tz: 8.0 },
    CityCoord { name: "Kuala Lumpur", lat: 3.1390, lon: 101.6869, tz: 8.0 },
    CityCoord { name: "Mecca", lat: 21.3891, lon: 39.8579, tz: 3.0 },
    CityCoord { name: "Istanbul", lat: 41.0082, lon: 28.9784, tz: 3.0 },
    CityCoord { name: "Cairo", lat: 30.0444, lon: 31.2357, tz: 2.0 },
    CityCoord { name: "Mumbai", lat: 19.0760, lon: 72.8777, tz: 5.5 },
    CityCoord { name: "Tokyo", lat: 35.6762, lon: 139.6503, tz: 9.0 },
    CityCoord { name: "London", lat: 51.5072, lon: -0.1276, tz: 0.0 },
    CityCoord { name: "Paris", lat: 48.8566, lon: 2.3522, tz: 1.0 },
    CityCoord { name: "Berlin", lat: 52.5200, lon: 13.4050, tz: 1.0 },
    CityCoord { name: "New York", lat: 40.7128, lon: -74.0060, tz: -5.0 },
    CityCoord { name: "Los Angeles", lat: 34.0522, lon: -118.2437, tz: -8.0 },
    CityCoord { name: "Sydney", lat: -33.8688, lon: 151.2093, tz: 10.0 },
];

#[derive(Debug, Clone)]
pub struct PrayerSchedule {
    pub times_min: [i32; 6], // Subuh, Sunrise, Dzuhur, Ashar, Maghrib, Isya (minutes from midnight)
    pub location_label: String,
    pub lat: f64,
    pub lon: f64,
    pub error: Option<String>,
}

impl Default for PrayerSchedule {
    fn default() -> Self {
        Self {
            times_min: [280, 355, 715, 915, 1075, 1145],
            location_label: "Jakarta".into(),
            lat: -6.2088,
            lon: 106.8456,
            error: None,
        }
    }
}

impl PrayerSchedule {
    pub fn names() -> [&'static str; 6] {
        ["Subuh", "Sunrise", "Dzuhur", "Ashar", "Maghrib", "Isya"]
    }

    pub fn next_prayer(&self) -> (&'static str, i32, i32) {
        let st = unsafe { GetLocalTime() };
        let now = st.wHour as i32 * 60 + st.wMinute as i32;
        let check = [0usize, 2, 3, 4, 5]; // skip Sunrise for prayer countdown
        for &idx in &check {
            if self.times_min[idx] > now {
                return (Self::names()[idx], self.times_min[idx], self.times_min[idx] - now);
            }
        }
        // Tomorrow Subuh
        ("Subuh", self.times_min[0], (1440 - now) + self.times_min[0])
    }

    pub fn fmt_min(m: i32) -> String {
        let m = ((m % 1440) + 1440) % 1440;
        format!("{:02}:{:02}", m / 60, m % 60)
    }
}

pub fn resolve_city(name: &str) -> CityCoord {
    let low = name.trim().to_ascii_lowercase();
    CITIES
        .iter()
        .find(|c| c.name.to_ascii_lowercase().contains(&low))
        .copied()
        .unwrap_or(CITIES[0])
}

pub fn compute_prayer_times(
    lat: f64,
    lon: f64,
    tz_hours: f64,
    method_idx: usize,
    adj: [i32; 5],
) -> [i32; 6] {
    let st = unsafe { GetLocalTime() };
    let jd = julian_day(st.wYear as i32, st.wMonth as i32, st.wDay as i32);
    let m = PRAYER_METHODS.get(method_idx).unwrap_or(&PRAYER_METHODS[0]);

    let (decl, eqt) = sun_position(jd);
    let dhuhr_h = 12.0 + tz_hours - lon / 15.0 - eqt;

    let sunrise_h = dhuhr_h - hour_angle(lat, decl, 0.833) / 15.0;
    let sunset_h = dhuhr_h + hour_angle(lat, decl, 0.833) / 15.0;
    let fajr_h = dhuhr_h - hour_angle(lat, decl, m.fajr_angle) / 15.0;

    let shadow_factor = if m.hanafi { 2.0 } else { 1.0 };
    let asr_alt = (1.0 / (shadow_factor + ((lat - decl).to_radians().tan()).abs())).atan().to_degrees();
    let asr_h = dhuhr_h + hour_angle(lat, decl, -asr_alt) / 15.0;

    let isha_h = if let Some(mins) = m.isha_min {
        sunset_h + mins / 60.0
    } else {
        dhuhr_h + hour_angle(lat, decl, m.isha_angle) / 15.0
    };

    let to_min = |h: f64| -> i32 {
        if h.is_nan() {
            return 0;
        }
        ((h * 60.0).round() as i32).clamp(0, 1439)
    };

    [
        to_min(fajr_h) + adj[0],
        to_min(sunrise_h),
        to_min(dhuhr_h) + adj[1],
        to_min(asr_h) + adj[2],
        to_min(sunset_h) + adj[3],
        to_min(isha_h) + adj[4],
    ]
}

fn julian_day(mut y: i32, mut m: i32, d: i32) -> f64 {
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = (y as f64 / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y as f64 + 4716.0)).floor()
        + (30.6001 * (m as f64 + 1.0)).floor()
        + d as f64
        + b
        - 1524.5
}

fn sun_position(jd: f64) -> (f64, f64) {
    let d = jd - 2451545.0;
    let g = (357.529 + 0.98560028 * d).rem_euclid(360.0);
    let q = (280.459 + 0.98564736 * d).rem_euclid(360.0);
    let l = (q + 1.915 * g.to_radians().sin() + 0.020 * (2.0 * g).to_radians().sin()).rem_euclid(360.0);
    let e = 23.439 - 0.00000036 * d;
    let ra = (e.to_radians().cos() * l.to_radians().sin())
        .atan2(l.to_radians().cos())
        .to_degrees()
        .rem_euclid(360.0)
        / 15.0;
    let decl = (e.to_radians().sin() * l.to_radians().sin()).asin().to_degrees();
    let mut eqt = q / 15.0 - ra;
    if eqt > 12.0 {
        eqt -= 24.0;
    } else if eqt < -12.0 {
        eqt += 24.0;
    }
    (decl, eqt)
}

fn hour_angle(lat: f64, decl: f64, angle: f64) -> f64 {
    let num = (-angle.to_radians().sin()) - lat.to_radians().sin() * decl.to_radians().sin();
    let den = lat.to_radians().cos() * decl.to_radians().cos();
    let cos_h = (num / den).clamp(-1.0, 1.0);
    cos_h.acos().to_degrees()
}

pub fn local_tz_hours() -> f64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut tzi = TIME_ZONE_INFORMATION::default();
    unsafe {
        let _ = GetTimeZoneInformation(&mut tzi);
    }
    -(tzi.Bias as f64) / 60.0
}

pub fn refresh_location_async(state: Arc<Mutex<PrayerSchedule>>, method_idx: usize, adj: [i32; 5]) {
    // Load cached coords first
    let cache = data_dir().join("prayer_location.txt");
    if let Ok(txt) = std::fs::read_to_string(&cache) {
        let mut lat = None;
        let mut lon = None;
        for line in txt.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "lat" => lat = v.trim().parse().ok(),
                    "lon" => lon = v.trim().parse().ok(),
                    _ => {}
                }
            }
        }
        if let (Some(la), Some(lo)) = (lat, lon) {
            let tz = local_tz_hours();
            let times = compute_prayer_times(la, lo, tz, method_idx, adj);
            if let Ok(mut st) = state.lock() {
                st.lat = la;
                st.lon = lo;
                st.times_min = times;
                st.location_label = format!("{:.2}, {:.2}", la, lo);
            }
        }
    }

    std::thread::spawn(move || {
        let locator = match Geolocator::new() {
            Ok(g) => g,
            Err(_) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some("Location is off — turn it on in Windows Settings".into());
                }
                return;
            }
        };
        let Ok(op) = locator.GetGeopositionAsync() else {
            return;
        };
        match op.get() {
            Ok(pos) => {
                if let Ok(coord) = pos.Coordinate().and_then(|c| c.Point()).and_then(|p| p.Position()) {
                    let la = coord.Latitude;
                    let lo = coord.Longitude;
                    let _ = safe_write(
                        &data_dir().join("prayer_location.txt"),
                        format!("lat={}\nlon={}\n", la, lo).as_bytes(),
                    );
                    let tz = local_tz_hours();
                    let times = compute_prayer_times(la, lo, tz, method_idx, adj);
                    if let Ok(mut st) = state.lock() {
                        st.lat = la;
                        st.lon = lo;
                        st.times_min = times;
                        st.location_label = "My location".into();
                        st.error = None;
                    }
                }
            }
            Err(_) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some("Couldn't find your location. Try again.".into());
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_ordered_prayer_times() {
        let t = compute_prayer_times(-6.2088, 106.8456, 7.0, 0, [0; 5]);
        assert!(t[0] < t[1]); // Subuh < Sunrise
        assert!(t[1] < t[2]); // Sunrise < Dzuhur
        assert!(t[2] < t[3]); // Dzuhur < Ashar
        assert!(t[3] < t[4]); // Ashar < Maghrib
        assert!(t[4] < t[5]); // Maghrib < Isya
    }
}
