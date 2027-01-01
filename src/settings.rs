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

use crate::config::{
    AiProvider, NotchStyle, NotchTheme, PageId, Settings, StatusRingMode, APP_SITE_URL, APP_URL,
    APP_VERSION,
};
use crate::gfx::{
    rect_contains, Color, FontWeight, GfxContext, GradStop, TextAlign, WindowSurface,
};
use crate::hotkey::format_hotkey;
use crate::prayer::{CITIES, PRAYER_METHODS};
use crate::system::{get_clipboard_text, open_target, set_startup_enabled, MonitorInfo};
use crate::widgets::WIDGET_CATALOG;

const SET_W: u32 = 668;
const SET_H: u32 = 580;
const SIDEBAR_W: f32 = 192.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Display,
    Pages,
    Appearance,
    MusicLyrics,
    Notifications,
    Widgets,
    AskAi,
    Todo,
    Notes,
    Pomodoro,
    Water,
    Prayer,
    Shelf,
    HudPopups,
    About,
}

impl SettingsTab {
    fn sidebar_main() -> &'static [(SettingsTab, &'static str)] {
        &[
            (SettingsTab::General, "General"),
            (SettingsTab::Display, "Display"),
            (SettingsTab::Pages, "Pages"),
            (SettingsTab::Appearance, "Appearance"),
            (SettingsTab::MusicLyrics, "Music and lyrics"),
            (SettingsTab::Notifications, "Notifications"),
            (SettingsTab::Widgets, "Widgets"),
            (SettingsTab::AskAi, "Ask AI"),
            (SettingsTab::Todo, "To-do"),
            (SettingsTab::Notes, "Notes"),
            (SettingsTab::Pomodoro, "Pomodoro"),
            (SettingsTab::Water, "Water"),
            (SettingsTab::Prayer, "Prayer"),
            (SettingsTab::Shelf, "Shelf & Clipboard"),
            (SettingsTab::HudPopups, "HUD & popups"),
        ]
    }

    fn all_by_index() -> &'static [SettingsTab] {
        &[
            SettingsTab::General,
            SettingsTab::Display,
            SettingsTab::Pages,
            SettingsTab::Appearance,
            SettingsTab::MusicLyrics,
            SettingsTab::Notifications,
            SettingsTab::Widgets,
            SettingsTab::AskAi,
            SettingsTab::Todo,
            SettingsTab::Notes,
            SettingsTab::Pomodoro,
            SettingsTab::Water,
            SettingsTab::Prayer,
            SettingsTab::Shelf,
            SettingsTab::HudPopups,
            SettingsTab::About,
        ]
    }

    fn title(&self) -> &'static str {
        match self {
            SettingsTab::General => "General",
            SettingsTab::Display => "Display",
            SettingsTab::Pages => "Pages",
            SettingsTab::Appearance => "Appearance",
            SettingsTab::MusicLyrics => "Music and lyrics",
            SettingsTab::Notifications => "Notifications",
            SettingsTab::Widgets => "Widgets",
            SettingsTab::AskAi => "Ask AI",
            SettingsTab::Todo => "To-do",
            SettingsTab::Notes => "Notes",
            SettingsTab::Pomodoro => "Pomodoro",
            SettingsTab::Water => "Water",
            SettingsTab::Prayer => "Prayer",
            SettingsTab::Shelf => "Shelf & Clipboard",
            SettingsTab::HudPopups => "HUD & popups",
            SettingsTab::About => "About",
        }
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
    CheckUpdates,
    InstallUpdate,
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

