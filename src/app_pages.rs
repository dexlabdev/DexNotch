use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::ask::AskState;
use crate::clipboard::ClipboardHistory;
use crate::config::{AiProvider, PageId, Settings};
use crate::gcal::{local_today_ymd, weekday_of, GcalState};
use crate::gfx::{Color, FontWeight, GfxContext, TextAlign, WindowSurface};
use crate::lyrics::LyricsState;
use crate::media::MediaSnapshot;
use crate::notes::{NotesStore, NOTE_COLORS};
use crate::notif::NotifState;
use crate::ocr::OcrResultState;
use crate::pomo::Pomodoro;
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
    OpenSettings,
    CollapseNotch,
    MediaPrev,
    MediaToggle,
    MediaNext,
    MediaSeek(f32),
    ToggleLyricCard,
    ClearNotifs,
    TodoToggle(u64),
    TodoDelete(u64),
    TodoAddPrompt,
    TodoToggleCalView,
    NoteOpen(u64),
    NoteNew,
    NotePin(u64),
    NoteDelete(u64),
    PomoToggle,
    PomoReset,
    PomoSkip,
    WaterDrink(i32),
    WaterRefill,
    ShelfOpen(usize),
    ShelfRemove(usize),
    ShelfClear,
    ClipCopy(usize),
    ClipPin(usize),
    ClipClear,
    ShelfTab(usize), // 0=files, 1=clipboard
    WidgetCycleLeft,
    WidgetCycleRight,
    AskFocusInput,
    AskSubmit,
    AskToggleTranslate,
    AskCycleTargetLang,
    AskCopyAnswer,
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
}

pub struct PageRenderCtx<'a> {
    pub gfx: &'a GfxContext,
    pub surf: &'a WindowSurface,
    pub settings: &'a Settings,
    pub media: &'a MediaSnapshot,
    pub art_bmp: Option<&'a ID2D1Bitmap1>,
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
    pub todo_input_mode: bool,
    pub todo_input_buf: &'a str,
    pub sel_ask: &'a SelAskState,
    pub ocr_res: &'a OcrResultState,
    pub lyric_card_open: bool,
    pub scroll_offset: f32,
}

pub fn draw_expanded_page(
    ctx: &PageRenderCtx,
    page: PageId,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    // Check special overlay modes inside expanded notch first (Selected Text AI or Smart OCR result)
    if ctx.sel_ask.active {
        draw_sel_ask(ctx, x, y, w, h, hits);
        return;
    }
    if ctx.ocr_res.active {
        draw_ocr_result(ctx, x, y, w, h, hits);
        return;
    }

    match page {
        PageId::Player => draw_player(ctx, x, y, w, h, hits),
        PageId::Today => draw_today(ctx, x, y, w, h, hits),
        PageId::Todo => draw_todo(ctx, x, y, w, h, hits),
        PageId::Notes => draw_notes(ctx, x, y, w, h, hits),
        PageId::Pomodoro => draw_pomodoro(ctx, x, y, w, h, hits),
        PageId::Water => draw_water(ctx, x, y, w, h, hits),
        PageId::Shelf => draw_shelf(ctx, x, y, w, h, hits),
        PageId::Widgets => draw_widgets(ctx, x, y, w, h, hits),
        PageId::Ask => draw_ask(ctx, x, y, w, h, hits),
        PageId::Prayer => draw_prayer(ctx, x, y, w, h, hits),
    }
}

fn accent() -> Color {
    Color::rgb(46, 216, 198)
}

fn draw_btn(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    bg: Color,
    fg: Color,
    label: &str,
    size: f32,
    action: PageAction,
    hits: &mut Vec<HitZone>,
) {
    ctx.surf.fill_round_rect(x, y, w, h, r, bg);
    ctx.surf.draw_text(
        ctx.gfx,
        label,
        x,
        y,
        w,
        h,
        size,
        FontWeight::SemiBold,
        TextAlign::Center,
        fg,
        false,
    );
    hits.push(HitZone { x, y, w, h, action });
}

