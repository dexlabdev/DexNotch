use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::IDropTarget;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, MessageBoxW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, MB_ICONINFORMATION, MB_OK, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_CHAR, WM_CLIPBOARDUPDATE, WM_COMMAND, WM_DESTROY,
    WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_TIMER,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::app_anim::SpringVal;
use crate::app_pages::{draw_expanded_page, HitZone, PageAction, PageRenderCtx};
use crate::ask::{ask_submit, save_and_verify_key, AskState};
use crate::clipboard::ClipboardHistory;
use crate::config::{data_dir, NotchStyle, PageId, Settings, APP_VERSION};
use crate::fx::{refresh_rates_async, FxRates};
use crate::gcal::{connect_and_sync, sync_now, GcalState};
use crate::gfx::{rect_contains, Color, FontWeight, GfxContext, TextAlign, WindowSurface};
use crate::headset::{spawn_bluetooth_watcher, BluetoothEvent};
use crate::hotkey::{register_all, unregister_all, HK_ID_ASK, HK_ID_NOTE, HK_ID_OCR, HK_ID_SEL};
use crate::hud::{HudKind, HudTracker};
use crate::lcard::LyricCard;
use crate::lyrics::{request_lyrics, LyricsState};
use crate::media::{spawn_media_poller, MediaCommand, MediaSnapshot, MediaService};
use crate::noteed::{NoteEditorAction, NoteEditorWindow};
use crate::notes::NotesStore;
use crate::notif::{spawn_notif_watcher, NotifState};
use crate::ocr::{run_ocr_rect_async, OcrResultState};
use crate::ocr_overlay::OcrOverlay;
use crate::pomo::Pomodoro;
use crate::prayer::{
    compute_prayer_times, refresh_location_async, resolve_city, PrayerSchedule,
};
use crate::selask::{capture_selection_text, run_selected_action, SelAskState};
use crate::settings::{SettingsAction, SettingsWindow};
use crate::shelf::{register_drop_target, DropPayload, DropQueue, ShelfStore};
use crate::system::{
    get_clipboard_text, is_fullscreen_on_monitor, list_monitors, open_target, play_chime,
    send_ctrl_v, set_clipboard_text, set_startup_enabled, to_wide, windows_transparency_enabled,
    MonitorInfo,
};
use crate::todo::TodoStore;
use crate::tour::TourWindow;
use crate::translate::{translate_async, LANGUAGES};
use crate::tray::{
    TrayIcon, CMD_ABOUT, CMD_DISPLAY_BASE, CMD_EXIT, CMD_MASCOT, CMD_MINIMAL, CMD_OPEN_NOTCH,
    CMD_SETTINGS, CMD_SIZE_100, CMD_SIZE_115, CMD_SIZE_130, CMD_SIZE_150, CMD_STARTUP, CMD_TOUR,
    WM_TRAY_ICON,
};
use crate::water::WaterTracker;
use crate::widgets::{refresh_weather_async, WeatherState, WIDGET_CATALOG};

const TIMER_FRAME: usize = 1;
const TIMER_SLOW: usize = 2;
const CANVAS_MAX_W: u32 = 820;
const CANVAS_MAX_H: u32 = 340;

pub struct DexNotchApp {
    pub hwnd: HWND,
    pub gfx: GfxContext,
    pub surface: WindowSurface,
    pub settings: Settings,
    pub monitors: Vec<MonitorInfo>,
    pub tray: TrayIcon,

    // Child windows
    pub settings_win: Option<Box<SettingsWindow>>,
    pub tour_win: Option<Box<TourWindow>>,
    pub lyric_card: Option<LyricCard>,
    pub note_editor: Option<Box<NoteEditorWindow>>,
    pub ocr_overlay: Option<Box<OcrOverlay>>,

    // State & background services
    pub media: Arc<Mutex<MediaSnapshot>>,
    pub lyrics: Arc<Mutex<LyricsState>>,
    pub notifs: Arc<Mutex<NotifState>>,
    pub bt_events: Arc<Mutex<Vec<BluetoothEvent>>>,
    pub prayer: Arc<Mutex<PrayerSchedule>>,
    pub weather: Arc<Mutex<WeatherState>>,
    pub fx: Arc<Mutex<FxRates>>,
    pub gcal: Arc<Mutex<GcalState>>,
    pub ask: Arc<Mutex<AskState>>,
    pub sel_ask: Arc<Mutex<SelAskState>>,
    pub ocr_res: Arc<Mutex<OcrResultState>>,
    pub drop_queue: DropQueue,
    pub drop_hovering: Arc<AtomicBool>,
    pub _drop_target: Option<IDropTarget>,

    // Local stores
    pub todo: TodoStore,
    pub notes: NotesStore,
    pub pomo: Pomodoro,
    pub water: WaterTracker,
    pub shelf: ShelfStore,
    pub clip: ClipboardHistory,
    pub hud: HudTracker,

    // Cached artwork bitmap
    art_bmp: Option<ID2D1Bitmap1>,
    art_hash: u64,

    // UI & animation state
    pub expanded: bool,
    pub pinned_open: bool,
    pub active_page: PageId,
    pub shelf_tab: usize,
    pub ask_input: String,
    pub ask_translate_mode: bool,
    pub ask_typing: bool,
    pub todo_input_mode: bool,
    pub todo_input_buf: String,
    pub hidden_fullscreen: bool,

    spring_w: SpringVal,
    spring_h: SpringVal,
    spring_r: SpringVal,
    last_frame: Instant,
    tick_count: u64,
    hover_open_since: Option<Instant>,
    hover_leave_since: Option<Instant>,
    last_rgn: (i32, i32, i32, i32, i32),
    hits: Vec<HitZone>,
    wm_taskbar_created: u32,
}

