//! 着色功能的**设置契约**：键、文案、默认值，以及「设置 → [`RuntimeCfg`]」的唯一换算点。
//!
//! # 为什么放在功能 crate 里
//!
//! 原来的分工是"功能本体不认识设置表"（见 `docs/00-repo-layout.md` §依赖方向），
//! 那时只有随影一个产品带着色，设置表属于产品，合理。
//!
//! 从 G2 起**两个产品都要有着色，而且共用同一节窗口**（`wb-ui` 只认"组/开关"，
//! 不认识具体功能）。此时设置键与文案如果再留一份在产品里，两个产品就得各写一遍
//! 同样的键、同样的文案、同样的换算——那正是"共用代码只保留一份"要避免的事。
//!
//! 所以边界改成：**功能拥有自己的设置键与换算**，产品仍拥有"这个产品带不带这个功能"
//! 与"值存在哪"。本模块因此不碰文件、不碰壳、不认识产品名。
//!
//! # 换算为什么必须只有一处
//!
//! `RuntimeCfg` 有 8 个字段，其中掩码是"元素开关 ∧ 分区开关"的与运算。这种
//! 两两组合的位运算最容易复制粘贴时漏一项，而漏了的表现是"某个开关点了没反应"，
//! 很难从现象反推。所以换算只写一遍，用金样测试锁住（见文件末尾）。

use crate::{elem_mask, alpha_pct_to_u8, ItemColors, JudgeMode, PolicyCfg, RegionCfg, RuntimeCfg};
use wb_core::color::Rgba;

/// 着色功能的布尔开关。
///
/// 数值与颜色项（阈值、间隔、分项色…）在 G2b 追加，届时本枚举继续加变体、
/// [`ColorSettings::COUNT`] 随之变化——**新项一律追加在末尾**，否则旧配置文件
/// 的下标会整体错位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorSwitch {
    /// 总开关。关掉时下发还原，任务栏回到系统原色。
    Enabled,
    /// 跟随壁纸实时采样。关掉则沿用上次判定出的颜色。
    Follow,
    /// 时间文字跟随配色。
    Time,
    /// 日期文字跟随配色。
    Date,
    /// 托盘系统图标跟随配色。
    Tray,
    /// 图标状态条跟随配色。
    Indicator,
    /// 时钟区参与判定。
    RegionClock,
    /// 托盘区参与判定。
    RegionTray,
    /// 图标区参与判定。
    RegionIcons,
}

impl ColorSwitch {
    /// 全部布尔开关，**顺序即落盘下标**。
    pub const ALL: [Self; 9] = [
        Self::Enabled,
        Self::Follow,
        Self::Time,
        Self::Date,
        Self::Tray,
        Self::Indicator,
        Self::RegionClock,
        Self::RegionTray,
        Self::RegionIcons,
    ];

    /// 落盘与命令用的稳定键。**改了就等于把前端的约定打断**，不要改。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Enabled => "color.enabled",
            Self::Follow => "color.follow",
            Self::Time => "color.time",
            Self::Date => "color.date",
            Self::Tray => "color.tray",
            Self::Indicator => "color.indicator",
            Self::RegionClock => "color.region-clock",
            Self::RegionTray => "color.region-tray",
            Self::RegionIcons => "color.region-icons",
        }
    }

    /// 界面上的标题。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enabled => "跟随背景自动配色",
            Self::Follow => "持续跟随壁纸",
            Self::Time => "时间",
            Self::Date => "日期",
            Self::Tray => "托盘图标",
            Self::Indicator => "图标状态条",
            Self::RegionClock => "时钟区",
            Self::RegionTray => "托盘区",
            Self::RegionIcons => "图标区",
        }
    }

    /// 副标题（一行解释）。空字符串表示这一项不需要解释。
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Enabled => "按任务栏背后壁纸的明暗，自动选深色或浅色的文字与图标。",
            Self::Follow => "关掉后沿用上次判定的颜色，壁纸变了也不重新取色。",
            Self::Time => "",
            Self::Date => "",
            Self::Tray => "",
            Self::Indicator => "",
            Self::RegionClock => "任务栏最右端的时间与日期。",
            Self::RegionTray => "时间左侧的托盘图标。",
            Self::RegionIcons => "中部的运行图标区。",
        }
    }

    /// 由稳定键反查。装配点用它把窗口发来的字符串转回枚举，未知键一律拒绝。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// 数值项的个数。