fn draw_player(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let art_sz = (h - 28.0).clamp(64.0, 96.0);
    let ax = x + 6.0;
    let ay = y + 4.0;
    if let Some(bmp) = ctx.art_bmp {
        if ctx.surf.push_round_clip(ctx.gfx, ax, ay, art_sz, art_sz, 14.0) {
            ctx.surf.draw_bitmap(bmp, ax, ay, art_sz, art_sz, 1.0);
            ctx.surf.pop_clip();
        }
    } else {
        ctx.surf
            .fill_round_rect(ax, ay, art_sz, art_sz, 14.0, Color::rgba(255, 255, 255, 0.08));
        ctx.surf.draw_text(
            ctx.gfx,
            "♪",
            ax,
            ay,
            art_sz,
            art_sz,
            28.0,
            FontWeight::Bold,
            TextAlign::Center,
            accent(),
            false,
        );
    }

    let tx = ax + art_sz + 14.0;
    let tw = w - art_sz - 28.0;

    if !ctx.media.active {
        ctx.surf.draw_text(
            ctx.gfx,
            "Nothing playing",
            tx,
            ay + 12.0,
            tw,
            24.0,
            15.0,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(240, 244, 252),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            "Play music in Spotify, YouTube, or any media app to control it here.",
            tx,
            ay + 38.0,
            tw,
            40.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.55),
            true,
        );
        return;
    }

    ctx.surf.draw_text(
        ctx.gfx,
        &ctx.media.title,
        tx,
        ay,
        tw - 78.0,
        22.0,
        14.5,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(248, 250, 255),
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &ctx.media.artist,
        tx,
        ay + 22.0,
        tw - 78.0,
        18.0,
        12.0,
        FontWeight::Medium,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.65),
        false,
    );

    // Floating lyrics toggle pill
    draw_btn(
        ctx,
        x + w - 78.0,
        ay + 2.0,
        70.0,
        24.0,
        12.0,
        if ctx.lyric_card_open {
            accent()
        } else {
            Color::rgba(255, 255, 255, 0.10)
        },
        if ctx.lyric_card_open {
            Color::rgb(10, 14, 20)
        } else {
            Color::rgb(235, 240, 248)
        },
        "Lyrics",
        11.0,
        PageAction::ToggleLyricCard,
        hits,
    );

    // Synced lyric line
    let pos = ctx.media.estimated_pos_ms();
    let lyric_txt = if !ctx.settings.lyrics {
        ""
    } else if ctx.lyrics.loading {
        "Loading lyrics..."
    } else if let Some((_, line)) = ctx.lyrics.current_line(pos, ctx.settings.lyrics_earlier) {
        line
    } else if let Some(first) = ctx.lyrics.plain.first() {
        first.as_str()
    } else {
        ctx.lyrics.error.as_deref().unwrap_or("")
    };
    if !lyric_txt.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            lyric_txt,
            tx,
            ay + 44.0,
            tw,
            20.0,
            11.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            Color::rgb(110, 235, 220),
            false,
        );
    }

    // Scrubber bar
    let bar_y = ay + art_sz - 12.0;
    let bar_w = tw;
    let frac = if ctx.media.dur_ms > 0 {
        (pos as f32 / ctx.media.dur_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ctx.surf
        .fill_round_rect(tx, bar_y, bar_w, 5.0, 2.5, Color::rgba(255, 255, 255, 0.14));
    ctx.surf
        .fill_round_rect(tx, bar_y, (bar_w * frac).max(4.0), 5.0, 2.5, accent());
    hits.push(HitZone {
        x: tx,
        y: bar_y - 6.0,
        w: bar_w,
        h: 17.0,
        action: PageAction::MediaSeek(frac),
    });

    // Transport buttons
    let ctrl_y = y + h - 30.0;
    let mid_x = x + w / 2.0;
    draw_btn(
        ctx,
        mid_x - 70.0,
        ctrl_y,
        36.0,
        26.0,
        13.0,
        Color::rgba(255, 255, 255, 0.08),
        Color::rgb(245, 248, 255),
        "⏮",
        13.0,
        PageAction::MediaPrev,
        hits,
    );
    draw_btn(
        ctx,
        mid_x - 22.0,
        ctrl_y - 2.0,
        44.0,
        30.0,
        15.0,
        accent(),
        Color::rgb(10, 14, 20),
        if ctx.media.playing { "⏸" } else { "▶" },
        14.0,
        PageAction::MediaToggle,
        hits,
    );
    draw_btn(
        ctx,
        mid_x + 34.0,
        ctrl_y,
        36.0,
        26.0,
        13.0,
        Color::rgba(255, 255, 255, 0.08),
        Color::rgb(245, 248, 255),
        "⏭",
        13.0,
        PageAction::MediaNext,
        hits,
    );
}

fn draw_today(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let st = unsafe { GetLocalTime() };
    let header = format!(
        "Today  •  {:02}:{:02}  •  {} tasks left",
        st.wHour,
        st.wMinute,
        ctx.todo.pending_today_count()
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &header,
        x + 4.0,
        y,
        w - 72.0,
        22.0,
        13.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(245, 248, 255),
        false,
    );

    if !ctx.notifs.items.is_empty() {
        draw_btn(
            ctx,
            x + w - 64.0,
            y,
            58.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgba(255, 255, 255, 0.85),
            "Clear",
            11.0,
            PageAction::ClearNotifs,
            hits,
        );
    }

    if ctx.notifs.items.is_empty() {
        let msg = if ctx.notifs.listener_ok {
            "You're all caught up — no new notifications"
        } else {
            "Notifications ready (enable Windows notification access in Settings -> Privacy if empty)"
        };
        ctx.surf.draw_text(
            ctx.gfx,
            msg,
            x + 8.0,
            y + 36.0,
            w - 16.0,
            h - 46.0,
            12.5,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.55),
            true,
        );
        return;
    }

    let mut ry = y + 28.0;
    for item in ctx.notifs.items.iter().take(3) {
        if ry + 34.0 > y + h {
            break;
        }
        ctx.surf
            .fill_round_rect(x + 4.0, ry, w - 8.0, 34.0, 9.0, Color::rgba(255, 255, 255, 0.06));
        let preview = if ctx.settings.notification_preview && !item.body.is_empty() {
            format!("{} — {}", item.title, item.body)
        } else if !item.title.is_empty() {
            item.title.clone()
        } else {
            "New notification".into()
        };
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("[{}] {}", item.app, preview),
            x + 12.0,
            ry,
            w - 68.0,
            34.0,
            11.5,
            FontWeight::Medium,
            TextAlign::Left,
            Color::rgb(235, 240, 248),
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &item.time_str,
            x + w - 54.0,
            ry,
            42.0,
            34.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Right,
            Color::rgba(255, 255, 255, 0.45),
            false,
        );
        ry += 38.0;
    }
}

