use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, PostMessageW,
    RegisterClassExW, SendMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HTCAPTION, HWND_TOPMOST, SM_CXSCREEN, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::config::{data_dir, safe_write};
use crate::gfx::{
    extract_album_glow, rect_contains, Color, FontWeight, GfxContext, GradStop, TextAlign,
    WindowSurface,
};
use crate::json::{self, JsonValue};
use crate::media::MediaService;
use crate::system::{get_clipboard_text, open_target};

pub const WM_PCARD_ACTION: u32 = WM_APP + 60;
pub const PC_ACT_PREV: usize = 1;
pub const PC_ACT_TOGGLE: usize = 2;
pub const PC_ACT_NEXT: usize = 3;
pub const PC_ACT_OPEN_SOURCE: usize = 4;

const PC_W: u32 = 348;
const PC_H: u32 = 264;

#[derive(Debug, Clone)]
pub struct RecentTrack {
    pub title: String,
    pub artist: String,
    pub app_id: String,
    pub dur_ms: i64,
}

#[derive(Debug, Clone)]
pub struct SavedPlaylist {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
struct CardHit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: &'static str,
    arg: usize,
}

/// Floating Queue, Recently Played & Saved Playlists popout card (avoids yanking focus to Spotify).
pub struct PlaylistCard {
    pub hwnd: HWND,
    pub main_hwnd: HWND,
    pub surface: Option<WindowSurface>,
    pub visible: bool,
    pub tab: usize, // 0 = Recent / Queue, 1 = Playlists
    pub recent: Vec<RecentTrack>,
    pub playlists: Vec<SavedPlaylist>,
    pub cur_title: String,
    pub cur_artist: String,
    pub cur_app_id: String,
    pub cur_playing: bool,
    pub art_hash: u64,
    pub art_bmp: Option<ID2D1Bitmap1>,
    pub glow_cur: Color,
    pub glow_target: Color,
    pub dirty: bool,
    pub status_msg: String,
    render_urls: Vec<String>,
    hits: Vec<CardHit>,
    pub last_tick: Instant,
}

impl PlaylistCard {
    pub fn new(gfx: &GfxContext, main_hwnd: HWND) -> Option<Box<Self>> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let cls = w!("DexNotchPlaylistCard");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(playlist_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let sw = windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXSCREEN);
            let x = ((sw - PC_W as i32) / 2).max(20);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("DexNotch Playlists"),
                WS_POPUP,
                x,
                192,
                PC_W as i32,
                PC_H as i32,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let mut surface = WindowSurface::new(gfx, hwnd, PC_W, PC_H).ok();
            if let Some(s) = surface.as_mut() {
                s.setup_glass_backdrop(gfx);
            }

