use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW,
    LoadCursorW, RegisterClassExW, SetCursor, SetWindowLongPtrW, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, IDC_CROSS, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOW, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gfx::{Color, FontWeight, GfxContext, TextAlign, WindowSurface};

pub struct OcrOverlay {
    pub hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub active: bool,
    pub dragging: bool,
    pub start: POINT,
    pub curr: POINT,
    pub completed_rect: Option<RECT>,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
}

impl OcrOverlay {
    pub fn new(gfx: &GfxContext) -> Option<Box<Self>> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let cls = w!("DexNotchOcrOverlay");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(ocr_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1920);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1080);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("DexNotch OCR"),
                WS_POPUP,
                vx,
                vy,
                vw,
                vh,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let surface = WindowSurface::new(gfx, hwnd, vw as u32, vh as u32).ok();

            let mut b = Box::new(Self {
                hwnd,
                surface,
                active: false,
                dragging: false,
                start: POINT::default(),
                curr: POINT::default(),
                completed_rect: None,
                vx,
                vy,
                vw,
                vh,
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *b as *mut Self) as isize);
            Some(b)
        }
    }

    pub fn begin(&mut self, gfx: &GfxContext) {
        self.active = true;
        self.dragging = false;
        self.completed_rect = None;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.hwnd);
        }
        self.draw(gfx);
    }

    pub fn draw(&self, gfx: &GfxContext) {
        if !self.active {
            return;
        }
        let Some(surf) = &self.surface else { return };
        surf.begin_draw();
        surf.fill_round_rect(
            0.0,
            0.0,
            self.vw as f32,
            self.vh as f32,
            0.0,
            Color::rgba(0, 0, 0, 0.32),
        );

        // Banner instruction
        let bx = (self.vw as f32 - 340.0) / 2.0;
        surf.fill_round_rect(bx, 36.0, 340.0, 34.0, 17.0, Color::rgba(14, 17, 24, 0.90));
        surf.draw_text(
            gfx,
            "Drag to select text area  •  Esc to cancel",
            bx,
            36.0,
            340.0,
            34.0,
            12.5,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(240, 246, 255),
            false,
        );

        if self.dragging {
            let x = self.start.x.min(self.curr.x) as f32;
            let y = self.start.y.min(self.curr.y) as f32;
            let w = (self.start.x - self.curr.x).abs() as f32;
            let h = (self.start.y - self.curr.y).abs() as f32;
            surf.fill_round_rect(x, y, w, h, 4.0, Color::rgba(46, 216, 198, 0.14));
            surf.stroke_round_rect(x, y, w, h, 4.0, 2.0, Color::rgb(46, 216, 198));
        }

        let _ = surf.end_draw();
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn ocr_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OcrOverlay;
    match msg {
        WM_LBUTTONDOWN if !ptr.is_null() => {
            let ov = &mut *ptr;
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            ov.dragging = true;
            ov.start = POINT { x, y };
            ov.curr = POINT { x, y };
            let _ = SetCapture(hwnd);
            if let Ok(cur) = LoadCursorW(None, IDC_CROSS) {
                let _ = SetCursor(cur);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE if !ptr.is_null() => {
            let ov = &mut *ptr;
            if ov.dragging {
                ov.curr = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
            }
            LRESULT(0)
        }
        WM_LBUTTONUP if !ptr.is_null() => {
            let ov = &mut *ptr;
            if ov.dragging {
                ov.dragging = false;
                let _ = ReleaseCapture();
                let _ = ShowWindow(hwnd, SW_HIDE);
                ov.active = false;
                let left = ov.vx + ov.start.x.min(ov.curr.x);
                let top = ov.vy + ov.start.y.min(ov.curr.y);
                let right = ov.vx + ov.start.x.max(ov.curr.x);
                let bottom = ov.vy + ov.start.y.max(ov.curr.y);
                ov.completed_rect = Some(RECT {
                    left,
                    top,
                    right,
                    bottom,
                });
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN | WM_KEYDOWN if !ptr.is_null() => {
            if msg == WM_RBUTTONDOWN || wparam.0 == VK_ESCAPE.0 as usize {
                let ov = &mut *ptr;
                ov.dragging = false;
                ov.active = false;
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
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
