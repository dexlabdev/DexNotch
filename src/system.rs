use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Foundation::Uri;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Security::Cryptography;
use windows::UI::ViewManagement::UISettings;
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent};
use windows::Win32::Foundation::{LocalFree, BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_C, VK_CONTROL, VK_V, VK_VOLUME_MUTE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible, SW_SHOWNORMAL,
};

use crate::config::{data_dir, safe_write, USER_AGENT};

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub index: usize,
    pub rect: RECT,
    pub work: RECT,
    pub is_primary: bool,
    pub dpi: u32,
    pub name: String,
}

unsafe extern "system" fn enum_monitor_cb(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut mi.monitorInfo as *mut _ as *mut _).as_bool() {
        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let idx = list.len();
        let dev = from_wide(&mi.szDevice);
        let is_primary = (mi.monitorInfo.dwFlags & 1) != 0;
        list.push(MonitorInfo {
            index: idx,
            rect: mi.monitorInfo.rcMonitor,
            work: mi.monitorInfo.rcWork,
            is_primary,
            dpi: dpi_x.max(96),
            name: if is_primary {
                format!("Display {} (Main)", idx + 1)
            } else {
                format!("Display {} ({})", idx + 1, dev.trim_start_matches("\\\\.\\"))
            },
        });
    }
    BOOL(1)
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_monitor_cb),
            LPARAM(&mut list as *mut Vec<MonitorInfo> as isize),
        );
    }
    if list.is_empty() {
        list.push(MonitorInfo {
            index: 0,
            rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            work: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032,
            },
            is_primary: true,
            dpi: 96,
            name: "Display 1 (Main)".into(),
        });
    }
    list
}

pub fn is_fullscreen_on_monitor(mon: &MonitorInfo, self_hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == self_hwnd {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }
        let mut cls = [0u16; 128];
        let len = GetClassNameW(fg, &mut cls);
        if len > 0 {
            let name = String::from_utf16_lossy(&cls[..len as usize]);
            if matches!(
                name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }
        let mut rc = RECT::default();
        if GetWindowRect(fg, &mut rc).is_err() {
            return false;
        }
        rc.left <= mon.rect.left
            && rc.top <= mon.rect.top
            && rc.right >= mon.rect.right
            && rc.bottom >= mon.rect.bottom
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PowerStatus {
    pub has_battery: bool,
    pub ac_online: bool,
    pub charging: bool,
    pub percent: u8,
    pub battery_saver: bool,
    pub life_seconds: Option<u32>,
}

pub fn get_power_status() -> PowerStatus {
    let mut sps = SYSTEM_POWER_STATUS::default();
    unsafe {
        let _ = GetSystemPowerStatus(&mut sps);
    }
    let has_battery = (sps.BatteryFlag & 128) == 0 && sps.BatteryLifePercent <= 100;
    let ac_online = sps.ACLineStatus == 1;
    let charging = (sps.BatteryFlag & 8) != 0;
    let battery_saver = (sps.SystemStatusFlag & 1) != 0;
    let life_seconds = if sps.BatteryLifeTime != u32::MAX {
        Some(sps.BatteryLifeTime)
    } else {
        None
    };
    PowerStatus {
        has_battery,
        ac_online,
        charging,
        percent: sps.BatteryLifePercent.min(100),
        battery_saver,
        life_seconds,
    }
}

pub fn is_wifi_connected() -> Option<(bool, String)> {
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let level = profile.GetNetworkConnectivityLevel().ok()?;
    let name = profile
        .ProfileName()
        .map(|h| h.to_string_lossy())
        .unwrap_or_else(|_| "Network".into());
    Some((level == NetworkConnectivityLevel::InternetAccess, name))
}

pub fn windows_transparency_enabled() -> bool {
    UISettings::new()
        .and_then(|u| u.AdvancedEffectsEnabled())
        .unwrap_or(true)
}

pub fn play_chime(enabled: bool) {
    if !enabled {
        return;
    }
    unsafe {
        let alias = to_wide("Notification.Default");
        let _ = PlaySoundW(PCWSTR(alias.as_ptr()), None, SND_ALIAS | SND_ASYNC);
    }
}

pub fn open_target(target: &str) {
    let w_op = to_wide("open");
    let w_file = to_wide(target);
    unsafe {
        ShellExecuteW(
            HWND::default(),
            PCWSTR(w_op.as_ptr()),
            PCWSTR(w_file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    if plain.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &mut input,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("DPAPI encrypt failed: {:?}", e))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(output.pbData as _));
        Ok(slice)
    }
}

pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    if cipher.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &mut input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("DPAPI decrypt failed: {:?}", e))?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(windows::Win32::Foundation::HLOCAL(output.pbData as _));
        Ok(slice)
    }
}

pub fn save_secret(name: &str, value: &str) -> Result<(), String> {
    let path = data_dir().join(format!("{}.dat", name));
    if value.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    let enc = dpapi_protect(value.as_bytes())?;
    safe_write(&path, &enc).map_err(|e| format!("save failed: {}", e))
}

pub fn load_secret(name: &str) -> Option<String> {
    let path = data_dir().join(format!("{}.dat", name));
    let bytes = std::fs::read(&path).ok()?;
    let dec = dpapi_unprotect(&bytes).ok()?;
    String::from_utf8(dec).ok()
}

