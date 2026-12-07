//! 着色功能的装配适配层（功能本体在 `wb-recolor`）。
//!
//! 这里只做随影特有的三件事：
//!
//! 1. 内嵌载荷的字节、文件名与释放（落盘策略在壳的 [`wb_shell::payload`]）；
//! 2. 把 [`Config`] 的设置换算成 [`wb_recolor::RuntimeCfg`]（本 crate 才知道 50 项设置的含义）；
//! 3. 对外暴露功能本体里装配层要用的类型，让 `ui.rs` 不必直接依赖 `wb_recolor`。
//!
//! 功能本体不认识设置表、日志路径与产品名，因此 `wb-recolor` 不依赖壳。

use std::path::PathBuf;

use wb_recolor::{elem_mask, ItemColors, PolicyCfg, RegionCfg, RuntimeCfg};

use crate::config::{argb_to_rgba, Config, SettingKey};

/// 内嵌的载荷 DLL。构建前必须先产出 `payload/build/ShadeBarTap.dll`。
static PAYLOAD_DLL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../payload/build/ShadeBarTap.dll"
));

/// 把内嵌载荷释放到产品数据目录并返回可用路径。
///
/// 文件名带版本 + 内容指纹：explorer 已加载同名模块时 `LoadLibrary` 不会再跑
/// `DllMain`，指纹可保证**内容变了就一定加载新代码**（v1.1 实测踩坑）。
#[must_use]
pub fn ensure_payload_dll() -> Option<PathBuf> {
    let name = format!(
        "ShadeBarTap_v{}_{}.dll",
        env!("CARGO_PKG_VERSION"),
        env!("SB_PAYLOAD_TAG")
    );
    wb_shell::payload::ensure_embedded(&name, PAYLOAD_DLL)
}

/// 由用户配置派生运行时配置。这是"设置 → 配色服务"的唯一换算点。
#[must_use]
pub fn runtime_cfg(c: &Config) -> RuntimeCfg {
    // 掩码只由「判定区域」（S-48~S-50）决定：单个元素的开关（S-30~S-33）已经
    // 不在界面上，值与栏匠共用同一口径——关掉某个区时，该区里的元素一起停用。
    let mut mask = 0u32;
    if c.get(SettingKey::S48) != 0 {
        mask |= elem_mask::TIME | elem_mask::DATE;
    }
    if c.get(SettingKey::S49) != 0 {
        mask |= elem_mask::TRAY;
    }
    if c.get(SettingKey::S50) != 0 {
        // 指示条、四态图标背景与图标边框都属于图标区。
        mask |= elem_mask::INDICATOR | elem_mask::HOVER | elem_mask::BORDER;
    }
    RuntimeCfg {
        enabled: c.get(SettingKey::S01) != 0,
        // 「持续跟随壁纸」已不在界面上：颜色自适应的意思就是一直跟。
        // 旧配置里 S-11 = 0 一律忽略，否则壁纸变了颜色却不更新。
        follow: true,
        interval_ms: (c.get(SettingKey::S16) as u32).clamp(200, 5000),
        // S-47：0 = 分区独立（默认），1 = 全任务栏统一。
        mode: if c.get(SettingKey::S47) == 0 {
            wb_recolor::JudgeMode::PerRegion
        } else {
            wb_recolor::JudgeMode::Global
        },
        policy: policy_from_config(c),
        items: items_from_config(c),
        region: region_from_config(c),
        mask,
        border_on: c.get(SettingKey::S80) != 0,
        // 随影没有「图标背景」总开关：保持四种背景照常生效。
        bg_on: true,
        // 随影没有「隐藏标签」开关：这一位恒 false，载荷据此保持标签可见。
        hide_labels: false,
    }
}

/// 由用户配置派生策略（S-12/S-13/S-14/S-15/S-18）。
///
/// 判定始终是自动的；S-13/S-14/S-15 只影响"暗背景用哪种浅色 / 亮背景用哪种深色"，
/// 不构成手动指定颜色的路径。S-10「强制配色方向」已删除：槽位保留但值一律忽略。
fn policy_from_config(c: &Config) -> PolicyCfg {
    let mut p = PolicyCfg {
        threshold: c.get(SettingKey::S12) as f32 / 1000.0,
        ewma_alpha: (c.get(SettingKey::S18) as f32 / 1000.0).clamp(0.05, 1.0),
        normal_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S60)),
        hover_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S66)),
        default_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S77)),
        selected_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S78)),
        attention_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S79)),
        border_hover_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S84)),
        border_selected_alpha: wb_recolor::alpha_pct_to_u8(c.get(SettingKey::S85)),
        ..PolicyCfg::default()
    };

    if c.get(SettingKey::S13) != 0 {
        p.on_dark = argb_to_rgba(c.get(SettingKey::S14));
        p.on_light = argb_to_rgba(c.get(SettingKey::S15));
    }
    p
}