fn draw_todo(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let today_str = today_yyyy_mm_dd();
    let tasks = ctx.todo.today_tasks();
    let cal_events = ctx.gcal.events_for_date(&today_str);

    ctx.surf.draw_text(
        ctx.gfx,
        &format!("To-do ({})  •  Events ({})", tasks.len(), cal_events.len()),
        x + 4.0,
        y,
        w - 140.0,
        22.0,
        13.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(245, 248, 255),
        false,
    );

    draw_btn(
        ctx,
        x + w - 130.0,
        y,
        62.0,
        22.0,
        11.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(230, 238, 248),
        if ctx.settings.calendar_week { "Week" } else { "Month" },
        10.5,
        PageAction::TodoToggleCalView,
        hits,
    );
    draw_btn(
        ctx,
        x + w - 62.0,
        y,
        58.0,
        22.0,
        11.0,
        accent(),
        Color::rgb(10, 14, 20),
        "+ Add",
        11.0,
        PageAction::TodoAddPrompt,
        hits,
    );

    // Inline quick-add input bar if active
    let mut list_y = y + 28.0;
    if ctx.todo_input_mode {
        ctx.surf.fill_round_rect(x + 4.0, list_y, w - 8.0, 26.0, 8.0, Color::rgba(46, 216, 198, 0.15));
        ctx.surf.stroke_round_rect(x + 4.0, list_y, w - 8.0, 26.0, 8.0, 1.0, accent());
        let txt = if ctx.todo_input_buf.is_empty() {
            "Type task (e.g. 'Review PR 14:30') & press Enter..."
        } else {
            ctx.todo_input_buf
        };
        ctx.surf.draw_text(
            ctx.gfx,
            txt,
            x + 12.0,
            list_y,
            w - 24.0,
            26.0,
            11.5,
            FontWeight::Medium,
            TextAlign::Left,
            Color::rgb(245, 250, 255),
            false,
        );
        list_y += 30.0;
    }

    // Left column: tasks, Right column: mini calendar / events
    let left_w = w * 0.60;
    let right_x = x + left_w + 10.0;
    let right_w = w - left_w - 14.0;

    if tasks.is_empty() && cal_events.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            "No tasks left today — enjoy the rest of your day!",
            x + 6.0,
            list_y + 16.0,
            left_w,
            40.0,
            12.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(255, 255, 255, 0.55),
            true,
        );
    } else {
        let mut ry = list_y;
        for t in tasks.iter().take(4) {
            if ry + 24.0 > y + h {
                break;
            }
            ctx.surf.fill_round_rect(x + 4.0, ry, left_w - 6.0, 24.0, 7.0, Color::rgba(255, 255, 255, 0.05));
            let chk = if t.done { "☑" } else { "☐" };
            let title = if t.time.is_empty() {
                format!("{} {}", chk, t.title)
            } else {
                format!("{} [{}] {}", chk, t.time, t.title)
            };
            ctx.surf.draw_text(
                ctx.gfx,
                &title,
                x + 10.0,
                ry,
                left_w - 34.0,
                24.0,
                11.5,
                FontWeight::Medium,
                TextAlign::Left,
                if t.done {
                    Color::rgba(255, 255, 255, 0.4)
                } else {
                    Color::rgb(240, 244, 252)
                },
                false,
            );
            hits.push(HitZone {
                x: x + 4.0,
                y: ry,
                w: left_w - 28.0,
                h: 24.0,
                action: PageAction::TodoToggle(t.id),
            });
            ctx.surf.draw_text(
                ctx.gfx,
                "×",
                x + left_w - 22.0,
                ry,
                20.0,
                24.0,
                12.0,
                FontWeight::Bold,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.45),
                false,
            );
            hits.push(HitZone {
                x: x + left_w - 22.0,
                y: ry,
                w: 20.0,
                h: 24.0,
                action: PageAction::TodoDelete(t.id),
            });
            ry += 27.0;
        }
    }

    // Mini Calendar / Events box on right
    ctx.surf.fill_round_rect(
        right_x,
        list_y,
        right_w,
        (y + h - list_y).max(40.0),
        10.0,
        Color::rgba(255, 255, 255, 0.04),
    );
    let (cy, cm, cd) = local_today_ymd();
    let dow = weekday_of(cy, cm, cd);
    let day_names = ["S", "M", "T", "W", "T", "F", "S"];
    for i in 0..7 {
        let cell_w = right_w / 7.0;
        let cx_cell = right_x + i as f32 * cell_w;
        let is_today = i as i32 == dow;
        if is_today {
            ctx.surf.fill_circle(cx_cell + cell_w / 2.0, list_y + 15.0, 9.0, accent());
        }
        ctx.surf.draw_text(
            ctx.gfx,
            day_names[i],
            cx_cell,
            list_y + 6.0,
            cell_w,
            18.0,
            10.0,
            FontWeight::Bold,
            TextAlign::Center,
            if is_today {
                Color::rgb(10, 14, 20)
            } else {
                Color::rgba(255, 255, 255, 0.6)
            },
            false,
        );
    }
    if let Some(ev) = cal_events.first() {
        ctx.surf.draw_text(
            ctx.gfx,
            &format!("{} {}", ev.time_label, ev.summary),
            right_x + 8.0,
            list_y + 32.0,
            right_w - 16.0,
            40.0,
            11.0,
            FontWeight::Medium,
            TextAlign::Left,
            Color::rgb(110, 235, 220),
            true,
        );
    } else {
        ctx.surf.draw_text(
            ctx.gfx,
            if ctx.gcal.connected {
                "No calendar events today"
            } else {
                "Connect iCal in Settings"
            },
            right_x + 8.0,
            list_y + 34.0,
            right_w - 16.0,
            34.0,
            10.5,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.45),
            true,
        );
    }
}

