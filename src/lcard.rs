use std::time::Instant;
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

use crate::app_anim::SpringVal;
use crate::gfx::{
    extract_album_glow, Color, FontWeight, GfxContext, GradStop, TextAlign, WindowSurface,
};
use crate::lyrics::LyricLine;
use crate::system::send_volume_mute;

const LC_W: u32 = 380;
const LC_H: u32 = 236;

/// Floating synced-lyrics window matching Nusa's `380x236` `NusaLyricCard` (`lcard.txt` / `assets_new14.js`).
pub struct LyricCard {
    pub hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub lines: Vec<String>,
    pub active_idx: usize,
    pub scroll_spring: SpringVal,
    pub track: String,
    pub artist: String,
    pub art_hash: u64,
    pub art_bmp: Option<ID2D1Bitmap1>,
    pub glow_cur: Color,
    pub glow_target: Color,
    pub dirty: bool,
    pub last_tick: Instant,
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

            let base_glow = Color::rgb(28, 58, 138);
            Some(Self {
                hwnd,
                surface,
                visible: false,
                lines: Vec::new(),
                active_idx: 0,
                scroll_spring: SpringVal::new(0.0),
                track: String::new(),
                artist: String::new(),
                art_hash: 0,
                art_bmp: None,
                glow_cur: base_glow,
                glow_target: base_glow,
                dirty: true,
                last_tick: Instant::now(),
            })
        }
    }

    pub fn toggle(&mut self, show: bool) {
        self.visible = show;
        self.dirty = true;
        self.last_tick = Instant::now();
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

    pub fn update_synced(
        &mut self,
        gfx: &GfxContext,
        track: &str,
        artist: &str,
        art_hash: u64,
        art_bytes: &[u8],
        lines: &[LyricLine],
        active_idx: Option<usize>,
    ) {
        if !self.visible {
            return;
        }
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.004, 0.05);
        self.last_tick = now;

        let art_changed = self.art_hash != art_hash;
        if art_changed {
            self.art_hash = art_hash;
            self.art_bmp = self
                .surface
                .as_ref()
                .and_then(|s| s.bitmap_from_bytes(gfx, art_bytes));
            self.glow_target = extract_album_glow(gfx, art_bytes);
            self.dirty = true;
        }

        if self.track != track || self.artist != artist {
            self.track = track.to_string();
            self.artist = artist.to_string();
            self.dirty = true;
        }

        let lines_changed = self.lines.len() != lines.len()
            || self
                .lines
                .iter()
                .zip(lines.iter())
                .any(|(a, b)| a != &b.text);
        if lines_changed {
            self.lines = lines
                .iter()
                .map(|l| {
                    if l.text.trim().is_empty() {
                        "♪".to_string()
                    } else {
                        l.text.clone()
                    }
                })
                .collect();
            let idx = active_idx.unwrap_or(0).min(self.lines.len().saturating_sub(1));
            self.active_idx = idx;
            self.scroll_spring.set_immediate(idx as f32);
            self.dirty = true;
        } else if let Some(idx) = active_idx {
            let clamped = idx.min(self.lines.len().saturating_sub(1));
            if self.active_idx != clamped {
                self.active_idx = clamped;
                self.dirty = true;
            }
        }

        self.scroll_spring.target = self.active_idx as f32;
        let scroll_moving = self.scroll_spring.step_kd(dt, 120.0, 18.0, false);

        let glow_diff = (self.glow_cur.r - self.glow_target.r).abs()
            + (self.glow_cur.g - self.glow_target.g).abs()
            + (self.glow_cur.b - self.glow_target.b).abs();
        let glow_moving = glow_diff > 0.008;
        if glow_moving {
            self.glow_cur = self.glow_cur.lerp(self.glow_target, (dt * 4.5).clamp(0.0, 1.0));
        }

        if !self.dirty && !scroll_moving && !glow_moving {
            return;
        }
        self.dirty = false;

        let Some(surf) = &self.surface else { return };
        let w = LC_W as f32;
        let h = LC_H as f32;
        surf.update_glass_clip(gfx, 0.0, 0.0, w, h, 24.0, 0.85);
        surf.begin_draw();

        // Dark translucent base + Nusa album-art ambient glow rising from bottom
        surf.fill_round_rect(0.0, 0.0, w, h, 24.0, Color::rgba(7, 9, 14, 0.93));
        if surf.push_round_clip(gfx, 0.0, 0.0, w, h, 24.0) {
            let glow_stops = [
                GradStop { pos: 0.0, color: self.glow_cur.with_alpha(0.0) },
                GradStop { pos: 0.35, color: self.glow_cur.with_alpha(0.08) },
                GradStop { pos: 0.72, color: self.glow_cur.with_alpha(0.20) },
                GradStop { pos: 1.0, color: self.glow_cur.with_alpha(0.36) },
            ];
            surf.fill_round_rect_grad(0.0, h * 0.40, w, h * 0.60, 0.0, 0.0, h * 0.40, 0.0, h, &glow_stops);

            let art_bloom = [
                GradStop { pos: 0.0, color: self.glow_cur.with_alpha(0.26) },
                GradStop { pos: 0.55, color: self.glow_cur.with_alpha(0.07) },
                GradStop { pos: 1.0, color: self.glow_cur.with_alpha(0.0) },
            ];
            surf.fill_radial_ellipse(44.0, 44.0, 74.0, 56.0, &art_bloom);
            surf.pop_clip();
        }
        surf.stroke_round_rect_rim(0.5, 0.5, w - 1.0, h - 1.0, 24.0, 0.9, 0.85);

        // Top drag handle bar
        surf.fill_round_rect(172.0, 7.0, 36.0, 4.0, 2.0, Color::rgba(255, 255, 255, 0.28));

        // Album art at (18, 18), 52x52 rx=10.9
        if let Some(bmp) = self.art_bmp.as_ref() {
            if surf.push_round_clip(gfx, 18.0, 18.0, 52.0, 52.0, 10.9) {
                surf.draw_bitmap(bmp, 18.0, 18.0, 52.0, 52.0, 1.0);
                surf.pop_clip();
            }
            surf.stroke_round_rect(18.0, 18.0, 52.0, 52.0, 10.9, 0.6, Color::rgba(255, 255, 255, 0.14));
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

        // Top-right mute & close circular controls
        surf.fill_circle(311.0, 34.0, 13.5, Color::rgba(255, 255, 255, 0.09));
        let spk = Color::rgba(255, 255, 255, 0.88);
        surf.fill_polygon(
            gfx,
            &[
                (306.5, 32.2),
                (308.8, 32.2),
                (311.6, 29.6),
                (311.6, 38.4),
                (308.8, 35.8),
                (306.5, 35.8),
            ],
            spk,
        );
        surf.draw_arc(gfx, 311.5, 34.0, 4.0, -48.0, 96.0, 1.4, spk, true);

        surf.fill_circle(347.0, 34.0, 13.5, Color::rgba(255, 255, 255, 0.09));
        surf.draw_line(343.2, 30.2, 350.8, 37.8, 1.6, Color::rgba(255, 255, 255, 0.85));
        surf.draw_line(343.2, 37.8, 350.8, 30.2, 1.6, Color::rgba(255, 255, 255, 0.85));

        surf.draw_line(18.0, 78.0, w - 18.0, 78.0, 0.6, Color::rgba(255, 255, 255, 0.09));

        // Clipped smooth vertical rolling synced lyrics
        if surf.push_round_clip(gfx, 14.0, 82.0, w - 28.0, h - 90.0, 8.0) {
            if self.lines.is_empty() {
                surf.draw_text(
                    gfx,
                    if self.track.is_empty() { "No music playing" } else { "♪" },
                    18.0,
                    126.0,
                    w - 36.0,
                    44.0,
                    16.0,
                    FontWeight::Bold,
                    TextAlign::Center,
                    Color::rgba(255, 255, 255, 0.55),
                    false,
                );
            } else {
                let cur = self.scroll_spring.val;
                let step_y = 33.0_f32;
                let center_y = 148.0_f32;
                let lo = (cur.floor() as isize - 3).max(0) as usize;
                let hi = ((cur.ceil() as isize + 3).max(0) as usize).min(self.lines.len().saturating_sub(1));
                let cur_idx = (cur.round() as isize).clamp(0, self.lines.len().saturating_sub(1) as isize) as usize;
                let cur_h = gfx.measure_wrapped_height(&self.lines[cur_idx], w - 42.0, 17.0, FontWeight::Bold);
                let wrap_pad = ((cur_h - 24.0) * 0.45).clamp(0.0, 14.0);

                for i in lo..=hi {
                    let diff = i as f32 - cur;
                    let push = if diff.abs() > 0.15 {
                        diff.signum() * wrap_pad * (diff.abs().min(1.0))
                    } else {
                        0.0
                    };
                    let off = diff * step_y + push;
                    let cy = center_y + off;
                    let edge = ((cy - 84.0) / 20.0).min(((h - 8.0) - cy) / 20.0).clamp(0.0, 1.0);
                    if edge <= 0.01 {
                        continue;
                    }
                    let near = (1.0 - (diff.abs())).clamp(0.0, 1.0);
                    let font_sz = 13.0 + 4.0 * near;
                    let alpha = (0.28 + 0.72 * near) * edge;
                    surf.draw_text_centered(
                        gfx,
                        &self.lines[i],
                        21.0,
                        cy - 26.0,
                        w - 42.0,
                        52.0,
                        font_sz,
                        FontWeight::Bold,
                        TextAlign::Center,
                        Color::rgba(255, 255, 255, alpha),
                        true,
                    );
                }
            }
            surf.pop_clip();
        }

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
            if x >= 332.0 && y <= 52.0 {
                let _ = ShowWindow(hwnd, SW_HIDE);
                return LRESULT(0);
            }
            if (296.0..328.0).contains(&x) && y <= 52.0 {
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
