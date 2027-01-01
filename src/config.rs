use std::fs;
use std::path::{Path, PathBuf};

use crate::gfx::Color;

pub const APP_NAME: &str = "DexNotch";
pub const APP_VERSION: &str = "0.1.0";
pub const APP_URL: &str = "https://github.com/dexlabdev/DexNotch";
pub const APP_SITE_URL: &str = "https://dexnotch.vercel.app";
pub const UPDATE_MANIFEST_URL: &str = "https://dexnotch.vercel.app/version.json";
pub const USER_AGENT: &str = "DexNotch/0.1.0 (+https://github.com/dexlabdev/DexNotch)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageId {
    Player,
    Today,
    Todo,
    Notes,
    Pomodoro,
    Water,
    Shelf,
    Widgets,
    Ask,
    Prayer,
}

impl PageId {
    pub fn as_str(&self) -> &'static str {
        match self {
            PageId::Player => "player",
            PageId::Today => "today",
            PageId::Todo => "todo",
            PageId::Notes => "notes",
            PageId::Pomodoro => "pomodoro",
            PageId::Water => "water",
            PageId::Shelf => "shelf",
            PageId::Widgets => "widgets",
            PageId::Ask => "ask",
            PageId::Prayer => "prayer",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PageId::Player => "Music",
            PageId::Today => "Today",
            PageId::Todo => "To-do",
            PageId::Notes => "Notes",
            PageId::Pomodoro => "Pomodoro",
            PageId::Water => "Water",
            PageId::Shelf => "Shelf",
            PageId::Widgets => "Widgets",
            PageId::Ask => "Ask AI",
            PageId::Prayer => "Prayer",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "player" | "music" => Some(PageId::Player),
            "today" | "notifications" => Some(PageId::Today),
            "todo" | "tasks" => Some(PageId::Todo),
            "notes" => Some(PageId::Notes),
            "pomodoro" | "pomo" => Some(PageId::Pomodoro),
            "water" => Some(PageId::Water),
            "shelf" => Some(PageId::Shelf),
            "widgets" => Some(PageId::Widgets),
            "ask" | "ai" => Some(PageId::Ask),
            "prayer" => Some(PageId::Prayer),
            _ => None,
        }
    }

    pub fn all_default() -> Vec<PageId> {
        vec![
            PageId::Player,
            PageId::Pomodoro,
            PageId::Water,
            PageId::Shelf,
            PageId::Todo,
            PageId::Notes,
            PageId::Widgets,
            PageId::Today,
            PageId::Ask,
            PageId::Prayer,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotchStyle {
    Classic,
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotchTheme {
    DarkBlack,
    Glass,
    Graphite,
    Grey,
    Midnight,
}

impl NotchTheme {
    pub fn all() -> &'static [NotchTheme] {
        &[
            NotchTheme::DarkBlack,
            NotchTheme::Glass,
            NotchTheme::Graphite,
            NotchTheme::Grey,
            NotchTheme::Midnight,
        ]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            NotchTheme::DarkBlack => "dark_black",
            NotchTheme::Glass => "glass",
            NotchTheme::Graphite => "graphite",
            NotchTheme::Grey => "grey",
            NotchTheme::Midnight => "midnight",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            NotchTheme::DarkBlack => "Black",
            NotchTheme::Glass => "Glass",
            NotchTheme::Graphite => "Graphite",
            NotchTheme::Grey => "Grey",
            NotchTheme::Midnight => "Midnight",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "glass" => NotchTheme::Glass,
            "graphite" => NotchTheme::Graphite,
            "grey" | "gray" => NotchTheme::Grey,
            "midnight" => NotchTheme::Midnight,
            _ => NotchTheme::DarkBlack,
        }
    }

    pub fn body_color(&self, glass_on: bool, glass_tint: i32, expanded: bool) -> Color {
        let base = match self {
            NotchTheme::DarkBlack => Color::rgb(0, 0, 0),
            NotchTheme::Glass => Color::rgb(12, 15, 22),
            NotchTheme::Graphite => Color::rgb(28, 30, 36),
            NotchTheme::Grey => Color::rgb(46, 49, 56),
            NotchTheme::Midnight => Color::rgb(10, 16, 30),
        };
        if expanded && (glass_on || *self == NotchTheme::Glass) {
            let alpha = (0.45 + (glass_tint as f32 / 100.0) * 0.42).clamp(0.42, 0.88);
            base.with_alpha(alpha)
        } else {
            base
        }
    }

    pub fn card_color(&self, glass_on: bool) -> Color {
        match self {
            NotchTheme::DarkBlack if glass_on => Color::rgba(255, 255, 255, 0.08),
            NotchTheme::DarkBlack => Color::rgb(19, 19, 21),
            NotchTheme::Glass => Color::rgba(255, 255, 255, 0.09),
            NotchTheme::Graphite => Color::rgb(40, 43, 51),
            NotchTheme::Grey => Color::rgb(62, 66, 75),
            NotchTheme::Midnight => Color::rgb(20, 29, 50),
        }
    }

    pub fn pill_color(&self) -> Color {
        match self {
            NotchTheme::DarkBlack => Color::rgb(26, 26, 28),
            NotchTheme::Glass => Color::rgba(255, 255, 255, 0.14),
            NotchTheme::Graphite => Color::rgb(48, 52, 62),
            NotchTheme::Grey => Color::rgb(72, 76, 86),
            NotchTheme::Midnight => Color::rgb(26, 38, 66),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProvider {
    Gemini,
    OpenAiCompat,
}

#[derive(Debug, Clone)]
pub struct Settings {
    // General & Notch
    pub size: i32, // 100, 115, 130, 150
    pub display: usize,
    pub notch_style: NotchStyle,
    pub theme: NotchTheme,
    pub glass: bool,
    pub glass_tint: i32, // 0..100
    pub minimal: bool,
    pub pet: bool,
    pub show_clock: bool,
    pub status_ring: StatusRingMode,
    pub open_click: bool,
    pub page_icons: bool,
    pub fast_animations: bool,
    pub motion_blur: bool,
    pub hide_fullscreen: bool,
    pub sound: bool,

    // Pages
    pub page_order: Vec<PageId>,
    pub page_hidden: Vec<PageId>,
    pub today_page: bool,
    pub widgets_page: bool,
    pub prayer: bool,

    // Music & Lyrics
    pub lyrics: bool,
    pub lyrics_earlier: i32, // 0, 300, 600, 1000 ms
    pub playlist_url: String,

    // Notifications
    pub notifications: bool,
    pub notification_preview: bool,

    // Widgets
    pub widget_left: String,
    pub widget_right: String,
    pub widget_city1: String,
    pub widget_city2: String,
    pub widget_event: String,
    pub custom_countdown_name: String,
    pub custom_countdown_date: String, // YYYY-MM-DD

    // Ask AI & Translate
    pub ai_provider: AiProvider,
    pub openai_base_url: String,
    pub openai_model: String,
    pub translate_from: String,
    pub translate_to: String,
    pub hk_ask: String,
    pub hk_sel: String,
    pub hk_ocr: String,
    pub hk_note: String,

    // To-do & Calendar
    pub todo_start: bool,
    pub todo_end: bool,
    pub snooze: i32, // 5, 10, 15
    pub week_monday: bool,
    pub calendar_week: bool,
    pub todo_ordered: bool,

    // Notes
    pub notes_checklist: bool,
    pub notes_color: usize, // 0..4 (Yellow, Blue, Green, Pink, Purple)
    pub notes_drop: bool,
    pub notes_ocr: bool,

    // Pomodoro
    pub focus_min: i32,
    pub short_break_min: i32,
    pub long_break_min: i32,

    // Prayer
    pub prayer_location: String, // "auto" or "city"
    pub prayer_city: String,
    pub prayer_method: usize,
    pub prayer_reminder: bool,
    pub prayer_early: bool,
    pub prayer_sound: bool,
    pub prayer_pause_media: bool,
    pub prayer_adj: [i32; 5], // subuh, dzuhur, ashar, maghrib, isya in minutes

    // Shelf & Clipboard
    pub shelf_clear: bool,
    pub clipboard_max: i32, // up to 50 (or 100)
    pub clipboard_keep: bool,

    // HUD & Popups
    pub hud_volume: bool,
    pub hud_brightness: bool,
    pub hud_caps: bool,
    pub hud_language: bool,
    pub popup_battery: bool,
    pub popup_wifi: bool,
    pub popup_bluetooth: bool,

    // Onboarding & Updates
    pub tour_seen: i32,
    pub startup: bool,
    pub auto_update_check: bool,
    pub update_url: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StatusRingMode {
    Pomodoro,
    Water,
    Todo,
    Off,
}

impl StatusRingMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pomodoro => "pomodoro",
            Self::Water => "water",
            Self::Todo => "todo",
            Self::Off => "off",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pomodoro => "Pomodoro",
            Self::Water => "Today's water",
            Self::Todo => "Tasks done today",
            Self::Off => "No ring",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "water" => Self::Water,
            "todo" | "tasks" => Self::Todo,
            "off" | "none" | "0" | "false" => Self::Off,
            _ => Self::Pomodoro,
        }
    }

    pub fn all() -> [Self; 4] {
        [Self::Pomodoro, Self::Water, Self::Todo, Self::Off]
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 100,
            display: 0,
            notch_style: NotchStyle::Classic,
            theme: NotchTheme::DarkBlack,
            glass: false,
            glass_tint: 65,
            minimal: false,
            pet: true,
            show_clock: true,
            status_ring: StatusRingMode::Pomodoro,
            open_click: false,
            page_icons: true,
            fast_animations: false,
            motion_blur: true,
            hide_fullscreen: true,
            sound: true,

            page_order: PageId::all_default(),
            page_hidden: vec![PageId::Prayer],
            today_page: true,
            widgets_page: true,
            prayer: false,

            lyrics: true,
            lyrics_earlier: 0,
            playlist_url: String::new(),

            notifications: true,
            notification_preview: true,

            widget_left: "weather".to_string(),
            widget_right: "battery".to_string(),
            widget_city1: "Jakarta".to_string(),
            widget_city2: "Tokyo".to_string(),
            widget_event: "New Year".to_string(),
            custom_countdown_name: "Launch Day".to_string(),
            custom_countdown_date: "2027-01-01".to_string(),

            ai_provider: AiProvider::Gemini,
            openai_base_url: "https://api.openai.com/v1".to_string(),
            openai_model: "gpt-4o-mini".to_string(),
            translate_from: "auto".to_string(),
            translate_to: "en".to_string(),
            hk_ask: "Ctrl+Alt+Space".to_string(),
            hk_sel: "Ctrl+Alt+A".to_string(),
            hk_ocr: "Ctrl+Alt+T".to_string(),
            hk_note: "Ctrl+Alt+N".to_string(),

            todo_start: true,
            todo_end: true,
            snooze: 10,
            week_monday: false,
            calendar_week: false,
            todo_ordered: true,

            notes_checklist: false,
            notes_color: 0,
            notes_drop: true,
            notes_ocr: false,

            focus_min: 25,
            short_break_min: 5,
            long_break_min: 15,

            prayer_location: "auto".to_string(),
            prayer_city: "Jakarta".to_string(),
            prayer_method: 0,
            prayer_reminder: true,
            prayer_early: true,
            prayer_sound: true,
            prayer_pause_media: false,
            prayer_adj: [0; 5],

            shelf_clear: false,
            clipboard_max: 50,
            clipboard_keep: true,

            hud_volume: true,
            hud_brightness: true,
            hud_caps: true,
            hud_language: true,
            popup_battery: true,
            popup_wifi: true,
            popup_bluetooth: true,

            tour_seen: 0,
            startup: false,
            auto_update_check: true,
            update_url: String::new(),
        }
    }
}

impl Settings {
    pub fn visible_pages(&self) -> Vec<PageId> {
        let mut out = Vec::new();
        for &p in &self.page_order {
            if p == PageId::Today && !self.today_page {
                continue;
            }
            if p == PageId::Widgets && !self.widgets_page {
                continue;
            }
            if p == PageId::Prayer && !self.prayer {
                continue;
            }
            if self.page_hidden.contains(&p) {
                continue;
            }
            out.push(p);
        }
        if out.is_empty() {
            out.push(PageId::Player);
        }
        out
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        let path = data_dir().join("settings.txt");
        let Ok(content) = fs::read_to_string(&path) else {
            return s;
        };
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            let b = |val: &str| val == "1" || val.eq_ignore_ascii_case("true");
            match k {
                "size" => if let Ok(n) = v.parse::<i32>() { s.size = n.clamp(85, 160); },
                "display" => if let Ok(n) = v.parse::<usize>() { s.display = n; },
                "notch_style" => s.notch_style = if v == "floating" { NotchStyle::Floating } else { NotchStyle::Classic },
                "theme" => s.theme = NotchTheme::from_str(v),
                "glass" => s.glass = b(v),
                "glass_tint" => if let Ok(n) = v.parse::<i32>() { s.glass_tint = n.clamp(0, 100); },
                "minimal" => s.minimal = b(v),
                "pet" => s.pet = b(v),
                "show_clock" => s.show_clock = b(v),
                "status_ring" => s.status_ring = StatusRingMode::from_str(v),
                "playlist_url" => s.playlist_url = v.trim().to_string(),
                "open_click" => s.open_click = b(v),
                "page_icons" => s.page_icons = b(v),
                "fast_animations" => s.fast_animations = b(v),
                "motion_blur" => s.motion_blur = b(v),
                "hide_fullscreen" => s.hide_fullscreen = b(v),
                "sound" => s.sound = b(v),

                "page_order" => {
                    let mut parsed: Vec<PageId> = v.split(',').filter_map(PageId::from_str).collect();
                    for p in PageId::all_default() {
                        if !parsed.contains(&p) {
                            parsed.push(p);
                        }
                    }
                    s.page_order = parsed;
                }
                "page_hidden" => {
                    s.page_hidden = v.split(',').filter_map(PageId::from_str).collect();
                }
                "today_page" => s.today_page = b(v),
                "widgets_page" => s.widgets_page = b(v),
                "prayer" => s.prayer = b(v),

                "lyrics" => s.lyrics = b(v),
                "lyrics_earlier" => if let Ok(n) = v.parse::<i32>() { s.lyrics_earlier = n; },

                "notifications" => s.notifications = b(v),
                "notification_preview" => s.notification_preview = b(v),

                "widget_left" => s.widget_left = v.to_string(),
                "widget_right" => s.widget_right = v.to_string(),
                "widget_city1" => s.widget_city1 = v.to_string(),
                "widget_city2" => s.widget_city2 = v.to_string(),
                "widget_event" => s.widget_event = v.to_string(),
                "custom_countdown_name" => s.custom_countdown_name = v.to_string(),
                "custom_countdown_date" => s.custom_countdown_date = v.to_string(),

                "ai_provider" => s.ai_provider = if v == "openai" { AiProvider::OpenAiCompat } else { AiProvider::Gemini },
                "openai_base_url" => s.openai_base_url = v.to_string(),
                "openai_model" => s.openai_model = v.to_string(),
                "translate_from" => s.translate_from = v.to_string(),
                "translate_to" => s.translate_to = v.to_string(),
                "hk_ask" => s.hk_ask = v.to_string(),
                "hk_sel" => s.hk_sel = v.to_string(),
                "hk_ocr" => s.hk_ocr = v.to_string(),
                "hk_note" => s.hk_note = v.to_string(),

                "todo_start" => s.todo_start = b(v),
                "todo_end" => s.todo_end = b(v),
                "snooze" => if let Ok(n) = v.parse::<i32>() { s.snooze = n.clamp(1, 60); },
                "week_monday" => s.week_monday = b(v),
                "calendar_week" => s.calendar_week = b(v),
                "todo_ordered" => s.todo_ordered = b(v),

                "notes_checklist" => s.notes_checklist = b(v),
                "notes_color" => if let Ok(n) = v.parse::<usize>() { s.notes_color = n % 5; },
                "notes_drop" => s.notes_drop = b(v),
                "notes_ocr" => s.notes_ocr = b(v),

                "focus" => if let Ok(n) = v.parse::<i32>() { s.focus_min = n.clamp(1, 120); },
                "short_break" => if let Ok(n) = v.parse::<i32>() { s.short_break_min = n.clamp(1, 60); },
                "long_break" => if let Ok(n) = v.parse::<i32>() { s.long_break_min = n.clamp(1, 90); },

                "prayer_location" => s.prayer_location = v.to_string(),
                "prayer_city" => s.prayer_city = v.to_string(),
                "prayer_method" => if let Ok(n) = v.parse::<usize>() { s.prayer_method = n; },
                "prayer_reminder" => s.prayer_reminder = b(v),
                "prayer_early" => s.prayer_early = b(v),
                "prayer_sound" => s.prayer_sound = b(v),
                "prayer_pause_media" => s.prayer_pause_media = b(v),
                "prayer_adj_subuh" => if let Ok(n) = v.parse::<i32>() { s.prayer_adj[0] = n.clamp(-30, 30); },
                "prayer_adj_dzuhur" => if let Ok(n) = v.parse::<i32>() { s.prayer_adj[1] = n.clamp(-30, 30); },
                "prayer_adj_ashar" => if let Ok(n) = v.parse::<i32>() { s.prayer_adj[2] = n.clamp(-30, 30); },
                "prayer_adj_maghrib" => if let Ok(n) = v.parse::<i32>() { s.prayer_adj[3] = n.clamp(-30, 30); },
                "prayer_adj_isya" => if let Ok(n) = v.parse::<i32>() { s.prayer_adj[4] = n.clamp(-30, 30); },

                "shelf_clear" => s.shelf_clear = b(v),
                "clipboard_max" => if let Ok(n) = v.parse::<i32>() { s.clipboard_max = n.clamp(5, 100); },
                "clipboard_keep" => s.clipboard_keep = b(v),

                "hud_volume" => s.hud_volume = b(v),
                "hud_brightness" => s.hud_brightness = b(v),
                "hud_caps" => s.hud_caps = b(v),
                "hud_language" => s.hud_language = b(v),
                "popup_battery" => s.popup_battery = b(v),
                "popup_wifi" => s.popup_wifi = b(v),
                "popup_bluetooth" => s.popup_bluetooth = b(v),

                "tour_seen" => if let Ok(n) = v.parse::<i32>() { s.tour_seen = n; },
                "startup" => s.startup = b(v),
                "auto_update_check" => s.auto_update_check = b(v),
                "update_url" => s.update_url = v.to_string(),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let mut out = String::new();
        let bi = |v: bool| if v { 1 } else { 0 };
        out.push_str(&format!("size={}\n", self.size));
        out.push_str(&format!("display={}\n", self.display));
        out.push_str(&format!(
            "notch_style={}\n",
            if self.notch_style == NotchStyle::Floating { "floating" } else { "classic" }
        ));
        out.push_str(&format!("theme={}\n", self.theme.as_str()));
        out.push_str(&format!("glass={}\n", bi(self.glass)));
        out.push_str(&format!("glass_tint={}\n", self.glass_tint));
        out.push_str(&format!("minimal={}\n", bi(self.minimal)));
        out.push_str(&format!("pet={}\n", bi(self.pet)));
        out.push_str(&format!("show_clock={}\n", bi(self.show_clock)));
        out.push_str(&format!("status_ring={}\n", self.status_ring.as_str()));
        out.push_str(&format!("playlist_url={}\n", self.playlist_url));
        out.push_str(&format!("open_click={}\n", bi(self.open_click)));
        out.push_str(&format!("page_icons={}\n", bi(self.page_icons)));
        out.push_str(&format!("fast_animations={}\n", bi(self.fast_animations)));
        out.push_str(&format!("motion_blur={}\n", bi(self.motion_blur)));
        out.push_str(&format!("hide_fullscreen={}\n", bi(self.hide_fullscreen)));
        out.push_str(&format!("sound={}\n", bi(self.sound)));

        let order: Vec<&str> = self.page_order.iter().map(|p| p.as_str()).collect();
        let hidden: Vec<&str> = self.page_hidden.iter().map(|p| p.as_str()).collect();
        out.push_str(&format!("page_order={}\n", order.join(",")));
        out.push_str(&format!("page_hidden={}\n", hidden.join(",")));
        out.push_str(&format!("today_page={}\n", bi(self.today_page)));
        out.push_str(&format!("widgets_page={}\n", bi(self.widgets_page)));
        out.push_str(&format!("prayer={}\n", bi(self.prayer)));

        out.push_str(&format!("lyrics={}\n", bi(self.lyrics)));
        out.push_str(&format!("lyrics_earlier={}\n", self.lyrics_earlier));

        out.push_str(&format!("notifications={}\n", bi(self.notifications)));
        out.push_str(&format!("notification_preview={}\n", bi(self.notification_preview)));

        out.push_str(&format!("widget_left={}\n", self.widget_left));
        out.push_str(&format!("widget_right={}\n", self.widget_right));
        out.push_str(&format!("widget_city1={}\n", self.widget_city1));
        out.push_str(&format!("widget_city2={}\n", self.widget_city2));
        out.push_str(&format!("widget_event={}\n", self.widget_event));
        out.push_str(&format!("custom_countdown_name={}\n", self.custom_countdown_name));
        out.push_str(&format!("custom_countdown_date={}\n", self.custom_countdown_date));

        out.push_str(&format!(
            "ai_provider={}\n",
            if self.ai_provider == AiProvider::OpenAiCompat { "openai" } else { "gemini" }
        ));
        out.push_str(&format!("openai_base_url={}\n", self.openai_base_url));
        out.push_str(&format!("openai_model={}\n", self.openai_model));
        out.push_str(&format!("translate_from={}\n", self.translate_from));
        out.push_str(&format!("translate_to={}\n", self.translate_to));
        out.push_str(&format!("hk_ask={}\n", self.hk_ask));
        out.push_str(&format!("hk_sel={}\n", self.hk_sel));
        out.push_str(&format!("hk_ocr={}\n", self.hk_ocr));
        out.push_str(&format!("hk_note={}\n", self.hk_note));

        out.push_str(&format!("todo_start={}\n", bi(self.todo_start)));
        out.push_str(&format!("todo_end={}\n", bi(self.todo_end)));
        out.push_str(&format!("snooze={}\n", self.snooze));
        out.push_str(&format!("week_monday={}\n", bi(self.week_monday)));
        out.push_str(&format!("calendar_week={}\n", bi(self.calendar_week)));
        out.push_str(&format!("todo_ordered={}\n", bi(self.todo_ordered)));

        out.push_str(&format!("notes_checklist={}\n", bi(self.notes_checklist)));
        out.push_str(&format!("notes_color={}\n", self.notes_color));
        out.push_str(&format!("notes_drop={}\n", bi(self.notes_drop)));
        out.push_str(&format!("notes_ocr={}\n", bi(self.notes_ocr)));

        out.push_str(&format!("focus={}\n", self.focus_min));
        out.push_str(&format!("short_break={}\n", self.short_break_min));
        out.push_str(&format!("long_break={}\n", self.long_break_min));

        out.push_str(&format!("prayer_location={}\n", self.prayer_location));
        out.push_str(&format!("prayer_city={}\n", self.prayer_city));
        out.push_str(&format!("prayer_method={}\n", self.prayer_method));
        out.push_str(&format!("prayer_reminder={}\n", bi(self.prayer_reminder)));
        out.push_str(&format!("prayer_early={}\n", bi(self.prayer_early)));
        out.push_str(&format!("prayer_sound={}\n", bi(self.prayer_sound)));
        out.push_str(&format!("prayer_pause_media={}\n", bi(self.prayer_pause_media)));
        out.push_str(&format!("prayer_adj_subuh={}\n", self.prayer_adj[0]));
        out.push_str(&format!("prayer_adj_dzuhur={}\n", self.prayer_adj[1]));
        out.push_str(&format!("prayer_adj_ashar={}\n", self.prayer_adj[2]));
        out.push_str(&format!("prayer_adj_maghrib={}\n", self.prayer_adj[3]));
        out.push_str(&format!("prayer_adj_isya={}\n", self.prayer_adj[4]));

        out.push_str(&format!("shelf_clear={}\n", bi(self.shelf_clear)));
        out.push_str(&format!("clipboard_max={}\n", self.clipboard_max));
        out.push_str(&format!("clipboard_keep={}\n", bi(self.clipboard_keep)));

        out.push_str(&format!("hud_volume={}\n", bi(self.hud_volume)));
        out.push_str(&format!("hud_brightness={}\n", bi(self.hud_brightness)));
        out.push_str(&format!("hud_caps={}\n", bi(self.hud_caps)));
        out.push_str(&format!("hud_language={}\n", bi(self.hud_language)));
        out.push_str(&format!("popup_battery={}\n", bi(self.popup_battery)));
        out.push_str(&format!("popup_wifi={}\n", bi(self.popup_wifi)));
        out.push_str(&format!("popup_bluetooth={}\n", bi(self.popup_bluetooth)));

        out.push_str(&format!("tour_seen={}\n", self.tour_seen));
        out.push_str(&format!("startup={}\n", bi(self.startup)));
        out.push_str(&format!("auto_update_check={}\n", bi(self.auto_update_check)));
        out.push_str(&format!("update_url={}\n", self.update_url));

        let _ = safe_write(&data_dir().join("settings.txt"), out.as_bytes());
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("DexNotch");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn shelf_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(data_dir);
    let dir = base.join("DexNotch").join("Shelf");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn safe_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    if path.exists() {
        let bak = path.with_extension("bak");
        let _ = fs::copy(path, &bak);
    }
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, bytes)?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}