impl DexNotchApp {
    pub fn run(open_settings_arg: bool, open_tour_arg: bool) -> Result<(), String> {
        let gfx = GfxContext::new()?;
        let settings = Settings::load();
        let monitors = list_monitors();

        unsafe {
            let hinst = GetModuleHandleW(None).map_err(|e| format!("hinst: {:?}", e))?;
            let cls = w!("DexNotchWindow");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(notch_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let mon = monitors.get(settings.display).unwrap_or(&monitors[0]);
            let cw = CANVAS_MAX_W as i32;
            let ch = CANVAS_MAX_H as i32;
            let wx = mon.rect.left + (mon.rect.right - mon.rect.left - cw) / 2;
            let wy = mon.rect.top;

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                cls,
                w!("DexNotch"),
                WS_POPUP,
                wx,
                wy,
                cw,
                ch,
                None,
                None,
                hinst,
                None,
            )
            .map_err(|e| format!("CreateWindowExW: {:?}", e))?;

            let mut surface = WindowSurface::new(&gfx, hwnd, CANVAS_MAX_W, CANVAS_MAX_H)?;
            surface.setup_glass_backdrop(&gfx);

            let tray = TrayIcon::new(hwnd);
            ClipboardHistory::attach(hwnd);

            let drop_queue: DropQueue = Arc::new(Mutex::new(Vec::new()));
            let drop_hovering = Arc::new(AtomicBool::new(false));
            let drop_target = register_drop_target(hwnd, drop_queue.clone(), drop_hovering.clone());

            let media = Arc::new(Mutex::new(MediaSnapshot::default()));
            spawn_media_poller(media.clone());

            let notifs = Arc::new(Mutex::new(NotifState::default()));
            spawn_notif_watcher(notifs.clone());

            let bt_events = Arc::new(Mutex::new(Vec::new()));
            spawn_bluetooth_watcher(bt_events.clone());

            let lyrics = Arc::new(Mutex::new(LyricsState::default()));
            let prayer = Arc::new(Mutex::new(PrayerSchedule::default()));
            let weather = Arc::new(Mutex::new(WeatherState::default()));
            let fx = Arc::new(Mutex::new(FxRates::load()));
            refresh_rates_async(fx.clone());

            let gcal = Arc::new(Mutex::new(GcalState::default()));
            if let Ok(mut g) = gcal.lock() {
                g.load_cached();
            }
            sync_now(gcal.clone());

            let ask = Arc::new(Mutex::new(AskState::default()));
            if let Ok(mut a) = ask.lock() {
                a.refresh_key_status();
            }

            // Initialize prayer & weather coordinates
            if settings.prayer_location == "auto" {
                refresh_location_async(prayer.clone(), settings.prayer_method, settings.prayer_adj);
            } else {
                let city = resolve_city(&settings.prayer_city);
                let times = compute_prayer_times(city.lat, city.lon, city.tz, settings.prayer_method, settings.prayer_adj);
                if let Ok(mut p) = prayer.lock() {
                    p.lat = city.lat;
                    p.lon = city.lon;
                    p.times_min = times;
                    p.location_label = city.name.into();
                }
            }
            let (wlat, wlon) = prayer.lock().map(|p| (p.lat, p.lon)).unwrap_or((-6.2088, 106.8456));
            refresh_weather_async(weather.clone(), wlat, wlon);

            let todo = TodoStore::load();
            let notes = NotesStore::load();
            let pomo = Pomodoro::new(settings.focus_min);
            let water = WaterTracker::load();
            let shelf = ShelfStore::load(settings.shelf_clear);
            let clip = ClipboardHistory::load(settings.clipboard_keep);
            let hud = HudTracker::new();

            let settings_win = SettingsWindow::new(&gfx);
            let tour_win = TourWindow::new(&gfx);
            let lyric_card = LyricCard::new(&gfx);
            let note_editor = NoteEditorWindow::new();
            let ocr_overlay = OcrOverlay::new(&gfx);

            let hk_errors = register_all(
                hwnd,
                &settings.hk_ask,
                &settings.hk_sel,
                &settings.hk_ocr,
                &settings.hk_note,
            );

            let active_page = *settings.visible_pages().first().unwrap_or(&PageId::Player);
            let wm_taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));

            let mut app = Box::new(Self {
                hwnd,
                gfx,
                surface,
                settings,
                monitors,
                tray,
                settings_win,
                tour_win,
                lyric_card,
                note_editor,
                ocr_overlay,
                media,
                lyrics,
                notifs,
                bt_events,
                prayer,
                weather,
                fx,
                gcal,
                ask,
                sel_ask: Arc::new(Mutex::new(SelAskState::default())),
                ocr_res: Arc::new(Mutex::new(OcrResultState::default())),
                drop_queue,
                drop_hovering,
                _drop_target: drop_target,
                todo,
                notes,
                pomo,
                water,
                shelf,
                clip,
                hud,
                art_bmp: None,
                art_hash: 0,
                expanded: false,
                pinned_open: false,
                active_page,
                shelf_tab: 0,
                ask_input: String::new(),
                ask_translate_mode: false,
                ask_typing: false,
                todo_input_mode: false,
                todo_input_buf: String::new(),
                hidden_fullscreen: false,
                spring_w: SpringVal::new(200.0),
                spring_h: SpringVal::new(34.0),
                spring_r: SpringVal::new(17.0),
                last_frame: Instant::now(),
                tick_count: 0,
                hover_open_since: None,
                hover_leave_since: None,
                last_rgn: (0, 0, 0, 0, 0),
                hits: Vec::new(),
                wm_taskbar_created,
            });