fn draw_notes(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    ctx.surf.draw_text(
        ctx.gfx,
        &format!("Notes ({})", ctx.notes.notes.len()),
        x + 4.0,
        y,
        w - 80.0,
        22.0,
        13.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(245, 248, 255),
        false,
    );
    draw_btn(
        ctx,
        x + w - 72.0,
        y,
        68.0,
        22.0,
        11.0,
        accent(),
        Color::rgb(10, 14, 20),
        "+ New",
        11.0,
        PageAction::NoteNew,
        hits,
    );

    if ctx.notes.notes.is_empty() {
        ctx.surf.draw_text(
            ctx.gfx,
            "No notes yet. Click + New or press your Quick Note shortcut!",
            x + 8.0,
            y + 36.0,
            w - 16.0,
            h - 46.0,
            12.5,
            FontWeight::Regular,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.55),
            true,
        );
        return;
    }

    let card_w = (w - 18.0) / 3.0;
    let card_h = (h - 32.0).min(104.0);
    for (i, n) in ctx.notes.notes.iter().take(3).enumerate() {
        let cx = x + 4.0 + i as f32 * (card_w + 5.0);
        let cy = y + 28.0;
        let col = NOTE_COLORS[n.color % 5].0;
        ctx.surf
            .fill_round_rect(cx, cy, card_w, card_h, 11.0, col.with_alpha(0.16));
        ctx.surf
            .stroke_round_rect(cx, cy, card_w, card_h, 11.0, 1.0, col.with_alpha(0.45));

        let title = if n.title.is_empty() { "Untitled" } else { &n.title };
        ctx.surf.draw_text(
            ctx.gfx,
            title,
            cx + 8.0,
            cy + 6.0,
            card_w - 36.0,
            20.0,
            12.0,
            FontWeight::Bold,
            TextAlign::Left,
            col,
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            if n.pin { "★" } else { "☆" },
            cx + card_w - 34.0,
            cy + 4.0,
            16.0,
            20.0,
            11.0,
            FontWeight::Bold,
            TextAlign::Center,
            col,
            false,
        );
        hits.push(HitZone {
            x: cx + card_w - 34.0,
            y: cy + 4.0,
            w: 16.0,
            h: 20.0,
            action: PageAction::NotePin(n.id),
        });
        ctx.surf.draw_text(
            ctx.gfx,
            "×",
            cx + card_w - 18.0,
            cy + 4.0,
            16.0,
            20.0,
            11.0,
            FontWeight::Bold,
            TextAlign::Center,
            Color::rgba(255, 255, 255, 0.5),
            false,
        );
        hits.push(HitZone {
            x: cx + card_w - 18.0,
            y: cy + 4.0,
            w: 16.0,
            h: 20.0,
            action: PageAction::NoteDelete(n.id),
        });

        ctx.surf.draw_text(
            ctx.gfx,
            &n.body,
            cx + 8.0,
            cy + 28.0,
            card_w - 16.0,
            card_h - 34.0,
            11.0,
            FontWeight::Regular,
            TextAlign::Left,
            Color::rgba(240, 244, 252, 0.85),
            true,
        );
        hits.push(HitZone {
            x: cx,
            y: cy + 24.0,
            w: card_w,
            h: card_h - 24.0,
            action: PageAction::NoteOpen(n.id),
        });
    }
}

fn draw_pomodoro(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let phase_lbl = format!(
        "{}  •  Round {} of 4  •  {} sessions today",
        ctx.pomo.phase.label(),
        ctx.pomo.round,
        ctx.pomo.today_sessions
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &phase_lbl,
        x,
        y + 2.0,
        w,
        20.0,
        12.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        Color::rgba(255, 255, 255, 0.72),
        false,
    );

    ctx.surf.draw_text(
        ctx.gfx,
        &ctx.pomo.formatted_remaining(),
        x,
        y + 24.0,
        w,
        46.0,
        36.0,
        FontWeight::Bold,
        TextAlign::Center,
        Color::rgb(250, 252, 255),
        false,
    );

    // Progress bar
    let bw = (w - 80.0).max(120.0);
    let bx = x + (w - bw) / 2.0;
    let by = y + 74.0;
    ctx.surf
        .fill_round_rect(bx, by, bw, 6.0, 3.0, Color::rgba(255, 255, 255, 0.12));
    ctx.surf
        .fill_round_rect(bx, by, (bw * ctx.pomo.progress()).max(6.0), 6.0, 3.0, accent());

    let btn_y = y + h - 32.0;
    let mid = x + w / 2.0;
    draw_btn(
        ctx,
        mid - 110.0,
        btn_y,
        78.0,
        26.0,
        13.0,
        accent(),
        Color::rgb(10, 14, 20),
        if ctx.pomo.running { "Pause" } else { "Start" },
        12.0,
        PageAction::PomoToggle,
        hits,
    );
    draw_btn(
        ctx,
        mid - 22.0,
        btn_y,
        62.0,
        26.0,
        13.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 240, 248),
        "Reset",
        11.5,
        PageAction::PomoReset,
        hits,
    );
    draw_btn(
        ctx,
        mid + 48.0,
        btn_y,
        62.0,
        26.0,
        13.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 240, 248),
        "Skip",
        11.5,
        PageAction::PomoSkip,
        hits,
    );
}

fn draw_water(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let pct = (ctx.water.progress() * 100.0).round() as i32;
    ctx.surf.draw_text(
        ctx.gfx,
        &format!(
            "Water  •  {} / {} ml ({}%)",
            ctx.water.taken_ml, ctx.water.goal_ml, pct
        ),
        x + 4.0,
        y,
        w - 8.0,
        22.0,
        13.5,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(56, 189, 248),
        false,
    );

    ctx.surf.draw_text(
        ctx.gfx,
        &format!("In bottle: {} / {} ml", ctx.water.in_bottle_ml, ctx.water.bottle_ml),
        x + 4.0,
        y + 24.0,
        w - 8.0,
        18.0,
        11.5,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.65),
        false,
    );

    let bar_y = y + 48.0;
    let bar_w = w - 8.0;
    ctx.surf
        .fill_round_rect(x + 4.0, bar_y, bar_w, 12.0, 6.0, Color::rgba(255, 255, 255, 0.10));
    ctx.surf.fill_round_rect(
        x + 4.0,
        bar_y,
        (bar_w * ctx.water.progress()).max(8.0),
        12.0,
        6.0,
        Color::rgb(56, 189, 248),
    );

    let btn_y = y + h - 32.0;
    draw_btn(
        ctx,
        x + 4.0,
        btn_y,
        104.0,
        26.0,
        13.0,
        Color::rgb(56, 189, 248),
        Color::rgb(10, 14, 20),
        "+ 250 ml",
        12.0,
        PageAction::WaterDrink(250),
        hits,
    );
    draw_btn(
        ctx,
        x + 116.0,
        btn_y,
        88.0,
        26.0,
        13.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 242, 250),
        "+ 100 ml",
        11.5,
        PageAction::WaterDrink(100),
        hits,
    );
    draw_btn(
        ctx,
        x + w - 92.0,
        btn_y,
        88.0,
        26.0,
        13.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 242, 250),
        "Refill",
        11.5,
        PageAction::WaterRefill,
        hits,
    );
}

