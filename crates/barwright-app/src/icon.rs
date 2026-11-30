//! 栏匠托盘图标的像素：16×16 BGRA，现场生成，不引入图像库。
//!
//! 图案是三根高矮不同的竖条，对应"任务栏上多个窗口按钮"这一产品主题；
//! 颜色取 Windows 强调色系，深色与浅色任务栏上都可辨认。

use wb_shell::tray::{IconPixels, ICON_BYTES, ICON_EDGE};

/// 三根竖条：`(起始 x, 结束 x（含）, 高度)`，都从图标底边向上生长。
const BARS: [(i32, i32, i32); 3] = [(2, 4, 8), (6, 8, 12), (10, 12, 6)];

/// 竖条颜色：RGB `#4FC3F7`，DIB 口径是 BGRA。
const BAR_BGRA: [u8; 4] = [0xF7, 0xC3, 0x4F, 0xFF];

/// 生成图标像素。纯函数，同一输入永远得到同一图案。
#[must_use]
pub fn pixels() -> IconPixels {
    let mut pixels = [0u8; ICON_BYTES];
    for (x0, x1, height) in BARS {
        for x in x0..=x1 {
            for y in (ICON_EDGE - height)..ICON_EDGE {
                let index = ((y * ICON_EDGE + x) * 4) as usize;
                pixels[index..index + 4].copy_from_slice(&BAR_BGRA);
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(x: i32, y: i32) -> u8 {
        pixels_at(pixels(), x, y)[3]
    }

    fn pixels_at(px: IconPixels, x: i32, y: i32) -> [u8; 4] {
        let index = ((y * ICON_EDGE + x) * 4) as usize;
        [
            px[index],
            px[index + 1],
            px[index + 2],
            px[index + 3],
        ]
    }

    #[test]
    fn bars_are_opaque_and_background_is_transparent() {
        let px = pixels();
        // 三根竖条的全部像素不透明：3 × (8 + 12 + 6) = 78。
        let opaque = px.iter().skip(3).step_by(4).filter(|a| **a != 0).count();
        assert_eq!(opaque, 78, "竖条像素数不对");
        // 四角必须在图形之外。
        for (x, y) in [(0, 0), (15, 0), (0, 15), (15, 15)] {
            assert_eq!(alpha_at(x, y), 0, "({x},{y}) 不应被绘制");
        }
        // 每根竖条的底部中心必须被绘制。
        assert_eq!(alpha_at(3, 15), 0xFF);
        assert_eq!(alpha_at(7, 15), 0xFF);
        assert_eq!(alpha_at(11, 15), 0xFF);
    }

    #[test]
    fn pixels_are_deterministic() {
        assert_eq!(pixels(), pixels());
    }
}
