use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::ask::AskState;
use crate::clipboard::ClipboardHistory;
use crate::config::{AiProvider, PageId, Settings, StatusRingMode};
use crate::gcal::{local_today_ymd, weekday_of, GcalState};
use crate::gfx::{
    Color, FontWeight, GfxContext, GradStop, NotchMetrics, TextAlign, WindowSurface,
};
use crate::lyrics::LyricsState;
use crate::media::MediaSnapshot;
use crate::notes::{NotesStore, NOTE_COLORS};
use crate::notif::NotifState;
use crate::ocr::OcrResultState;
use crate::pomo::{PomoPhase, Pomodoro};
use crate::prayer::{PrayerSchedule, PRAYER_METHODS};
use crate::selask::{SelAction, SelAskState};
use crate::shelf::ShelfStore;
use crate::system::get_power_status;
use crate::todo::{today_yyyy_mm_dd, TodoStore};
use crate::translate::lang_name;
use crate::water::WaterTracker;
use crate::widgets::{countdown_days, moon_phase_info, world_clock_time, WeatherState};

#[derive(Debug, Clone)]
pub struct HitZone {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: PageAction,
}

#[derive(Debug, Clone)]
pub enum PageAction {
    SwitchPage(PageId),
    PrevPage,
    NextPage,
    OpenSettings,
    CollapseNotch,
    MediaPrev,
    MediaToggle,
    MediaNext,
    MediaSeek(f32),
    MediaToggleMute,
    MediaVolumeToggle,
    MediaSetVolume(f32),
    ToggleLyricsSplit,
    ToggleLyricCard,
    OpenPlaylist,
    CycleStatusRing,
    PomoSelectPhase(usize),
    ClearNotifs,
    TodoToggle(u64),
    TodoDelete(u64),
    TodoAddPrompt,
    TodoToggleEdit,
    TodoToggleCalOpen,
    TodoToggleCalView,
    TodoCalPrevMonth,
    TodoCalNextMonth,
    TodoSaveNew,
    TodoCancelNew,
    TodoToggleDaily,
    NoteOpen(u64),
    NoteNew,
    NotePin(u64),
    NoteDelete(u64),
    NoteToggleSelect,
    PomoToggle,
    PomoReset,
    PomoSkip,
    WaterDrink(i32),
    WaterRefill,
    WaterToggleEnabled,
    WaterToggleChart,
    WaterToggleSettings,
    WaterStepBottle(i32),
    WaterSetGoal(i32),
    WaterStepHours(i32, i32),
    WaterResetToday,
    ShelfOpen(usize),
    ShelfRemove(usize),
    ShelfClear,
    ClipCopy(usize),
    ClipPin(usize),
    ClipClear,
    ShelfTab(usize),
    WidgetCycleLeft,
    WidgetCycleRight,
    AskFocusInput,
    AskSubmit,
    AskPasteKey,
    AskNewChat,
    AskToggleTranslate,
    AskSwapTranslateLangs,
    AskCycleTargetLang,
    AskCopyAnswer,
    AskBack,
    AskSaveAsNote,
    AskAddTodos,
    SelRun(SelAction),
    SelReplace,
    SelCopy,
    SelClose,
    OcrCopy,
    OcrSaveNote,
    OcrAskAbout,
    OcrClose,
    PrayerRefreshLoc,
    AlertSnooze,
    AlertDismiss,
    NoteEdFocusTitle(bool),
    NoteEdCycleColor,
    NoteEdTogglePin,
    NoteEdDelete,
    NoteEdToggleFormat,
    NoteEdToggleAiBar,
    NoteEdRunAi(&'static str),
    NoteEdAiApply,
    NoteEdAiCopy,
    NoteEdAiClose,
    NoteEdToggleChecklist(usize),
    NoteEdDone,
}

pub struct NoteEditorView<'a> {
    pub id: u64,
    pub title: &'a str,
    pub body: &'a str,
    pub color: usize,
    pub pin: bool,
    pub focus_title: bool,
    pub cursor_char: usize,
    pub caret_on: bool,
    pub ai_bar_open: bool,
    pub ai_loading: bool,
    pub ai_label: &'a str,
    pub ai_result: &'a str,
    pub ai_err: Option<&'a str>,
    pub edited_label: &'a str,
    pub saved_flash: bool,
}

pub struct PageRenderCtx<'a> {
    pub gfx: &'a GfxContext,
    pub surf: &'a WindowSurface,
    pub settings: &'a Settings,
    pub media: &'a MediaSnapshot,
    pub art_bmp: Option<&'a ID2D1Bitmap1>,
    pub art_glow: Color,
    pub lyr_scroll: f32,
    pub lyrics: &'a LyricsState,
    pub notifs: &'a NotifState,
    pub todo: &'a TodoStore,
    pub gcal: &'a GcalState,
    pub notes: &'a NotesStore,
    pub pomo: &'a Pomodoro,
    pub water: &'a WaterTracker,
    pub shelf: &'a ShelfStore,
    pub clip: &'a ClipboardHistory,
    pub shelf_tab: usize,
    pub prayer: &'a PrayerSchedule,
    pub weather: &'a WeatherState,
    pub ask: &'a AskState,
    pub ask_input: &'a str,
    pub ask_translate_mode: bool,
    pub ask_caret_on: bool,
    pub fx_preview: Option<&'a str>,
    pub todo_input_mode: bool,
    pub todo_input_buf: &'a str,
    pub todo_edit_mode: bool,
    pub cal_open: bool,
    pub cal_month_offset: i32,
    pub music_lyrics_split: bool,
    pub music_vol_open: bool,
    pub master_vol: f32,
    pub water_chart_mode: bool,
    pub water_settings_mode: bool,
    pub notes_select_mode: bool,
    pub todo_new_daily: bool,
    pub sel_ask: &'a SelAskState,
    pub ocr_res: &'a OcrResultState,
    pub note_edit: Option<&'a NoteEditorView<'a>>,
    pub lyric_card_open: bool,
    pub anim_time: f32,
    pub cursor_dp: (f32, f32),
    pub dots_hover_t: f32,
}

fn theme_card(ctx: &PageRenderCtx) -> Color {
    ctx.settings.theme.card_color(ctx.settings.glass)
}

fn theme_pill(ctx: &PageRenderCtx) -> Color {
    ctx.settings.theme.pill_color()
}

// =========================================================================
// Shared Visual Helpers (Nusa Equalizer, Header, Chevrons, Dots, Wave, Icons)
// =========================================================================

/// Draws Nusa's 5 vertical pill equalizer bars centered around (cx, cy).
pub fn draw_eq_bars(
    surf: &WindowSurface,
    cx: f32,
    cy: f32,
    playing: bool,
    time_sec: f32,
    scale: f32,
) {
    let base_h = [7.7_f32, 10.9, 14.0, 10.9, 7.7];
    let phases = [0.0_f32, -0.9, -1.8, -0.45, -1.35];
    let speeds = [3.1_f32, 3.8, 2.9, 3.5, 2.7];
    let bar_w = 2.0 * scale;
    let pitch = 3.8 * scale;
    let start_x = cx - 2.0 * pitch;

    for i in 0..5 {
        let factor = if playing {
            0.38 + 0.62 * ((time_sec * speeds[i] + phases[i]).sin() * 0.5 + 0.5)
        } else {
            0.52 + 0.14 * ((time_sec * 1.4 + phases[i]).sin() * 0.5 + 0.5)
        };
        let bh = (base_h[i] * factor * scale).max(2.6 * scale);
        let bx = start_x + i as f32 * pitch - bar_w * 0.5;
        let by = cy - bh * 0.5;
        surf.fill_round_rect(bx, by, bar_w, bh, bar_w * 0.5, Color::rgb(255, 255, 255));
    }
}

/// Draws a miniature droplet vector glyph centered at (cx, cy).
pub fn draw_water_drop(surf: &WindowSurface, gfx: &GfxContext, cx: f32, cy: f32, r: f32, col: Color) {
    let pts = [
        (cx, cy - r * 1.15),
        (cx + r * 0.82, cy + r * 0.2),
        (cx + r * 0.55, cy + r * 0.88),
        (cx, cy + r * 1.05),
        (cx - r * 0.55, cy + r * 0.88),
        (cx - r * 0.82, cy + r * 0.2),
    ];
    surf.fill_polygon(gfx, &pts, col);
}

/// Draws Nusa's animated cyan-indigo-violet bottom ambient wave clipped inside active geometry.
pub fn draw_bottom_wave(
    surf: &WindowSurface,
    m: NotchMetrics,
    time_sec: f32,
    intensity: f32,
) {
    if intensity <= 0.01 {
        return;
    }
    let y_bot = m.y + m.h;
    let wave_h = (46.0_f32).min(m.h * 0.72);
    let y_top = y_bot - wave_h;
    let shift = (time_sec * 0.9).sin() * (m.w * 0.12);

    let grad_stops = [
        GradStop { pos: 0.00, color: Color::rgba(25, 184, 255, 0.42 * intensity) },
        GradStop { pos: 0.48, color: Color::rgba(45, 91, 255, 0.46 * intensity) },
        GradStop { pos: 1.00, color: Color::rgba(123, 75, 255, 0.42 * intensity) },
    ];
    surf.fill_round_rect_grad(
        m.x,
        y_top,
        m.w,
        wave_h,
        m.rb,
        m.x + shift,
        y_bot,
        m.x + m.w + shift,
        y_bot,
        &grad_stops,
    );

    // Mask out top edge of gradient smoothly using two dark-to-transparent vertical radial glows
    let g1x = m.x + m.w * (0.35 + 0.15 * (time_sec * 0.75).sin());
    let g2x = m.x + m.w * (0.65 - 0.15 * (time_sec * 0.63).cos());
    let white_glow = [
        GradStop { pos: 0.0, color: Color::rgba(155, 220, 255, 0.24 * intensity) },
        GradStop { pos: 0.55, color: Color::rgba(90, 145, 255, 0.08 * intensity) },
        GradStop { pos: 1.0, color: Color::rgba(60, 100, 255, 0.0) },
    ];
    surf.fill_radial_ellipse(g1x, y_bot + 4.0, 96.0, 32.0, &white_glow);
    surf.fill_radial_ellipse(g2x, y_bot + 6.0, 88.0, 28.0, &white_glow);

    // Soft top vignette Fade over wave
    let fade_stops = [
        GradStop { pos: 0.0, color: Color::rgba(0, 0, 0, 0.92) },
        GradStop { pos: 0.55, color: Color::rgba(0, 0, 0, 0.35) },
        GradStop { pos: 1.0, color: Color::rgba(0, 0, 0, 0.0) },
    ];
    surf.fill_round_rect_grad(m.x, y_top, m.w, wave_h, 0.0, m.x, y_top, m.x, y_bot, &fade_stops);
}

/// Draws Nusa's luminous multi-stop radial glow halo + glowing progress ring + bright tip orb.
pub fn draw_glowing_status_ring(
    surf: &WindowSurface,
    gfx: &GfxContext,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke: f32,
    progress: f32,
    primary: Color,
    secondary: Color,
    anim_time: f32,
    active_pulse: bool,
    glow_scale: f32,
) {
    let pulse = if active_pulse {
        0.88 + 0.12 * (anim_time * 2.4).sin()
    } else {
        0.80 + 0.08 * (anim_time * 1.4).sin()
    };
    let glow_r = (radius * 2.95 * glow_scale).max(radius + 14.0);
    let halo_alpha = if active_pulse { 0.58 * pulse } else { 0.42 * pulse };
    let mid_col = primary.lerp(secondary, 0.5);
    // Rich Nusa radial atmospheric aura + soft interior violet glow
    let stops = [
        GradStop { pos: 0.00, color: mid_col.with_alpha(halo_alpha * 0.42) },
        GradStop { pos: 0.34, color: primary.with_alpha(halo_alpha * 0.62) },
        GradStop { pos: 0.64, color: secondary.with_alpha(halo_alpha * 0.28) },
        GradStop { pos: 1.00, color: secondary.with_alpha(0.0) },
    ];
    surf.fill_radial_glow(cx, cy, glow_r, glow_r, &stops);

    let ring_stops = [
        GradStop { pos: 0.0, color: primary },
        GradStop { pos: 1.0, color: secondary },
    ];
    let track = mid_col.with_alpha(0.24);
    let p = progress.clamp(0.0, 1.0);

    if p > 0.002 {
        let is_complete = p >= 0.995;
        let sweep = if is_complete { 359.8 } else { 359.8 * p };
        let soft_stops = [
            GradStop { pos: 0.0, color: primary.with_alpha(if active_pulse { 0.34 * pulse } else { 0.22 * pulse }) },
            GradStop { pos: 1.0, color: secondary.with_alpha(if active_pulse { 0.34 * pulse } else { 0.22 * pulse }) },
        ];
        if is_complete {
            surf.draw_ring_grad(gfx, cx, cy, radius, 1.0, stroke * 2.25, track, &soft_stops);
        } else {
            surf.draw_arc_grad(gfx, cx, cy, radius, -90.0, sweep, stroke * 2.25, &soft_stops, true);
        }
        surf.draw_ring_grad(gfx, cx, cy, radius, p, stroke, track, &ring_stops);

        // Luminous white-lavender hotspot dot at the leading arc tip when actively running
        if !is_complete && active_pulse {
            let head_rad = (-90.0 + sweep).to_radians();
            let hx = cx + radius * head_rad.cos();
            let hy = cy + radius * head_rad.sin();
            let orb_r = (stroke * 2.9).max(6.8);
            let orb_stops = [
                GradStop { pos: 0.0, color: Color::rgba(255, 255, 255, 0.96) },
                GradStop { pos: 0.34, color: primary.with_alpha(0.60) },
                GradStop { pos: 1.0, color: primary.with_alpha(0.0) },
            ];
            surf.fill_radial_glow(hx, hy, orb_r, orb_r, &orb_stops);
            surf.fill_circle(hx, hy, (stroke * 0.65).max(1.6), Color::rgb(255, 255, 255));
        }
    } else {
        surf.draw_ring(gfx, cx, cy, radius, 0.0, stroke, track, primary);
    }
}

pub fn draw_active_status_ring(
    surf: &WindowSurface,
    gfx: &GfxContext,
    settings: &Settings,
    pomo: &Pomodoro,
    water: &WaterTracker,
    todo: &TodoStore,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke: f32,
    anim_time: f32,
    glow_scale: f32,
) {
    match settings.status_ring {
        StatusRingMode::Pomodoro => {
            let (prim, sec) = match pomo.phase {
                PomoPhase::Focus => (Color::rgb(190, 78, 255), Color::rgb(88, 122, 255)),
                PomoPhase::ShortBreak => (Color::rgb(154, 88, 255), Color::rgb(96, 152, 255)),
                PomoPhase::LongBreak => (Color::rgb(130, 100, 255), Color::rgb(72, 172, 255)),
            };
            let prog = if pomo.running {
                (1.0 - pomo.progress()).clamp(0.04, 0.988)
            } else if pomo.remaining < pomo.total {
                (1.0 - pomo.progress()).clamp(0.04, 0.994)
            } else {
                1.0
            };
            draw_glowing_status_ring(
                surf,
                gfx,
                cx,
                cy,
                radius,
                stroke,
                prog,
                prim,
                sec,
                anim_time,
                pomo.running,
                glow_scale,
            );
        }
        StatusRingMode::Water => {
            let sky = Color::rgb(56, 189, 248);
            let deep = Color::rgb(10, 132, 255);
            let prog = if water.taken_ml == 0 {
                1.0
            } else {
                water.progress().clamp(0.08, 1.0)
            };
            draw_glowing_status_ring(
                surf,
                gfx,
                cx,
                cy,
                radius,
                stroke,
                prog,
                sky,
                deep,
                anim_time,
                water.taken_ml > 0 && water.taken_ml < water.goal_ml,
                glow_scale,
            );
        }
        StatusRingMode::Todo => {
            let lime = Color::rgb(74, 222, 128);
            let emerald = Color::rgb(16, 185, 129);
            let total = todo.today_tasks().len();
            let done = todo.done_today_count();
            let prog = if total == 0 {
                1.0
            } else {
                (done as f32 / total as f32).clamp(0.08, 1.0)
            };
            draw_glowing_status_ring(
                surf,
                gfx,
                cx,
                cy,
                radius,
                stroke,
                prog,
                lime,
                emerald,
                anim_time,
                total > 0 && done > 0 && done < total,
                glow_scale,
            );
        }
        StatusRingMode::Off => {}
    }
}

pub fn draw_playlist_icon(surf: &WindowSurface, gfx: &GfxContext, cx: f32, cy: f32, col: Color) {
    // Clean 3-bar playlist stack + small play glyph on bottom-right
    surf.draw_line(cx - 5.5, cy - 3.6, cx + 4.5, cy - 3.6, 1.35, col);
    surf.draw_line(cx - 5.5, cy - 0.1, cx + 4.5, cy - 0.1, 1.35, col);
    surf.draw_line(cx - 5.5, cy + 3.4, cx + 0.5, cy + 3.4, 1.35, col);
    let tri = [(cx + 2.2, cy + 1.5), (cx + 2.2, cy + 5.7), (cx + 6.0, cy + 3.6)];
    surf.fill_polygon(gfx, &tri, col);
}

fn draw_open_header_right(
    ctx: &PageRenderCtx,
    oy: f32,
    inner_right: f32,
    show_ring: bool,
    hits: &mut Vec<HitZone>,
) {
    let is_playing = ctx.media.active && ctx.media.playing;
    let has_ring = show_ring && ctx.settings.status_ring != StatusRingMode::Off;
    let eq_cx = inner_right - 34.0;
    let (ring_cx, clk_right) = match (is_playing, has_ring) {
        (true, true) => (Some(eq_cx - 24.0), eq_cx - 39.0),
        (false, true) => (Some(eq_cx - 4.0), eq_cx - 19.0),
        (_, false) => (None, eq_cx - 16.0),
    };
    if ctx.settings.show_clock {
        let st = unsafe { GetLocalTime() };
        let clk = format!("{:02}:{:02}", st.wHour, st.wMinute);
        let clk_w = 48.0;
        ctx.surf.draw_text(
            ctx.gfx,
            &clk,
            clk_right - clk_w,
            oy + 15.0,
            clk_w,
            24.0,
            14.0,
            FontWeight::Bold,
            TextAlign::Right,
            Color::rgb(255, 255, 255),
            false,
        );
    }
    if let Some(rcx) = ring_cx {
        draw_active_status_ring(
            ctx.surf,
            ctx.gfx,
            ctx.settings,
            ctx.pomo,
            ctx.water,
            ctx.todo,
            rcx,
            oy + 27.0,
            7.8,
            2.3,
            ctx.anim_time,
            1.0,
        );
    }
    if is_playing || !has_ring {
        draw_eq_bars(
            ctx.surf,
            if has_ring { eq_cx } else { eq_cx - 4.0 },
            oy + 27.0,
            is_playing,
            ctx.anim_time,
            1.0,
        );
    }
    // Clicking the top-right status clock/ring opens Settings
    hits.push(HitZone {
        x: clk_right - 44.0,
        y: oy + 10.0,
        w: 88.0,
        h: 32.0,
        action: PageAction::OpenSettings,
    });
}