fn draw_shelf(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    draw_btn(
        ctx,
        x + 4.0,
        y,
        86.0,
        22.0,
        11.0,
        if ctx.shelf_tab == 0 { accent() } else { Color::rgba(255, 255, 255, 0.08) },
        if ctx.shelf_tab == 0 { Color::rgb(10, 14, 20) } else { Color::rgb(230, 236, 245) },
        &format!("Files ({})", ctx.shelf.items.len()),
        11.0,
        PageAction::ShelfTab(0),
        hits,
    );
    draw_btn(
        ctx,
        x + 96.0,
        y,
        112.0,
        22.0,
        11.0,
        if ctx.shelf_tab == 1 { accent() } else { Color::rgba(255, 255, 255, 0.08) },
        if ctx.shelf_tab == 1 { Color::rgb(10, 14, 20) } else { Color::rgb(230, 236, 245) },
        &format!("Clipboard ({})", ctx.clip.entries.len()),
        11.0,
        PageAction::ShelfTab(1),
        hits,
    );

    if ctx.shelf_tab == 0 {
        if !ctx.shelf.items.is_empty() {
            draw_btn(
                ctx,
                x + w - 66.0,
                y,
                60.0,
                22.0,
                11.0,
                Color::rgba(255, 255, 255, 0.08),
                Color::rgba(255, 255, 255, 0.8),
                "Clear",
                11.0,
                PageAction::ShelfClear,
                hits,
            );
        }
        if ctx.shelf.items.is_empty() {
            ctx.surf.stroke_round_rect(x + 4.0, y + 30.0, w - 8.0, h - 36.0, 12.0, 1.2, Color::rgba(255, 255, 255, 0.18));
            ctx.surf.draw_text(
                ctx.gfx,
                "Drop files here — click to open anytime",
                x + 12.0,
                y + 34.0,
                w - 24.0,
                h - 44.0,
                12.5,
                FontWeight::Medium,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.55),
                true,
            );
        } else {
            let mut ry = y + 28.0;
            for (idx, it) in ctx.shelf.items.iter().enumerate().take(4) {
                if ry + 24.0 > y + h {
                    break;
                }
                ctx.surf.fill_round_rect(x + 4.0, ry, w - 8.0, 24.0, 7.0, Color::rgba(255, 255, 255, 0.06));
                let tag = if it.is_dir { "📁 " } else { "📄 " };
                ctx.surf.draw_text(
                    ctx.gfx,
                    &format!("{}{}", tag, it.name),
                    x + 10.0,
                    ry,
                    w - 40.0,
                    24.0,
                    11.5,
                    FontWeight::Medium,
                    TextAlign::Left,
                    Color::rgb(240, 244, 252),
                    false,
                );
                hits.push(HitZone {
                    x: x + 4.0,
                    y: ry,
                    w: w - 32.0,
                    h: 24.0,
                    action: PageAction::ShelfOpen(idx),
                });
                ctx.surf.draw_text(
                    ctx.gfx,
                    "×",
                    x + w - 26.0,
                    ry,
                    20.0,
                    24.0,
                    12.0,
                    FontWeight::Bold,
                    TextAlign::Center,
                    Color::rgba(255, 255, 255, 0.5),
                    false,
                );
                hits.push(HitZone {
                    x: x + w - 26.0,
                    y: ry,
                    w: 20.0,
                    h: 24.0,
                    action: PageAction::ShelfRemove(idx),
                });
                ry += 27.0;
            }
        }
    } else {
        if !ctx.clip.entries.is_empty() {
            draw_btn(
                ctx,
                x + w - 66.0,
                y,
                60.0,
                22.0,
                11.0,
                Color::rgba(255, 255, 255, 0.08),
                Color::rgba(255, 255, 255, 0.8),
                "Clear",
                11.0,
                PageAction::ClipClear,
                hits,
            );
        }
        if ctx.clip.entries.is_empty() {
            ctx.surf.draw_text(
                ctx.gfx,
                "Copy some text — it will wait here, ready to paste again",
                x + 12.0,
                y + 36.0,
                w - 24.0,
                h - 46.0,
                12.5,
                FontWeight::Regular,
                TextAlign::Center,
                Color::rgba(255, 255, 255, 0.55),
                true,
            );
        } else {
            let mut ry = y + 28.0;
            for (idx, e) in ctx.clip.entries.iter().enumerate().take(4) {
                if ry + 24.0 > y + h {
                    break;
                }
                ctx.surf.fill_round_rect(x + 4.0, ry, w - 8.0, 24.0, 7.0, Color::rgba(255, 255, 255, 0.06));
                let single = e.text.replace('\n', " ");
                ctx.surf.draw_text(
                    ctx.gfx,
                    &single,
                    x + 10.0,
                    ry,
                    w - 40.0,
                    24.0,
                    11.5,
                    FontWeight::Regular,
                    TextAlign::Left,
                    Color::rgb(235, 240, 248),
                    false,
                );
                hits.push(HitZone {
                    x: x + 4.0,
                    y: ry,
                    w: w - 34.0,
                    h: 24.0,
                    action: PageAction::ClipCopy(idx),
                });
                ctx.surf.draw_text(
                    ctx.gfx,
                    if e.pinned { "★" } else { "☆" },
                    x + w - 28.0,
                    ry,
                    22.0,
                    24.0,
                    11.5,
                    FontWeight::Bold,
                    TextAlign::Center,
                    if e.pinned { Color::rgb(250, 204, 21) } else { Color::rgba(255, 255, 255, 0.4) },
                    false,
                );
                hits.push(HitZone {
                    x: x + w - 28.0,
                    y: ry,
                    w: 22.0,
                    h: 24.0,
                    action: PageAction::ClipPin(idx),
                });
                ry += 27.0;
            }
        }
    }
}

