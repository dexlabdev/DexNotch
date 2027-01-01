use std::mem::ManuallyDrop;
use windows::core::{Interface, HSTRING};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::{
    Compositor, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual,
};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_FLAT, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM,
    D2D1_DASH_STYLE_SOLID, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1Bitmap1,
    ID2D1Device, ID2D1DeviceContext, ID2D1Factory, ID2D1Factory1, ID2D1Geometry,
    ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RadialGradientBrush, ID2D1RenderTarget,
    ID2D1RoundedRectangleGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Imaging::D2D::IWICImagingFactory2;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapDecoder,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 1.0)
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a: a.clamp(0.0, 1.0), ..self }
    }

    pub fn scale_alpha(self, factor: f32) -> Self {
        self.with_alpha(self.a * factor.clamp(0.0, 1.0))
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let u = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * u,
            g: self.g + (other.g - self.g) * u,
            b: self.b + (other.b - self.b) * u,
            a: self.a + (other.a - self.a) * u,
        }
    }

    pub fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GradStop {
    pub pos: f32,
    pub color: Color,
}

#[derive(Debug, Clone, Copy)]
pub struct NotchMetrics {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rb: f32,
    pub rt: f32,
    pub ear: f32,
}

/// Computes exact Nusa notch corner radii and concave ear radius from target box and detach/capsule blend.
pub fn notch_metrics(cx: f32, y: f32, w: f32, h: f32, det: f32, cap: f32) -> NotchMetrics {
    let op = ((h - 30.0) / 110.0).clamp(0.0, 1.0);
    let rb_base = (14.0 + 18.0 * op).min(h * 0.5).min(w * 0.5);
    let rb_cap = (h * 0.5).min(24.0).min(w * 0.5);
    let rb = rb_base + (rb_cap - rb_base) * cap.clamp(0.0, 1.0);
    let rt = rb * ((det - 0.3) / 0.7).clamp(0.0, 1.0);
    let ear = ((10.0 + 12.0 * op) * (1.0 - (det / 0.35).clamp(0.0, 1.0)))
        .min((h - rb).max(0.0))
        .max(0.0);
    NotchMetrics {
        x: cx - w * 0.5,
        y,
        w,
        h,
        rb,
        rt,
        ear,
    }
}

fn matrix_rotation(angle_deg: f32, cx: f32, cy: f32) -> Matrix3x2 {
    let rad = angle_deg.to_radians();
    let (s, c) = rad.sin_cos();
    Matrix3x2 {
        M11: c,
        M12: s,
        M21: -s,
        M22: c,
        M31: cx - c * cx + s * cy,
        M32: cy - s * cx - c * cy,
    }
}

/// Builds the Direct2D ID2D1PathGeometry for the Nusa notch (concave top ears + rounded bottom, or detached capsule).
pub fn build_notch_geometry(gfx: &GfxContext, m: NotchMetrics) -> Option<(ID2D1PathGeometry, D2D_RECT_F)> {
    unsafe {
        let geom = gfx.d2d_factory.CreatePathGeometry().ok()?;
        let sink = geom.Open().ok()?;
        let x = m.x;
        let y = m.y;
        let w = m.w.max(2.0);
        let h = m.h.max(2.0);
        let rb = m.rb;
        let rt = m.rt;
        let e = m.ear;

        if e > 0.05 {
            sink.BeginFigure(D2D_POINT_2F { x: x - e, y }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: x + w + e, y });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + w, y: y + e },
                size: D2D_SIZE_F { width: e, height: e },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        } else if rt > 0.05 {
            sink.BeginFigure(D2D_POINT_2F { x: x + rt, y }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: x + w - rt, y });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + w, y: y + rt },
                size: D2D_SIZE_F { width: rt, height: rt },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        } else {
            sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: x + w, y });
        }

        if (y + h - rb) > (y + e.max(rt)) {
            sink.AddLine(D2D_POINT_2F { x: x + w, y: y + h - rb });
        }
        if rb > 0.05 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + w - rb, y: y + h },
                size: D2D_SIZE_F { width: rb, height: rb },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: x + rb, y: y + h });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x, y: y + h - rb },
                size: D2D_SIZE_F { width: rb, height: rb },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        } else {
            sink.AddLine(D2D_POINT_2F { x, y: y + h });
        }

        if e > 0.05 {
            sink.AddLine(D2D_POINT_2F { x, y: y + e });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x - e, y },
                size: D2D_SIZE_F { width: e, height: e },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        } else if rt > 0.05 {
            sink.AddLine(D2D_POINT_2F { x, y: y + rt });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + rt, y },
                size: D2D_SIZE_F { width: rt, height: rt },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        } else {
            sink.AddLine(D2D_POINT_2F { x, y });
        }

        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;

        let bounds = D2D_RECT_F {
            left: x - e - 1.0,
            top: y - 1.0,
            right: x + w + e + 1.0,
            bottom: y + h + 1.0,
        };
        Some((geom.into(), bounds))
    }
}

/// Samples the notch outline as GDI POINTs so SetWindowRgn matches the concave-ear silhouette cleanly.
pub fn notch_region_points(m: NotchMetrics) -> Vec<POINT> {
    let mut pts = Vec::with_capacity(48);
    let x = m.x;
    let y = m.y;
    let w = m.w.max(2.0);
    let h = m.h.max(2.0);
    let rb = m.rb;
    let rt = m.rt;
    let e = m.ear;
    let push = |pts: &mut Vec<POINT>, px: f32, py: f32| {
        pts.push(POINT {
            x: px.round() as i32,
            y: py.round() as i32,
        });
    };
    let sample_arc = |pts: &mut Vec<POINT>, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: usize| {
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            push(pts, cx + r * a.cos(), cy + r * a.sin());
        }
    };

    let pi = std::f32::consts::PI;
    if e > 0.5 {
        push(&mut pts, x - e, y);
        sample_arc(&mut pts, x + w + e, y + e, e, -pi * 0.5, -pi, 8);
    } else if rt > 0.5 {
        sample_arc(&mut pts, x + w - rt, y + rt, rt, -pi * 0.5, 0.0, 6);
    } else {
        push(&mut pts, x, y);
        push(&mut pts, x + w, y);
    }

    if rb > 0.5 {
        sample_arc(&mut pts, x + w - rb, y + h - rb, rb, 0.0, pi * 0.5, 8);
        sample_arc(&mut pts, x + rb, y + h - rb, rb, pi * 0.5, pi, 8);
    } else {
        push(&mut pts, x + w, y + h);
        push(&mut pts, x, y + h);
    }

    if e > 0.5 {
        sample_arc(&mut pts, x - e, y + e, e, 0.0, -pi * 0.5, 8);
    } else if rt > 0.5 {
        sample_arc(&mut pts, x + rt, y + rt, rt, pi, pi * 1.5, 6);
    }
    pts
}

