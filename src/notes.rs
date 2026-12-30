use std::time::{SystemTime, UNIX_EPOCH};
use crate::config::{data_dir, safe_write};
use crate::gfx::Color;
use crate::json::{self, JsonValue};

pub const NOTE_COLORS: [(Color, &str); 5] = [
    (Color::rgb(250, 204, 21), "Yellow"),
    (Color::rgb(56, 189, 248), "Blue"),
    (Color::rgb(74, 222, 128), "Green"),
    (Color::rgb(244, 114, 182), "Pink"),
    (Color::rgb(192, 132, 252), "Purple"),
];

#[derive(Debug, Clone)]
pub struct NoteItem {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub color: usize,
    pub pin: bool,
    pub t: u64,
}

pub struct NotesStore {
    pub notes: Vec<NoteItem>,
    pub next_id: u64,
}

impl NotesStore {
    pub fn load() -> Self {
        let mut store = Self {
            notes: Vec::new(),
            next_id: 1,
        };
        let path = data_dir().join("notes.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = json::parse(&raw) {
                if let Some(arr) = val.get("notes").and_then(|v| v.as_array()) {
                    for item in arr {
                        let id = item.get_i64("id").unwrap_or(0).max(1) as u64;
                        store.next_id = store.next_id.max(id + 1);
                        store.notes.push(NoteItem {
                            id,
                            title: item.get_str("title").unwrap_or("").to_string(),
                            body: item.get_str("body").unwrap_or("").to_string(),
                            color: (item.get_i64("color").unwrap_or(0) as usize) % 5,
                            pin: item.get_bool("pin").unwrap_or(false),
                            t: item.get_i64("t").unwrap_or(0).max(0) as u64,
                        });
                    }
                }
            }
        }
        store.sort();
        store
    }

    pub fn sort(&mut self) {
        self.notes.sort_by(|a, b| b.pin.cmp(&a.pin).then_with(|| b.t.cmp(&a.t)));
    }

    pub fn save(&self) {
        let mut arr = Vec::with_capacity(self.notes.len());
        for n in &self.notes {
            let mut obj = std::collections::BTreeMap::new();
            obj.insert("id".into(), JsonValue::Number(n.id as f64));
            obj.insert("title".into(), JsonValue::String(n.title.clone()));
            obj.insert("body".into(), JsonValue::String(n.body.clone()));
            obj.insert("color".into(), JsonValue::Number(n.color as f64));
            obj.insert("pin".into(), JsonValue::Bool(n.pin));
            obj.insert("t".into(), JsonValue::Number(n.t as f64));
            arr.push(JsonValue::Object(obj));
        }
        let mut root = std::collections::BTreeMap::new();
        root.insert("v".into(), JsonValue::Number(2.0));
        root.insert("notes".into(), JsonValue::Array(arr));
        let txt = JsonValue::Object(root).to_json_string();
        let _ = safe_write(&data_dir().join("notes.json"), txt.as_bytes());
    }

    pub fn add_note(&mut self, title: String, body: String, color: usize) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let t = now_unix();
        self.notes.push(NoteItem {
            id,
            title,
            body,
            color: color % 5,
            pin: false,
            t,
        });
        self.sort();
        self.save();
        id
    }

    pub fn update_note(&mut self, id: u64, title: String, body: String, color: usize, pin: bool) {
        if let Some(n) = self.notes.iter_mut().find(|x| x.id == id) {
            n.title = title;
            n.body = body;
            n.color = color % 5;
            n.pin = pin;
            n.t = now_unix();
            self.sort();
            self.save();
        }
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(n) = self.notes.iter_mut().find(|x| x.id == id) {
            n.pin = !n.pin;
            self.sort();
            self.save();
        }
    }

    pub fn delete_note(&mut self, id: u64) {
        self.notes.retain(|x| x.id != id);
        self.save();
    }

    pub fn toggle_checklist_line(&mut self, id: u64, line_idx: usize) {
        if let Some(n) = self.notes.iter_mut().find(|x| x.id == id) {
            let mut lines: Vec<String> = n.body.lines().map(|l| l.to_string()).collect();
            if let Some(line) = lines.get_mut(line_idx) {
                if let Some(rest) = line.strip_prefix("[ ] ") {
                    *line = format!("[x] {}", rest);
                } else if let Some(rest) = line.strip_prefix("[x] ") {
                    *line = format!("[ ] {}", rest);
                } else if let Some(rest) = line.strip_prefix("- [ ] ") {
                    *line = format!("- [x] {}", rest);
                } else if let Some(rest) = line.strip_prefix("- [x] ") {
                    *line = format!("- [ ] {}", rest);
                }
            }
            n.body = lines.join("\n");
            n.t = now_unix();
            self.save();
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