pub const NUMBER_COUNT: usize = NUMBER_FIELDS.len();

/// 分项色的个数。
pub const COLOR_COUNT: usize = COLOR_FIELDS.len();

/// 数值项：`(稳定键, 标题, 默认值, 下限, 上限, 步长, 单位)`。
///
/// **顺序即落盘下标**，与 [`ColorSettings::to_values`] 一致，永远只追加。
pub const NUMBER_FIELDS: [(&str, &str, i64, i64, i64, i64, &str); 7] = [
    ("color.interval", "采样间隔", 500, 200, 5000, 100, "ms"),
    ("color.threshold", "亮度阈值", 550, 0, 1000, 10, "‰"),
    ("color.ewma", "平滑系数", 300, 50, 1000, 10, "‰"),
    ("color.alpha", "状态条不透明度", 45, 0, 100, 1, "%"),
    ("color.region-start", "图标区起点", 0, 0, 50, 1, "%"),
    ("color.region-width", "图标区宽度", 84, 10, 84, 1, "%"),
    ("color.region-offset", "采样带偏移", 0, 0, 45, 1, "px"),
];

/// 分项色：`(稳定键, 标题)`，顺序即落盘下标。
///
/// 白/黑是默认端色：暗背景上用近白、亮背景上用近黑，与系统 Fluent 观感一致。
pub const COLOR_FIELDS: [(&str, &str); 8] = [
    ("color.normal-on-dark", "状态条 · 暗底"),
    ("color.normal-on-light", "状态条 · 亮底"),
    ("color.selected-on-dark", "选中条 · 暗底"),
    ("color.selected-on-light", "选中条 · 亮底"),
    ("color.tray-on-dark", "托盘图标 · 暗底"),
    ("color.tray-on-light", "托盘图标 · 亮底"),
    ("color.clock-on-dark", "时钟日期 · 暗底"),
    ("color.clock-on-light", "时钟日期 · 亮底"),
];

/// 下拉项：`(稳定键, 标题)`。
pub const CHOICE_FIELDS: [(&str, &str); 2] = [
    ("color.mode", "判定粒度"),
    ("color.force", "强制配色方向"),
];

const MODE_OPTIONS: [(&str, &str); 2] = [
    ("per-region", "分区独立"),
    ("global", "全任务栏统一"),
];

const FORCE_OPTIONS: [(&str, &str); 3] = [
    ("auto", "自动判定"),
    ("dark", "一律用深色"),
    ("light", "一律用浅色"),
];

/// 取某个键的人读标题（数值 / 颜色 / 下拉）。日志与报错都用它，未知键返回 `None`。
#[must_use]
pub fn field_title(key: &str) -> Option<&'static str> {
    NUMBER_FIELDS
        .iter()
        .find(|f| f.0 == key)
        .map(|f| f.1)
        .or_else(|| COLOR_FIELDS.iter().find(|f| f.0 == key).map(|f| f.1))
        .or_else(|| CHOICE_FIELDS.iter().find(|f| f.0 == key).map(|f| f.1))
}

/// 取某个下拉键的可选项。未知键返回 `None`。
#[must_use]
pub fn choice_options(key: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match key {
        "color.mode" => Some(&MODE_OPTIONS),
        "color.force" => Some(&FORCE_OPTIONS),
        _ => None,
    }
}

/// 某个下拉键当前选中的值（`color.mode` → `"per-region"`，`color.force` → `"auto"`）。
#[must_use]
pub fn choice_value(settings: &ColorSettings, key: &str) -> Option<&'static str> {
    match key {
        "color.mode" => Some(if settings.mode == 1 { "global" } else { "per-region" }),
        "color.force" => Some(match settings.force {
            1 => "dark",
            2 => "light",
            _ => "auto",
        }),
        _ => None,
    }
}

/// 着色功能的布尔设置集合。
///
/// **总开关默认关**：装好不等于启用，与栏匠另外两个功能一致。子项默认全开，
/// 这样用户打开总开关就能看到一个完整合理的配色，而不是一片没反应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSettings {
    bits: u16,
    /// 七个数值项，顺序见 [`NUMBER_FIELDS`]。
    numbers: [i64; NUMBER_COUNT],
    /// 强制端色：0 自动 / 1 一律深色 / 2 一律浅色。
    force: i64,
    /// 判定粒度：0 分区独立 / 1 全任务栏统一。
    mode: i64,
    /// 八个分项色（`0xAARRGGBB`），顺序见 [`COLOR_FIELDS`]。
    colors: [u32; COLOR_COUNT],
}

