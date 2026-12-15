//! 两个产品共用的设置结构（schema 2）。
//!
//! 这一层只回答"值长什么样、怎么序列化、怎么换算成运行时配置"，
//! 不认识产品名，也不决定界面显示哪些项。产品差异（默认值、显示清单、
//! 本节归属）留在各自 crate。

use serde::{Deserialize, Serialize};
use wb_core::color::Rgba;
use wb_recolor::settings::ColorSettings;
use wb_recolor::RuntimeCfg;

use crate::app::{
    Accent, CloseAction, ThemeChoice, DEFAULT_ACCENT, DEFAULT_AUTOSTART, DEFAULT_START_MINIMIZED,
    DEFAULT_THEME, DEFAULT_TRAY_DOUBLE, DEFAULT_TRAY_SINGLE,
};

/// 自定义端色：暗背景上用哪种浅色、亮背景上用哪种深色。
///
/// 随影界面上有这三项（开关 + 两个取色）；栏匠没有入口，`custom` 恒 `false`，
/// 端色取引擎默认（近白 / 近黑）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Endpoints {
    /// 启用手动端色。
    pub custom: bool,
    /// 暗背景上的文字色（`0xAARRGGBB`）。
    pub dark: u32,
    /// 亮背景上的文字色（`0xAARRGGBB`）。
    pub light: u32,
}

impl Default for Endpoints {
    /// 默认值与随影旧界面的初始值一致：纯白 / 纯黑，但默认不启用。
    fn default() -> Self {
        Self {
            custom: false,
            dark: 0xFFFF_FFFF,
            light: 0xFF00_0000,
        }
    }
}

/// 外观：强调色与明暗主题。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// 强调色落盘下标（见 [`Accent`]）。
    pub accent: i64,
    /// 明暗主题落盘下标（见 [`ThemeChoice`]）。
    pub theme: i64,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            accent: DEFAULT_ACCENT.index(),
            theme: DEFAULT_THEME.index(),
        }
    }
}

/// 应用级行为：自启、关窗、托盘、启动最小化。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    /// 开机自启动。
    pub autostart: bool,
    /// 启动时只进托盘。
    pub start_minimized: bool,
    /// 关闭窗口时的行为（见 [`CloseAction`]）。
    pub close_action: i64,
    /// 左键单击托盘图标（见 [`TrayAction`]）。
    pub tray_single: i64,
    /// 左键双击托盘图标（见 [`TrayAction`]）。
    pub tray_double: i64,
}

impl Default for App {
    fn default() -> Self {
        Self {
            autostart: DEFAULT_AUTOSTART,
            start_minimized: DEFAULT_START_MINIMIZED,
            close_action: CloseAction::default().index(),
            tray_single: DEFAULT_TRAY_SINGLE.index(),
            tray_double: DEFAULT_TRAY_DOUBLE.index(),
        }
    }
}

/// 任务栏按钮：只有栏匠带这一节，随影不显示、也不使用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taskbar {
    /// 任务栏按钮不合并。
    pub unmerge: bool,
    /// 隐藏任务栏按钮上的标签。
    pub hide_labels: bool,
}

impl Default for Taskbar {
    /// 栏匠的产品默认（2026-12-02 用户指定）：不合并 + 隐藏标签。
    /// 随影不使用这两项，值留在配置里也不影响任何行为。
    fn default() -> Self {
        Self {
            unmerge: true,
            hide_labels: true,
        }
    }
}

/// 一份完整的产品设置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 颜色自适应（两个产品共用的功能契约）。
    pub color: ColorSettings,
    /// 自定义端色。
    pub endpoints: Endpoints,
    /// 外观。
    pub appearance: Appearance,
    /// 应用行为。
    pub app: App,
    /// 任务栏按钮（栏匠）。
    pub taskbar: Taskbar,
}

impl Default for Settings {
    /// 中性默认：颜色总开关关（与引擎一致），其余取各节默认。
    /// 产品要"首次运行就启用颜色"，在各自的 `defaults()` 里打开。
    fn default() -> Self {
        Self {
            color: ColorSettings::default(),
            endpoints: Endpoints::default(),
            appearance: Appearance::default(),
            app: App::default(),
            taskbar: Taskbar::default(),
        }
    }
}