fn draw_open_header(
    ctx: &PageRenderCtx,
    ox: f32,
    oy: f32,
    inner_right: f32,
    title_a: &str,
    title_b: &str,
    accent_b: Color,
    show_clock_bars: bool,
    hits: &mut Vec<HitZone>,
) {
    if !title_a.is_empty() {
        let tx = ox + 44.0;
        let ty = oy + 15.0;
        ctx.surf.draw_text(
            ctx.gfx,
            title_a,
            tx,
            ty,
            120.0,
            24.0,
            15.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        if !title_b.is_empty() {
            let offset_x = match title_a {
                "Todo" => 36.5,
                "Water " => 44.5,
                "Notes" => 44.0,
                _ => title_a.len() as f32 * 8.6 + 4.0,
            };
            ctx.surf.draw_text(
                ctx.gfx,
                title_b,
                tx + offset_x,
                ty,
                110.0,
                24.0,
                15.0,
                FontWeight::SemiBold,
                TextAlign::Left,
                accent_b,
                false,
            );
        }
    }

    if show_clock_bars {
        draw_open_header_right(ctx, oy, inner_right, !title_a.is_empty(), hits);
    }
}

pub fn page_accent_color(p: PageId) -> Color {
    match p {
        PageId::Player => Color::rgb(255, 84, 110),
        PageId::Pomodoro => Color::rgb(168, 85, 247),
        PageId::Water => Color::rgb(77, 173, 255),
        PageId::Shelf => Color::rgb(255, 194, 71),
        PageId::Todo => Color::rgb(48, 199, 89),
        PageId::Notes => Color::rgb(255, 214, 10),
        PageId::Widgets => Color::rgb(51, 199, 173),
        PageId::Today => Color::rgb(10, 133, 255),
        PageId::Ask => Color::rgb(140, 107, 255),
        PageId::Prayer => Color::rgb(51, 199, 173),
    }
}

fn draw_page_dot_icon(
    surf: &WindowSurface,
    gfx: &GfxContext,
    p: PageId,
    cx: f32,
    cy: f32,
    s: f32,
    col: Color,
) {
    match p {
        PageId::Player => {
            // Double beam eighth note
            surf.fill_ellipse(cx - 2.6 * s, cy + 2.8 * s, 2.0 * s, 1.5 * s, col);
            surf.fill_ellipse(cx + 2.6 * s, cy + 2.1 * s, 2.0 * s, 1.5 * s, col);
            surf.draw_line(cx - 1.0 * s, cy + 2.6 * s, cx - 1.0 * s, cy - 3.6 * s, 1.35 * s, col);
            surf.draw_line(cx + 4.2 * s, cy + 1.9 * s, cx + 4.2 * s, cy - 4.4 * s, 1.35 * s, col);
            surf.draw_line(cx - 1.0 * s, cy - 3.6 * s, cx + 4.2 * s, cy - 4.4 * s, 1.8 * s, col);
        }
        PageId::Pomodoro => {
            surf.stroke_circle(cx, cy + 0.6 * s, 4.4 * s, 1.3 * s, col);
            surf.draw_line(cx - 1.4 * s, cy - 4.9 * s, cx + 1.4 * s, cy - 4.9 * s, 1.4 * s, col);
            surf.draw_line(cx, cy + 0.6 * s, cx, cy - 1.8 * s, 1.2 * s, col);
            surf.draw_line(cx, cy + 0.6 * s, cx + 2.0 * s, cy + 1.8 * s, 1.2 * s, col);
        }
        PageId::Water => {
            draw_water_drop(surf, gfx, cx, cy, 4.8 * s, col);
        }
        PageId::Shelf => {
            // Sleek Nusa tray / file box outline
            surf.stroke_round_rect(cx - 4.6 * s, cy - 4.2 * s, 9.2 * s, 8.4 * s, 2.2 * s, 1.25 * s, col);
            surf.draw_polyline(
                gfx,
                &[
                    (cx - 4.4 * s, cy + 0.5 * s),
                    (cx - 1.6 * s, cy + 0.5 * s),
                    (cx - 0.8 * s, cy + 2.0 * s),
                    (cx + 0.8 * s, cy + 2.0 * s),
                    (cx + 1.6 * s, cy + 0.5 * s),
                    (cx + 4.4 * s, cy + 0.5 * s),
                ],
                1.2 * s,
                col,
                false,
                true,
            );
        }
        PageId::Todo => {
            surf.stroke_round_rect(cx - 4.6 * s, cy - 4.6 * s, 9.2 * s, 9.2 * s, 2.4 * s, 1.25 * s, col);
            surf.draw_polyline(
                gfx,
                &[
                    (cx - 2.3 * s, cy + 0.2 * s),
                    (cx - 0.5 * s, cy + 2.2 * s),
                    (cx + 2.8 * s, cy - 2.0 * s),
                ],
                1.35 * s,
                col,
                false,
                true,
            );
        }
        PageId::Notes => {
            surf.draw_mini_note_icon(cx - 4.4 * s, cy - 5.0 * s, 8.8 * s, 10.0 * s, 2.0 * s, col);
        }
        PageId::Widgets => {
            for (ox, oy) in [(-4.2, -4.2), (0.8, -4.2), (-4.2, 0.8), (0.8, 0.8)] {
                surf.fill_round_rect(cx + ox * s, cy + oy * s, 3.4 * s, 3.4 * s, 1.0 * s, col);
            }
        }
        PageId::Today => {
            surf.stroke_round_rect(cx - 4.6 * s, cy - 4.2 * s, 9.2 * s, 8.4 * s, 2.2 * s, 1.2 * s, col);
            surf.draw_line(cx - 4.4 * s, cy - 1.4 * s, cx + 4.4 * s, cy - 1.4 * s, 1.1 * s, col);
            surf.fill_circle(cx, cy + 1.6 * s, 1.3 * s, col);
        }
        PageId::Ask => {
            // Monochrome/tinted Nusa Ask AI twin vertical pills (respects hover/active col)
            surf.fill_round_rect(cx - 3.3 * s, cy - 3.6 * s, 2.3 * s, 7.2 * s, 1.15 * s, col);
            surf.fill_round_rect(cx + 1.0 * s, cy - 3.6 * s, 2.3 * s, 7.2 * s, 1.15 * s, col);
        }
        PageId::Prayer => {
            surf.fill_circle(cx - 0.4 * s, cy, 4.3 * s, col);
            surf.fill_circle(cx + 1.5 * s, cy - 1.1 * s, 3.4 * s, Color::rgb(28, 30, 35));
            surf.fill_circle(cx + 3.6 * s, cy - 2.5 * s, 1.0 * s, col);
        }
    }
}

/// Draws Nusa's edge `<` and `>` page navigation chevrons + morphing bottom dot-pill / dropped icon bar (`0x1400F8854`).
pub fn draw_notch_chrome_nav(
    ctx: &PageRenderCtx,
    inner_x: f32,
    inner_w: f32,
    oy: f32,
    bh: f32,
    pages: &[PageId],
    active: PageId,
    hits: &mut Vec<HitZone>,
) {
    if pages.len() > 1 {
        let cy = oy + bh.min(182.0) * 0.545;
        let lx = inner_x + 9.0;
        let rx = inner_x + inner_w - 9.0;
        let l_hov = (ctx.cursor_dp.0 - lx).abs() < 16.0 && (ctx.cursor_dp.1 - cy).abs() < 26.0;
        let r_hov = (ctx.cursor_dp.0 - rx).abs() < 16.0 && (ctx.cursor_dp.1 - cy).abs() < 26.0;

        let lc = Color::rgba(255, 255, 255, if l_hov { 0.85 } else { 0.32 });
        let rc = Color::rgba(255, 255, 255, if r_hov { 0.85 } else { 0.32 });
        ctx.surf.draw_polyline(
            ctx.gfx,
            &[(lx + 4.5, cy - 4.5), (lx, cy), (lx + 4.5, cy + 4.5)],
            1.8,
            lc,
            false,
            true,
        );
        ctx.surf.draw_polyline(
            ctx.gfx,
            &[(rx - 4.5, cy - 4.5), (rx, cy), (rx - 4.5, cy + 4.5)],
            1.8,
            rc,
            false,
            true,
        );
        hits.push(HitZone {
            x: inner_x,
            y: cy - 28.0,
            w: 22.0,
            h: 56.0,
            action: PageAction::PrevPage,
        });
        hits.push(HitZone {
            x: inner_x + inner_w - 22.0,
            y: cy - 28.0,
            w: 22.0,
            h: 56.0,
            action: PageAction::NextPage,
        });
    }

    let t = if ctx.settings.page_icons {
        ctx.dots_hover_t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let center_x = inner_x + inner_w * 0.5;
    let gap = 4.5;
    let total_dots_w: f32 = pages
        .iter()
        .map(|&p| if p == active { 15.0 } else { 3.6 })
        .sum::<f32>()
        + gap * (pages.len().saturating_sub(1) as f32);

    let dot_alpha_mul = (1.0 - 2.2 * t).clamp(0.0, 1.0);
    let dy_dots = oy + bh - 8.2 - 5.0 * t;

    if dot_alpha_mul > 0.01 {
        let mut dx = center_x - total_dots_w * 0.5;
        for &p in pages {
            let is_cur = p == active;
            let dw = if is_cur { 15.0 } else { 3.6 };
            let hov = ctx.cursor_dp.0 >= dx - 3.0
                && ctx.cursor_dp.0 <= dx + dw + 3.0
                && (ctx.cursor_dp.1 - dy_dots).abs() <= 10.0;
            let alpha = (if is_cur { 1.0 } else if hov { 0.85 } else { 0.45 }) * dot_alpha_mul;
            ctx.surf.fill_round_rect(
                dx,
                dy_dots - 1.8,
                dw,
                3.6,
                1.8,
                Color::rgba(255, 255, 255, alpha),
            );
            hits.push(HitZone {
                x: dx - 2.5,
                y: dy_dots - 10.0,
                w: dw + 5.0,
                h: 18.0,
                action: PageAction::SwitchPage(p),
            });
            dx += dw + gap;
        }
    }

    // 1:1 Real Nusa grey bottom pill dock: clean symmetric padding, monochrome by default, pure colored glyph on active/hover (zero circles/blobs)
    if t > 0.01 && !pages.is_empty() {
        let n = pages.len();
        let pitch = 20.5;
        let pad_x = 13.0;
        let sep_step = 22.0; // gap from last page icon center to Settings gear center (divider at midpoint)
        let span = n.saturating_sub(1) as f32 * pitch + sep_step;
        let full_w = span + pad_x * 2.0;
        let bar_w = total_dots_w + (full_w - total_dots_w) * t;
        let bar_h = 22.5 * t;
        let bar_x = center_x - bar_w * 0.5;
        let bar_cy = oy + bh - 14.5;
        let bar_y = bar_cy - bar_h * 0.5;

        ctx.surf.fill_round_rect(
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            bar_h * 0.5,
            Color::rgba(28, 30, 35, 0.94 * t),
        );
        ctx.surf.stroke_round_rect(
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            bar_h * 0.5,
            0.75,
            Color::rgba(255, 255, 255, 0.08 * t),
        );

        let icons_start = center_x - span * 0.5;
        for (idx, &p) in pages.iter().enumerate() {
            let ix = icons_start + idx as f32 * pitch;
            let is_cur = p == active;
            let hov = (ctx.cursor_dp.0 - ix).abs() <= pitch * 0.5
                && (ctx.cursor_dp.1 - bar_cy).abs() <= 14.0;
            let accent = page_accent_color(p);
            let sc = (if hov { 1.12 } else if is_cur { 1.04 } else { 0.92 }) * t.clamp(0.4, 1.0);
            let icon_col = if is_cur || hov {
                accent.with_alpha(t)
            } else {
                Color::rgba(255, 255, 255, 0.50 * t)
            };
            draw_page_dot_icon(ctx.surf, ctx.gfx, p, ix, bar_cy, sc, icon_col);
            hits.push(HitZone {
                x: ix - pitch * 0.5,
                y: bar_cy - 12.0,
                w: pitch,
                h: 24.0,
                action: PageAction::SwitchPage(p),
            });
        }

        // Thin vertical separator centered cleanly between last icon & Settings gear
        let last_ix = icons_start + n.saturating_sub(1) as f32 * pitch;
        let div_x = last_ix + sep_step * 0.5;
        ctx.surf.draw_line(
            div_x,
            bar_cy - 5.2 * t,
            div_x,
            bar_cy + 5.2 * t,
            0.85,
            Color::rgba(255, 255, 255, 0.14 * t),
        );
        let gear_x = last_ix + sep_step;
        let g_hov = (ctx.cursor_dp.0 - gear_x).abs() <= 11.0
            && (ctx.cursor_dp.1 - bar_cy).abs() <= 14.0;
        let g_col = if g_hov {
            Color::rgba(96, 165, 250, t)
        } else {
            Color::rgba(255, 255, 255, 0.50 * t)
        };
        let gs = (if g_hov { 1.12 } else { 0.92 }) * t.clamp(0.4, 1.0);
        ctx.surf.stroke_circle(gear_x, bar_cy, 2.9 * gs, 1.25 * gs, g_col);
        for gi in 0..6 {
            let ang = (gi as f32) * std::f32::consts::TAU / 6.0;
            ctx.surf.draw_line(
                gear_x + 3.2 * gs * ang.cos(),
                bar_cy + 3.2 * gs * ang.sin(),
                gear_x + 4.6 * gs * ang.cos(),
                bar_cy + 4.6 * gs * ang.sin(),
                1.25 * gs,
                g_col,
            );
        }
        hits.push(HitZone {
            x: gear_x - 11.0,
            y: bar_cy - 12.0,
            w: 22.0,
            h: 24.0,
            action: PageAction::OpenSettings,
        });
    }
}

/// Dispatches expanded page rendering inside the notch's exact Nusa DP coordinate frame.
pub fn draw_expanded_page(
    ctx: &PageRenderCtx,
    page: PageId,
    cx: f32,
    oy: f32,
    bw: f32,
    bh: f32,
    hits: &mut Vec<HitZone>,
) {
    if let Some(ne) = ctx.note_edit {
        draw_note_editor(ctx, cx - 230.0, oy, 460.0, bh, ne, hits);
        return;
    }
    if ctx.sel_ask.active {
        draw_sel_ask(ctx, cx - 230.0, oy, 460.0, bh, hits);
        return;
    }
    if ctx.ocr_res.active {
        draw_ocr_result(ctx, cx - 230.0, oy, 460.0, bh, hits);
        return;
    }

    match page {
        PageId::Player => draw_player(ctx, cx, oy, bw, bh, hits),
        PageId::Pomodoro => draw_pomodoro(ctx, cx - 210.0, oy, hits),
        PageId::Water => draw_water(ctx, cx - 210.0, oy, hits),
        PageId::Shelf => draw_shelf(ctx, cx - 210.0, oy, hits),
        PageId::Todo => draw_todo(ctx, cx, oy, bw, bh, hits),
        PageId::Notes => draw_notes(ctx, cx - 210.0, oy, hits),
        PageId::Widgets => draw_widgets(ctx, cx - 210.0, oy, hits),
        PageId::Today => draw_today(ctx, cx - 210.0, oy, hits),
        PageId::Ask => {
            if ctx.ask_translate_mode {
                draw_translate(ctx, cx - 280.0, oy, 560.0, bh, hits);
            } else {
                draw_ask(ctx, cx - 230.0, oy, 460.0, bh, hits);
            }
        }
        PageId::Prayer => draw_prayer(ctx, cx - 210.0, oy, hits),
    }
}

// =========================================================================
// Vector Icon Primitives
// =========================================================================

fn draw_lyrics_bubble_icon(surf: &WindowSurface, gfx: &GfxContext, cx: f32, cy: f32, active: bool) {
    if active {
        surf.fill_round_rect(cx - 8.5, cy - 7.5, 17.0, 12.0, 3.5, Color::rgb(255, 255, 255));
        surf.fill_polygon(
            gfx,
            &[(cx - 4.0, cy + 4.2), (cx - 5.2, cy + 8.6), (cx - 1.0, cy + 4.2)],
            Color::rgb(255, 255, 255),
        );
        let qcol = Color::rgb(0, 0, 0);
        surf.fill_circle(cx - 2.6, cy - 1.6, 1.5, qcol);
        surf.draw_line(cx - 1.3, cy - 1.2, cx - 2.4, cy + 1.4, 1.2, qcol);
        surf.fill_circle(cx + 2.4, cy - 1.6, 1.5, qcol);
        surf.draw_line(cx + 3.7, cy - 1.2, cx + 2.6, cy + 1.4, 1.2, qcol);
    } else {
        let col = Color::rgba(255, 255, 255, 0.75);
        surf.stroke_round_rect(cx - 8.5, cy - 7.5, 17.0, 12.0, 3.5, 1.5, col);
        surf.fill_circle(cx - 2.6, cy - 1.6, 1.4, col);
        surf.draw_line(cx - 1.3, cy - 1.2, cx - 2.4, cy + 1.4, 1.1, col);
        surf.fill_circle(cx + 2.4, cy - 1.6, 1.4, col);
        surf.draw_line(cx + 3.7, cy - 1.2, cx + 2.6, cy + 1.4, 1.1, col);
    }
}

fn draw_double_skip_icon(surf: &WindowSurface, gfx: &GfxContext, cx: f32, cy: f32, forward: bool) {
    let dir = if forward { 1.0 } else { -1.0 };
    let col = Color::rgb(255, 255, 255);
    for off in [-6.5_f32, 4.5] {
        let x0 = cx + off * dir;
        let pts = [
            (x0 - 4.0 * dir, cy - 5.6),
            (x0 + 5.6 * dir, cy),
            (x0 - 4.0 * dir, cy + 5.6),
        ];
        surf.fill_polygon(gfx, &pts, col);
    }
}

fn draw_play_pause_icon(surf: &WindowSurface, gfx: &GfxContext, cx: f32, cy: f32, playing: bool) {
    let col = Color::rgb(255, 255, 255);
    if playing {
        surf.fill_round_rect(cx - 8.6, cy - 11.8, 7.2, 23.6, 2.3, col);
        surf.fill_round_rect(cx + 1.4, cy - 11.8, 7.2, 23.6, 2.3, col);
    } else {
        let pts = [
            (cx - 7.5, cy - 10.5),
            (cx + 11.5, cy),
            (cx - 7.5, cy + 10.5),
        ];
        surf.fill_polygon(gfx, &pts, col);
    }
}

fn draw_speaker_icon(surf: &WindowSurface, gfx: &GfxContext, cx: f32, cy: f32) {
    let col = Color::rgba(255, 255, 255, 0.90);
    let body = [
        (cx - 5.6, cy - 2.2),
        (cx - 2.6, cy - 2.2),
        (cx + 0.6, cy - 5.2),
        (cx + 0.6, cy + 5.2),
        (cx - 2.6, cy + 2.2),
        (cx - 5.6, cy + 2.2),
    ];
    surf.fill_polygon(gfx, &body, col);
    surf.draw_arc(gfx, cx + 0.5, cy, 4.4, -48.0, 96.0, 1.6, col, true);
    surf.draw_arc(gfx, cx + 0.5, cy, 8.0, -48.0, 96.0, 1.6, col, true);
}

fn draw_popout_card_icon(surf: &WindowSurface, cx: f32, cy: f32, active: bool) {
    let col = if active {
        Color::rgb(10, 132, 255)
    } else {
        Color::rgba(255, 255, 255, 0.72)
    };
    surf.stroke_round_rect(cx - 7.0, cy - 6.2, 14.0, 12.4, 2.4, 1.5, col);
    surf.draw_line(cx - 1.8, cy - 3.4, cx + 1.8, cy - 3.4, 1.4, col);
    surf.draw_line(cx - 3.8, cy + 0.2, cx + 3.8, cy + 0.2, 1.4, col);
    surf.draw_line(cx - 3.8, cy + 3.2, cx + 1.4, cy + 3.2, 1.4, col);
}

fn draw_calendar_glyph(surf: &WindowSurface, cx: f32, cy: f32, col: Color) {
    surf.stroke_round_rect(cx - 6.0, cy - 4.6, 12.0, 10.6, 2.0, 1.4, col);
    surf.draw_line(cx - 6.0, cy - 1.1, cx + 6.0, cy - 1.1, 1.2, col);
    surf.draw_line(cx - 2.8, cy - 6.8, cx - 2.8, cy - 3.2, 1.4, col);
    surf.draw_line(cx + 2.8, cy - 6.8, cx + 2.8, cy - 3.2, 1.4, col);
}

fn format_mm_ss(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    format!("{:02}:{:02}", s / 60, s % 60)
}

// =========================================================================
// Page 1: Music Player & Split Synced Lyrics
// =========================================================================

fn draw_player(
    ctx: &PageRenderCtx,
    cx: f32,
    oy: f32,
    bw: f32,
    bh: f32,
    hits: &mut Vec<HitZone>,
) {
    let split = ctx.music_lyrics_split && ctx.settings.lyrics;
    if !split {
        let ox = cx - 210.0;
        if ctx.media.active {
            // Subtle ambient album-art glow rising from bottom + behind album cover
            let glow_stops = [
                GradStop { pos: 0.0, color: ctx.art_glow.with_alpha(0.0) },
                GradStop { pos: 0.45, color: ctx.art_glow.with_alpha(0.07) },
                GradStop { pos: 0.78, color: ctx.art_glow.with_alpha(0.17) },
                GradStop { pos: 1.0, color: ctx.art_glow.with_alpha(0.32) },
            ];
            let gx = cx - bw * 0.5;
            let gy = oy + bh * 0.36;
            let gh = bh * 0.64;
            ctx.surf.fill_round_rect_grad(
                gx,
                gy,
                bw,
                gh,
                0.0,
                gx,
                gy,
                gx,
                gy + gh,
                &glow_stops,
            );
            let art_bloom = [
                GradStop { pos: 0.0, color: ctx.art_glow.with_alpha(0.28) },
                GradStop { pos: 0.55, color: ctx.art_glow.with_alpha(0.08) },
                GradStop { pos: 1.0, color: ctx.art_glow.with_alpha(0.0) },
            ];
            ctx.surf.fill_radial_ellipse(ox + 77.0, oy + 53.0, 62.0, 50.0, &art_bloom);
        }
        draw_open_header(ctx, ox, oy, ox + 408.0, "", "", Color::rgb(255, 255, 255), !ctx.music_vol_open, hits);

        // Cover art: (44, 20), 66x66 rx=14
        let ax = ox + 44.0;
        let ay = oy + 20.0;
        if let Some(bmp) = ctx.art_bmp {
            if ctx.surf.push_round_clip(ctx.gfx, ax, ay, 66.0, 66.0, 14.0) {
                ctx.surf.draw_bitmap(bmp, ax, ay, 66.0, 66.0, 1.0);
                ctx.surf.pop_clip();
            }
            ctx.surf.stroke_round_rect(ax, ay, 66.0, 66.0, 14.0, 0.7, Color::rgba(255, 255, 255, 0.16));
        } else {
            ctx.surf.fill_round_rect(ax, ay, 66.0, 66.0, 14.0, Color::rgba(255, 255, 255, 0.08));
            ctx.surf.draw_text(
                ctx.gfx,
                "♪",
                ax,
                ay,
                66.0,
                66.0,
                26.0,
                FontWeight::Bold,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.45),
                false,
            );
        }

        let title = if ctx.media.active && !ctx.media.title.is_empty() {
            ctx.media.title.as_str()
        } else {
            "Nothing playing"
        };
        let src_lbl = crate::media::MediaService::friendly_source_name(&ctx.media.app_id);
        let sub = if ctx.media.active {
            if !ctx.media.artist.is_empty() {
                if !ctx.media.app_id.is_empty() {
                    format!("{} · {}", ctx.media.artist, src_lbl)
                } else {
                    ctx.media.artist.clone()
                }
            } else if !ctx.media.album.is_empty() {
                ctx.media.album.clone()
            } else {
                src_lbl.to_string()
            }
        } else {
            "Play Spotify, YouTube Music, or click artwork for Playlists".to_string()
        };

        hits.push(HitZone {
            x: ax,
            y: ay,
            w: 66.0,
            h: 66.0,
            action: PageAction::OpenPlaylist,
        });

        ctx.surf.draw_text(
            ctx.gfx,
            title,
            ox + 122.0,
            oy + 40.0,
            196.0,
            24.0,
            17.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &sub,
            ox + 122.0,
            oy + 61.0,
            240.0,
            18.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.40),
            false,
        );

        let pos = ctx.media.estimated_pos_ms();
        let dur = ctx.media.dur_ms.max(0);
        let left_t = if ctx.media.active && dur > 0 { format_mm_ss(pos) } else { "00:00".into() };
        let right_t = if ctx.media.active && dur > 0 {
            format!("-{}", format_mm_ss((dur - pos).max(0)))
        } else {
            "-00:00".into()
        };
        let frac = if dur > 0 { (pos as f32 / dur as f32).clamp(0.0, 1.0) } else { 0.0 };

        ctx.surf.draw_text(
            ctx.gfx,
            &left_t,
            ox + 44.0,
            oy + 96.0,
            40.0,
            22.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.58),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &right_t,
            ox + 332.0,
            oy + 96.0,
            44.0,
            22.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Right,
            Color::rgba(255, 255, 255, 0.58),
            false,
        );

        let px = ox + 88.0;
        let pw = 244.0;
        let py = oy + 104.5;
        ctx.surf.fill_round_rect(px, py, pw, 4.5, 2.25, Color::rgba(255, 255, 255, 0.24));
        if frac > 0.005 {
            let fw = (pw * frac).max(5.0);
            ctx.surf.fill_round_rect(px, py, fw, 4.5, 2.25, Color::rgb(255, 255, 255));
            ctx.surf.fill_circle(px + fw, py + 2.25, 3.6, Color::rgb(255, 255, 255));
        }
        hits.push(HitZone {
            x: px,
            y: py - 8.0,
            w: pw,
            h: 22.0,
            action: PageAction::MediaSeek(frac),
        });

        let cy = oy + 130.5;
        let hover_plate = |kx: f32| {
            if (ctx.cursor_dp.0 - kx).abs() < 15.0 && (ctx.cursor_dp.1 - cy).abs() < 15.0 {
                ctx.surf.fill_circle(kx, cy, 13.5, Color::rgba(255, 255, 255, 0.10));
            }
        };

        let x_pl = ox + 60.0;
        hover_plate(x_pl);
        let pl_hov = (ctx.cursor_dp.0 - x_pl).abs() < 15.0 && (ctx.cursor_dp.1 - cy).abs() < 15.0;
        draw_playlist_icon(
            ctx.surf,
            ctx.gfx,
            x_pl,
            cy,
            Color::rgba(255, 255, 255, if pl_hov { 0.98 } else { 0.65 }),
        );
        hits.push(HitZone { x: x_pl - 16.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::OpenPlaylist });

        let x_lyr = ox + 104.0;
        hover_plate(x_lyr);
        draw_lyrics_bubble_icon(ctx.surf, ctx.gfx, x_lyr, cy, false);
        hits.push(HitZone { x: x_lyr - 16.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::ToggleLyricsSplit });

        let x_prev = ox + 162.0;
        hover_plate(x_prev);
        draw_double_skip_icon(ctx.surf, ctx.gfx, x_prev, cy, false);
        hits.push(HitZone { x: x_prev - 18.0, y: cy - 16.0, w: 36.0, h: 32.0, action: PageAction::MediaPrev });

        let x_play = ox + 210.0;
        hover_plate(x_play);
        draw_play_pause_icon(ctx.surf, ctx.gfx, x_play, cy, ctx.media.playing);
        hits.push(HitZone { x: x_play - 20.0, y: cy - 18.0, w: 40.0, h: 36.0, action: PageAction::MediaToggle });

        let x_next = ox + 258.0;
        hover_plate(x_next);
        draw_double_skip_icon(ctx.surf, ctx.gfx, x_next, cy, true);
        hits.push(HitZone { x: x_next - 18.0, y: cy - 16.0, w: 36.0, h: 32.0, action: PageAction::MediaNext });

        let x_card = ox + 316.0;
        hover_plate(x_card);
        draw_popout_card_icon(ctx.surf, x_card, cy, ctx.lyric_card_open);
        hits.push(HitZone { x: x_card - 16.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::ToggleLyricCard });

        let x_vol = ox + 360.0;
        hover_plate(x_vol);
        draw_speaker_icon(ctx.surf, ctx.gfx, x_vol, cy);
        hits.push(HitZone { x: x_vol - 16.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::MediaVolumeToggle });

        if ctx.music_vol_open {
            // Live Windows Master Volume capsule in top-right header (does not block transport buttons)
            let vx = ox + 236.0;
            let vy = oy + 15.0;
            let vw = 152.0;
            let vh = 24.0;
            ctx.surf.fill_round_rect(vx, vy, vw, vh, vh * 0.5, Color::rgba(28, 30, 36, 0.98));
            ctx.surf.stroke_round_rect(vx, vy, vw, vh, vh * 0.5, 0.75, Color::rgba(255, 255, 255, 0.12));
            let tr_x = vx + 14.0;
            let tr_w = vw - 46.0;
            let tr_y = vy + 10.25;
            ctx.surf.fill_round_rect(tr_x, tr_y, tr_w, 3.5, 1.75, Color::rgba(255, 255, 255, 0.22));
            let fill_w = (tr_w * ctx.master_vol.clamp(0.0, 1.0)).max(3.5);
            ctx.surf.fill_round_rect(tr_x, tr_y, fill_w, 3.5, 1.75, Color::rgb(255, 255, 255));
            ctx.surf.fill_circle(tr_x + fill_w, tr_y + 1.75, 4.0, Color::rgb(255, 255, 255));
            draw_speaker_icon(ctx.surf, ctx.gfx, vx + vw - 16.0, vy + 12.0);
            hits.push(HitZone {
                x: tr_x - 4.0,
                y: vy,
                w: tr_w + 10.0,
                h: vh,
                action: PageAction::MediaSetVolume(0.0),
            });
            hits.push(HitZone {
                x: vx + vw - 26.0,
                y: vy,
                w: 26.0,
                h: vh,
                action: PageAction::MediaVolumeToggle,
            });
        }
    } else {
        // Music + Split Lyrics (clean 3-line focus view matching Nusa 1:1)
        let ox = cx - bw * 0.5;
        let glow_stops = [
            GradStop { pos: 0.0, color: ctx.art_glow.with_alpha(0.0) },
            GradStop { pos: 0.42, color: ctx.art_glow.with_alpha(0.07) },
            GradStop { pos: 0.78, color: ctx.art_glow.with_alpha(0.18) },
            GradStop { pos: 1.0, color: ctx.art_glow.with_alpha(0.36) },
        ];
        let gy = oy + bh * 0.38;
        let gh = bh * 0.62;
        ctx.surf.fill_round_rect_grad(
            ox,
            gy,
            bw,
            gh,
            0.0,
            ox,
            gy,
            ox,
            gy + gh,
            &glow_stops,
        );
        let art_bloom = [
            GradStop { pos: 0.0, color: ctx.art_glow.with_alpha(0.26) },
            GradStop { pos: 0.55, color: ctx.art_glow.with_alpha(0.07) },
            GradStop { pos: 1.0, color: ctx.art_glow.with_alpha(0.0) },
        ];
        ctx.surf.fill_radial_ellipse(ox + 56.0, oy + 54.0, 68.0, 52.0, &art_bloom);

        let ax = ox + 24.0;
        let ay = oy + 22.0;
        if let Some(bmp) = ctx.art_bmp {
            if ctx.surf.push_round_clip(ctx.gfx, ax, ay, 64.0, 64.0, 12.0) {
                ctx.surf.draw_bitmap(bmp, ax, ay, 64.0, 64.0, 1.0);
                ctx.surf.pop_clip();
            }
            ctx.surf.stroke_round_rect(ax, ay, 64.0, 64.0, 12.0, 0.7, Color::rgba(255, 255, 255, 0.16));
        } else {
            ctx.surf.fill_round_rect(ax, ay, 64.0, 64.0, 12.0, Color::rgba(255, 255, 255, 0.08));
            ctx.surf.draw_text(
                ctx.gfx,
                "♪",
                ax,
                ay,
                64.0,
                64.0,
                25.0,
                FontWeight::Bold,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.45),
                false,
            );
        }

        hits.push(HitZone {
            x: ax,
            y: ay,
            w: 64.0,
            h: 64.0,
            action: PageAction::OpenPlaylist,
        });

        let title = if ctx.media.active && !ctx.media.title.is_empty() {
            ctx.media.title.as_str()
        } else {
            "Nothing playing"
        };
        let sub = if !ctx.media.artist.is_empty() {
            &ctx.media.artist
        } else if !ctx.media.app_id.is_empty() {
            crate::media::MediaService::friendly_source_name(&ctx.media.app_id)
        } else {
            "No artist"
        };

        ctx.surf.draw_text(
            ctx.gfx,
            title,
            ox + 98.0,
            oy + 36.0,
            138.0,
            22.0,
            15.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            sub,
            ox + 98.0,
            oy + 57.0,
            138.0,
            16.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );

        let pos = ctx.media.estimated_pos_ms();
        let dur = ctx.media.dur_ms.max(0);
        let left_t = if ctx.media.active && dur > 0 { format_mm_ss(pos) } else { "00:00".into() };
        let right_t = if ctx.media.active && dur > 0 {
            format!("-{}", format_mm_ss((dur - pos).max(0)))
        } else {
            "-00:00".into()
        };
        let frac = if dur > 0 { (pos as f32 / dur as f32).clamp(0.0, 1.0) } else { 0.0 };

        ctx.surf.draw_text(
            ctx.gfx,
            &left_t,
            ox + 24.0,
            oy + 95.0,
            40.0,
            20.0,
            11.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.56),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &right_t,
            ox + 194.0,
            oy + 95.0,
            42.0,
            20.0,
            11.5,
            FontWeight::Regular,
            TextAlign::Right,
            Color::rgba(255, 255, 255, 0.56),
            false,
        );

        let px = ox + 66.0;
        let pw = 124.0;
        let py = oy + 102.5;
        ctx.surf.fill_round_rect(px, py, pw, 4.5, 2.25, Color::rgba(255, 255, 255, 0.24));
        if frac > 0.005 {
            let fw = (pw * frac).max(5.0);
            ctx.surf.fill_round_rect(px, py, fw, 4.5, 2.25, Color::rgb(255, 255, 255));
            ctx.surf.fill_circle(px + fw, py + 2.25, 3.2, Color::rgb(255, 255, 255));
        }
        hits.push(HitZone {
            x: px,
            y: py - 8.0,
            w: pw,
            h: 22.0,
            action: PageAction::MediaSeek(frac),
        });

        let cy = oy + 129.0;
        // Symmetrically centered 5-control strip aligned to left column (ox+46..ox+214, step 42)
        let spl_hov = (ctx.cursor_dp.0 - (ox + 46.0)).abs() < 14.0 && (ctx.cursor_dp.1 - cy).abs() < 14.0;
        if spl_hov {
            ctx.surf.fill_circle(ox + 46.0, cy, 12.5, Color::rgba(255, 255, 255, 0.10));
        }
        draw_playlist_icon(
            ctx.surf,
            ctx.gfx,
            ox + 46.0,
            cy,
            Color::rgba(255, 255, 255, if spl_hov { 0.98 } else { 0.65 }),
        );
        hits.push(HitZone { x: ox + 30.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::OpenPlaylist });

        draw_double_skip_icon(ctx.surf, ctx.gfx, ox + 88.0, cy, false);
        hits.push(HitZone { x: ox + 72.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::MediaPrev });

        draw_play_pause_icon(ctx.surf, ctx.gfx, ox + 130.0, cy, ctx.media.playing);
        hits.push(HitZone { x: ox + 112.0, y: cy - 18.0, w: 36.0, h: 36.0, action: PageAction::MediaToggle });

        draw_double_skip_icon(ctx.surf, ctx.gfx, ox + 172.0, cy, true);
        hits.push(HitZone { x: ox + 156.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::MediaNext });

        draw_lyrics_bubble_icon(ctx.surf, ctx.gfx, ox + 214.0, cy, true);
        hits.push(HitZone { x: ox + 198.0, y: cy - 16.0, w: 32.0, h: 32.0, action: PageAction::ToggleLyricsSplit });

        // Hairline divider + Clean 2-line wrapped Lyrics Panel (past faded · middle popped white · coming faded)
        ctx.surf.draw_line(
            ox + 246.0,
            oy + 22.0,
            ox + 246.0,
            oy + 138.0,
            0.75,
            Color::rgba(255, 255, 255, 0.11),
        );
        let pop_x = ox + bw - 30.0;
        draw_popout_card_icon(ctx.surf, pop_x, oy + 24.0, ctx.lyric_card_open);
        hits.push(HitZone {
            x: pop_x - 14.0,
            y: oy + 10.0,
            w: 28.0,
            h: 28.0,
            action: PageAction::ToggleLyricCard,
        });

        let lyr_x = ox + 260.0;
        let lyr_w = (bw - 260.0 - 28.0).max(216.0);
        let lyr_top = oy + 26.0;
        let lyr_h = (bh - 54.0).max(106.0);
        if ctx.lyrics.loading {
            ctx.surf.draw_text(
                ctx.gfx,
                "Searching lyrics...",
                lyr_x,
                oy + 74.0,
                lyr_w,
                24.0,
                13.5,
                FontWeight::SemiBold,
                TextAlign::Left,
                Color::rgba(255, 255, 255, 0.45),
                false,
            );
        } else if !ctx.lyrics.lines.is_empty() {
            if ctx.surf.push_round_clip(ctx.gfx, lyr_x - 4.0, lyr_top, lyr_w + 8.0, lyr_h, 6.0) {
                let cur = ctx.lyr_scroll.clamp(0.0, ctx.lyrics.lines.len().saturating_sub(1) as f32);
                let base_i = (cur.floor() as usize).min(ctx.lyrics.lines.len().saturating_sub(1));
                let next_i = (base_i + 1).min(ctx.lyrics.lines.len().saturating_sub(1));
                let frac = (cur - base_i as f32).clamp(0.0, 1.0);

                let measure_slot = |idx: usize, fsz: f32| -> f32 {
                    let txt = if ctx.lyrics.lines[idx].text.is_empty() {
                        "♪"
                    } else {
                        ctx.lyrics.lines[idx].text.as_str()
                    };
                    ctx.gfx
                        .measure_wrapped_height(txt, lyr_w - 4.0, fsz, FontWeight::Bold)
                        .clamp(19.0, 42.0)
                };
                let active_h = measure_slot(base_i, 14.2)
                    + (measure_slot(next_i, 14.2) - measure_slot(base_i, 14.2)) * frac;
                let center_y = oy + 82.0 - active_h * 0.5;
                let lo = (base_i as isize - 1).max(0) as usize;
                let hi = ((next_i as isize + 1) as usize).min(ctx.lyrics.lines.len().saturating_sub(1));

                for idx in lo..=hi {
                    let diff = idx as f32 - cur;
                    if diff < -1.35 || diff > 1.75 {
                        continue;
                    }
                    let near = (1.0 - diff.abs()).clamp(0.0, 1.0);
                    let fsz = 12.6 + 1.6 * near;
                    let ih = measure_slot(idx, fsz);
                    let y = if diff < 0.0 {
                        center_y + diff * (ih + 9.0)
                    } else if diff <= 1.0 {
                        center_y + diff * (active_h + 9.0)
                    } else {
                        let mid_h = measure_slot(idx - 1, 13.0);
                        center_y + active_h + 9.0 + (diff - 1.0) * (mid_h + 9.0)
                    };
                    let top_fade = ((y - (lyr_top - 4.0)) / 14.0).clamp(0.0, 1.0);
                    let bot_fade = (((lyr_top + lyr_h) - (y + 14.0)) / 16.0).clamp(0.0, 1.0);
                    let alpha = (0.32 + 0.68 * near) * top_fade.min(bot_fade);
                    if alpha <= 0.02 {
                        continue;
                    }
                    let line_txt = if ctx.lyrics.lines[idx].text.is_empty() {
                        "♪"
                    } else {
                        ctx.lyrics.lines[idx].text.as_str()
                    };
                    ctx.surf.draw_text(
                        ctx.gfx,
                        line_txt,
                        lyr_x,
                        y,
                        lyr_w - 4.0,
                        ih + 4.0,
                        fsz,
                        FontWeight::Bold,
                        TextAlign::Left,
                        Color::rgba(255, 255, 255, alpha),
                        true,
                    );
                }
                ctx.surf.pop_clip();
            }
        } else if !ctx.lyrics.plain.is_empty() {
            for (slot, line) in ctx.lyrics.plain.iter().take(3).enumerate() {
                let ly = oy + 38.0 + slot as f32 * 32.0;
                ctx.surf.draw_text(
                    ctx.gfx,
                    line,
                    lyr_x,
                    ly,
                    lyr_w - 4.0,
                    32.0,
                    if slot == 1 { 14.2 } else { 12.6 },
                    FontWeight::Bold,
                    TextAlign::Left,
                    Color::rgba(255, 255, 255, if slot == 1 { 0.98 } else { 0.36 }),
                    true,
                );
            }
        } else {
            ctx.surf.draw_text(
                ctx.gfx,
                ctx.lyrics.error.as_deref().unwrap_or("No lyrics available"),
                lyr_x,
                oy + 76.0,
                lyr_w,
                24.0,
                13.0,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgba(255, 255, 255, 0.42),
                false,
            );
        }
    }
}