impl Default for ColorSettings {
    fn default() -> Self {
        let mut s = Self {
            bits: 0,
            numbers: NUMBER_FIELDS.map(|f| f.2),
            force: 0,
            mode: 0,
            colors: ColorSettings::default_colors(),
        };
        for switch in ColorSwitch::ALL {
            // 只有总开关默认关。
            if switch != ColorSwitch::Enabled {
                s.set(switch, true);
            }
        }
        s
    }
}

impl ColorSettings {
    /// 布尔项个数，用于切片下标。
    pub const COUNT: usize = ColorSwitch::ALL.len();

    /// 落盘数组总长度（布尔 + 数值 + 两个下拉 + 八个颜色）。
    pub const TOTAL_COUNT: usize = Self::COUNT + NUMBER_COUNT + 2 + COLOR_COUNT;

    /// 八个分项色的默认值：暗底用近白、亮底用近黑。
    const fn default_colors() -> [u32; COLOR_COUNT] {
        const LIGHT: u32 = 0xFFFF_FFFF;
        const DARK: u32 = 0xFF00_0000;
        [
            LIGHT, DARK, // 状态条
            LIGHT, DARK, // 选中条
            LIGHT, DARK, // 托盘
            LIGHT, DARK, // 时钟日期
        ]
    }

    /// 由位置数组还原。缺项按默认值处理（**不补齐写回**，避免启动即改写用户文件）。
    ///
    /// 越界的数值项会被夹进声明的范围：手工改坏了配置也不该让滑块显示一个拖不到的值。
    #[must_use]
    pub fn from_values(values: &[i64]) -> Self {
        let mut out = Self::default();
        for (index, switch) in ColorSwitch::ALL.into_iter().enumerate() {
            if let Some(value) = values.get(index) {
                out.set(switch, *value != 0);
            }
        }
        for (i, field) in NUMBER_FIELDS.iter().enumerate() {
            if let Some(v) = values.get(ColorSettings::COUNT + i) {
                out.numbers[i] = (*v).clamp(field.3, field.4);
            }
        }
        let base = ColorSettings::COUNT + NUMBER_COUNT;
        if let Some(v) = values.get(base) {
            out.mode = i64::from(*v != 0);
        }
        if let Some(v) = values.get(base + 1) {
            out.force = (*v).clamp(0, 2);
        }
        for i in 0..COLOR_COUNT {
            if let Some(v) = values.get(base + 2 + i) {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let argb = *v as u32;
                out.colors[i] = argb;
            }
        }
        out
    }

    /// 序列化为位置数组（长度恒为 [`ColorSettings::TOTAL_COUNT`]）。
    #[must_use]
    pub fn to_values(self) -> Vec<i64> {
        let mut out: Vec<i64> = ColorSwitch::ALL
            .iter()
            .map(|s| i64::from(self.get(*s)))
            .collect();
        out.extend(self.numbers.iter().copied());
        out.push(self.mode);
        out.push(self.force);
        out.extend(self.colors.iter().map(|c| i64::from(*c)));
        debug_assert_eq!(out.len(), ColorSettings::TOTAL_COUNT);
        out
    }

    /// 一个数值项的当前值。
    #[must_use]
    pub fn number(&self, key: &str) -> Option<i64> {
        NUMBER_FIELDS
            .iter()
            .position(|f| f.0 == key)
            .map(|i| self.numbers[i])
    }

    /// 写一个数值项，**自动夹进声明的范围**；返回"值是否真的变了"。
    ///
    /// 未知键返回 `None`（与"值没变"区分开：前者是调用方的错，后者是正常情况）。
    pub fn set_number(&mut self, key: &str, value: i64) -> Option<bool> {
        let index = NUMBER_FIELDS.iter().position(|f| f.0 == key)?;
        let field = NUMBER_FIELDS[index];
        let next = value.clamp(field.3, field.4);
        let changed = self.numbers[index] != next;
        self.numbers[index] = next;
        Some(changed)
    }

    /// 一个分项色的当前值。
    #[must_use]
    pub fn color(&self, key: &str) -> Option<u32> {
        COLOR_FIELDS.iter().position(|f| f.0 == key).map(|i| self.colors[i])
    }

    /// 写一个分项色；返回"值是否真的变了"。未知键返回 `None`。
    pub fn set_color(&mut self, key: &str, argb: u32) -> Option<bool> {
        let index = COLOR_FIELDS.iter().position(|f| f.0 == key)?;
        let changed = self.colors[index] != argb;
        self.colors[index] = argb;
        Some(changed)
    }

