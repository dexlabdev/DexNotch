use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyState, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::config::Settings;
use crate::system::{get_power_status, is_wifi_connected};

#[derive(Debug, Clone)]
pub enum HudKind {
    Volume { level: i32, muted: bool },
    CapsLock { on: bool },
    InputLang { label: String },
    Battery { title: String, subtitle: String, percent: u8 },
    Wifi { title: String, subtitle: String },
    Bluetooth { name: String, subtitle: String },
    Alert { title: String, subtitle: String },
}

pub struct HudTracker {
    pub active: Option<(HudKind, Instant)>,
    last_vol: i32,
    last_mute: bool,
    last_caps: bool,
    last_lang: isize,
    last_ac: Option<bool>,
    last_low_bat: bool,
    last_wifi: Option<bool>,
    vol_ep: Option<IAudioEndpointVolume>,
}

impl HudTracker {
    pub fn new() -> Self {
        let ep = init_volume_endpoint();
        let (v, m) = read_volume(&ep).unwrap_or((50, false));
        let caps = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
        let lang = current_input_lang_id();
        let pwr = get_power_status();
        let wifi = is_wifi_connected().map(|x| x.0);
        Self {
            active: None,
            last_vol: v,
            last_mute: m,
            last_caps: caps,
            last_lang: lang,
            last_ac: if pwr.has_battery { Some(pwr.ac_online) } else { None },
            last_low_bat: pwr.has_battery && pwr.percent <= 20,
            last_wifi: wifi,
            vol_ep: ep,
        }
    }

    pub fn push_alert(&mut self, title: String, subtitle: String, secs: u64) {
        self.active = Some((
            HudKind::Alert { title, subtitle },
            Instant::now() + Duration::from_secs(secs),
        ));
    }

    pub fn push_bluetooth(&mut self, name: String, subtitle: String) {
        self.active = Some((
            HudKind::Bluetooth { name, subtitle },
            Instant::now() + Duration::from_secs(4),
        ));
    }

    pub fn current(&self) -> Option<&HudKind> {
        if let Some((kind, until)) = &self.active {
            if Instant::now() < *until {
                return Some(kind);
            }
        }
        None
    }

    pub fn poll(&mut self, settings: &Settings, slow_check: bool) {
        if let Some((_, until)) = &self.active {
            if Instant::now() >= *until {
                self.active = None;
            }
        }

        if settings.hud_volume {
            if let Some((v, m)) = read_volume(&self.vol_ep) {
                if v != self.last_vol || m != self.last_mute {
                    self.last_vol = v;
                    self.last_mute = m;
                    self.active = Some((
                        HudKind::Volume { level: v, muted: m },
                        Instant::now() + Duration::from_millis(1800),
                    ));
                }
            }
        }

        if settings.hud_caps {
            let caps = unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 };
            if caps != self.last_caps {
                self.last_caps = caps;
                self.active = Some((
                    HudKind::CapsLock { on: caps },
                    Instant::now() + Duration::from_millis(1500),
                ));
            }
        }

        if settings.hud_language {
            let lang = current_input_lang_id();
            if lang != 0 && lang != self.last_lang {
                self.last_lang = lang;
                self.active = Some((
                    HudKind::InputLang {
                        label: format_lang_id(lang),
                    },
                    Instant::now() + Duration::from_millis(1600),
                ));
            }
        }

        if slow_check {
            if settings.popup_battery {
                let pwr = get_power_status();
                if pwr.has_battery {
                    if let Some(prev_ac) = self.last_ac {
                        if prev_ac != pwr.ac_online {
                            self.last_ac = Some(pwr.ac_online);
                            let (title, sub) = if pwr.ac_online {
                                (
                                    "Charger connected".into(),
                                    format!("{}% — Charging", pwr.percent),
                                )
                            } else {
                                (
                                    "Charger unplugged".into(),
                                    format!("{}% remaining", pwr.percent),
                                )
                            };
                            self.active = Some((
                                HudKind::Battery {
                                    title,
                                    subtitle: sub,
                                    percent: pwr.percent,
                                },
                                Instant::now() + Duration::from_secs(4),
                            ));
                        }
                    }
                    let is_low = !pwr.ac_online && pwr.percent <= 20;
                    if is_low && !self.last_low_bat {
                        self.last_low_bat = true;
                        let title = if pwr.percent <= 10 {
                            "Battery critical"
                        } else {
                            "Low battery"
                        };
                        let sub = if pwr.percent <= 10 {
                            format!("{}% — Plug in now", pwr.percent)
                        } else {
                            format!("{}% — Plug in soon", pwr.percent)
                        };
                        self.active = Some((
                            HudKind::Battery {
                                title: title.into(),
                                subtitle: sub,
                                percent: pwr.percent,
                            },
                            Instant::now() + Duration::from_secs(5),
                        ));
                    } else if !is_low {
                        self.last_low_bat = false;
                    }
                }
            }

            if settings.popup_wifi {
                if let Some((online, net_name)) = is_wifi_connected() {
                    if let Some(prev) = self.last_wifi {
                        if prev != online {
                            self.last_wifi = Some(online);
                            let (title, sub) = if online {
                                ("Wi-Fi Connected".into(), net_name)
                            } else {
                                ("Wi-Fi Disconnected".into(), "No internet access".into())
                            };
                            self.active = Some((
                                HudKind::Wifi {
                                    title,
                                    subtitle: sub,
                                },
                                Instant::now() + Duration::from_secs(4),
                            ));
                        }
                    } else {
                        self.last_wifi = Some(online);
                    }
                }
            }
        }
    }
}

fn init_volume_endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

fn read_volume(ep: &Option<IAudioEndpointVolume>) -> Option<(i32, bool)> {
    let ep = ep.as_ref()?;
    unsafe {
        let level = ep.GetMasterVolumeLevelScalar().ok()?;
        let muted = ep.GetMute().ok()?.as_bool();
        Some(((level * 100.0).round() as i32, muted))
    }
}

pub fn get_master_volume() -> (f32, bool) {
    let ep = init_volume_endpoint();
    if let Some(ref e) = ep {
        unsafe {
            let level = e.GetMasterVolumeLevelScalar().unwrap_or(0.5).clamp(0.0, 1.0);
            let muted = e.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            return (level, muted);
        }
    }
    (0.5, false)
}

pub fn set_master_volume(scalar: f32) {
    if let Some(ep) = init_volume_endpoint() {
        let v = scalar.clamp(0.0, 1.0);
        unsafe {
            let _ = ep.SetMasterVolumeLevelScalar(v, std::ptr::null());
            if v > 0.005 {
                let _ = ep.SetMute(false, std::ptr::null());
            }
        }
    }
}

pub fn set_master_mute(muted: bool) {
    if let Some(ep) = init_volume_endpoint() {
        unsafe {
            let _ = ep.SetMute(muted, std::ptr::null());
        }
    }
}

fn current_input_lang_id() -> isize {
    unsafe {
        let fg: HWND = GetForegroundWindow();
        let tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let hkl = GetKeyboardLayout(tid);
        (hkl.0 as isize) & 0xFFFF
    }
}

fn format_lang_id(lang_id: isize) -> String {
    match lang_id & 0x3FF {
        0x09 => "ENG".into(),
        0x21 => "IND".into(),
        0x11 => "JPN".into(),
        0x12 => "KOR".into(),
        0x04 => "CHN".into(),
        0x01 => "ARA".into(),
        0x0C => "FRA".into(),
        0x07 => "DEU".into(),
        0x0A => "ESP".into(),
        0x19 => "RUS".into(),
        _ => format!("KBD {:02X}", lang_id & 0xFF),
    }
}
