use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassExW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA,
    HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN,
    WM_PAINT, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::config::Settings;
use crate::gfx::{rect_contains, Color, FontWeight, GfxContext, TextAlign, WindowSurface};

const TOUR_W: u32 = 520;
const TOUR_H: u32 = 340;

pub struct TourWindow {
    pub hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub step: usize,
    pub finished: bool,
}

impl TourWindow {
    pub fn new(gfx: &GfxContext) -> Option<Box<Self>> {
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

            let sw = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                windows::Win32::UI::WindowsAndMessaging::SM_CXSCREEN,
            );
            let sh = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(
                windows::Win32::UI::WindowsAndMessaging::SM_CYSCREEN,
            );
            let x = (sw - TOUR_W as i32) / 2;
            let y = (sh - TOUR_H as i32) / 2;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("DexNotch Tour"),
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
        surf.update_glass_clip(gfx, 0.0, 0.0, TOUR_W as f32, TOUR_H as f32, 24.0, 0.92);
        surf.begin_draw();
        surf.fill_round_rect(
            0.0,
            0.0,
            TOUR_W as f32,
            TOUR_H as f32,
            24.0,
            Color::rgba(14, 17, 24, 0.96),
        );
        surf.stroke_round_rect(
            0.5,
            0.5,
            TOUR_W as f32 - 1.0,
            TOUR_H as f32 - 1.0,
            24.0,
            1.2,
            Color::rgba(46, 216, 198, 0.35),
        );

        let slides = [
            (
                "Meet DexNotch",
                "Your open-source living notch for Windows.\nPoint at the notch to open it, scroll to move between pages, and click outside to close.".to_string(),
                "100% Free & Open Source — Built for daily flow",
            ),
            (
                "Music, Lyrics & Floating Card",
                "Control Spotify, YouTube, or any media player right from the notch.\nSynced lyrics load automatically from LRCLIB — pop them into a floating lyric card anytime.".to_string(),
                "Scroll or click dots to switch pages",
            ),
            (
                "Ask AI, Quick Math & Currency",
                format!("Press {} and ask anything, or type '12 * 8 =' or '100 usd to idr =' for instant offline answers.\nPress Tab in Ask AI for side-by-side translation.", settings.hk_ask),
                "Bring your own Gemini or OpenAI-compatible key",
            ),
            (
                "Notes, To-do & Google Calendar",
                format!("Press {} for Quick Note from anywhere, or check off daily & timed tasks.\nConnect your Google Calendar iCal link to see events and get reminders.", settings.hk_note),
                "All data stays private on your PC",
            ),
            (
                "File Shelf, Clipboard & Smart OCR",
                format!("Drop files onto the notch to hold them while switching windows.\nKeep up to 50 clipboard items, or press {} to OCR any screen area offline.", settings.hk_ocr),
                "Productivity tools without any paywall",
            ),
            (
                "Widgets, Pomodoro, Water & Prayer",
                "Track focus sessions, hydration, 9 live widgets (Weather, Moon, World Clock, Battery...), and offline Prayer times.\nCustomize pages & shortcuts anytime in Settings.".to_string(),
                "You're all set — enjoy DexNotch!",
            ),
        ];

        let (title, body, badge) = &slides[self.step.min(slides.len() - 1)];

        // Badge pill
        surf.fill_round_rect(28.0, 26.0, 310.0, 26.0, 13.0, Color::rgba(46, 216, 198, 0.14));
        surf.draw_text(
            gfx,
            badge,
            40.0,
            26.0,
            286.0,
            26.0,
            11.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(110, 235, 220),
            false,
        );

        // Skip button
        surf.draw_text(
            gfx,
            "Skip",
            TOUR_W as f32 - 80.0,
            26.0,
            54.0,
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
            28.0,
            72.0,
            TOUR_W as f32 - 56.0,
            36.0,
            24.0,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(250, 252, 255),
            false,
        );

        surf.draw_text(
            gfx,
            body,
            28.0,
            122.0,
            TOUR_W as f32 - 56.0,
            135.0,
            14.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(225, 232, 245, 0.88),
            true,
        );

        // Dots
        for i in 0..slides.len() {
            let active = i == self.step;
            surf.fill_circle(
                36.0 + i as f32 * 16.0,
                TOUR_H as f32 - 44.0,
                if active { 4.5 } else { 3.0 },
                if active {
                    Color::rgb(46, 216, 198)
                } else {
                    Color::rgba(255, 255, 255, 0.25)
                },
            );
        }

        // Back / Next / Get started buttons
        if self.step > 0 {
            surf.fill_round_rect(
                TOUR_W as f32 - 220.0,
                TOUR_H as f32 - 64.0,
                84.0,
                36.0,
                18.0,
                Color::rgba(255, 255, 255, 0.10),
            );
            surf.draw_text(
                gfx,
                "Back",
                TOUR_W as f32 - 220.0,
                TOUR_H as f32 - 64.0,
                84.0,
                36.0,
                13.0,
                FontWeight::SemiBold,
                TextAlign::Center,
                Color::rgb(240, 244, 250),
                false,
            );
        }

        let next_label = if self.step + 1 >= slides.len() {
            "Get started"
        } else {
            "Next"
        };
        surf.fill_round_rect(
            TOUR_W as f32 - 124.0,
            TOUR_H as f32 - 64.0,
            98.0,
            36.0,
            18.0,
            Color::rgb(46, 216, 198),
        );
        surf.draw_text(
            gfx,
            next_label,
            TOUR_W as f32 - 124.0,
            TOUR_H as f32 - 64.0,
            98.0,
            36.0,
            13.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(10, 14, 20),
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
            if rect_contains(TOUR_W as f32 - 90.0, 16.0, 72.0, 36.0, x, y) {
                tw.visible = false;
                tw.finished = true;
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else if tw.step > 0
                && rect_contains(TOUR_W as f32 - 220.0, TOUR_H as f32 - 64.0, 84.0, 36.0, x, y)
            {
                tw.step -= 1;
            } else if rect_contains(TOUR_W as f32 - 124.0, TOUR_H as f32 - 64.0, 98.0, 36.0, x, y)
            {
                if tw.step + 1 >= 6 {
                    tw.visible = false;
                    tw.finished = true;
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    tw.step += 1;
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
