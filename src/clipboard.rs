use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, IsClipboardFormatAvailable, RegisterClipboardFormatW,
    RemoveClipboardFormatListener,
};

use crate::config::{data_dir, safe_write};
use crate::system::{get_clipboard_text, set_clipboard_text, to_wide};

#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub text: String,
    pub pinned: bool,
}

pub struct ClipboardHistory {
    pub entries: Vec<ClipEntry>,
    pub ignore_next: bool,
}

impl ClipboardHistory {
    pub fn load(keep: bool) -> Self {
        let mut h = Self {
            entries: Vec::new(),
            ignore_next: false,
        };
        if !keep {
            return h;
        }
        let path = data_dir().join("clipboard.txt");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            for line in raw.lines() {
                if let Some((pin_flag, encoded)) = line.split_once('\t') {
                    let text = encoded.replace("\\n", "\n").replace("\\t", "\t");
                    if !text.is_empty() {
                        h.entries.push(ClipEntry {
                            text,
                            pinned: pin_flag == "1",
                        });
                    }
                }
            }
        }
        h
    }

    pub fn save(&self, keep: bool) {
        if !keep {
            return;
        }
        let mut out = String::new();
        for e in &self.entries {
            let esc = e.text.replace('\t', "\\t").replace('\n', "\\n").replace('\r', "");
            out.push_str(&format!("{}\t{}\n", if e.pinned { 1 } else { 0 }, esc));
        }
        let _ = safe_write(&data_dir().join("clipboard.txt"), out.as_bytes());
    }

    pub fn attach(hwnd: HWND) {
        unsafe {
            let _ = AddClipboardFormatListener(hwnd);
        }
    }

    pub fn detach(hwnd: HWND) {
        unsafe {
            let _ = RemoveClipboardFormatListener(hwnd);
        }
    }

    pub fn on_clipboard_update(&mut self, max_items: usize, keep: bool) {
        if self.ignore_next {
            self.ignore_next = false;
            return;
        }
        // Respect Windows clipboard privacy formats (e.g. password managers)
        unsafe {
            let excl = to_wide("ExcludeClipboardContentFromMonitorProcessing");
            let fmt = RegisterClipboardFormatW(windows::core::PCWSTR(excl.as_ptr()));
            if fmt != 0 && IsClipboardFormatAvailable(fmt).is_ok() {
                return;
            }
        }
        let Some(txt) = get_clipboard_text() else {
            return;
        };
        let trimmed = txt.trim();
        if trimmed.is_empty() || trimmed.len() > 32768 {
            return;
        }
        if let Some(pos) = self.entries.iter().position(|e| e.text == txt) {
            let item = self.entries.remove(pos);
            self.entries.insert(0, item);
        } else {
            self.entries.insert(
                0,
                ClipEntry {
                    text: txt,
                    pinned: false,
                },
            );
        }
        // Trim unpinned beyond max_items
        while self.entries.len() > max_items.max(5) {
            if let Some(pos) = self.entries.iter().rposition(|e| !e.pinned) {
                self.entries.remove(pos);
            } else {
                break;
            }
        }
        self.save(keep);
    }

    pub fn copy_item(&mut self, idx: usize) {
        if let Some(it) = self.entries.get(idx) {
            self.ignore_next = true;
            set_clipboard_text(&it.text);
        }
    }

    pub fn toggle_pin(&mut self, idx: usize, keep: bool) {
        if let Some(it) = self.entries.get_mut(idx) {
            it.pinned = !it.pinned;
            self.save(keep);
        }
    }

    pub fn clear_unpinned(&mut self, keep: bool) {
        self.entries.retain(|e| e.pinned);
        self.save(keep);
    }
}
