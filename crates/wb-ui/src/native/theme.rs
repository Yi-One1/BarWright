//! 原生界面的配色与系统主题探测。
//!
//! 色值是 `ui/src/styles.css` 的原样搬迁：浅色 / 深色两套中性灰，
//! 自定义主题固定浅色底再叠加五套强调色。

/// 直通 sRGB 颜色（straight alpha），渲染时再转预乘。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 255,
        }
    }

    pub const fn rgba(hex: u32, alpha: u8) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: alpha,
        }
    }

    pub fn with_alpha(self, factor: f32) -> Self {
        // 乘在原有不透明度上：色值本身带 alpha（如分段槽底、悬停底色）时，
        // 置灰系数会保留它原有的半透明，而不是把半透明变成实心。
        let a = (self.a as f32 * factor.clamp(0.0, 1.0) + 0.5) as u8;
        Self { a, ..self }
    }

    pub fn from_argb(argb: u32) -> Self {
        Self {
            r: ((argb >> 16) & 0xFF) as u8,
            g: ((argb >> 8) & 0xFF) as u8,
            b: (argb & 0xFF) as u8,
            a: 255,
        }
    }

    pub fn premul_f32(self) -> (f32, f32, f32, f32) {
        let a = self.a as f32 / 255.0;
        (
            self.r as f32 / 255.0 * a,
            self.g as f32 / 255.0 * a,
            self.b as f32 / 255.0 * a,
            a,
        )
    }

    pub fn key(self) -> u32 {
        (self.r as u32) << 24 | (self.g as u32) << 16 | (self.b as u32) << 8 | self.a as u32
    }
}

/// 一套完整调色板，字段与样式表变量一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: Color,
    pub rail: Color,
    pub card: Color,
    pub ctl: Color,
    pub line: Color,
    pub line_strong: Color,
    pub ink: Color,
    pub ink2: Color,
    pub ink3: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub accent_hover: Color,
    pub accent_wash: Color,
    pub warn: Color,
    pub danger: Color,
    pub danger_wash: Color,
    pub danger_line: Color,
    pub hover: Color,
    pub seg_track: Color,
    pub seg_selected: Color,
    pub btn_hover: Color,
    pub btn_active: Color,
    pub switch_off: Color,
    pub mask: Color,
    pub scroll_thumb: Color,
    pub scroll_thumb_hover: Color,
}

const LIGHT: Palette = Palette {
    bg: Color::rgb(0xF3F3F3),
    rail: Color::rgb(0xF3F3F3),
    card: Color::rgb(0xFFFFFF),
    ctl: Color::rgb(0xFFFFFF),
    line: Color::rgb(0xE5E5E5),
    line_strong: Color::rgb(0xD6D6D6),
    ink: Color::rgb(0x1A1A1A),
    ink2: Color::rgb(0x5C5C5C),
    ink3: Color::rgb(0x8A8A8A),
    accent: Color::rgb(0x0067C0),
    accent_ink: Color::rgb(0x005A9E),
    accent_hover: Color::rgb(0x005A9E),
    accent_wash: Color::rgb(0xE8F2FB),
    warn: Color::rgb(0x9D5D00),
    danger: Color::rgb(0xC42B1C),
    danger_wash: Color::rgb(0xFDF3F2),
    danger_line: Color::rgb(0xF3C9C5),
    hover: Color::rgba(0x000000, 11),
    seg_track: Color::rgba(0x1A1A1A, 18),
    seg_selected: Color::rgb(0xFFFFFF),
    btn_hover: Color::rgb(0xF7F7F7),
    btn_active: Color::rgb(0xEEEEEE),
    switch_off: Color::rgb(0xC9C9C9),
    mask: Color::rgba(0x000000, 77),
    scroll_thumb: Color::rgb(0xC9C9C9),
    scroll_thumb_hover: Color::rgb(0xB0B0B0),
};

const DARK: Palette = Palette {
    bg: Color::rgb(0x202020),
    rail: Color::rgb(0x202020),
    card: Color::rgb(0x2B2B2B),
    ctl: Color::rgb(0x323232),
    line: Color::rgb(0x3A3A3A),
    line_strong: Color::rgb(0x4A4A4A),
    ink: Color::rgb(0xF5F5F5),
    ink2: Color::rgb(0xC8C8C8),
    ink3: Color::rgb(0x9A9A9A),
    accent: Color::rgb(0x4CC2FF),
    accent_ink: Color::rgb(0x6CD0FF),
    accent_hover: Color::rgb(0x5ACAFF),
    accent_wash: Color::rgb(0x22384A),
    warn: Color::rgb(0xF0B357),
    danger: Color::rgb(0xFF99A4),
    danger_wash: Color::rgb(0x3A2327),
    danger_line: Color::rgb(0x5A3439),
    hover: Color::rgba(0xFFFFFF, 15),
    seg_track: Color::rgba(0xF5F5F5, 18),
    seg_selected: Color::rgb(0x333333),
    btn_hover: Color::rgb(0x323232),
    btn_active: Color::rgb(0x3A3A3A),
    switch_off: Color::rgb(0x4A4A4A),
    mask: Color::rgba(0x000000, 140),
    scroll_thumb: Color::rgb(0x4A4A4A),
    scroll_thumb_hover: Color::rgb(0x5E5E5E),
};

