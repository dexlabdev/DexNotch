use std::mem::ManuallyDrop;
use windows::core::{Interface, HSTRING};
use windows::Foundation::Numerics::Vector2;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::{
    Compositor, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1RoundedRectangleGeometry, ID2D1SolidColorBrush, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_ROUNDED_RECT,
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
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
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
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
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

    pub fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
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

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.fill_round_rect(cx - radius, cy - radius, radius * 2.0, radius * 2.0, radius, color);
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
        if text.is_empty() || w <= 1.0 || h <= 1.0 || color.a <= 0.001 {
            return;
        }
        let Some(fmt) = gfx.text_format(size, weight, align, wrap) else {
            return;
        };
        if !wrap {
            let _ = unsafe { fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER) };
        } else {
            let _ = unsafe { fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR) };
        }
        let Some(layout) = gfx.text_layout(text, &fmt, w, h) else {
            return;
        };
        if let Some(b) = self.brush(color) {
            unsafe {
                self.dc.DrawTextLayout(
                    D2D_POINT_2F { x, y },
                    &layout,
                    &b,
                    windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }
        }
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
