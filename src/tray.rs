use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, SetForegroundWindow,
    TrackPopupMenu, HICON, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP,
};

use crate::config::{NotchTheme, Settings};
use crate::system::{to_wide, MonitorInfo};

pub const WM_TRAY_ICON: u32 = WM_APP + 10;

pub const CMD_OPEN_NOTCH: usize = 1001;
pub const CMD_SETTINGS: usize = 1002;
pub const CMD_STARTUP: usize = 1003;
pub const CMD_MASCOT: usize = 1004;
pub const CMD_MINIMAL: usize = 1005;
pub const CMD_TOUR: usize = 1006;
pub const CMD_ABOUT: usize = 1007;
pub const CMD_EXIT: usize = 1008;
pub const CMD_SIZE_100: usize = 1010;
pub const CMD_SIZE_115: usize = 1011;
pub const CMD_SIZE_130: usize = 1012;
pub const CMD_SIZE_150: usize = 1013;
pub const CMD_THEME_DARK: usize = 1020;
pub const CMD_THEME_GLASS: usize = 1021;
pub const CMD_THEME_GRAPHITE: usize = 1022;
pub const CMD_THEME_GREY: usize = 1023;
pub const CMD_THEME_MIDNIGHT: usize = 1024;
pub const CMD_DISPLAY_BASE: usize = 1100;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let hicon = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            // Resource ID 1 from dexnotch.rc, fallback to IDI_APPLICATION
            LoadIconW(hinst, PCWSTR(1usize as *const u16))
                .or_else(|_| LoadIconW(None, windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION))
                .unwrap_or_default()
        };
        let mut tray = Self {
            hwnd,
            hicon,
            added: false,
        };
        tray.add();
        tray
    }

    pub fn add(&mut self) {
        let mut nid = self.build_nid();
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &mut nid).as_bool() {
                self.added = true;
            }
        }
    }

    pub fn remove(&mut self) {
        if self.added {
            let mut nid = self.build_nid();
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &mut nid);
            }
            self.added = false;
        }
    }

    fn build_nid(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW::default();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_ICON;
        nid.hIcon = self.hicon;
        let tip = to_wide("DexNotch — Living Notch for Windows");
        let n = tip.len().min(nid.szTip.len());
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        nid
    }

    pub fn show_menu(&self, settings: &Settings, monitors: &[MonitorInfo]) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_NOTCH, w!("Open / Toggle Notch"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS, w!("Settings..."));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            let f_startup = if settings.startup { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(menu, MF_STRING | f_startup, CMD_STARTUP, w!("Start with Windows"));

            let f_pet = if settings.pet { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(menu, MF_STRING | f_pet, CMD_MASCOT, w!("DexNotch Mascot"));

            let f_min = if settings.minimal { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(menu, MF_STRING | f_min, CMD_MINIMAL, w!("Minimal notch"));

            // Notch theme submenu
            if let Ok(sub_theme) = CreatePopupMenu() {
                for (cmd, th, label) in [
                    (CMD_THEME_DARK, NotchTheme::DarkBlack, "Dark Black (Classic)"),
                    (CMD_THEME_GLASS, NotchTheme::Glass, "Translucent Glass"),
                    (CMD_THEME_GRAPHITE, NotchTheme::Graphite, "Graphite"),
                    (CMD_THEME_GREY, NotchTheme::Grey, "Slate Grey"),
                    (CMD_THEME_MIDNIGHT, NotchTheme::Midnight, "Midnight Blue"),
                ] {
                    let chk = if settings.theme == th { MF_CHECKED } else { MF_UNCHECKED };
                    let wl = to_wide(label);
                    let _ = AppendMenuW(sub_theme, MF_STRING | chk, cmd, PCWSTR(wl.as_ptr()));
                }
                let _ = AppendMenuW(menu, MF_POPUP, sub_theme.0 as usize, w!("Theme"));
            }

            // Notch size submenu
            if let Ok(sub_size) = CreatePopupMenu() {
                for (cmd, val, label) in [
                    (CMD_SIZE_100, 100, "100% (Small)"),
                    (CMD_SIZE_115, 115, "115% (Medium)"),
                    (CMD_SIZE_130, 130, "130% (Large)"),
                    (CMD_SIZE_150, 150, "150% (Extra large)"),
                ] {
                    let chk = if settings.size == val { MF_CHECKED } else { MF_UNCHECKED };
                    let wl = to_wide(label);
                    let _ = AppendMenuW(sub_size, MF_STRING | chk, cmd, PCWSTR(wl.as_ptr()));
                }
                let _ = AppendMenuW(menu, MF_POPUP, sub_size.0 as usize, w!("Notch size"));
            }

            // Display submenu
            if let Ok(sub_disp) = CreatePopupMenu() {
                for (idx, mon) in monitors.iter().enumerate() {
                    let chk = if settings.display == idx { MF_CHECKED } else { MF_UNCHECKED };
                    let wl = to_wide(&mon.name);
                    let _ = AppendMenuW(
                        sub_disp,
                        MF_STRING | chk,
                        CMD_DISPLAY_BASE + idx,
                        PCWSTR(wl.as_ptr()),
                    );
                }
                let _ = AppendMenuW(menu, MF_POPUP, sub_disp.0 as usize, w!("Display"));
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, CMD_TOUR, w!("Feature Tour"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_ABOUT, w!("About DexNotch"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}