// =========================================================================
// Page 2: Pomodoro (1:1 page_1.png)
// =========================================================================

fn draw_pomodoro(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    let (ring_prim, ring_sec) = match ctx.pomo.phase {
        PomoPhase::Focus => (Color::rgb(174, 78, 255), Color::rgb(90, 118, 255)),
        PomoPhase::ShortBreak => (Color::rgb(34, 211, 138), Color::rgb(16, 185, 129)),
        PomoPhase::LongBreak => (Color::rgb(56, 189, 248), Color::rgb(59, 130, 246)),
    };
    draw_open_header(ctx, ox, oy, ox + 408.0, "Pomodoro", "", ring_prim, true, hits);

    // Subtle vertical separator between left timer and right controls (1:1 Nusa Pomodoro)
    ctx.surf.draw_line(
        ox + 190.0,
        oy + 50.0,
        ox + 190.0,
        oy + 144.0,
        0.7,
        Color::rgba(255, 255, 255, 0.10),
    );

    let lx = ox + 44.0;
    let phase_sub = match ctx.pomo.phase {
        PomoPhase::Focus => format!("Focus · {} of 4", ctx.pomo.round),
        PomoPhase::ShortBreak => format!("Break · {} of 4", ctx.pomo.round),
        PomoPhase::LongBreak => "Long break".into(),
    };
    let dur_min = match ctx.pomo.phase {
        PomoPhase::Focus => ctx.settings.focus_min,
        PomoPhase::ShortBreak => ctx.settings.short_break_min,
        PomoPhase::LongBreak => ctx.settings.long_break_min,
    };
    let dur_lbl = format!("{} min", dur_min);
    let state_lbl = if ctx.pomo.running {
        "Running"
    } else if ctx.pomo.remaining < ctx.pomo.total {
        "Paused"
    } else {
        "Ready"
    };

    ctx.surf.draw_text(
        ctx.gfx,
        &phase_sub,
        lx,
        oy + 50.0,
        136.0,
        16.0,
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.54),
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &ctx.pomo.formatted_remaining(),
        lx,
        oy + 65.0,
        136.0,
        36.0,
        31.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        false,
    );
    let dur_w = ctx.gfx.measure_text_width(&dur_lbl, 11.5, FontWeight::SemiBold);
    ctx.surf.draw_text(
        ctx.gfx,
        &dur_lbl,
        lx,
        oy + 106.0,
        dur_w + 4.0,
        16.0,
        11.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        state_lbl,
        lx + dur_w + 7.0,
        oy + 106.0,
        66.0,
        16.0,
        11.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        ring_prim.lerp(Color::rgb(255, 255, 255), 0.16),
        false,
    );

    // Slim horizontal progress track
    let bar_w = 114.0;
    let bar_y = oy + 125.0;
    ctx.surf.fill_round_rect(lx, bar_y, bar_w, 3.6, 1.8, Color::rgba(255, 255, 255, 0.12));
    let p_elapsed = ctx.pomo.progress().clamp(0.0, 1.0);
    if p_elapsed > 0.005 {
        let fw = (bar_w * p_elapsed).max(6.0);
        ctx.surf.fill_round_rect_grad(
            lx,
            bar_y,
            fw,
            3.6,
            1.8,
            lx,
            bar_y,
            lx + fw,
            bar_y,
            &[
                GradStop { pos: 0.0, color: ring_sec },
                GradStop { pos: 1.0, color: ring_prim },
            ],
        );
    }

    // Right column
    let rx = ox + 206.0;
    ctx.surf.draw_text(
        ctx.gfx,
        "This round",
        rx,
        oy + 50.0,
        74.0,
        18.0,
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.54),
        false,
    );

    let start_x = ox + 282.0;
    let start_y = oy + 44.0;
    ctx.surf.fill_round_rect_grad(
        start_x,
        start_y,
        64.0,
        25.0,
        12.5,
        start_x,
        start_y,
        start_x + 64.0,
        start_y + 25.0,
        &[
            GradStop { pos: 0.0, color: ring_sec },
            GradStop { pos: 1.0, color: ring_prim },
        ],
    );
    ctx.surf.draw_text(
        ctx.gfx,
        if ctx.pomo.running {
            "Pause"
        } else if ctx.pomo.remaining < ctx.pomo.total {
            "Resume"
        } else {
            "Start"
        },
        start_x,
        start_y,
        64.0,
        25.0,
        11.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgb(255, 255, 255),
        false,
    );
    hits.push(HitZone {
        x: start_x,
        y: start_y,
        w: 64.0,
        h: 25.0,
        action: PageAction::PomoToggle,
    });

    // Reset button
    let res_cx = ox + 364.0;
    let res_cy = oy + 56.5;
    ctx.surf.fill_circle(res_cx, res_cy, 12.5, Color::rgba(255, 255, 255, 0.09));
    ctx.surf.draw_arc(
        ctx.gfx,
        res_cx,
        res_cy,
        4.8,
        -125.0,
        275.0,
        1.5,
        Color::rgba(255, 255, 255, 0.88),
        true,
    );
    // Tiny counter-clockwise arrow tip on left side of reset arc
    ctx.surf.fill_polygon(
        ctx.gfx,
        &[
            (res_cx - 5.2, res_cy - 3.6),
            (res_cx - 1.8, res_cy - 4.8),
            (res_cx - 2.6, res_cy - 1.3),
        ],
        Color::rgba(255, 255, 255, 0.88),
    );
    hits.push(HitZone {
        x: res_cx - 13.0,
        y: res_cy - 13.0,
        w: 26.0,
        h: 26.0,
        action: PageAction::PomoReset,
    });

    // 5 round segments: 1, 2, 3, 4, Long
    let seg_w = [26.0_f32, 26.0, 26.0, 26.0, 22.0];
    let labels = ["1", "2", "3", "4", "Long"];
    let mut sx = rx;
    let sy = oy + 80.0;
    for i in 0..5 {
        let w = seg_w[i];
        let active = (i < 4 && ctx.pomo.phase == PomoPhase::Focus && ctx.pomo.round as usize == i + 1)
            || (i == 4 && ctx.pomo.phase == PomoPhase::LongBreak);
        let done = (i as u32 + 1) < ctx.pomo.round && i < 4;
        if active || done {
            ctx.surf.fill_round_rect_grad(
                sx,
                sy,
                w,
                4.5,
                2.25,
                sx,
                sy,
                sx + w,
                sy,
                &[
                    GradStop { pos: 0.0, color: ring_sec },
                    GradStop { pos: 1.0, color: ring_prim },
                ],
            );
        } else {
            ctx.surf.fill_round_rect(sx, sy, w, 4.5, 2.25, Color::rgba(255, 255, 255, 0.16));
        }
        ctx.surf.draw_text(
            ctx.gfx,
            labels[i],
            sx - 2.0,
            sy + 8.5,
            w + 4.0,
            14.0,
            9.5,
            if active { FontWeight::Bold } else { FontWeight::Regular },
            TextAlign::Center,
            if active { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.45) },
            false,
        );
        if i < 4 {
            ctx.surf.fill_circle(sx + w + 4.0, sy + 2.25, 1.4, Color::rgba(255, 255, 255, 0.35));
        }
        hits.push(HitZone {
            x: sx - 1.0,
            y: sy - 6.0,
            w: w + 6.0,
            h: 26.0,
            action: if i == 4 { PageAction::PomoSelectPhase(2) } else { PageAction::PomoSkip },
        });
        sx += w + 8.0;
    }

    let round_total_min = ctx.settings.focus_min * 4
        + ctx.settings.short_break_min * 3
        + ctx.settings.long_break_min;
    let sum_lbl = format!(
        "{} h {} min · {} sessions",
        round_total_min / 60,
        round_total_min % 60,
        ctx.pomo.today_sessions.max(4),
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &sum_lbl,
        rx,
        oy + 105.0,
        175.0,
        15.0,
        9.6,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.50),
        false,
    );
    // Clean subtle mode switcher: Focus | Short | Long
    for (pi, (plbl, pidx)) in [("Focus", 0_usize), ("Short", 1), ("Long", 2)].iter().enumerate() {
        let px_b = rx + pi as f32 * 48.0;
        let py_b = oy + 121.0;
        let is_cur = matches!(
            (pidx, ctx.pomo.phase),
            (0, PomoPhase::Focus) | (1, PomoPhase::ShortBreak) | (2, PomoPhase::LongBreak)
        );
        ctx.surf.fill_round_rect(
            px_b,
            py_b,
            44.0,
            15.0,
            7.5,
            if is_cur { ring_sec.with_alpha(0.22) } else { Color::rgba(255, 255, 255, 0.05) },
        );
        ctx.surf.draw_text(
            ctx.gfx,
            plbl,
            px_b,
            py_b,
            44.0,
            15.0,
            8.5,
            if is_cur { FontWeight::SemiBold } else { FontWeight::Regular },
            TextAlign::Center,
            if is_cur { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.45) },
            false,
        );
        hits.push(HitZone {
            x: px_b,
            y: py_b,
            w: 44.0,
            h: 15.0,
            action: PageAction::PomoSelectPhase(*pidx),
        });
    }
}

// =========================================================================
// Page 3: Water Reminder (1:1 page_2.png)
// =========================================================================

