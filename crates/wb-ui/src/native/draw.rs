//! 平台无关的绘制命令列表。
//!
//! 布局层只产出 `Vec<Cmd>`；`render.rs` 负责把命令交给 Direct2D。
//! 这样布局、主题与控件几何可以单测，不需要真实窗口。

use std::sync::Arc;

/// 逻辑像素矩形（DIP，左上原点）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - dx * 2.0).max(0.0),
            h: (self.h - dy * 2.0).max(0.0),
        }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    pub fn intersect(self, other: Rect) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        (r > x && b > y).then(|| Rect::new(x, y, r - x, b - y))
    }

    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

/// 文字样式（字号 / 字重 / 字体族与行高都来自样式表）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// 页面标题：Display 20/28 Semibold。
    Display20,
    /// 对话框标题：Text 18/24 Semibold。
    Heading18,
    /// 行标题 / 节标题：Text 14/20 Semibold。
    Semibold14,
    /// 正文：Text 14/20。
    Body14,
    /// 辅助说明：Small 12/16。
    Small12,
    /// 强调的小字：Small 12/16 Semibold。
    Small12Semibold,
    /// 路径与网址：Mono 12/16。
    Mono12,
    /// 更新说明正文：Text 14，自动换行。
    Body14Wrap,
    /// 提示条文字：Small 12，自动换行。
    Small12Wrap,
}

impl Font {
    pub const fn size(self) -> f32 {
        match self {
            Self::Display20 => 20.0,
            Self::Heading18 => 18.0,
            Self::Semibold14 | Self::Body14 | Self::Body14Wrap => 14.0,
            Self::Small12
            | Self::Small12Semibold
            | Self::Mono12
            | Self::Small12Wrap => 12.0,
        }
    }

    pub const fn line_height(self) -> f32 {
        match self {
            Self::Display20 => 28.0,
            Self::Heading18 => 24.0,
            Self::Semibold14 | Self::Body14 | Self::Body14Wrap => 20.0,
            Self::Small12
            | Self::Small12Semibold
            | Self::Mono12
            | Self::Small12Wrap => 16.0,
        }
    }

    pub const fn semibold(self) -> bool {
        matches!(
            self,
            Self::Display20
                | Self::Heading18
                | Self::Semibold14
                | Self::Small12Semibold
        )
    }

    pub const fn family(self) -> &'static str {
        match self {
            Self::Display20 => "Segoe UI Variable Display",
            Self::Small12 | Self::Small12Semibold | Self::Small12Wrap => "Segoe UI Variable Small",
            Self::Mono12 => "Cascadia Mono",
            _ => "Segoe UI Variable Text",
        }
    }

    pub const fn wraps(self) -> bool {
        matches!(self, Self::Body14Wrap | Self::Small12Wrap)
    }
}

/// 文字水平对齐。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// 已解码的图片（预乘 BGRA，直接给 D2D 位图）。
#[derive(Debug)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
}

/// 一条绘制命令。
#[derive(Debug, Clone)]
pub enum Cmd {
    FillRect {
        rect: Rect,
        color: super::theme::Color,
    },
    FillRound {
        rect: Rect,
        radius: f32,
        color: super::theme::Color,
    },
    StrokeRound {
        rect: Rect,
        radius: f32,
        color: super::theme::Color,
        width: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        width: f32,
        color: super::theme::Color,
    },
    CircleFill {
        cx: f32,
        cy: f32,
        r: f32,
        color: super::theme::Color,
    },
    CircleStroke {
        cx: f32,
        cy: f32,
        r: f32,
        width: f32,
        color: super::theme::Color,
    },
    Polyline {
        points: Vec<(f32, f32)>,
        closed: bool,
        width: f32,
        color: super::theme::Color,
    },
    Text {
        text: String,
        rect: Rect,
        font: Font,
        color: super::theme::Color,
        align: Align,
    },
    PushClip {
        rect: Rect,
    },
    PopClip,
    Logo {
        rect: Rect,
        data: Arc<ImageData>,
    },
}

/// 把 PNG 解成预乘 BGRA。
pub fn decode_png(bytes: &[u8]) -> Result<ImageData, String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|e| format!("PNG 解码失败：{e}"))?;
    let mut buf = vec![0u8; reader.output_buffer_size().ok_or_else(|| String::from("PNG 缓冲区大小未知"))?];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG 读取失败：{e}"))?;
    let pixels = &buf[..info.buffer_size()];
    let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
    match info.color_type {
        png::ColorType::Rgba => {
            for px in pixels.chunks_exact(4) {
                let a = px[3] as u32;
                out.push(((px[2] as u32 * a + 127) / 255) as u8);
                out.push(((px[1] as u32 * a + 127) / 255) as u8);
                out.push(((px[0] as u32 * a + 127) / 255) as u8);
                out.push(a as u8);
            }
        }
        png::ColorType::Rgb => {
            for px in pixels.chunks_exact(3) {
                out.push(px[2]);
                out.push(px[1]);
                out.push(px[0]);
                out.push(255);
            }
        }
        other => return Err(format!("不支持的 PNG 像素格式：{other:?}")),
    }
    Ok(ImageData {
        width: info.width,
        height: info.height,
        bgra_premul: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_intersection_clips_to_viewport() {
        let viewport = Rect::new(0.0, 40.0, 100.0, 100.0);
        let r = Rect::new(10.0, 20.0, 200.0, 200.0);
        let clipped = r.intersect(viewport).expect("应有交集");
        assert_eq!(clipped, Rect::new(10.0, 40.0, 90.0, 100.0));

        let outside = Rect::new(200.0, 200.0, 10.0, 10.0);
        assert!(outside.intersect(viewport).is_none(), "视口外不产生命中区");
    }

    #[test]
    fn embedded_logo_decodes_to_premultiplied_bgra() {
        let logo = decode_png(include_bytes!("../logo.png")).expect("logo 可解码");
        assert_eq!((logo.width, logo.height), (128, 128));
        assert_eq!(logo.bgra_premul.len(), 128 * 128 * 4);
        // 预乘约束：每个通道不得超过 alpha。
        for px in logo.bgra_premul.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }
}
