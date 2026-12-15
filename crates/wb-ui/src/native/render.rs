//! Direct2D / DirectWrite 渲染上下文。
//!
//! 用软件渲染目标（`D2D1_RENDER_TARGET_TYPE_SOFTWARE`）：界面静态、硬件加速
//! 没有收益；窗口隐藏时整个上下文释放，不再常驻 D3D/DXGI 设备栈。

use std::collections::HashMap;
use std::sync::Arc;

use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, ID2D1Factory, ID2D1HwndRenderTarget,
    ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_ELLIPSE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection,
    IDWriteInlineObject, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use super::draw::{Align, Cmd, Font, ImageData, Rect};
use super::theme::Color;

const D2DERR_RECREATE_TARGET: i32 = 0x8899_000C_u32 as i32;

struct TextFmt {
    font: Font,
    align: Align,
    format: IDWriteTextFormat,
    _ellipsis: Option<IDWriteInlineObject>,
}

pub struct RenderCtx {
    factory: ID2D1Factory,
    rt: ID2D1RenderTarget,
    target: ID2D1HwndRenderTarget,
    hwnd: HWND,
    dwrite: IDWriteFactory,
    formats: Vec<TextFmt>,
    dpi: u32,
    size_px: (u32, u32),
    brushes: HashMap<u32, ID2D1SolidColorBrush>,
    stroke: ID2D1StrokeStyle,
    logo: Arc<ImageData>,
    logo_bitmap: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>,
}

