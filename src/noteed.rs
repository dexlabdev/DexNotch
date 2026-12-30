use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_S};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, GetWindowTextW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW,
    WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WNDCLASSEXW, WS_CAPTION, WS_CHILD,
    WS_EX_TOPMOST, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL, ES_AUTOVSCROLL,
    ES_MULTILINE, ES_WANTRETURN,
};

use crate::fx::try_eval_quick;
use crate::notes::NOTE_COLORS;
use crate::system::to_wide;

const ID_TITLE: usize = 101;
const ID_BODY: usize = 102;
const ID_BTN_SAVE: usize = 103;
const ID_BTN_CHECKLIST: usize = 104;
const ID_BTN_CALC: usize = 105;
const ID_BTN_SUMMARIZE: usize = 106;
const ID_BTN_FIX: usize = 107;
const ID_BTN_COLOR: usize = 108;

#[derive(Debug, Clone)]
pub enum NoteEditorAction {
    Save {
        id: u64,
        title: String,
        body: String,
        color: usize,
    },
    AiTool {
        id: u64,
        tool: &'static str,
        body: String,
    },
}

pub struct NoteEditorWindow {
    pub hwnd: HWND,
    pub edit_title: HWND,
    pub edit_body: HWND,
    pub note_id: u64,
    pub color: usize,
    pub visible: bool,
    pub pending_actions: Vec<NoteEditorAction>,
}

