#![windows_subsystem = "windows"]
#![allow(dead_code)]

mod app;
mod app_anim;
mod app_pages;
mod ask;
mod clipboard;
mod config;
mod fx;
mod gcal;
mod gfx;
mod headset;
mod hotkey;
mod hud;
mod json;
mod lcard;
mod lyrics;
mod media;
mod noteed;
mod notes;
mod notif;
mod ocr;
mod ocr_overlay;
mod pcard;
mod pomo;
mod prayer;
mod selask;
mod settings;
mod shelf;
mod system;
mod todo;
mod tour;
mod translate;
mod tray;
mod updater;
mod water;
mod widgets;

use windows::core::w;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_SINGLETHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

use config::{data_dir, APP_VERSION};

fn main() {
    // Install panic logger to %APPDATA%\DexNotch\crash.log
    std::panic::set_hook(Box::new(|info| {
        let path = data_dir().join("crash.log");
        let msg = format!("DexNotch v{} panic: {}\n", APP_VERSION, info);
        let _ = std::fs::write(path, msg.as_bytes());
    }));

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CreateMutexW(None, false, w!("Local\\DexNotch.SingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = OleInitialize(None);
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
    }

    let args: Vec<String> = std::env::args().collect();
    let open_settings = args.iter().any(|a| a == "--settings");
    let open_tour = args.iter().any(|a| a == "--tour");

    if let Err(e) = app::DexNotchApp::run(open_settings, open_tour) {
        let path = data_dir().join("crash.log");
        let _ = std::fs::write(path, format!("DexNotch v{} startup error: {}\n", APP_VERSION, e));
    }
}