/// 把自定义主题的覆盖值叠到浅色底上。
fn custom(accent: &str) -> Palette {
    let (bg, rail, line, line_strong, accent_c, accent_ink, accent_hover, accent_wash, btn_hover, btn_active, thumb, thumb_hover) =
        match accent {
            "pink" => (0xFDF4F8, 0xF9EDF3, 0xF0DCE7, 0xE2C3D4, 0xD6336C, 0xB02A5B, 0xBD2C60, 0xFDEEF4, 0xFAF0F5, 0xF4E6ED, 0xE2C3D4, 0xCFA5BC),
            "green" => (0xF3F8F4, 0xEAF3ED, 0xDBE9DF, 0xC2D8C9, 0x15803D, 0x166534, 0x166534, 0xEEF7F0, 0xEFF6F1, 0xE3F0E7, 0xC2D8C9, 0xA9C6B2),
            "blue" => (0xF2F6FC, 0xE9F0F9, 0xDBE6F3, 0xC3D5EA, 0x2563EB, 0x1D4ED8, 0x1D4ED8, 0xEEF4FF, 0xEFF4FB, 0xE3EDF9, 0xC3D5EA, 0xA7C1DF),
            "purple" => (0xF7F4FD, 0xEFEAF9, 0xE4DCF3, 0xD0C3EA, 0x7C5CD6, 0x6D28D9, 0x6D28D9, 0xF3EFFC, 0xF2EEFB, 0xE9E2F7, 0xD0C3EA, 0xB9A6DF),
            _ => (0xFDF6EF, 0xF8EFE4, 0xEFE2D2, 0xDDCBB6, 0xE8730C, 0xB45309, 0xD9640A, 0xFDF0E3, 0xF9F1E8, 0xF3E8DB, 0xDDCBB6, 0xC9B39A),
        };
    Palette {
        bg: Color::rgb(bg),
        rail: Color::rgb(rail),
        line: Color::rgb(line),
        line_strong: Color::rgb(line_strong),
        accent: Color::rgb(accent_c),
        accent_ink: Color::rgb(accent_ink),
        accent_hover: Color::rgb(accent_hover),
        accent_wash: Color::rgb(accent_wash),
        btn_hover: Color::rgb(btn_hover),
        btn_active: Color::rgb(btn_active),
        scroll_thumb: Color::rgb(thumb),
        scroll_thumb_hover: Color::rgb(thumb_hover),
        ..LIGHT
    }
}

/// 五套主题色的原始色（色块按钮与「自定义」磁贴预览点共用）。
pub fn raw_accent(value: &str) -> Color {
    match value {
        "pink" => Color::rgb(0xFF99FF),
        "green" => Color::rgb(0x00FF00),
        "blue" => Color::rgb(0x00FFFF),
        "purple" => Color::rgb(0xB266FF),
        _ => Color::rgb(0xFF8000),
    }
}

/// 主题解析结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    pub palette: Palette,
    pub dark: bool,
}

/// 按模型里的 `theme` / `accent` 与系统深浅解析出实际配色。
pub fn resolve(theme: &str, accent: &str, system_dark: bool) -> Resolved {
    match theme {
        "custom" => Resolved { palette: custom(accent), dark: false },
        "dark" => Resolved { palette: DARK, dark: true },
        "light" => Resolved { palette: LIGHT, dark: false },
        _ if system_dark => Resolved { palette: DARK, dark: true },
        _ => Resolved { palette: LIGHT, dark: false },
    }
}

/// 读系统「应用深色模式」。
///
/// 读 `AppsUseLightTheme`：`1` 浅色、`0` 或缺失按深色（与旧版探测口径一致）。
pub fn system_is_dark() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: 键名/值名是静态宽字符串，缓冲区是本地 u32 且给出了大小。
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut std::ffi::c_void),
            Some(&mut size),
        )
    };
    !(status.is_ok() && value != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_match_css_tokens() {
        assert_eq!(LIGHT.bg, Color::rgb(0xF3F3F3));
        assert_eq!(DARK.bg, Color::rgb(0x202020));
        assert_eq!(DARK.accent, Color::rgb(0x4CC2FF));
        assert_eq!(LIGHT.danger, Color::rgb(0xC42B1C));
    }

    #[test]
    fn custom_themes_keep_light_surfaces_and_swap_accent() {
        let orange = resolve("custom", "orange", true);
        assert!(!orange.dark);
        assert_eq!(orange.palette.bg, Color::rgb(0xFDF6EF));
        assert_eq!(orange.palette.accent, Color::rgb(0xE8730C));
        assert_eq!(orange.palette.card, LIGHT.card);

        let pink = resolve("custom", "pink", false);
        assert_eq!(pink.palette.rail, Color::rgb(0xF9EDF3));
        assert_eq!(pink.palette.accent, Color::rgb(0xD6336C));
    }

    #[test]
    fn follow_uses_system_and_fixed_overrides_it() {
        assert_eq!(resolve("follow", "orange", true).palette, DARK);
        assert_eq!(resolve("follow", "orange", false).palette, LIGHT);
        assert_eq!(resolve("light", "orange", true).palette, LIGHT);
        assert_eq!(resolve("dark", "orange", false).palette, DARK);
    }

    #[test]
    fn raw_accent_swatches_match_css() {
        assert_eq!(raw_accent("orange"), Color::rgb(0xFF8000));
        assert_eq!(raw_accent("pink"), Color::rgb(0xFF99FF));
        assert_eq!(raw_accent("green"), Color::rgb(0x00FF00));
        assert_eq!(raw_accent("blue"), Color::rgb(0x00FFFF));
        assert_eq!(raw_accent("purple"), Color::rgb(0xB266FF));
    }
}
