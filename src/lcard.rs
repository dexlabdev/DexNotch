use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SendMessageW, SetWindowPos,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, HTCAPTION, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN, WM_NCHITTEST,
    WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gfx::{Color, FontWeight, GfxContext, TextAlign, WindowSurface};

pub struct LyricCard {
    pub hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub line_prev: String,
    pub line_curr: String,
    pub line_next: String,
    pub track: String,
}

impl LyricCard {
    pub fn new(gfx: &GfxContext) -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let cls = w!("DexNotchLyricCard");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(lyric_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("DexNotch Lyrics"),
                WS_POPUP,
                100,
                120,
                380,
                110,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let mut surface = WindowSurface::new(gfx, hwnd, 380, 110).ok();
            if let Some(s) = surface.as_mut() {
                s.setup_glass_backdrop(gfx);
            }

            Some(Self {
                hwnd,
                surface,
                visible: false,
                line_prev: String::new(),
                line_curr: String::new(),
                line_next: String::new(),
                track: String::new(),
            })
        }
    }

    pub fn toggle(&mut self, show: bool) {
        self.visible = show;
        unsafe {
            let _ = ShowWindow(
                self.hwnd,
                if show { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
            if show {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn update_and_draw(
        &mut self,
        gfx: &GfxContext,
        track: &str,
        prev: &str,
        curr: &str,
        next: &str,
    ) {
        if !self.visible {
            return;
        }
        if self.track == track
            && self.line_prev == prev
            && self.line_curr == curr
            && self.line_next == next
        {
            return;
        }
        self.track = track.to_string();
        self.line_prev = prev.to_string();
        self.line_curr = curr.to_string();
        self.line_next = next.to_string();

        let Some(surf) = &self.surface else { return };
        surf.update_glass_clip(gfx, 0.0, 0.0, 380.0, 110.0, 20.0, 0.85);
        surf.begin_draw();
        surf.fill_round_rect(0.0, 0.0, 380.0, 110.0, 20.0, Color::rgba(12, 14, 20, 0.86));
        surf.stroke_round_rect(0.5, 0.5, 379.0, 109.0, 20.0, 1.0, Color::rgba(255, 255, 255, 0.14));

        // Close dot top-right
        surf.fill_circle(358.0, 18.0, 8.0, Color::rgba(255, 255, 255, 0.12));
        surf.draw_text(
            gfx,
            "×",
            350.0,
            10.0,
            16.0,
            16.0,
            12.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.75),
            false,
        );

        surf.draw_text(
            gfx,
            &self.track,
            16.0,
            10.0,
            320.0,
            18.0,
            11.0,
            FontWeight::Medium,
            TextAlign::Left,
            Color::rgba(110, 235, 220, 0.85),
            false,
        );
        surf.draw_text(
            gfx,
            &self.line_prev,
            16.0,
            32.0,
            348.0,
            20.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.42),
            false,
        );
        surf.draw_text(
            gfx,
            if self.line_curr.is_empty() {
                "♪"
            } else {
                &self.line_curr
            },
            16.0,
            52.0,
            348.0,
            28.0,
            15.5,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.98),
            false,
        );
        surf.draw_text(
            gfx,
            &self.line_next,
            16.0,
            80.0,
            348.0,
            20.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.42),
            false,
        );

        let _ = surf.end_draw();
    }

    pub fn close(&mut self) {
        self.visible = false;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn lyric_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if x >= 344.0 && y <= 32.0 {
                let _ = ShowWindow(hwnd, SW_HIDE);
                return LRESULT(0);
            }
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize),
        WM_CLOSE => {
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
fn _unused(_p: POINT, _w: WPARAM) {}