fn draw_water(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    let sky = Color::rgb(77, 189, 255);
    let blue = Color::rgb(10, 132, 255);

    if ctx.water_settings_mode {
        // 1:1 Nusa In-Notch Water Settings Sub-View (< Settings)
        let bx = ox + 52.0;
        let by_c = oy + 26.5;
        ctx.surf.fill_circle(bx, by_c, 10.5, Color::rgba(255, 255, 255, 0.10));
        ctx.surf.draw_polyline(
            ctx.gfx,
            &[(bx + 2.2, by_c - 3.6), (bx - 2.0, by_c), (bx + 2.2, by_c + 3.6)],
            1.6,
            Color::rgba(255, 255, 255, 0.90),
            false,
            true,
        );
        hits.push(HitZone {
            x: bx - 13.0,
            y: by_c - 13.0,
            w: 26.0,
            h: 26.0,
            action: PageAction::WaterToggleSettings,
        });
        ctx.surf.draw_text(
            ctx.gfx,
            "Settings",
            ox + 70.0,
            oy + 15.0,
            120.0,
            24.0,
            15.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        draw_open_header_right(ctx, oy, ox + 408.0, true, hits);

        let draw_step_btn = |hits: &mut Vec<HitZone>, cx: f32, cy: f32, plus: bool, act: PageAction| {
            ctx.surf.fill_circle(cx, cy, 9.5, Color::rgba(255, 255, 255, 0.10));
            ctx.surf.draw_line(cx - 3.6, cy, cx + 3.6, cy, 1.5, Color::rgba(255, 255, 255, 0.88));
            if plus {
                ctx.surf.draw_line(cx, cy - 3.6, cx, cy + 3.6, 1.5, Color::rgba(255, 255, 255, 0.88));
            }
            hits.push(HitZone { x: cx - 11.0, y: cy - 11.0, w: 22.0, h: 22.0, action: act });
        };

        // Row 1: Bottle
        let r1y = oy + 58.0;
        ctx.surf.draw_text(
            ctx.gfx,
            "Bottle",
            ox + 44.0,
            r1y - 9.0,
            46.0,
            18.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.90),
            false,
        );
        draw_step_btn(hits, ox + 100.0, r1y, false, PageAction::WaterStepBottle(-100));
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{} ml", ctx.water.bottle_ml),
            ox + 111.0,
            r1y - 9.0,
            52.0,
            18.0,
            11.5,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        draw_step_btn(hits, ox + 174.0, r1y, true, PageAction::WaterStepBottle(100));
        let per_sip = (ctx.water.bottle_ml / 24).max(15);
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{} ml each · 24/bottle", per_sip),
            ox + 191.0,
            r1y - 8.0,
            106.0,
            16.0,
            9.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.48),
            false,
        );

        // Row 2: Goal (all 4 options unlocked!)
        let r2y = oy + 88.0;
        ctx.surf.draw_text(
            ctx.gfx,
            "Goal",
            ox + 44.0,
            r2y - 9.0,
            44.0,
            18.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.90),
            false,
        );
        for (gi, (glbl, gml)) in [("1.5 L", 1500), ("2.0 L", 2000), ("2.5 L", 2500), ("3.0 L", 3000)].iter().enumerate() {
            let gx = ox + 90.0 + gi as f32 * 51.0;
            let gy = r2y - 10.5;
            let sel = ctx.water.goal_ml == *gml;
            if sel {
                ctx.surf.fill_round_rect_grad(
                    gx,
                    gy,
                    46.0,
                    21.0,
                    10.5,
                    gx,
                    gy,
                    gx + 46.0,
                    gy + 21.0,
                    &[GradStop { pos: 0.0, color: sky }, GradStop { pos: 1.0, color: blue }],
                );
            } else {
                ctx.surf.fill_round_rect(gx, gy, 46.0, 21.0, 10.5, Color::rgba(255, 255, 255, 0.07));
            }
            ctx.surf.draw_text(
                ctx.gfx,
                glbl,
                gx,
                gy,
                46.0,
                21.0,
                10.2,
                if sel { FontWeight::Bold } else { FontWeight::Medium },
                TextAlign::Center,
                Color::rgba(255, 255, 255, if sel { 1.0 } else { 0.64 }),
                false,
            );
            hits.push(HitZone {
                x: gx,
                y: gy,
                w: 46.0,
                h: 21.0,
                action: PageAction::WaterSetGoal(*gml),
            });
        }

        // Row 3: Hours
        let r3y = oy + 120.0;
        ctx.surf.draw_text(
            ctx.gfx,
            "Hours",
            ox + 44.0,
            r3y - 9.0,
            46.0,
            18.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.90),
            false,
        );
        draw_step_btn(hits, ox + 100.0, r3y, false, PageAction::WaterStepHours(-60, 0));
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{:02}:00", ctx.water.start_min / 60),
            ox + 111.0,
            r3y - 9.0,
            38.0,
            18.0,
            11.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        draw_step_btn(hits, ox + 160.0, r3y, true, PageAction::WaterStepHours(60, 0));
        ctx.surf.draw_text(
            ctx.gfx,
            "to",
            ox + 171.0,
            r3y - 8.0,
            16.0,
            16.0,
            9.5,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.50),
            false,
        );
        draw_step_btn(hits, ox + 198.0, r3y, false, PageAction::WaterStepHours(0, -60));
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{:02}:00", ctx.water.end_min / 60),
            ox + 209.0,
            r3y - 9.0,
            38.0,
            18.0,
            11.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        draw_step_btn(hits, ox + 258.0, r3y, true, PageAction::WaterStepHours(0, 60));

        // Right Stat Summary Box (reminders & refills) + Reset pill
        let scx = ox + 302.0;
        let scy = oy + 50.0;
        ctx.surf.fill_round_rect(scx, scy, 78.0, 58.0, 11.0, Color::rgba(14, 38, 66, 0.56));
        ctx.surf.stroke_round_rect(scx, scy, 78.0, 58.0, 11.0, 0.7, sky.with_alpha(0.18));
        let win_mins = (ctx.water.end_min - ctx.water.start_min).max(60);
        let reminders = (win_mins / 24).max(1) * 3 / 2;
        let refills = ((ctx.water.goal_ml + ctx.water.bottle_ml - 1) / ctx.water.bottle_ml.max(1)).max(1);
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{}", reminders),
            scx,
            scy + 5.0,
            78.0,
            18.0,
            14.5,
            FontWeight::Bold,
            TextAlign::Center,
            sky,
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            "reminders",
            scx,
            scy + 21.0,
            78.0,
            12.0,
            8.5,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.48),
            false,
        );
        ctx.surf.draw_line(scx + 14.0, scy + 35.0, scx + 64.0, scy + 35.0, 0.6, Color::rgba(255, 255, 255, 0.12));
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{}  refills", refills),
            scx,
            scy + 39.0,
            78.0,
            14.0,
            9.5,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.80),
            false,
        );

        let ry_btn = oy + 115.0;
        ctx.surf.fill_round_rect(scx, ry_btn, 78.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.06));
        ctx.surf.stroke_round_rect(scx, ry_btn, 78.0, 22.0, 11.0, 0.7, Color::rgba(255, 255, 255, 0.09));
        ctx.surf.draw_text(
            ctx.gfx,
            "Reset",
            scx,
            ry_btn,
            78.0,
            22.0,
            10.2,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.72),
            false,
        );
        hits.push(HitZone {
            x: scx,
            y: ry_btn,
            w: 78.0,
            h: 22.0,
            action: PageAction::WaterResetToday,
        });
        return;
    }

    draw_open_header(ctx, ox, oy, ox + 408.0, "Water ", "Reminder", sky, true, hits);

    let lx = ox + 44.0;
    let cur_l = format!("{:.1}", ctx.water.taken_ml as f32 / 1000.0);
    let goal_l = format!("/ {:.1} L", ctx.water.goal_ml as f32 / 1000.0);
    ctx.surf.draw_text(
        ctx.gfx,
        &cur_l,
        lx,
        oy + 52.0,
        64.0,
        38.0,
        30.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &goal_l,
        lx + 46.0,
        oy + 66.0,
        62.0,
        20.0,
        13.0,
        FontWeight::Medium,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.50),
        false,
    );

    // Blue toggle pill for water reminders
    let tog_x = ox + 150.0;
    let tog_y = oy + 58.0;
    let tog_on = ctx.water.enabled;
    ctx.surf.fill_round_rect(
        tog_x,
        tog_y,
        36.0,
        20.0,
        10.0,
        if tog_on { Color::rgb(10, 132, 255) } else { Color::rgba(255, 255, 255, 0.16) },
    );
    let knob_x = if tog_on { tog_x + 26.0 } else { tog_x + 10.0 };
    ctx.surf.fill_circle(knob_x, tog_y + 10.0, 8.0, Color::rgb(255, 255, 255));
    hits.push(HitZone {
        x: tog_x - 4.0,
        y: tog_y - 4.0,
        w: 44.0,
        h: 28.0,
        action: PageAction::WaterToggleEnabled,
    });

    let pct = (ctx.water.progress() * 100.0).round() as i32;
    ctx.surf.draw_text(
        ctx.gfx,
        "Today ·",
        lx,
        oy + 90.0,
        42.0,
        16.0,
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.50),
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &format!("{}%", pct),
        lx + 40.0,
        oy + 90.0,
        32.0,
        16.0,
        10.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        sky,
        false,
    );
    let st = unsafe { GetLocalTime() };
    let next_m = ((st.wHour as i32 * 60 + st.wMinute as i32 - ctx.water.start_min) / 90 + 1) * 90 + ctx.water.start_min;
    let next_m = next_m.clamp(ctx.water.start_min, ctx.water.end_min);
    ctx.surf.draw_text(
        ctx.gfx,
        &format!("· Next {:02}:{:02}", next_m / 60, next_m % 60),
        lx + 68.0,
        oy + 90.0,
        82.0,
        16.0,
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.50),
        false,
    );

    // Thin cyan slider progress bar
    let bar_w = 142.0;
    let bar_y = oy + 107.0;
    ctx.surf.fill_round_rect(lx, bar_y, bar_w, 3.6, 1.8, Color::rgba(255, 255, 255, 0.14));
    ctx.surf.fill_round_rect(
        lx,
        bar_y,
        (bar_w * ctx.water.progress()).max(5.0),
        3.6,
        1.8,
        sky,
    );

    // Bottom action pills: Drink & Refill/Settings (clear above bottom hover dock)
    let by = oy + 117.0;
    ctx.surf.fill_round_rect(lx, by, 68.0, 24.0, 12.0, Color::rgb(12, 72, 128));
    draw_water_drop(ctx.surf, ctx.gfx, lx + 16.0, by + 12.0, 5.0, sky);
    ctx.surf.draw_text(
        ctx.gfx,
        "Drink",
        lx + 22.0,
        by,
        42.0,
        24.0,
        11.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgb(255, 255, 255),
        false,
    );
    hits.push(HitZone {
        x: lx,
        y: by,
        w: 68.0,
        h: 24.0,
        action: PageAction::WaterDrink(250),
    });

    ctx.surf.fill_round_rect(lx + 74.0, by, 72.0, 24.0, 12.0, Color::rgba(255, 255, 255, 0.10));
    ctx.surf.draw_line(lx + 84.0, by + 9.5, lx + 96.0, by + 9.5, 1.2, Color::rgba(255, 255, 255, 0.8));
    ctx.surf.draw_line(lx + 84.0, by + 14.5, lx + 96.0, by + 14.5, 1.2, Color::rgba(255, 255, 255, 0.8));
    ctx.surf.draw_text(
        ctx.gfx,
        "Settings",
        lx + 96.0,
        by,
        46.0,
        24.0,
        10.5,
        FontWeight::Medium,
        TextAlign::Center,
        Color::rgba(255, 255, 255, 0.85),
        false,
    );
    hits.push(HitZone {
        x: lx + 74.0,
        y: by,
        w: 72.0,
        h: 24.0,
        action: PageAction::WaterToggleSettings,
    });

    // Vertical divider
    ctx.surf.draw_line(
        ox + 206.0,
        oy + 50.0,
        ox + 206.0,
        oy + 140.0,
        0.7,
        Color::rgba(255, 255, 255, 0.12),
    );

    // Right view switcher dots (Arc vs Hourly chart)
    let dot_x = ox + 344.0;
    let dot_y = oy + 54.0;
    ctx.surf.fill_circle(
        dot_x,
        dot_y,
        2.2,
        Color::rgba(255, 255, 255, if !ctx.water_chart_mode { 0.9 } else { 0.3 }),
    );
    ctx.surf.fill_circle(
        dot_x + 8.0,
        dot_y,
        2.2,
        Color::rgba(255, 255, 255, if ctx.water_chart_mode { 0.9 } else { 0.3 }),
    );
    hits.push(HitZone {
        x: dot_x - 8.0,
        y: dot_y - 8.0,
        w: 24.0,
        h: 16.0,
        action: PageAction::WaterToggleChart,
    });

    if !ctx.water_chart_mode {
        let rcx = ox + 292.0;
        let rcy = oy + 96.0;
        draw_glowing_status_ring(
            ctx.surf,
            ctx.gfx,
            rcx,
            rcy,
            32.5,
            5.2,
            ctx.water.progress().max(0.03),
            sky,
            Color::rgb(10, 132, 255),
            ctx.anim_time,
            ctx.water.taken_ml > 0,
            1.10,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{}", pct),
            rcx - 24.0,
            rcy - 20.0,
            48.0,
            26.0,
            20.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        draw_water_drop(ctx.surf, ctx.gfx, rcx - 6.0, rcy + 14.0, 4.0, sky);
        ctx.surf.draw_text(
            ctx.gfx,
            "%",
            rcx - 1.0,
            rcy + 7.0,
            16.0,
            14.0,
            10.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.75),
            false,
        );
        hits.push(HitZone {
            x: rcx - 36.0,
            y: rcy - 36.0,
            w: 72.0,
            h: 72.0,
            action: PageAction::WaterRefill,
        });
    } else {
        // Hourly hydration bars
        let bx0 = ox + 224.0;
        let by_base = oy + 123.0;
        let max_ml = (*ctx.water.hours.iter().max().unwrap_or(&250)).max(250) as f32;
        for h in 0..16 {
            let ml = ctx.water.hours[h + 6];
            let bar_h = if ml > 0 { ((ml as f32 / max_ml) * 44.0).max(5.0) } else { 3.0 };
            let col = if ml > 0 { sky } else { Color::rgba(255, 255, 255, 0.14) };
            ctx.surf.fill_round_rect(
                bx0 + h as f32 * 8.5,
                by_base - bar_h,
                5.0,
                bar_h,
                2.5,
                col,
            );
        }
        ctx.surf.draw_text(
            ctx.gfx,
            "06:00 — 21:00",
            bx0,
            by_base + 4.0,
            136.0,
            14.0,
            9.0,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
    }
}

// =========================================================================
// Page 4: Shelf & Clipboard (1:1 page_3.png)
// =========================================================================

fn draw_shelf(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    draw_open_header(ctx, ox, oy, ox + 408.0, "Shelf", "", Color::rgb(255, 255, 255), true, hits);

    // Compact Files / Clipboard toggle chips beside title
    let chip_y = oy + 17.5;
    let f_act = ctx.shelf_tab == 0;
    ctx.surf.fill_round_rect(
        ox + 88.0,
        chip_y,
        42.0,
        18.0,
        9.0,
        if f_act { Color::rgba(255, 255, 255, 0.18) } else { Color::rgba(255, 255, 255, 0.05) },
    );
    ctx.surf.draw_text(
        ctx.gfx,
        "Files",
        ox + 88.0,
        chip_y,
        42.0,
        18.0,
        9.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        if f_act { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.5) },
        false,
    );
    hits.push(HitZone { x: ox + 88.0, y: chip_y, w: 42.0, h: 18.0, action: PageAction::ShelfTab(0) });

    let c_act = ctx.shelf_tab == 1;
    ctx.surf.fill_round_rect(
        ox + 134.0,
        chip_y,
        58.0,
        18.0,
        9.0,
        if c_act { Color::rgba(255, 255, 255, 0.18) } else { Color::rgba(255, 255, 255, 0.05) },
    );
    ctx.surf.draw_text(
        ctx.gfx,
        "Clipboard",
        ox + 134.0,
        chip_y,
        58.0,
        18.0,
        9.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        if c_act { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.5) },
        false,
    );
    hits.push(HitZone { x: ox + 134.0, y: chip_y, w: 58.0, h: 18.0, action: PageAction::ShelfTab(1) });

    let box_x = ox + 40.0;
    let box_y = oy + 44.0;
    let box_w = 340.0;
    let box_h = 92.0;

    if ctx.shelf_tab == 0 {
        if ctx.shelf.items.is_empty() {
            ctx.surf.fill_round_rect(box_x, box_y, box_w, box_h, 18.0, Color::rgba(255, 255, 255, 0.02));
            ctx.surf.stroke_round_rect_dashed(
                ctx.gfx,
                box_x,
                box_y,
                box_w,
                box_h,
                18.0,
                1.2,
                Color::rgba(255, 255, 255, 0.18),
                5.0,
                4.0,
            );
            // Nusa two-tone rounded inbox tray + downward arrow icon
            let icx = ox + 210.0;
            let icy = box_y + 28.0;
            ctx.surf.draw_shelf_tray_icon(ctx.gfx, icx, icy);
            ctx.surf.draw_text(
                ctx.gfx,
                "Drop files here",
                box_x,
                box_y + 47.0,
                box_w,
                22.0,
                13.0,
                FontWeight::Medium,
                TextAlign::Center,
                Color::rgb(255, 255, 255),
                false,
            );
            ctx.surf.draw_text(
                ctx.gfx,
                "Drag out anytime · click to open or copy",
                box_x,
                box_y + 67.0,
                box_w,
                16.0,
                10.0,
                FontWeight::Regular,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.42),
                false,
            );
        } else {
            // File rows + Clear button (tucked after Clipboard tab so header clock/ring stay clear)
            ctx.surf.fill_round_rect(ox + 198.0, chip_y, 44.0, 18.0, 9.0, Color::rgba(255, 255, 255, 0.08));
            ctx.surf.draw_text(
                ctx.gfx,
                "Clear",
                ox + 198.0,
                chip_y,
                44.0,
                18.0,
                9.5,
                FontWeight::Medium,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.8),
                false,
            );
            hits.push(HitZone { x: ox + 198.0, y: chip_y, w: 44.0, h: 18.0, action: PageAction::ShelfClear });

            for (i, it) in ctx.shelf.items.iter().take(4).enumerate() {
                let ry = box_y + i as f32 * 23.5;
                ctx.surf.fill_round_rect(box_x, ry, box_w, 20.5, 8.0, Color::rgba(255, 255, 255, 0.06));
                let tag = if it.is_dir { "📁 " } else { "📄 " };
                ctx.surf.draw_text(
                    ctx.gfx,
                    &format!("{}{}", tag, it.name),
                    box_x + 10.0,
                    ry,
                    box_w - 34.0,
                    20.5,
                    11.0,
                    FontWeight::Medium,
                    TextAlign::Left,
                    Color::rgb(240, 244, 250),
                    false,
                );
                hits.push(HitZone {
                    x: box_x,
                    y: ry,
                    w: box_w - 24.0,
                    h: 20.5,
                    action: PageAction::ShelfOpen(i),
                });
                ctx.surf.draw_text(
                    ctx.gfx,
                    "×",
                    box_x + box_w - 22.0,
                    ry,
                    20.0,
                    20.5,
                    12.0,
                    FontWeight::Bold,
                    TextAlign::Center,
                    Color::rgba(255, 255, 255, 0.45),
                    false,
                );
                hits.push(HitZone {
                    x: box_x + box_w - 22.0,
                    y: ry,
                    w: 20.0,
                    h: 20.5,
                    action: PageAction::ShelfRemove(i),
                });
            }
        }
    } else if ctx.clip.entries.is_empty() {
        ctx.surf.fill_round_rect(box_x, box_y, box_w, box_h, 16.0, Color::rgba(255, 255, 255, 0.025));
        ctx.surf.draw_text(
            ctx.gfx,
            "Clipboard history is empty",
            box_x,
            box_y + 38.0,
            box_w,
            24.0,
            13.0,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.55),
            false,
        );
    } else {
        ctx.surf.fill_round_rect(ox + 198.0, chip_y, 44.0, 18.0, 9.0, Color::rgba(255, 255, 255, 0.08));
        ctx.surf.draw_text(
            ctx.gfx,
            "Clear",
            ox + 198.0,
            chip_y,
            44.0,
            18.0,
            9.5,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.8),
            false,
        );
        hits.push(HitZone { x: ox + 198.0, y: chip_y, w: 44.0, h: 18.0, action: PageAction::ClipClear });

        for (i, c) in ctx.clip.entries.iter().take(4).enumerate() {
            let ry = box_y + i as f32 * 23.5;
            ctx.surf.fill_round_rect(box_x, ry, box_w, 20.5, 8.0, Color::rgba(255, 255, 255, 0.06));
            let one_line: String = c.text.replace(['\r', '\n'], " ").chars().take(48).collect();
            ctx.surf.draw_text(
                ctx.gfx,
                &one_line,
                box_x + 10.0,
                ry,
                box_w - 36.0,
                20.5,
                11.0,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgb(236, 240, 248),
                false,
            );
            hits.push(HitZone {
                x: box_x,
                y: ry,
                w: box_w - 24.0,
                h: 20.5,
                action: PageAction::ClipCopy(i),
            });
            ctx.surf.draw_text(
                ctx.gfx,
                if c.pinned { "★" } else { "☆" },
                box_x + box_w - 24.0,
                ry,
                20.0,
                20.5,
                11.0,
                FontWeight::Bold,
                TextAlign::Center,
                if c.pinned { Color::rgb(255, 214, 10) } else { Color::rgba(255, 255, 255, 0.45) },
                false,
            );
            hits.push(HitZone {
                x: box_x + box_w - 24.0,
                y: ry,
                w: 20.0,
                h: 20.5,
                action: PageAction::ClipPin(i),
            });
        }
    }
}

fn gfx_ref<'a>(ctx: &'a PageRenderCtx<'a>) -> &'a GfxContext {
    ctx.gfx
}

// =========================================================================
// Page 5: TodoList & Expandable Month/Week Calendar (1:1 page_4 & pro_index)
// =========================================================================