impl RenderCtx {
    pub fn new(
        hwnd: HWND,
        dpi: u32,
        size_px: (u32, u32),
        logo: Arc<ImageData>,
    ) -> Result<Self, String> {
        // SAFETY: 单线程工厂；共享 DirectWrite 工厂。
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| format!("D2D1CreateFactory 失败：{e}"))?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| format!("DWriteCreateFactory 失败：{e}"))?;
        let formats = build_formats(&dwrite)?;
        let stroke = unsafe {
            factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )
        }
        .map_err(|e| format!("CreateStrokeStyle 失败：{e}"))?;
        let size_px = (size_px.0.max(1), size_px.1.max(1));
        let target = create_target(&factory, hwnd, size_px, dpi)?;
        let rt: ID2D1RenderTarget = target
            .cast()
            .map_err(|e| format!("QI ID2D1RenderTarget 失败：{e}"))?;
        Ok(Self {
            factory,
            rt,
            target,
            hwnd,
            dwrite,
            formats,
            dpi,
            size_px,
            brushes: HashMap::new(),
            stroke,
            logo,
            logo_bitmap: None,
        })
    }

    pub fn set_dpi(&mut self, dpi: u32) -> Result<(), String> {
        if dpi == self.dpi || dpi == 0 {
            return Ok(());
        }
        self.dpi = dpi;
        // SAFETY: rt 有效；D2D 按新 DPI 重新映射 DIP 坐标。
        unsafe {
            self.rt.SetDpi(dpi as f32, dpi as f32);
        }
        // 字号以 DIP 给出，DPI 由目标统一换算，文本格式无需重建。
        let _ = &self.dwrite;
        Ok(())
    }

    pub fn begin_frame(&mut self, width_px: i32, height_px: i32) -> Result<(), String> {
        if width_px <= 0 || height_px <= 0 {
            return Err(String::from("客户区为空"));
        }
        let want = (width_px as u32, height_px as u32);
        if want != self.size_px {
            // SAFETY: 尺寸为正，target 有效。
            unsafe {
                self.target
                    .Resize(&D2D_SIZE_U {
                        width: want.0,
                        height: want.1,
                    })
            }
            .map_err(|e| format!("Resize 失败：{e}"))?;
            self.size_px = want;
        }
        self.brushes.clear();
        // SAFETY: 与 end_frame 成对。
        unsafe { self.rt.BeginDraw() };
        Ok(())
    }

    pub fn end_frame(&mut self) -> Result<bool, String> {
        // SAFETY: 与 BeginDraw 配对。
        match unsafe { self.target.EndDraw(None, None) } {
            Ok(()) => Ok(false),
            Err(e) if e.code().0 == D2DERR_RECREATE_TARGET => {
                self.target = create_target(&self.factory, self.hwnd, self.size_px, self.dpi)?;
                self.rt = self
                    .target
                    .cast()
                    .map_err(|e| format!("QI ID2D1RenderTarget 失败：{e}"))?;
                self.brushes.clear();
                self.logo_bitmap = None;
                Ok(true)
            }
            Err(e) => Err(format!("EndDraw 失败：{e}")),
        }
    }

    fn brush(&mut self, color: Color) -> ID2D1SolidColorBrush {
        let key = color.key();
        if let Some(b) = self.brushes.get(&key) {
            return b.clone();
        }
        let (r, g, b, a) = color.premul_f32();
        // SAFETY: 颜色结构有效；默认画刷属性。
        let brush = unsafe {
            self.rt
                .CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None)
        }
        .unwrap_or_else(|_| {
            // 创建失败（设备丢失等）返回一个空画刷不会发生；用默认值兜底。
            unsafe {
                self.rt
                    .CreateSolidColorBrush(
                        &D2D1_COLOR_F {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        },
                        None,
                    )
            }
            .expect("透明画刷必须能创建")
        });
        self.brushes.insert(key, brush.clone());
        brush
    }

    pub fn draw(&mut self, cmd: &Cmd) {
        match cmd {
            Cmd::FillRect { rect, color } => {
                let b = self.brush(*color);
                let r = to_rect(*rect);
                unsafe { self.rt.FillRectangle(&r, &b) };
            }
            Cmd::FillRound { rect, radius, color } => {
                let b = self.brush(*color);
                let rr = to_rounded(*rect, *radius);
                unsafe { self.rt.FillRoundedRectangle(&rr, &b) };
            }
            Cmd::StrokeRound {
                rect,
                radius,
                color,
                width,
            } => {
                let b = self.brush(*color);
                let rr = to_rounded(*rect, *radius);
                unsafe { self.rt.DrawRoundedRectangle(&rr, &b, *width, None) };
            }
            Cmd::Line {
                x1,
                y1,
                x2,
                y2,
                width,
                color,
            } => {
                let b = self.brush(*color);
                unsafe {
                    self.rt.DrawLine(
                        D2D_POINT_2F { x: *x1, y: *y1 },
                        D2D_POINT_2F { x: *x2, y: *y2 },
                        &b,
                        *width,
                        Some(&self.stroke),
                    )
                };
            }
            Cmd::CircleFill { cx, cy, r, color } => {
                let b = self.brush(*color);
                let e = ellipse(*cx, *cy, *r);
                unsafe { self.rt.FillEllipse(&e, &b) };
            }
            Cmd::CircleStroke {
                cx,
                cy,
                r,
                width,
                color,
            } => {
                let b = self.brush(*color);
                let e = ellipse(*cx, *cy, *r);
                unsafe { self.rt.DrawEllipse(&e, &b, *width, Some(&self.stroke)) };
            }
            Cmd::Polyline {
                points,
                closed,
                width,
                color,
            } => {
                if points.len() < 2 {
                    return;
                }
                let b = self.brush(*color);
                let Ok(geometry) = self.build_polyline(points, *closed) else {
                    return;
                };
                unsafe {
                    self.rt.DrawGeometry(
                        &geometry,
                        &b,
                        *width,
                        Some(&self.stroke),
                    )
                };
            }
            Cmd::Text {
                text,
                rect,
                font,
                color,
                align,
            } => {
                if text.is_empty() {
                    return;
                }
                let b = self.brush(*color);
                let Some(fmt) = self.formats.iter().find(|f| f.font == *font && f.align == *align)
                else {
                    return;
                };
                let wide: Vec<u16> = text.encode_utf16().collect();
                let r = to_rect(*rect);
                unsafe {
                    self.rt.DrawText(
                        &wide,
                        &fmt.format,
                        &r,
                        &b,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    )
                };
            }
            Cmd::PushClip { rect } => {
                let r = to_rect(*rect);
                unsafe {
                    self.rt
                        .PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED)
                };
            }
            Cmd::PopClip => {
                unsafe { self.rt.PopAxisAlignedClip() };
            }
            Cmd::Logo { rect, data } => {
                self.draw_logo(*rect, data);
            }
        }
    }

    fn build_polyline(
        &self,
        points: &[(f32, f32)],
        closed: bool,
    ) -> Result<ID2D1PathGeometry, String> {
        // SAFETY: factory 有效，几何对象在函数内释放。
        let geometry: ID2D1PathGeometry = unsafe { self.factory.CreatePathGeometry() }
            .map_err(|e| format!("CreatePathGeometry 失败：{e}"))?;
        unsafe {
            let sink = geometry
                .Open()
                .map_err(|e| format!("Open 失败：{e}"))?;
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: points[0].0,
                    y: points[0].1,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            for p in &points[1..] {
                sink.AddLine(D2D_POINT_2F { x: p.0, y: p.1 });
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close().map_err(|e| format!("Close 失败：{e}"))?;
        }
        Ok(geometry)
    }

    fn draw_logo(&mut self, rect: Rect, data: &Arc<ImageData>) {
        if self.logo_bitmap.is_none() {
            let props = windows::Win32::Graphics::Direct2D::D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let size = D2D_SIZE_U {
                width: data.width,
                height: data.height,
            };
            // SAFETY: 像素缓冲与尺寸匹配，目标处于绘制期间。
            if let Ok(bitmap) = unsafe {
                self.rt.CreateBitmap(
                    size,
                    Some(data.bgra_premul.as_ptr() as *const std::ffi::c_void),
                    data.width * 4,
                    &props,
                )
            } {
                self.logo_bitmap = Some(bitmap);
            }
        }
        let Some(bitmap) = self.logo_bitmap.clone() else {
            return;
        };
        let dest = to_rect(rect);
        // SAFETY: bitmap 有效；目标处于绘制期间。
        unsafe {
            let _ = self.rt.DrawBitmap(
                &bitmap,
                Some(&dest),
                1.0,
                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        let _ = &self.logo;
    }
}

fn create_target(
    factory: &ID2D1Factory,
    hwnd: HWND,
    size_px: (u32, u32),
    dpi: u32,
) -> Result<ID2D1HwndRenderTarget, String> {
    let dpi = dpi.max(96) as f32;
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: dpi,
        dpiY: dpi,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    };
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U {
            width: size_px.0.max(1),
            height: size_px.1.max(1),
        },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    // SAFETY: 属性完整、hwnd 有效。
    let target = unsafe { factory.CreateHwndRenderTarget(&props, &hwnd_props) }
        .map_err(|e| format!("CreateHwndRenderTarget 失败：{e}"))?;
    let rt: ID2D1RenderTarget = target
        .cast()
        .map_err(|e| format!("QI ID2D1RenderTarget 失败：{e}"))?;
    unsafe {
        rt.SetTextAntialiasMode(
            windows::Win32::Graphics::Direct2D::D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
        );
    }
    Ok(target)
}

fn build_formats(dwrite: &IDWriteFactory) -> Result<Vec<TextFmt>, String> {
    let mut collection = None;
    // SAFETY: 共享工厂与本地输出指针有效。
    let collection = if unsafe { dwrite.GetSystemFontCollection(&mut collection, false) }.is_ok() {
        collection
    } else {
        None
    };
    let fonts = [
        Font::Display20,
        Font::Heading18,
        Font::Semibold14,
        Font::Body14,
        Font::Small12,
        Font::Small12Semibold,
        Font::Mono12,
        Font::Body14Wrap,
        Font::Small12Wrap,
    ];
    let aligns = [Align::Left, Align::Center, Align::Right];
    let mut out = Vec::new();
    for font in fonts {
        let weight = if font.semibold() {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        let baseline = font_baseline(collection.as_ref(), font, weight);
        for align in aligns {
            let align_c = match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let family = HSTRING::from(font.family());
            let locale = HSTRING::from("zh-CN");
            // SAFETY: 字体族 / locale 字符串在调用期间存活。
            let format = unsafe {
                dwrite.CreateTextFormat(
                    &family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    font.size(),
                    &locale,
                )
            }
            .map_err(|e| format!("创建文本格式失败：{e}"))?;
            let mut ellipsis = None;
            unsafe {
                let _ = format.SetTextAlignment(align_c);
                let _ = format.SetLineSpacing(
                    DWRITE_LINE_SPACING_METHOD_UNIFORM,
                    font.line_height(),
                    baseline,
                );
                if font.wraps() {
                    let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                } else {
                    let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    let trimming = windows::Win32::Graphics::DirectWrite::DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    if let Ok(sign) = dwrite.CreateEllipsisTrimmingSign(&format) {
                        let _ = format.SetTrimming(&trimming, &sign);
                        ellipsis = Some(sign);
                    }
                }
            }
            out.push(TextFmt {
                font,
                align,
                format,
                _ellipsis: ellipsis,
            });
        }
    }
    Ok(out)
}

/// CSS 固定 line-height 的半行距基线：浏览器按 `(行高 - (ascent + descent)) / 2 + ascent`
/// 把字形放在行盒里；DirectWrite 的 UNIFORM 行距需要显式给出同一条基线，否则字形会贴着行顶偏上。
fn font_baseline(
    collection: Option<&IDWriteFontCollection>,
    font: Font,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
) -> f32 {
    let size = font.size();
    let line_height = font.line_height();
    let metrics = collection.and_then(|collection| {
        let family_name = HSTRING::from(font.family());
        let mut index = 0u32;
        let mut exists = BOOL(0);
        // SAFETY: 字符串与本地输出指针有效。
        unsafe { collection.FindFamilyName(&family_name, &mut index, &mut exists).ok()? };
        if !exists.as_bool() {
            return None;
        }
        // SAFETY: index 来自 FindFamilyName。
        let family = unsafe { collection.GetFontFamily(index).ok()? };
        // SAFETY: 权重/伸展/字形参数为枚举常量。
        let matched = unsafe {
            family
                .GetFirstMatchingFont(
                    weight,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
                .ok()?
        };
        let mut metrics = DWRITE_FONT_METRICS::default();
        // SAFETY: 输出结构有效。
        unsafe { matched.GetMetrics(&mut metrics) };
        let em = metrics.designUnitsPerEm as f32;
        if em <= 0.0 {
            return None;
        }
        Some((
            metrics.ascent as f32 / em * size,
            metrics.descent as f32 / em * size,
        ))
    });
    // 字体族缺失时按 Segoe UI Variable 的比例兜底（2210/514 / 2048）。
    let (ascent, descent) = metrics.unwrap_or((size * 1.0791, size * 0.2510));
    (line_height - (ascent + descent)) / 2.0 + ascent
}

fn to_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn to_rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
    D2D1_ROUNDED_RECT {
        rect: to_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

fn ellipse(cx: f32, cy: f32, r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: D2D_POINT_2F { x: cx, y: cy },
        radiusX: r,
        radiusY: r,
    }
}
