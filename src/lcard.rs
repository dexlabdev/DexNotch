use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassExW,
    SendMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HTCAPTION, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::app_anim::{smoothstep, SpringVal};
use crate::gfx::{
    extract_album_glow, Color, FontWeight, GfxContext, GradStop, TextAlign, WindowSurface,
};
use crate::hud::{get_master_volume, set_master_mute, set_master_volume};
use crate::lyrics::LyricLine;

const LC_W: u32 = 380;
const LC_H: u32 = 236;

/// Floating synced-lyrics window matching Nusa's `380x236` `NusaLyricCard` (`65c765ad.png`).
/// Includes left-aligned 2-line wrapped lyrics and an expandable live Windows volume slider pill.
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
    pub vol_expanded: bool,
    pub vol_anim: SpringVal,
    pub vol_level: f32,
    pub vol_muted: bool,
    pub vol_dragging: bool,
    pub dirty: bool,
    pub last_tick: Instant,
}

impl LyricCard {
    pub fn new(gfx: &GfxContext) -> Option<Box<Self>> {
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

            let (v, m) = get_master_volume();
            let base_glow = Color::rgb(28, 58, 138);
            let mut b = Box::new(Self {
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
                vol_expanded: false,
                vol_anim: SpringVal::new(0.0),
                vol_level: v,
                vol_muted: m,
                vol_dragging: false,
                dirty: true,
                last_tick: Instant::now(),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *b as *mut Self) as isize);
            Some(b)
        }
    }

    pub fn toggle(&mut self, show: bool) {
        self.visible = show;
        self.dirty = true;
        self.last_tick = Instant::now();
        if show {
            let (v, m) = get_master_volume();
            self.vol_level = v;
            self.vol_muted = m;
        }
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

        if self.art_hash != art_hash {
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

        if self.vol_expanded && !self.vol_dragging {
            let (lv, mu) = get_master_volume();
            if (lv - self.vol_level).abs() > 0.015 || mu != self.vol_muted {
                self.vol_level = lv;
                self.vol_muted = mu;
                self.dirty = true;
            }
        }

        self.scroll_spring.target = self.active_idx as f32;
        let scroll_moving = self.scroll_spring.step_kd(dt, 120.0, 18.0, false);

        self.vol_anim.target = if self.vol_expanded { 1.0 } else { 0.0 };
        let vol_moving = self.vol_anim.step_kd(dt, 340.0, 26.0, false);

        let glow_diff = (self.glow_cur.r - self.glow_target.r).abs()
            + (self.glow_cur.g - self.glow_target.g).abs()
            + (self.glow_cur.b - self.glow_target.b).abs();
        let glow_moving = glow_diff > 0.008;
        if glow_moving {
            self.glow_cur = self.glow_cur.lerp(self.glow_target, (dt * 4.5).clamp(0.0, 1.0));
        }

        if !self.dirty && !scroll_moving && !vol_moving && !glow_moving {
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
                GradStop { pos: 1.0, color: self.glow_cur.with_alpha(0.38) },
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

        // Morphing Volume Slider Pill (`x = 326` collapsed -> `x = 160..326` expanded, 1:1 `65c765ad.png`)
        let vt = smoothstep(0.0, 1.0, self.vol_anim.val);
        let text_max_w = 208.0 - 134.0 * vt;
        if text_max_w > 32.0 {
            surf.draw_text(
                gfx,
                if self.track.is_empty() { "No music playing" } else { &self.track },
                80.0,
                21.0,
                text_max_w,
                22.0,
                14.0,
                FontWeight::SemiBold,
                TextAlign::Left,
                Color::rgb(255, 255, 255),
                false,
            );
            surf.draw_text(
                gfx,
                &self.artist,
                80.0,
                44.0,
                text_max_w,
                18.0,
                11.0,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgba(255, 255, 255, 0.52),
                false,
            );
        }

        let pill_w = 27.0 + (166.0 - 27.0) * vt;
        let pill_x = 324.5 - pill_w;
        let pill_y = 20.5;
        let pill_h = 27.0;
        surf.fill_round_rect(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_h * 0.5,
            Color::rgba(38, 40, 46, 0.90),
        );
        if vt > 0.08 {
            surf.stroke_round_rect(
                pill_x,
                pill_y,
                pill_w,
                pill_h,
                pill_h * 0.5,
                0.7,
                Color::rgba(255, 255, 255, 0.10 * vt),
            );
        }
        if vt > 0.35 {
            let tx0 = pill_x + 14.0;
            let tx_w = (pill_w - 50.0).max(10.0);
            let ty = pill_y + 11.75;
            surf.fill_round_rect(tx0, ty, tx_w, 3.5, 1.75, Color::rgba(255, 255, 255, 0.25 * vt));
            let fill_f = if self.vol_muted { 0.0 } else { self.vol_level.clamp(0.0, 1.0) };
            let fw = (tx_w * fill_f).max(if fill_f > 0.01 { 4.0 } else { 0.0 });
            if fw > 0.5 {
                surf.fill_round_rect(tx0, ty, fw, 3.5, 1.75, Color::rgba(255, 255, 255, 0.96 * vt));
                surf.fill_circle(tx0 + fw, ty + 1.75, 4.0, Color::rgba(255, 255, 255, vt));
            }
        }

        // Speaker icon on right end of volume pill (`cx = 311, cy = 34`)
        let spk = Color::rgba(255, 255, 255, if self.vol_muted { 0.42 } else { 0.90 });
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
        if self.vol_muted {
            surf.draw_line(313.5, 31.2, 317.8, 36.8, 1.3, spk);
            surf.draw_line(313.5, 36.8, 317.8, 31.2, 1.3, spk);
        } else {
            surf.draw_arc(gfx, 311.5, 34.0, 4.0, -48.0, 96.0, 1.4, spk, true);
        }

        // Top-right circular dock-back button (`cx = 347, cy = 34`, 1:1 `65c765ad.png`)
        surf.fill_circle(347.0, 34.0, 13.5, Color::rgba(255, 255, 255, 0.09));
        let dc = Color::rgba(255, 255, 255, 0.88);
        surf.draw_line(343.0, 30.2, 351.0, 30.2, 1.5, dc);
        surf.draw_polyline(gfx, &[(343.2, 36.8), (347.0, 32.8), (350.8, 36.8)], 1.5, dc, false, true);

        surf.draw_line(18.0, 78.0, w - 18.0, 78.0, 0.6, Color::rgba(255, 255, 255, 0.09));

        // Left-aligned 2-line wrapped synced lyrics (past faded · active white 2-line · coming faded, 1:1 `65c765ad.png`)
        let lx = 20.0;
        let lw = w - 40.0;
        if surf.push_round_clip(gfx, 14.0, 82.0, w - 28.0, h - 90.0, 8.0) {
            if self.lines.is_empty() {
                surf.draw_text(
                    gfx,
                    if self.track.is_empty() { "No music playing" } else { "♪" },
                    lx,
                    126.0,
                    lw,
                    44.0,
                    16.0,
                    FontWeight::Bold,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.55),
                    false,
                );
            } else {
                let cur = self.scroll_spring.val.clamp(0.0, self.lines.len().saturating_sub(1) as f32);
                let base_i = (cur.floor() as usize).min(self.lines.len().saturating_sub(1));
                let next_i = (base_i + 1).min(self.lines.len().saturating_sub(1));
                let frac = (cur - base_i as f32).clamp(0.0, 1.0);

                let measure_slot = |idx: usize, fsz: f32| -> f32 {
                    gfx.measure_wrapped_height(&self.lines[idx], lw, fsz, FontWeight::Bold)
                        .clamp(22.0, 48.0)
                };
                let h_base = measure_slot(base_i, 15.2);
                let h_next = measure_slot(next_i, 15.2);
                let active_h = h_base + (h_next - h_base) * frac;

                let lo = (base_i as isize - 1).max(0) as usize;
                let hi = ((next_i as isize + 2) as usize).min(self.lines.len().saturating_sub(1));
                let center_y = 148.0 - active_h * 0.5;

                // Compute continuous non-overlapping top positions relative to smoothed `cur`
                for i in lo..=hi {
                    let diff = i as f32 - cur;
                    if diff < -1.5 || diff > 2.2 {
                        continue;
                    }
                    let near = (1.0 - diff.abs()).clamp(0.0, 1.0);
                    let fsz = 13.4 + 1.8 * near;
                    let ih = measure_slot(i, fsz);
                    let y = if diff < 0.0 {
                        center_y + diff * (ih + 10.0)
                    } else if diff <= 1.0 {
                        center_y + diff * (active_h + 10.0)
                    } else {
                        let mid_h = if i > 0 { measure_slot(i - 1, 13.6) } else { 24.0 };
                        center_y + active_h + 10.0 + (diff - 1.0) * (mid_h + 10.0)
                    };
                    let fade_top = ((y - 80.0) / 16.0).clamp(0.0, 1.0);
                    let fade_bot = (((h - 10.0) - (y + 18.0)) / 18.0).clamp(0.0, 1.0);
                    let alpha = (0.30 + 0.70 * near) * fade_top.min(fade_bot);
                    if alpha <= 0.02 {
                        continue;
                    }
                    surf.draw_text(
                        gfx,
                        &self.lines[i],
                        lx,
                        y,
                        lw,
                        ih + 4.0,
                        fsz,
                        FontWeight::Bold,
                        TextAlign::Left,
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut LyricCard;
    match msg {
        WM_LBUTTONDOWN if !ptr.is_null() => {
            let lc = &mut *ptr;
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if x >= 332.0 && y <= 52.0 {
                lc.toggle(false);
                return LRESULT(0);
            }
            // Speaker toggle button at (311, 34)
            if (298.0..327.0).contains(&x) && y <= 52.0 {
                lc.vol_expanded = !lc.vol_expanded;
                if lc.vol_expanded {
                    let (v, m) = get_master_volume();
                    lc.vol_level = v;
                    lc.vol_muted = m;
                }
                lc.dirty = true;
                return LRESULT(0);
            }
            // Draggable volume slider track when expanded (`164..298`)
            if lc.vol_expanded && (164.0..298.0).contains(&x) && (16.0..52.0).contains(&y) {
                let frac = ((x - 172.0) / 116.0).clamp(0.0, 1.0);
                lc.vol_dragging = true;
                lc.vol_level = frac;
                lc.vol_muted = false;
                set_master_volume(frac);
                lc.dirty = true;
                let _ = SetCapture(hwnd);
                return LRESULT(0);
            }
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            LRESULT(0)
        }
        WM_MOUSEMOVE if !ptr.is_null() => {
            let lc = &mut *ptr;
            if lc.vol_dragging {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let frac = ((x - 172.0) / 116.0).clamp(0.0, 1.0);
                lc.vol_level = frac;
                lc.vol_muted = false;
                set_master_volume(frac);
                lc.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP if !ptr.is_null() => {
            let lc = &mut *ptr;
            if lc.vol_dragging {
                lc.vol_dragging = false;
                let _ = ReleaseCapture();
                lc.dirty = true;
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL if !ptr.is_null() => {
            let lc = &mut *ptr;
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            let step = if delta > 0 { 0.05 } else { -0.05 };
            let next = (lc.vol_level + step).clamp(0.0, 1.0);
            lc.vol_level = next;
            lc.vol_muted = false;
            set_master_volume(next);
            lc.dirty = true;
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize),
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
fn _unused(_m: fn(bool)) {
    let _ = set_master_mute;
}