fn draw_todo(
    ctx: &PageRenderCtx,
    cx: f32,
    oy: f32,
    _bw: f32,
    _bh: f32,
    hits: &mut Vec<HitZone>,
) {
    let green = Color::rgb(48, 199, 89);
    let ox = if ctx.cal_open { cx - 322.0 } else { cx - 210.0 };
    let left_x = if ctx.cal_open { ox + 24.0 } else { ox + 44.0 };
    let cal_cx = left_x + 80.0;
    let cal_cy = if ctx.cal_open { oy + 80.45 } else { oy + 71.0 };

    if ctx.cal_open {
        // Header left + clock center + Week/Month switch top right (644x199)
        ctx.surf.draw_text(
            ctx.gfx,
            "Todo",
            left_x,
            oy + 15.0,
            40.0,
            24.0,
            15.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            "List",
            left_x + 36.5,
            oy + 15.0,
            40.0,
            24.0,
            15.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            green,
            false,
        );
        if ctx.settings.show_clock {
            let st = unsafe { GetLocalTime() };
            let clk = format!("{:02}:{:02}", st.wHour, st.wMinute);
            ctx.surf.draw_text(
                ctx.gfx,
                &clk,
                ox + 286.0,
                oy + 15.0,
                48.0,
                24.0,
                14.0,
                FontWeight::Bold,
                TextAlign::Right,
                Color::rgb(255, 255, 255),
                false,
            );
        }
        let is_playing = ctx.media.active && ctx.media.playing;
        if is_playing {
            draw_eq_bars(ctx.surf, ox + 350.0, oy + 27.0, true, ctx.anim_time, 1.0);
        } else if ctx.settings.status_ring != StatusRingMode::Off {
            draw_active_status_ring(
                ctx.surf,
                ctx.gfx,
                ctx.settings,
                ctx.pomo,
                ctx.water,
                ctx.todo,
                ox + 350.0,
                oy + 27.0,
                8.0,
                2.3,
                ctx.anim_time,
                1.0,
            );
        } else {
            draw_eq_bars(ctx.surf, ox + 350.0, oy + 27.0, false, ctx.anim_time, 1.0);
        }
        hits.push(HitZone {
            x: ox + 300.0,
            y: oy + 10.0,
            w: 66.0,
            h: 32.0,
            action: PageAction::OpenSettings,
        });
    } else {
        draw_open_header(ctx, ox, oy, ox + 408.0, "Todo", "List", green, true, hits);
    }

    let today_tasks = ctx.todo.today_tasks();
    let done = today_tasks.iter().filter(|t| t.done).count();
    let total = today_tasks.len();
    let count_y = if ctx.cal_open { oy + 54.0 } else { oy + 46.0 };

    ctx.surf.draw_text(
        ctx.gfx,
        &format!("{}/{}", done, total),
        left_x,
        count_y,
        74.0,
        44.0,
        34.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        false,
    );

    // Circular Calendar Toggle Button with blue dot badge
    ctx.surf.fill_circle(
        cal_cx,
        cal_cy,
        14.0,
        if ctx.cal_open { Color::rgb(15, 43, 23) } else { Color::rgba(255, 255, 255, 0.09) },
    );
    draw_calendar_glyph(
        ctx.surf,
        cal_cx,
        cal_cy,
        if ctx.cal_open { green } else { Color::rgba(255, 255, 255, 0.78) },
    );
    ctx.surf.fill_circle(cal_cx + 9.5, cal_cy - 9.5, 3.2, Color::rgb(10, 133, 255));
    hits.push(HitZone {
        x: cal_cx - 15.0,
        y: cal_cy - 15.0,
        w: 30.0,
        h: 30.0,
        action: PageAction::TodoToggleCalOpen,
    });

    let sub_y = if ctx.cal_open { oy + 104.0 } else { oy + 96.0 };
    ctx.surf.draw_text(
        ctx.gfx,
        "Task Done Today",
        left_x,
        sub_y,
        118.0,
        16.0,
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.58),
        false,
    );

    let btn_y = if ctx.cal_open { oy + 143.0 } else { oy + 120.0 };
    // Always show crisp "+ Add Task" and "Edit Task" pills on the left (`6189c4a7.png`)
    let b1_w = 72.0;
    ctx.surf.fill_round_rect(
        left_x,
        btn_y,
        b1_w,
        28.0,
        14.0,
        if ctx.todo_input_mode { Color::rgba(48, 199, 89, 0.25) } else { theme_pill(ctx) },
    );
    ctx.surf.fill_circle(left_x + 14.0, btn_y + 14.0, 6.2, if ctx.todo_input_mode { green } else { Color::rgb(255, 255, 255) });
    ctx.surf.draw_line(left_x + 11.2, btn_y + 14.0, left_x + 16.8, btn_y + 14.0, 1.5, Color::rgb(5, 15, 8));
    ctx.surf.draw_line(left_x + 14.0, btn_y + 11.2, left_x + 14.0, btn_y + 16.8, 1.5, Color::rgb(5, 15, 8));
    ctx.surf.draw_text(
        ctx.gfx,
        "Add Task",
        left_x + 23.0,
        btn_y,
        46.0,
        28.0,
        9.8,
        FontWeight::Medium,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.88),
        false,
    );
    hits.push(HitZone {
        x: left_x,
        y: btn_y,
        w: b1_w,
        h: 28.0,
        action: PageAction::TodoAddPrompt,
    });

    let b2_x = left_x + 76.0;
    let b2_w = 74.0;
    ctx.surf.fill_round_rect(
        b2_x,
        btn_y,
        b2_w,
        28.0,
        14.0,
        if ctx.todo_edit_mode { Color::rgba(48, 199, 89, 0.25) } else { theme_pill(ctx) },
    );
    ctx.surf.draw_line(b2_x + 10.5, btn_y + 17.0, b2_x + 16.5, btn_y + 11.0, 2.2, Color::rgb(255, 255, 255));
    ctx.surf.draw_line(b2_x + 9.0, btn_y + 20.5, b2_x + 19.0, btn_y + 20.5, 1.2, Color::rgb(255, 255, 255));
    ctx.surf.draw_text(
        ctx.gfx,
        if ctx.todo_edit_mode { "Done" } else { "Edit Task" },
        b2_x + 23.0,
        btn_y,
        48.0,
        28.0,
        9.8,
        FontWeight::Medium,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.86),
        false,
    );
    hits.push(HitZone {
        x: b2_x,
        y: btn_y,
        w: b2_w,
        h: 28.0,
        action: PageAction::TodoToggleEdit,
    });

    // Middle/Right Task Card (or Inline Add Task form matching `6189c4a7.png`)
    let card_x = if ctx.cal_open { ox + 180.0 } else { ox + 200.0 };
    let card_y = oy + 54.0;
    let card_w = if ctx.cal_open { 180.0 } else { 174.0 };
    let card_h = if ctx.cal_open { 119.0 } else { 96.0 };
    ctx.surf.fill_round_rect(card_x, card_y, card_w, card_h, 18.0, theme_card(ctx));
    ctx.surf.stroke_round_rect(card_x, card_y, card_w, card_h, 18.0, 0.7, Color::rgba(255, 255, 255, 0.08));

    if ctx.todo_input_mode {
        // Input box with glowing green dot + title text
        let ix = card_x + 8.0;
        let iy = card_y + 7.0;
        let iw = card_w - 16.0;
        ctx.surf.fill_round_rect(ix, iy, iw, 26.0, 9.0, Color::rgba(0, 0, 0, 0.45));
        ctx.surf.stroke_round_rect(ix, iy, iw, 26.0, 9.0, 0.85, Color::rgba(255, 255, 255, 0.55));
        ctx.surf.fill_circle(ix + 11.0, iy + 13.0, 4.0, green);
        let disp = if ctx.todo_input_buf.is_empty() {
            "Task title"
        } else {
            ctx.todo_input_buf
        };
        ctx.surf.draw_text(
            ctx.gfx,
            disp,
            ix + 21.0,
            iy,
            iw - 28.0,
            26.0,
            10.8,
            FontWeight::Medium,
            TextAlign::Left,
            if ctx.todo_input_buf.is_empty() { Color::rgba(255, 255, 255, 0.36) } else { Color::rgb(255, 255, 255) },
            false,
        );

        // Second row: clock + Daily pill
        let dy_r = card_y + 39.0;
        ctx.surf.stroke_circle(ix + 8.0, dy_r + 10.0, 4.8, 1.15, Color::rgba(255, 255, 255, 0.75));
        ctx.surf.draw_line(ix + 8.0, dy_r + 10.0, ix + 8.0, dy_r + 7.2, 1.1, Color::rgba(255, 255, 255, 0.75));
        ctx.surf.draw_line(ix + 8.0, dy_r + 10.0, ix + 10.5, dy_r + 11.2, 1.1, Color::rgba(255, 255, 255, 0.75));
        ctx.surf.draw_text(
            ctx.gfx,
            if ctx.todo_new_daily { "Repeats daily" } else { "Today only" },
            ix + 18.0,
            dy_r + 1.0,
            88.0,
            18.0,
            9.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
        let dpx = card_x + card_w - 48.0;
        ctx.surf.fill_round_rect(
            dpx,
            dy_r + 1.0,
            40.0,
            18.0,
            9.0,
            if ctx.todo_new_daily { green.with_alpha(0.28) } else { Color::rgba(255, 255, 255, 0.10) },
        );
        ctx.surf.draw_text(
            ctx.gfx,
            "Daily",
            dpx,
            dy_r + 1.0,
            40.0,
            18.0,
            9.2,
            if ctx.todo_new_daily { FontWeight::SemiBold } else { FontWeight::Regular },
            TextAlign::Center,
            if ctx.todo_new_daily { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.65) },
            false,
        );
        hits.push(HitZone {
            x: dpx,
            y: dy_r,
            w: 40.0,
            h: 20.0,
            action: PageAction::TodoToggleDaily,
        });

        // Bottom row: Cancel & Save pills
        let by_r = card_y + card_h - 28.0;
        let btn_w = (card_w - 22.0) * 0.5;
        ctx.surf.fill_round_rect(ix, by_r, btn_w, 22.0, 11.0, Color::rgba(255, 255, 255, 0.09));
        ctx.surf.draw_text(
            ctx.gfx,
            "Cancel",
            ix,
            by_r,
            btn_w,
            22.0,
            10.2,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        hits.push(HitZone { x: ix, y: by_r, w: btn_w, h: 22.0, action: PageAction::TodoCancelNew });

        let sx_r = ix + btn_w + 6.0;
        ctx.surf.fill_round_rect(sx_r, by_r, btn_w, 22.0, 11.0, green);
        ctx.surf.draw_text(
            ctx.gfx,
            "Save",
            sx_r,
            by_r,
            btn_w,
            22.0,
            10.2,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(12, 16, 12),
            false,
        );
        hits.push(HitZone { x: sx_r, y: by_r, w: btn_w, h: 22.0, action: PageAction::TodoSaveNew });
        return;
    }

    let today_str = today_yyyy_mm_dd();
    let cal_events = ctx.gcal.events_for_date(&today_str);

    if today_tasks.is_empty() && cal_events.is_empty() {
        let b_cx = card_x + card_w * 0.5;
        let b_cy = card_y + card_h * 0.39;
        ctx.surf.fill_round_rect(b_cx - 16.0, b_cy - 14.0, 32.0, 28.0, 8.0, Color::rgba(255, 255, 255, 0.14));
        for row in [-4.0_f32, 4.0] {
            ctx.surf.draw_polyline(
                ctx.gfx,
                &[(b_cx - 8.5, b_cy + row), (b_cx - 6.0, b_cy + row + 2.5), (b_cx - 2.5, b_cy + row - 2.5)],
                1.4,
                Color::rgba(255, 255, 255, 0.5),
                false,
                true,
            );
            ctx.surf.draw_line(b_cx + 1.0, b_cy + row, b_cx + 10.0, b_cy + row, 1.8, Color::rgba(255, 255, 255, 0.5));
        }
        ctx.surf.draw_text(
            ctx.gfx,
            "No tasks.",
            card_x,
            b_cy + 18.0,
            card_w,
            18.0,
            11.5,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.36),
            false,
        );
    } else {
        let max_rows = if ctx.cal_open { 4 } else { 3 };
        let mut row_idx = 0usize;
        for (i, t) in today_tasks.iter().take(max_rows).enumerate() {
            let ry = card_y + 6.0 + i as f32 * 28.0;
            if i == 0 {
                ctx.surf.fill_round_rect(card_x + 4.0, ry, card_w - 8.0, 26.0, 10.0, Color::rgb(18, 43, 23));
            }
            let c_cx = card_x + 17.0;
            let c_cy = ry + 13.0;
            if t.done {
                ctx.surf.fill_circle(c_cx, c_cy, 7.2, Color::rgb(10, 133, 255));
                ctx.surf.draw_polyline(
                    ctx.gfx,
                    &[(c_cx - 3.0, c_cy + 0.2), (c_cx - 0.8, c_cy + 2.4), (c_cx + 3.2, c_cy - 2.4)],
                    1.6,
                    Color::rgb(255, 255, 255),
                    false,
                    true,
                );
            } else {
                ctx.surf.stroke_circle(
                    c_cx,
                    c_cy,
                    6.8,
                    1.4,
                    if i == 1 { Color::rgb(255, 158, 10) } else { Color::rgb(158, 158, 158) },
                );
            }
            let has_time = !t.time.is_empty();
            ctx.surf.draw_text_styled(
                ctx.gfx,
                &t.title,
                card_x + 29.0,
                ry + if has_time { 2.0 } else { 4.0 },
                card_w - 50.0,
                16.0,
                11.5,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgba(255, 255, 255, if t.done { 0.72 } else { 0.96 }),
                false,
                t.done,
            );
            if has_time {
                ctx.surf.draw_text(
                    ctx.gfx,
                    &t.time,
                    card_x + 29.0,
                    ry + 15.0,
                    card_w - 50.0,
                    12.0,
                    9.5,
                    FontWeight::Regular,
                    TextAlign::Left,
                    Color::rgb(158, 158, 158),
                    false,
                );
            }
            hits.push(HitZone {
                x: card_x + 4.0,
                y: ry,
                w: card_w - if ctx.todo_edit_mode { 28.0 } else { 8.0 },
                h: 26.0,
                action: PageAction::TodoToggle(t.id),
            });
            if ctx.todo_edit_mode {
                ctx.surf.draw_text(
                    ctx.gfx,
                    "×",
                    card_x + card_w - 22.0,
                    ry,
                    18.0,
                    26.0,
                    12.0,
                    FontWeight::Bold,
                    TextAlign::Center,
                    Color::rgb(255, 69, 59),
                    false,
                );
                hits.push(HitZone {
                    x: card_x + card_w - 24.0,
                    y: ry,
                    w: 20.0,
                    h: 26.0,
                    action: PageAction::TodoDelete(t.id),
                });
            }
            row_idx += 1;
        }
        // Remaining space shows synced Google Calendar events
        for ev in cal_events.iter().take(max_rows.saturating_sub(row_idx)) {
            let ry = card_y + 6.0 + row_idx as f32 * 28.0;
            ctx.surf.fill_circle(card_x + 17.0, ry + 13.0, 4.0, Color::rgb(10, 133, 255));
            ctx.surf.draw_text(
                ctx.gfx,
                &ev.summary,
                card_x + 29.0,
                ry + 2.0,
                card_w - 36.0,
                16.0,
                11.5,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgb(235, 244, 255),
                false,
            );
            ctx.surf.draw_text(
                ctx.gfx,
                &ev.time_label,
                card_x + 29.0,
                ry + 15.0,
                card_w - 36.0,
                12.0,
                9.5,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgb(10, 133, 255),
                false,
            );
            row_idx += 1;
        }
    }

    // Expandable Calendar panel on right when cal_open (matches pro_index.html 644x199 1:1)
    if ctx.cal_open {
        ctx.surf.draw_line(
            ox + 374.0,
            oy + 64.0,
            ox + 374.0,
            oy + 167.0,
            0.6,
            Color::rgba(255, 255, 255, 0.12),
        );
        // Week / Month switch at (533, 19, 89x18)
        let sw_x = ox + 533.0;
        let sw_y = oy + 19.0;
        ctx.surf.fill_round_rect(sw_x, sw_y, 89.0, 18.0, 9.0, Color::rgb(38, 38, 41));
        let wk = ctx.settings.calendar_week;
        let pill_x = if wk { sw_x + 2.0 } else { sw_x + 41.0 };
        ctx.surf.fill_round_rect(pill_x, sw_y + 2.0, 46.0, 14.0, 7.0, Color::rgb(69, 69, 74));
        ctx.surf.draw_text(
            ctx.gfx,
            "Week",
            sw_x + 2.0,
            sw_y,
            42.0,
            18.0,
            10.0,
            FontWeight::Regular,
            TextAlign::Center,
            if wk { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.5) },
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            "Month",
            sw_x + 42.0,
            sw_y,
            45.0,
            18.0,
            10.0,
            FontWeight::Regular,
            TextAlign::Center,
            if !wk { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.5) },
            false,
        );
        hits.push(HitZone {
            x: sw_x,
            y: sw_y - 4.0,
            w: 89.0,
            h: 26.0,
            action: PageAction::TodoToggleCalView,
        });

        let (ty, tm, td) = local_today_ymd();
        let total_months = ty * 12 + (tm - 1) + ctx.cal_month_offset;
        let view_y = total_months.div_euclid(12);
        let view_m = total_months.rem_euclid(12) + 1;
        const MONTHS: [&str; 12] = [
            "January", "February", "March", "April", "May", "June",
            "July", "August", "September", "October", "November", "December",
        ];
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{} {}", MONTHS[(view_m - 1) as usize], view_y),
            ox + 402.0,
            oy + 56.0,
            150.0,
            20.0,
            12.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        // Month arrows `<` and `>`
        ctx.surf.draw_polyline(
            ctx.gfx,
            &[(ox + 593.0, oy + 62.0), (ox + 589.0, oy + 66.0), (ox + 593.0, oy + 70.0)],
            1.6,
            Color::rgba(255, 255, 255, 0.7),
            false,
            true,
        );
        hits.push(HitZone {
            x: ox + 582.0,
            y: oy + 54.0,
            w: 18.0,
            h: 24.0,
            action: PageAction::TodoCalPrevMonth,
        });
        ctx.surf.draw_polyline(
            ctx.gfx,
            &[(ox + 609.0, oy + 62.0), (ox + 613.0, oy + 66.0), (ox + 609.0, oy + 70.0)],
            1.6,
            Color::rgba(255, 255, 255, 0.7),
            false,
            true,
        );
        hits.push(HitZone {
            x: ox + 602.0,
            y: oy + 54.0,
            w: 18.0,
            h: 24.0,
            action: PageAction::TodoCalNextMonth,
        });

        let cols = if ctx.settings.week_monday {
            ["M", "T", "W", "T", "F", "S", "S"]
        } else {
            ["S", "M", "T", "W", "T", "F", "S"]
        };
        let col_x0 = ox + 412.43;
        let col_step = 30.86;
        for c in 0..7 {
            ctx.surf.draw_text(
                ctx.gfx,
                cols[c],
                col_x0 + c as f32 * col_step - 10.0,
                oy + 76.0,
                20.0,
                14.0,
                9.5,
                FontWeight::Regular,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.45),
                false,
            );
        }

        let dim = days_in_month(view_y, view_m);
        let first_dow = weekday_of(view_y, view_m, 1);
        let lead = if ctx.settings.week_monday { (first_dow + 6) % 7 } else { first_dow };
        let prev_dim = if view_m == 1 { days_in_month(view_y - 1, 12) } else { days_in_month(view_y, view_m - 1) };

        for slot in 0..35 {
            let r = slot / 7;
            let c = slot % 7;
            let cx_d = col_x0 + c as f32 * col_step;
            let cy_d = oy + 97.0 + r as f32 * 17.0;
            let day_num_signed = slot as i32 - lead + 1;
            let (disp_d, in_cur, date_key) = if day_num_signed < 1 {
                let d = prev_dim + day_num_signed;
                (d, false, String::new())
            } else if day_num_signed > dim {
                (day_num_signed - dim, false, String::new())
            } else {
                let key = format!("{:04}-{:02}-{:02}", view_y, view_m, day_num_signed);
                (day_num_signed, true, key)
            };

            let is_today = in_cur && view_y == ty && view_m == tm && disp_d == td;
            if is_today {
                ctx.surf.fill_circle(cx_d, cy_d, 8.0, green);
            }
            ctx.surf.draw_text(
                ctx.gfx,
                &format!("{}", disp_d),
                cx_d - 10.0,
                cy_d - 7.0,
                20.0,
                14.0,
                10.5,
                if is_today { FontWeight::Bold } else { FontWeight::Regular },
                TextAlign::Center,
                if is_today {
                    Color::rgb(8, 31, 13)
                } else if in_cur {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgba(255, 255, 255, 0.30)
                },
                false,
            );
            if in_cur && !ctx.gcal.events_for_date(&date_key).is_empty() {
                ctx.surf.fill_circle(cx_d, cy_d + 7.2, 1.4, Color::rgb(10, 133, 255));
            }
        }
    }
}

fn days_in_month(y: i32, m: i32) -> i32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

// =========================================================================
// Page 6: Notes (1:1 page_5.png)
// =========================================================================