pub struct GfxContext {
    pub d3d_device: ID3D11Device,
    pub d2d_factory: ID2D1Factory1,
    pub d2d_device: ID2D1Device,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory2,
    pub dcomp_device: IDCompositionDevice,
    // Optional Windows.UI.Composition HostBackdrop support for Frosted Glass
    pub _dq_controller: Option<DispatcherQueueController>,
    pub compositor: Option<Compositor>,
}

impl GfxContext {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let levels = [
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let mut d3d_device = None;
            let res = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                None,
            );
            if res.is_err() {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut d3d_device),
                    None,
                    None,
                )
                .map_err(|e| format!("D3D11CreateDevice failed: {:?}", e))?;
            }
            let d3d_device = d3d_device.ok_or("No D3D11 device")?;
            let dxgi_device: IDXGIDevice = d3d_device
                .cast()
                .map_err(|e| format!("IDXGIDevice cast: {:?}", e))?;

            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory: {:?}", e))?;
            let d2d_device = d2d_factory
                .CreateDevice(&dxgi_device)
                .map_err(|e| format!("CreateDevice: {:?}", e))?;

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory: {:?}", e))?;

            let wic: IWICImagingFactory2 =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("WIC factory: {:?}", e))?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                .map_err(|e| format!("DCompositionCreateDevice: {:?}", e))?;

            // Initialize DispatcherQueue + WinRT Compositor for optional HostBackdrop glass
            let opts = DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            };
            let dq = CreateDispatcherQueueController(opts).ok();
            let compositor = if dq.is_some() {
                Compositor::new().ok()
            } else {
                None
            };

            Ok(Self {
                d3d_device,
                d2d_factory,
                d2d_device,
                dwrite,
                wic,
                dcomp_device,
                _dq_controller: dq,
                compositor,
            })
        }
    }

    pub fn text_format(
        &self,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        wrap: bool,
    ) -> Option<IDWriteTextFormat> {
        let w = match weight {
            FontWeight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            FontWeight::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            FontWeight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            FontWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        unsafe {
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    &HSTRING::from("Segoe UI"),
                    None,
                    w,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(8.0),
                    &HSTRING::from("en-us"),
                )
                .ok()?;
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if !wrap {
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, Some(&ellipsis));
                }
            }
            Some(fmt)
        }
    }

    pub fn text_layout(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        max_w: f32,
        max_h: f32,
    ) -> Option<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.dwrite
                .CreateTextLayout(&wide, fmt, max_w.max(1.0), max_h.max(1.0))
                .ok()
        }
    }

    pub fn measure_text_width(&self, text: &str, size: f32, weight: FontWeight) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Some(fmt) = self.text_format(size, weight, TextAlign::Left, true) else {
            return text.chars().count() as f32 * size * 0.52;
        };
        let _ = unsafe { fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) };
        let Some(layout) = self.text_layout(text, &fmt, 4096.0, 200.0) else {
            return text.chars().count() as f32 * size * 0.52;
        };
        let mut tm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut tm) }.is_ok() {
            tm.widthIncludingTrailingWhitespace.max(tm.width)
        } else {
            text.chars().count() as f32 * size * 0.52
        }
    }

    pub fn measure_wrapped_height(
        &self,
        text: &str,
        max_w: f32,
        size: f32,
        weight: FontWeight,
    ) -> f32 {
        if text.is_empty() {
            return size * 1.3;
        }
        let Some(fmt) = self.text_format(size, weight, TextAlign::Center, true) else {
            return size * 1.3;
        };
        let Some(layout) = self.text_layout(text, &fmt, max_w.max(16.0), 400.0) else {
            return size * 1.3;
        };
        let mut tm = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut tm) }.is_ok() {
            tm.height
        } else {
            size * 1.3
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontWeight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

pub struct WindowSurface {
    pub hwnd: HWND,
    pub swap_chain: IDXGISwapChain1,
    pub dc: ID2D1DeviceContext,
    pub _dcomp_target: IDCompositionTarget,
    pub _dcomp_visual: IDCompositionVisual,
    pub width: u32,
    pub height: u32,
    // Optional HostBackdrop glass layer
    pub _glass_target: Option<DesktopWindowTarget>,
    pub glass_root: Option<ContainerVisual>,
    pub glass_sprite: Option<SpriteVisual>,
}

impl WindowSurface {
    pub fn new(gfx: &GfxContext, hwnd: HWND, width: u32, height: u32) -> Result<Self, String> {
        let w = width.max(8);
        let h = height.max(8);
        unsafe {
            let dxgi_device: IDXGIDevice = gfx
                .d3d_device
                .cast()
                .map_err(|e| format!("IDXGIDevice: {:?}", e))?;
            let adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| format!("GetAdapter: {:?}", e))?;
            let factory: IDXGIFactory2 = adapter
                .GetParent()
                .map_err(|e| format!("GetParent IDXGIFactory2: {:?}", e))?;

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: windows::Win32::Graphics::Dxgi::DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };

            let swap_chain = factory
                .CreateSwapChainForComposition(&gfx.d3d_device, &desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition: {:?}", e))?;

            let dcomp_target = gfx
                .dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd: {:?}", e))?;
            let dcomp_visual = gfx
                .dcomp_device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual: {:?}", e))?;
            dcomp_visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("SetContent: {:?}", e))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("SetRoot: {:?}", e))?;
            gfx.dcomp_device
                .Commit()
                .map_err(|e| format!("Commit: {:?}", e))?;

            let dc = gfx
                .d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext: {:?}", e))?;

            let mut surf = Self {
                hwnd,
                swap_chain,
                dc,
                _dcomp_target: dcomp_target,
                _dcomp_visual: dcomp_visual,
                width: w,
                height: h,
                _glass_target: None,
                glass_root: None,
                glass_sprite: None,
            };
            surf.bind_backbuffer()?;
            Ok(surf)
        }
    }

    pub fn setup_glass_backdrop(&mut self, gfx: &GfxContext) {
        let Some(comp) = &gfx.compositor else {
            return;
        };
        if self._glass_target.is_some() {
            return;
        }
        unsafe {
            let Ok(interop) = comp.cast::<ICompositorDesktopInterop>() else {
                return;
            };
            let Ok(target) = interop.CreateDesktopWindowTarget(self.hwnd, false) else {
                return;
            };
            let Ok(root) = comp.CreateContainerVisual() else {
                return;
            };
            let _ = target.SetRoot(&root);
            if let Ok(sprite) = comp.CreateSpriteVisual() {
                if let Ok(brush) = comp.CreateHostBackdropBrush() {
                    let _ = sprite.SetBrush(&brush);
                    let _ = sprite.SetOpacity(0.0);
                    let _ = root.Children().and_then(|c| c.InsertAtTop(&sprite));
                    self.glass_sprite = Some(sprite);
                }
            }
            self.glass_root = Some(root);
            self._glass_target = Some(target);
        }
    }

    pub fn update_glass_clip(&self, gfx: &GfxContext, x: f32, y: f32, w: f32, h: f32, radius: f32, opacity: f32) {
        let (Some(comp), Some(sprite)) = (&gfx.compositor, &self.glass_sprite) else {
            return;
        };
        let _ = sprite.SetOffset(windows::Foundation::Numerics::Vector3 { X: x, Y: y, Z: 0.0 });
        let _ = sprite.SetSize(Vector2 { X: w.max(0.0), Y: h.max(0.0) });
        let _ = sprite.SetOpacity(opacity.clamp(0.0, 1.0));
        if let Ok(geom) = comp.CreateRoundedRectangleGeometry() {
            let _ = geom.SetSize(Vector2 { X: w.max(0.0), Y: h.max(0.0) });
            let _ = geom.SetCornerRadius(Vector2 { X: radius, Y: radius });
            if let Ok(clip) = comp.CreateGeometricClipWithGeometry(&geom) {
                let _ = sprite.SetClip(&clip);
            }
        }
    }

    pub fn linear_gradient_brush(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: &[GradStop],
    ) -> Option<ID2D1LinearGradientBrush> {
        if stops.is_empty() {
            return None;
        }
        let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|s| D2D1_GRADIENT_STOP {
                position: s.pos,
                color: s.color.to_d2d(),
            })
            .collect();
        unsafe {
            let rt: ID2D1RenderTarget = self.dc.cast().ok()?;
            let col = rt
                .CreateGradientStopCollection(&d2d_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: x0, y: y0 },
                endPoint: D2D_POINT_2F { x: x1, y: y1 },
            };
            let bp = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2::identity(),
            };
            rt.CreateLinearGradientBrush(&props, Some(&bp), &col).ok()
        }
    }

    pub fn radial_gradient_brush(
        &self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        stops: &[GradStop],
    ) -> Option<ID2D1RadialGradientBrush> {
        if stops.is_empty() || rx <= 0.1 || ry <= 0.1 {
            return None;
        }
        let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|s| D2D1_GRADIENT_STOP {
                position: s.pos,
                color: s.color.to_d2d(),
            })
            .collect();
        unsafe {
            let rt: ID2D1RenderTarget = self.dc.cast().ok()?;
            let col = rt
                .CreateGradientStopCollection(&d2d_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: rx,
                radiusY: ry,
            };
            let bp = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2::identity(),
            };
            rt.CreateRadialGradientBrush(&props, Some(&bp), &col).ok()
        }
    }

    pub fn fill_radial_glow(&self, cx: f32, cy: f32, rx: f32, ry: f32, stops: &[GradStop]) {
        if let Some(b) = self.radial_gradient_brush(cx, cy, rx, ry, stops) {
            let el = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: rx,
                radiusY: ry,
            };
            unsafe {
                self.dc.FillEllipse(&el, &b);
            }
        }
    }

    pub fn dashed_stroke_style(
        &self,
        gfx: &GfxContext,
        dash: f32,
        gap: f32,
        round: bool,
    ) -> Option<ID2D1StrokeStyle> {
        let cap = if round { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT };
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: cap,
            endCap: cap,
            dashCap: cap,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            dashOffset: 0.0,
        };
        let dashes = [dash.max(0.5), gap.max(0.5)];
        unsafe {
            let f0: ID2D1Factory = gfx.d2d_factory.cast().ok()?;
            f0.CreateStrokeStyle(&props, Some(&dashes)).ok()
        }
    }

    pub fn round_stroke_style(&self, gfx: &GfxContext) -> Option<ID2D1StrokeStyle> {
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        unsafe {
            let f0: ID2D1Factory = gfx.d2d_factory.cast().ok()?;
            f0.CreateStrokeStyle(&props, None).ok()
        }
    }

    fn bind_backbuffer(&mut self) -> Result<(), String> {
        unsafe {
            self.dc.SetTarget(None);
            let surface: IDXGISurface = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("GetBuffer: {:?}", e))?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let target = self
                .dc
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| format!("CreateBitmapFromDxgiSurface: {:?}", e))?;
            self.dc.SetTarget(&target);
            Ok(())
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        let w = width.max(8);
        let h = height.max(8);
        if w == self.width && h == self.height {
            return Ok(());
        }
        unsafe {
            self.dc.SetTarget(None);
            self.swap_chain
                .ResizeBuffers(
                    0,
                    w,
                    h,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    windows::Win32::Graphics::Dxgi::DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(|e| format!("ResizeBuffers: {:?}", e))?;
        }
        self.width = w;
        self.height = h;
        self.bind_backbuffer()
    }

    pub fn begin_draw(&self) {
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
    }

    pub fn end_draw(&self) -> Result<(), String> {
        unsafe {
            self.dc
                .EndDraw(None, None)
                .map_err(|e| format!("EndDraw FAILED: {:?}", e))?;
            self.swap_chain
                .Present(1, DXGI_PRESENT(0))
                .ok()
                .map_err(|e| format!("Present FAILED: {:?}", e))?;
            Ok(())
        }
    }

    pub fn brush(&self, color: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&color.to_d2d(), None).ok() }
    }

    pub fn fill_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.dc.FillRoundedRectangle(&rr, &b);
            }
        }
    }

    pub fn stroke_round_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke: f32,
        color: Color,
    ) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.dc.DrawRoundedRectangle(&rr, &b, stroke, None);
            }
        }
    }

    pub fn fill_geometry(&self, geom: &ID2D1Geometry, color: Color) {
        if color.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(color) {
            unsafe {
                self.dc.FillGeometry(geom, &b, None);
            }
        }
    }

    pub fn fill_geometry_gradient(
        &self,
        geom: &ID2D1Geometry,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: &[GradStop],
    ) {
        if let Some(b) = self.linear_gradient_brush(x0, y0, x1, y1, stops) {
            unsafe {
                self.dc.FillGeometry(geom, &b, None);
            }
        }
    }

    pub fn stroke_geometry(&self, geom: &ID2D1Geometry, stroke: f32, color: Color) {
        if color.a <= 0.001 || stroke <= 0.0 {
            return;
        }
        if let Some(b) = self.brush(color) {
            unsafe {
                self.dc.DrawGeometry(geom, &b, stroke, None);
            }
        }
    }

    /// Strokes a glass rim gradient matching Nusa's diagonal gRim stop weights.
    pub fn stroke_geometry_rim(
        &self,
        geom: &ID2D1Geometry,
        bounds: D2D_RECT_F,
        stroke: f32,
        alpha: f32,
    ) {
        let stops = [
            GradStop { pos: 0.00, color: Color::rgba(255, 255, 255, 0.34 * alpha) },
            GradStop { pos: 0.24, color: Color::rgba(255, 255, 255, 0.09 * alpha) },
            GradStop { pos: 0.50, color: Color::rgba(255, 255, 255, 0.028 * alpha) },
            GradStop { pos: 0.74, color: Color::rgba(255, 255, 255, 0.04 * alpha) },
            GradStop { pos: 1.00, color: Color::rgba(255, 255, 255, 0.16 * alpha) },
        ];
        if let Some(b) = self.linear_gradient_brush(
            bounds.left,
            bounds.top,
            bounds.right,
            bounds.bottom,
            &stops,
        ) {
            unsafe {
                self.dc.DrawGeometry(geom, &b, stroke, None);
            }
        }
    }

    pub fn stroke_round_rect_rim(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke: f32,
        alpha: f32,
    ) {
        if w <= 0.0 || h <= 0.0 || alpha <= 0.001 {
            return;
        }
        let stops = [
            GradStop { pos: 0.00, color: Color::rgba(255, 255, 255, 0.32 * alpha) },
            GradStop { pos: 0.25, color: Color::rgba(255, 255, 255, 0.08 * alpha) },
            GradStop { pos: 0.55, color: Color::rgba(255, 255, 255, 0.025 * alpha) },
            GradStop { pos: 1.00, color: Color::rgba(255, 255, 255, 0.14 * alpha) },
        ];
        if let Some(b) = self.linear_gradient_brush(x, y, x + w, y + h, &stops) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.dc.DrawRoundedRectangle(&rr, &b, stroke, None);
            }
        }
    }

    pub fn stroke_round_rect_dashed(
        &self,
        gfx: &GfxContext,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke: f32,
        color: Color,
        dash: f32,
        gap: f32,
    ) {
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        if let (Some(b), Some(st)) = (
            self.brush(color),
            self.dashed_stroke_style(gfx, dash / stroke.max(0.5), gap / stroke.max(0.5), true),
        ) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.dc.DrawRoundedRectangle(&rr, &b, stroke, &st);
            }
        }
    }

    pub fn fill_round_rect_grad(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: &[GradStop],
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        if let Some(b) = self.linear_gradient_brush(x0, y0, x1, y1, stops) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: r,
                radiusY: r,
            };
            unsafe {
                self.dc.FillRoundedRectangle(&rr, &b);
            }
        }
    }

    pub fn fill_radial_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, stops: &[GradStop]) {
        if let Some(b) = self.radial_gradient_brush(cx, cy, rx, ry, stops) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: rx,
                radiusY: ry,
            };
            unsafe {
                self.dc.FillEllipse(&el, &b);
            }
        }
    }

    pub fn fill_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, color: Color) {
        if rx <= 0.0 || ry <= 0.0 || color.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(color) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: rx,
                radiusY: ry,
            };
            unsafe {
                self.dc.FillEllipse(&el, &b);
            }
        }
    }

    pub fn fill_ellipse_rot(
        &self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        angle_deg: f32,
        color: Color,
    ) {
        if rx <= 0.0 || ry <= 0.0 || color.a <= 0.001 {
            return;
        }
        let Some(b) = self.brush(color) else { return };
        unsafe {
            let mut prev = Matrix3x2::default();
            self.dc.GetTransform(&mut prev);
            let rot = matrix_rotation(angle_deg, cx, cy);
            self.dc.SetTransform(&(rot * prev));
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: rx,
                radiusY: ry,
            };
            self.dc.FillEllipse(&el, &b);
            self.dc.SetTransform(&prev);
        }
    }

    /// Draws an arc centered at (cx, cy) from start_deg clockwise by sweep_deg.
    pub fn draw_arc(
        &self,
        gfx: &GfxContext,
        cx: f32,
        cy: f32,
        radius: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke: f32,
        color: Color,
        round_cap: bool,
    ) {
        if radius <= 0.5 || sweep_deg.abs() < 0.2 || color.a <= 0.001 {
            return;
        }
        let sweep = sweep_deg.clamp(-359.8, 359.8);
        let a0 = start_deg.to_radians();
        let a1 = (start_deg + sweep).to_radians();
        let p0 = D2D_POINT_2F {
            x: cx + radius * a0.cos(),
            y: cy + radius * a0.sin(),
        };
        let p1 = D2D_POINT_2F {
            x: cx + radius * a1.cos(),
            y: cy + radius * a1.sin(),
        };
        let large_arc = if sweep.abs() > 180.0 {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        };
        let dir = if sweep >= 0.0 {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        };
        unsafe {
            let Ok(geom) = gfx.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geom.Open() else { return };
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p1,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: dir,
                arcSize: large_arc,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_err() {
                return;
            }
            if let Some(b) = self.brush(color) {
                let st = if round_cap { self.round_stroke_style(gfx) } else { None };
                self.dc.DrawGeometry(&geom, &b, stroke, st.as_ref());
            }
        }
    }

    pub fn draw_ring(
        &self,
        gfx: &GfxContext,
        cx: f32,
        cy: f32,
        radius: f32,
        progress: f32,
        stroke: f32,
        bg: Color,
        fg: Color,
    ) {
        if let Some(b) = self.brush(bg) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.dc.DrawEllipse(&el, &b, stroke, None);
            }
        }
        let p = progress.clamp(0.0, 1.0);
        if p > 0.002 {
            self.draw_arc(gfx, cx, cy, radius, -90.0, 359.8 * p, stroke, fg, true);
        }
    }

    pub fn draw_arc_grad(
        &self,
        gfx: &GfxContext,
        cx: f32,
        cy: f32,
        radius: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke: f32,
        stops: &[GradStop],
        round_cap: bool,
    ) {
        if sweep_deg.abs() < 0.2 {
            return;
        }
        let sweep = sweep_deg.clamp(-359.8, 359.8);
        let a0 = start_deg.to_radians();
        let a1 = (start_deg + sweep).to_radians();
        let p0 = D2D_POINT_2F {
            x: cx + radius * a0.cos(),
            y: cy + radius * a0.sin(),
        };
        let p1 = D2D_POINT_2F {
            x: cx + radius * a1.cos(),
            y: cy + radius * a1.sin(),
        };
        let large_arc = if sweep.abs() > 180.0 {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        };
        let dir = if sweep >= 0.0 {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        };
        unsafe {
            let Ok(geom) = gfx.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geom.Open() else { return };
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p1,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: dir,
                arcSize: large_arc,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_err() {
                return;
            }
            if let Some(b) = self.linear_gradient_brush(cx - radius, cy - radius, cx + radius, cy + radius, stops) {
                let st = if round_cap { self.round_stroke_style(gfx) } else { None };
                self.dc.DrawGeometry(&geom, &b, stroke, st.as_ref());
            }
        }
    }

    pub fn draw_ring_grad(
        &self,
        gfx: &GfxContext,
        cx: f32,
        cy: f32,
        radius: f32,
        progress: f32,
        stroke: f32,
        bg: Color,
        stops: &[GradStop],
    ) {
        if let Some(b) = self.brush(bg) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.dc.DrawEllipse(&el, &b, stroke, None);
            }
        }
        let p = progress.clamp(0.0, 1.0);
        if p >= 0.995 {
            if let Some(b) = self.linear_gradient_brush(cx - radius, cy - radius, cx + radius, cy + radius, stops) {
                let el = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: radius,
                    radiusY: radius,
                };
                unsafe {
                    self.dc.DrawEllipse(&el, &b, stroke, None);
                }
            }
        } else if p > 0.002 {
            self.draw_arc_grad(gfx, cx, cy, radius, -90.0, 359.8 * p, stroke, stops, true);
        }
    }

    pub fn draw_polyline(
        &self,
        gfx: &GfxContext,
        pts: &[(f32, f32)],
        stroke: f32,
        color: Color,
        closed: bool,
        round_cap: bool,
    ) {
        if pts.len() < 2 || color.a <= 0.001 {
            return;
        }
        unsafe {
            let Ok(geom) = gfx.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geom.Open() else { return };
            sink.BeginFigure(D2D_POINT_2F { x: pts[0].0, y: pts[0].1 }, D2D1_FIGURE_BEGIN_HOLLOW);
            for &(px, py) in &pts[1..] {
                sink.AddLine(D2D_POINT_2F { x: px, y: py });
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            if sink.Close().is_err() {
                return;
            }
            if let Some(b) = self.brush(color) {
                let st = if round_cap { self.round_stroke_style(gfx) } else { None };
                self.dc.DrawGeometry(&geom, &b, stroke, st.as_ref());
            }
        }
    }

    pub fn fill_polygon(&self, gfx: &GfxContext, pts: &[(f32, f32)], color: Color) {
        if pts.len() < 3 || color.a <= 0.001 {
            return;
        }
        unsafe {
            let Ok(geom) = gfx.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geom.Open() else { return };
            sink.BeginFigure(D2D_POINT_2F { x: pts[0].0, y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            for &(px, py) in &pts[1..] {
                sink.AddLine(D2D_POINT_2F { x: px, y: py });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_err() {
                return;
            }
            if let Some(b) = self.brush(color) {
                self.dc.FillGeometry(&geom, &b, None);
            }
        }
    }

    /// Renders Nusa's cyan-halo glowing eyes (`eyes(cx, cy)`).
    pub fn draw_mascot_eyes(
        &self,
        cx: f32,
        cy: f32,
        sep: f32,
        scale: f32,
        blink_scale_y: f32,
        look_dx: f32,
        look_dy: f32,
        smile_t: f32,
    ) {
        let half = sep * 0.5;
        let halo_stops = [
            GradStop { pos: 0.00, color: Color::rgba(140, 217, 255, 0.55) },
            GradStop { pos: 0.60, color: Color::rgba(89, 166, 255, 0.15) },
            GradStop { pos: 1.00, color: Color::rgba(77, 140, 255, 0.0) },
        ];
        for side in [-1.0_f32, 1.0_f32] {
            let ex = cx + side * half + look_dx;
            let ey = cy + look_dy;
            self.fill_radial_ellipse(ex, ey, 8.6 * scale, 12.0 * scale, &halo_stops);
            if smile_t > 0.5 {
                // Happy squinted arc `^ ^`
                let r = 4.6 * scale;
                let pts = [
                    (ex - r, ey + 1.5 * scale),
                    (ex - r * 0.5, ey - 1.5 * scale),
                    (ex, ey - 2.6 * scale),
                    (ex + r * 0.5, ey - 1.5 * scale),
                    (ex + r, ey + 1.5 * scale),
                ];
                if let Some(b) = self.brush(Color::rgb(255, 255, 255)) {
                    for w in pts.windows(2) {
                        unsafe {
                            self.dc.DrawLine(
                                D2D_POINT_2F { x: w[0].0, y: w[0].1 },
                                D2D_POINT_2F { x: w[1].0, y: w[1].1 },
                                &b,
                                2.2 * scale,
                                None,
                            );
                        }
                    }
                }
            } else {
                let ry = (5.4 * scale * blink_scale_y).max(0.8 * scale);
                self.fill_ellipse(ex, ey, 3.7 * scale, ry, Color::rgb(255, 255, 255));
            }
        }
    }

    /// Renders Nusa's 6-petal Ask AI loading spinner.
    pub fn draw_petal_spinner(&self, cx: f32, cy: f32, angle_deg: f32, scale: f32, opacity: f32) {
        if opacity <= 0.01 {
            return;
        }
        let rad_orbit = 6.2 * scale;
        for i in 0..6 {
            let deg = angle_deg + i as f32 * 60.0;
            let theta = deg.to_radians();
            let px = cx + rad_orbit * theta.cos();
            let py = cy + rad_orbit * theta.sin();
            let col = Color::rgba(255, 255, 255, opacity * (0.45 + 0.55 * ((i as f32) / 5.0)));
            self.fill_ellipse_rot(px, py, 1.65 * scale, 2.9 * scale, deg + 90.0, col);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.fill_round_rect(cx - radius, cy - radius, radius * 2.0, radius * 2.0, radius, color);
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, radius: f32, stroke: f32, color: Color) {
        if radius <= 0.1 || color.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(color) {
            let el = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.dc.DrawEllipse(&el, &b, stroke, None);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, color: Color) {
        if let Some(b) = self.brush(color) {
            unsafe {
                self.dc.DrawLine(
                    D2D_POINT_2F { x: x1, y: y1 },
                    D2D_POINT_2F { x: x2, y: y2 },
                    &b,
                    stroke,
                    None,
                );
            }
        }
    }

    pub fn draw_text(
        &self,
        gfx: &GfxContext,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Color,
        wrap: bool,
    ) {
        self.draw_text_styled(gfx, text, x, y, w, h, size, weight, align, color, wrap, false);
    }

    pub fn draw_text_styled(
        &self,
        gfx: &GfxContext,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Color,
        wrap: bool,
        strike: bool,
    ) {
        self.draw_text_full(
            gfx,
            text,
            x,
            y,
            w,
            h,
            size,
            weight,
            align,
            color,
            wrap,
            strike,
            !wrap,
        );
    }

    pub fn draw_text_centered(
        &self,
        gfx: &GfxContext,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Color,
        wrap: bool,
    ) {
        self.draw_text_full(
            gfx,
            text,
            x,
            y,
            w,
            h,
            size,
            weight,
            align,
            color,
            wrap,
            false,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_full(
        &self,
        gfx: &GfxContext,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Color,
        wrap: bool,
        strike: bool,
        center_v: bool,
    ) {
        if text.is_empty() || w <= 1.0 || h <= 1.0 || color.a <= 0.001 {
            return;
        }
        let Some(fmt) = gfx.text_format(size, weight, align, wrap) else {
            return;
        };
        let _ = unsafe {
            fmt.SetParagraphAlignment(if center_v {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            })
        };
        let Some(layout) = gfx.text_layout(text, &fmt, w, h) else {
            return;
        };
        if strike {
            let len = text.encode_utf16().count() as u32;
            unsafe {
                let _ = layout.SetStrikethrough(
                    true,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: len,
                    },
                );
            }
        }
        if let Some(b) = self.brush(color) {
            unsafe {
                let mut opts =
                    windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
                if !wrap || center_v {
                    opts |= windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP;
                }
                self.dc.DrawTextLayout(
                    D2D_POINT_2F { x, y },
                    &layout,
                    &b,
                    opts,
                );
            }
        }
    }

    pub fn push_geometry_clip(&self, geom: &ID2D1Geometry, bounds: D2D_RECT_F) -> bool {
        unsafe {
            let layer_params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS1 {
                contentBounds: bounds,
                geometricMask: ManuallyDrop::new(Some(geom.clone())),
                maskAntialiasMode:
                    windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&layer_params, None);
        }
        true
    }

    pub fn push_round_clip(&self, gfx: &GfxContext, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        let Ok(geom): Result<ID2D1RoundedRectangleGeometry, _> =
            (unsafe { gfx.d2d_factory.CreateRoundedRectangleGeometry(&rr) })
        else {
            return false;
        };
        unsafe {
            let layer_params = windows::Win32::Graphics::Direct2D::D2D1_LAYER_PARAMETERS1 {
                contentBounds: rr.rect,
                geometricMask: ManuallyDrop::new(Some(geom.into())),
                maskAntialiasMode: windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: windows::Foundation::Numerics::Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: windows::Win32::Graphics::Direct2D::D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&layer_params, None);
        }
        true
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.dc.PopLayer();
        }
    }

    pub fn bitmap_from_bytes(&self, gfx: &GfxContext, bytes: &[u8]) -> Option<ID2D1Bitmap1> {
        if bytes.is_empty() {
            return None;
        }
        unsafe {
            let stream = gfx.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder: IWICBitmapDecoder = gfx
                .wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let converter = gfx.wic.CreateFormatConverter().ok()?;
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
            let bmp = self.dc.CreateBitmapFromWicBitmap(&converter, None).ok()?;
            Some(bmp)
        }
    }

    pub fn draw_bitmap(&self, bmp: &ID2D1Bitmap1, x: f32, y: f32, w: f32, h: f32, opacity: f32) {
        let dest = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            self.dc.DrawBitmap(
                bmp,
                Some(&dest),
                opacity,
                windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
        }
    }

    /// Draws Nusa's two-tone rounded inbox tray + downward arrow icon for the Shelf drop zone.
    pub fn draw_shelf_tray_icon(&self, gfx: &GfxContext, icx: f32, icy: f32) {
        let tray_w = 13.0_f32;
        let top_w = 9.2_f32;
        let r_bot = 3.6_f32;
        let r_top = 2.0_f32;

        // 1. Recessed darker open tray pocket (rounded top corners, angled side walls)
        if let Ok(pocket) = unsafe { gfx.d2d_factory.CreatePathGeometry() } {
            if let Ok(sink) = unsafe { pocket.Open() } {
                unsafe {
                    sink.BeginFigure(
                        D2D_POINT_2F { x: icx - top_w + r_top, y: icy - 2.2 },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    sink.AddLine(D2D_POINT_2F { x: icx + top_w - r_top, y: icy - 2.2 });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx + top_w, y: icy - 2.2 + r_top },
                        size: D2D_SIZE_F { width: r_top, height: r_top },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(D2D_POINT_2F { x: icx + tray_w, y: icy + 5.2 });
                    sink.AddLine(D2D_POINT_2F { x: icx + tray_w, y: icy + 13.4 - r_bot });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx + tray_w - r_bot, y: icy + 13.4 },
                        size: D2D_SIZE_F { width: r_bot, height: r_bot },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(D2D_POINT_2F { x: icx - tray_w + r_bot, y: icy + 13.4 });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx - tray_w, y: icy + 13.4 - r_bot },
                        size: D2D_SIZE_F { width: r_bot, height: r_bot },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(D2D_POINT_2F { x: icx - tray_w, y: icy + 5.2 });
                    sink.AddLine(D2D_POINT_2F { x: icx - top_w, y: icy - 2.2 + r_top });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx - top_w + r_top, y: icy - 2.2 },
                        size: D2D_SIZE_F { width: r_top, height: r_top },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                }
                let pocket_geom: ID2D1Geometry = pocket.into();
                self.fill_geometry(&pocket_geom, Color::rgba(255, 255, 255, 0.22));
            }
        }

        // 2. Smooth silver-grey front lip with wide curved crescent cutout & rounded outer corners
        if let Ok(front) = unsafe { gfx.d2d_factory.CreatePathGeometry() } {
            if let Ok(sink) = unsafe { front.Open() } {
                let y_lip = icy + 4.8;
                let y_bot = icy + 13.6;
                let dip_w = 5.4_f32;
                unsafe {
                    sink.BeginFigure(
                        D2D_POINT_2F { x: icx - tray_w, y: y_lip },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    sink.AddLine(D2D_POINT_2F { x: icx - dip_w, y: y_lip });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx + dip_w, y: y_lip },
                        size: D2D_SIZE_F { width: dip_w, height: 4.5 },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(D2D_POINT_2F { x: icx + tray_w, y: y_lip });
                    sink.AddLine(D2D_POINT_2F { x: icx + tray_w, y: y_bot - r_bot });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx + tray_w - r_bot, y: y_bot },
                        size: D2D_SIZE_F { width: r_bot, height: r_bot },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(D2D_POINT_2F { x: icx - tray_w + r_bot, y: y_bot });
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: icx - tray_w, y: y_bot - r_bot },
                        size: D2D_SIZE_F { width: r_bot, height: r_bot },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                }
                let front_geom: ID2D1Geometry = front.into();
                self.fill_geometry(&front_geom, Color::rgba(255, 255, 255, 0.68));
            }
        }

        // 3. Soft rounded downward arrow descending into the tray
        let arrow_col = Color::rgba(255, 255, 255, 0.44);
        self.draw_polyline(
            gfx,
            &[(icx, icy - 13.5), (icx, icy - 3.0)],
            2.0,
            arrow_col,
            false,
            true,
        );
        self.draw_polyline(
            gfx,
            &[
                (icx - 4.0, icy - 6.8),
                (icx, icy - 2.6),
                (icx + 4.0, icy - 6.8),
            ],
            2.0,
            arrow_col,
            false,
            true,
        );
    }

    /// Draws Nusa's 6-petal rotating sparkle mark (used in Notes AI button & Summarizing header).
    pub fn draw_petal_mark(
        &self,
        cx: f32,
        cy: f32,
        scale: f32,
        spin_rad: f32,
        time: f32,
        live: bool,
        alpha: f32,
    ) {
        if alpha <= 0.01 {
            return;
        }
        for i in 0..6 {
            let phase = (i as f32) * std::f32::consts::FRAC_PI_3;
            let wave = if live {
                let s = 0.5 + 0.5 * (time * 4.2 - phase).sin();
                s * s * (3.0 - 2.0 * s)
            } else {
                0.55
            };
            let p = 0.62 + 0.55 * wave;
            let ang = spin_rad + phase;
            let rad = (4.4 + 0.6 * wave) * scale;
            let px = cx + ang.sin() * rad;
            let py = cy - ang.cos() * rad;
            let deg = ang.to_degrees();
            self.fill_ellipse_rot(
                px,
                py,
                1.5 * p * scale,
                2.7 * p * scale,
                deg,
                Color::rgba(255, 255, 255, alpha * (0.32 + 0.68 * wave)),
            );
        }
    }

    /// Draws Nusa's folded-corner colored note emblem (`14x16` default scaled cleanly).
    pub fn draw_mini_note_icon(&self, x: f32, y: f32, w: f32, h: f32, rx: f32, accent: Color) {
        let sx = w / 14.0;
        let sy = h / 16.0;
        self.fill_round_rect(x, y, w, h, rx, accent);
        let dark = Color::rgba(
            (accent.r * 0.68 * 255.0) as u8,
            (accent.g * 0.68 * 255.0) as u8,
            (accent.b * 0.68 * 255.0) as u8,
            accent.a,
        );
        self.fill_round_rect(
            x + 9.5 * sx,
            y,
            4.5 * sx,
            4.5 * sy,
            1.2 * sx,
            dark,
        );
        let ink = Color::rgba(24, 20, 4, accent.a * 0.85);
        for (ly, lw) in [(7.0, 7.0), (10.2, 7.0), (13.2, 4.2)] {
            self.draw_line(
                x + 3.5 * sx,
                y + ly * sy,
                x + (3.5 + lw) * sx,
                y + ly * sy,
                (1.25 * sy).max(1.0),
                ink,
            );
        }
    }

    /// Draws a clean trash icon centered at `(cx, cy)`.
    pub fn draw_trash_icon(&self, gfx: &GfxContext, cx: f32, cy: f32, col: Color) {
        self.draw_line(cx - 5.0, cy - 3.6, cx + 5.0, cy - 3.6, 1.3, col);
        self.draw_line(cx - 1.8, cy - 5.4, cx + 1.8, cy - 5.4, 1.3, col);
        self.draw_polyline(
            gfx,
            &[
                (cx - 3.8, cy - 3.6),
                (cx - 3.0, cy + 5.0),
                (cx + 3.0, cy + 5.0),
                (cx + 3.8, cy - 3.6),
            ],
            1.3,
            col,
            false,
            true,
        );
    }

    /// Draws a clean bookmark/pin icon centered at `(cx, cy)`.
    pub fn draw_pin_icon(&self, gfx: &GfxContext, cx: f32, cy: f32, col: Color, filled: bool) {
        if filled {
            self.fill_round_rect(cx - 2.3, cy - 5.2, 4.6, 5.8, 1.2, col);
        } else {
            self.stroke_round_rect(cx - 2.3, cy - 5.2, 4.6, 5.8, 1.2, 1.2, col);
        }
        self.draw_line(cx - 3.8, cy + 0.8, cx + 3.8, cy + 0.8, 1.3, col);
        self.draw_line(cx, cy + 0.8, cx, cy + 5.4, 1.3, col);
        let _ = gfx;
    }
}

