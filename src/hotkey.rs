use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F12, VK_HOME,
    VK_INSERT, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};

pub const HK_ID_ASK: i32 = 1;
pub const HK_ID_SEL: i32 = 2;
pub const HK_ID_OCR: i32 = 3;
pub const HK_ID_NOTE: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub mods: u32,
    pub vk: u32,
}

pub fn parse_hotkey(spec: &str) -> Option<ParsedHotkey> {
    let mut mods: u32 = 0;
    let mut vk: Option<u32> = None;

    for raw in spec.split('+') {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL.0,
            "alt" => mods |= MOD_ALT.0,
            "shift" => mods |= MOD_SHIFT.0,
            "win" | "super" => mods |= MOD_WIN.0,
            "space" => vk = Some(VK_SPACE.0 as u32),
            "enter" | "return" => vk = Some(VK_RETURN.0 as u32),
            "tab" => vk = Some(VK_TAB.0 as u32),
            "esc" | "escape" => vk = Some(VK_ESCAPE.0 as u32),
            "backspace" | "back" => vk = Some(VK_BACK.0 as u32),
            "insert" => vk = Some(VK_INSERT.0 as u32),
            "delete" | "del" => vk = Some(VK_DELETE.0 as u32),
            "home" => vk = Some(VK_HOME.0 as u32),
            "end" => vk = Some(VK_END.0 as u32),
            "page up" | "pgup" => vk = Some(VK_PRIOR.0 as u32),
            "page down" | "pgdn" => vk = Some(VK_NEXT.0 as u32),
            "up" => vk = Some(VK_UP.0 as u32),
            "down" => vk = Some(VK_DOWN.0 as u32),
            "left" => vk = Some(VK_LEFT.0 as u32),
            "right" => vk = Some(VK_RIGHT.0 as u32),
            s if s.starts_with('f') && s.len() >= 2 => {
                if let Ok(n) = s[1..].parse::<u32>() {
                    if (1..=12).contains(&n) {
                        vk = Some(VK_F1.0 as u32 + n - 1);
                    }
                }
            }
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0].to_ascii_uppercase();
                if matches!(ch, b'A'..=b'Z' | b'0'..=b'9') {
                    vk = Some(ch as u32);
                }
            }
            _ => {}
        }
    }

    vk.map(|k| ParsedHotkey { mods, vk: k })
}

pub fn format_hotkey(mods: u32, vk: u32) -> Option<String> {
    let key_name = vk_name(vk)?;
    let mut parts = Vec::new();
    if mods & MOD_CONTROL.0 != 0 {
        parts.push("Ctrl".to_string());
    }
    if mods & MOD_ALT.0 != 0 {
        parts.push("Alt".to_string());
    }
    if mods & MOD_SHIFT.0 != 0 {
        parts.push("Shift".to_string());
    }
    if mods & MOD_WIN.0 != 0 {
        parts.push("Win".to_string());
    }
    if parts.is_empty() {
        return None;
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

pub fn vk_name(vk: u32) -> Option<String> {
    match vk {
        x if x == VK_SPACE.0 as u32 => Some("Space".into()),
        x if x == VK_RETURN.0 as u32 => Some("Enter".into()),
        x if x == VK_TAB.0 as u32 => Some("Tab".into()),
        x if x == VK_ESCAPE.0 as u32 => Some("Esc".into()),
        x if x == VK_BACK.0 as u32 => Some("Backspace".into()),
        x if x == VK_INSERT.0 as u32 => Some("Insert".into()),
        x if x == VK_DELETE.0 as u32 => Some("Delete".into()),
        x if x == VK_HOME.0 as u32 => Some("Home".into()),
        x if x == VK_END.0 as u32 => Some("End".into()),
        x if x == VK_PRIOR.0 as u32 => Some("Page Up".into()),
        x if x == VK_NEXT.0 as u32 => Some("Page Down".into()),
        x if x == VK_UP.0 as u32 => Some("Up".into()),
        x if x == VK_DOWN.0 as u32 => Some("Down".into()),
        x if x == VK_LEFT.0 as u32 => Some("Left".into()),
        x if x == VK_RIGHT.0 as u32 => Some("Right".into()),
        x if x >= VK_F1.0 as u32 && x <= VK_F12.0 as u32 => {
            Some(format!("F{}", x - VK_F1.0 as u32 + 1))
        }
        0x30..=0x39 | 0x41..=0x5A => Some(((vk as u8) as char).to_string()),
        _ => None,
    }
}

pub fn register_all(hwnd: HWND, ask: &str, sel: &str, ocr: &str, note: &str) -> Vec<String> {
    unregister_all(hwnd);
    let mut errors = Vec::new();
    let specs = [
        (HK_ID_ASK, "Ask AI", ask),
        (HK_ID_SEL, "Selected Text", sel),
        (HK_ID_OCR, "Smart OCR", ocr),
        (HK_ID_NOTE, "Quick Note", note),
    ];
    for (id, label, spec) in specs {
        if spec.trim().is_empty() {
            continue;
        }
        if let Some(hk) = parse_hotkey(spec) {
            unsafe {
                if RegisterHotKey(hwnd, id, HOT_KEY_MODIFIERS(hk.mods | MOD_NOREPEAT.0), hk.vk).is_err() {
                    errors.push(format!("{} ({}) used by another app", label, spec));
                }
            }
        }
    }
    errors
}

pub fn unregister_all(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(hwnd, HK_ID_ASK);
        let _ = UnregisterHotKey(hwnd, HK_ID_SEL);
        let _ = UnregisterHotKey(hwnd, HK_ID_OCR);
        let _ = UnregisterHotKey(hwnd, HK_ID_NOTE);
    }
}