fn draw_notes(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    let yellow = Color::rgb(255, 204, 0);
    let cnt_lbl = if ctx.notes.notes.is_empty() {
        String::new()
    } else {
        format!("{}", ctx.notes.notes.len())
    };
    draw_open_header(
        ctx,
        ox,
        oy,
        ox + 408.0,
        "Notes",
        &cnt_lbl,
        Color::rgba(255, 255, 255, 0.42),
        true,
        hits,
    );

    let box_x = ox + 42.0;
    let box_y = oy + 46.0;
    let box_w = 336.0;
    let box_h = 102.0;

    if ctx.notes.notes.is_empty() {
        ctx.surf.fill_round_rect(box_x, box_y, box_w, box_h, 16.0, Color::rgba(255, 255, 255, 0.025));
        ctx.surf.stroke_round_rect_dashed(
            ctx.gfx,
            box_x,
            box_y,
            box_w,
            box_h,
            16.0,
            1.2,
            Color::rgba(255, 255, 255, 0.24),
            5.0,
            4.0,
        );
        let pcx = ox + 210.0;
        let pcy = box_y + 30.0;
        ctx.surf.fill_circle(pcx, pcy, 15.0, yellow);
        ctx.surf.draw_line(pcx - 5.8, pcy, pcx + 5.8, pcy, 2.2, Color::rgb(12, 12, 14));
        ctx.surf.draw_line(pcx, pcy - 5.8, pcx, pcy + 5.8, 2.2, Color::rgb(12, 12, 14));

        ctx.surf.draw_text(
            ctx.gfx,
            "No notes.",
            box_x,
            box_y + 52.0,
            box_w,
            20.0,
            13.5,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            "Ideas, lists and plans, saved on this PC",
            box_x,
            box_y + 74.0,
            box_w,
            16.0,
            10.0,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
        hits.push(HitZone {
            x: box_x,
            y: box_y,
            w: box_w,
            h: box_h,
            action: PageAction::NoteNew,
        });
        return;
    }

    // 1:1 Nusa Left Vertical "+ New" Tile (`62x90`, r=14, yellow circle + "New")
    let new_w = 62.0;
    let card_h = 90.0;
    let new_y = box_y + 2.0;
    ctx.surf.fill_round_rect(box_x, new_y, new_w, card_h, 14.0, Color::rgba(255, 255, 255, 0.035));
    ctx.surf.stroke_round_rect(box_x, new_y, new_w, card_h, 14.0, 0.75, Color::rgba(255, 255, 255, 0.075));
    let ncx = box_x + new_w * 0.5;
    let ncy = new_y + 34.0;
    ctx.surf.fill_circle(ncx, ncy, 13.5, yellow);
    ctx.surf.draw_line(ncx - 5.2, ncy, ncx + 5.2, ncy, 2.0, Color::rgb(12, 12, 14));
    ctx.surf.draw_line(ncx, ncy - 5.2, ncx, ncy + 5.2, 2.0, Color::rgb(12, 12, 14));
    ctx.surf.draw_text(
        ctx.gfx,
        "New",
        box_x,
        new_y + 56.0,
        new_w,
        18.0,
        11.2,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgba(255, 255, 255, 0.88),
        false,
    );
    hits.push(HitZone {
        x: box_x,
        y: new_y,
        w: new_w,
        h: card_h,
        action: PageAction::NoteNew,
    });

    // Horizontal note cards beside "+ New" tile
    let cards_x = box_x + new_w + 8.0;
    let avail_w = box_w - new_w - 8.0; // 266px
    let max_cards = if ctx.notes.notes.len() <= 2 { 2 } else { 3 };
    let shown: Vec<_> = ctx.notes.notes.iter().take(max_cards).collect();
    let card_w = if max_cards == 2 { 126.0 } else { 84.0 };
    let gap = if max_cards == 2 { 8.0 } else { 6.0 };

    for (i, n) in shown.iter().enumerate() {
        let cx = cards_x + i as f32 * (card_w + gap);
        let cy = new_y;
        let col = NOTE_COLORS[n.color % 5].0;
        ctx.surf.fill_round_rect(cx, cy, card_w, card_h, 14.0, theme_card(ctx));
        ctx.surf.stroke_round_rect(
            cx,
            cy,
            card_w,
            card_h,
            14.0,
            0.75,
            if ctx.notes_select_mode { col.with_alpha(0.38) } else { Color::rgba(255, 255, 255, 0.075) },
        );

        // Clean Nusa colored dot beside title
        ctx.surf.fill_circle(cx + 12.0, cy + 15.5, 3.2, col);
        let title = if n.title.is_empty() { "Untitled" } else { &n.title };
        let title_w = if ctx.notes_select_mode { card_w - 44.0 } else { card_w - 24.0 };
        ctx.surf.draw_text(
            ctx.gfx,
            title,
            cx + 20.0,
            cy + 6.5,
            title_w,
            18.0,
            11.2,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );

        if ctx.notes_select_mode {
            ctx.surf.draw_pin_icon(
                ctx.gfx,
                cx + card_w - 25.0,
                cy + 15.0,
                if n.pin { col } else { Color::rgba(255, 255, 255, 0.42) },
                n.pin,
            );
            hits.push(HitZone {
                x: cx + card_w - 34.0,
                y: cy + 4.0,
                w: 16.0,
                h: 22.0,
                action: PageAction::NotePin(n.id),
            });
            ctx.surf.fill_circle(cx + card_w - 11.0, cy + 15.0, 6.2, Color::rgba(255, 69, 58, 0.25));
            ctx.surf.draw_line(cx + card_w - 13.5, cy + 12.5, cx + card_w - 8.5, cy + 17.5, 1.3, Color::rgb(255, 84, 74));
            ctx.surf.draw_line(cx + card_w - 13.5, cy + 17.5, cx + card_w - 8.5, cy + 12.5, 1.3, Color::rgb(255, 84, 74));
            hits.push(HitZone {
                x: cx + card_w - 18.0,
                y: cy + 4.0,
                w: 16.0,
                h: 22.0,
                action: PageAction::NoteDelete(n.id),
            });
        }

        let preview_txt = if n.body.trim().is_empty() {
            "Tap to write..."
        } else {
            n.body.as_str()
        };
        ctx.surf.draw_text(
            ctx.gfx,
            preview_txt,
            cx + 10.0,
            cy + 27.0,
            card_w - 20.0,
            card_h - 46.0,
            10.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, if n.body.trim().is_empty() { 0.30 } else { 0.62 }),
            true,
        );

        let secs = n.t % 86400;
        let t_lbl = if n.pin {
            "Pinned".to_string()
        } else if n.t > 0 {
            format!("{:02}:{:02}", (secs / 3600) % 24, (secs % 3600) / 60)
        } else {
            "Saved".to_string()
        };
        ctx.surf.draw_text(
            ctx.gfx,
            &t_lbl,
            cx + 10.0,
            cy + card_h - 17.0,
            card_w - 20.0,
            14.0,
            8.8,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.35),
            false,
        );

        hits.push(HitZone {
            x: cx,
            y: cy + if ctx.notes_select_mode { 24.0 } else { 0.0 },
            w: card_w,
            h: card_h - if ctx.notes_select_mode { 24.0 } else { 0.0 },
            action: PageAction::NoteOpen(n.id),
        });
    }
    let _ = avail_w;

    // Bottom-right "Select" / "Done" pill (fades cleanly when hover dock opens to avoid overlap)
    let sel_a = (1.0_f32 - ((ctx.dots_hover_t - 0.05) / 0.45).clamp(0.0, 1.0)).powi(2);
    if sel_a > 0.04 {
        let sel_x = ox + 324.0;
        let sel_y = oy + 141.0;
        ctx.surf.fill_round_rect(
            sel_x,
            sel_y,
            52.0,
            16.5,
            8.25,
            if ctx.notes_select_mode {
                Color::rgba(10, 132, 255, 0.35 * sel_a)
            } else {
                Color::rgba(255, 255, 255, 0.09 * sel_a)
            },
        );
        ctx.surf.draw_text(
            ctx.gfx,
            if ctx.notes_select_mode { "Done" } else { "Select" },
            sel_x,
            sel_y,
            52.0,
            16.5,
            9.2,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.88 * sel_a),
            false,
        );
        if sel_a > 0.35 {
            hits.push(HitZone {
                x: sel_x - 2.0,
                y: sel_y - 2.0,
                w: 56.0,
                h: 20.0,
                action: PageAction::NoteToggleSelect,
            });
        }
    }
}

// =========================================================================
// Page 7: Widgets (9 Exact Nusa 162x96 Vector Cards!)
// =========================================================================

fn draw_widgets(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    draw_open_header(ctx, ox, oy, ox + 408.0, "Widgets", "", Color::rgb(255, 255, 255), true, hits);

    draw_widget_card(ctx, &ctx.settings.widget_left, ox + 44.0, oy + 46.0);
    hits.push(HitZone {
        x: ox + 44.0,
        y: oy + 46.0,
        w: 162.0,
        h: 88.0,
        action: PageAction::WidgetCycleLeft,
    });

    draw_widget_card(ctx, &ctx.settings.widget_right, ox + 216.0, oy + 46.0);
    hits.push(HitZone {
        x: ox + 216.0,
        y: oy + 46.0,
        w: 162.0,
        h: 88.0,
        action: PageAction::WidgetCycleRight,
    });
}

