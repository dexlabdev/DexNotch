use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SendMessageW, SetWindowPos,
    ShowWindow, CS_HREDRAW, CS_VREDRAW, HTCAPTION, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN, WM_NCHITTEST,
    WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::gfx::{Color, FontWeight, GfxContext, GradStop, TextAlign, WindowSurface};
use crate::system::send_volume_mute;

const LC_W: u32 = 380;
const LC_H: u32 = 236;

/// Floating synced-lyrics window matching Nusa's `380x236` `NusaLyricCard` (`lcard.txt`).
pub struct LyricCard {
    pub hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub line_prev: String,
    pub line_curr: String,
    pub line_next: String,
    pub track: String,
    pub artist: String,
    pub art_hash: u64,
    pub art_bmp: Option<ID2D1Bitmap1>,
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
                LC_W as i32,
                LC_H as i32,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let mut surface = WindowSurface::new(gfx, hwnd, LC_W, LC_H).ok();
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
                artist: String::new(),
                art_hash: 0,
                art_bmp: None,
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
        artist: &str,
        art_hash: u64,
        art_bytes: &[u8],
        prev: &str,
        curr: &str,
        next: &str,
    ) {
        if !self.visible {
            return;
        }
        if self.track == track
            && self.artist == artist
            && self.art_hash == art_hash
            && self.line_prev == prev
            && self.line_curr == curr
            && self.line_next == next
        {
            return;
        }
        let art_changed = self.art_hash != art_hash;
        self.track = track.to_string();
        self.artist = artist.to_string();
        self.art_hash = art_hash;
        self.line_prev = prev.to_string();
        self.line_curr = curr.to_string();
        self.line_next = next.to_string();

        if art_changed {
            self.art_bmp = self
                .surface
                .as_ref()
                .and_then(|s| s.bitmap_from_bytes(gfx, art_bytes));
        }

        let Some(surf) = &self.surface else { return };
        let w = LC_W as f32;
        let h = LC_H as f32;
        surf.update_glass_clip(gfx, 0.0, 0.0, w, h, 24.0, 0.85);
        surf.begin_draw();

        // Dark card fill + ambient blue glow at bottom (matching `rgb(58,112,240)`)
        surf.fill_round_rect(0.0, 0.0, w, h, 24.0, Color::rgba(8, 10, 16, 0.88));
        if surf.push_round_clip(gfx, 0.0, 0.0, w, h, 24.0) {
            let glow = [
                GradStop { pos: 0.0, color: Color::rgba(58, 112, 240, 0.34) },
                GradStop { pos: 0.55, color: Color::rgba(58, 112, 240, 0.10) },
                GradStop { pos: 1.0, color: Color::rgba(58, 112, 240, 0.0) },
            ];
            surf.fill_radial_ellipse(w * 0.5, h + 18.0, 220.0, 140.0, &glow);
            surf.pop_clip();
        }
        surf.stroke_round_rect_rim(0.5, 0.5, w - 1.0, h - 1.0, 24.0, 0.9, 0.85);

        // Album art at (18, 18), 52x52 rx=10.9
        if let Some(bmp) = self.art_bmp.as_ref() {
            if surf.push_round_clip(gfx, 18.0, 18.0, 52.0, 52.0, 10.9) {
                surf.draw_bitmap(bmp, 18.0, 18.0, 52.0, 52.0, 1.0);
                surf.pop_clip();
            }
        } else {
            surf.fill_round_rect(18.0, 18.0, 52.0, 52.0, 10.9, Color::rgba(255, 255, 255, 0.08));
            surf.draw_text(
                gfx,
                "♪",
                18.0,
                18.0,
                52.0,
                52.0,
                22.0,
                FontWeight::Bold,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.48),
                false,
            );
        }

        // Title & Artist at x=82
        surf.draw_text(
            gfx,
            if self.track.is_empty() { "No music playing" } else { &self.track },
            82.0,
            21.0,
            210.0,
            22.0,
            14.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        surf.draw_text(
            gfx,
            &self.artist,
            82.0,
            44.0,
            210.0,
            18.0,
            11.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.55),
            false,
        );

        // Top-right mute & close circular controls at (309, 30) and (347, 30)
        surf.fill_circle(311.0, 30.0, 13.0, Color::rgba(255, 255, 255, 0.09));
        let spk = Color::rgba(255, 255, 255, 0.85);
        surf.fill_polygon(
            gfx,
            &[
                (306.5, 28.2),
                (308.8, 28.2),
                (311.6, 25.6),
                (311.6, 34.4),
                (308.8, 31.8),
                (306.5, 31.8),
            ],
            spk,
        );
        surf.draw_arc(gfx, 311.5, 30.0, 4.0, -48.0, 96.0, 1.4, spk, true);

        surf.fill_circle(347.0, 30.0, 13.0, Color::rgba(255, 255, 255, 0.09));
        surf.draw_line(343.2, 26.2, 350.8, 33.8, 1.6, Color::rgba(255, 255, 255, 0.82));
        surf.draw_line(343.2, 33.8, 350.8, 26.2, 1.6, Color::rgba(255, 255, 255, 0.82));

        surf.draw_line(18.0, 80.0, w - 18.0, 80.0, 0.6, Color::rgba(255, 255, 255, 0.09));

        // Synced lyrics lines
        surf.draw_text(
            gfx,
            &self.line_prev,
            20.0,
            92.0,
            w - 40.0,
            24.0,
            13.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.34),
            false,
        );
        surf.draw_text(
            gfx,
            if self.line_curr.is_empty() { "♪" } else { &self.line_curr },
            20.0,
            122.0,
            w - 40.0,
            54.0,
            17.5,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            true,
        );
        surf.draw_text(
            gfx,
            &self.line_next,
            20.0,
            184.0,
            w - 40.0,
            24.0,
            13.0,
            FontWeight::SemiBold,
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
            if x >= 332.0 && y <= 46.0 {
                let _ = ShowWindow(hwnd, SW_HIDE);
                return LRESULT(0);
            }
            if (296.0..328.0).contains(&x) && y <= 46.0 {
                send_volume_mute();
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
