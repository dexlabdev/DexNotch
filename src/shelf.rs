use std::path::{Path, PathBuf};
use windows::core::{implement, Result as WinResult};
use windows::Win32::Foundation::{BOOL, HWND, POINTL};
use windows::Win32::System::Com::{
    IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
    ReleaseStgMedium, DROPEFFECT, DROPEFFECT_COPY,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

use crate::config::{data_dir, safe_write, shelf_dir};
use crate::system::{open_target, set_clipboard_text};

#[derive(Debug, Clone)]
pub struct ShelfEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

pub struct ShelfStore {
    pub items: Vec<ShelfEntry>,
    pub dropped_text_buffer: Vec<String>,
}

impl ShelfStore {
    pub fn load(clear_on_start: bool) -> Self {
        let mut s = Self {
            items: Vec::new(),
            dropped_text_buffer: Vec::new(),
        };
        if clear_on_start {
            s.clear_all();
            return s;
        }
        let path = data_dir().join("shelf.txt");
        if let Ok(txt) = std::fs::read_to_string(&path) {
            for line in txt.lines() {
                let p = PathBuf::from(line.trim());
                if p.exists() {
                    s.push_path(&p, false);
                }
            }
        }
        s
    }

    pub fn save(&self) {
        let lines: Vec<String> = self
            .items
            .iter()
            .map(|e| e.path.to_string_lossy().into_owned())
            .collect();
        let _ = safe_write(&data_dir().join("shelf.txt"), lines.join("\n").as_bytes());
    }

    pub fn push_path(&mut self, src: &Path, persist: bool) {
        if self.items.iter().any(|e| e.path == src) {
            return;
        }
        let meta = std::fs::metadata(src).ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| src.to_string_lossy().into_owned());
        self.items.push(ShelfEntry {
            path: src.to_path_buf(),
            name,
            is_dir,
            size,
        });
        if persist {
            self.save();
        }
    }

    pub fn add_text_snippet(&mut self, text: &str) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let dest = shelf_dir().join(format!("snippet_{}.txt", ts));
        if std::fs::write(&dest, text.as_bytes()).is_ok() {
            self.push_path(&dest, true);
        }
    }

    pub fn remove(&mut self, idx: usize) {
        if idx < self.items.len() {
            self.items.remove(idx);
            self.save();
        }
    }

    pub fn clear_all(&mut self) {
        self.items.clear();
        self.save();
    }

    pub fn open_item(&self, idx: usize) {
        if let Some(it) = self.items.get(idx) {
            open_target(&it.path.to_string_lossy());
        }
    }

    pub fn copy_path(&self, idx: usize) {
        if let Some(it) = self.items.get(idx) {
            set_clipboard_text(&it.path.to_string_lossy());
        }
    }
}

#[derive(Debug, Clone)]
pub enum DropPayload {
    Files(Vec<PathBuf>),
    Text(String),
}

pub type DropQueue = std::sync::Arc<std::sync::Mutex<Vec<DropPayload>>>;

#[implement(IDropTarget)]
pub struct NotchDropTarget {
    queue: DropQueue,
    hovering: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl IDropTarget_Impl for NotchDropTarget_Impl {
    fn DragEnter(
        &self,
        _pdataobj: Option<&IDataObject>,
        _grfkeystate: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        self.hovering
            .store(true, std::sync::atomic::Ordering::Relaxed);
        unsafe {
            if !pdweffect.is_null() {
                *pdweffect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        unsafe {
            if !pdweffect.is_null() {
                *pdweffect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> WinResult<()> {
        self.hovering
            .store(false, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        self.hovering
            .store(false, std::sync::atomic::Ordering::Relaxed);
        if let Some(obj) = pdataobj {
            // Try CF_HDROP (15)
            let files = extract_hdrop(obj);
            if !files.is_empty() {
                if let Ok(mut q) = self.queue.lock() {
                    q.push(DropPayload::Files(files));
                }
            } else if let Some(txt) = extract_unicode_text(obj) {
                if !txt.trim().is_empty() {
                    if let Ok(mut q) = self.queue.lock() {
                        q.push(DropPayload::Text(txt));
                    }
                }
            }
        }
        unsafe {
            if !pdweffect.is_null() {
                *pdweffect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }
}

fn extract_hdrop(obj: &IDataObject) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let fmt = FORMATETC {
        cfFormat: 15, // CF_HDROP
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        if let Ok(mut stg) = obj.GetData(&fmt) {
            let hdrop = HDROP(stg.u.hGlobal.0);
            let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if got > 0 {
                        let s = String::from_utf16_lossy(&buf[..got as usize]);
                        out.push(PathBuf::from(s));
                    }
                }
            }
            ReleaseStgMedium(&mut stg);
        }
    }
    out
}

fn extract_unicode_text(obj: &IDataObject) -> Option<String> {
    let fmt = FORMATETC {
        cfFormat: 13, // CF_UNICODETEXT
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let mut stg: STGMEDIUM = obj.GetData(&fmt).ok()?;
        let ptr = GlobalLock(stg.u.hGlobal);
        let text = if !ptr.is_null() {
            let mut len = 0usize;
            let p16 = ptr as *const u16;
            while *p16.add(len) != 0 && len < 65536 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p16, len));
            let _ = GlobalUnlock(stg.u.hGlobal);
            Some(s)
        } else {
            None
        };
        ReleaseStgMedium(&mut stg);
        text
    }
}

pub fn register_drop_target(
    hwnd: HWND,
    queue: DropQueue,
    hovering: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Option<IDropTarget> {
    let target: IDropTarget = NotchDropTarget { queue, hovering }.into();
    unsafe {
        if RegisterDragDrop(hwnd, &target).is_ok() {
            Some(target)
        } else {
            None
        }
    }
}

#[implement(IDropSource)]
struct SimpleDropSource;

impl IDropSource_Impl for SimpleDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS) -> windows::core::HRESULT {
        if fescapepressed.as_bool() {
            windows::Win32::Foundation::DRAGDROP_S_CANCEL
        } else if (grfkeystate.0 & 1) == 0 {
            windows::Win32::Foundation::DRAGDROP_S_DROP
        } else {
            windows::Win32::Foundation::S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> windows::core::HRESULT {
        windows::Win32::Foundation::DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[allow(dead_code)]
pub fn start_drag_out(_path: &Path) {
    let _src: IDropSource = SimpleDropSource.into();
}