/// Extracts a rich, dark-compatible ambient glow color from album artwork bytes.
/// Monochrome / desaturated covers fall back to deep obsidian sapphire so they never wash into grey fog.
pub fn extract_album_glow(gfx: &GfxContext, bytes: &[u8]) -> Color {
    let fallback = Color::rgb(28, 58, 138);
    if bytes.is_empty() {
        return fallback;
    }
    let decoded: Option<[u8; 16 * 16 * 4]> = unsafe {
        let stream = gfx.wic.CreateStream().ok();
        let decoder: Option<IWICBitmapDecoder> = stream.and_then(|s| {
            s.InitializeFromMemory(bytes).ok()?;
            gfx.wic
                .CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()
        });
        decoder.and_then(|dec| {
            let frame = dec.GetFrame(0).ok()?;
            let scaler = gfx.wic.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&frame, 16, 16, WICBitmapInterpolationModeFant)
                .ok()?;
            let conv = gfx.wic.CreateFormatConverter().ok()?;
            conv.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
            let mut buf = [0u8; 16 * 16 * 4];
            conv.CopyPixels(std::ptr::null(), 16 * 4, &mut buf).ok()?;
            Some(buf)
        })
    };

    let Some(buf) = decoded else {
        return fallback;
    };

    let mut wr = 0.0_f32;
    let mut wg = 0.0_f32;
    let mut wb = 0.0_f32;
    let mut wsum = 0.0_f32;

    for px in buf.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        if a < 0.5 {
            continue;
        }
        let b = (px[0] as f32 / a).clamp(0.0, 255.0);
        let g = (px[1] as f32 / a).clamp(0.0, 255.0);
        let r = (px[2] as f32 / a).clamp(0.0, 255.0);
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        if max_c < 30.0 || min_c > 236.0 {
            continue;
        }
        let sat = (max_c - min_c) / max_c.max(1.0);
        if sat < 0.14 {
            continue;
        }
        let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0;
        let lum_score = 1.0 - (lum - 0.50).abs() * 1.25;
        let weight = sat.powi(3) * 8.0 * lum_score.max(0.18);
        wr += r * weight;
        wg += g * weight;
        wb += b * weight;
        wsum += weight;
    }

    if wsum <= 0.04 {
        return fallback;
    }
    let mut r = (wr / wsum) / 255.0;
    let mut g = (wg / wsum) / 255.0;
    let mut b = (wb / wsum) / 255.0;
    let max_c = r.max(g).max(b).max(0.001);
    let min_c = r.min(g).min(b);
    let sat = (max_c - min_c) / max_c;
    if sat < 0.16 {
        return fallback;
    }
    // Rich vividness + controlled peak luminance so dark notch & white lyrics stay razor sharp
    let mid = (max_c + min_c) * 0.5;
    let boost = 1.42_f32;
    r = (mid + (r - mid) * boost).clamp(0.0, 1.0);
    g = (mid + (g - mid) * boost).clamp(0.0, 1.0);
    b = (mid + (b - mid) * boost).clamp(0.0, 1.0);
    let peak = r.max(g).max(b).max(0.05);
    let scale = if peak > 0.56 {
        0.56 / peak
    } else if peak < 0.28 {
        (0.32 / peak).min(1.4)
    } else {
        1.0
    };
    Color {
        r: (r * scale).clamp(0.04, 0.58),
        g: (g * scale).clamp(0.04, 0.58),
        b: (b * scale).clamp(0.06, 0.64),
        a: 1.0,
    }
}