fn draw_widgets(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let cw = (w - 14.0) / 2.0;
    let ch = (h - 8.0).max(86.0);
    draw_single_widget(ctx, &ctx.settings.widget_left, x + 2.0, y + 2.0, cw, ch);
    hits.push(HitZone {
        x: x + 2.0,
        y: y + 2.0,
        w: cw,
        h: ch,
        action: PageAction::WidgetCycleLeft,
    });
    draw_single_widget(ctx, &ctx.settings.widget_right, x + cw + 10.0, y + 2.0, cw, ch);
    hits.push(HitZone {
        x: x + cw + 10.0,
        y: y + 2.0,
        w: cw,
        h: ch,
        action: PageAction::WidgetCycleRight,
    });
}

fn draw_single_widget(ctx: &PageRenderCtx, id: &str, x: f32, y: f32, w: f32, h: f32) {
    ctx.surf
        .fill_round_rect(x, y, w, h, 14.0, Color::rgba(255, 255, 255, 0.06));
    let (title, big, sub, col) = match id {
        "weather" => {
            let big = ctx
                .weather
                .temp_c
                .map(|t| format!("{:.0}°C", t))
                .unwrap_or_else(|| "--°C".into());
            let sub = ctx
                .weather
                .error
                .clone()
                .unwrap_or_else(|| ctx.weather.condition.clone());
            ("WEATHER", big, sub, Color::rgb(56, 189, 248))
        }
        "battery" => {
            let pwr = get_power_status();
            let big = if pwr.has_battery {
                format!("{}%", pwr.percent)
            } else {
                "AC".into()
            };
            let sub = if !pwr.has_battery {
                "Desktop power".into()
            } else if pwr.charging {
                "Charging".into()
            } else if let Some(s) = pwr.life_seconds {
                format!("{}h {}m left", s / 3600, (s % 3600) / 60)
            } else {
                "On battery".into()
            };
            ("BATTERY", big, sub, Color::rgb(74, 222, 128))
        }
        "world_clock" => (
            "WORLD CLOCK",
            world_clock_time(&ctx.settings.widget_city1),
            format!(
                "{} • {} {}",
                ctx.settings.widget_city1,
                ctx.settings.widget_city2,
                world_clock_time(&ctx.settings.widget_city2)
            ),
            Color::rgb(192, 132, 252),
        ),
        "this_week" => {
            let total: u32 = ctx.todo.done_week.iter().sum();
            ("THIS WEEK", format!("{} done", total), "Tasks completed".into(), accent())
        }
        "focus_today" => (
            "FOCUS TODAY",
            format!("{} min", ctx.pomo.today_minutes),
            format!("{} session(s)", ctx.pomo.today_sessions),
            Color::rgb(251, 146, 60),
        ),
        "water" => (
            "WATER",
            format!("{} ml", ctx.water.taken_ml),
            format!("Goal: {} ml", ctx.water.goal_ml),
            Color::rgb(56, 189, 248),
        ),
        "moon" => {
            let (name, illum, d_full) = moon_phase_info();
            (
                "MOON",
                format!("{}% lit", illum),
                if d_full == 0 {
                    format!("{} • Full moon tonight", name)
                } else {
                    format!("{} • Full in {}d", name, d_full)
                },
                Color::rgb(250, 204, 21),
            )
        }
        "countdown" => {
            let (lbl, days) = countdown_days(
                &ctx.settings.widget_event,
                &ctx.settings.custom_countdown_date,
            );
            ("COUNTDOWN", format!("{} days", days), lbl, Color::rgb(244, 114, 182))
        }
        _ => {
            let (name, min, mins_left) = ctx.prayer.next_prayer();
            (
                "NEXT PRAYER",
                PrayerSchedule::fmt_min(min),
                format!("{} in {}m", name, mins_left),
                accent(),
            )
        }
    };

    ctx.surf.draw_text(
        ctx.gfx,
        title,
        x + 12.0,
        y + 8.0,
        w - 24.0,
        16.0,
        10.0,
        FontWeight::Bold,
        TextAlign::Left,
        col,
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &big,
        x + 12.0,
        y + 28.0,
        w - 24.0,
        34.0,
        24.0,
        FontWeight::Bold,
        TextAlign::Left,
        Color::rgb(248, 250, 255),
        false,
    );
    ctx.surf.draw_text(
        ctx.gfx,
        &sub,
        x + 12.0,
        y + h - 24.0,
        w - 24.0,
        18.0,
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgba(255, 255, 255, 0.65),
        false,
    );
}