            let base_glow = Color::rgb(28, 58, 138);
            let mut b = Box::new(Self {
                hwnd,
                main_hwnd,
                surface,
                visible: false,
                tab: 0,
                recent: Vec::new(),
                playlists: load_playlists(),
                cur_title: String::new(),
                cur_artist: String::new(),
                cur_app_id: String::new(),
                cur_playing: false,
                art_hash: 0,
                art_bmp: None,
                glow_cur: base_glow,
                glow_target: base_glow,
                dirty: true,
                status_msg: String::new(),
                render_urls: Vec::new(),
                hits: Vec::new(),
                last_tick: Instant::now(),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *b as *mut Self) as isize);
            Some(b)
        }
    }

    pub fn push_recent(&mut self, title: &str, artist: &str, app_id: &str, dur_ms: i64) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        if let Some(first) = self.recent.first() {
            if first.title == t && first.artist == artist.trim() {
                return;
            }
        }
        self.recent.retain(|r| !(r.title == t && r.artist == artist.trim()));
        self.recent.insert(
            0,
            RecentTrack {
                title: t.to_string(),
                artist: artist.trim().to_string(),
                app_id: app_id.to_string(),
                dur_ms,
            },
        );
        if self.recent.len() > 14 {
            self.recent.truncate(14);
        }
        self.dirty = true;
    }

    pub fn toggle(&mut self, show: bool) {
        self.visible = show;
        self.dirty = true;
        unsafe {
            if show {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn update_and_draw(
        &mut self,
        gfx: &GfxContext,
        title: &str,
        artist: &str,
        app_id: &str,
        playing: bool,
        art_hash: u64,
        art_bytes: &[u8],
        custom_playlist_url: &str,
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
            self.glow_target = if art_bytes.is_empty() {
                Color::rgb(28, 58, 138)
            } else {
                extract_album_glow(gfx, art_bytes)
            };
            self.dirty = true;
        }
        if self.cur_title != title
            || self.cur_artist != artist
            || self.cur_app_id != app_id
            || self.cur_playing != playing
        {
            self.cur_title = title.to_string();
            self.cur_artist = artist.to_string();
            self.cur_app_id = app_id.to_string();
            self.cur_playing = playing;
            self.dirty = true;
        }

        let gdiff = (self.glow_cur.r - self.glow_target.r).abs()
            + (self.glow_cur.g - self.glow_target.g).abs()
            + (self.glow_cur.b - self.glow_target.b).abs();
        if gdiff > 0.008 {
            self.glow_cur = self.glow_cur.lerp(self.glow_target, (dt * 4.5).clamp(0.0, 1.0));
            self.dirty = true;
        }
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.draw_now(gfx, custom_playlist_url);
    }

    fn draw_now(&mut self, gfx: &GfxContext, custom_playlist_url: &str) {
        let Some(surf) = &self.surface else { return };
        let w = PC_W as f32;
        let h = PC_H as f32;
        let mut hits = Vec::new();

        surf.update_glass_clip(gfx, 0.0, 0.0, w, h, 24.0, 0.88);
        surf.begin_draw();

        surf.fill_round_rect(0.0, 0.0, w, h, 24.0, Color::rgba(8, 10, 15, 0.94));
        if surf.push_round_clip(gfx, 0.0, 0.0, w, h, 24.0) {
            let glow_stops = [
                GradStop { pos: 0.0, color: self.glow_cur.with_alpha(0.0) },
                GradStop { pos: 0.45, color: self.glow_cur.with_alpha(0.09) },
                GradStop { pos: 0.82, color: self.glow_cur.with_alpha(0.22) },
                GradStop { pos: 1.0, color: self.glow_cur.with_alpha(0.36) },
            ];
            surf.fill_round_rect_grad(0.0, h * 0.45, w, h * 0.55, 0.0, 0.0, h * 0.45, 0.0, h, &glow_stops);
            surf.pop_clip();
        }
        surf.stroke_round_rect_rim(0.5, 0.5, w - 1.0, h - 1.0, 24.0, 0.9, 0.82);

        // Top drag bar
        surf.fill_round_rect(w * 0.5 - 18.0, 7.0, 36.0, 3.8, 1.9, Color::rgba(255, 255, 255, 0.25));

        // Album art + Header title
        if let Some(bmp) = self.art_bmp.as_ref() {
            if surf.push_round_clip(gfx, 16.0, 16.0, 42.0, 42.0, 9.5) {
                surf.draw_bitmap(bmp, 16.0, 16.0, 42.0, 42.0, 1.0);
                surf.pop_clip();
            }
            surf.stroke_round_rect(16.0, 16.0, 42.0, 42.0, 9.5, 0.6, Color::rgba(255, 255, 255, 0.14));
        } else {
            surf.fill_round_rect(16.0, 16.0, 42.0, 42.0, 9.5, Color::rgba(255, 255, 255, 0.08));
            surf.draw_text(
                gfx,
                "♪",
                16.0,
                16.0,
                42.0,
                42.0,
                18.0,
                FontWeight::Bold,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.50),
                false,
            );
        }

        let head_t = if self.cur_title.is_empty() {
            "Queue & Playlists"
        } else {
            &self.cur_title
        };
        let src = MediaService::friendly_source_name(&self.cur_app_id);
        let head_s = if self.cur_artist.is_empty() {
            src.to_string()
        } else {
            format!("{} · {}", self.cur_artist, src)
        };
        surf.draw_text(
            gfx,
            head_t,
            68.0,
            18.0,
            196.0,
            20.0,
            13.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        surf.draw_text(
            gfx,
            &head_s,
            68.0,
            37.0,
            196.0,
            16.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.50),
            false,
        );

        // Top-right "Open App" button (arrow-up-right) + Close button
        surf.fill_circle(286.0, 32.0, 12.0, Color::rgba(255, 255, 255, 0.09));
        surf.draw_polyline(
            gfx,
            &[(282.5, 35.5), (289.5, 28.5), (284.5, 28.5), (289.5, 28.5), (289.5, 33.5)],
            1.4,
            Color::rgba(255, 255, 255, 0.85),
            false,
            true,
        );
        hits.push(CardHit { x: 272.0, y: 18.0, w: 28.0, h: 28.0, id: "open_app", arg: 0 });

        surf.fill_circle(318.0, 32.0, 12.0, Color::rgba(255, 255, 255, 0.09));
        surf.draw_line(314.5, 28.5, 321.5, 35.5, 1.5, Color::rgba(255, 255, 255, 0.85));
        surf.draw_line(314.5, 35.5, 321.5, 28.5, 1.5, Color::rgba(255, 255, 255, 0.85));
        hits.push(CardHit { x: 304.0, y: 18.0, w: 28.0, h: 28.0, id: "close", arg: 0 });

        // Segmented tabs: Queue / Recent | Playlists
        let seg_x = 16.0;
        let seg_y = 66.0;
        let seg_w = w - 32.0;
        surf.fill_round_rect(seg_x, seg_y, seg_w, 24.0, 8.0, Color::rgba(255, 255, 255, 0.06));
        let half = (seg_w - 4.0) * 0.5;
        for (ti, lbl) in ["Recent Queue", "Playlists"].iter().enumerate() {
            let tx = seg_x + 2.0 + ti as f32 * half;
            let active = self.tab == ti;
            if active {
                surf.fill_round_rect(tx, seg_y + 2.0, half, 20.0, 6.5, Color::rgba(255, 255, 255, 0.14));
            }
            surf.draw_text(
                gfx,
                lbl,
                tx,
                seg_y + 2.0,
                half,
                20.0,
                10.5,
                if active { FontWeight::SemiBold } else { FontWeight::Regular },
                TextAlign::Center,
                if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.55) },
                false,
            );
            hits.push(CardHit { x: tx, y: seg_y, w: half, h: 24.0, id: "tab", arg: ti });
        }

        if self.tab == 0 {
            if self.recent.is_empty() {
                surf.draw_text(
                    gfx,
                    "Play any song on Spotify, YouTube Music, or browser to populate your live queue.",
                    24.0,
                    124.0,
                    w - 48.0,
                    48.0,
                    11.2,
                    FontWeight::Regular,
                    TextAlign::Center,
                    Color::rgba(255, 255, 255, 0.45),
                    true,
                );
            } else {
                for (idx, r) in self.recent.iter().take(4).enumerate() {
                    let ry = 98.0 + idx as f32 * 30.0;
                    let is_now = idx == 0 && !self.cur_title.is_empty() && r.title == self.cur_title;
                    surf.fill_round_rect(
                        16.0,
                        ry,
                        w - 32.0,
                        27.0,
                        8.5,
                        if is_now { Color::rgba(10, 132, 255, 0.18) } else { Color::rgba(255, 255, 255, 0.04) },
                    );
                    if is_now {
                        surf.fill_circle(28.0, ry + 13.5, 3.2, Color::rgb(52, 211, 153));
                    } else {
                        surf.draw_text(
                            gfx,
                            &format!("{}", idx + 1),
                            21.0,
                            ry,
                            14.0,
                            27.0,
                            9.5,
                            FontWeight::Medium,
                            TextAlign::Center,
                            Color::rgba(255, 255, 255, 0.40),
                            false,
                        );
                    }
                    let row_sub = if r.artist.is_empty() {
                        MediaService::friendly_source_name(&r.app_id).to_string()
                    } else {
                        r.artist.clone()
                    };
                    surf.draw_text(
                        gfx,
                        &r.title,
                        39.0,
                        ry + 1.0,
                        w - 134.0,
                        15.0,
                        11.0,
                        FontWeight::SemiBold,
                        TextAlign::Left,
                        Color::rgb(255, 255, 255),
                        false,
                    );
                    surf.draw_text(
                        gfx,
                        &row_sub,
                        39.0,
                        ry + 14.0,
                        w - 134.0,
                        12.0,
                        9.2,
                        FontWeight::Regular,
                        TextAlign::Left,
                        Color::rgba(255, 255, 255, 0.48),
                        false,
                    );
                    if r.dur_ms > 0 {
                        let s = (r.dur_ms / 1000).max(0);
                        surf.draw_text(
                            gfx,
                            &format!("{:02}:{:02}", s / 60, s % 60),
                            w - 76.0,
                            ry,
                            52.0,
                            27.0,
                            9.8,
                            FontWeight::Regular,
                            TextAlign::Right,
                            Color::rgba(255, 255, 255, 0.45),
                            false,
                        );
                    }
                }
            }
        } else {
            // Playlists tab: custom playlist URL + saved presets + Paste clipboard playlist
            let mut items: Vec<SavedPlaylist> = Vec::new();
            if !custom_playlist_url.trim().is_empty() {
                items.push(SavedPlaylist {
                    name: "Your Default Playlist".into(),
                    url: custom_playlist_url.trim().to_string(),
                });
            }
            for p in &self.playlists {
                if items.len() < 3 {
                    items.push(p.clone());
                }
            }
            self.render_urls = items.iter().map(|x| x.url.clone()).collect();
            for (idx, pl) in items.iter().enumerate() {
                let ry = 98.0 + idx as f32 * 30.0;
                surf.fill_round_rect(16.0, ry, w - 32.0, 27.0, 8.5, Color::rgba(255, 255, 255, 0.05));
                surf.draw_text(
                    gfx,
                    &pl.name,
                    26.0,
                    ry + 1.0,
                    w - 104.0,
                    14.0,
                    11.0,
                    FontWeight::SemiBold,
                    TextAlign::Left,
                    Color::rgb(255, 255, 255),
                    false,
                );
                surf.draw_text(
                    gfx,
                    &pl.url,
                    26.0,
                    ry + 14.0,
                    w - 104.0,
                    12.0,
                    8.8,
                    FontWeight::Regular,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, 0.42),
                    false,
                );
                surf.fill_round_rect(w - 72.0, ry + 4.5, 48.0, 18.0, 9.0, Color::rgba(10, 132, 255, 0.25));
                surf.draw_text(
                    gfx,
                    "Open",
                    w - 72.0,
                    ry + 4.5,
                    48.0,
                    18.0,
                    9.5,
                    FontWeight::SemiBold,
                    TextAlign::Center,
                    Color::rgb(96, 165, 250),
                    false,
                );
                hits.push(CardHit { x: 16.0, y: ry, w: w - 32.0, h: 27.0, id: "launch_pl", arg: idx });
            }
            let add_y = 98.0 + items.len() as f32 * 30.0;
            surf.fill_round_rect(16.0, add_y, w - 32.0, 26.0, 8.5, Color::rgba(255, 255, 255, 0.08));
            let add_lbl = if !self.status_msg.is_empty() {
                self.status_msg.as_str()
            } else {
                "+ Paste Playlist URL from Clipboard"
            };
            surf.draw_text(
                gfx,
                add_lbl,
                16.0,
                add_y,
                w - 32.0,
                26.0,
                10.5,
                FontWeight::Medium,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.85),
                false,
            );
            hits.push(CardHit { x: 16.0, y: add_y, w: w - 32.0, h: 26.0, id: "paste_pl", arg: 0 });
        }

        // Bottom Transport Bar (Prev / Play-Pause / Next) inside the Popout Card
        surf.draw_line(16.0, 222.0, w - 16.0, 222.0, 0.65, Color::rgba(255, 255, 255, 0.08));
        let fcy = 242.0;
        let bcol = Color::rgba(255, 255, 255, 0.88);
        // Prev
        surf.fill_polygon(gfx, &[(112.0, fcy - 4.5), (104.0, fcy), (112.0, fcy + 4.5)], bcol);
        surf.fill_polygon(gfx, &[(120.0, fcy - 4.5), (112.0, fcy), (120.0, fcy + 4.5)], bcol);
        hits.push(CardHit { x: 96.0, y: 226.0, w: 34.0, h: 32.0, id: "prev", arg: 0 });
        // Play / Pause
        if self.cur_playing {
            surf.fill_round_rect(167.0, fcy - 6.5, 4.2, 13.0, 1.5, bcol);
            surf.fill_round_rect(175.0, fcy - 6.5, 4.2, 13.0, 1.5, bcol);
        } else {
            surf.fill_polygon(gfx, &[(168.0, fcy - 6.5), (181.0, fcy), (168.0, fcy + 6.5)], bcol);
        }
        hits.push(CardHit { x: 156.0, y: 224.0, w: 36.0, h: 36.0, id: "toggle", arg: 0 });
        // Next
        surf.fill_polygon(gfx, &[(228.0, fcy - 4.5), (236.0, fcy), (228.0, f32::from(fcy + 4.5))], bcol);
        surf.fill_polygon(gfx, &[(236.0, fcy - 4.5), (244.0, fcy), (236.0, fcy + 4.5)], bcol);
        hits.push(CardHit { x: 218.0, y: 226.0, w: 34.0, h: 32.0, id: "next", arg: 0 });

        self.hits = hits;
        let _ = surf.end_draw();
    }

    pub fn close(&mut self) {
        self.visible = false;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn load_playlists() -> Vec<SavedPlaylist> {
    let path = data_dir().join("playlists.json");
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(val) = json::parse(&raw) {
            if let Some(arr) = val.as_array() {
                let mut out = Vec::new();
                for item in arr {
                    let name = item.get_str("name").unwrap_or("Playlist").to_string();
                    let url = item.get_str("url").unwrap_or("").to_string();
                    if !url.is_empty() {
                        out.push(SavedPlaylist { name, url });
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
    }
    vec![
        SavedPlaylist {
            name: "Spotify Liked Songs".into(),
            url: "spotify:collection:tracks".into(),
        },
        SavedPlaylist {
            name: "Spotify Discover Weekly".into(),
            url: "spotify:playlist:37i9dQZEVXcJZyENOWUFo7".into(),
        },
        SavedPlaylist {
            name: "YouTube Music Library".into(),
            url: "https://music.youtube.com/library/playlists".into(),
        },
    ]
}

fn save_playlists(list: &[SavedPlaylist]) {
    let mut arr = Vec::new();
    for p in list {
        let mut obj = std::collections::BTreeMap::new();
        obj.insert("name".into(), JsonValue::String(p.name.clone()));
        obj.insert("url".into(), JsonValue::String(p.url.clone()));
        arr.push(JsonValue::Object(obj));
    }
    let _ = safe_write(
        &data_dir().join("playlists.json"),
        JsonValue::Array(arr).to_json_string().as_bytes(),
    );
}

unsafe extern "system" fn playlist_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PlaylistCard;
    match msg {
        WM_LBUTTONDOWN if !ptr.is_null() => {
            let pc = &mut *ptr;
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Some(hit) = pc.hits.iter().find(|h| rect_contains(h.x, h.y, h.w, h.h, x, y)).cloned() {
                match hit.id {
                    "close" => pc.toggle(false),
                    "open_app" => {
                        let _ = PostMessageW(pc.main_hwnd, WM_PCARD_ACTION, WPARAM(PC_ACT_OPEN_SOURCE), LPARAM(0));
                    }
                    "prev" => {
                        let _ = PostMessageW(pc.main_hwnd, WM_PCARD_ACTION, WPARAM(PC_ACT_PREV), LPARAM(0));
                    }
                    "toggle" => {
                        let _ = PostMessageW(pc.main_hwnd, WM_PCARD_ACTION, WPARAM(PC_ACT_TOGGLE), LPARAM(0));
                    }
                    "next" => {
                        let _ = PostMessageW(pc.main_hwnd, WM_PCARD_ACTION, WPARAM(PC_ACT_NEXT), LPARAM(0));
                    }
                    "tab" => {
                        pc.tab = hit.arg;
                        pc.status_msg.clear();
                        pc.dirty = true;
                    }
                    "paste_pl" => {
                        if let Some(txt) = get_clipboard_text() {
                            let url = txt.trim().to_string();
                            if !url.is_empty() {
                                let label = format!("Saved Playlist #{}", pc.playlists.len() + 1);
                                pc.playlists.insert(0, SavedPlaylist { name: label, url });
                                save_playlists(&pc.playlists);
                                pc.status_msg = "Added from clipboard!".into();
                                pc.dirty = true;
                            } else {
                                pc.status_msg = "Clipboard empty".into();
                                pc.dirty = true;
                            }
                        }
                    }
                    "launch_pl" => {
                        if let Some(url) = pc.render_urls.get(hit.arg) {
                            open_target(url);
                        } else {
                            let _ = PostMessageW(pc.main_hwnd, WM_PCARD_ACTION, WPARAM(PC_ACT_OPEN_SOURCE), LPARAM(0));
                        }
                    }
                    _ => {}
                }
                return LRESULT(0);
            }
            let _ = ReleaseCapture();
            let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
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