pub fn rect_contains(x: f32, y: f32, w: f32, h: f32, px: f32, py: f32) -> bool {
    px >= x && px <= x + w && py >= y && py <= y + h
}

pub fn client_rect(hwnd: HWND) -> RECT {
    let mut rc = RECT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
    }
    rc
}

#[allow(dead_code)]
fn _unused(_s: D2D_SIZE_U) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_2x2_bmp(rgb: [u8; 3]) -> Vec<u8> {
        // 54-byte BITMAPFILEHEADER + BITMAPINFOHEADER + 2 rows of 2x 24bpp pixels padded to 8 bytes each
        let mut b = Vec::with_capacity(70);
        b.extend_from_slice(b"BM");
        b.extend_from_slice(&70u32.to_le_bytes()); // file size
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&54u32.to_le_bytes()); // pixel offset
        b.extend_from_slice(&40u32.to_le_bytes()); // DIB header size
        b.extend_from_slice(&2i32.to_le_bytes()); // w
        b.extend_from_slice(&2i32.to_le_bytes()); // h
        b.extend_from_slice(&1u16.to_le_bytes()); // planes
        b.extend_from_slice(&24u16.to_le_bytes()); // bpp
        b.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
        b.extend_from_slice(&16u32.to_le_bytes()); // image size
        b.extend_from_slice(&2835i32.to_le_bytes());
        b.extend_from_slice(&2835i32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        for _row in 0..2 {
            for _col in 0..2 {
                b.push(rgb[2]);
                b.push(rgb[1]);
                b.push(rgb[0]);
            }
            b.extend_from_slice(&[0, 0]);
        }
        b
    }

    #[test]
    fn monochrome_cover_uses_deep_indigo_not_grey_fog() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let gfx = GfxContext::new().expect("GfxContext");
        let gray_bmp = make_2x2_bmp([185, 185, 185]);
        let col = extract_album_glow(&gfx, &gray_bmp);
        assert!(col.b > col.r + 0.15, "expected deep indigo fallback, got {:?}", (col.r, col.g, col.b));
        assert!(col.r < 0.25 && col.g < 0.35);

        let vibrant_bmp = make_2x2_bmp([220, 40, 60]);
        let vcol = extract_album_glow(&gfx, &vibrant_bmp);
        assert!(vcol.r > vcol.b, "expected warm red extract, got {:?}", (vcol.r, vcol.g, vcol.b));
        assert!(vcol.r <= 0.60, "expected capped luminance, got {}", vcol.r);
    }

    #[test]
    fn measure_text_width_grows_with_longer_lyrics() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let gfx = GfxContext::new().expect("GfxContext");
        let short_w = gfx.measure_text_width("Hello", 16.4, FontWeight::Bold);
        let long_w = gfx.measure_text_width(
            "You in those little high-waisted shorts, oh",
            16.4,
            FontWeight::Bold,
        );
        assert!(long_w > short_w * 3.0 && long_w > 240.0, "short={} long={}", short_w, long_w);
    }
}
