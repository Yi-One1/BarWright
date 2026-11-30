//! 栏匠托盘图标的像素：16×16 BGRA。
//!
//! **首选 exe 里的图标资源**（`resources/barwright.ico`，与资源管理器里显示的
//! 应用图标同一个），这样任务栏托盘、exe 属性页、开始菜单看到的是同一张图；
//! 资源取不到时**回退**到程序化画的三根竖条，绝不把空白图标挂上托盘。
//!
//! 竖条图案对应"任务栏上多个窗口按钮"这一产品主题；颜色取 Windows 强调色系，
//! 深色与浅色任务栏上都可辨认。

use wb_shell::tray::{IconPixels, ICON_BYTES, ICON_EDGE};

/// 图标资源 ID：`resources/barwright.rc` 里 `1 ICON "barwright.ico"` 的那个 1。
const ICON_RESOURCE_ID: u16 = 1;

/// 三根竖条：`(起始 x, 结束 x（含）, 高度)`，都从图标底边向上生长。
const BARS: [(i32, i32, i32); 3] = [(2, 4, 8), (6, 8, 12), (10, 12, 6)];

/// 竖条颜色：RGB `#4FC3F7`，DIB 口径是 BGRA。
const BAR_BGRA: [u8; 4] = [0xF7, 0xC3, 0x4F, 0xFF];

/// 托盘图标从哪来。只用于启动日志与验收，不影响绘制。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// 取自 exe 内的图标资源。
    Resource,
    /// 资源不可用，回退到程序化竖条。
    Fallback,
}

impl Source {
    /// 写进日志的一句话。
    #[must_use]
    pub fn describe(self) -> &'static str {
        match self {
            Self::Resource => "exe 图标资源",
            Self::Fallback => "程序化竖条（资源不可用，已回退）",
        }
    }
}

/// 托盘要用的像素与来源。
///
/// 先试资源，拿不到再回退——**回退分支必须保留**：资源没编进去（例如测试二进制、
/// 或将来某次构建玩坏了）时，托盘仍然有个能认的图标。
#[must_use]
pub fn tray_pixels() -> (IconPixels, Source) {
    match wb_shell::tray::icon_pixels_from_resource(ICON_RESOURCE_ID) {
        Some(px) => (px, Source::Resource),
        None => (pixels(), Source::Fallback),
    }
}

/// 程序化图标像素。纯函数，同一输入永远得到同一图案。
///
/// 它的第二个身份是**回退方案**，所以不随图标资源上线而删除。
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

    /// 无论走资源还是回退，托盘拿到的都不能是整幅透明的空白图。
    ///
    /// 不断言"一定是资源"：`cargo:rustc-link-arg` 会把 `.res` 也链进测试二进制，
    /// 这里有没有资源取决于 cargo 的链接行为，锁死来源会变成脆测。
    /// 真正的来源由启动日志报告（`Source::describe`）。
    #[test]
    fn tray_pixels_are_never_blank() {
        let (px, source) = tray_pixels();
        assert!(
            px.iter().skip(3).step_by(4).any(|a| *a != 0),
            "托盘图标整幅透明（来源 {:?}），等于托盘没图标",
            source
        );
    }
}