impl Settings {
    /// 换算成运行时配置——**"设置 → 引擎"的唯一一处**。
    ///
    /// 两个产品都调这里：颜色走 [`ColorSettings::to_runtime_cfg`]，
    /// 端色覆盖与隐藏标签在这里合并，不再各写一份。
    #[must_use]
    pub fn to_runtime_cfg(&self) -> RuntimeCfg {
        let mut cfg = self.color.to_runtime_cfg();
        if self.endpoints.custom {
            cfg.policy.on_dark = argb_to_rgba(self.endpoints.dark);
            cfg.policy.on_light = argb_to_rgba(self.endpoints.light);
        }
        cfg.hide_labels = self.taskbar.hide_labels;
        cfg
    }

    /// 强调色的界面键（越界取默认）。
    #[must_use]
    pub fn accent_key(&self) -> &'static str {
        Accent::from_index(self.appearance.accent).key()
    }

    /// 明暗主题的界面键（越界取默认）。
    #[must_use]
    pub fn theme_key(&self) -> &'static str {
        ThemeChoice::from_index(self.appearance.theme).key()
    }
}

/// `0xAARRGGBB` → [`Rgba`]。
fn argb_to_rgba(argb: u32) -> Rgba {
    Rgba {
        r: u8::try_from((argb >> 16) & 0xFF).unwrap_or(0),
        g: u8::try_from((argb >> 8) & 0xFF).unwrap_or(0),
        b: u8::try_from(argb & 0xFF).unwrap_or(0),
        a: u8::try_from((argb >> 24) & 0xFF).unwrap_or(0xFF),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_recolor::settings::ColorSwitch;

    /// 缺字段按默认值读，多字段忽略——schema 2 的向前兼容靠这条。
    #[test]
    fn serde_tolerates_missing_and_unknown_fields() {
        let s: Settings = serde_json::from_str(r#"{"future":1,"app":{"autostart":false}}"#)
            .expect("必须可读");
        assert!(!s.app.autostart);
        assert!(s.taskbar.unmerge, "缺节保持默认");
        assert_eq!(s.endpoints, Endpoints::default());
    }

    /// 全字段往返，不漂移。
    #[test]
    fn serde_roundtrip_preserves_all_sections() {
        let mut s = Settings::default();
        s.color.set(ColorSwitch::Enabled, true);
        s.color.set_number("color.interval", 1200);
        s.endpoints.custom = true;
        s.endpoints.dark = 0xFF12_3456;
        s.appearance.accent = Accent::Pink.index();
        s.appearance.theme = ThemeChoice::Dark.index();
        s.app.close_action = CloseAction::Quit.index();
        s.taskbar.hide_labels = false;

        let text = serde_json::to_string(&s).expect("序列化必须成功");
        let back: Settings = serde_json::from_str(&text).expect("反序列化必须成功");
        assert_eq!(back, s, "往返后设置漂移：{text}");
    }

    /// 端色只在启用时覆盖；不启用时保持引擎默认（近白 / 近黑）。
    #[test]
    fn endpoints_override_only_when_enabled() {
        let mut s = Settings::default();
        s.color.set(ColorSwitch::Enabled, true);
        let base = s.to_runtime_cfg();
        assert_eq!(base.policy.on_dark, Rgba::opaque(0xF2, 0xF2, 0xF2));

        s.endpoints.custom = true;
        s.endpoints.dark = 0xFF00_FF00;
        let overridden = s.to_runtime_cfg();
        assert_eq!(overridden.policy.on_dark, Rgba::opaque(0x00, 0xFF, 0x00));
    }

    /// 隐藏标签从任务栏节传到运行时配置；随影侧该值恒 false。
    #[test]
    fn hide_labels_flows_into_runtime_cfg() {
        let mut s = Settings::default();
        s.taskbar.hide_labels = true;
        assert!(s.to_runtime_cfg().hide_labels);
        s.taskbar.hide_labels = false;
        assert!(!s.to_runtime_cfg().hide_labels);
    }
}