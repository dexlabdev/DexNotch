use std::sync::{Arc, Mutex};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

use crate::system::set_clipboard_text;

#[derive(Debug, Clone, Default)]
pub struct OcrResultState {
    pub active: bool,
    pub busy: bool,
    pub text: String,
    pub line_count: usize,
    pub error: Option<String>,
}

pub fn run_ocr_rect_async(state: Arc<Mutex<OcrResultState>>, rect: RECT) {
    let w = (rect.right - rect.left).abs();
    let h = (rect.bottom - rect.top).abs();
    if w < 10 || h < 10 {
        return;
    }
    if w > 3840 || h > 2160 {
        if let Ok(mut st) = state.lock() {
            st.active = true;
            st.error = Some("That area is too large. Select a smaller part.".into());
        }
        return;
    }
    {
        let Ok(mut st) = state.lock() else { return };
        st.active = true;
        st.busy = true;
        st.error = None;
        st.text.clear();
        st.line_count = 0;
    }

    // Capture screen region immediately on calling thread
    let pixels = capture_screen_bgra(rect.left.min(rect.right), rect.top.min(rect.bottom), w, h);

    std::thread::spawn(move || {
        let Some(bgra) = pixels else {
            if let Ok(mut st) = state.lock() {
                st.busy = false;
                st.error = Some("Couldn't read screen pixels. Try again.".into());
            }
            return;
        };

        let res = recognize_bgra(&bgra, w, h);
        if let Ok(mut st) = state.lock() {
            st.busy = false;
            match res {
                Ok(text) if !text.trim().is_empty() => {
                    let count = text.lines().count();
                    set_clipboard_text(&text);
                    st.text = text;
                    st.line_count = count;
                    st.error = None;
                }
                Ok(_) => {
                    st.error = Some("No text found. Try selecting a clearer area.".into());
                }
                Err(e) => {
                    st.error = Some(e);
                }
            }
        }
    });
}

fn capture_screen_bgra(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<u8>> {
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbm);
        let ok = BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY).is_ok();

        let mut buf = vec![0u8; (w * h * 4) as usize];
        if ok {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h as u32,
                Some(buf.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        if ok { Some(buf) } else { None }
    }
}

fn recognize_bgra(bgra: &[u8], w: i32, h: i32) -> Result<String, String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|_| "Windows has no OCR language installed. Add one in Settings -> Time & language.".to_string())?;

    let stream = InMemoryRandomAccessStream::new().map_err(|e| format!("{:?}", e))?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| format!("{:?}", e))?;
    writer.WriteBytes(bgra).map_err(|e| format!("{:?}", e))?;
    let buf = writer.DetachBuffer().map_err(|e| format!("{:?}", e))?;

    let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buf,
        BitmapPixelFormat::Bgra8,
        w,
        h,
        BitmapAlphaMode::Premultiplied,
    )
    .map_err(|e| format!("Bitmap: {:?}", e))?;

    let res = engine
        .RecognizeAsync(&bmp)
        .map_err(|e| format!("{:?}", e))?
        .get()
        .map_err(|e| format!("OCR failed: {:?}", e))?;

    let lines = res.Lines().map_err(|e| format!("{:?}", e))?;
    let count = lines.Size().unwrap_or(0);
    let mut out = Vec::new();
    for i in 0..count {
        if let Ok(line) = lines.GetAt(i) {
            if let Ok(t) = line.Text() {
                out.push(t.to_string_lossy());
            }
        }
    }
    Ok(out.join("\n"))
}