    /// 写一个下拉项；返回"值是否真的变了"。未知键或非法值返回 `None`。
    pub fn set_choice(&mut self, key: &str, value: &str) -> Option<bool> {
        let options = choice_options(key)?;
        if !options.iter().any(|(v, _)| *v == value) {
            return None;
        }
        let slot = match key {
            "color.mode" => i64::from(value == "global"),
            "color.force" => match value {
                "dark" => 1,
                "light" => 2,
                _ => 0,
            },
            _ => return None,
        };
        let target = if key == "color.mode" {
            &mut self.mode
        } else {
            &mut self.force
        };
        let changed = *target != slot;
        *target = slot;
        Some(changed)
    }

    /// 读一项。
    #[must_use]
    pub const fn get(self, switch: ColorSwitch) -> bool {
        self.bits & (1 << (switch as u16)) != 0
    }

    /// 写一项，返回**值是否真的变了**。调用方据此决定要不要落盘。
    pub fn set(&mut self, switch: ColorSwitch, on: bool) -> bool {
        let before = self.get(switch);
        let bit = 1 << (switch as u16);
        if on {
            self.bits |= bit;
        } else {
            self.bits &= !bit;
        }
        before != on
    }

    /// 换算成运行时配置——**"设置 → 引擎"的唯一一处**。
    ///
    /// 数值项（间隔、阈值、分项色…）在 G2b 接进来之前一律取 [`RuntimeCfg`] 的默认值，
    /// 这样 G2a 就能真的着色，而不必等整张设置表。
    #[must_use]
    pub fn to_runtime_cfg(self) -> RuntimeCfg {
        let mut mask = 0u32;
        // 元素开关与分区开关是"与"关系：任一关掉，该元素就不下发颜色。
        if self.get(ColorSwitch::RegionClock) {
            if self.get(ColorSwitch::Time) {
                mask |= elem_mask::TIME;
            }
            if self.get(ColorSwitch::Date) {
                mask |= elem_mask::DATE;
            }
        }
        if self.get(ColorSwitch::RegionTray) && self.get(ColorSwitch::Tray) {
            mask |= elem_mask::TRAY;
        }
        if self.get(ColorSwitch::RegionIcons) && self.get(ColorSwitch::Indicator) {
            mask |= elem_mask::INDICATOR;
        }
        let policy = PolicyCfg {
            threshold: permille(self.numbers[1]),
            ewma_alpha: permille(self.numbers[2]).clamp(0.05, 1.0),
            normal_alpha: alpha_pct_to_u8(self.numbers[3]),
            force: u8::try_from(self.force).unwrap_or(0),
            ..PolicyCfg::default()
        };
        let items = ItemColors {
            normal_on_dark: argb_to_rgba(self.colors[0]),
            normal_on_light: argb_to_rgba(self.colors[1]),
            selected_on_dark: argb_to_rgba(self.colors[2]),
            selected_on_light: argb_to_rgba(self.colors[3]),
            tray_on_dark: argb_to_rgba(self.colors[4]),
            tray_on_light: argb_to_rgba(self.colors[5]),
            clock_on_dark: argb_to_rgba(self.colors[6]),
            clock_on_light: argb_to_rgba(self.colors[7]),
        };
        let region = RegionCfg {
            icons_start_pct: u8::try_from(self.numbers[4]).unwrap_or(0),
            icons_width_pct: u8::try_from(self.numbers[5]).unwrap_or(84),
            top_offset_px: u8::try_from(self.numbers[6]).unwrap_or(0),
        };
        RuntimeCfg {
            enabled: self.get(ColorSwitch::Enabled),
            follow: self.get(ColorSwitch::Follow),
            interval_ms: u32::try_from(self.numbers[0]).unwrap_or(500),
            mode: if self.mode == 1 {
                JudgeMode::Global
            } else {
                JudgeMode::PerRegion
            },
            policy,
            items,
            region,
            mask,
            // 隐藏标签不属于着色设置：由产品在装配点覆盖（栏匠读自己的开关）。
            hide_labels: false,
        }
    }
}

