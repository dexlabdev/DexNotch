use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, PostMessageW,
    RegisterClassExW, SendMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HTCAPTION, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOW, WM_APP, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::config::{AiProvider, NotchStyle, NotchTheme, PageId, Settings, APP_URL, APP_VERSION};
use crate::gfx::{rect_contains, Color, FontWeight, GfxContext, TextAlign, WindowSurface};
use crate::hotkey::format_hotkey;
use crate::prayer::{CITIES, PRAYER_METHODS};
use crate::system::{get_clipboard_text, open_target, set_startup_enabled, MonitorInfo};
use crate::widgets::WIDGET_CATALOG;

const SET_W: u32 = 654;
const SET_H: u32 = 600;
const SIDEBAR_W: f32 = 182.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Pages,
    MusicToday,
    Widgets,
    AiShortcuts,
    TodoNotes,
    PomoWater,
    PrayerShelf,
    HudAbout,
}

impl SettingsTab {
    fn all() -> &'static [(SettingsTab, &'static str)] {
        &[
            (SettingsTab::General, "General & Notch"),
            (SettingsTab::Pages, "Pages & Order"),
            (SettingsTab::MusicToday, "Music & Today"),
            (SettingsTab::Widgets, "Widgets"),
            (SettingsTab::AiShortcuts, "Ask AI & Keys"),
            (SettingsTab::TodoNotes, "To-do & Notes"),
            (SettingsTab::PomoWater, "Pomodoro & Water"),
            (SettingsTab::PrayerShelf, "Prayer & Shelf"),
            (SettingsTab::HudAbout, "HUD & About"),
        ]
    }
}

#[derive(Debug, Clone)]
pub enum SettingsAction {
    None,
    Changed {
        re_register_hotkeys: bool,
        resize_notch: bool,
    },
    PasteAiKey,
    PasteCalendarLink,
    UpdateWaterGoal(i32),
    OpenTour,
    OpenDataFolder,
}

#[derive(Debug, Clone)]
struct HitItem {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: &'static str,
    arg: usize,
}

/// Settings window matching Nusa's `654x600` (`182px` sidebar) layout (`settings_wnd.txt`).
pub struct SettingsWindow {
    pub hwnd: HWND,
    pub main_hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub tab: SettingsTab,
    pub capturing_hk: Option<usize>,
    pub scroll_y: f32,
    hits: Vec<HitItem>,
    pub pending_actions: Vec<SettingsAction>,
    pub key_status: String,
    pub cal_status: String,
    pub hk_errors: Vec<String>,
}

