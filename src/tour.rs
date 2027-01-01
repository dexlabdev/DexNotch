use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, PostMessageW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE,
    SW_SHOW, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN, WM_PAINT, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::config::Settings;
use crate::gfx::{rect_contains, Color, FontWeight, GfxContext, GradStop, TextAlign, WindowSurface};

const TOUR_W: u32 = 600;
const TOUR_H: u32 = 520;

/// Feature tour modal matching Nusa's `600x520` `rx=26` onboarding cards (`tour.txt`).
pub struct TourWindow {
    pub hwnd: HWND,
    pub main_hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub step: usize,
    pub finished: bool,
}

impl TourWindow {
    pub fn new(gfx: &GfxContext, main_hwnd: HWND) -> Option<Box<Self>> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let cls = w!("DexNotchTour");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(tour_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let sw = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXSCREEN);
            let sh = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CYSCREEN);
            let x = (sw - TOUR_W as i32) / 2;
            let y = (sh - TOUR_H as i32) / 2;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("Welcome to DexNotch"),
                WS_POPUP,
                x,
                y,
                TOUR_W as i32,
                TOUR_H as i32,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let mut surface = WindowSurface::new(gfx, hwnd, TOUR_W, TOUR_H).ok();
            if let Some(s) = surface.as_mut() {
                s.setup_glass_backdrop(gfx);
            }

            let mut b = Box::new(Self {
                hwnd,
                main_hwnd,
                surface,
                visible: false,
                step: 0,
                finished: false,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *b as *mut Self) as isize);
            Some(b)
        }
    }

    pub fn open(&mut self, gfx: &GfxContext, settings: &Settings) {
        self.step = 0;
        self.visible = true;
        self.finished = false;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        self.draw(gfx, settings);
    }

    pub fn draw(&self, gfx: &GfxContext, settings: &Settings) {
        if !self.visible {
            return;
        }
        let Some(surf) = &self.surface else { return };
        let w = TOUR_W as f32;
        let h = TOUR_H as f32;
        surf.update_glass_clip(gfx, 0.0, 0.0, w, h, 26.0, 0.94);
        surf.begin_draw();

        surf.fill_round_rect(0.0, 0.0, w, h, 26.0, Color::rgb(12, 13, 16));
        if surf.push_round_clip(gfx, 0.0, 0.0, w, h, 26.0) {
            let top_glow = [
                GradStop { pos: 0.0, color: Color::rgba(255, 255, 255, 0.06) },
                GradStop { pos: 0.55, color: Color::rgba(180, 184, 194, 0.025) },
                GradStop { pos: 1.0, color: Color::rgba(180, 184, 194, 0.0) },
            ];
            surf.fill_radial_ellipse(w * 0.5, 40.0, 320.0, 180.0, &top_glow);
            surf.pop_clip();
        }
        surf.stroke_round_rect_rim(0.5, 0.5, w - 1.0, h - 1.0, 26.0, 1.0, 0.9);

        let slides = [
            (
                "Meet DexNotch",
                "Your living notch for Windows — built open source.\nPoint at the notch to open, scroll between pages, and click outside to close.".to_string(),
                "100% Free & Open Source — Everything Unlocked",
            ),
            (
                "Music & Floating Lyrics",
                "Control Spotify, YouTube, or any Windows player right in the notch.\nOpen synced lyrics from LRCLIB or lift them into a floating card anywhere on screen.".to_string(),
                "Split Player + Synced Lyrics",
            ),
            (
                "Ask AI, Quick Math & Translate",
                format!("Press {} and ask anything, or type '12 * 8 =' or '100 usd to idr =' for instant results.\nPress Tab in Ask AI for side-by-side translation.", settings.hk_ask),
                "Bring your own Gemini or OpenAI key",
            ),
            (
                "Notes, To-do & Google Calendar",
                format!("Press {} for Quick Note from anywhere, track daily checklists, and expand the full monthly Google Calendar inside the notch.", settings.hk_note),
                "Google Calendar & Checklist Sync",
            ),
            (
                "Shelf, Clipboard & Smart OCR",
                format!("Drop files onto the notch to hold them across windows, keep up to 100 clipboard items, or press {} to copy text from any screen region offline.", settings.hk_ocr),
                "Offline Windows OCR + File Shelf",
            ),
            (
                "Widgets, Pomodoro, Water & Prayer",
                "Pick from 9 glanceable widgets (Weather, Next Prayer, Focus, Water, Moon, Battery...), plus offline Prayer times and gentle chimes.".to_string(),
                "Ready for daily flow",
            ),
        ];

        let (title, body, badge) = &slides[self.step.min(slides.len() - 1)];

        // Stylized preview stage inside upper half (`y = 66..250`)
        surf.fill_round_rect(36.0, 74.0, w - 72.0, 178.0, 20.0, Color::rgba(255, 255, 255, 0.035));
        surf.stroke_round_rect(36.0, 74.0, w - 72.0, 178.0, 20.0, 0.8, Color::rgba(255, 255, 255, 0.08));
        // Miniature live-style notch preview pill inside stage
        surf.fill_round_rect(w * 0.5 - 150.0, 102.0, 300.0, 114.0, 24.0, Color::rgb(0, 0, 0));
        surf.stroke_round_rect_rim(w * 0.5 - 150.0, 102.0, 300.0, 114.0, 24.0, 0.8, 0.7);
        surf.draw_mascot_eyes(w * 0.5, 146.0, 24.0, 1.15, 1.0, 0.0, 0.0, 1.0);
        surf.draw_text(
            gfx,
            badge,
            w * 0.5 - 140.0,
            174.0,
            280.0,
            24.0,
            11.5,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(140, 217, 255),
            false,
        );

        // Top badge + Skip
        surf.fill_round_rect(36.0, 28.0, 250.0, 26.0, 13.0, Color::rgba(10, 132, 255, 0.16));
        surf.draw_text(
            gfx,
            &format!("{} · {} of {}", "DexNotch", self.step + 1, slides.len()),
            48.0,
            28.0,
            226.0,
            26.0,
            11.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(140, 217, 255),
            false,
        );
        surf.draw_text(
            gfx,
            "Skip",
            w - 92.0,
            28.0,
            56.0,
            26.0,
            12.5,
            FontWeight::Medium,
            TextAlign::Right,
            Color::rgba(255, 255, 255, 0.55),
            false,
        );

        surf.draw_text(
            gfx,
            title,
            36.0,
            280.0,
            w - 72.0,
            38.0,
            26.0,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        surf.draw_text(
            gfx,
            body,
            36.0,
            326.0,
            w - 72.0,
            116.0,
            14.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.78),
            true,
        );

        // Bottom pill dots
        for i in 0..slides.len() {
            let active = i == self.step;
            let dw = if active { 18.0 } else { 5.0 };
            let mut dx = 36.0;
            for j in 0..i {
                dx += if j == self.step { 18.0 } else { 5.0 } + 6.0;
            }
            surf.fill_round_rect(
                dx,
                h - 46.0,
                dw,
                5.0,
                2.5,
                if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.28) },
            );
        }

        if self.step > 0 {
            surf.fill_round_rect(w - 236.0, h - 66.0, 90.0, 36.0, 18.0, Color::rgba(255, 255, 255, 0.10));
            surf.draw_text(
                gfx,
                "Back",
                w - 236.0,
                h - 66.0,
                90.0,
                36.0,
                13.0,
                FontWeight::SemiBold,
                TextAlign::Center,
                Color::rgb(255, 255, 255),
                false,
            );
        }

        let next_label = if self.step + 1 >= slides.len() { "Get started" } else { "Next" };
        surf.fill_round_rect(w - 134.0, h - 66.0, 100.0, 36.0, 18.0, Color::rgb(10, 132, 255));
        surf.draw_text(
            gfx,
            next_label,
            w - 134.0,
            h - 66.0,
            100.0,
            36.0,
            13.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );

        let _ = surf.end_draw();
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn tour_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TourWindow;
    match msg {
        WM_LBUTTONDOWN if !ptr.is_null() => {
            let tw = &mut *ptr;
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let w = TOUR_W as f32;
            let h = TOUR_H as f32;
            if rect_contains(w - 102.0, 18.0, 74.0, 36.0, x, y) {
                tw.visible = false;
                tw.finished = true;
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else if tw.step > 0 && rect_contains(w - 236.0, h - 66.0, 90.0, 36.0, x, y) {
                tw.step -= 1;
                let _ = PostMessageW(tw.main_hwnd, WM_APP + 53, WPARAM(0), LPARAM(0));
            } else if rect_contains(w - 134.0, h - 66.0, 100.0, 36.0, x, y) {
                if tw.step + 1 >= 6 {
                    tw.visible = false;
                    tw.finished = true;
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    tw.step += 1;
                    let _ = PostMessageW(tw.main_hwnd, WM_APP + 53, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                let tw = &mut *ptr;
                tw.visible = false;
                tw.finished = true;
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