fn draw_widget_card(ctx: &PageRenderCtx, id: &str, x: f32, y: f32) {
    let w = 162.0;
    let h = 88.0;
    let surf = ctx.surf;
    let gfx = ctx.gfx;
    let label_col = Color::rgba(255, 255, 255, 0.45);

    if id == "weather" {
        surf.fill_round_rect(x, y, w, h, 14.0, Color::rgb(12, 12, 16));
        if surf.push_round_clip(gfx, x, y, w, h, 14.0) {
            let sky_l = [
                GradStop { pos: 0.0, color: Color::rgba(47, 123, 255, 0.62) },
                GradStop { pos: 0.55, color: Color::rgba(47, 123, 255, 0.22) },
                GradStop { pos: 1.0, color: Color::rgba(47, 123, 255, 0.0) },
            ];
            surf.fill_round_rect_grad(x, y, w, h, 14.0, x, y + h, x, y + 26.0, &sky_l);
            let sky_r = [
                GradStop { pos: 0.0, color: Color::rgba(124, 192, 255, 0.92) },
                GradStop { pos: 0.42, color: Color::rgba(47, 123, 255, 0.85) },
                GradStop { pos: 0.72, color: Color::rgba(47, 123, 255, 0.25) },
                GradStop { pos: 1.0, color: Color::rgba(47, 123, 255, 0.0) },
            ];
            surf.fill_radial_ellipse(x + 81.0, y + 126.0, 132.0, 74.0, &sky_r);
            surf.pop_clip();
        }
        surf.stroke_round_rect(x, y, w, h, 14.0, 0.6, Color::rgba(255, 255, 255, 0.08));

        // Sun & cloud illustration top-right
        let sx = x + 131.0;
        let sy = y + 18.0;
        surf.fill_circle(sx, sy, 10.5, Color::rgba(255, 184, 46, 0.22));
        surf.fill_circle(sx, sy, 8.0, Color::rgb(255, 200, 62));
        let cl = Color::rgb(236, 240, 248);
        surf.fill_circle(sx - 1.0, sy + 11.0, 5.2, cl);
        surf.fill_circle(sx + 8.0, sy + 6.5, 8.0, cl);
        surf.fill_circle(sx + 15.5, sy + 10.0, 6.2, cl);
        surf.fill_round_rect(sx - 2.5, sy + 9.0, 19.0, 6.8, 3.4, cl);

        let st = unsafe { GetLocalTime() };
        const MON: [&str; 12] = ["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];
        const WDAY: [&str; 7] = ["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"];
        let date_str = format!("{} {}", MON[(st.wMonth as usize).saturating_sub(1).min(11)], st.wDay);
        let wd_str = WDAY[(st.wDayOfWeek as usize).min(6)];
        let city_str = &ctx.prayer.location_label;
        let temp_str = ctx.weather.temp_c.map(|t| format!("{:.0}°", t)).unwrap_or_else(|| "--°".into());
        let cond_str = ctx.weather.error.as_deref().unwrap_or(ctx.weather.condition.as_str());

        surf.draw_text(gfx, &date_str, x + 11.0, y + 6.0, 96.0, 22.0, 18.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
        surf.draw_text(gfx, city_str, x + 11.0, y + 28.0, 96.0, 14.0, 9.5, FontWeight::SemiBold, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
        surf.draw_text(gfx, wd_str, x + 11.0, y + 51.0, 88.0, 16.0, 11.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
        surf.draw_text(gfx, cond_str, x + 11.0, y + 67.0, 94.0, 14.0, 9.5, FontWeight::Medium, TextAlign::Left, Color::rgba(255, 255, 255, 0.90), false);
        surf.draw_text(gfx, &temp_str, x + 98.0, y + 46.0, 53.0, 28.0, 22.5, FontWeight::Regular, TextAlign::Right, Color::rgb(255, 255, 255), false);
        return;
    }

    surf.fill_round_rect(x, y, w, h, 14.0, Color::rgba(255, 255, 255, 0.06));
    surf.stroke_round_rect(x, y, w, h, 14.0, 0.6, Color::rgba(255, 255, 255, 0.08));

    match id {
        "this_week" => {
            surf.draw_text(gfx, "THIS WEEK", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            let (ty, tm, td) = local_today_ymd();
            let dow = weekday_of(ty, tm, td); // 0=Sun
            let mon_idx = (dow + 6) % 7;
            let day_letters = ["M", "T", "W", "T", "F", "S", "S"];
            let dot_cols = [
                Color::rgb(10, 132, 255),
                Color::rgb(48, 199, 89),
                Color::rgb(255, 69, 58),
                Color::rgb(255, 159, 10),
            ];
            for i in 0..7 {
                let dx = x + 18.5 + i as f32 * 21.0;
                surf.draw_text(gfx, day_letters[i], dx - 8.0, y + 20.0, 16.0, 12.0, 7.6, FontWeight::SemiBold, TextAlign::Center, Color::rgba(255, 255, 255, 0.4), false);
                let day_num = td - mon_idx + i as i32;
                let disp = if day_num < 1 { 28 + day_num } else if day_num > days_in_month(ty, tm) { day_num - days_in_month(ty, tm) } else { day_num };
                let is_td = i as i32 == mon_idx;
                if is_td {
                    surf.fill_circle(dx, y + 40.0, 7.5, Color::rgb(10, 132, 255));
                }
                surf.draw_text(gfx, &format!("{}", disp), dx - 8.0, y + 33.0, 16.0, 14.0, 9.5, if is_td { FontWeight::Bold } else { FontWeight::Medium }, TextAlign::Center, if is_td || i >= 5 { Color::rgb(255, 255, 255) } else { Color::rgba(255, 255, 255, 0.5) }, false);
                if ctx.todo.done_week[i] > 0 || is_td {
                    surf.fill_circle(dx, y + 52.0, 1.7, dot_cols[i % dot_cols.len()]);
                }
            }
            let pending = ctx.todo.pending_today_count();
            surf.fill_circle(x + 14.0, y + 67.5, 3.0, Color::rgb(48, 199, 89));
            surf.draw_text(gfx, &format!("{} tasks today", pending), x + 22.0, y + 60.0, 130.0, 14.0, 9.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, "Click card to cycle", x + 22.0, y + 72.0, 130.0, 12.0, 8.4, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.5), false);
        }
        "next_prayer" => {
            surf.draw_text(gfx, "NEXT PRAYER", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            let (name, tmin, left) = ctx.prayer.next_prayer();
            surf.draw_text(gfx, name, x + 11.0, y + 20.0, 90.0, 22.0, 18.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &PrayerSchedule::fmt_min(tmin), x + 11.0, y + 44.0, 80.0, 16.0, 11.0, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &format!("in {} h {} min", left / 60, left % 60), x + 11.0, y + 55.0, 88.0, 14.0, 9.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(143, 212, 255), false);
            surf.draw_text(gfx, &ctx.prayer.location_label, x + 11.0, y + 70.0, 88.0, 14.0, 8.4, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.45), false);

            // Half-circle sun arc bottom right
            surf.draw_line(x + 97.0, y + 65.0, x + 155.0, y + 65.0, 1.0, Color::rgba(255, 255, 255, 0.12));
            let acx = x + 126.0;
            let acy = y + 65.0;
            surf.draw_arc(gfx, acx, acy, 29.0, 180.0, 180.0, 1.8, Color::rgba(255, 255, 255, 0.16), true);
            let frac = (1.0 - (left as f32 / 360.0).clamp(0.0, 1.0)).clamp(0.08, 0.95);
            surf.draw_arc(gfx, acx, acy, 29.0, 180.0, 180.0 * frac, 2.2, Color::rgb(64, 156, 255), true);
            let sun_a = (180.0 + 180.0 * frac).to_radians();
            let sx = acx + 29.0 * sun_a.cos();
            let sy = acy + 29.0 * sun_a.sin();
            surf.fill_circle(sx, sy, 6.0, Color::rgba(255, 200, 90, 0.32));
            surf.fill_circle(sx, sy, 2.8, Color::rgb(255, 255, 255));
        }
        "focus_today" => {
            surf.draw_text(gfx, "FOCUS TODAY", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            let m = ctx.pomo.today_minutes;
            let lbl = if m >= 60 { format!("{} h {} m", m / 60, m % 60) } else { format!("{} min", m) };
            surf.draw_text(gfx, &lbl, x + 11.0, y + 20.0, 88.0, 24.0, 19.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &format!("{} sessions", ctx.pomo.today_sessions), x + 11.0, y + 48.0, 88.0, 14.0, 9.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
            for i in 0..4 {
                let active = (i as u32) < ctx.pomo.round;
                surf.fill_circle(x + 13.5 + i as f32 * 9.0, y + 63.5, 2.5, if active { Color::rgb(140, 107, 255) } else { Color::rgba(255, 255, 255, 0.18) });
            }
            surf.draw_text(gfx, "Best day this week", x + 11.0, y + 70.0, 84.0, 14.0, 8.4, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.45), false);
            let heights = [12.0_f32, 20.0, 8.5, 27.0, 17.0, 6.0, (m as f32 * 0.4).clamp(10.0, 32.0)];
            for i in 0..7 {
                let bh = heights[i];
                let col = if i == 6 { Color::rgb(156, 98, 255) } else { Color::rgba(255, 255, 255, 0.22) };
                surf.fill_round_rect(x + 92.0 + i as f32 * 9.0, y + 75.0 - bh, 5.5, bh, 2.75, col);
            }
        }
        "water" => {
            surf.draw_text(gfx, "WATER", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            // Trapezoid glass on left
            let glass = [(x + 14.0, y + 26.0), (x + 48.0, y + 26.0), (x + 44.0, y + 74.0), (x + 39.0, y + 79.0), (x + 23.0, y + 79.0), (x + 18.0, y + 74.0)];
            surf.fill_polygon(gfx, &glass, Color::rgba(255, 255, 255, 0.08));
            let frac = ctx.water.progress().clamp(0.05, 1.0);
            let top_y = y + 78.0 - 48.0 * frac;
            let fill_poly = [(x + 16.0, top_y), (x + 46.0, top_y), (x + 44.0, y + 74.0), (x + 39.0, y + 79.0), (x + 23.0, y + 79.0), (x + 18.0, y + 74.0)];
            surf.fill_polygon(gfx, &fill_poly, Color::rgb(52, 168, 255));
            surf.draw_polyline(gfx, &glass, 1.2, Color::rgba(255, 255, 255, 0.35), true, true);

            surf.draw_text(gfx, &format!("{:.1} L", ctx.water.taken_ml as f32 / 1000.0), x + 60.0, y + 20.0, 92.0, 24.0, 20.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &format!("of {:.1} L today", ctx.water.goal_ml as f32 / 1000.0), x + 60.0, y + 46.0, 92.0, 14.0, 9.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
            let filled_segs = (ctx.water.progress() * 8.0).round() as usize;
            for i in 0..8 {
                let col = if i < filled_segs { Color::rgb(90, 200, 250) } else { Color::rgba(255, 255, 255, 0.16) };
                surf.fill_round_rect(x + 60.0 + i as f32 * 11.0, y + 66.0, 7.0, 9.0, 2.5, col);
            }
        }
        "world_clock" => {
            surf.draw_text(gfx, "WORLD CLOCK", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            surf.fill_circle(x + 17.0, y + 32.0, 3.4, Color::rgb(255, 209, 94));
            surf.draw_text(gfx, &ctx.settings.widget_city1, x + 27.0, y + 22.0, 68.0, 14.0, 10.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &world_clock_time(&ctx.settings.widget_city1), x + 88.0, y + 20.0, 63.0, 22.0, 17.5, FontWeight::SemiBold, TextAlign::Right, Color::rgb(255, 255, 255), false);

            surf.fill_circle(x + 17.0, y + 64.0, 3.6, Color::rgb(201, 212, 255));
            surf.fill_circle(x + 18.8, y + 62.6, 3.2, Color::rgb(24, 24, 26));
            surf.draw_text(gfx, &ctx.settings.widget_city2, x + 27.0, y + 54.0, 68.0, 14.0, 10.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &world_clock_time(&ctx.settings.widget_city2), x + 88.0, y + 52.0, 63.0, 22.0, 17.5, FontWeight::SemiBold, TextAlign::Right, Color::rgb(255, 255, 255), false);
        }
        "battery" => {
            surf.draw_text(gfx, "BATTERY", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            let pwr = get_power_status();
            let pct = if pwr.has_battery { pwr.percent } else { 100 };
            let sub1 = if !pwr.has_battery { "AC Power" } else if pwr.charging { "Charging" } else { "On battery" };
            let sub2 = pwr.life_seconds.map(|s| format!("{} h {} m left", s / 3600, (s % 3600) / 60)).unwrap_or_else(|| "Full".into());
            surf.draw_ring(gfx, x + 34.0, y + 58.0, 22.0, pct as f32 / 100.0, 5.0, Color::rgba(48, 199, 89, 0.22), Color::rgb(48, 199, 89));
            surf.draw_text(gfx, &format!("{}%", pct), x + 68.0, y + 22.0, 84.0, 24.0, 20.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, sub1, x + 68.0, y + 50.0, 84.0, 14.0, 9.5, FontWeight::SemiBold, TextAlign::Left, Color::rgba(255, 255, 255, 0.7), false);
            surf.draw_text(gfx, &sub2, x + 68.0, y + 65.0, 84.0, 14.0, 8.4, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.5), false);
        }
        "moon" => {
            surf.draw_text(gfx, "MOON", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            let (name, illum, d_full) = moon_phase_info();
            surf.fill_circle(x + 37.0, y + 57.0, 21.0, Color::rgba(255, 255, 255, 0.08));
            surf.fill_circle(x + 37.0, y + 57.0, 21.0, Color::rgb(242, 237, 219));
            if illum < 95 {
                let shift = (illum as f32 / 100.0) * 28.0;
                surf.fill_circle(x + 37.0 - shift, y + 57.0, 19.0, Color::rgba(22, 24, 28, 0.92));
            }
            let words: Vec<&str> = name.split_whitespace().collect();
            surf.draw_text(gfx, words.first().copied().unwrap_or(name), x + 70.0, y + 22.0, 84.0, 16.0, 12.5, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            if let Some(w2) = words.get(1) {
                surf.draw_text(gfx, w2, x + 70.0, y + 38.0, 84.0, 16.0, 12.5, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            }
            surf.draw_text(gfx, &format!("{}% lit", illum), x + 70.0, y + 54.0, 84.0, 14.0, 9.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
            surf.draw_text(gfx, &format!("Full in {} days", d_full), x + 70.0, y + 69.0, 84.0, 14.0, 8.4, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.45), false);
        }
        _ => {
            // Countdown
            surf.draw_text(gfx, "COUNTDOWN", x + 11.0, y + 6.0, 140.0, 12.0, 8.6, FontWeight::Bold, TextAlign::Left, label_col, false);
            let (ev, days) = countdown_days(&ctx.settings.widget_event, &ctx.settings.custom_countdown_date);
            surf.fill_round_rect(x + 11.0, y + 24.0, 48.0, 38.0, 8.0, Color::rgba(255, 255, 255, 0.08));
            surf.draw_text(gfx, &format!("{}", days), x + 11.0, y + 24.0, 48.0, 38.0, 24.0, FontWeight::Bold, TextAlign::Center, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, "days", x + 66.0, y + 25.0, 86.0, 16.0, 12.0, FontWeight::Bold, TextAlign::Left, Color::rgb(255, 255, 255), false);
            surf.draw_text(gfx, &format!("to {}", ev), x + 66.0, y + 42.0, 86.0, 16.0, 9.5, FontWeight::Regular, TextAlign::Left, Color::rgba(255, 255, 255, 0.55), false);
            let stops = [
                GradStop { pos: 0.0, color: Color::rgb(255, 209, 94) },
                GradStop { pos: 1.0, color: Color::rgb(255, 158, 10) },
            ];
            let frac = (1.0 - (days as f32 / 365.0)).clamp(0.1, 1.0);
            surf.fill_round_rect(x + 11.0, y + 73.0, 140.0, 4.0, 2.0, Color::rgba(255, 255, 255, 0.14));
            surf.fill_round_rect_grad(x + 11.0, y + 73.0, (140.0 * frac).max(12.0), 4.0, 2.0, x + 11.0, y + 73.0, x + 151.0, y + 73.0, &stops);
        }
    }
}

// =========================================================================
// Page 8: Today (Schedule + Recent Notifications inside 396x172)
// =========================================================================

fn draw_today(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    let blue = Color::rgb(10, 132, 255);
    draw_open_header(ctx, ox, oy, ox + 408.0, "Today", "", blue, true, hits);

    // Clear pill beside title if notifications exist
    if !ctx.notifs.items.is_empty() {
        ctx.surf.fill_round_rect(ox + 96.0, oy + 17.5, 44.0, 18.0, 9.0, Color::rgba(255, 255, 255, 0.10));
        ctx.surf.draw_text(
            ctx.gfx,
            "Clear",
            ox + 96.0,
            oy + 17.5,
            44.0,
            18.0,
            9.5,
            FontWeight::Medium,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.8),
            false,
        );
        hits.push(HitZone {
            x: ox + 96.0,
            y: oy + 17.5,
            w: 44.0,
            h: 18.0,
            action: PageAction::ClearNotifs,
        });
    }

    // Left: Tasks/Events summary, Right: Recent Windows Notifications
    let lx = ox + 44.0;
    ctx.surf.fill_round_rect(lx, oy + 45.0, 158.0, 92.0, 14.0, theme_card(ctx));
    ctx.surf.draw_text(
        ctx.gfx,
        "SCHEDULE",
        lx + 10.0,
        oy + 52.0,
        138.0,
        14.0,
        8.6,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.45),
        false,
    );
    let tasks = ctx.todo.today_tasks();
    if tasks.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            "No tasks left today",
            lx + 10.0,
            oy + 79.0,
            138.0,
            24.0,
            11.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
    } else {
        for (i, t) in tasks.iter().take(3).enumerate() {
            let ry = oy + 68.0 + i as f32 * 21.0;
            ctx.surf.fill_circle(lx + 15.0, ry + 8.0, 3.0, if t.done { Color::rgb(48, 199, 89) } else { blue });
            ctx.surf.draw_text_styled(
                ctx.gfx,
                &t.title,
                lx + 24.0,
                ry,
                126.0,
                16.0,
                10.5,
                FontWeight::Medium,
                TextAlign::Left,
                Color::rgba(255, 255, 255, if t.done { 0.45 } else { 0.9 }),
                false,
                t.done,
            );
        }
    }

    let rx = ox + 212.0;
    ctx.surf.fill_round_rect(rx, oy + 45.0, 164.0, 92.0, 14.0, theme_card(ctx));
    ctx.surf.draw_text(
        ctx.gfx,
        "NOTIFICATIONS",
        rx + 10.0,
        oy + 52.0,
        144.0,
        14.0,
        8.6,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.45),
        false,
    );
    if ctx.notifs.items.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            "All caught up",
            rx + 10.0,
            oy + 79.0,
            144.0,
            24.0,
            11.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
    } else {
        for (i, n) in ctx.notifs.items.iter().take(3).enumerate() {
            let ry = oy + 68.0 + i as f32 * 21.0;
            ctx.surf.draw_text(
                ctx.gfx,
                &format!("{} · {}", n.app, n.title),
                rx + 10.0,
                ry,
                144.0,
                16.0,
                10.5,
                FontWeight::Medium,
                TextAlign::Left,
                Color::rgba(255, 255, 255, 0.88),
                false,
            );
        }
    }
}

// =========================================================================
// Page 9: Ask AI & Side-by-Side Translate (1:1 pro_index.html Detached Capsule)
// =========================================================================

fn draw_ask(
    ctx: &PageRenderCtx,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    // Glowing eyes or 6-petal spinner at (26, 24)
    if ctx.ask.loading {
        ctx.surf.draw_petal_spinner(ox + 26.0, oy + 24.0, ctx.anim_time * 360.0, 0.95, 1.0);
    } else {
        let blink = if (ctx.anim_time % 4.4) > 4.26 { 0.16 } else { 1.0 };
        ctx.surf.draw_mascot_eyes(ox + 26.0, oy + 24.0, 18.0, 0.88, blink, 0.0, 0.0, 0.0);
    }

    // Input bar text / placeholder / waiting indicator
    let input_y = oy + 12.0;
    if ctx.ask.loading {
        ctx.surf.draw_text(
            ctx.gfx,
            "DexNotch is thinking…",
            ox + 50.0,
            input_y,
            286.0,
            24.0,
            14.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
    } else if ctx.ask_input.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            "Ask anything",
            ox + 50.0,
            input_y,
            286.0,
            24.0,
            14.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.42),
            false,
        );
    } else {
        let tx = if ctx.ask_caret_on {
            format!("{}|", ctx.ask_input)
        } else {
            ctx.ask_input.to_string()
        };
        let preview_w = if ctx.fx_preview.is_some() { 196.0 } else { 286.0 };
        ctx.surf.draw_text(
            ctx.gfx,
            &tx,
            ox + 50.0,
            input_y,
            preview_w,
            24.0,
            14.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        if let Some(res) = ctx.fx_preview {
            ctx.surf.draw_text(
                ctx.gfx,
                res,
                ox + 244.0,
                input_y,
                92.0,
                24.0,
                14.0,
                FontWeight::SemiBold,
                TextAlign::Right,
                Color::rgba(140, 217, 255, 0.92),
                false,
            );
        }
    }
    hits.push(HitZone {
        x: ox + 46.0,
        y: oy + 6.0,
        w: 294.0,
        h: 36.0,
        action: PageAction::AskFocusInput,
    });

    // Top-right `文A` (362, 24), Search (398, 24), and `< Back` (434, 24)
    ctx.surf.fill_circle(ox + 362.0, oy + 24.0, 13.5, Color::rgba(255, 255, 255, 0.06));
    ctx.surf.stroke_circle(ox + 362.0, oy + 24.0, 13.1, 0.8, Color::rgba(255, 255, 255, 0.22));
    ctx.surf.draw_text(
        ctx.gfx,
        "文A",
        ox + 348.0,
        oy + 12.0,
        28.0,
        24.0,
        10.8,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgba(255, 255, 255, 0.72),
        false,
    );
    hits.push(HitZone {
        x: ox + 347.0,
        y: oy + 9.0,
        w: 30.0,
        h: 30.0,
        action: PageAction::AskToggleTranslate,
    });

    ctx.surf.fill_circle(ox + 398.0, oy + 24.0, 13.5, Color::rgba(255, 255, 255, 0.06));
    ctx.surf.stroke_circle(ox + 398.0, oy + 24.0, 13.1, 0.8, Color::rgba(255, 255, 255, 0.22));
    ctx.surf.stroke_circle(ox + 397.0, oy + 23.0, 4.4, 1.5, Color::rgba(255, 255, 255, 0.75));
    ctx.surf.draw_line(
        ox + 400.3,
        oy + 26.3,
        ox + 403.3,
        oy + 29.3,
        1.5,
        Color::rgba(255, 255, 255, 0.75),
    );
    hits.push(HitZone {
        x: ox + 383.0,
        y: oy + 9.0,
        w: 30.0,
        h: 30.0,
        action: PageAction::AskSubmit,
    });

    ctx.surf.fill_circle(ox + 434.0, oy + 24.0, 13.5, Color::rgba(255, 255, 255, 0.08));
    ctx.surf.stroke_circle(ox + 434.0, oy + 24.0, 13.1, 0.8, Color::rgba(255, 255, 255, 0.24));
    ctx.surf.draw_polyline(
        ctx.gfx,
        &[
            (ox + 436.2, oy + 19.6),
            (ox + 431.4, oy + 24.0),
            (ox + 436.2, oy + 28.4),
        ],
        1.6,
        Color::rgba(255, 255, 255, 0.82),
        false,
        true,
    );
    hits.push(HitZone {
        x: ox + 419.0,
        y: oy + 9.0,
        w: 30.0,
        h: 30.0,
        action: PageAction::AskBack,
    });

    // Divider line
    if h > 64.0 {
        ctx.surf.draw_line(
            ox + 20.0,
            oy + 50.0,
            ox + w - 20.0,
            oy + 50.0,
            0.7,
            Color::rgba(255, 255, 255, 0.10),
        );
    }

    let has_conv = !ctx.ask.answer.is_empty() || ctx.ask.error.is_some() || !ctx.ask.todos.is_empty();
    if has_conv {
        if !ctx.ask.prompt.is_empty() {
            let p_str: String = ctx.ask.prompt.chars().take(46).collect();
            let bw = (p_str.len() as f32 * 7.2 + 24.0).clamp(90.0, 320.0);
            ctx.surf.fill_round_rect(ox + w - 20.0 - bw, oy + 58.0, bw, 28.0, 14.0, Color::rgba(255, 255, 255, 0.14));
            ctx.surf.draw_text(
                ctx.gfx,
                &p_str,
                ox + w - 20.0 - bw + 10.0,
                oy + 58.0,
                bw - 20.0,
                28.0,
                12.5,
                FontWeight::Regular,
                TextAlign::Center,
                Color::rgb(255, 255, 255),
                false,
            );
        }

        let ans_txt = if let Some(err) = &ctx.ask.error {
            err.as_str()
        } else {
            ctx.ask.answer.as_str()
        };
        let ans_y = if ctx.ask.prompt.is_empty() { oy + 60.0 } else { oy + 96.0 };
        ctx.surf.draw_text(
            ctx.gfx,
            ans_txt,
            ox + 26.0,
            ans_y,
            w - 52.0,
            (oy + h - ans_y - 36.0).max(28.0),
            13.5,
            FontWeight::Regular,
            TextAlign::Left,
            if ctx.ask.error.is_some() {
                Color::rgb(255, 118, 118)
            } else {
                Color::rgba(255, 255, 255, 0.94)
            },
            true,
        );

        let fy = oy + h - 22.0;
        let prov = match ctx.settings.ai_provider {
            AiProvider::Gemini => "Gemini · Enter to ask a follow-up",
            AiProvider::OpenAiCompat => "AI · Enter to ask a follow-up",
        };
        ctx.surf.draw_text(
            ctx.gfx,
            prov,
            ox + 26.0,
            fy - 10.0,
            210.0,
            20.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );

        if !ctx.ask.todos.is_empty() {
            ctx.surf.fill_round_rect(ox + 228.0, fy - 11.0, 82.0, 22.0, 11.0, Color::rgb(48, 199, 89));
            ctx.surf.draw_text(
                ctx.gfx,
                "Add to To-do",
                ox + 228.0,
                fy - 11.0,
                82.0,
                22.0,
                10.5,
                FontWeight::SemiBold,
                TextAlign::Center,
                Color::rgb(8, 30, 14),
                false,
            );
            hits.push(HitZone {
                x: ox + 228.0,
                y: fy - 11.0,
                w: 82.0,
                h: 22.0,
                action: PageAction::AskAddTodos,
            });
        }

        ctx.surf.fill_round_rect(ox + 317.0, fy - 11.0, 52.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.13));
        ctx.surf.draw_text(
            ctx.gfx,
            "Copy",
            ox + 317.0,
            fy - 11.0,
            52.0,
            22.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        hits.push(HitZone { x: ox + 317.0, y: fy - 11.0, w: 52.0, h: 22.0, action: PageAction::AskCopyAnswer });

        ctx.surf.fill_round_rect(ox + 376.0, fy - 11.0, 66.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.13));
        ctx.surf.draw_text(
            ctx.gfx,
            "New chat",
            ox + 376.0,
            fy - 11.0,
            66.0,
            22.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        hits.push(HitZone { x: ox + 376.0, y: fy - 11.0, w: 66.0, h: 22.0, action: PageAction::AskNewChat });
    } else if !ctx.ask.has_key {
        ctx.surf.draw_text(
            ctx.gfx,
            "Connect Google Gemini (free key) or type quick math like '12 * 8 =' or '100 usd to idr ='.",
            ox + 26.0,
            oy + 60.0,
            306.0,
            34.0,
            11.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.65),
            true,
        );
        ctx.surf.fill_round_rect(ox + 344.0, oy + 64.0, 96.0, 26.0, 13.0, Color::rgb(10, 132, 255));
        ctx.surf.draw_text(
            ctx.gfx,
            "Paste key",
            ox + 344.0,
            oy + 64.0,
            96.0,
            26.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        hits.push(HitZone { x: ox + 344.0, y: oy + 64.0, w: 96.0, h: 26.0, action: PageAction::AskPasteKey });

        ctx.surf.fill_round_rect(ox + 26.0, oy + 98.0, 74.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.10));
        ctx.surf.stroke_round_rect(ox + 26.0, oy + 98.0, 74.0, 22.0, 11.0, 0.7, Color::rgba(255, 255, 255, 0.16));
        ctx.surf.draw_text(
            ctx.gfx,
            "< Back",
            ox + 26.0,
            oy + 98.0,
            74.0,
            22.0,
            10.5,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.84),
            false,
        );
        hits.push(HitZone { x: ox + 26.0, y: oy + 98.0, w: 74.0, h: 22.0, action: PageAction::AskBack });
    }
}

fn draw_translate(
    ctx: &PageRenderCtx,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let blink = if (ctx.anim_time % 4.4) > 4.26 { 0.16 } else { 1.0 };
    ctx.surf.draw_mascot_eyes(ox + 26.0, oy + 24.0, 18.7, 0.92, blink, 0.0, 0.0, 0.0);
    ctx.surf.draw_text(
        ctx.gfx,
        "Translate",
        ox + 50.0,
        oy + 12.0,
        140.0,
        24.0,
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        false,
    );

    // `< Back` button + active blue `文A` pill + close `×`
    ctx.surf.fill_circle(ox + 462.0, oy + 24.0, 12.0, Color::rgba(255, 255, 255, 0.08));
    ctx.surf.draw_polyline(
        ctx.gfx,
        &[
            (ox + 464.0, oy + 19.6),
            (ox + 459.4, oy + 24.0),
            (ox + 464.0, oy + 28.4),
        ],
        1.6,
        Color::rgba(255, 255, 255, 0.82),
        false,
        true,
    );
    hits.push(HitZone { x: ox + 449.0, y: oy + 11.0, w: 26.0, h: 26.0, action: PageAction::AskBack });

    ctx.surf.fill_circle(ox + 498.0, oy + 24.0, 12.5, Color::rgb(10, 132, 255));
    ctx.surf.draw_text(
        ctx.gfx,
        "文A",
        ox + 485.0,
        oy + 12.0,
        26.0,
        24.0,
        11.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgb(255, 255, 255),
        false,
    );
    hits.push(HitZone { x: ox + 484.0, y: oy + 10.0, w: 28.0, h: 28.0, action: PageAction::AskToggleTranslate });

    ctx.surf.fill_circle(ox + 536.0, oy + 24.0, 12.0, Color::rgba(255, 255, 255, 0.08));
    ctx.surf.draw_line(ox + 532.2, oy + 20.2, ox + 539.8, oy + 27.8, 1.5, Color::rgba(255, 255, 255, 0.75));
    ctx.surf.draw_line(ox + 532.2, oy + 27.8, ox + 539.8, oy + 20.2, 1.5, Color::rgba(255, 255, 255, 0.75));
    hits.push(HitZone { x: ox + 523.0, y: oy + 11.0, w: 26.0, h: 26.0, action: PageAction::CollapseNotch });

    // Language selector bars + swap circle
    ctx.surf.fill_round_rect(ox + 20.0, oy + 58.0, 245.0, 24.0, 12.0, Color::rgba(255, 255, 255, 0.10));
    ctx.surf.draw_text(
        ctx.gfx,
        if ctx.settings.translate_from == "auto" { "Auto-detect" } else { lang_name(&ctx.settings.translate_from) },
        ox + 20.0,
        oy + 58.0,
        245.0,
        24.0,
        12.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgb(255, 255, 255),
        false,
    );

    ctx.surf.fill_circle(ox + 280.0, oy + 70.0, 12.0, Color::rgba(255, 255, 255, 0.08));
    ctx.surf.draw_line(ox + 275.0, oy + 67.4, ox + 285.0, oy + 67.4, 1.4, Color::rgba(255, 255, 255, 0.8));
    ctx.surf.draw_line(ox + 275.0, oy + 72.6, ox + 285.0, oy + 72.6, 1.4, Color::rgba(255, 255, 255, 0.8));
    hits.push(HitZone { x: ox + 268.0, y: oy + 58.0, w: 24.0, h: 24.0, action: PageAction::AskSwapTranslateLangs });

    ctx.surf.fill_round_rect(ox + 295.0, oy + 58.0, 245.0, 24.0, 12.0, Color::rgba(255, 255, 255, 0.10));
    ctx.surf.draw_text(
        ctx.gfx,
        lang_name(&ctx.settings.translate_to),
        ox + 295.0,
        oy + 58.0,
        245.0,
        24.0,
        12.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgb(255, 255, 255),
        false,
    );
    hits.push(HitZone { x: ox + 295.0, y: oy + 58.0, w: 245.0, h: 24.0, action: PageAction::AskCycleTargetLang });

    // Dual text panes
    ctx.surf.fill_round_rect(ox + 20.0, oy + 92.0, 245.0, 140.0, 14.0, Color::rgba(255, 255, 255, 0.055));
    ctx.surf.fill_round_rect(ox + 295.0, oy + 92.0, 245.0, 140.0, 14.0, Color::rgba(255, 255, 255, 0.055));

    let in_disp = if ctx.ask_input.is_empty() {
        "Type text & press Enter…"
    } else if ctx.ask_caret_on {
        ctx.ask_input
    } else {
        ctx.ask_input
    };
    let in_with_caret = if ctx.ask_caret_on && !ctx.ask_input.is_empty() {
        format!("{}|", ctx.ask_input)
    } else {
        in_disp.to_string()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        &in_with_caret,
        ox + 32.0,
        oy + 102.0,
        221.0,
        104.0,
        13.5,
        FontWeight::Regular,
        TextAlign::Left,
        if ctx.ask_input.is_empty() { Color::rgba(255, 255, 255, 0.40) } else { Color::rgb(255, 255, 255) },
        true,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &format!("{} / 800", ctx.ask_input.chars().count()),
        ox + 190.0,
        oy + 210.0,
        64.0,
        16.0,
        10.0,
        FontWeight::Regular,
        TextAlign::Right,
        Color::rgba(255, 255, 255, 0.35),
        false,
    );
    hits.push(HitZone { x: ox + 20.0, y: oy + 92.0, w: 245.0, h: 140.0, action: PageAction::AskFocusInput });

    let out_txt = if ctx.ask.loading {
        "Translating…"
    } else if let Some(err) = &ctx.ask.error {
        err.as_str()
    } else {
        ctx.ask.translated.as_str()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        out_txt,
        ox + 307.0,
        oy + 102.0,
        221.0,
        96.0,
        13.5,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        true,
    );
    if !ctx.ask.translated.is_empty() {
        ctx.surf.fill_round_rect(ox + 474.0, oy + 200.0, 58.0, 24.0, 12.0, Color::rgba(255, 255, 255, 0.13));
        ctx.surf.draw_text(
            ctx.gfx,
            "Copy",
            ox + 474.0,
            oy + 200.0,
            58.0,
            24.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        hits.push(HitZone { x: ox + 474.0, y: oy + 200.0, w: 58.0, h: 24.0, action: PageAction::AskCopyAnswer });
    }
    ctx.surf.draw_text(
        ctx.gfx,
        "Enter translate · Tab back to Ask · Esc close",
        ox + 20.0,
        oy + h - 22.0,
        w - 40.0,
        16.0,
        10.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.42),
        false,
    );
}

// =========================================================================
// Page 10: Prayer Times (396x172)
// =========================================================================

fn draw_prayer(ctx: &PageRenderCtx, ox: f32, oy: f32, hits: &mut Vec<HitZone>) {
    let gold = Color::rgb(255, 214, 122);
    draw_open_header(ctx, ox, oy, ox + 408.0, "Prayer", "", gold, true, hits);

    let (next_name, next_min, mins_left) = ctx.prayer.next_prayer();
    let method = PRAYER_METHODS
        .get(ctx.settings.prayer_method)
        .map(|m| m.name)
        .unwrap_or("Kemenag RI");
    let loc = format!("{} · {}", ctx.prayer.location_label, method);
    ctx.surf.draw_text(
        ctx.gfx,
        &loc,
        ox + 98.0,
        oy + 17.5,
        150.0,
        18.0,
        10.0,
        FontWeight::Medium,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.52),
        false,
    );
    hits.push(HitZone {
        x: ox + 96.0,
        y: oy + 14.0,
        w: 150.0,
        h: 24.0,
        action: PageAction::PrayerRefreshLoc,
    });

    // Next prayer banner + 6 time cards
    let names = PrayerSchedule::names();
    let card_x0 = ox + 44.0;
    let cw = (332.0 - 16.0) / 3.0;
    for i in 0..6 {
        let col = i % 3;
        let row = i / 3;
        let px = card_x0 + col as f32 * (cw + 8.0);
        let py = oy + 45.0 + row as f32 * 47.0;
        let is_next = names[i] == next_name;
        ctx.surf.fill_round_rect(
            px,
            py,
            cw,
            42.0,
            12.0,
            if is_next { Color::rgba(255, 214, 122, 0.16) } else { theme_card(ctx) },
        );
        ctx.surf.draw_text(
            ctx.gfx,
            names[i],
            px + 10.0,
            py + 4.5,
            cw - 20.0,
            14.0,
            9.5,
            FontWeight::Medium,
            TextAlign::Left,
            if is_next { gold } else { Color::rgba(255, 255, 255, 0.52) },
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &PrayerSchedule::fmt_min(ctx.prayer.times_min[i]),
            px + 10.0,
            py + 18.0,
            cw - 20.0,
            20.0,
            14.5,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
        if is_next {
            ctx.surf.draw_text(
                ctx.gfx,
                &format!("{}h{}m", mins_left / 60, mins_left % 60),
                px + 48.0,
                py + 5.0,
                cw - 56.0,
                14.0,
                9.0,
                FontWeight::SemiBold,
                TextAlign::Right,
                gold,
                false,
            );
            let _ = next_min;
        }
    }
}

// =========================================================================
// Special Floating Capsules: Selected Text & Smart OCR
// =========================================================================

fn draw_sel_ask(ctx: &PageRenderCtx, ox: f32, oy: f32, w: f32, h: f32, hits: &mut Vec<HitZone>) {
    let blink = if (ctx.anim_time % 4.4) > 4.26 { 0.16 } else { 1.0 };
    if ctx.sel_ask.busy {
        ctx.surf.draw_petal_spinner(ox + 26.0, oy + 24.0, ctx.anim_time * 360.0, 0.92, 1.0);
    } else {
        ctx.surf.draw_mascot_eyes(ox + 26.0, oy + 24.0, 18.0, 0.88, blink, 0.0, 0.0, 0.0);
    }

    ctx.surf.draw_text(
        ctx.gfx,
        &format!("Selected text · {} chars", ctx.sel_ask.selected_text.chars().count()),
        ox + 50.0,
        oy + 12.0,
        320.0,
        24.0,
        13.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        Color::rgb(255, 255, 255),
        false,
    );
    ctx.surf.fill_circle(ox + w - 24.0, oy + 24.0, 12.0, Color::rgba(255, 255, 255, 0.08));
    ctx.surf.draw_line(ox + w - 27.8, oy + 20.2, ox + w - 20.2, oy + 27.8, 1.5, Color::rgba(255, 255, 255, 0.75));
    ctx.surf.draw_line(ox + w - 27.8, oy + 27.8, ox + w - 20.2, oy + 20.2, 1.5, Color::rgba(255, 255, 255, 0.75));
    hits.push(HitZone { x: ox + w - 38.0, y: oy + 10.0, w: 28.0, h: 28.0, action: PageAction::SelClose });

    let actions = [
        SelAction::Answer,
        SelAction::FixWriting,
        SelAction::Reply,
        SelAction::Explain,
        SelAction::Summarize,
        SelAction::Translate,
    ];
    let bw = (w - 50.0) / 6.0;
    for (i, &act) in actions.iter().enumerate() {
        let bx = ox + 20.0 + i as f32 * (bw + 2.0);
        let active = ctx.sel_ask.action == Some(act);
        ctx.surf.fill_round_rect(
            bx,
            oy + 48.0,
            bw,
            24.0,
            12.0,
            if active { Color::rgb(10, 132, 255) } else { Color::rgba(255, 255, 255, 0.10) },
        );
        ctx.surf.draw_text(
            ctx.gfx,
            act.label(),
            bx,
            oy + 48.0,
            bw,
            24.0,
            10.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgb(255, 255, 255),
            false,
        );
        hits.push(HitZone { x: bx, y: oy + 48.0, w: bw, h: 24.0, action: PageAction::SelRun(act) });
    }

    let body = if ctx.sel_ask.busy {
        "Thinking…"
    } else if let Some(err) = &ctx.sel_ask.error {
        err.as_str()
    } else if !ctx.sel_ask.result_text.is_empty() {
        ctx.sel_ask.result_text.as_str()
    } else {
        ctx.sel_ask.selected_text.as_str()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        body,
        ox + 24.0,
        oy + 82.0,
        w - 48.0,
        (h - 118.0).max(28.0),
        13.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.92),
        true,
    );

    if !ctx.sel_ask.result_text.is_empty() {
        let fy = oy + h - 32.0;
        ctx.surf.fill_round_rect(ox + 24.0, fy, 70.0, 22.0, 11.0, Color::rgb(10, 132, 255));
        ctx.surf.draw_text(ctx.gfx, "Replace", ox + 24.0, fy, 70.0, 22.0, 11.0, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
        hits.push(HitZone { x: ox + 24.0, y: fy, w: 70.0, h: 22.0, action: PageAction::SelReplace });

        ctx.surf.fill_round_rect(ox + 100.0, fy, 58.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.13));
        ctx.surf.draw_text(ctx.gfx, "Copy", ox + 100.0, fy, 58.0, 22.0, 11.0, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
        hits.push(HitZone { x: ox + 100.0, y: fy, w: 58.0, h: 22.0, action: PageAction::SelCopy });
    }
}

fn draw_ocr_result(ctx: &PageRenderCtx, ox: f32, oy: f32, w: f32, h: f32, hits: &mut Vec<HitZone>) {
    let blink = if (ctx.anim_time % 4.4) > 4.26 { 0.16 } else { 1.0 };
    if ctx.ocr_res.busy {
        ctx.surf.draw_petal_spinner(ox + 26.0, oy + 24.0, ctx.anim_time * 360.0, 0.92, 1.0);
    } else {
        ctx.surf.draw_mascot_eyes(ox + 26.0, oy + 24.0, 18.0, 0.88, blink, 0.0, 0.0, 0.0);
    }

    let hdr = if ctx.ocr_res.busy {
        "Scanning screen area…"
    } else if ctx.ocr_res.error.is_some() {
        "Smart OCR"
    } else {
        "Smart OCR · Copied to clipboard"
    };
    ctx.surf.draw_text(ctx.gfx, hdr, ox + 50.0, oy + 12.0, 320.0, 24.0, 13.5, FontWeight::SemiBold, TextAlign::Left, Color::rgb(255, 255, 255), false);

    ctx.surf.fill_circle(ox + w - 24.0, oy + 24.0, 12.0, Color::rgba(255, 255, 255, 0.08));
    ctx.surf.draw_line(ox + w - 27.8, oy + 20.2, ox + w - 20.2, oy + 27.8, 1.5, Color::rgba(255, 255, 255, 0.75));
    ctx.surf.draw_line(ox + w - 27.8, oy + 27.8, ox + w - 20.2, oy + 20.2, 1.5, Color::rgba(255, 255, 255, 0.75));
    hits.push(HitZone { x: ox + w - 38.0, y: oy + 10.0, w: 28.0, h: 28.0, action: PageAction::OcrClose });

    let body = if ctx.ocr_res.busy {
        "Reading text offline using Windows OCR…"
    } else if let Some(e) = &ctx.ocr_res.error {
        e.as_str()
    } else {
        ctx.ocr_res.text.as_str()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        body,
        ox + 24.0,
        oy + 52.0,
        w - 48.0,
        (h - 92.0).max(28.0),
        13.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.92),
        true,
    );

    if !ctx.ocr_res.text.is_empty() {
        let fy = oy + h - 32.0;
        ctx.surf.fill_round_rect(ox + 24.0, fy, 58.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.13));
        ctx.surf.draw_text(ctx.gfx, "Copy", ox + 24.0, fy, 58.0, 22.0, 11.0, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
        hits.push(HitZone { x: ox + 24.0, y: fy, w: 58.0, h: 22.0, action: PageAction::OcrCopy });

        ctx.surf.fill_round_rect(ox + 88.0, fy, 88.0, 22.0, 11.0, Color::rgba(255, 255, 255, 0.13));
        ctx.surf.draw_text(ctx.gfx, "Save as note", ox + 88.0, fy, 88.0, 22.0, 11.0, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
        hits.push(HitZone { x: ox + 88.0, y: fy, w: 88.0, h: 22.0, action: PageAction::OcrSaveNote });

        ctx.surf.fill_round_rect(ox + 182.0, fy, 88.0, 22.0, 11.0, Color::rgb(10, 132, 255));
        ctx.surf.draw_text(ctx.gfx, "Ask AI about", ox + 182.0, fy, 88.0, 22.0, 11.0, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
        hits.push(HitZone { x: ox + 182.0, y: fy, w: 88.0, h: 22.0, action: PageAction::OcrAskAbout });
    }
}

// =========================================================================
// 1:1 Detached Floating Notch Notes Editor (`assets_new14.js` `drawNote`)
// =========================================================================

fn measure_text_width(gfx: &GfxContext, txt: &str, size: f32, weight: FontWeight) -> f32 {
    if txt.is_empty() {
        return 0.0;
    }
    let Some(fmt) = gfx.text_format(size, weight, TextAlign::Left, false) else {
        return txt.len() as f32 * size * 0.52;
    };
    let Some(layout) = gfx.text_layout(txt, &fmt, 1200.0, 40.0) else {
        return txt.len() as f32 * size * 0.52;
    };
    let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
    unsafe {
        let _ = layout.GetMetrics(&mut metrics);
    }
    metrics.widthIncludingTrailingWhitespace
}

fn draw_note_editor(
    ctx: &PageRenderCtx,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    ne: &NoteEditorView,
    hits: &mut Vec<HitZone>,
) {
    let accent = NOTE_COLORS[ne.color % 5].0;
    let dark_ink = Color::rgb(28, 22, 2);
    let cy_top = oy + 24.0;

    // 1. Header: mini colored note icon + editable title + top-right 3 glass buttons
    ctx.surf.draw_mini_note_icon(ox + 24.0, oy + 16.0, 14.0, 16.0, 3.0, accent);

    let title_x = ox + 44.0;
    let title_w = 296.0;
    if ne.title.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            "Title",
            title_x,
            oy + 12.0,
            title_w,
            24.0,
            15.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.32),
            false,
        );
    } else {
        ctx.surf.draw_text(
            ctx.gfx,
            ne.title,
            title_x,
            oy + 12.0,
            title_w,
            24.0,
            15.0,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(255, 255, 255),
            false,
        );
    }
    if ne.focus_title && ne.caret_on {
        let prefix: String = ne.title.chars().take(ne.cursor_char).collect();
        let tw = measure_text_width(ctx.gfx, &prefix, 15.0, FontWeight::SemiBold);
        ctx.surf.fill_round_rect((title_x + tw + 1.0).min(title_x + title_w - 4.0), oy + 15.0, 1.6, 18.0, 0.8, accent);
    }
    hits.push(HitZone {
        x: title_x - 20.0,
        y: oy + 6.0,
        w: title_w + 16.0,
        h: 34.0,
        action: PageAction::NoteEdFocusTitle(true),
    });

    // Top-right 3 circular glass buttons: color dot (364), pin (394), trash (424)
    for k in 0..3 {
        let bx = ox + 424.0 - (k as f32) * 30.0;
        ctx.surf.fill_circle(bx, cy_top, 12.0, Color::rgba(255, 255, 255, 0.07));
        ctx.surf.stroke_round_rect_rim(bx - 12.0, cy_top - 12.0, 24.0, 24.0, 12.0, 0.8, 0.9);
        let action = match k {
            0 => {
                ctx.surf.draw_trash_icon(ctx.gfx, bx, cy_top, Color::rgba(255, 255, 255, 0.85));
                PageAction::NoteEdDelete
            }
            1 => {
                ctx.surf.draw_pin_icon(
                    ctx.gfx,
                    bx,
                    cy_top,
                    if ne.pin { accent } else { Color::rgba(255, 255, 255, 0.62) },
                    ne.pin,
                );
                PageAction::NoteEdTogglePin
            }
            _ => {
                ctx.surf.fill_circle(bx, cy_top, 5.2, accent);
                PageAction::NoteEdCycleColor
            }
        };
        hits.push(HitZone { x: bx - 13.0, y: cy_top - 13.0, w: 26.0, h: 26.0, action });
    }

    // 2. Optional inline AI Summary / Tools Card (`y = oy + 48`, shimmer wave + actions)
    let ai_visible = ne.ai_loading || !ne.ai_result.is_empty() || ne.ai_err.is_some();
    let ai_h: f32 = if !ai_visible {
        0.0
    } else if ne.ai_loading {
        48.0
    } else {
        let text_len = ne.ai_err.unwrap_or(ne.ai_result).chars().count();
        let est_lines = ((text_len as f32 / 56.0).ceil() as usize).clamp(1, 5);
        44.0 + est_lines as f32 * 17.0
    };

    if ai_visible {
        let ax = ox + 18.0;
        let ay = oy + 48.0;
        let aw = w - 36.0;
        let ch = ai_h - 6.0;
        ctx.surf.fill_round_rect(ax, ay, aw, ch, 12.0, Color::rgba(76, 56, 242, 0.16));
        if ctx.surf.push_round_clip(ctx.gfx, ax, ay, aw, ch, 12.0) {
            let phase = (ctx.anim_time * 0.55) % 1.0;
            let sx = ax - aw * 0.4 + phase * aw * 1.8;
            let grad = [
                GradStop { pos: 0.0, color: Color::rgba(115, 64, 255, 0.0) },
                GradStop { pos: 0.35, color: Color::rgba(143, 64, 255, if ne.ai_loading { 0.36 } else { 0.14 }) },
                GradStop { pos: 0.58, color: Color::rgba(199, 89, 255, if ne.ai_loading { 0.28 } else { 0.10 }) },
                GradStop { pos: 0.78, color: Color::rgba(51, 115, 255, if ne.ai_loading { 0.24 } else { 0.08 }) },
                GradStop { pos: 1.0, color: Color::rgba(51, 115, 255, 0.0) },
            ];
            ctx.surf.fill_round_rect_grad(
                sx - aw * 0.45,
                ay,
                aw * 0.9,
                ch,
                0.0,
                sx - aw * 0.45,
                ay,
                sx + aw * 0.45,
                ay + ch,
                &grad,
            );
            ctx.surf.pop_clip();
        }
        ctx.surf.stroke_round_rect_rim(ax, ay, aw, ch, 12.0, 0.85, 0.9);
        ctx.surf.draw_petal_mark(
            ax + 18.0,
            ay + 18.0,
            0.78,
            if ne.ai_loading { ctx.anim_time * 2.6 } else { 0.0 },
            ctx.anim_time,
            ne.ai_loading,
            0.95,
        );
        let hdr_lbl = if ne.ai_loading {
            "Thinking..."
        } else if ne.ai_label.is_empty() {
            "Summary"
        } else {
            ne.ai_label
        };
        ctx.surf.draw_text(
            ctx.gfx,
            hdr_lbl,
            ax + 32.0,
            ay + 9.0,
            150.0,
            18.0,
            10.0,
            FontWeight::Medium,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.65),
            false,
        );

        // Close X
        ctx.surf.fill_circle(ax + aw - 14.0, ay + 18.0, 9.0, Color::rgba(255, 255, 255, 0.08));
        ctx.surf.draw_line(ax + aw - 16.7, ay + 15.3, ax + aw - 11.3, ay + 20.7, 1.3, Color::rgba(255, 255, 255, 0.8));
        ctx.surf.draw_line(ax + aw - 16.7, ay + 20.7, ax + aw - 11.3, ay + 15.3, 1.3, Color::rgba(255, 255, 255, 0.8));
        hits.push(HitZone {
            x: ax + aw - 25.0,
            y: ay + 7.0,
            w: 22.0,
            h: 22.0,
            action: PageAction::NoteEdAiClose,
        });

        if !ne.ai_loading {
            if !ne.ai_result.is_empty() {
                // Add to note (accent pill) + Copy pill
                let c_x = ax + aw - 76.0;
                ctx.surf.fill_round_rect(c_x, ay + 8.0, 48.0, 20.0, 10.0, Color::rgba(255, 255, 255, 0.11));
                ctx.surf.draw_text(ctx.gfx, "Copy", c_x, ay + 8.0, 48.0, 20.0, 10.5, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
                hits.push(HitZone { x: c_x, y: ay + 8.0, w: 48.0, h: 20.0, action: PageAction::NoteEdAiCopy });

                let a_x = c_x - 86.0;
                ctx.surf.fill_round_rect(a_x, ay + 8.0, 80.0, 20.0, 10.0, accent);
                ctx.surf.draw_text(ctx.gfx, "Add to note", a_x, ay + 8.0, 80.0, 20.0, 10.5, FontWeight::SemiBold, TextAlign::Center, dark_ink, false);
                hits.push(HitZone { x: a_x, y: ay + 8.0, w: 80.0, h: 20.0, action: PageAction::NoteEdAiApply });
            }
            let rtxt = ne.ai_err.unwrap_or(ne.ai_result);
            ctx.surf.draw_text(
                ctx.gfx,
                rtxt,
                ax + 14.0,
                ay + 34.0,
                aw - 28.0,
                (ch - 38.0).max(18.0),
                12.0,
                FontWeight::Regular,
                TextAlign::Left,
                if ne.ai_err.is_some() { Color::rgb(255, 130, 130) } else { Color::rgba(255, 255, 255, 0.92) },
                true,
            );
        }
    }

    // 3. Body lines area (`y = oy + 48 + ai_h .. oy + h - 46`)
    let body_top = oy + 48.0 + ai_h;
    let body_h = (h - 94.0 - ai_h).max(40.0);
    if ctx.surf.push_round_clip(ctx.gfx, ox + 14.0, body_top, w - 28.0, body_h, 4.0) {
        if ne.body.is_empty() {
            ctx.surf.draw_text(
                ctx.gfx,
                "Start typing here…",
                ox + 24.0,
                body_top,
                w - 48.0,
                22.0,
                12.5,
                FontWeight::Regular,
                TextAlign::Left,
                Color::rgba(255, 255, 255, 0.30),
                false,
            );
            if !ne.focus_title && ne.caret_on {
                ctx.surf.fill_round_rect(ox + 24.0, body_top + 2.0, 1.6, 15.0, 0.8, accent);
            }
        } else {
            let line_h = 21.7_f32;
            let raw_lines: Vec<&str> = ne.body.split('\n').collect();
            let max_vis = ((body_h / line_h).floor() as usize).max(1);
            // Locate line containing caret
            let mut char_acc = 0usize;
            let mut caret_line = raw_lines.len().saturating_sub(1);
            let mut caret_col = 0usize;
            for (li, l) in raw_lines.iter().enumerate() {
                let lc = l.chars().count();
                if ne.cursor_char <= char_acc + lc {
                    caret_line = li;
                    caret_col = ne.cursor_char.saturating_sub(char_acc);
                    break;
                }
                char_acc += lc + 1;
            }
            let scroll_skip = caret_line.saturating_sub(max_vis.saturating_sub(1));

            for (vis_idx, line_idx) in (scroll_skip..raw_lines.len().min(scroll_skip + max_vis + 1)).enumerate() {
                let l = raw_lines[line_idx];
                let ly = body_top + vis_idx as f32 * line_h;
                let (x_text, shown_slice) = if let Some(rest) = l.strip_prefix("[x] ").or_else(|| l.strip_prefix("[X] ")) {
                    ctx.surf.fill_circle(ox + 32.0, ly + 9.5, 6.0, Color::rgb(48, 199, 89));
                    ctx.surf.draw_polyline(
                        ctx.gfx,
                        &[(ox + 29.0, ly + 9.6), (ox + 31.2, ly + 11.8), (ox + 35.0, ly + 7.2)],
                        1.6,
                        Color::rgb(0, 0, 0),
                        false,
                        true,
                    );
                    hits.push(HitZone {
                        x: ox + 22.0,
                        y: ly,
                        w: 18.0,
                        h: line_h,
                        action: PageAction::NoteEdToggleChecklist(line_idx),
                    });
                    (ox + 46.0, rest)
                } else if let Some(rest) = l.strip_prefix("[ ] ") {
                    ctx.surf.stroke_round_rect(ox + 26.0, ly + 3.5, 12.0, 12.0, 6.0, 1.4, Color::rgba(255, 255, 255, 0.42));
                    hits.push(HitZone {
                        x: ox + 22.0,
                        y: ly,
                        w: 18.0,
                        h: line_h,
                        action: PageAction::NoteEdToggleChecklist(line_idx),
                    });
                    (ox + 46.0, rest)
                } else if let Some(rest) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                    ctx.surf.fill_circle(ox + 32.0, ly + 9.5, 2.7, accent);
                    (ox + 46.0, rest)
                } else {
                    (ox + 24.0, l)
                };

                ctx.surf.draw_text(
                    ctx.gfx,
                    shown_slice,
                    x_text,
                    ly,
                    w - (x_text - ox) - 22.0,
                    20.0,
                    12.5,
                    FontWeight::Regular,
                    TextAlign::Left,
                    Color::rgb(255, 255, 255),
                    false,
                );

                if !ne.focus_title && ne.caret_on && line_idx == caret_line {
                    let prefix_full: String = l.chars().take(caret_col).collect();
                    let stripped = if l.starts_with("[ ] ") || l.starts_with("[x] ") || l.starts_with("[X] ") {
                        prefix_full.chars().skip(4).collect::<String>()
                    } else if l.starts_with("- ") || l.starts_with("* ") {
                        prefix_full.chars().skip(2).collect::<String>()
                    } else {
                        prefix_full
                    };
                    let tw = measure_text_width(ctx.gfx, &stripped, 12.5, FontWeight::Regular);
                    ctx.surf.fill_round_rect((x_text + tw).min(ox + w - 24.0), ly + 2.0, 1.6, 15.0, 0.8, accent);
                }
            }
        }
        ctx.surf.pop_clip();
    }
    hits.push(HitZone {
        x: ox + 20.0,
        y: body_top,
        w: w - 40.0,
        h: body_h,
        action: PageAction::NoteEdFocusTitle(false),
    });

    // 4. Footer toolbar (`fy = oy + h - 24`)
    let fy = oy + h - 24.0;
    if !ne.ai_bar_open {
        // Left: `Aa` pill + status timestamp (`· Saved`)
        ctx.surf.fill_circle(ox + 32.0, fy, 12.0, Color::rgba(255, 255, 255, 0.07));
        ctx.surf.stroke_round_rect_rim(ox + 20.0, fy - 12.0, 24.0, 24.0, 12.0, 0.8, 0.9);
        ctx.surf.draw_text(
            ctx.gfx,
            "Aa",
            ox + 20.0,
            fy - 12.0,
            24.0,
            24.0,
            11.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.9),
            false,
        );
        hits.push(HitZone {
            x: ox + 19.0,
            y: fy - 13.0,
            w: 26.0,
            h: 26.0,
            action: PageAction::NoteEdToggleFormat,
        });

        let lbl = if ne.edited_label.is_empty() { "New note" } else { ne.edited_label };
        let lw = measure_text_width(ctx.gfx, lbl, 9.5, FontWeight::Regular);
        ctx.surf.draw_text(
            ctx.gfx,
            lbl,
            ox + 50.0,
            fy - 10.0,
            140.0,
            20.0,
            9.5,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.42),
            false,
        );
        if ne.saved_flash {
            ctx.surf.draw_text(
                ctx.gfx,
                " · Saved",
                ox + 50.0 + lw,
                fy - 10.0,
                70.0,
                20.0,
                9.5,
                FontWeight::SemiBold,
                TextAlign::Left,
                Color::rgb(48, 209, 88),
                false,
            );
        }

        // Right: Done pill (`accent`) + Ask AI purple-blue outline pill
        let d_w = 56.0;
        let d0 = ox + 436.0 - d_w;
        ctx.surf.fill_round_rect(d0, fy - 12.0, d_w, 24.0, 12.0, accent);
        ctx.surf.draw_text(ctx.gfx, "Done", d0, fy - 12.0, d_w, 24.0, 11.5, FontWeight::SemiBold, TextAlign::Center, dark_ink, false);
        hits.push(HitZone { x: d0, y: fy - 13.0, w: d_w, h: 26.0, action: PageAction::NoteEdDone });

        let a_w = 88.0;
        let a1 = d0 - 8.0;
        let a0 = a1 - a_w;
        ctx.surf.fill_round_rect(a0, fy - 12.0, a_w, 24.0, 12.0, Color::rgb(23, 20, 33));
        let ai_grad = [
            GradStop { pos: 0.0, color: Color::rgba(168, 107, 255, 0.30) },
            GradStop { pos: 0.55, color: Color::rgba(115, 107, 255, 0.25) },
            GradStop { pos: 1.0, color: Color::rgba(64, 158, 255, 0.30) },
        ];
        ctx.surf.fill_round_rect_grad(a0, fy - 12.0, a_w, 24.0, 12.0, a0, fy - 12.0, a1, fy + 12.0, &ai_grad);
        ctx.surf.stroke_round_rect(a0 + 0.5, fy - 11.5, a_w - 1.0, 23.0, 11.5, 1.0, Color::rgba(140, 125, 255, 0.82));
        ctx.surf.draw_petal_mark(a0 + 15.0, fy, 0.90, 0.0, 0.0, false, 1.0);
        ctx.surf.draw_text(ctx.gfx, "Ask AI", a0 + 24.0, fy - 12.0, a_w - 28.0, 24.0, 11.5, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
        hits.push(HitZone { x: a0, y: fy - 13.0, w: a_w, h: 26.0, action: PageAction::NoteEdToggleAiBar });
    } else {
        // Inline Ask AI tool strip: Summarize | Fix writing | Make checklist | Translate | X
        let tools = [
            ("Summarize", "sum", 82.0),
            ("Fix writing", "fix", 84.0),
            ("Checklist", "list", 72.0),
            ("Translate", "tr", 74.0),
        ];
        let mut bx = ox + 20.0;
        for (lbl, cmd, bw) in tools {
            ctx.surf.fill_round_rect(bx, fy - 12.0, bw, 24.0, 12.0, Color::rgba(255, 255, 255, 0.09));
            ctx.surf.stroke_round_rect_rim(bx, fy - 12.0, bw, 24.0, 12.0, 0.8, 0.85);
            ctx.surf.draw_text(ctx.gfx, lbl, bx, fy - 12.0, bw, 24.0, 11.0, FontWeight::SemiBold, TextAlign::Center, Color::rgb(255, 255, 255), false);
            hits.push(HitZone { x: bx, y: fy - 13.0, w: bw, h: 26.0, action: PageAction::NoteEdRunAi(cmd) });
            bx += bw + 6.0;
        }
        let cx_btn = ox + 424.0;
        ctx.surf.fill_circle(cx_btn, fy, 12.0, Color::rgba(255, 255, 255, 0.09));
        ctx.surf.stroke_round_rect_rim(cx_btn - 12.0, fy - 12.0, 24.0, 24.0, 12.0, 0.8, 0.85);
        ctx.surf.draw_line(cx_btn - 3.5, fy - 3.5, cx_btn + 3.5, fy + 3.5, 1.4, Color::rgba(255, 255, 255, 0.85));
        ctx.surf.draw_line(cx_btn - 3.5, fy + 3.5, cx_btn + 3.5, fy - 3.5, 1.4, Color::rgba(255, 255, 255, 0.85));
        hits.push(HitZone { x: cx_btn - 13.0, y: fy - 13.0, w: 26.0, h: 26.0, action: PageAction::NoteEdToggleAiBar });
    }
}