            if let Some(sw) = app.settings_win.as_mut() {
                sw.hk_errors = hk_errors;
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *app as *mut Self) as isize);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            app.apply_region_and_draw(true);

            if open_settings_arg {
                app.open_settings();
            } else if open_tour_arg || app.settings.tour_seen < 140 {
                app.open_tour();
                app.settings.tour_seen = 140;
                app.settings.save();
            }

            let _ = SetTimer(hwnd, TIMER_FRAME, 16, None);
            let _ = SetTimer(hwnd, TIMER_SLOW, 1000, None);

            // Standard Win32 message loop
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
                windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
                app.drain_child_events();
            }

            unregister_all(hwnd);
            ClipboardHistory::detach(hwnd);
            let _ = DestroyWindow(hwnd);
            Ok(())
        }
    }

    fn scale(&self) -> f32 {
        self.settings.size as f32 / 100.0
    }

    fn target_pill_size(&self) -> (f32, f32, f32) {
        let sc = self.scale();
        if self.expanded {
            return ((540.0 * sc).min(CANVAS_MAX_W as f32 - 16.0), (196.0 * sc).min(CANVAS_MAX_H as f32 - 16.0), 24.0 * sc);
        }
        // Check active HUD / alert / notification pill
        if self.hud.current().is_some() {
            return (310.0 * sc, 42.0 * sc, 21.0 * sc);
        }
        if self.settings.notifications {
            if let Ok(n) = self.notifs.lock() {
                if n.active_pill().is_some() {
                    return (320.0 * sc, 40.0 * sc, 20.0 * sc);
                }
            }
        }
        if self.todo.active_alert.is_some() || self.water.alert_msg.is_some() || self.pomo.alert_msg.is_some() {
            return (330.0 * sc, 42.0 * sc, 21.0 * sc);
        }
        let media_active = self.media.lock().map(|m| m.active).unwrap_or(false);
        if media_active {
            return (270.0 * sc, 34.0 * sc, 17.0 * sc);
        }
        if self.settings.minimal {
            (136.0 * sc, 30.0 * sc, 15.0 * sc)
        } else {
            (210.0 * sc, 34.0 * sc, 17.0 * sc)
        }
    }

    fn reposition_to_monitor(&self) {
        let mon = self.monitors.get(self.settings.display).unwrap_or(&self.monitors[0]);
        let cw = CANVAS_MAX_W as i32;
        let ch = CANVAS_MAX_H as i32;
        let wx = mon.rect.left + (mon.rect.right - mon.rect.left - cw) / 2;
        let wy = mon.rect.top;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                wx,
                wy,
                cw,
                ch,
                SWP_NOACTIVATE,
            );
        }
    }

    fn on_frame_tick(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.004, 0.05);
        self.last_frame = now;
        self.tick_count += 1;

        // Check OCR overlay completion
        if let Some(ov) = self.ocr_overlay.as_mut() {
            if ov.active {
                ov.draw(&self.gfx);
            }
            if let Some(rect) = ov.completed_rect.take() {
                run_ocr_rect_async(self.ocr_res.clone(), rect);
                self.expanded = true;
                self.pinned_open = true;
            }
        }

        // Handle dropped files / text
        let dropped: Vec<DropPayload> = self
            .drop_queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default();
        for payload in dropped {
            match payload {
                DropPayload::Files(files) => {
                    for f in files {
                        self.shelf.push_path(&f, true);
                    }
                    self.active_page = PageId::Shelf;
                    self.shelf_tab = 0;
                    self.expanded = true;
                    self.pinned_open = true;
                }
                DropPayload::Text(txt) => {
                    if self.settings.notes_drop && self.active_page == PageId::Notes {
                        let first_line = txt.lines().next().unwrap_or("Dropped note").chars().take(40).collect();
                        self.notes.add_note(first_line, txt, self.settings.notes_color);
                    } else {
                        self.shelf.add_text_snippet(&txt);
                        self.active_page = PageId::Shelf;
                        self.shelf_tab = 0;
                    }
                    self.expanded = true;
                    self.pinned_open = true;
                }
            }
        }

        // Check hover open / close
        self.update_hover_state();

        // Check click outside to close
        if self.expanded && !self.ask_typing && !self.todo_input_mode {
            let fg = unsafe { GetForegroundWindow() };
            if fg != self.hwnd && self.pinned_open {
                // Keep open if cursor is inside notch; otherwise allow click-outside detection via mouse button or focus loss
            }
        }

        // Step animations
        let (tw, th, tr) = self.target_pill_size();
        self.spring_w.target = tw;
        self.spring_h.target = th;
        self.spring_r.target = tr;

        let fast = self.settings.fast_animations;
        let m1 = self.spring_w.step(dt, fast);
        let m2 = self.spring_h.step(dt, fast);
        let m3 = self.spring_r.step(dt, fast);

        // Update lyrics when track changes & update floating lyric card
        if self.settings.lyrics {
            let (title, artist, pos, active) = self
                .media
                .lock()
                .map(|m| (m.title.clone(), m.artist.clone(), m.estimated_pos_ms(), m.active))
                .unwrap_or_default();
            if active && !title.is_empty() {
                request_lyrics(self.lyrics.clone(), title.clone(), artist.clone());
                if let Some(lc) = self.lyric_card.as_mut() {
                    if lc.visible {
                        if let Ok(lyr) = self.lyrics.lock() {
                            if let Some((idx, curr)) = lyr.current_line(pos, self.settings.lyrics_earlier) {
                                let prev = if idx > 0 { lyr.lines[idx - 1].text.as_str() } else { "" };
                                let next = lyr.lines.get(idx + 1).map(|l| l.text.as_str()).unwrap_or("");
                                lc.update_and_draw(&self.gfx, &format!("{} — {}", title, artist), prev, curr, next);
                            } else {
                                lc.update_and_draw(&self.gfx, &format!("{} — {}", title, artist), "", "♪", "");
                            }
                        }
                    }
                }
            }
        }

        // Refresh artwork bitmap if needed
        if let Ok(m) = self.media.lock() {
            if m.art_hash != self.art_hash {
                self.art_hash = m.art_hash;
                self.art_bmp = if !m.art_bytes.is_empty() {
                    self.surface.bitmap_from_bytes(&self.gfx, &m.art_bytes)
                } else {
                    None
                };
            }
        }

        let slow_poll = self.tick_count % 30 == 0;
        self.hud.poll(&self.settings, slow_poll);

        let needs_anim = m1 || m2 || m3 || self.expanded || self.tick_count % 15 == 0;
        if needs_anim && !self.hidden_fullscreen {
            self.apply_region_and_draw(false);
        }
    }

    fn on_slow_tick(&mut self) {
        // Fullscreen hide check
        if self.settings.hide_fullscreen {
            let mon = self.monitors.get(self.settings.display).unwrap_or(&self.monitors[0]);
            let fs = is_fullscreen_on_monitor(mon, self.hwnd);
            if fs != self.hidden_fullscreen {
                self.hidden_fullscreen = fs;
                unsafe {
                    let _ = ShowWindow(self.hwnd, if fs { SW_HIDE } else { SW_SHOWNOACTIVATE });
                }
            }
        } else if self.hidden_fullscreen {
            self.hidden_fullscreen = false;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }

        // Pomodoro tick
        if let Some(msg) = self.pomo.tick(
            self.settings.focus_min,
            self.settings.short_break_min,
            self.settings.long_break_min,
        ) {
            play_chime(self.settings.sound);
            self.hud.push_alert("Pomodoro".into(), msg, 6);
        }

        // Water tick
        if let Some(msg) = self.water.tick() {
            play_chime(self.settings.sound);
            self.hud.push_alert("Water Reminder".into(), msg, 8);
        }

        // Todo reminder tick
        if let Some(msg) = self.todo.tick_reminders(self.settings.todo_start) {
            play_chime(self.settings.sound);
            self.hud.push_alert("Task Time!".into(), msg, 8);
        }

        // Prayer reminder tick
        if self.settings.prayer && self.settings.prayer_reminder {
            if let Ok(p) = self.prayer.lock() {
                let st = unsafe { GetLocalTime() };
                let now_m = st.wHour as i32 * 60 + st.wMinute as i32;
                let check = [0usize, 2, 3, 4, 5];
                for &idx in &check {
                    if st.wSecond == 0 && p.times_min[idx] == now_m {
                        let name = PrayerSchedule::names()[idx];
                        play_chime(self.settings.prayer_sound);
                        self.hud.push_alert("Prayer Time".into(), format!("It's time for {}", name), 8);
                        if self.settings.prayer_pause_media {
                            MediaService::send_command(MediaCommand::Pause);
                        }
                    } else if self.settings.prayer_early && st.wSecond == 0 && p.times_min[idx] - 10 == now_m {
                        let name = PrayerSchedule::names()[idx];
                        self.hud.push_alert("Prayer Soon".into(), format!("{} in 10 minutes", name), 6);
                    }
                }
            }
        }

        // Bluetooth events
        if self.settings.popup_bluetooth {
            if let Ok(mut q) = self.bt_events.lock() {
                for ev in q.drain(..) {
                    if ev.connected {
                        self.hud.push_bluetooth(ev.name, "Bluetooth connected".into());
                    }
                }
            }
        }

        // Redraw settings or tour if open
        if let Some(sw) = self.settings_win.as_mut() {
            if sw.visible {
                let has_key = self.ask.lock().map(|a| a.has_key).unwrap_or(false);
                let cal_ok = self.gcal.lock().map(|g| g.connected).unwrap_or(false);
                sw.draw(&self.gfx, &self.settings, &self.monitors, has_key, cal_ok);
            }
        }
        if let Some(tw) = self.tour_win.as_mut() {
            if tw.visible {
                tw.draw(&self.gfx, &self.settings);
                if tw.finished {
                    tw.finished = false;
                }
            }
        }
    }

    fn update_hover_state(&mut self) {
        let mut pt = POINT::default();
        unsafe {
            if GetCursorPos(&mut pt).is_err() {
                return;
            }
        }
        let mut wrc = RECT::default();
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut wrc);
        }
        let lx = (pt.x - wrc.left) as f32;
        let ly = (pt.y - wrc.top) as f32;

        let pw = self.spring_w.val;
        let ph = self.spring_h.val;
        let px = (CANVAS_MAX_W as f32 - pw) / 2.0;
        let py = if self.settings.notch_style == NotchStyle::Floating { 8.0 } else { 0.0 };
        let inside = rect_contains(px - 6.0, py, pw + 12.0, ph + 8.0, lx, ly)
            || self.drop_hovering.load(Ordering::Relaxed);

        if inside {
            self.hover_leave_since = None;
            if !self.expanded && !self.settings.open_click {
                let since = self.hover_open_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(90) {
                    self.expanded = true;
                }
            }
        } else {
            self.hover_open_since = None;
            if self.expanded && !self.pinned_open && !self.ask_typing && !self.todo_input_mode {
                let leave = self.hover_leave_since.get_or_insert_with(Instant::now);
                if leave.elapsed() >= Duration::from_millis(260) {
                    self.expanded = false;
                }
            }
        }
    }

    fn apply_region_and_draw(&mut self, force: bool) {
        let pw = self.spring_w.val.round() as i32;
        let ph = self.spring_h.val.round() as i32;
        let pr = self.spring_r.val.round() as i32;
        let px = ((CANVAS_MAX_W as i32) - pw) / 2;
        let py = if self.settings.notch_style == NotchStyle::Floating { 8 } else { 0 };

        let rgn_key = (px, py, pw, ph, pr);
        if force || rgn_key != self.last_rgn {
            self.last_rgn = rgn_key;
            unsafe {
                let hrgn = CreateRoundRectRgn(px, py, px + pw + 1, py + ph + 1, pr * 2, pr * 2);
                let _ = SetWindowRgn(self.hwnd, hrgn, true);
            }
        }

        let glass_ok = self.settings.glass && windows_transparency_enabled();
        let opacity = if self.expanded && glass_ok {
            (self.settings.glass_tint as f32 / 100.0).clamp(0.25, 0.92)
        } else {
            0.0
        };
        self.surface.update_glass_clip(
            &self.gfx,
            px as f32,
            py as f32,
            pw as f32,
            ph as f32,
            pr as f32,
            opacity,
        );

        self.surface.begin_draw();
        let bg = if self.expanded && glass_ok {
            Color::rgba(10, 13, 19, 0.78)
        } else {
            Color::rgba(8, 10, 14, 0.96)
        };
        self.surface
            .fill_round_rect(px as f32, py as f32, pw as f32, ph as f32, pr as f32, bg);
        self.surface.stroke_round_rect(
            px as f32 + 0.5,
            py as f32 + 0.5,
            pw as f32 - 1.0,
            ph as f32 - 1.0,
            pr as f32,
            1.0,
            Color::rgba(255, 255, 255, if self.expanded { 0.14 } else { 0.08 }),
        );

        self.hits.clear();
        if !self.expanded || self.spring_h.val < 95.0 {
            self.draw_closed_pill(px as f32, py as f32, pw as f32, ph as f32);
        } else {
            self.draw_open_notch(px as f32, py as f32, pw as f32, ph as f32);
        }

        let _ = self.surface.end_draw();
    }

    fn draw_closed_pill(&mut self, px: f32, py: f32, pw: f32, ph: f32) {
        // Priority 1: HUD / Alerts
        if let Some(hud) = self.hud.current() {
            let (badge, text, col) = match hud {
                HudKind::Volume { level, muted } => (
                    if *muted { "🔇" } else { "🔊" },
                    if *muted { "Muted".into() } else { format!("Volume {}%", level) },
                    Color::rgb(46, 216, 198),
                ),
                HudKind::CapsLock { on } => (
                    "⇪",
                    if *on { "Caps Lock ON".into() } else { "Caps Lock OFF".into() },
                    if *on { Color::rgb(250, 204, 21) } else { Color::rgba(255, 255, 255, 0.7) },
                ),
                HudKind::InputLang { label } => ("⌨", format!("Input: {}", label), Color::rgb(56, 189, 248)),
                HudKind::Battery { title, subtitle, .. } => ("🔋", format!("{} • {}", title, subtitle), Color::rgb(74, 222, 128)),
                HudKind::Wifi { title, subtitle } => ("📶", format!("{} • {}", title, subtitle), Color::rgb(56, 189, 248)),
                HudKind::Bluetooth { name, subtitle } => ("🎧", format!("{} • {}", name, subtitle), Color::rgb(192, 132, 252)),
                HudKind::Alert { title, subtitle } => ("🔔", format!("{} — {}", title, subtitle), Color::rgb(250, 204, 21)),
            };
            self.surface.draw_text(&self.gfx, badge, px + 12.0, py, 24.0, ph, 13.0, FontWeight::Bold, TextAlign::Center, col, false);
            self.surface.draw_text(&self.gfx, &text, px + 38.0, py, pw - 50.0, ph, 12.0, FontWeight::SemiBold, TextAlign::Left, Color::rgb(244, 248, 255), false);
            return;
        }

        // Priority 2: Notification pill
        if self.settings.notifications {
            if let Ok(n) = self.notifs.lock() {
                if let Some(item) = n.active_pill() {
                    let msg = if self.settings.notification_preview && !item.body.is_empty() {
                        format!("{}: {}", item.app, item.body)
                    } else {
                        format!("{}: {}", item.app, item.title)
                    };
                    self.surface.fill_circle(px + 18.0, py + ph / 2.0, 4.0, Color::rgb(46, 216, 198));
                    self.surface.draw_text(&self.gfx, &msg, px + 28.0, py, pw - 40.0, ph, 11.5, FontWeight::Medium, TextAlign::Left, Color::rgb(242, 246, 252), false);
                    return;
                }
            }
        }

        // Priority 3: Music mini-pill or clock + mascot + status ring
        let media = self.media.lock().ok().map(|m| m.clone()).unwrap_or_default();
        if media.active {
            let art_s = ph - 10.0;
            if let Some(bmp) = &self.art_bmp {
                if self.surface.push_round_clip(&self.gfx, px + 8.0, py + 5.0, art_s, art_s, 6.0) {
                    self.surface.draw_bitmap(bmp, px + 8.0, py + 5.0, art_s, art_s, 1.0);
                    self.surface.pop_clip();
                }
            } else {
                self.surface.fill_circle(px + 18.0, py + ph / 2.0, 6.0, Color::rgb(46, 216, 198));
            }
            self.surface.draw_text(
                &self.gfx,
                &media.title,
                px + 14.0 + art_s,
                py,
                pw - art_s - 54.0,
                ph,
                11.5,
                FontWeight::SemiBold,
                TextAlign::Left,
                Color::rgb(242, 246, 252),
                false,
            );
            // Animated 3-bar equalizer
            let phase = self.tick_count as f32 * 0.22;
            for i in 0..3 {
                let amp = if media.playing {
                    0.35 + 0.55 * ((phase + i as f32 * 1.4).sin().abs())
                } else {
                    0.25
                };
                let bh = (ph * 0.48 * amp).max(4.0);
                let bx = px + pw - 30.0 + i as f32 * 6.0;
                let by = py + (ph - bh) / 2.0;
                self.surface.fill_round_rect(bx, by, 3.2, bh, 1.6, Color::rgb(46, 216, 198));
            }
        } else {
            // Left: DexNotch mascot or dot
            if self.settings.pet {
                let bob = (self.tick_count as f32 * 0.08).sin() * 1.3;
                let blink = (self.tick_count % 140) > 135;
                let mx = px + 18.0;
                let my = py + ph / 2.0 + bob;
                self.surface.fill_round_rect(mx - 8.0, my - 6.0, 16.0, 12.0, 5.0, Color::rgb(46, 216, 198));
                let eye_h = if blink { 1.0 } else { 3.0 };
                self.surface.fill_round_rect(mx - 4.0, my - 1.5, 2.2, eye_h, 1.0, Color::rgb(10, 14, 20));
                self.surface.fill_round_rect(mx + 2.0, my - 1.5, 2.2, eye_h, 1.0, Color::rgb(10, 14, 20));
            } else {
                self.surface.fill_circle(px + 18.0, py + ph / 2.0, 4.0, Color::rgb(46, 216, 198));
            }

            if self.settings.show_clock {
                let st = unsafe { GetLocalTime() };
                let clk = format!("{:02}:{:02}", st.wHour, st.wMinute);
                self.surface.draw_text(
                    &self.gfx,
                    &clk,
                    px + 32.0,
                    py,
                    pw - 64.0,
                    ph,
                    12.5,
                    FontWeight::SemiBold,
                    TextAlign::Center,
                    Color::rgb(240, 245, 252),
                    false,
                );
            }

            if self.settings.status_ring {
                let rx = px + pw - 18.0;
                let ry = py + ph / 2.0;
                let ring_col = if self.pomo.running {
                    Color::rgb(251, 146, 60)
                } else if self.todo.pending_today_count() > 0 {
                    Color::rgb(46, 216, 198)
                } else {
                    Color::rgba(255, 255, 255, 0.30)
                };
                self.surface.stroke_round_rect(rx - 5.5, ry - 5.5, 11.0, 11.0, 5.5, 2.0, ring_col);
            }
        }
    }

    fn draw_open_notch(&mut self, px: f32, py: f32, pw: f32, ph: f32) {
        let pages = self.settings.visible_pages();
        if !pages.contains(&self.active_page) {
            self.active_page = pages[0];
        }

        // Top bar inside notch: page tabs + Settings gear
        let top_h = 26.0;
        let pad = 14.0;
        let mut tx = px + pad;
        for &p in &pages {
            let lbl = p.label();
            let bw = (lbl.len() as f32 * 6.8 + 14.0).max(40.0);
            if tx + bw > px + pw - 42.0 {
                break;
            }
            let active = p == self.active_page;
            if active {
                self.surface.fill_round_rect(tx, py + 8.0, bw, 22.0, 11.0, Color::rgba(46, 216, 198, 0.22));
            }
            self.surface.draw_text(
                &self.gfx,
                lbl,
                tx,
                py + 8.0,
                bw,
                22.0,
                10.5,
                if active { FontWeight::Bold } else { FontWeight::Medium },
                TextAlign::Center,
                if active { Color::rgb(110, 235, 220) } else { Color::rgba(255, 255, 255, 0.58) },
                false,
            );
            self.hits.push(HitZone {
                x: tx,
                y: py + 6.0,
                w: bw,
                h: 26.0,
                action: PageAction::SwitchPage(p),
            });
            tx += bw + 4.0;
        }

        // Collapse & Settings gear icons top-right
        self.surface.fill_circle(px + pw - 50.0, py + 19.0, 11.0, Color::rgba(255, 255, 255, 0.08));
        self.surface.draw_text(
            &self.gfx,
            "⌃",
            px + pw - 61.0,
            py + 9.0,
            22.0,
            22.0,
            12.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.78),
            false,
        );
        self.hits.push(HitZone {
            x: px + pw - 62.0,
            y: py + 6.0,
            w: 24.0,
            h: 26.0,
            action: PageAction::CollapseNotch,
        });

        self.surface.fill_circle(px + pw - 22.0, py + 19.0, 11.0, Color::rgba(255, 255, 255, 0.08));
        self.surface.draw_text(
            &self.gfx,
            "⚙",
            px + pw - 33.0,
            py + 8.0,
            22.0,
            22.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.78),
            false,
        );
        self.hits.push(HitZone {
            x: px + pw - 36.0,
            y: py + 6.0,
            w: 28.0,
            h: 26.0,
            action: PageAction::OpenSettings,
        });

        let media = self.media.lock().map(|m| m.clone()).unwrap_or_default();
        let lyrics = self.lyrics.lock().map(|l| l.clone()).unwrap_or_default();
        let notifs = self.notifs.lock().map(|n| NotifState {
            items: n.items.clone(),
            latest_pill: n.latest_pill.clone(),
            pill_until: n.pill_until,
            listener_ok: n.listener_ok,
            status_msg: n.status_msg.clone(),
        }).unwrap_or_default();
        let gcal = self.gcal.lock().map(|g| GcalState {
            connected: g.connected,
            loading: g.loading,
            error: g.error.clone(),
            events: g.events.clone(),
        }).unwrap_or_default();
        let prayer = self.prayer.lock().map(|p| p.clone()).unwrap_or_default();
        let weather = self.weather.lock().map(|w| w.clone()).unwrap_or_default();
        let ask = self.ask.lock().map(|a| a.clone()).unwrap_or_default();
        let sel_ask = self.sel_ask.lock().map(|s| s.clone()).unwrap_or_default();
        let ocr_res = self.ocr_res.lock().map(|o| o.clone()).unwrap_or_default();
        let lyric_open = self.lyric_card.as_ref().map(|l| l.visible).unwrap_or(false);

        let rctx = PageRenderCtx {
            gfx: &self.gfx,
            surf: &self.surface,
            settings: &self.settings,
            media: &media,
            art_bmp: self.art_bmp.as_ref(),
            lyrics: &lyrics,
            notifs: &notifs,
            todo: &self.todo,
            gcal: &gcal,
            notes: &self.notes,
            pomo: &self.pomo,
            water: &self.water,
            shelf: &self.shelf,
            clip: &self.clip,
            shelf_tab: self.shelf_tab,
            prayer: &prayer,
            weather: &weather,
            ask: &ask,
            ask_input: &self.ask_input,
            ask_translate_mode: self.ask_translate_mode,
            ask_caret_on: self.ask_typing && (self.tick_count / 30) % 2 == 0,
            todo_input_mode: self.todo_input_mode,
            todo_input_buf: &self.todo_input_buf,
            sel_ask: &sel_ask,
            ocr_res: &ocr_res,
            lyric_card_open: lyric_open,
            scroll_offset: 0.0,
        };

        let mut page_hits = Vec::new();
        draw_expanded_page(
            &rctx,
            self.active_page,
            px + pad,
            py + top_h + 10.0,
            pw - pad * 2.0,
            ph - top_h - 20.0,
            &mut page_hits,
        );
        self.hits.extend(page_hits);
    }

    fn handle_click(&mut self, x: f32, y: f32) {
        if !self.expanded {
            self.expanded = true;
            self.pinned_open = true;
            self.apply_region_and_draw(false);
            return;
        }
        let found = self
            .hits
            .iter()
            .rev()
            .find(|h| rect_contains(h.x, h.y, h.w, h.h, x, y))
            .cloned();

        let Some(hit) = found else { return };
        match hit.action {
            PageAction::SwitchPage(p) => {
                self.active_page = p;
                self.pinned_open = true;
                self.ask_typing = p == PageId::Ask;
                if self.ask_typing {
                    unsafe {
                        let _ = SetForegroundWindow(self.hwnd);
                    }
                }
            }
            PageAction::OpenSettings => self.open_settings(),
            PageAction::CollapseNotch => {
                self.expanded = false;
                self.pinned_open = false;
                self.ask_typing = false;
                self.todo_input_mode = false;
            }
            PageAction::MediaPrev => MediaService::send_command(MediaCommand::Previous),
            PageAction::MediaToggle => MediaService::send_command(MediaCommand::TogglePlayPause),
            PageAction::MediaNext => MediaService::send_command(MediaCommand::Next),
            PageAction::MediaSeek(_) => {
                if let Ok(m) = self.media.lock() {
                    if m.dur_ms > 0 {
                        let rel = ((x - hit.x) / hit.w.max(1.0)).clamp(0.0, 1.0);
                        MediaService::send_command(MediaCommand::SeekMs((m.dur_ms as f32 * rel) as i64));
                    }
                }
            }
            PageAction::ToggleLyricCard => {
                if let Some(lc) = self.lyric_card.as_mut() {
                    let next = !lc.visible;
                    lc.toggle(next);
                }
            }
            PageAction::ClearNotifs => {
                if let Ok(mut n) = self.notifs.lock() {
                    n.clear();
                }
            }
            PageAction::TodoToggle(id) => self.todo.toggle_done(id),
            PageAction::TodoDelete(id) => self.todo.remove_task(id),
            PageAction::TodoAddPrompt => {
                self.todo_input_mode = !self.todo_input_mode;
                if self.todo_input_mode {
                    unsafe {
                        let _ = SetForegroundWindow(self.hwnd);
                    }
                }
            }
            PageAction::TodoToggleCalView => {
                self.settings.calendar_week = !self.settings.calendar_week;
                self.settings.save();
            }
            PageAction::NoteOpen(id) => {
                if let Some(n) = self.notes.notes.iter().find(|x| x.id == id) {
                    if let Some(ed) = self.note_editor.as_mut() {
                        ed.open_note(n.id, &n.title, &n.body, n.color);
                    }
                }
            }
            PageAction::NoteNew => {
                let body = if self.settings.notes_checklist { "[ ] ".to_string() } else { String::new() };
                let id = self.notes.add_note("New note".into(), body.clone(), self.settings.notes_color);
                if let Some(ed) = self.note_editor.as_mut() {
                    ed.open_note(id, "New note", &body, self.settings.notes_color);
                }
            }
            PageAction::NotePin(id) => self.notes.toggle_pin(id),
            PageAction::NoteDelete(id) => self.notes.delete_note(id),
            PageAction::PomoToggle => {
                if self.pomo.running {
                    self.pomo.pause();
                } else {
                    self.pomo.start_or_resume();
                }
            }
            PageAction::PomoReset => self.pomo.reset(
                self.settings.focus_min,
                self.settings.short_break_min,
                self.settings.long_break_min,
            ),
            PageAction::PomoSkip => self.pomo.skip_phase(
                self.settings.focus_min,
                self.settings.short_break_min,
                self.settings.long_break_min,
            ),
            PageAction::WaterDrink(ml) => self.water.drink(ml),
            PageAction::WaterRefill => self.water.refill(),
            PageAction::ShelfOpen(idx) => self.shelf.open_item(idx),
            PageAction::ShelfRemove(idx) => self.shelf.remove(idx),
            PageAction::ShelfClear => self.shelf.clear_all(),
            PageAction::ClipCopy(idx) => self.clip.copy_item(idx),
            PageAction::ClipPin(idx) => self.clip.toggle_pin(idx, self.settings.clipboard_keep),
            PageAction::ClipClear => self.clip.clear_unpinned(self.settings.clipboard_keep),
            PageAction::ShelfTab(t) => self.shelf_tab = t,
            PageAction::WidgetCycleLeft => {
                let idx = WIDGET_CATALOG.iter().position(|(id, _)| *id == self.settings.widget_left).unwrap_or(0);
                self.settings.widget_left = WIDGET_CATALOG[(idx + 1) % WIDGET_CATALOG.len()].0.to_string();
                self.settings.save();
            }
            PageAction::WidgetCycleRight => {
                let idx = WIDGET_CATALOG.iter().position(|(id, _)| *id == self.settings.widget_right).unwrap_or(1);
                self.settings.widget_right = WIDGET_CATALOG[(idx + 1) % WIDGET_CATALOG.len()].0.to_string();
                self.settings.save();
            }
            PageAction::AskFocusInput => {
                self.ask_typing = true;
                unsafe {
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
            PageAction::AskSubmit => self.submit_ask(),
            PageAction::AskToggleTranslate => self.ask_translate_mode = !self.ask_translate_mode,
            PageAction::AskCycleTargetLang => {
                let idx = LANGUAGES.iter().position(|(c, _)| *c == self.settings.translate_to).unwrap_or(0);
                self.settings.translate_to = LANGUAGES[(idx + 1) % LANGUAGES.len()].0.to_string();
                self.settings.save();
            }
            PageAction::AskCopyAnswer => {
                if let Ok(a) = self.ask.lock() {
                    let txt = if self.ask_translate_mode && !a.translated.is_empty() {
                        &a.translated
                    } else {
                        &a.answer
                    };
                    if !txt.is_empty() {
                        set_clipboard_text(txt);
                    }
                }
            }
            PageAction::AskSaveAsNote => {
                if let Ok(a) = self.ask.lock() {
                    let txt = if self.ask_translate_mode && !a.translated.is_empty() {
                        a.translated.clone()
                    } else {
                        a.answer.clone()
                    };
                    if !txt.is_empty() {
                        let title = if a.prompt.is_empty() { "AI Note".into() } else { a.prompt.chars().take(36).collect() };
                        self.notes.add_note(title, txt, self.settings.notes_color);
                    }
                }
            }
            PageAction::AskAddTodos => {
                if let Ok(mut a) = self.ask.lock() {
                    for t in a.todos.drain(..) {
                        self.todo.add_task(t.title, t.date, t.time);
                    }
                    a.answer = "Added to To-do!".into();
                }
            }
            PageAction::SelRun(act) => {
                run_selected_action(
                    self.sel_ask.clone(),
                    self.settings.ai_provider,
                    self.settings.openai_base_url.clone(),
                    self.settings.openai_model.clone(),
                    act,
                    self.settings.translate_to.clone(),
                );
            }
            PageAction::SelReplace => {
                if let Ok(mut s) = self.sel_ask.lock() {
                    if !s.result_text.is_empty() {
                        set_clipboard_text(&s.result_text);
                        s.active = false;
                        self.expanded = false;
                        self.pinned_open = false;
                        std::thread::spawn(|| {
                            std::thread::sleep(Duration::from_millis(120));
                            send_ctrl_v();
                        });
                    }
                }
            }
            PageAction::SelCopy => {
                if let Ok(s) = self.sel_ask.lock() {
                    if !s.result_text.is_empty() {
                        set_clipboard_text(&s.result_text);
                    }
                }
            }
            PageAction::SelClose => {
                if let Ok(mut s) = self.sel_ask.lock() {
                    s.active = false;
                }
            }
            PageAction::OcrCopy => {
                if let Ok(o) = self.ocr_res.lock() {
                    if !o.text.is_empty() {
                        set_clipboard_text(&o.text);
                    }
                }
            }
            PageAction::OcrSaveNote => {
                if let Ok(o) = self.ocr_res.lock() {
                    if !o.text.is_empty() {
                        self.notes.add_note("Smart OCR".into(), o.text.clone(), self.settings.notes_color);
                    }
                }
            }
            PageAction::OcrAskAbout => {
                if let Ok(mut o) = self.ocr_res.lock() {
                    if !o.text.is_empty() {
                        self.ask_input = format!("Explain this text: {}", o.text.chars().take(300).collect::<String>());
                        o.active = false;
                        self.active_page = PageId::Ask;
                        self.ask_typing = true;
                    }
                }
            }
            PageAction::OcrClose => {
                if let Ok(mut o) = self.ocr_res.lock() {
                    o.active = false;
                }
            }
            PageAction::PrayerRefreshLoc => {
                self.settings.prayer_location = "auto".into();
                self.settings.save();
                refresh_location_async(self.prayer.clone(), self.settings.prayer_method, self.settings.prayer_adj);
            }
            PageAction::AlertSnooze => {
                self.todo.snooze_active(self.settings.snooze);
                self.water.snooze(self.settings.snooze);
            }
            PageAction::AlertDismiss => {
                self.todo.active_alert = None;
                self.water.alert_msg = None;
                self.pomo.alert_msg = None;
            }
        }
        self.apply_region_and_draw(false);
    }

    fn submit_ask(&mut self) {
        let q = self.ask_input.trim().to_string();
        if q.is_empty() {
            return;
        }
        if self.ask_translate_mode {
            translate_async(
                self.ask.clone(),
                self.settings.ai_provider,
                self.settings.openai_base_url.clone(),
                self.settings.openai_model.clone(),
                q,
                self.settings.translate_from.clone(),
                self.settings.translate_to.clone(),
            );
        } else {
            ask_submit(
                self.ask.clone(),
                self.fx.clone(),
                self.settings.ai_provider,
                self.settings.openai_base_url.clone(),
                self.settings.openai_model.clone(),
                q,
            );
        }
    }

    fn open_settings(&mut self) {
        let has_key = self.ask.lock().map(|a| a.has_key).unwrap_or(false);
        let cal_ok = self.gcal.lock().map(|g| g.connected).unwrap_or(false);
        if let Some(sw) = self.settings_win.as_mut() {
            sw.open(&self.gfx, &self.settings, &self.monitors, has_key, cal_ok);
        }
    }

    fn open_tour(&mut self) {
        if let Some(tw) = self.tour_win.as_mut() {
            tw.open(&self.gfx, &self.settings);
        }
    }

    fn drain_child_events(&mut self) {
        // Drain Note Editor actions
        if let Some(ed) = self.note_editor.as_mut() {
            let acts: Vec<NoteEditorAction> = ed.pending_actions.drain(..).collect();
            for act in acts {
                match act {
                    NoteEditorAction::Save { id, title, body, color } => {
                        self.notes.update_note(id, title, body, color, false);
                    }
                    NoteEditorAction::AiTool { id, tool, body } => {
                        let prompt = match tool {
                            "fix" => format!("Fix spelling & grammar, keep meaning & line breaks, reply with only fixed text:\n\n\"\"\"\n{}\n\"\"\"", body),
                            _ => format!("Summarize this note in a few clear '- ' bullet points:\n\n\"\"\"\n{}\n\"\"\"", body),
                        };
                        self.ask_input = prompt;
                        self.active_page = PageId::Ask;
                        self.expanded = true;
                        self.pinned_open = true;
                        self.submit_ask();
                        let _ = id;
                    }
                }
            }
        }
    }

    fn handle_settings_click(&mut self, x: f32, y: f32) {
        let act = if let Some(sw) = self.settings_win.as_mut() {
            sw.handle_click(x, y, &mut self.settings)
        } else {
            SettingsAction::None
        };
        match act {
            SettingsAction::Changed { re_register_hotkeys, resize_notch } => {
                if re_register_hotkeys {
                    let errs = register_all(
                        self.hwnd,
                        &self.settings.hk_ask,
                        &self.settings.hk_sel,
                        &self.settings.hk_ocr,
                        &self.settings.hk_note,
                    );
                    if let Some(sw) = self.settings_win.as_mut() {
                        sw.hk_errors = errs;
                    }
                }
                if resize_notch {
                    self.reposition_to_monitor();
                    self.apply_region_and_draw(true);
                }
                if self.settings.prayer_location == "city" {
                    let city = resolve_city(&self.settings.prayer_city);
                    let times = compute_prayer_times(city.lat, city.lon, city.tz, self.settings.prayer_method, self.settings.prayer_adj);
                    if let Ok(mut p) = self.prayer.lock() {
                        p.times_min = times;
                        p.location_label = city.name.into();
                    }
                }
            }
            SettingsAction::PasteAiKey => {
                if let Some(key) = get_clipboard_text() {
                    save_and_verify_key(
                        self.ask.clone(),
                        self.settings.ai_provider,
                        key,
                        self.settings.openai_base_url.clone(),
                        self.settings.openai_model.clone(),
                    );
                    if let Some(sw) = self.settings_win.as_mut() {
                        sw.key_status = "Checking your key...".into();
                    }
                } else if let Some(sw) = self.settings_win.as_mut() {
                    sw.key_status = "The clipboard is empty. Copy your API key, then paste.".into();
                }
            }
            SettingsAction::PasteCalendarLink => {
                if let Some(url) = get_clipboard_text() {
                    connect_and_sync(self.gcal.clone(), url);
                    if let Some(sw) = self.settings_win.as_mut() {
                        sw.cal_status = "Checking your calendar...".into();
                    }
                }
            }
            SettingsAction::OpenTour => self.open_tour(),
            SettingsAction::OpenDataFolder => {
                open_target(&data_dir().to_string_lossy());
            }
            SettingsAction::None => {}
        }
        if let Some(sw) = self.settings_win.as_mut() {
            let has_key = self.ask.lock().map(|a| a.has_key).unwrap_or(false);
            let cal_ok = self.gcal.lock().map(|g| g.connected).unwrap_or(false);
            sw.draw(&self.gfx, &self.settings, &self.monitors, has_key, cal_ok);
        }
    }

    fn handle_tray_cmd(&mut self, cmd: usize) {
        match cmd {
            CMD_OPEN_NOTCH => {
                self.expanded = !self.expanded;
                self.pinned_open = self.expanded;
            }
            CMD_SETTINGS => self.open_settings(),
            CMD_STARTUP => {
                self.settings.startup = !self.settings.startup;
                set_startup_enabled(self.settings.startup);
                self.settings.save();
            }
            CMD_MASCOT => {
                self.settings.pet = !self.settings.pet;
                self.settings.save();
            }
            CMD_MINIMAL => {
                self.settings.minimal = !self.settings.minimal;
                self.settings.save();
            }
            CMD_SIZE_100 => { self.settings.size = 100; self.settings.save(); }
            CMD_SIZE_115 => { self.settings.size = 115; self.settings.save(); }
            CMD_SIZE_130 => { self.settings.size = 130; self.settings.save(); }
            CMD_SIZE_150 => { self.settings.size = 150; self.settings.save(); }
            CMD_TOUR => self.open_tour(),
            CMD_ABOUT => {
                let msg = to_wide(&format!(
                    "DexNotch v{}\n\nOpen-source living notch for Windows.\nMusic, lyrics, Ask AI, OCR, notes, tasks, calendar, Pomodoro, water, prayer times, file shelf & clipboard.\n\nGitHub: https://github.com/dexlabdev/DexNotch",
                    APP_VERSION
                ));
                let cap = to_wide("About DexNotch");
                unsafe {
                    MessageBoxW(self.hwnd, PCWSTR(msg.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK | MB_ICONINFORMATION);
                }
            }
            CMD_EXIT => unsafe { PostQuitMessage(0) },
            c if c >= CMD_DISPLAY_BASE && c < CMD_DISPLAY_BASE + 16 => {
                let idx = c - CMD_DISPLAY_BASE;
                if idx < self.monitors.len() {
                    self.settings.display = idx;
                    self.settings.save();
                    self.reposition_to_monitor();
                }
            }
            _ => {}
        }
        self.apply_region_and_draw(true);
    }

    fn handle_hotkey(&mut self, id: i32) {
        match id {
            HK_ID_ASK => {
                self.active_page = PageId::Ask;
                self.expanded = true;
                self.pinned_open = true;
                self.ask_typing = true;
                unsafe {
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
            HK_ID_NOTE => {
                let body = if self.settings.notes_checklist { "[ ] ".to_string() } else { String::new() };
                let nid = self.notes.add_note("Quick Note".into(), body.clone(), self.settings.notes_color);
                if let Some(ed) = self.note_editor.as_mut() {
                    ed.open_note(nid, "Quick Note", &body, self.settings.notes_color);
                }
            }
            HK_ID_OCR => {
                if let Some(ov) = self.ocr_overlay.as_mut() {
                    ov.begin(&self.gfx);
                }
            }
            HK_ID_SEL => {
                let sel_state = self.sel_ask.clone();
                if let Some(txt) = capture_selection_text() {
                    if let Ok(mut st) = sel_state.lock() {
                        st.active = true;
                        st.selected_text = txt;
                        st.result_text.clear();
                        st.error = None;
                        st.action = None;
                    }
                    self.expanded = true;
                    self.pinned_open = true;
                } else {
                    self.hud.push_alert("Selected Text".into(), "No text selected".into(), 3);
                }
            }
            _ => {}
        }
        self.apply_region_and_draw(false);
    }
}

unsafe extern "system" fn notch_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DexNotchApp;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    if msg == app.wm_taskbar_created && app.wm_taskbar_created != 0 {
        app.tray.add();
        return LRESULT(0);
    }

    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_FRAME {
                app.on_frame_tick();
            } else if wparam.0 == TIMER_SLOW {
                app.on_slow_tick();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            app.handle_click(x, y);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            app.tray.show_menu(&app.settings, &app.monitors);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            let pages = app.settings.visible_pages();
            if let Some(pos) = pages.iter().position(|&p| p == app.active_page) {
                let next = if delta < 0 {
                    (pos + 1) % pages.len()
                } else {
                    (pos + pages.len() - 1) % pages.len()
                };
                app.active_page = pages[next];
                app.expanded = true;
                app.apply_region_and_draw(false);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
            if app.todo_input_mode {
                match ch {
                    '\r' => {
                        let txt = app.todo_input_buf.trim().to_string();
                        if !txt.is_empty() {
                            app.todo.add_task(txt, String::new(), String::new());
                        }
                        app.todo_input_buf.clear();
                        app.todo_input_mode = false;
                    }
                    '\x08' => {
                        app.todo_input_buf.pop();
                    }
                    '\x1b' => {
                        app.todo_input_buf.clear();
                        app.todo_input_mode = false;
                    }
                    c if !c.is_control() => app.todo_input_buf.push(c),
                    _ => {}
                }
                app.apply_region_and_draw(false);
            } else if app.ask_typing || app.active_page == PageId::Ask {
                match ch {
                    '\r' => app.submit_ask(),
                    '\t' => app.ask_translate_mode = !app.ask_translate_mode,
                    '\x08' => {
                        app.ask_input.pop();
                    }
                    '\x1b' => {
                        app.ask_typing = false;
                        app.expanded = false;
                        app.pinned_open = false;
                    }
                    c if !c.is_control() => app.ask_input.push(c),
                    _ => {}
                }
                app.apply_region_and_draw(false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                // Esc closes expanded notch
                app.expanded = false;
                app.pinned_open = false;
                app.ask_typing = false;
                app.todo_input_mode = false;
                app.apply_region_and_draw(false);
            }
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            app.clip.on_clipboard_update(
                app.settings.clipboard_max as usize,
                app.settings.clipboard_keep,
            );
            LRESULT(0)
        }
        WM_HOTKEY => {
            app.handle_hotkey(wparam.0 as i32);
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP {
                app.expanded = !app.expanded;
                app.pinned_open = app.expanded;
                app.apply_region_and_draw(false);
            } else if ev == WM_RBUTTONUP {
                app.tray.show_menu(&app.settings, &app.monitors);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            app.handle_tray_cmd(wparam.0 & 0xFFFF);
            LRESULT(0)
        }
        x if x == WM_APP + 51 => {
            let cx = (lparam.0 & 0xFFFF) as i16 as f32;
            let cy = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            app.handle_settings_click(cx, cy);
            LRESULT(0)
        }
        x if x == WM_APP + 52 => {
            let hk_idx = wparam.0;
            let boxed = Box::from_raw(lparam.0 as *mut String);
            match hk_idx {
                0 => app.settings.hk_ask = *boxed,
                1 => app.settings.hk_sel = *boxed,
                2 => app.settings.hk_ocr = *boxed,
                3 => app.settings.hk_note = *boxed,
                _ => {}
            }
            app.settings.save();
            let errs = register_all(
                app.hwnd,
                &app.settings.hk_ask,
                &app.settings.hk_sel,
                &app.settings.hk_ocr,
                &app.settings.hk_note,
            );
            if let Some(sw) = app.settings_win.as_mut() {
                sw.hk_errors = errs;
                let has_key = app.ask.lock().map(|a| a.has_key).unwrap_or(false);
                let cal_ok = app.gcal.lock().map(|g| g.connected).unwrap_or(false);
                sw.draw(&app.gfx, &app.settings, &app.monitors, has_key, cal_ok);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let _ = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