/// 千分比 → 0.0..=1.0。
fn permille(value: i64) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let v = value as f32;
    v / 1000.0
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

    /// 键必须唯一且非空：键重复会让两个开关互相覆盖。
    #[test]
    fn keys_are_unique_and_prefixed() {
        let mut seen = Vec::new();
        for switch in ColorSwitch::ALL {
            let key = switch.key();
            assert!(key.starts_with("color."), "键要以 color. 开头：{key}");
            assert!(!seen.contains(&key), "键重复：{key}");
            seen.push(key);
        }
        assert_eq!(seen.len(), ColorSettings::COUNT);
    }

    /// 键 → 枚举 → 键 必须还原，未知键返回 None。
    #[test]
    fn key_roundtrip_and_unknown_rejected() {
        for switch in ColorSwitch::ALL {
            assert_eq!(ColorSwitch::from_key(switch.key()), Some(switch));
        }
        assert_eq!(ColorSwitch::from_key("color.nope"), None);
        assert_eq!(ColorSwitch::from_key("unmerge"), None);
    }

    /// 总开关默认关、子项默认开——用户一打开总开关就该看到完整配色。
    #[test]
    fn defaults_are_off_for_master_and_on_for_details() {
        let s = ColorSettings::default();
        assert!(!s.get(ColorSwitch::Enabled), "总开关默认必须关");
        for switch in ColorSwitch::ALL {
            if switch != ColorSwitch::Enabled {
                assert!(s.get(switch), "{} 默认应当是开的", switch.key());
                assert!(!switch.hint().is_empty() || matches!(
                    switch,
                    ColorSwitch::Time
                        | ColorSwitch::Date
                        | ColorSwitch::Tray
                        | ColorSwitch::Indicator
                ));
            }
        }
    }

    /// 位置数组往返；缺项取默认值（不因旧文件短一截就判损坏）。
    #[test]
    fn values_roundtrip_and_short_slice_uses_defaults() {
        let s = ColorSettings::default();
        assert_eq!(ColorSettings::from_values(&s.to_values()), s);

        // 空切片 = 全默认。
        assert_eq!(ColorSettings::from_values(&[]), ColorSettings::default());
        // 只有总开关这一项：其余保持默认（不是全关）。
        let partial = ColorSettings::from_values(&[1]);
        assert!(partial.get(ColorSwitch::Enabled));
        assert!(
            partial.get(ColorSwitch::Time),
            "缺项要取默认值（开），不能当成关"
        );
    }

    /// `set` 必须回报"值有没有真的变"，否则调用方会白落盘一次。
    #[test]
    fn set_reports_change() {
        let mut s = ColorSettings::default();
        assert!(s.set(ColorSwitch::Enabled, true), "关→开 属于变化");
        assert!(!s.set(ColorSwitch::Enabled, true), "开→开 不算变化");
        assert!(s.set(ColorSwitch::Enabled, false), "开→关 属于变化");
    }

    /// 元素开关与分区开关是"与"关系，四个元素各测一遍。
    #[test]
    fn element_and_region_switches_are_both_required() {
        // 全开 → 掩码全开
        let mut s = ColorSettings::default();
        assert!(s.set(ColorSwitch::Enabled, true));
        assert_eq!(s.to_runtime_cfg().mask, elem_mask::ALL);

        // 关时钟区：时间与日期一起关，托盘与指示条不受影响
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::RegionClock, false);
        let m = s.to_runtime_cfg().mask;
        assert_eq!(m & elem_mask::TIME, 0, "时钟区关掉后时间不得下发");
        assert_eq!(m & elem_mask::DATE, 0, "日期与时间同区，必须一起关");
        assert_eq!(m & elem_mask::TRAY, elem_mask::TRAY);
        assert_eq!(m & elem_mask::INDICATOR, elem_mask::INDICATOR);

        // 分区开、单个元素关 → 该元素不下发
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Indicator, false);
        assert_eq!(s.to_runtime_cfg().mask & elem_mask::INDICATOR, 0);

        // 分区关、元素开 → 同样不下发
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::RegionIcons, false);
        assert_eq!(s.to_runtime_cfg().mask & elem_mask::INDICATOR, 0);
    }

    /// 全部项都能往返：布尔 + 数值 + 两个下拉 + 八个颜色。
    ///
    /// 往返失败意味着升级后用户的设置会漂移，所以这条必须锁死。
    #[test]
    fn all_values_roundtrip() {
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Enabled, true);
        s.set_number("color.interval", 1200);
        s.set_number("color.threshold", 700);
        s.set_color("color.clock-on-dark", 0xFF11_2233);
        s.set_choice("color.mode", "global");
        s.set_choice("color.force", "light");

        let values = s.to_values();
        assert_eq!(
            values.len(),
            ColorSettings::TOTAL_COUNT,
            "落盘长度必须等于声明的总项数"
        );
        assert_eq!(ColorSettings::from_values(&values), s);
    }

    /// 数值项写入时夹进范围，读回也夹——手工改坏的配置不该让滑块显示一个拖不到的值。
    #[test]
    fn numbers_are_clamped_on_write_and_read() {
        let mut s = ColorSettings::default();
        assert_eq!(s.set_number("color.interval", 99_999), Some(true));
        assert_eq!(s.number("color.interval"), Some(5000), "写入要夹到上限");

        assert_eq!(s.set_number("color.threshold", -1), Some(true));
        assert_eq!(s.number("color.threshold"), Some(0), "写入要夹到下限");

        // 值没变时返回 false（调用方据此跳过落盘）。
        assert_eq!(s.set_number("color.threshold", 0), Some(false));

        // 从越界的落盘值读回来也要夹。
        let mut values = ColorSettings::default().to_values();
        values[ColorSettings::COUNT] = 99_999;
        assert_eq!(
            ColorSettings::from_values(&values).number("color.interval"),
            Some(5000)
        );
    }

    /// 未知键一律返回 `None`——这是"拒绝"，不是"用默认值凑合"。
    #[test]
    fn unknown_keys_are_rejected() {
        let mut s = ColorSettings::default();
        assert_eq!(s.number("color.nope"), None);
        assert_eq!(s.set_number("color.nope", 1), None);
        assert_eq!(s.color("color.nope"), None);
        assert_eq!(s.set_color("color.nope", 0), None);
        assert_eq!(s.set_choice("color.nope", "a"), None);
        assert_eq!(choice_options("color.nope"), None);
        assert_eq!(choice_value(&s, "color.nope"), None);
    }

    /// 下拉只接受选项里有的值。
    #[test]
    fn choices_reject_unknown_values() {
        let mut s = ColorSettings::default();
        assert_eq!(s.set_choice("color.mode", "whatever"), None);
        assert_eq!(s.set_choice("color.mode", "global"), Some(true));
        assert_eq!(choice_value(&s, "color.mode"), Some("global"));
        assert_eq!(s.set_choice("color.mode", "global"), Some(false));

        assert_eq!(s.set_choice("color.force", "light"), Some(true));
        assert_eq!(choice_value(&s, "color.force"), Some("light"));
    }

    /// 数值、颜色、判定粒度都要真的传到运行时配置里。
    #[test]
    fn runtime_cfg_reflects_every_value_kind() {
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Enabled, true);
        s.set_number("color.interval", 1200);
        s.set_number("color.threshold", 700);
        s.set_number("color.alpha", 50);
        s.set_number("color.region-start", 10);
        s.set_number("color.region-width", 60);
        s.set_number("color.region-offset", 5);
        s.set_color("color.clock-on-dark", 0xFF11_2233);
        s.set_choice("color.mode", "global");
        s.set_choice("color.force", "light");

        let cfg = s.to_runtime_cfg();
        assert_eq!(cfg.interval_ms, 1200);
        assert!((cfg.policy.threshold - 0.7).abs() < f32::EPSILON);
        assert_eq!(cfg.policy.normal_alpha, 127, "50% → 127");
        assert_eq!(cfg.policy.force, 2, "light → 2");
        assert_eq!(cfg.mode, JudgeMode::Global);
        assert_eq!(cfg.region.icons_start_pct, 10);
        assert_eq!(cfg.region.icons_width_pct, 60);
        assert_eq!(cfg.region.top_offset_px, 5);
        assert_eq!(
            cfg.items.clock_on_dark,
            Rgba { r: 0x11, g: 0x22, b: 0x33, a: 0xFF },
            "分项色要按 ARGB 拆到正确通道"
        );
    }

    /// 总开关与跟随开关必须原样带到运行时配置里——它们在引擎里不是掩码。
    #[test]
    fn enabled_and_follow_map_directly() {
        let mut s = ColorSettings::default();
        assert!(!s.to_runtime_cfg().enabled, "默认关必须传到引擎");
        assert!(s.to_runtime_cfg().follow);

        s.set(ColorSwitch::Enabled, true);
        s.set(ColorSwitch::Follow, false);
        let cfg = s.to_runtime_cfg();
        assert!(cfg.enabled);
        assert!(!cfg.follow);
    }
}