impl SettingsWindow {
    pub fn new(gfx: &GfxContext, main_hwnd: HWND) -> Option<Box<Self>> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let cls = w!("DexNotchSettings");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let sw = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXSCREEN);
            let sh = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CYSCREEN);
            let x = (sw - SET_W as i32) / 2;
            let y = (sh - SET_H as i32) / 2;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("DexNotch Settings"),
                WS_POPUP,
                x,
                y,
                SET_W as i32,
                SET_H as i32,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let mut surface = WindowSurface::new(gfx, hwnd, SET_W, SET_H).ok();
            if let Some(s) = surface.as_mut() {
                s.setup_glass_backdrop(gfx);
            }

            let mut b = Box::new(Self {
                hwnd,
                main_hwnd,
                surface,
                visible: false,
                tab: SettingsTab::General,
                capturing_hk: None,
                scroll_y: 0.0,
                hits: Vec::new(),
                pending_actions: Vec::new(),
                key_status: String::new(),
                cal_status: String::new(),
                hk_errors: Vec::new(),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *b as *mut Self) as isize);
            Some(b)
        }
    }

    pub fn open(
        &mut self,
        gfx: &GfxContext,
        settings: &Settings,
        monitors: &[MonitorInfo],
        has_ai_key: bool,
        cal_connected: bool,
        water_goal_ml: i32,
    ) {
        self.visible = true;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        self.draw(gfx, settings, monitors, has_ai_key, cal_connected, water_goal_ml);
    }

    pub fn draw(
        &mut self,
        gfx: &GfxContext,
        s: &Settings,
        monitors: &[MonitorInfo],
        has_ai_key: bool,
        cal_connected: bool,
        water_goal_ml: i32,
    ) {
        if !self.visible {
            return;
        }
        self.hits.clear();
        let Some(surf) = self.surface.as_ref() else { return };
        let w = SET_W as f32;
        let h = SET_H as f32;
        // Dark Black + Graphite Settings surface (`654x600`, `182px` sidebar)
        surf.update_glass_clip(gfx, 0.0, 0.0, w, h, 18.0, 0.96);
        surf.begin_draw();

        let bg_black = Color::rgb(6, 6, 8);
        let sidebar_graphite = Color::rgb(13, 14, 18);
        let card_graphite = Color::rgb(20, 22, 27);
        let card_border = Color::rgba(255, 255, 255, 0.08);
        let pill_graphite = Color::rgb(34, 37, 45);
        let pill_border = Color::rgba(255, 255, 255, 0.09);

        surf.fill_round_rect(0.0, 0.0, w, h, 18.0, bg_black);
        surf.fill_round_rect(8.0, 8.0, SIDEBAR_W - 8.0, h - 16.0, 14.0, sidebar_graphite);
        surf.stroke_round_rect(8.0, 8.0, SIDEBAR_W - 8.0, h - 16.0, 14.0, 0.75, Color::rgba(255, 255, 255, 0.065));
        surf.stroke_round_rect_rim(0.5, 0.5, w - 1.0, h - 1.0, 18.0, 1.0, 0.90);

        surf.draw_text(
            gfx,
            "DexNotch",
            22.0,
            20.0,
            144.0,
            26.0,
            17.5,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        surf.draw_text(
            gfx,
            &format!("v{} · All Features Free", APP_VERSION),
            22.0,
            44.0,
            150.0,
            16.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.48),
            false,
        );

        let tab_accents = [
            Color::rgb(10, 132, 255),
            Color::rgb(140, 107, 255),
            Color::rgb(255, 84, 110),
            Color::rgb(51, 199, 173),
            Color::rgb(140, 217, 255),
            Color::rgb(255, 214, 10),
            Color::rgb(255, 69, 59),
            Color::rgb(255, 194, 71),
            Color::rgb(48, 199, 89),
        ];

        for (idx, (t, label)) in SettingsTab::all().iter().enumerate() {
            let y = 74.0 + idx as f32 * 38.0;
            let active = *t == self.tab;
            let acc = tab_accents.get(idx).copied().unwrap_or(Color::rgb(10, 132, 255));
            if active {
                surf.fill_round_rect(14.0, y, SIDEBAR_W - 20.0, 32.0, 10.0, Color::rgb(27, 30, 38));
                surf.stroke_round_rect(14.0, y, SIDEBAR_W - 20.0, 32.0, 10.0, 0.8, Color::rgba(255, 255, 255, 0.14));
                surf.fill_round_rect(17.0, y + 7.0, 3.0, 18.0, 1.5, acc);
            }
            surf.fill_circle(27.0, y + 16.0, 3.2, if active { acc } else { acc.with_alpha(0.55) });
            surf.draw_text(
                gfx,
                label,
                36.0,
                y,
                SIDEBAR_W - 46.0,
                32.0,
                12.2,
                if active { FontWeight::SemiBold } else { FontWeight::Regular },
                TextAlign::Left,
                if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.66) },
                false,
            );
            self.hits.push(HitItem {
                x: 14.0,
                y,
                w: SIDEBAR_W - 20.0,
                h: 32.0,
                id: "tab",
                arg: idx,
            });
        }

        // Bottom sidebar shortcut pill: Data Folder
        surf.fill_round_rect(14.0, h - 46.0, SIDEBAR_W - 20.0, 30.0, 10.0, card_graphite);
        surf.stroke_round_rect(14.0, h - 46.0, SIDEBAR_W - 20.0, 30.0, 10.0, 0.75, card_border);
        surf.draw_text(
            gfx,
            "Open Data Folder",
            14.0,
            h - 46.0,
            SIDEBAR_W - 20.0,
            30.0,
            11.0,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.78),
            false,
        );
        self.hits.push(HitItem {
            x: 14.0,
            y: h - 46.0,
            w: SIDEBAR_W - 20.0,
            h: 30.0,
            id: "data_dir",
            arg: 0,
        });

        // Close button top-right
        surf.fill_circle(w - 24.0, 24.0, 12.0, Color::rgb(25, 27, 34));
        surf.stroke_circle(w - 24.0, 24.0, 11.6, 0.8, Color::rgba(255, 255, 255, 0.12));
        surf.draw_line(w - 28.0, 20.0, w - 20.0, 28.0, 1.6, Color::rgba(255, 255, 255, 0.82));
        surf.draw_line(w - 28.0, 28.0, w - 20.0, 20.0, 1.6, Color::rgba(255, 255, 255, 0.82));
        self.hits.push(HitItem {
            x: w - 38.0,
            y: 10.0,
            w: 28.0,
            h: 28.0,
            id: "close",
            arg: 0,
        });

        let cx = SIDEBAR_W + 20.0;
        let cw = w - cx - 20.0;
        let tab_title = SettingsTab::all()
            .iter()
            .find(|(t, _)| *t == self.tab)
            .map(|(_, l)| *l)
            .unwrap_or("Settings");
        surf.draw_text(
            gfx,
            tab_title,
            cx,
            18.0,
            cw - 40.0,
            30.0,
            18.0,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );

        let mut hits = std::mem::take(&mut self.hits);
        let mut y = 60.0 - self.scroll_y;
        let clip_pushed = surf.push_round_clip(gfx, cx - 2.0, 56.0, cw + 4.0, h - 68.0, 6.0);

        let draw_toggle = |hits: &mut Vec<HitItem>, y: &mut f32, label: &str, sub: &str, on: bool, id: &'static str, arg: usize| {
            surf.fill_round_rect(cx, *y, cw, 48.0, 12.0, card_graphite);
            surf.stroke_round_rect(cx, *y, cw, 48.0, 12.0, 0.8, card_border);
            surf.draw_text(
                gfx,
                label,
                cx + 13.0,
                *y + 6.0,
                cw - 78.0,
                20.0,
                13.0,
                FontWeight::SemiBold,
                TextAlign::Left,
                Color::rgb(255, 255, 255),
                false,
            );
            surf.draw_text(
                gfx,
                sub,
                cx + 13.0,
                *y + 25.0,
                cw - 78.0,
                18.0,
                10.5,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgba(255, 255, 255, 0.52),
                false,
            );
            let tx = cx + cw - 52.0;
            let ty = *y + 13.0;
            surf.fill_round_rect(
                tx,
                ty,
                38.0,
                22.0,
                11.0,
                if on { Color::rgb(48, 199, 89) } else { Color::rgb(40, 44, 54) },
            );
            if !on {
                surf.stroke_round_rect(tx, ty, 38.0, 22.0, 11.0, 0.7, Color::rgba(255, 255, 255, 0.12));
            }
            surf.fill_circle(
                if on { tx + 27.0 } else { tx + 11.0 },
                ty + 11.0,
                8.0,
                Color::rgb(255, 255, 255),
            );
            hits.push(HitItem { x: cx, y: *y, w: cw, h: 48.0, id, arg });
            *y += 54.0;
        };

        let draw_pills = |hits: &mut Vec<HitItem>, y: &mut f32, label: &str, opts: &[(&str, usize)], selected: usize, id: &'static str| {
            surf.fill_round_rect(cx, *y, cw, 48.0, 12.0, card_graphite);
            surf.stroke_round_rect(cx, *y, cw, 48.0, 12.0, 0.8, card_border);
            surf.draw_text(
                gfx,
                label,
                cx + 13.0,
                *y,
                148.0,
                48.0,
                13.0,
                FontWeight::SemiBold,
                TextAlign::Left,
                Color::rgb(255, 255, 255),
                false,
            );
            let mut px = cx + cw - 11.0;
            for &(olabel, oval) in opts.iter().rev() {
                let pw = (olabel.len() as f32 * 7.2 + 18.0).max(44.0);
                px -= pw;
                let active = oval == selected;
                surf.fill_round_rect(
                    px,
                    *y + 11.0,
                    pw,
                    26.0,
                    13.0,
                    if active { Color::rgb(10, 132, 255) } else { pill_graphite },
                );
                if !active {
                    surf.stroke_round_rect(px, *y + 11.0, pw, 26.0, 13.0, 0.7, pill_border);
                }
                surf.draw_text(
                    gfx,
                    olabel,
                    px,
                    *y + 11.0,
                    pw,
                    26.0,
                    11.0,
                    FontWeight::SemiBold,
                    TextAlign::Center,
                    if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.78) },
                    false,
                );
                hits.push(HitItem { x: px, y: *y + 11.0, w: pw, h: 26.0, id, arg: oval });
                px -= 6.0;
            }
            *y += 54.0;
        };

        match self.tab {
            SettingsTab::General => {
                // Dark Black + Graphite Hero Preview Card for active Notch theme & style
                surf.fill_round_rect(cx, y, cw, 64.0, 13.0, Color::rgb(16, 17, 22));
                surf.stroke_round_rect(cx, y, cw, 64.0, 13.0, 0.9, Color::rgba(255, 255, 255, 0.11));
                let pv_w = 136.0;
                let pv_h = 26.0;
                let pv_x = cx + 14.0;
                let pv_y = y + 19.0;
                let pv_col = s.theme.body_color(s.glass, s.glass_tint, true);
                surf.fill_round_rect(pv_x, pv_y, pv_w, pv_h, 13.0, pv_col);
                surf.stroke_round_rect(pv_x, pv_y, pv_w, pv_h, 13.0, 0.85, Color::rgba(255, 255, 255, 0.24));
                surf.draw_mascot_eyes(pv_x + 24.0, pv_y + 13.0, 8.0, 0.52, 1.0, 0.0, 0.0, 0.0);
                surf.draw_text(
                    gfx,
                    "12:00",
                    pv_x + 76.0,
                    pv_y,
                    50.0,
                    pv_h,
                    10.5,
                    FontWeight::Bold,
                    TextAlign::Right,
                    Color::rgb(255, 255, 255),
                    false,
                );
                let style_name = if s.notch_style == NotchStyle::Floating { "Floating Pill" } else { "Classic Top Notch" };
                surf.draw_text(
                    gfx,
                    &format!("{} Theme · {}%", s.theme.label(), s.size),
                    cx + 164.0,
                    y + 14.0,
                    cw - 178.0,
                    20.0,
                    13.0,
                    FontWeight::Bold,
                    TextAlign::Left,
                    Color::rgb(255, 255, 255),
                    false,
                );
                surf.draw_text(
                    gfx,
                    &format!("{} · {} glass overlay", style_name, if s.glass || s.theme == NotchTheme::Glass { "Translucent" } else { "Solid" }),
                    cx + 164.0,
                    y + 34.0,
                    cw - 178.0,
                    18.0,
                    10.8,
                    FontWeight::Regular,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.54),
                    false,
                );
                y += 72.0;

                let th_idx = match s.theme {
                    NotchTheme::DarkBlack => 0,
                    NotchTheme::Glass => 1,
                    NotchTheme::Graphite => 2,
                    NotchTheme::Grey => 3,
                    NotchTheme::Midnight => 4,
                };
                draw_pills(
                    &mut hits,
                    &mut y,
                    "Theme",
                    &[("Black", 0), ("Glass", 1), ("Graphite", 2), ("Grey", 3), ("Midnight", 4)],
                    th_idx,
                    "theme",
                );
                draw_toggle(&mut hits, &mut y, "Translucent Glass", "Frosted HostBackdrop blur behind expanded notch", s.glass, "glass", 0);
                draw_pills(&mut hits, &mut y, "Glass opacity", &[("35%", 35), ("65%", 65), ("85%", 85)], s.glass_tint as usize, "glass_tint");
                draw_pills(
                    &mut hits,
                    &mut y,
                    "Notch style",
                    &[("Classic", 0), ("Floating", 1)],
                    if s.notch_style == NotchStyle::Floating { 1 } else { 0 },
                    "style",
                );
                draw_pills(
                    &mut hits,
                    &mut y,
                    "Notch size",
                    &[("100%", 100), ("115%", 115), ("130%", 130), ("150%", 150)],
                    s.size as usize,
                    "size",
                );
                draw_toggle(&mut hits, &mut y, "Start with Windows", "Launch DexNotch automatically when you sign in", s.startup, "startup", 0);
                draw_toggle(&mut hits, &mut y, "Minimal notch", "Compact idle pill when nothing is playing", s.minimal, "minimal", 0);
                draw_toggle(&mut hits, &mut y, "Mascot eyes", "Animated glowing eyes living inside the notch", s.pet, "pet", 0);
                draw_toggle(&mut hits, &mut y, "Hide in full screen", "Auto-hide during full-screen games & video", s.hide_fullscreen, "hide_fs", 0);
                let disp_opts: Vec<(String, usize)> = monitors.iter().enumerate().map(|(i, _)| (format!("Display {}", i + 1), i)).collect();
                let refs: Vec<(&str, usize)> = disp_opts.iter().map(|(l, i)| (l.as_str(), *i)).collect();
                draw_pills(&mut hits, &mut y, "Notch screen", &refs, s.display, "display");
            }
            SettingsTab::Pages => {
                draw_toggle(&mut hits, &mut y, "Open notch on click", "Require click instead of hover to expand", s.open_click, "open_click", 0);
                draw_toggle(&mut hits, &mut y, "Clock & status ring", "Show time and live status ring in idle pill", s.show_clock, "clock_ring", 0);
                draw_toggle(&mut hits, &mut y, "Page icons", "Show page icons when you hover the page dots", s.page_icons, "page_icons", 0);
                draw_toggle(&mut hits, &mut y, "Fast animations", "Increase spring stiffness for snappier transitions", s.fast_animations, "fast_anim", 0);
                surf.draw_text(
                    gfx,
                    "Reorder or toggle notch pages:",
                    cx,
                    y,
                    cw,
                    22.0,
                    12.0,
                    FontWeight::Medium,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.65),
                    false,
                );
                y += 26.0;
                for (idx, &p) in s.page_order.iter().enumerate() {
                    let vis = match p {
                        PageId::Today => s.today_page && !s.page_hidden.contains(&p),
                        PageId::Widgets => s.widgets_page && !s.page_hidden.contains(&p),
                        PageId::Prayer => s.prayer && !s.page_hidden.contains(&p),
                        _ => !s.page_hidden.contains(&p),
                    };
                    let col = idx % 2;
                    let row = idx / 2;
                    let bx = cx + col as f32 * (cw / 2.0 + 4.0);
                    let bw = cw / 2.0 - 6.0;
                    let by = y + row as f32 * 40.0;
                    surf.fill_round_rect(
                        bx,
                        by,
                        bw,
                        34.0,
                        10.0,
                        if vis { Color::rgb(24, 27, 34) } else { Color::rgb(16, 17, 21) },
                    );
                    surf.stroke_round_rect(
                        bx,
                        by,
                        bw,
                        34.0,
                        10.0,
                        0.75,
                        if vis { Color::rgba(10, 132, 255, 0.35) } else { card_border },
                    );
                    surf.draw_text(
                        gfx,
                        p.label(),
                        bx + 10.0,
                        by,
                        bw - 66.0,
                        34.0,
                        12.0,
                        FontWeight::SemiBold,
                        TextAlign::Left,
                        if vis { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.4) },
                        false,
                    );
                    surf.draw_text(gfx, "↑", bx + bw - 54.0, by, 22.0, 34.0, 12.0, FontWeight::Bold, TextAlign::Center, Color::rgba(255, 255, 255, 0.65), false);
                    hits.push(HitItem { x: bx + bw - 54.0, y: by, w: 22.0, h: 34.0, id: "page_up", arg: idx });
                    surf.draw_text(
                        gfx,
                        if vis { "ON" } else { "OFF" },
                        bx + bw - 32.0,
                        by,
                        28.0,
                        34.0,
                        10.5,
                        FontWeight::Bold,
                        TextAlign::Center,
                        if vis { Color::rgb(48, 199, 89) } else { Color::rgba(255, 255, 255, 0.35) },
                        false,
                    );
                    hits.push(HitItem { x: bx + bw - 32.0, y: by, w: 30.0, h: 34.0, id: "page_toggle", arg: idx });
                }
            }
            SettingsTab::MusicToday => {
                draw_toggle(&mut hits, &mut y, "Synced lyrics (LRCLIB)", "Automatically fetch and highlight live lyrics", s.lyrics, "lyrics", 0);
                draw_pills(
                    &mut hits,
                    &mut y,
                    "Show lyrics earlier",
                    &[("Off", 0), ("0.3s", 300), ("0.6s", 600), ("1.0s", 1000)],
                    s.lyrics_earlier as usize,
                    "lyrics_earlier",
                );
                draw_toggle(&mut hits, &mut y, "Today page", "Show Today schedule & notification summary", s.today_page, "today_page", 0);
                draw_toggle(&mut hits, &mut y, "Notification pills", "Show live notch toast when notifications arrive", s.notifications, "notifs", 0);
                draw_toggle(&mut hits, &mut y, "Notification preview", "Show message body inside notification pills", s.notification_preview, "notif_prev", 0);
            }
            SettingsTab::Widgets => {
                draw_toggle(&mut hits, &mut y, "Widgets page", "Show two live widget cards in the notch", s.widgets_page, "widgets_page", 0);
                let left_name = WIDGET_CATALOG.iter().find(|(id, _)| *id == s.widget_left).map(|(_, n)| *n).unwrap_or("Weather");
                let right_name = WIDGET_CATALOG.iter().find(|(id, _)| *id == s.widget_right).map(|(_, n)| *n).unwrap_or("Battery");
                for (lbl, id) in [
                    (format!("Left widget: {} (click to cycle)", left_name), "widget_left"),
                    (format!("Right widget: {} (click to cycle)", right_name), "widget_right"),
                    (format!("World Clock 1: {} (click to cycle)", s.widget_city1), "city1"),
                    (format!("World Clock 2: {} (click to cycle)", s.widget_city2), "city2"),
                    (format!("Countdown target: {} (click to cycle)", s.widget_event), "cd_event"),
                ] {
                    surf.fill_round_rect(cx, y, cw, 48.0, 12.0, card_graphite);
                    surf.stroke_round_rect(cx, y, cw, 48.0, 12.0, 0.8, card_border);
                    surf.draw_text(gfx, &lbl, cx + 13.0, y, cw - 26.0, 48.0, 12.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
                    hits.push(HitItem { x: cx, y, w: cw, h: 48.0, id, arg: 0 });
                    y += 54.0;
                }
            }
            SettingsTab::AiShortcuts => {
                draw_pills(
                    &mut hits,
                    &mut y,
                    "AI Provider",
                    &[("Gemini", 0), ("OpenAI-compat", 1)],
                    if s.ai_provider == AiProvider::OpenAiCompat { 1 } else { 0 },
                    "ai_prov",
                );
                surf.fill_round_rect(cx, y, cw, 58.0, 12.0, card_graphite);
                surf.stroke_round_rect(cx, y, cw, 58.0, 12.0, 0.8, card_border);
                let key_lbl = if has_ai_key { "API key: Saved (DPAPI encrypted)" } else { "API key: Not connected — copy key & click Paste" };
                surf.draw_text(gfx, key_lbl, cx + 13.0, y + 7.0, cw - 110.0, 22.0, 12.5, FontWeight::SemiBold, TextAlign::Left, if has_ai_key { Color::rgb(48, 199, 89) } else { Color::rgb(255, 214, 10) }, false);
                let sub = if !self.key_status.is_empty() { &self.key_status } else { "Free Gemini key: aistudio.google.com" };
                surf.draw_text(gfx, sub, cx + 13.0, y + 30.0, cw - 110.0, 18.0, 10.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
                surf.fill_round_rect(cx + cw - 92.0, y + 14.0, 80.0, 30.0, 15.0, Color::rgb(10, 132, 255));
                surf.draw_text(gfx, "Paste Key", cx + cw - 92.0, y + 14.0, 80.0, 30.0, 11.5, FontWeight::Bold, TextAlign::Center, Color::rgb(255, 255, 255), false);
                hits.push(HitItem { x: cx + cw - 92.0, y: y + 14.0, w: 80.0, h: 30.0, id: "paste_key", arg: 0 });
                y += 64.0;

                for (lbl, val, idx) in [
                    ("Ask AI shortcut", &s.hk_ask, 0usize),
                    ("Selected text AI", &s.hk_sel, 1),
                    ("Smart OCR shortcut", &s.hk_ocr, 2),
                    ("Quick note shortcut", &s.hk_note, 3),
                ] {
                    surf.fill_round_rect(cx, y, cw, 46.0, 12.0, card_graphite);
                    surf.stroke_round_rect(cx, y, cw, 46.0, 12.0, 0.8, card_border);
                    surf.draw_text(gfx, lbl, cx + 13.0, y, 200.0, 46.0, 12.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
                    let cap_txt = if self.capturing_hk == Some(idx) { "Press shortcut..." } else { val.as_str() };
                    surf.fill_round_rect(cx + cw - 166.0, y + 9.0, 154.0, 28.0, 9.0, if self.capturing_hk == Some(idx) { Color::rgba(10, 132, 255, 0.35) } else { pill_graphite });
                    surf.stroke_round_rect(cx + cw - 166.0, y + 9.0, 154.0, 28.0, 9.0, 0.7, pill_border);
                    surf.draw_text(gfx, cap_txt, cx + cw - 166.0, y + 9.0, 154.0, 28.0, 11.5, FontWeight::Medium, TextAlign::Center, Color::rgb(255, 255, 255), false);
                    hits.push(HitItem { x: cx + cw - 166.0, y: y + 9.0, w: 154.0, h: 28.0, id: "hk", arg: idx });
                    y += 52.0;
                }
                if let Some(err) = self.hk_errors.first() {
                    surf.draw_text(gfx, err, cx, y, cw, 20.0, 11.0, FontWeight::Regular, TextAlign::Left, Color::rgb(255, 69, 59), false);
                }
            }
            SettingsTab::TodoNotes => {
                draw_toggle(&mut hits, &mut y, "Task reminders", "Alert in the notch when a scheduled task starts", s.todo_start, "todo_start", 0);
                draw_pills(&mut hits, &mut y, "Snooze duration", &[("5m", 5), ("10m", 10), ("15m", 15)], s.snooze as usize, "snooze");
                draw_toggle(&mut hits, &mut y, "Week starts on Monday", "Calendar grid starts on Monday", s.week_monday, "week_mon", 0);
                surf.fill_round_rect(cx, y, cw, 58.0, 12.0, card_graphite);
                surf.stroke_round_rect(cx, y, cw, 58.0, 12.0, 0.8, card_border);
                let cal_lbl = if cal_connected { "Google Calendar: Connected (Free!)" } else { "Google Calendar: Copy iCal URL & click Paste" };
                surf.draw_text(gfx, cal_lbl, cx + 13.0, y + 7.0, cw - 115.0, 22.0, 12.5, FontWeight::SemiBold, TextAlign::Left, if cal_connected { Color::rgb(48, 199, 89) } else { Color::rgb(255, 255, 255) }, false);
                let sub = if !self.cal_status.is_empty() { &self.cal_status } else { "Events appear inside To-do & expanded Month Calendar" };
                surf.draw_text(gfx, sub, cx + 13.0, y + 30.0, cw - 115.0, 18.0, 10.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
                surf.fill_round_rect(cx + cw - 96.0, y + 14.0, 84.0, 30.0, 15.0, Color::rgb(48, 199, 89));
                surf.draw_text(gfx, "Paste iCal", cx + cw - 96.0, y + 14.0, 84.0, 30.0, 11.5, FontWeight::Bold, TextAlign::Center, Color::rgb(8, 28, 12), false);
                hits.push(HitItem { x: cx + cw - 96.0, y: y + 14.0, w: 84.0, h: 30.0, id: "paste_ical", arg: 0 });
                y += 64.0;

                draw_toggle(&mut hits, &mut y, "Drop text to Notes", "Dropping selected text on Notes creates a note", s.notes_drop, "notes_drop", 0);
                draw_toggle(&mut hits, &mut y, "Save Smart OCR as note", "Automatically save OCR grabs into Notes", s.notes_ocr, "notes_ocr", 0);
                draw_toggle(&mut hits, &mut y, "Start new notes as checklist", "Begin new notes with [ ] checkboxes", s.notes_checklist, "notes_chk", 0);
            }
            SettingsTab::PomoWater => {
                draw_pills(&mut hits, &mut y, "Focus duration", &[("15m", 15), ("25m", 25), ("45m", 45), ("60m", 60)], s.focus_min as usize, "focus");
                draw_pills(&mut hits, &mut y, "Short break", &[("3m", 3), ("5m", 5), ("10m", 10)], s.short_break_min as usize, "short_brk");
                draw_pills(&mut hits, &mut y, "Long break", &[("10m", 10), ("15m", 15), ("20m", 20), ("30m", 30)], s.long_break_min as usize, "long_brk");
                draw_toggle(&mut hits, &mut y, "Reminder chimes", "Play gentle sound for Pomodoro, Water & To-do", s.sound, "sound", 0);
                draw_pills(&mut hits, &mut y, "Daily water goal", &[("1.5L", 1500), ("2.0L", 2000), ("2.5L", 2500), ("3.0L", 3000)], water_goal_ml as usize, "water_goal");
            }
            SettingsTab::PrayerShelf => {
                draw_toggle(&mut hits, &mut y, "Show Prayer page", "Offline astronomical prayer schedule in notch", s.prayer, "prayer", 0);
                draw_toggle(&mut hits, &mut y, "Pause media at prayer time", "Pause music automatically at prayer time", s.prayer_pause_media, "prayer_pause", 0);
                surf.fill_round_rect(cx, y, cw, 48.0, 12.0, card_graphite);
                surf.stroke_round_rect(cx, y, cw, 48.0, 12.0, 0.8, card_border);
                surf.draw_text(gfx, &format!("City: {} (click to cycle)", s.prayer_city), cx + 13.0, y, cw - 26.0, 48.0, 12.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
                hits.push(HitItem { x: cx, y, w: cw, h: 48.0, id: "prayer_city", arg: 0 });
                y += 54.0;

                let mname = PRAYER_METHODS.get(s.prayer_method).map(|m| m.name).unwrap_or("Kemenag RI");
                surf.fill_round_rect(cx, y, cw, 48.0, 12.0, card_graphite);
                surf.stroke_round_rect(cx, y, cw, 48.0, 12.0, 0.8, card_border);
                surf.draw_text(gfx, &format!("Method: {} (click to cycle)", mname), cx + 13.0, y, cw - 26.0, 48.0, 12.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
                hits.push(HitItem { x: cx, y, w: cw, h: 48.0, id: "prayer_method", arg: 0 });
                y += 56.0;

                draw_toggle(&mut hits, &mut y, "Clear Shelf on launch", "Start every session with an empty file shelf", s.shelf_clear, "shelf_clear", 0);
                draw_toggle(&mut hits, &mut y, "Keep Clipboard history", "Save clipboard entries locally between restarts", s.clipboard_keep, "clip_keep", 0);
                draw_pills(&mut hits, &mut y, "Clipboard history limit", &[("15", 15), ("30", 30), ("50", 50), ("100", 100)], s.clipboard_max as usize, "clip_max");
            }
            SettingsTab::HudAbout => {
                draw_toggle(&mut hits, &mut y, "Volume & Caps Lock HUD", "Show notch pill on volume & Caps Lock changes", s.hud_volume, "hud_vol", 0);
                draw_toggle(&mut hits, &mut y, "Input language HUD", "Show keyboard layout changes in the notch", s.hud_language, "hud_lang", 0);
                draw_toggle(&mut hits, &mut y, "Battery & Wi-Fi popups", "Charger, low battery, and network pills", s.popup_battery, "pop_bat", 0);
                draw_toggle(&mut hits, &mut y, "Bluetooth audio popup", "Show popup when headphones or earbuds connect", s.popup_bluetooth, "pop_bt", 0);

                surf.fill_round_rect(cx, y + 6.0, cw, 122.0, 13.0, card_graphite);
                surf.stroke_round_rect(cx, y + 6.0, cw, 122.0, 13.0, 0.85, Color::rgba(140, 217, 255, 0.22));
                surf.draw_text(gfx, &format!("DexNotch v{} — Open Source Living Notch", APP_VERSION), cx + 14.0, y + 14.0, cw - 28.0, 22.0, 14.0, FontWeight::Bold, TextAlign::Left, Color::rgb(140, 217, 255), false);
                surf.draw_text(gfx, "Built in pure Rust + Direct2D/DirectComposition for Windows.\nEvery feature unlocked 100% free (MIT License) by DexLab.", cx + 14.0, y + 40.0, cw - 28.0, 38.0, 11.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.8), true);
                for (bx_off, lbl, id) in [(14.0, "Feature Tour", "tour"), (130.0, "Data Folder", "data_dir"), (246.0, "GitHub Repo", "github")] {
                    surf.fill_round_rect(cx + bx_off, y + 88.0, 106.0, 26.0, 13.0, pill_graphite);
                    surf.stroke_round_rect(cx + bx_off, y + 88.0, 106.0, 26.0, 13.0, 0.7, pill_border);
                    surf.draw_text(gfx, lbl, cx + bx_off, y + 88.0, 106.0, 26.0, 11.5, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
                    hits.push(HitItem { x: cx + bx_off, y: y + 88.0, w: 106.0, h: 26.0, id, arg: 0 });
                }
            }
        }

        if clip_pushed {
            surf.pop_clip();
        }
        self.hits = hits;
        let _ = surf.end_draw();
    }

    pub fn handle_click(&mut self, x: f32, y: f32, s: &mut Settings) -> SettingsAction {
        let hit = self
            .hits
            .iter()
            .find(|h| rect_contains(h.x, h.y, h.w, h.h, x, y))
            .cloned();

        let Some(h) = hit else { return SettingsAction::None };
        let mut action = SettingsAction::None;
        match h.id {
            "close" => {
                self.visible = false;
                self.capturing_hk = None;
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                return SettingsAction::None;
            }
            "tab" => {
                if let Some((t, _)) = SettingsTab::all().get(h.arg) {
                    self.tab = *t;
                    self.scroll_y = 0.0;
                    self.capturing_hk = None;
                }
            }
            "startup" => {
                s.startup = !s.startup;
                set_startup_enabled(s.startup);
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "size" => {
                s.size = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: true };
            }
            "style" => {
                s.notch_style = if h.arg == 1 { NotchStyle::Floating } else { NotchStyle::Classic };
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: true };
            }
            "theme" => {
                s.theme = match h.arg {
                    1 => NotchTheme::Glass,
                    2 => NotchTheme::Graphite,
                    3 => NotchTheme::Grey,
                    4 => NotchTheme::Midnight,
                    _ => NotchTheme::DarkBlack,
                };
                s.glass = s.theme == NotchTheme::Glass;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "glass" => {
                s.glass = !s.glass;
                if s.glass && s.theme == NotchTheme::DarkBlack {
                    s.theme = NotchTheme::Glass;
                } else if !s.glass && s.theme == NotchTheme::Glass {
                    s.theme = NotchTheme::DarkBlack;
                }
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "glass_tint" => {
                s.glass_tint = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "minimal" => {
                s.minimal = !s.minimal;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: true };
            }
            "pet" => {
                s.pet = !s.pet;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "hide_fs" => {
                s.hide_fullscreen = !s.hide_fullscreen;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "display" => {
                s.display = h.arg;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: true };
            }
            "open_click" => {
                s.open_click = !s.open_click;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "clock_ring" => {
                s.show_clock = !s.show_clock;
                s.status_ring = s.show_clock;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "page_icons" => {
                s.page_icons = !s.page_icons;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "fast_anim" => {
                s.fast_animations = !s.fast_animations;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "page_up" => {
                if h.arg > 0 && h.arg < s.page_order.len() {
                    s.page_order.swap(h.arg, h.arg - 1);
                    action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
                }
            }
            "page_toggle" => {
                if let Some(&p) = s.page_order.get(h.arg) {
                    match p {
                        PageId::Today => {
                            s.today_page = !s.today_page;
                            if s.today_page { s.page_hidden.retain(|x| *x != p); }
                        }
                        PageId::Widgets => {
                            s.widgets_page = !s.widgets_page;
                            if s.widgets_page { s.page_hidden.retain(|x| *x != p); }
                        }
                        PageId::Prayer => {
                            s.prayer = !s.prayer;
                            if s.prayer { s.page_hidden.retain(|x| *x != p); }
                        }
                        _ => {
                            if let Some(pos) = s.page_hidden.iter().position(|x| *x == p) {
                                s.page_hidden.remove(pos);
                            } else {
                                s.page_hidden.push(p);
                            }
                        }
                    }
                    action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
                }
            }
            "lyrics" => {
                s.lyrics = !s.lyrics;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "lyrics_earlier" => {
                s.lyrics_earlier = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "today_page" => {
                s.today_page = !s.today_page;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "notifs" => {
                s.notifications = !s.notifications;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "notif_prev" => {
                s.notification_preview = !s.notification_preview;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "widgets_page" => {
                s.widgets_page = !s.widgets_page;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "widget_left" => {
                let idx = WIDGET_CATALOG.iter().position(|(id, _)| *id == s.widget_left).unwrap_or(0);
                s.widget_left = WIDGET_CATALOG[(idx + 1) % WIDGET_CATALOG.len()].0.to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "widget_right" => {
                let idx = WIDGET_CATALOG.iter().position(|(id, _)| *id == s.widget_right).unwrap_or(1);
                s.widget_right = WIDGET_CATALOG[(idx + 1) % WIDGET_CATALOG.len()].0.to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "city1" => {
                let idx = CITIES.iter().position(|c| c.name == s.widget_city1).unwrap_or(0);
                s.widget_city1 = CITIES[(idx + 1) % CITIES.len()].name.to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "city2" => {
                let idx = CITIES.iter().position(|c| c.name == s.widget_city2).unwrap_or(0);
                s.widget_city2 = CITIES[(idx + 1) % CITIES.len()].name.to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "cd_event" => {
                const EVENTS: &[&str] = &["New Year", "Christmas", "Independence Day", "Ramadan", "Eid al-Fitr", "Eid al-Adha"];
                let idx = EVENTS.iter().position(|&e| e == s.widget_event).unwrap_or(0);
                s.widget_event = EVENTS[(idx + 1) % EVENTS.len()].to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "ai_prov" => {
                s.ai_provider = if h.arg == 1 { AiProvider::OpenAiCompat } else { AiProvider::Gemini };
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "paste_key" => return SettingsAction::PasteAiKey,
            "hk" => self.capturing_hk = Some(h.arg),
            "todo_start" => {
                s.todo_start = !s.todo_start;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "snooze" => {
                s.snooze = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "week_mon" => {
                s.week_monday = !s.week_monday;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "paste_ical" => return SettingsAction::PasteCalendarLink,
            "notes_drop" => {
                s.notes_drop = !s.notes_drop;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "notes_ocr" => {
                s.notes_ocr = !s.notes_ocr;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "notes_chk" => {
                s.notes_checklist = !s.notes_checklist;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "focus" => {
                s.focus_min = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "short_brk" => {
                s.short_break_min = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "long_brk" => {
                s.long_break_min = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "sound" => {
                s.sound = !s.sound;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "water_goal" => return SettingsAction::UpdateWaterGoal(h.arg as i32),
            "prayer" => {
                s.prayer = !s.prayer;
                if s.prayer { s.page_hidden.retain(|x| *x != PageId::Prayer); }
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "prayer_pause" => {
                s.prayer_pause_media = !s.prayer_pause_media;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "prayer_city" => {
                let idx = CITIES.iter().position(|c| c.name == s.prayer_city).unwrap_or(0);
                s.prayer_city = CITIES[(idx + 1) % CITIES.len()].name.to_string();
                s.prayer_location = "city".into();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "prayer_method" => {
                s.prayer_method = (s.prayer_method + 1) % PRAYER_METHODS.len();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "shelf_clear" => {
                s.shelf_clear = !s.shelf_clear;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "clip_keep" => {
                s.clipboard_keep = !s.clipboard_keep;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "clip_max" => {
                s.clipboard_max = h.arg as i32;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "hud_vol" => {
                s.hud_volume = !s.hud_volume;
                s.hud_brightness = s.hud_volume;
                s.hud_caps = s.hud_volume;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "hud_lang" => {
                s.hud_language = !s.hud_language;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "pop_bat" => {
                s.popup_battery = !s.popup_battery;
                s.popup_wifi = s.popup_battery;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "pop_bt" => {
                s.popup_bluetooth = !s.popup_bluetooth;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "tour" => return SettingsAction::OpenTour,
            "data_dir" => return SettingsAction::OpenDataFolder,
            "github" => open_target(APP_URL),
            _ => {}
        }
        s.save();
        action
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsWindow;
    match msg {
        WM_LBUTTONDOWN if !ptr.is_null() => {
            let sw = &mut *ptr;
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let hit_any = sw.hits.iter().any(|h| rect_contains(h.x, h.y, h.w, h.h, x, y));
            if hit_any {
                let _ = PostMessageW(sw.main_hwnd, WM_APP + 51, wparam, lparam);
            } else {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL if !ptr.is_null() => {
            let sw = &mut *ptr;
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            sw.scroll_y = (sw.scroll_y - (delta as f32 / 120.0) * 36.0).clamp(0.0, 280.0);
            let _ = PostMessageW(sw.main_hwnd, WM_APP + 53, WPARAM(1), LPARAM(0));
            LRESULT(0)
        }
        WM_KEYDOWN if !ptr.is_null() => {
            let sw = &mut *ptr;
            if let Some(hk_idx) = sw.capturing_hk {
                let vk = wparam.0 as u32;
                if vk == VK_ESCAPE.0 as u32 {
                    sw.capturing_hk = None;
                    let _ = PostMessageW(sw.main_hwnd, WM_APP + 53, WPARAM(1), LPARAM(0));
                } else {
                    let mut mods = 0u32;
                    if (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= windows::Win32::UI::Input::KeyboardAndMouse::MOD_CONTROL.0;
                    }
                    if (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= windows::Win32::UI::Input::KeyboardAndMouse::MOD_ALT.0;
                    }
                    if (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
                        mods |= windows::Win32::UI::Input::KeyboardAndMouse::MOD_SHIFT.0;
                    }
                    if let Some(fmt) = format_hotkey(mods, vk) {
                        let _ = PostMessageW(
                            sw.main_hwnd,
                            WM_APP + 52,
                            WPARAM(hk_idx),
                            LPARAM(Box::into_raw(Box::new(fmt)) as isize),
                        );
                        sw.capturing_hk = None;
                    }
                }
            } else if wparam.0 == VK_ESCAPE.0 as usize {
                sw.visible = false;
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                (*ptr).visible = false;
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let _ = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[allow(dead_code)]
fn _unused() {
    let _ = get_clipboard_text;
}