fn draw_ask(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let mode_lbl = if ctx.ask_translate_mode {
        format!("Translate -> {}", lang_name(&ctx.settings.translate_to))
    } else {
        match ctx.settings.ai_provider {
            AiProvider::Gemini => "Ask AI (Gemini)".into(),
            AiProvider::OpenAiCompat => format!("Ask AI ({})", ctx.settings.openai_model),
        }
    };

    ctx.surf.draw_text(
        ctx.gfx,
        &mode_lbl,
        x + 4.0,
        y,
        w - 150.0,
        22.0,
        12.5,
        FontWeight::Bold,
        TextAlign::Left,
        accent(),
        false,
    );

    if ctx.ask_translate_mode {
        draw_btn(
            ctx,
            x + w - 150.0,
            y,
            72.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgb(235, 240, 248),
            lang_name(&ctx.settings.translate_to),
            10.5,
            PageAction::AskCycleTargetLang,
            hits,
        );
    }
    draw_btn(
        ctx,
        x + w - 72.0,
        y,
        68.0,
        22.0,
        11.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 240, 248),
        if ctx.ask_translate_mode { "Ask" } else { "Translate" },
        10.5,
        PageAction::AskToggleTranslate,
        hits,
    );

    // Input bar
    let iy = y + 26.0;
    ctx.surf
        .fill_round_rect(x + 4.0, iy, w - 66.0, 28.0, 9.0, Color::rgba(255, 255, 255, 0.08));
    ctx.surf
        .stroke_round_rect(x + 4.0, iy, w - 66.0, 28.0, 9.0, 1.0, accent().with_alpha(0.5));
    let disp = if ctx.ask_input.is_empty() {
        if ctx.ask_translate_mode {
            "Type or paste text to translate..."
        } else {
            "Ask anything, or '12*8 =' / '100 usd to idr ='"
        }
    } else {
        ctx.ask_input
    };
    let disp_with_caret = if ctx.ask_caret_on && !ctx.ask_input.is_empty() {
        format!("{}|", disp)
    } else {
        disp.to_string()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        &disp_with_caret,
        x + 12.0,
        iy,
        w - 82.0,
        28.0,
        12.0,
        FontWeight::Regular,
        TextAlign::Left,
        if ctx.ask_input.is_empty() {
            Color::rgba(255, 255, 255, 0.45)
        } else {
            Color::rgb(248, 250, 255)
        },
        false,
    );
    hits.push(HitZone {
        x: x + 4.0,
        y: iy,
        w: w - 66.0,
        h: 28.0,
        action: PageAction::AskFocusInput,
    });

    draw_btn(
        ctx,
        x + w - 56.0,
        iy,
        52.0,
        28.0,
        9.0,
        accent(),
        Color::rgb(10, 14, 20),
        "Send",
        11.5,
        PageAction::AskSubmit,
        hits,
    );

    // Answer area
    let ay = iy + 34.0;
    let ah = (y + h - ay - 26.0).max(28.0);
    let body_txt = if ctx.ask.loading {
        if ctx.ask_translate_mode {
            "Translating..."
        } else {
            "DexNotch is thinking..."
        }
    } else if let Some(err) = &ctx.ask.error {
        err.as_str()
    } else if ctx.ask_translate_mode && !ctx.ask.translated.is_empty() {
        ctx.ask.translated.as_str()
    } else if !ctx.ask.answer.is_empty() {
        ctx.ask.answer.as_str()
    } else if !ctx.ask.has_key {
        "Connect an API key in Settings -> Ask AI, or try offline math ('2^10 =') & currency ('100 usd to idr =')."
    } else {
        "Ready! Press Enter to send, or Tab to switch Ask / Translate."
    };

    ctx.surf.draw_text(
        ctx.gfx,
        body_txt,
        x + 6.0,
        ay,
        w - 12.0,
        ah,
        12.0,
        FontWeight::Regular,
        TextAlign::Left,
        if ctx.ask.error.is_some() {
            Color::rgb(248, 113, 113)
        } else {
            Color::rgb(235, 240, 248)
        },
        true,
    );

    if !ctx.ask.answer.is_empty() || !ctx.ask.translated.is_empty() || !ctx.ask.todos.is_empty() {
        let by = y + h - 24.0;
        draw_btn(
            ctx,
            x + 4.0,
            by,
            64.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgb(235, 240, 248),
            "Copy",
            10.5,
            PageAction::AskCopyAnswer,
            hits,
        );
        draw_btn(
            ctx,
            x + 74.0,
            by,
            92.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgb(235, 240, 248),
            "Save as note",
            10.5,
            PageAction::AskSaveAsNote,
            hits,
        );
        if !ctx.ask.todos.is_empty() {
            draw_btn(
                ctx,
                x + 172.0,
                by,
                104.0,
                22.0,
                11.0,
                accent(),
                Color::rgb(10, 14, 20),
                "Add to To-do",
                10.5,
                PageAction::AskAddTodos,
                hits,
            );
        }
    }
}

fn draw_prayer(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let (next_name, _, mins_left) = ctx.prayer.next_prayer();
    let m_name = PRAYER_METHODS
        .get(ctx.settings.prayer_method)
        .map(|m| m.name)
        .unwrap_or("Kemenag RI");
    ctx.surf.draw_text(
        ctx.gfx,
        &format!(
            "Next: {} in {}h {}m  •  {} ({})",
            next_name,
            mins_left / 60,
            mins_left % 60,
            ctx.prayer.location_label,
            m_name
        ),
        x + 4.0,
        y,
        w - 80.0,
        22.0,
        12.0,
        FontWeight::Bold,
        TextAlign::Left,
        accent(),
        false,
    );
    draw_btn(
        ctx,
        x + w - 72.0,
        y,
        68.0,
        22.0,
        11.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 240, 248),
        "Locate",
        10.5,
        PageAction::PrayerRefreshLoc,
        hits,
    );

    let names = PrayerSchedule::names();
    let col_w = (w - 20.0) / 3.0;
    for i in 0..6 {
        let col = i % 3;
        let row = i / 3;
        let cx = x + 4.0 + col as f32 * (col_w + 6.0);
        let cy = y + 30.0 + row as f32 * ((h - 36.0) / 2.0);
        let is_next = names[i] == next_name;
        ctx.surf.fill_round_rect(
            cx,
            cy,
            col_w,
            (h - 44.0) / 2.0,
            10.0,
            if is_next {
                accent().with_alpha(0.18)
            } else {
                Color::rgba(255, 255, 255, 0.05)
            },
        );
        ctx.surf.draw_text(
            ctx.gfx,
            names[i],
            cx + 10.0,
            cy + 4.0,
            col_w - 20.0,
            18.0,
            11.0,
            FontWeight::Medium,
            TextAlign::Left,
            if is_next { accent() } else { Color::rgba(255, 255, 255, 0.65) },
            false,
        );
        ctx.surf.draw_text(
            ctx.gfx,
            &PrayerSchedule::fmt_min(ctx.prayer.times_min[i]),
            cx + 10.0,
            cy + 20.0,
            col_w - 20.0,
            24.0,
            15.0,
            FontWeight::Bold,
            TextAlign::Left,
            Color::rgb(248, 250, 255),
            false,
        );
    }
}