/// Settings window matching Nusa 1:1 with Obsidian-Graphite curves, colored sidebar icon tiles,
/// electric-blue toggles, and OTA auto-update controls.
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
    pub update_has_new: bool,
    pub update_ver: String,
    pub update_status: String,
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
                update_has_new: false,
                update_ver: String::new(),
                update_status: String::new(),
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
        let mut hits = Vec::new();
        let Some(surf) = self.surface.as_ref() else { return };
        let w = SET_W as f32;
        let h = SET_H as f32;
        surf.update_glass_clip(gfx, 0.0, 0.0, w, h, 14.0, 0.97);
        surf.begin_draw();

        // Pure Obsidian Black + Graphite Curves palette (matching 1:1 Nusa structure, enhanced blacks)
        let bg_obsidian = Color::rgb(9, 10, 13);
        let sidebar_bg = Color::rgb(13, 14, 18);
        let grp_top = Color::rgb(24, 25, 31);
        let grp_bot = Color::rgb(19, 20, 25);
        let grp_border = Color::rgba(255, 255, 255, 0.068);
        let divider_col = Color::rgba(255, 255, 255, 0.055);
        let track_bg = Color::rgb(14, 15, 19);
        let track_border = Color::rgba(255, 255, 255, 0.06);
        let thumb_top = Color::rgb(52, 54, 64);
        let thumb_bot = Color::rgb(40, 42, 50);
        let thumb_border = Color::rgba(255, 255, 255, 0.14);
        let blue_on = Color::rgb(10, 132, 255);

        // Main right content surface + delicate top sheen
        surf.fill_round_rect(0.0, 0.0, w, h, 14.0, bg_obsidian);
        surf.fill_round_rect_grad(
            SIDEBAR_W,
            0.0,
            w - SIDEBAR_W,
            96.0,
            14.0,
            SIDEBAR_W,
            0.0,
            SIDEBAR_W,
            96.0,
            &[
                GradStop { pos: 0.0, color: Color::rgba(255, 255, 255, 0.024) },
                GradStop { pos: 1.0, color: Color::rgba(255, 255, 255, 0.0) },
            ],
        );

        // Left sidebar
        surf.fill_round_rect(0.0, 0.0, SIDEBAR_W, h, 14.0, sidebar_bg);
        surf.fill_round_rect(SIDEBAR_W - 14.0, 0.0, 14.0, h, 0.0, sidebar_bg);
        surf.draw_line(SIDEBAR_W, 1.0, SIDEBAR_W, h - 1.0, 0.75, Color::rgba(255, 255, 255, 0.06));
        surf.stroke_round_rect_rim(0.5, 0.5, w - 1.0, h - 1.0, 14.0, 1.0, 0.78);

        // Top-left macOS red close dot (clean chrome matching 1:1 screenshot)
        surf.fill_circle(16.0, 13.5, 5.5, Color::rgb(255, 95, 87));
        hits.push(HitItem {
            x: 8.0,
            y: 5.0,
            w: 18.0,
            h: 18.0,
            id: "close",
            arg: 0,
        });

        // Top Pro Banner Card (`DexNotch Pro · All Pro free`) matching 1:1 screenshot card
        surf.fill_round_rect(10.0, 27.0, SIDEBAR_W - 20.0, 44.0, 10.0, Color::rgb(22, 23, 29));
        surf.stroke_round_rect(10.0, 27.0, SIDEBAR_W - 20.0, 44.0, 10.0, 0.75, Color::rgba(255, 255, 255, 0.075));
        surf.fill_round_rect_grad(
            18.0,
            35.0,
            28.0,
            28.0,
            7.0,
            18.0,
            35.0,
            46.0,
            63.0,
            &[
                GradStop { pos: 0.0, color: Color::rgb(37, 99, 235) },
                GradStop { pos: 1.0, color: Color::rgb(99, 102, 241) },
            ],
        );
        // 4-point sparkle icon inside app tile
        surf.fill_polygon(
            gfx,
            &[
                (32.0, 41.5),
                (34.0, 47.0),
                (39.5, 49.0),
                (34.0, 51.0),
                (32.0, 56.5),
                (30.0, 51.0),
                (24.5, 49.0),
                (30.0, 47.0),
            ],
            Color::rgb(255, 255, 255),
        );
        surf.draw_text(
            gfx,
            "DexNotch Pro",
            53.0,
            34.0,
            120.0,
            16.0,
            11.8,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        let pro_sub = if self.update_has_new {
            format!("Update v{} ›", self.update_ver)
        } else {
            format!("All Pro Free · v{}", APP_VERSION)
        };
        surf.draw_text(
            gfx,
            &pro_sub,
            53.0,
            50.0,
            120.0,
            14.0,
            9.6,
            FontWeight::Medium,
            TextAlign::Left,
            Color::rgb(96, 165, 250),
            false,
        );
        hits.push(HitItem {
            x: 10.0,
            y: 27.0,
            w: SIDEBAR_W - 20.0,
            h: 44.0,
            id: "tab",
            arg: 15, // About / Updates
        });

        // 15 Primary Sidebar Tabs (compact 28px pitch fits zero-clip inside 580px window)
        for (idx, (t, label)) in SettingsTab::sidebar_main().iter().enumerate() {
            let y = 82.0 + idx as f32 * 28.5;
            let active = *t == self.tab;
            if active {
                surf.fill_round_rect(
                    10.0,
                    y,
                    SIDEBAR_W - 20.0,
                    25.5,
                    7.5,
                    Color::rgb(34, 36, 43),
                );
                surf.stroke_round_rect(
                    10.0,
                    y,
                    SIDEBAR_W - 20.0,
                    25.5,
                    7.5,
                    0.7,
                    Color::rgba(255, 255, 255, 0.08),
                );
            }
            draw_sidebar_badge_icon(surf, gfx, *t, 16.0, y + 3.75);
            surf.draw_text(
                gfx,
                label,
                40.0,
                y,
                SIDEBAR_W - 52.0,
                25.5,
                11.8,
                if active { FontWeight::SemiBold } else { FontWeight::Regular },
                TextAlign::Left,
                if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.72) },
                false,
            );
            hits.push(HitItem {
                x: 10.0,
                y,
                w: SIDEBAR_W - 20.0,
                h: 25.5,
                id: "tab",
                arg: idx,
            });
        }

        // Bottom pinned About row (+ blue dot indicator when OTA update is available)
        surf.draw_line(14.0, h - 42.0, SIDEBAR_W - 14.0, h - 42.0, 0.7, Color::rgba(255, 255, 255, 0.06));
        let ay = h - 34.0;
        let about_active = self.tab == SettingsTab::About;
        if about_active {
            surf.fill_round_rect(10.0, ay, SIDEBAR_W - 20.0, 26.0, 7.5, Color::rgb(34, 36, 43));
        }
        draw_sidebar_badge_icon(surf, gfx, SettingsTab::About, 16.0, ay + 4.0);
        surf.draw_text(
            gfx,
            "About",
            40.0,
            ay,
            96.0,
            26.0,
            11.8,
            if about_active { FontWeight::SemiBold } else { FontWeight::Regular },
            TextAlign::Left,
            if about_active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.72) },
            false,
        );
        if self.update_has_new {
            surf.fill_circle(SIDEBAR_W - 24.0, ay + 13.0, 3.6, blue_on);
        }
        hits.push(HitItem {
            x: 10.0,
            y: ay,
            w: SIDEBAR_W - 20.0,
            h: 26.0,
            id: "tab",
            arg: 15,
        });

        // Right Pane Title
        let cx = SIDEBAR_W + 24.0;
        let cw = w - SIDEBAR_W - 48.0;
        surf.draw_text(
            gfx,
            self.tab.title(),
            cx,
            19.0,
            cw,
            28.0,
            19.5,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );

        enum GRow<'a> {
            Toggle { label: &'a str, sub: &'a str, on: bool, id: &'static str, arg: usize },
            Seg { label: &'a str, sub: &'a str, opts: &'a [(&'static str, usize)], selected: usize, id: &'static str },
            Action { label: &'a str, sub: &'a str, btn: &'a str, id: &'static str, arg: usize, highlight: bool },
        }

        let draw_toggle_pill = |rx: f32, ry: f32, on: bool| {
            let tw = 38.0;
            let th = 21.0;
            if on {
                surf.fill_round_rect_grad(
                    rx,
                    ry,
                    tw,
                    th,
                    th * 0.5,
                    rx,
                    ry,
                    rx,
                    ry + th,
                    &[
                        GradStop { pos: 0.0, color: Color::rgb(28, 146, 255) },
                        GradStop { pos: 1.0, color: blue_on },
                    ],
                );
            } else {
                surf.fill_round_rect(rx, ry, tw, th, th * 0.5, Color::rgb(46, 48, 56));
                surf.stroke_round_rect(rx, ry, tw, th, th * 0.5, 0.7, Color::rgba(255, 255, 255, 0.08));
            }
            let kx = if on { rx + tw - 10.5 } else { rx + 10.5 };
            surf.fill_circle(kx, ry + th * 0.5, 8.2, Color::rgb(255, 255, 255));
        };

        let draw_section = |hits: &mut Vec<HitItem>, y: &mut f32, title: &str, rows: &[GRow<'_>]| {
            if rows.is_empty() {
                return;
            }
            if !title.is_empty() {
                surf.draw_text(
                    gfx,
                    title,
                    cx + 2.0,
                    *y,
                    cw,
                    16.0,
                    10.8,
                    FontWeight::SemiBold,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.44),
                    false,
                );
                *y += 20.0;
            }

            let row_heights: Vec<f32> = rows
                .iter()
                .map(|r| match r {
                    GRow::Seg { sub, .. } => if sub.is_empty() { 64.0 } else { 78.0 },
                    GRow::Toggle { sub, .. } | GRow::Action { sub, .. } => {
                        if sub.is_empty() { 44.0 } else { 52.0 }
                    }
                })
                .collect();
            let card_h: f32 = row_heights.iter().sum();

            surf.fill_round_rect_grad(
                cx,
                *y,
                cw,
                card_h,
                10.5,
                cx,
                *y,
                cx,
                *y + card_h,
                &[GradStop { pos: 0.0, color: grp_top }, GradStop { pos: 1.0, color: grp_bot }],
            );
            surf.stroke_round_rect(cx, *y, cw, card_h, 10.5, 0.8, grp_border);

            let mut ry = *y;
            for (idx, row) in rows.iter().enumerate() {
                let rh = row_heights[idx];
                if idx > 0 {
                    surf.draw_line(cx + 14.0, ry, cx + cw - 14.0, ry, 0.7, divider_col);
                }
                match row {
                    GRow::Toggle { label, sub, on, id, arg } => {
                        let ty = if sub.is_empty() { ry + 11.5 } else { ry + 8.5 };
                        surf.draw_text(
                            gfx,
                            label,
                            cx + 14.0,
                            ty,
                            cw - 76.0,
                            18.0,
                            12.4,
                            FontWeight::Medium,
                            TextAlign::Left,
                            Color::rgb(248, 249, 252),
                            false,
                        );
                        if !sub.is_empty() {
                            surf.draw_text(
                                gfx,
                                sub,
                                cx + 14.0,
                                ry + 26.5,
                                cw - 76.0,
                                15.0,
                                10.0,
                                FontWeight::Regular,
                                TextAlign::Left,
                                Color::rgba(255, 255, 255, 0.48),
                                false,
                            );
                        }
                        let tx = cx + cw - 52.0;
                        let tsy = ry + (rh - 21.0) * 0.5;
                        draw_toggle_pill(tx, tsy, *on);
                        if ry + rh >= 56.0 && ry <= h - 10.0 {
                            hits.push(HitItem { x: tx - 6.0, y: ry, w: 60.0, h: rh, id, arg: *arg });
                        }
                    }
                    GRow::Seg { label, sub, opts, selected, id } => {
                        surf.draw_text(
                            gfx,
                            label,
                            cx + 14.0,
                            ry + 8.0,
                            cw - 28.0,
                            17.0,
                            12.4,
                            FontWeight::Medium,
                            TextAlign::Left,
                            Color::rgb(248, 249, 252),
                            false,
                        );
                        if !sub.is_empty() {
                            surf.draw_text(
                                gfx,
                                sub,
                                cx + 14.0,
                                ry + 24.5,
                                cw - 28.0,
                                14.0,
                                10.0,
                                FontWeight::Regular,
                                TextAlign::Left,
                                Color::rgba(255, 255, 255, 0.48),
                                false,
                            );
                        }
                        let n = opts.len().max(1) as f32;
                        let tr_x = cx + 14.0;
                        let tr_w = cw - 28.0;
                        let tr_y = ry + rh - 31.0;
                        let tr_h = 23.0;
                        surf.fill_round_rect(tr_x, tr_y, tr_w, tr_h, 7.0, track_bg);
                        surf.stroke_round_rect(tr_x, tr_y, tr_w, tr_h, 7.0, 0.65, track_border);
                        let ow = (tr_w - 4.0) / n;
                        for (oi, (olbl, oval)) in opts.iter().enumerate() {
                            let bx = tr_x + 2.0 + oi as f32 * ow;
                            let active = *selected == *oval;
                            if active {
                                surf.fill_round_rect_grad(
                                    bx,
                                    tr_y + 2.0,
                                    ow,
                                    tr_h - 4.0,
                                    5.5,
                                    bx,
                                    tr_y,
                                    bx,
                                    tr_y + tr_h,
                                    &[
                                        GradStop { pos: 0.0, color: thumb_top },
                                        GradStop { pos: 1.0, color: thumb_bot },
                                    ],
                                );
                                surf.stroke_round_rect(bx, tr_y + 2.0, ow, tr_h - 4.0, 5.5, 0.65, thumb_border);
                            }
                            surf.draw_text(
                                gfx,
                                olbl,
                                bx,
                                tr_y + 1.0,
                                ow,
                                tr_h - 2.0,
                                10.6,
                                if active { FontWeight::SemiBold } else { FontWeight::Regular },
                                TextAlign::Center,
                                if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.56) },
                                false,
                            );
                            if ry + rh >= 56.0 && ry <= h - 10.0 {
                                hits.push(HitItem { x: bx, y: tr_y, w: ow, h: tr_h, id, arg: *oval });
                            }
                        }
                    }
                    GRow::Action { label, sub, btn, id, arg, highlight } => {
                        let ty = if sub.is_empty() { ry + 11.5 } else { ry + 8.5 };
                        surf.draw_text(
                            gfx,
                            label,
                            cx + 14.0,
                            ty,
                            cw - 134.0,
                            18.0,
                            12.4,
                            FontWeight::Medium,
                            TextAlign::Left,
                            Color::rgb(248, 249, 252),
                            false,
                        );
                        if !sub.is_empty() {
                            surf.draw_text(
                                gfx,
                                sub,
                                cx + 14.0,
                                ry + 26.5,
                                cw - 134.0,
                                15.0,
                                10.0,
                                FontWeight::Regular,
                                TextAlign::Left,
                                Color::rgba(255, 255, 255, 0.48),
                                false,
                            );
                        }
                        let bw = 104.0;
                        let bh = 25.0;
                        let bx = cx + cw - bw - 14.0;
                        let by = ry + (rh - bh) * 0.5;
                        if *highlight {
                            surf.fill_round_rect_grad(
                                bx,
                                by,
                                bw,
                                bh,
                                7.5,
                                bx,
                                by,
                                bx + bw,
                                by + bh,
                                &[
                                    GradStop { pos: 0.0, color: Color::rgb(28, 146, 255) },
                                    GradStop { pos: 1.0, color: blue_on },
                                ],
                            );
                        } else {
                            surf.fill_round_rect(bx, by, bw, bh, 7.5, Color::rgb(42, 44, 52));
                            surf.stroke_round_rect(bx, by, bw, bh, 7.5, 0.7, Color::rgba(255, 255, 255, 0.09));
                        }
                        surf.draw_text(
                            gfx,
                            btn,
                            bx,
                            by,
                            bw,
                            bh,
                            10.6,
                            FontWeight::SemiBold,
                            TextAlign::Center,
                            Color::rgb(255, 255, 255),
                            false,
                        );
                        if ry + rh >= 56.0 && ry <= h - 10.0 {
                            hits.push(HitItem { x: bx, y: by - 4.0, w: bw, h: bh + 8.0, id, arg: *arg });
                        }
                    }
                }
                ry += rh;
            }
            *y += card_h + 15.0;
        };

        let clip_pushed = surf.push_round_clip(gfx, cx - 2.0, 54.0, cw + 4.0, h - 62.0, 4.0);
        let mut y = 60.0 - self.scroll_y;

        match self.tab {
            SettingsTab::General => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "Startup",
                    &[GRow::Toggle {
                        label: "Start with Windows",
                        sub: "Open automatically when you sign in",
                        on: s.startup,
                        id: "startup",
                        arg: 0,
                    }],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Notch",
                    &[
                        GRow::Seg {
                            label: "Size",
                            sub: "Scales notch dimensions live",
                            opts: &[("100%", 100), ("115%", 115), ("130%", 130), ("150%", 150)],
                            selected: s.size as usize,
                            id: "size",
                        },
                        GRow::Toggle {
                            label: "Minimal notch",
                            sub: "A smaller pill when nothing is playing",
                            on: s.minimal,
                            id: "minimal",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "DexNotch mascot",
                            sub: "A little friend that lives in the notch",
                            on: s.pet,
                            id: "pet",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "Time",
                            sub: "The clock beside the status ring",
                            on: s.show_clock,
                            id: "show_clock",
                            arg: 0,
                        },
                    ],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Sounds",
                    &[GRow::Toggle {
                        label: "Reminder sounds",
                        sub: "Chimes for Pomodoro, To-do and Water",
                        on: s.sound,
                        id: "sound",
                        arg: 0,
                    }],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Full screen",
                    &[GRow::Toggle {
                        label: "Hide in full screen",
                        sub: "Games, videos and slides that fill the screen",
                        on: s.hide_fullscreen,
                        id: "hide_fs",
                        arg: 0,
                    }],
                );
            }
            SettingsTab::Display => {
                let mon_name = monitors
                    .get(s.display)
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "Primary".into());
                let ring_idx = match s.status_ring {
                    StatusRingMode::Pomodoro => 0,
                    StatusRingMode::Water => 1,
                    StatusRingMode::Todo => 2,
                    StatusRingMode::Off => 3,
                };
                draw_section(
                    &mut hits,
                    &mut y,
                    "Monitor & Behavior",
                    &[
                        GRow::Action {
                            label: "Active monitor",
                            sub: &mon_name,
                            btn: "Switch",
                            id: "display",
                            arg: (s.display + 1) % monitors.len().max(1),
                            highlight: false,
                        },
                        GRow::Toggle {
                            label: "Open notch on click",
                            sub: "Disable to open smoothly on hover",
                            on: s.open_click,
                            id: "open_click",
                            arg: 0,
                        },
                    ],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Clock & Status Ring",
                    &[
                        GRow::Seg {
                            label: "Ring next to the clock",
                            sub: "Glowing ambient halo for your live focus, hydration, or tasks",
                            opts: &[("Pomodoro", 0), ("Water", 1), ("Tasks", 2), ("Off", 3)],
                            selected: ring_idx,
                            id: "status_ring_mode",
                        },
                        GRow::Toggle {
                            label: "Show clock next to ring",
                            sub: "Display local 24h time beside status ring",
                            on: s.show_clock,
                            id: "show_clock",
                            arg: 0,
                        },
                    ],
                );
            }
            SettingsTab::Pages => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "Navigation Strip",
                    &[
                        GRow::Toggle {
                            label: "Bottom icon bar on hover",
                            sub: "Show interactive page strip when hovering bottom dots",
                            on: s.page_icons,
                            id: "page_icons",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "Today Calendar page",
                            sub: "Show Weather + Google Calendar agenda tab",
                            on: s.today_page,
                            id: "today_page",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "Widgets page",
                            sub: "Show quick system, clock & moon widgets",
                            on: s.widgets_page,
                            id: "widgets_page",
                            arg: 0,
                        },
                    ],
                );

                // Page ordering card
                let all_p = [
                    PageId::Player,
                    PageId::Pomodoro,
                    PageId::Water,
                    PageId::Shelf,
                    PageId::Todo,
                    PageId::Notes,
                    PageId::Widgets,
                    PageId::Today,
                    PageId::Ask,
                    PageId::Prayer,
                ];
                surf.draw_text(
                    gfx,
                    "Visible Pages & Order",
                    cx + 2.0,
                    y,
                    cw,
                    16.0,
                    10.8,
                    FontWeight::SemiBold,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.44),
                    false,
                );
                y += 20.0;
                let row_h = 34.0;
                let ch_p = s.page_order.len().max(1) as f32 * row_h;
                surf.fill_round_rect_grad(
                    cx,
                    y,
                    cw,
                    ch_p,
                    10.5,
                    cx,
                    y,
                    cx,
                    y + ch_p,
                    &[GradStop { pos: 0.0, color: grp_top }, GradStop { pos: 1.0, color: grp_bot }],
                );
                surf.stroke_round_rect(cx, y, cw, ch_p, 10.5, 0.8, grp_border);
                for (oi, p) in s.page_order.iter().enumerate() {
                    let py_r = y + oi as f32 * row_h;
                    if oi > 0 {
                        surf.draw_line(cx + 14.0, py_r, cx + cw - 14.0, py_r, 0.7, divider_col);
                    }
                    let vis = !s.page_hidden.contains(p);
                    surf.draw_text(
                        gfx,
                        p.label(),
                        cx + 14.0,
                        py_r,
                        180.0,
                        row_h,
                        12.0,
                        FontWeight::Medium,
                        TextAlign::Left,
                        if vis { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.42) },
                        false,
                    );
                    let pidx = all_p.iter().position(|x| x == p).unwrap_or(0);
                    let bx_up = cx + cw - 122.0;
                    let bx_dn = cx + cw - 92.0;
                    for (bx, sym, act_id) in [(bx_up, "▲", "page_up"), (bx_dn, "▼", "page_dn")] {
                        surf.fill_round_rect(bx, py_r + 6.0, 24.0, 22.0, 5.5, Color::rgb(36, 38, 46));
                        surf.draw_text(
                            gfx,
                            sym,
                            bx,
                            py_r + 6.0,
                            24.0,
                            22.0,
                            9.0,
                            FontWeight::Bold,
                            TextAlign::Center,
                            Color::rgba(255, 255, 255, 0.78),
                            false,
                        );
                        if py_r + row_h >= 56.0 && py_r <= h - 10.0 {
                            hits.push(HitItem { x: bx, y: py_r + 4.0, w: 24.0, h: 26.0, id: act_id, arg: oi });
                        }
                    }
                    let tx = cx + cw - 52.0;
                    draw_toggle_pill(tx, py_r + 6.5, vis);
                    if py_r + row_h >= 56.0 && py_r <= h - 10.0 {
                        hits.push(HitItem { x: tx - 4.0, y: py_r, w: 56.0, h: row_h, id: "page_vis", arg: pidx });
                    }
                }
            }
            SettingsTab::Appearance => {
                let style_idx = if s.notch_style == NotchStyle::Floating { 1 } else { 0 };
                let theme_idx = match s.theme {
                    NotchTheme::DarkBlack => 0,
                    NotchTheme::Glass => 1,
                    NotchTheme::Graphite => 2,
                    NotchTheme::Grey => 3,
                    NotchTheme::Midnight => 4,
                };
                draw_section(
                    &mut hits,
                    &mut y,
                    "Notch Style & Surface",
                    &[
                        GRow::Seg {
                            label: "Shape",
                            sub: "Classic top-docked notch or detached floating island",
                            opts: &[("Classic Notch", 0), ("Floating Island", 1)],
                            selected: style_idx,
                            id: "style",
                        },
                        GRow::Seg {
                            label: "Theme",
                            sub: "",
                            opts: &[("Obsidian", 0), ("Glass", 1), ("Graphite", 2), ("Slate", 3), ("Midnight", 4)],
                            selected: theme_idx,
                            id: "theme",
                        },
                    ],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Glass & Onboarding",
                    &[
                        GRow::Seg {
                            label: "Glass tint",
                            sub: "",
                            opts: &[("Deep Black", 0), ("Frosted", 1), ("Graphite", 2)],
                            selected: s.glass_tint as usize,
                            id: "glass_tint",
                        },
                        GRow::Action {
                            label: "Welcome tour",
                            sub: "Replay the interactive setup walkthrough",
                            btn: "Open Tour",
                            id: "tour",
                            arg: 0,
                            highlight: false,
                        },
                    ],
                );
            }
            SettingsTab::MusicLyrics => {
                let pl_sub = if s.playlist_url.is_empty() {
                    "Current: Auto-launch active music player or Spotify".to_string()
                } else {
                    format!("Target: {}", s.playlist_url)
                };
                draw_section(
                    &mut hits,
                    &mut y,
                    "Player & Synced Lyrics",
                    &[
                        GRow::Toggle {
                            label: "Live synced lyrics",
                            sub: "Inline rolling lyrics, split player view & floating lyric card",
                            on: s.lyrics,
                            id: "lyrics",
                            arg: 0,
                        },
                        GRow::Seg {
                            label: "Lyrics timing lead",
                            sub: "Show each line slightly earlier to match vocals",
                            opts: &[("Exact", 0), ("300ms", 300), ("600ms", 600), ("1000ms", 1000)],
                            selected: s.lyrics_earlier as usize,
                            id: "lyrics_earlier",
                        },
                    ],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Playlist Opener",
                    &[
                        GRow::Action {
                            label: "Custom playlist URL",
                            sub: &pl_sub,
                            btn: "Paste Link",
                            id: "playlist_paste",
                            arg: 0,
                            highlight: true,
                        },
                        GRow::Action {
                            label: "Spotify Liked Songs",
                            sub: "Open spotify:collection:tracks from album art / icon",
                            btn: "Set Spotify",
                            id: "playlist_spotify",
                            arg: 0,
                            highlight: false,
                        },
                        GRow::Action {
                            label: "YouTube Music Playlists",
                            sub: "Open music.youtube.com playlists directly",
                            btn: "Set YT Music",
                            id: "playlist_ytm",
                            arg: 0,
                            highlight: false,
                        },
                    ],
                );
            }
            SettingsTab::Notifications => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "Windows Notification Mirror",
                    &[
                        GRow::Toggle {
                            label: "Mirror Windows notifications",
                            sub: "Show incoming toast alerts neatly inside the notch pill",
                            on: s.notifications,
                            id: "notifs",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "Show message preview",
                            sub: "Display sender and message text in closed pill alerts",
                            on: s.notification_preview,
                            id: "notif_prev",
                            arg: 0,
                        },
                    ],
                );
            }
            SettingsTab::Widgets => {
                let l_name = WIDGET_CATALOG
                    .iter()
                    .find(|w| w.0 == s.widget_left)
                    .map(|w| w.1)
                    .unwrap_or("World Clock");
                let r_name = WIDGET_CATALOG
                    .iter()
                    .find(|w| w.0 == s.widget_right)
                    .map(|w| w.1)
                    .unwrap_or("Moon");
                draw_section(
                    &mut hits,
                    &mut y,
                    "Widgets Slots (All Unlocked)",
                    &[
                        GRow::Action { label: "Left widget", sub: l_name, btn: "Cycle", id: "w_left", arg: 0, highlight: false },
                        GRow::Action { label: "Right widget", sub: r_name, btn: "Cycle", id: "w_right", arg: 0, highlight: false },
                    ],
                );
                let city1_sub = format!("Clock 1: {}", s.widget_city1);
                let city2_sub = format!("Clock 2: {}", s.widget_city2);
                draw_section(
                    &mut hits,
                    &mut y,
                    "Locations & Cities",
                    &[
                        GRow::Action { label: "Primary World Clock", sub: &city1_sub, btn: "Next City", id: "city1", arg: 0, highlight: false },
                        GRow::Action { label: "Secondary World Clock", sub: &city2_sub, btn: "Next City", id: "city2", arg: 0, highlight: false },
                    ],
                );
            }
            SettingsTab::AskAi => {
                let prov_idx = if s.ai_provider == AiProvider::OpenAiCompat { 1 } else { 0 };
                let key_lbl = if !self.key_status.is_empty() {
                    self.key_status.as_str()
                } else if has_ai_key {
                    "API key encrypted locally via Windows DPAPI"
                } else {
                    "Free Gemini key recommended · quick math offline always works"
                };
                let cal_lbl = if !self.cal_status.is_empty() {
                    self.cal_status.as_str()
                } else if cal_connected {
                    "Google Calendar ICS feed connected & syncing"
                } else {
                    "Paste your private iCal / .ics link to show today's schedule"
                };
                draw_section(
                    &mut hits,
                    &mut y,
                    "Ask DexNotch AI & Calendar",
                    &[
                        GRow::Seg {
                            label: "AI Provider",
                            sub: "",
                            opts: &[("Google Gemini", 0), ("OpenAI / Groq", 1)],
                            selected: prov_idx,
                            id: "ai_prov",
                        },
                        GRow::Action {
                            label: "API key",
                            sub: key_lbl,
                            btn: "Paste Key",
                            id: "paste_key",
                            arg: 0,
                            highlight: true,
                        },
                        GRow::Action {
                            label: "Google Calendar (.ics)",
                            sub: cal_lbl,
                            btn: "Paste ICS",
                            id: "paste_cal",
                            arg: 0,
                            highlight: false,
                        },
                    ],
                );
                let hk0_b = if self.capturing_hk == Some(0) { "Press keys..." } else { s.hk_ask.as_str() };
                let hk1_b = if self.capturing_hk == Some(1) { "Press keys..." } else { s.hk_sel.as_str() };
                draw_section(
                    &mut hits,
                    &mut y,
                    "AI Hotkeys",
                    &[
                        GRow::Action { label: "Ask DexNotch", sub: "Global prompt anywhere", btn: hk0_b, id: "hk", arg: 0, highlight: self.capturing_hk == Some(0) },
                        GRow::Action { label: "Selection AI", sub: "Rewrite / fix highlighted text", btn: hk1_b, id: "hk", arg: 1, highlight: self.capturing_hk == Some(1) },
                    ],
                );
            }
            SettingsTab::Todo => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "To-do & Calendar Behavior",
                    &[
                        GRow::Toggle {
                            label: "Week starts on Monday",
                            sub: "Used across mini & expanded monthly calendars",
                            on: s.week_monday,
                            id: "week_mon",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "Task reminders",
                            sub: "Alert pills inside notch at scheduled start time",
                            on: s.todo_start,
                            id: "todo_start",
                            arg: 0,
                        },
                        GRow::Seg {
                            label: "Snooze duration",
                            sub: "",
                            opts: &[("5 min", 5), ("10 min", 10), ("15 min", 15)],
                            selected: s.snooze as usize,
                            id: "snooze",
                        },
                    ],
                );
            }
            SettingsTab::Notes => {
                let hk3_b = if self.capturing_hk == Some(3) { "Press keys..." } else { s.hk_note.as_str() };
                draw_section(
                    &mut hits,
                    &mut y,
                    "Notch Notes",
                    &[
                        GRow::Toggle {
                            label: "Windows Screen OCR",
                            sub: "Extract & save text from any area of your screen",
                            on: s.notes_ocr,
                            id: "notes_ocr",
                            arg: 0,
                        },
                        GRow::Toggle {
                            label: "Checklists support",
                            sub: "Interactive [ ] checkboxes inside notes",
                            on: s.notes_checklist,
                            id: "notes_chk",
                            arg: 0,
                        },
                        GRow::Action {
                            label: "Quick Note shortcut",
                            sub: "Create a floating note from anywhere",
                            btn: hk3_b,
                            id: "hk",
                            arg: 3,
                            highlight: self.capturing_hk == Some(3),
                        },
                    ],
                );
            }
            SettingsTab::Pomodoro => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "Focus & Break Durations",
                    &[
                        GRow::Seg {
                            label: "Focus length",
                            sub: "",
                            opts: &[("15m", 15), ("25m", 25), ("45m", 45), ("60m", 60)],
                            selected: s.focus_min as usize,
                            id: "focus",
                        },
                        GRow::Seg {
                            label: "Short break",
                            sub: "",
                            opts: &[("3m", 3), ("5m", 5), ("10m", 10)],
                            selected: s.short_break_min as usize,
                            id: "short_brk",
                        },
                        GRow::Seg {
                            label: "Long break",
                            sub: "",
                            opts: &[("10m", 10), ("15m", 15), ("20m", 20)],
                            selected: s.long_break_min as usize,
                            id: "long_brk",
                        },
                    ],
                );
            }
            SettingsTab::Water => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "Daily Hydration Goal",
                    &[GRow::Seg {
                        label: "Daily target",
                        sub: "Syncs directly with the Water ring next to the clock",
                        opts: &[("1.5L", 1500), ("2.0L", 2000), ("2.5L", 2500), ("3.0L", 3000), ("3.5L", 3500)],
                        selected: water_goal_ml as usize,
                        id: "water_goal",
                    }],
                );
            }
            SettingsTab::Prayer => {
                let pmethod = PRAYER_METHODS.get(s.prayer_method).map(|m| m.name).unwrap_or("MWL");
                draw_section(
                    &mut hits,
                    &mut y,
                    "Adhan & Prayer Times",
                    &[
                        GRow::Toggle { label: "Enable Prayer page", sub: "Shows next prayer countdown in the notch", on: s.prayer, id: "prayer", arg: 0 },
                        GRow::Toggle { label: "Pause music during Adhan", sub: "Auto-pause playback when prayer time begins", on: s.prayer_pause_media, id: "prayer_pause", arg: 0 },
                        GRow::Action { label: "City", sub: &s.prayer_city, btn: "Next City", id: "prayer_city", arg: 0, highlight: false },
                        GRow::Action { label: "Calculation method", sub: pmethod, btn: "Switch", id: "prayer_method", arg: 0, highlight: false },
                    ],
                );
            }
            SettingsTab::Shelf => {
                let hk2_b = if self.capturing_hk == Some(2) { "Press keys..." } else { s.hk_ocr.as_str() };
                draw_section(
                    &mut hits,
                    &mut y,
                    "Drag & Drop File Shelf",
                    &[
                        GRow::Toggle {
                            label: "Clear Shelf on launch",
                            sub: "Start every session with an empty file tray",
                            on: s.shelf_clear,
                            id: "shelf_clear",
                            arg: 0,
                        },
                    ],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "Clipboard History & OCR",
                    &[
                        GRow::Toggle {
                            label: "Keep Clipboard history",
                            sub: "Save copied snippets locally between restarts",
                            on: s.clipboard_keep,
                            id: "clip_keep",
                            arg: 0,
                        },
                        GRow::Seg {
                            label: "Clipboard history limit",
                            sub: "",
                            opts: &[("15", 15), ("30", 30), ("50", 50), ("100", 100)],
                            selected: s.clipboard_max as usize,
                            id: "clip_max",
                        },
                        GRow::Action {
                            label: "Screen OCR shortcut",
                            sub: "Capture text from any region of your screen",
                            btn: hk2_b,
                            id: "hk",
                            arg: 2,
                            highlight: self.capturing_hk == Some(2),
                        },
                    ],
                );
            }
            SettingsTab::HudPopups => {
                draw_section(
                    &mut hits,
                    &mut y,
                    "HUD & System Popups",
                    &[
                        GRow::Toggle { label: "Volume & Caps Lock HUD", sub: "Notch pill on volume & Caps changes", on: s.hud_volume, id: "hud_vol", arg: 0 },
                        GRow::Toggle { label: "Input language HUD", sub: "Show keyboard layout switches", on: s.hud_language, id: "hud_lang", arg: 0 },
                        GRow::Toggle { label: "Battery & Wi-Fi popups", sub: "Charger, low battery & network pills", on: s.popup_battery, id: "pop_bat", arg: 0 },
                        GRow::Toggle { label: "Bluetooth audio popup", sub: "Popup when headphones connect", on: s.popup_bluetooth, id: "pop_bt", arg: 0 },
                    ],
                );
            }
            SettingsTab::About => {
                let upd_sub = if !self.update_status.is_empty() {
                    self.update_status.clone()
                } else {
                    format!("Installed v{} · OTA channel ready", APP_VERSION)
                };
                let upd_btn = if self.update_has_new {
                    format!("Install v{}", self.update_ver)
                } else {
                    "Check Now".to_string()
                };
                let ver_sub = format!("DexNotch v{} · MIT Open Source · All Pro Free", APP_VERSION);
                draw_section(
                    &mut hits,
                    &mut y,
                    "On-Air Updates",
                    &[
                        GRow::Action {
                            label: "Software Update",
                            sub: &upd_sub,
                            btn: &upd_btn,
                            id: if self.update_has_new { "install_update" } else { "check_updates" },
                            arg: 0,
                            highlight: true,
                        },
                        GRow::Toggle {
                            label: "Automatic update check",
                            sub: "Check dexnotch.vercel.app quietly when DexNotch starts",
                            on: s.auto_update_check,
                            id: "auto_update",
                            arg: 0,
                        },
                    ],
                );
                draw_section(
                    &mut hits,
                    &mut y,
                    "About DexNotch",
                    &[
                        GRow::Action { label: "Website & Releases", sub: APP_SITE_URL, btn: "Open Site", id: "website", arg: 0, highlight: false },
                        GRow::Action { label: "Source Code", sub: "github.com/dexlabdev/DexNotch", btn: "GitHub", id: "github", arg: 0, highlight: false },
                        GRow::Action { label: "App Data", sub: &ver_sub, btn: "Open Folder", id: "data_dir", arg: 0, highlight: false },
                    ],
                );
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
                if let Some(&t) = SettingsTab::all_by_index().get(h.arg) {
                    self.tab = t;
                    self.scroll_y = 0.0;
                    self.capturing_hk = None;
                }
            }
            "startup" => {
                s.startup = !s.startup;
                set_startup_enabled(s.startup);
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "auto_update" => {
                s.auto_update_check = !s.auto_update_check;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "check_updates" => return SettingsAction::CheckUpdates,
            "install_update" => return SettingsAction::InstallUpdate,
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
            "show_clock" => {
                s.show_clock = !s.show_clock;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "status_ring_mode" => {
                s.status_ring = match h.arg {
                    1 => StatusRingMode::Water,
                    2 => StatusRingMode::Todo,
                    3 => StatusRingMode::Off,
                    _ => StatusRingMode::Pomodoro,
                };
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "playlist_paste" => {
                if let Some(txt) = get_clipboard_text() {
                    let t = txt.trim();
                    if !t.is_empty() {
                        s.playlist_url = t.to_string();
                        action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
                    }
                }
            }
            "playlist_spotify" => {
                s.playlist_url = "spotify:collection:tracks".to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "playlist_ytm" => {
                s.playlist_url = "https://music.youtube.com/library/playlists".to_string();
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "page_icons" => {
                s.page_icons = !s.page_icons;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "today_page" => {
                s.today_page = !s.today_page;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "widgets_page" => {
                s.widgets_page = !s.widgets_page;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "page_up" => {
                if h.arg > 0 && h.arg < s.page_order.len() {
                    s.page_order.swap(h.arg, h.arg - 1);
                    action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
                }
            }
            "page_dn" => {
                if h.arg + 1 < s.page_order.len() {
                    s.page_order.swap(h.arg, h.arg + 1);
                    action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
                }
            }
            "page_vis" => {
                let all_p = [
                    PageId::Player,
                    PageId::Pomodoro,
                    PageId::Water,
                    PageId::Shelf,
                    PageId::Todo,
                    PageId::Notes,
                    PageId::Widgets,
                    PageId::Today,
                    PageId::Ask,
                    PageId::Prayer,
                ];
                if let Some(&p) = all_p.get(h.arg) {
                    if let Some(pos) = s.page_hidden.iter().position(|x| *x == p) {
                        s.page_hidden.remove(pos);
                    } else if s.visible_pages().len() > 1 {
                        s.page_hidden.push(p);
                    }
                    action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
                }
            }
            "lyrics" => {
                s.lyrics = !s.lyrics;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: true };
            }
            "lyrics_earlier" => {
                s.lyrics_earlier = h.arg as i32;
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
            "w_left" | "w_right" => {
                let idx = WIDGET_CATALOG
                    .iter()
                    .position(|w| w.0 == if h.id == "w_left" { &s.widget_left } else { &s.widget_right })
                    .unwrap_or(0);
                let next = WIDGET_CATALOG[(idx + 1) % WIDGET_CATALOG.len()].0.to_string();
                if h.id == "w_left" { s.widget_left = next; } else { s.widget_right = next; }
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "city1" | "city2" => {
                let cur = if h.id == "city1" { &s.widget_city1 } else { &s.widget_city2 };
                let idx = CITIES.iter().position(|c| c.name == cur).unwrap_or(0);
                let next = CITIES[(idx + 1) % CITIES.len()].name.to_string();
                if h.id == "city1" { s.widget_city1 = next; } else { s.widget_city2 = next; }
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "ai_prov" => {
                s.ai_provider = if h.arg == 1 { AiProvider::OpenAiCompat } else { AiProvider::Gemini };
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "paste_key" => return SettingsAction::PasteAiKey,
            "paste_cal" => return SettingsAction::PasteCalendarLink,
            "hk" => {
                self.capturing_hk = Some(h.arg);
                return SettingsAction::None;
            }
            "week_mon" => {
                s.week_monday = !s.week_monday;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "todo_start" => {
                s.todo_start = !s.todo_start;
                s.todo_end = s.todo_start;
                action = SettingsAction::Changed { re_register_hotkeys: false, resize_notch: false };
            }
            "snooze" => {
                s.snooze = h.arg as i32;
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
            "website" => open_target(APP_SITE_URL),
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
            let sw = &*ptr;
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
            sw.scroll_y = (sw.scroll_y - (delta as f32 / 120.0) * 36.0).clamp(0.0, 260.0);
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

/// Renders 1:1 Nusa `18x18` rounded-square colored sidebar tile + white vector glyph.
fn draw_sidebar_badge_icon(surf: &WindowSurface, gfx: &GfxContext, tab: SettingsTab, x: f32, y: f32) {
    let tile_col = match tab {
        SettingsTab::General => Color::rgb(99, 102, 112),
        SettingsTab::Display => Color::rgb(94, 92, 230),
        SettingsTab::Pages => Color::rgb(14, 165, 233),
        SettingsTab::Appearance => Color::rgb(72, 75, 85),
        SettingsTab::MusicLyrics => Color::rgb(255, 55, 95),
        SettingsTab::Notifications => Color::rgb(255, 69, 58),
        SettingsTab::Widgets => Color::rgb(10, 132, 255),
        SettingsTab::AskAi => Color::rgb(139, 92, 246),
        SettingsTab::Todo => Color::rgb(48, 199, 89),
        SettingsTab::Notes => Color::rgb(234, 179, 8),
        SettingsTab::Pomodoro => Color::rgb(147, 51, 234),
        SettingsTab::Water => Color::rgb(14, 165, 233),
        SettingsTab::Prayer => Color::rgb(20, 184, 166),
        SettingsTab::Shelf => Color::rgb(245, 158, 11),
        SettingsTab::HudPopups => Color::rgb(56, 189, 248),
        SettingsTab::About => Color::rgb(82, 85, 94),
    };
    surf.fill_round_rect(x, y, 18.0, 18.0, 5.0, tile_col);
    let cx = x + 9.0;
    let cy = y + 9.0;
    let w = Color::rgb(255, 255, 255);
    match tab {
        SettingsTab::General => {
            surf.stroke_circle(cx, cy, 3.3, 1.3, w);
            for i in 0..6 {
                let ang = (i as f32) * std::f32::consts::TAU / 6.0;
                surf.draw_line(
                    cx + 3.6 * ang.cos(),
                    cy + 3.6 * ang.sin(),
                    cx + 5.0 * ang.cos(),
                    cy + 5.0 * ang.sin(),
                    1.3,
                    w,
                );
            }
        }
        SettingsTab::Display => {
            surf.stroke_round_rect(cx - 5.0, cy - 4.0, 10.0, 6.6, 1.4, 1.2, w);
            surf.draw_line(cx - 2.6, cy + 4.4, cx + 2.6, cy + 4.4, 1.25, w);
        }
        SettingsTab::Pages => {
            for dy in [-3.0, 0.0, 3.0] {
                surf.draw_line(cx - 4.2, cy + dy, cx + 4.2, cy + dy, 1.35, w);
            }
        }
        SettingsTab::Appearance => {
            surf.stroke_circle(cx, cy, 4.4, 1.2, w);
            surf.fill_circle(cx - 1.2, cy, 2.2, w);
        }
        SettingsTab::MusicLyrics => {
            surf.fill_ellipse(cx - 2.0, cy + 2.4, 1.7, 1.3, w);
            surf.fill_ellipse(cx + 2.2, cy + 1.8, 1.7, 1.3, w);
            surf.draw_line(cx - 0.6, cy + 2.2, cx - 0.6, cy - 3.6, 1.2, w);
            surf.draw_line(cx + 3.6, cy + 1.6, cx + 3.6, cy - 4.2, 1.2, w);
            surf.draw_line(cx - 0.6, cy - 3.6, cx + 3.6, cy - 4.2, 1.5, w);
        }
        SettingsTab::Notifications | SettingsTab::HudPopups => {
            surf.draw_arc(gfx, cx, cy - 0.4, 3.4, 180.0, 180.0, 1.4, w, true);
            surf.draw_line(cx - 4.4, cy + 2.4, cx + 4.4, cy + 2.4, 1.3, w);
            surf.fill_circle(cx, cy + 4.2, 1.2, w);
        }
        SettingsTab::Widgets => {
            for (ox, oy) in [(-4.0, -4.0), (0.8, -4.0), (-4.0, 0.8), (0.8, 0.8)] {
                surf.fill_round_rect(cx + ox, cy + oy, 3.2, 3.2, 0.8, w);
            }
        }
        SettingsTab::AskAi => {
            surf.fill_round_rect(cx - 3.6, cy - 3.0, 2.4, 6.0, 1.2, w);
            surf.fill_round_rect(cx + 1.2, cy - 3.0, 2.4, 6.0, 1.2, w);
        }
        SettingsTab::Todo => {
            surf.draw_polyline(
                gfx,
                &[(cx - 3.8, cy + 0.3), (cx - 1.0, cy + 3.0), (cx + 4.0, cy - 2.6)],
                1.5,
                w,
                false,
                true,
            );
        }
        SettingsTab::Notes => {
            surf.fill_round_rect(cx - 3.8, cy - 4.4, 7.6, 8.8, 1.5, Color::rgba(255, 255, 255, 0.25));
            surf.draw_line(cx - 2.4, cy - 1.8, cx + 2.4, cy - 1.8, 1.2, w);
            surf.draw_line(cx - 2.4, cy + 1.2, cx + 2.4, cy + 1.2, 1.2, w);
        }
        SettingsTab::Pomodoro => {
            surf.stroke_circle(cx, cy + 0.6, 4.0, 1.2, w);
            surf.draw_line(cx - 1.4, cy - 4.5, cx + 1.4, cy - 4.5, 1.3, w);
            surf.draw_line(cx, cy + 0.6, cx, cy - 1.5, 1.2, w);
            surf.draw_line(cx, cy + 0.6, cx + 1.8, cy + 1.6, 1.2, w);
        }
        SettingsTab::Water => {
            let tri = [(cx, cy - 4.8), (cx - 3.2, cy + 0.5), (cx + 3.2, cy + 0.5)];
            surf.fill_polygon(gfx, &tri, w);
            surf.fill_circle(cx, cy + 1.4, 3.2, w);
        }
        SettingsTab::Prayer => {
            surf.fill_circle(cx - 0.3, cy, 4.2, w);
            surf.fill_circle(cx + 1.7, cy - 1.1, 3.4, tile_col);
        }
        SettingsTab::Shelf => {
            surf.draw_polyline(
                gfx,
                &[(cx - 4.2, cy + 0.5), (cx - 4.2, cy + 3.8), (cx + 4.2, cy + 3.8), (cx + 4.2, cy + 0.5)],
                1.3,
                w,
                false,
                true,
            );
            surf.draw_line(cx, cy - 4.0, cx, cy + 1.4, 1.3, w);
            surf.draw_polyline(gfx, &[(cx - 2.0, cy - 0.6), (cx, cy + 1.5), (cx + 2.0, cy - 0.6)], 1.2, w, false, true);
        }
        SettingsTab::About => {
            surf.fill_circle(cx, cy - 3.0, 1.0, w);
            surf.draw_line(cx, cy - 0.6, cx, cy + 3.8, 1.6, w);
        }
    }
}
