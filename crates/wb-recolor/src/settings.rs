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

use crate::{elem_mask, RuntimeCfg};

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

/// 着色功能的布尔设置集合。
///
/// **总开关默认关**：装好不等于启用，与栏匠另外两个功能一致。子项默认全开，
/// 这样用户打开总开关就能看到一个完整合理的配色，而不是一片没反应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSettings {
    bits: u16,
}

impl Default for ColorSettings {
    fn default() -> Self {
        let mut s = Self { bits: 0 };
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

    /// 由位置数组还原。缺项按默认值处理（**不补齐写回**，避免启动即改写用户文件）。
    #[must_use]
    pub fn from_values(values: &[i64]) -> Self {
        let mut out = Self::default();
        for (index, switch) in ColorSwitch::ALL.into_iter().enumerate() {
            if let Some(value) = values.get(index) {
                out.set(switch, *value != 0);
            }
        }
        out
    }

    /// 序列化为位置数组（长度恒为 [`ColorSettings::COUNT`]）。
    #[must_use]
    pub fn to_values(self) -> Vec<i64> {
        ColorSwitch::ALL
            .iter()
            .map(|s| i64::from(self.get(*s)))
            .collect()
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
        RuntimeCfg {
            enabled: self.get(ColorSwitch::Enabled),
            follow: self.get(ColorSwitch::Follow),
            mask,
            ..RuntimeCfg::default()
        }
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