pub fn http_get(url: &str, headers: &[(&str, &str)]) -> Result<(u16, String), String> {
    let client = HttpClient::new().map_err(|e| format!("HttpClient: {:?}", e))?;
    if let Ok(req_hdrs) = client.DefaultRequestHeaders() {
        let _ = req_hdrs.TryAppendWithoutValidation(
            &HSTRING::from("User-Agent"),
            &HSTRING::from(USER_AGENT),
        );
        for (k, v) in headers {
            let _ = req_hdrs.TryAppendWithoutValidation(&HSTRING::from(*k), &HSTRING::from(*v));
        }
    }
    let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(|e| format!("URI: {:?}", e))?;
    let resp = client
        .GetAsync(&uri)
        .map_err(|e| format!("GET: {:?}", e))?
        .get()
        .map_err(|e| format!("GET wait: {:?}", e))?;
    let code = resp.StatusCode().map(|s| s.0 as u16).unwrap_or(0);
    let body = resp
        .Content()
        .and_then(|c| c.ReadAsStringAsync())
        .and_then(|op| op.get())
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    Ok((code, body))
}

pub fn http_post_json(
    url: &str,
    json_body: &str,
    headers: &[(&str, &str)],
) -> Result<(u16, String), String> {
    let client = HttpClient::new().map_err(|e| format!("HttpClient: {:?}", e))?;
    let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(|e| format!("URI: {:?}", e))?;
    let method = HttpMethod::Post().map_err(|e| format!("Post: {:?}", e))?;
    let req = HttpRequestMessage::Create(&method, &uri).map_err(|e| format!("Req: {:?}", e))?;
    if let Ok(req_hdrs) = req.Headers() {
        let _ = req_hdrs.TryAppendWithoutValidation(
            &HSTRING::from("User-Agent"),
            &HSTRING::from(USER_AGENT),
        );
        for (k, v) in headers {
            let _ = req_hdrs.TryAppendWithoutValidation(&HSTRING::from(*k), &HSTRING::from(*v));
        }
    }
    let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(
        &HSTRING::from(json_body),
        windows::Storage::Streams::UnicodeEncoding::Utf8,
        &HSTRING::from("application/json"),
    )
    .map_err(|e| format!("Content: {:?}", e))?;
    req.SetContent(&content)
        .map_err(|e| format!("SetContent: {:?}", e))?;

    let resp = client
        .SendRequestAsync(&req)
        .map_err(|e| format!("Send: {:?}", e))?
        .get()
        .map_err(|e| format!("Send wait: {:?}", e))?;
    let code = resp.StatusCode().map(|s| s.0 as u16).unwrap_or(0);
    let body = resp
        .Content()
        .and_then(|c| c.ReadAsStringAsync())
        .and_then(|op| op.get())
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    Ok((code, body))
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "DexNotch";

pub fn set_startup_enabled(enable: bool) -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(RUN_VALUE);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let ok = if enable {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\"", exe.display());
                let w_cmd = to_wide(&cmd);
                let bytes = std::slice::from_raw_parts(w_cmd.as_ptr() as *const u8, w_cmd.len() * 2);
                RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), 0, REG_SZ, Some(bytes)).is_ok()
            } else {
                false
            }
        } else {
            RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr())).is_ok()
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn is_startup_enabled() -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(RUN_VALUE);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let ok = RegQueryValueExW(hkey, PCWSTR(val_name.as_ptr()), None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn get_clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let result = (|| {
            let h = GetClipboardData(CF_UNICODETEXT).ok()?;
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0));
            if ptr.is_null() {
                return None;
            }
            let size = GlobalSize(windows::Win32::Foundation::HGLOBAL(h.0));
            let slice = std::slice::from_raw_parts(ptr as *const u16, size / 2);
            let s = from_wide(slice);
            let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0));
            Some(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

pub fn set_clipboard_text(text: &str) -> bool {
    const CF_UNICODETEXT: u32 = 13;
    let wide = to_wide(text);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let hmem = match GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            Ok(h) => h,
            Err(_) => {
                let _ = CloseClipboard();
                return false;
            }
        };
        let ptr = GlobalLock(hmem);
        if !ptr.is_null() {
            ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, byte_len);
            let _ = GlobalUnlock(hmem);
            let ok = SetClipboardData(CF_UNICODETEXT, windows::Win32::Foundation::HANDLE(hmem.0))
                .is_ok();
            let _ = CloseClipboard();
            return ok;
        }
        let _ = CloseClipboard();
        false
    }
}

pub fn send_ctrl_key(vk: VIRTUAL_KEY) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_CONTROL,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_CONTROL,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn send_ctrl_c() {
    send_ctrl_key(VK_C);
}

pub fn send_ctrl_v() {
    send_ctrl_key(VK_V);
}

pub fn send_volume_mute() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_VOLUME_MUTE,
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_VOLUME_MUTE,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

// Keep unused imports silenced cleanly where conditional
#[allow(dead_code)]
fn _unused_markers(_p: &Path, _c: Cryptography::BinaryStringEncoding, _f: FILE_FLAGS_AND_ATTRIBUTES, _pw: PWSTR) {}