/// 由用户配置派生 20 个分项色（S-52 ~ S-59、S-64/S-65、S-67 ~ S-76）。
fn items_from_config(c: &Config) -> ItemColors {
    ItemColors {
        normal_on_dark: argb_to_rgba(c.get(SettingKey::S52)),
        normal_on_light: argb_to_rgba(c.get(SettingKey::S53)),
        selected_on_dark: argb_to_rgba(c.get(SettingKey::S54)),
        selected_on_light: argb_to_rgba(c.get(SettingKey::S55)),
        tray_on_dark: argb_to_rgba(c.get(SettingKey::S56)),
        tray_on_light: argb_to_rgba(c.get(SettingKey::S57)),
        clock_on_dark: argb_to_rgba(c.get(SettingKey::S58)),
        clock_on_light: argb_to_rgba(c.get(SettingKey::S59)),
        hover_on_dark: argb_to_rgba(c.get(SettingKey::S64)),
        hover_on_light: argb_to_rgba(c.get(SettingKey::S65)),
        default_bg_on_dark: argb_to_rgba(c.get(SettingKey::S67)),
        default_bg_on_light: argb_to_rgba(c.get(SettingKey::S68)),
        selected_bg_on_dark: argb_to_rgba(c.get(SettingKey::S69)),
        selected_bg_on_light: argb_to_rgba(c.get(SettingKey::S70)),
        attention_on_dark: argb_to_rgba(c.get(SettingKey::S71)),
        attention_on_light: argb_to_rgba(c.get(SettingKey::S72)),
        border_hover_on_dark: argb_to_rgba(c.get(SettingKey::S73)),
        border_hover_on_light: argb_to_rgba(c.get(SettingKey::S74)),
        border_selected_on_dark: argb_to_rgba(c.get(SettingKey::S75)),
        border_selected_on_light: argb_to_rgba(c.get(SettingKey::S76)),
    }
}