fn draw_sel_ask(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    ctx.surf.draw_text(
        ctx.gfx,
        &format!("Selected text ({} chars)", ctx.sel_ask.selected_text.len()),
        x + 4.0,
        y,
        w - 60.0,
        22.0,
        12.5,
        FontWeight::Bold,
        TextAlign::Left,
        accent(),
        false,
    );
    draw_btn(
        ctx,
        x + w - 52.0,
        y,
        48.0,
        22.0,
        11.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 240, 248),
        "Close",
        10.5,
        PageAction::SelClose,
        hits,
    );

    // Action pills
    let actions = [
        SelAction::Answer,
        SelAction::FixWriting,
        SelAction::Reply,
        SelAction::Explain,
        SelAction::Summarize,
        SelAction::Translate,
    ];
    let bw = (w - 30.0) / 6.0;
    for (i, act) in actions.iter().enumerate() {
        let bx = x + 4.0 + i as f32 * (bw + 4.0);
        let active = ctx.sel_ask.action == Some(*act);
        draw_btn(
            ctx,
            bx,
            y + 26.0,
            bw,
            24.0,
            12.0,
            if active { accent() } else { Color::rgba(255, 255, 255, 0.08) },
            if active { Color::rgb(10, 14, 20) } else { Color::rgb(235, 240, 248) },
            act.label(),
            10.5,
            PageAction::SelRun(*act),
            hits,
        );
    }

    let txt = if ctx.sel_ask.busy {
        "Thinking..."
    } else if let Some(err) = &ctx.sel_ask.error {
        err.as_str()
    } else if !ctx.sel_ask.result_text.is_empty() {
        ctx.sel_ask.result_text.as_str()
    } else {
        ctx.sel_ask.selected_text.as_str()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        txt,
        x + 6.0,
        y + 56.0,
        w - 12.0,
        (h - 86.0).max(24.0),
        12.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgb(238, 242, 250),
        true,
    );

    if !ctx.sel_ask.result_text.is_empty() {
        let by = y + h - 24.0;
        draw_btn(
            ctx,
            x + 4.0,
            by,
            76.0,
            22.0,
            11.0,
            accent(),
            Color::rgb(10, 14, 20),
            "Replace",
            11.0,
            PageAction::SelReplace,
            hits,
        );
        draw_btn(
            ctx,
            x + 86.0,
            by,
            64.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgb(235, 240, 248),
            "Copy",
            11.0,
            PageAction::SelCopy,
            hits,
        );
    }
}

fn draw_ocr_result(
    ctx: &PageRenderCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hits: &mut Vec<HitZone>,
) {
    let hdr = if ctx.ocr_res.busy {
        "Smart OCR — Reading text..."
    } else if ctx.ocr_res.error.is_some() {
        "Smart OCR"
    } else {
        "Smart OCR — Copied to clipboard"
    };
    ctx.surf.draw_text(
        ctx.gfx,
        hdr,
        x + 4.0,
        y,
        w - 60.0,
        22.0,
        12.5,
        FontWeight::Bold,
        TextAlign::Left,
        accent(),
        false,
    );
    draw_btn(
        ctx,
        x + w - 52.0,
        y,
        48.0,
        22.0,
        11.0,
        Color::rgba(255, 255, 255, 0.10),
        Color::rgb(235, 240, 248),
        "Close",
        10.5,
        PageAction::OcrClose,
        hits,
    );

    let body = if ctx.ocr_res.busy {
        "Scanning selected screen area..."
    } else if let Some(e) = &ctx.ocr_res.error {
        e.as_str()
    } else {
        ctx.ocr_res.text.as_str()
    };
    ctx.surf.draw_text(
        ctx.gfx,
        body,
        x + 6.0,
        y + 28.0,
        w - 12.0,
        (h - 58.0).max(24.0),
        12.0,
        FontWeight::Regular,
        TextAlign::Left,
        Color::rgb(238, 242, 250),
        true,
    );

    if !ctx.ocr_res.text.is_empty() {
        let by = y + h - 24.0;
        draw_btn(
            ctx,
            x + 4.0,
            by,
            64.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgb(235, 240, 248),
            "Copy",
            10.5,
            PageAction::OcrCopy,
            hits,
        );
        draw_btn(
            ctx,
            x + 74.0,
            by,
            92.0,
            22.0,
            11.0,
            Color::rgba(255, 255, 255, 0.10),
            Color::rgb(235, 240, 248),
            "Save as note",
            10.5,
            PageAction::OcrSaveNote,
            hits,
        );
        draw_btn(
            ctx,
            x + 172.0,
            by,
            96.0,
            22.0,
            11.0,
            accent(),
            Color::rgb(10, 14, 20),
            "Ask AI about",
            10.5,
            PageAction::OcrAskAbout,
            hits,
        );
    }
}