impl NoteEditorWindow {
    pub fn new() -> Option<Box<Self>> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let cls = w!("DexNotchNoteEditor");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(note_ed_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                    windows::Win32::Graphics::Gdi::GetStockObject(
                        windows::Win32::Graphics::Gdi::DKGRAY_BRUSH,
                    )
                    .0,
                ),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                cls,
                w!("DexNotch Note"),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
                220,
                160,
                480,
                440,
                None,
                None,
                hinst,
                None,
            )
            .ok()?;

            let edit_cls = w!("EDIT");
            let btn_cls = w!("BUTTON");

            let edit_title = CreateWindowExW(
                Default::default(),
                edit_cls,
                w!(""),
                WS_CHILD | WS_VISIBLE | windows::Win32::UI::WindowsAndMessaging::WS_BORDER,
                16,
                14,
                432,
                28,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU(ID_TITLE as _),
                hinst,
                None,
            )
            .ok()?;

            let edit_body = CreateWindowExW(
                Default::default(),
                edit_cls,
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_VSCROLL
                    | windows::Win32::UI::WindowsAndMessaging::WS_BORDER
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                        (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
                    ),
                16,
                50,
                432,
                292,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU(ID_BODY as _),
                hinst,
                None,
            )
            .ok()?;

            let btns = [
                (ID_BTN_SAVE, "Save", 16, 354, 72),
                (ID_BTN_CHECKLIST, "[ ] List", 94, 354, 72),
                (ID_BTN_CALC, "= Math", 172, 354, 68),
                (ID_BTN_COLOR, "Color", 246, 354, 62),
                (ID_BTN_FIX, "AI Fix", 314, 354, 64),
                (ID_BTN_SUMMARIZE, "AI Sum", 384, 354, 64),
            ];
            for (id, label, x, y, w) in btns {
                let wl = to_wide(label);
                let _ = CreateWindowExW(
                    Default::default(),
                    btn_cls,
                    windows::core::PCWSTR(wl.as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    x,
                    y,
                    w,
                    32,
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::HMENU(id as _),
                    hinst,
                    None,
                );
            }

            let mut boxed = Box::new(Self {
                hwnd,
                edit_title,
                edit_body,
                note_id: 0,
                color: 0,
                visible: false,
                pending_actions: Vec::new(),
            });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&mut *boxed as *mut Self) as isize);
            Some(boxed)
        }
    }

    pub fn open_note(&mut self, id: u64, title: &str, body: &str, color: usize) {
        self.note_id = id;
        self.color = color % 5;
        self.visible = true;
        let wt = to_wide(title);
        let wb = to_wide(&body.replace('\n', "\r\n"));
        let cname = NOTE_COLORS[self.color].1;
        let cap = to_wide(&format!("DexNotch Note — {}", cname));
        unsafe {
            let _ = SetWindowTextW(self.hwnd, windows::core::PCWSTR(cap.as_ptr()));
            let _ = SetWindowTextW(self.edit_title, windows::core::PCWSTR(wt.as_ptr()));
            let _ = SetWindowTextW(self.edit_body, windows::core::PCWSTR(wb.as_ptr()));
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
    }

    pub fn set_body_text(&self, body: &str) {
        let wb = to_wide(&body.replace('\n', "\r\n"));
        unsafe {
            let _ = SetWindowTextW(self.edit_body, windows::core::PCWSTR(wb.as_ptr()));
        }
    }

    fn read_fields(&self) -> (String, String) {
        unsafe {
            let mut tbuf = [0u16; 512];
            let tlen = GetWindowTextW(self.edit_title, &mut tbuf) as usize;
            let title = String::from_utf16_lossy(&tbuf[..tlen]);

            let mut bbuf = vec![0u16; 32768];
            let blen = GetWindowTextW(self.edit_body, &mut bbuf) as usize;
            let body = String::from_utf16_lossy(&bbuf[..blen]).replace("\r\n", "\n");
            (title, body)
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn note_ed_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NoteEditorWindow;
    match msg {
        WM_COMMAND if !ptr.is_null() => {
            let ed = &mut *ptr;
            let id = wparam.0 & 0xFFFF;
            match id {
                ID_BTN_SAVE => {
                    let (title, body) = ed.read_fields();
                    ed.pending_actions.push(NoteEditorAction::Save {
                        id: ed.note_id,
                        title,
                        body,
                        color: ed.color,
                    });
                }
                ID_BTN_CHECKLIST => {
                    let (_, mut body) = ed.read_fields();
                    if !body.is_empty() && !body.ends_with('\n') {
                        body.push('\n');
                    }
                    body.push_str("[ ] ");
                    ed.set_body_text(&body);
                }
                ID_BTN_CALC => {
                    let (_, body) = ed.read_fields();
                    let mut lines: Vec<String> = body.lines().map(|l| l.to_string()).collect();
                    if let Some(last) = lines.last_mut() {
                        if let Some(res) = try_eval_quick(last) {
                            if last.trim_end().ends_with('=') {
                                *last = format!("{} {}", last.trim_end(), res);
                            } else {
                                *last = format!("{} = {}", last.trim_end(), res);
                            }
                            ed.set_body_text(&lines.join("\n"));
                        }
                    }
                }
                ID_BTN_COLOR => {
                    ed.color = (ed.color + 1) % 5;
                    let cap = to_wide(&format!("DexNotch Note — {}", NOTE_COLORS[ed.color].1));
                    let _ = SetWindowTextW(hwnd, windows::core::PCWSTR(cap.as_ptr()));
                }
                ID_BTN_FIX => {
                    let (_, body) = ed.read_fields();
                    ed.pending_actions.push(NoteEditorAction::AiTool {
                        id: ed.note_id,
                        tool: "fix",
                        body,
                    });
                }
                ID_BTN_SUMMARIZE => {
                    let (_, body) = ed.read_fields();
                    ed.pending_actions.push(NoteEditorAction::AiTool {
                        id: ed.note_id,
                        tool: "summarize",
                        body,
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else if wparam.0 == VK_S.0 as usize || wparam.0 == VK_RETURN.0 as usize {
                if !ptr.is_null() {
                    let ed = &mut *ptr;
                    let (title, body) = ed.read_fields();
                    ed.pending_actions.push(NoteEditorAction::Save {
                        id: ed.note_id,
                        title,
                        body,
                        color: ed.color,
                    });
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if !ptr.is_null() {
                let ed = &mut *ptr;
                let (title, body) = ed.read_fields();
                ed.pending_actions.push(NoteEditorAction::Save {
                    id: ed.note_id,
                    title,
                    body,
                    color: ed.color,
                });
                ed.visible = false;
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