/// 由用户配置派生采样区微调（S-20 / S-21）。
///
/// S-20 从连续百分比收敛为「左侧 / 居中」二选一，与栏匠共用同一套界面语义：
/// `0` = 左侧，其余（新窗口写入 25）= 居中。旧配置里 1~50 的连续偏移会显示成
/// 「居中」，实际采样也按居中执行——这是本期明确的取舍，升级说明里要写。
fn region_from_config(c: &Config) -> RegionCfg {
    let anchor = if c.get(SettingKey::S20) == 0 {
        wb_recolor::IconsAnchor::Left
    } else {
        wb_recolor::IconsAnchor::Center
    };
    RegionCfg {
        icons_anchor: anchor,
        icons_width_pct: c.get(SettingKey::S21).clamp(0, 100) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core::color::Rgba;
    use wb_recolor::{four_colors, JudgeMode, RegionJudge};

    #[test]
    fn s47_selects_judge_mode() {
        let mut c = Config::default();
        assert_eq!(
            runtime_cfg(&c).mode,
            JudgeMode::PerRegion,
            "默认必须是分区独立"
        );
        assert!(c.set(SettingKey::S47, 1));
        assert_eq!(runtime_cfg(&c).mode, JudgeMode::Global);
        assert!(c.set(SettingKey::S47, 0));
        assert_eq!(runtime_cfg(&c).mode, JudgeMode::PerRegion);
    }

    #[test]
    fn legacy_config_without_s47_loads_with_defaults() {
        // 旧版本写出的 35 项数组：不能判损坏（否则升级即清空用户设置），
        // 且 S-47 必须取默认值 0（分区独立）。
        let old = format!("{{\"version\":1,\"values\":[{}]}}", vec!["0"; 35].join(","));
        let parsed = Config::from_json(&old).expect("旧配置必须可读");
        assert_eq!(parsed.get(SettingKey::S47), 0);
        // 过短的数组仍按损坏处理（NFR-16）。
        assert!(Config::from_json("{\"values\":[1,2,3]}").is_none());
    }

    /// 问题 1：S-52~S-59 的读取与 S-60 的百分比换算。
    #[test]
    fn item_colors_and_opacity_come_from_config() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S52, 0xFFFF_0000));
        assert!(c.set(SettingKey::S59, 0xFF00_FF00));
        assert!(c.set(SettingKey::S60, 50));
        let items = items_from_config(&c);
        assert_eq!(items.normal_on_dark, Rgba::opaque(0xFF, 0x00, 0x00));
        assert_eq!(items.clock_on_light, Rgba::opaque(0x00, 0xFF, 0x00));
        assert_eq!(
            wb_recolor::alpha_pct_to_u8(45),
            0x72,
            "默认 45% 必须等于旧常量 0x72"
        );
        assert_eq!(wb_recolor::alpha_pct_to_u8(0), 0);
        assert_eq!(wb_recolor::alpha_pct_to_u8(100), 255);
        assert_eq!(runtime_cfg(&c).policy.normal_alpha, 127);
    }

    /// 问题 2：统一判定下仍按 4 项各自配色，S-14/S-15 不再决定颜色。
    #[test]
    fn global_mode_still_uses_per_item_colors() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S47, 1));
        assert!(c.set(SettingKey::S14, 0xFF12_3456));
        assert!(c.set(SettingKey::S15, 0xFF65_4321));
        for (key, argb) in [
            (SettingKey::S52, 0xFF11_0000u32),
            (SettingKey::S53, 0xFF22_0000),
            (SettingKey::S54, 0xFF33_0000),
            (SettingKey::S55, 0xFF44_0000),
            (SettingKey::S56, 0xFF55_0000),
            (SettingKey::S57, 0xFF66_0000),
            (SettingKey::S58, 0xFF77_0000),
            (SettingKey::S59, 0xFF88_0000),
        ] {
            assert!(c.set(key, i64::from(argb)));
        }
        let cfg = runtime_cfg(&c);
        assert_eq!(cfg.mode, JudgeMode::Global);

        // 统一判定为暗背景 → 四项都取"偏暗"列
        let j = RegionJudge {
            is_light: false,
            luma: 0.0,
        };
        let (clock, tray, normal, selected) = four_colors(&cfg, &j, &j, &j);
        assert_eq!(clock, Rgba::opaque(0x77, 0, 0), "时钟用 S-58");
        assert_eq!(tray, Rgba::opaque(0x55, 0, 0), "托盘用 S-56");
        assert_eq!(normal, Rgba::opaque(0x11, 0, 0), "正常态指示条用 S-52");
        assert_eq!(selected, Rgba::opaque(0x33, 0, 0), "选中态指示条用 S-54");

        // 统一判定为亮背景 → 四项切到"偏亮"列
        let j = RegionJudge {
            is_light: true,
            luma: 1.0,
        };
        let (clock, tray, normal, selected) = four_colors(&cfg, &j, &j, &j);
        assert_eq!(clock, Rgba::opaque(0x88, 0, 0), "时钟用 S-59");
        assert_eq!(tray, Rgba::opaque(0x66, 0, 0), "托盘用 S-57");
        assert_eq!(normal, Rgba::opaque(0x22, 0, 0), "正常态指示条用 S-53");
        assert_eq!(selected, Rgba::opaque(0x44, 0, 0), "选中态指示条用 S-55");
    }

    /// 问题 2：分区独立时每项按**自己分区**的判定端取色。
    #[test]
    fn per_region_colors_follow_each_region_side() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S58, 0xFF77_0000));
        assert!(c.set(SettingKey::S59, 0xFF88_0000));
        assert!(c.set(SettingKey::S56, 0xFF55_0000));
        assert!(c.set(SettingKey::S57, 0xFF66_0000));
        let cfg = runtime_cfg(&c);
        assert_eq!(cfg.mode, JudgeMode::PerRegion);

        let light = RegionJudge {
            is_light: true,
            luma: 1.0,
        };
        let dark = RegionJudge {
            is_light: false,
            luma: 0.0,
        };
        let (clock, tray, _, _) = four_colors(&cfg, &dark, &light, &dark);
        assert_eq!(clock, Rgba::opaque(0x77, 0, 0), "时钟区暗背景用 S-58");
        assert_eq!(tray, Rgba::opaque(0x66, 0, 0), "托盘区亮背景用 S-57");
    }

    #[test]
    fn region_switches_gate_element_mask() {
        // 默认：三个分区都开，掩码全开
        let c = Config::default();
        assert_eq!(runtime_cfg(&c).mask, elem_mask::ALL);

        // 关时钟区：时间与日期都不下发，托盘与指示条不受影响
        let mut c = Config::default();
        assert!(c.set(SettingKey::S48, 0));
        let m = runtime_cfg(&c).mask;
        assert_eq!(m & elem_mask::TIME, 0, "时钟区关掉后时间不得再下发");
        assert_eq!(m & elem_mask::DATE, 0, "日期与时间同区，必须一起关");
        assert_eq!(m & elem_mask::TRAY, elem_mask::TRAY);
        assert_eq!(m & elem_mask::INDICATOR, elem_mask::INDICATOR);

        // 关托盘区：只影响托盘字形图标
        let mut c = Config::default();
        assert!(c.set(SettingKey::S49, 0));
        let m = runtime_cfg(&c).mask;
        assert_eq!(m & elem_mask::TRAY, 0);
        assert_eq!(m & elem_mask::TIME, elem_mask::TIME);

        // 关图标区：只影响运行指示条与悬停背景
        let mut c = Config::default();
        assert!(c.set(SettingKey::S50, 0));
        let m = runtime_cfg(&c).mask;
        assert_eq!(m & elem_mask::INDICATOR, 0);
        assert_eq!(m & elem_mask::HOVER, 0);
        assert_eq!(m & elem_mask::TRAY, elem_mask::TRAY);
    }

    /// 元素开关（S-30~S-33）已经不在界面上，不得再影响掩码；
    /// 关掉分区才是"这个区不参与判定"的唯一入口。
    #[test]
    fn element_switches_no_longer_gate_mask() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S33, 0));
        assert_eq!(
            runtime_cfg(&c).mask & elem_mask::INDICATOR,
            elem_mask::INDICATOR,
            "元素开关已不在界面上，不得再影响掩码"
        );

        let mut c = Config::default();
        assert!(c.set(SettingKey::S50, 0));
        assert_eq!(runtime_cfg(&c).mask & elem_mask::INDICATOR, 0);
    }

    /// 旧配置里 S-11 = 0（用户当年关过跟随）不得让自适应停摆。
    #[test]
    fn follow_is_always_on() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S11, 0));
        assert!(runtime_cfg(&c).follow, "颜色自适应就是一直跟");
    }

    /// S-20 的连续偏移收敛成「左侧 / 居中」二选一。
    #[test]
    fn region_anchor_maps_zero_to_left_and_any_offset_to_center() {
        let mut c = Config::default();
        assert_eq!(c.get(SettingKey::S20), 0);
        assert_eq!(
            runtime_cfg(&c).region.icons_anchor,
            wb_recolor::IconsAnchor::Left
        );
        assert!(c.set(SettingKey::S20, 25));
        assert_eq!(
            runtime_cfg(&c).region.icons_anchor,
            wb_recolor::IconsAnchor::Center
        );
        assert!(c.set(SettingKey::S20, 7));
        assert_eq!(
            runtime_cfg(&c).region.icons_anchor,
            wb_recolor::IconsAnchor::Center,
            "旧配置里的任意偏移都按居中处理"
        );
    }

    /// 图标区宽度与栏匠同口径：0~100 都原样下发。
    #[test]
    fn region_width_uses_shared_zero_to_hundred_range() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S21, 100));
        assert_eq!(runtime_cfg(&c).region.icons_width_pct, 100);
        assert!(c.set(SettingKey::S21, 0));
        assert_eq!(runtime_cfg(&c).region.icons_width_pct, 0);
    }

    #[test]
    fn legacy_config_without_region_switches_defaults_to_on() {
        // 36 项（S01~S47）的旧文件：三个分区开关必须补 1（开），
        // 否则升级后用户会以为"颜色突然不跟着背景走了"。
        let old = format!("{{\"version\":1,\"values\":[{}]}}", vec!["0"; 36].join(","));
        let parsed = Config::from_json(&old).expect("旧配置必须可读");
        assert_eq!(parsed.get(SettingKey::S48), 1);
        assert_eq!(parsed.get(SettingKey::S49), 1);
        assert_eq!(parsed.get(SettingKey::S50), 1);
    }
}
