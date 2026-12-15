//! 随影的用户配置：位置数组 + [`SettingKey`] 索引。
//!
//! # 设计
//!
//! * 一个扁平的 `[i64; 50]` 值表 + [`SettingKey`] 枚举索引。窗口、判定与托盘
//!   全部经同一张表绑定，避免几十处各写一份默认值/范围。
//! * 值的物理含义由 [`SettingMeta`] 描述：布尔 0/1；下拉为选项索引；滑块为
//!   整数（亮度/EWMA 用千分比，避免浮点进 JSON）；颜色为 `0xAARRGGBB`。
//! * 落盘为单个 JSON 文件 `%LOCALAPPDATA%\ShadeBar\config.json`，形态为
//!   `{"schema":1,"version":N,"values":[...]}`。解析失败（手工写入非法 JSON /
//!   字段越界）时回退默认值并把损坏文件改名为 `config.json.bak`（NFR-16），
//!   绝不崩溃。
//! * `schema` 是**落盘格式版本**，与 `version`（热重载计数）是两件事。
//!   v1.5.6 及更早的文件没有该字段，一律按 1 读；更高的未知版本不猜测，
//!   直接走损坏兜底（留 `.bak` 后用默认值启动）。
//!
//! # 为什么这里不再有分组、标签与文案
//!
//! 旧窗口（`ui/`）按四个页签、七个分组画设置项，这些归属与文案都随旧窗口一起
//! 删除。新窗口由 `wb-ui` 统一画节/组/控件，文案在装配点给出；本模块只保留
//! **键、默认值、范围**这三件配置自身的事实。
//!
//! # 新增项只能追加在末尾
//!
//! `as usize` 就是值表下标。**新增配置项一律追加在 `SettingKey` 末尾**，
//! 否则旧 `config.json` 的下标会整体错位，用户升级后会发现"我明明关了的开关
//! 自己开了"。

use std::path::{Path, PathBuf};

use wb_core::color::Rgba;
use wb_core::SbResult;
use wb_shell::config_store::LoadOutcome;

/// 设置项总数（落盘数组长度）。
pub const SETTING_COUNT: usize = 77;

/// 设置项编号。顺序与落盘数组一致，`as usize` 即值表下标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKey {
    // 6.1 通用（6）
    S01,
    S02,
    S03,
    S04,
    S05,
    S06,
    // 6.2 配色与采样（11）
    S10,
    S11,
    S12,
    S13,
    S14,
    S15,
    S16,
    S17,
    S18,
    S19,
    // 6.3 采样区域微调（4）
    S20,
    S21,
    S22,
    S23,
    // 6.4 着色元素（8）
    S30,
    S31,
    S32,
    S33,
    S34,
    S35,
    S36,
    S37,
    // 6.5 托盘与行为（7）
    S40,
    S41,
    S42,
    S43,
    S44,
    S45,
    S46,
    // 6.6 判定粒度（1）
    S47,
    // 6.7 分区自适应开关（3，S-48 ~ S-50）
    S48,
    S49,
    S50,
    // 6.8 托盘左键双击（1，S-51）
    S51,
    // 6.9 分区独立配色（9，S-52 ~ S-60）
    S52,
    S53,
    S54,
    S55,
    S56,
    S57,
    S58,
    S59,
    S60,
    // 7.0 窗口主题色（1，S-61）——**追加在末尾**，旧配置文件缺这项时取默认（橙）。
    S61,
    // 7.1 窗口明暗（1，S-62）——追加在末尾，缺项取默认（跟随系统）。
    S62,
    // 7.2 托盘左键动作（1，S-63）——追加在末尾，缺项取默认（单击打开主界面）。
    // S-40 / S-51 是旧的「单击动作 / 双击动作」，保留槽位不参与，避免下标错位。
    S63,
    // 7.3 图标背景·悬停（2，S-64 ~ S-65）——追加在末尾，旧配置缺项取默认（白/黑）。
    S64,
    S65,
    // 7.4 图标背景·悬停透明度（1，S-66）——默认 50%（基础值）；
    // 悬停在已选中图标上时由载荷运行时 +20，封顶 100%。
    S66,
    // 7.5 图标四态背景与图标边框（10，S-67 ~ S-76）——追加在末尾，缺项取默认（白/黑）。
    S67,
    S68,
    S69,
    S70,
    S71,
    S72,
    S73,
    S74,
    S75,
    S76,
    // 7.6 其余三态背景透明度（3，S-77 ~ S-79）——默认 0% / 50% / 70%，
    //     后两个对齐系统原生（选中 `0x80FFFFFF`、通知常驻取 70%）。
    S77,
    S78,
    S79,
    // 7.7 图标边框开关（1，S-80）——默认关。
    S80,
    // 7.8 「悬停透明度已迁到 70%」标记（1，S-81）——只用于迁移，界面不显示。
    // 旧配置缺这一项时，把 S-66 从旧的 50% 换成系统实测的 70%；写过之后尊重用户选择。
    S81,
    // 7.9 「通知透明度已迁到 70%」标记（1，S-82）——只用于迁移，界面不显示。
    // 旧配置缺这一项时，把 S-79 从旧的 0%（不可见）换成 70%；写过之后尊重用户选择。
    S82,
    // 7.10 「悬停透明度已迁回 50%」标记（1，S-83）——只用于迁移，界面不显示。
    // 7.8 那次把悬停默认改成了 70%，但系统原生其实分两种：未选中图标 50%、
    // 已选中图标 70%（那 20 个百分点由载荷在运行时补）。旧配置缺这一项时把 S-66
    // 改回 50%；写过之后尊重用户选择。
    S83,
    // 7.11 图标边框透明度（2，S-84 ~ S-85）——默认 50% / 50%，与同名背景一致；
    //      悬停在已选中图标上时两者都由载荷 +20（封顶 100%）。
    S84,
    S85,
    // 7.12 「图标区宽度已迁到 33%」标记（1，S-86）——只用于迁移，界面不显示。
    // 旧配置缺这一项时，把 S-21 从旧的默认 50% 换成 33%；写过之后尊重用户选择。
    S86,
    // 7.13 左键单击 / 双击托盘图标（2，S-87 ~ S-88）——追加在末尾：
    // 0 无操作 / 1 打开软件界面。旧配置缺这两项时按 S-63 映射。
    S87,
    S88,
}

impl SettingKey {
    /// 全部 55 项，按落盘顺序。
    pub const ALL: [Self; SETTING_COUNT] = [
        Self::S01,
        Self::S02,
        Self::S03,
        Self::S04,
        Self::S05,
        Self::S06,
        Self::S10,
        Self::S11,
        Self::S12,
        Self::S13,
        Self::S14,
        Self::S15,
        Self::S16,
        Self::S17,
        Self::S18,
        Self::S19,
        Self::S20,
        Self::S21,
        Self::S22,
        Self::S23,
        Self::S30,
        Self::S31,
        Self::S32,
        Self::S33,
        Self::S34,
        Self::S35,
        Self::S36,
        Self::S37,
        Self::S40,
        Self::S41,
        Self::S42,
        Self::S43,
        Self::S44,
        Self::S45,
        Self::S46,
        Self::S47,
        Self::S48,
        Self::S49,
        Self::S50,
        Self::S51,
        Self::S52,
        Self::S53,
        Self::S54,
        Self::S55,
        Self::S56,
        Self::S57,
        Self::S58,
        Self::S59,
        Self::S60,
        Self::S61,
        Self::S62,
        Self::S63,
        Self::S64,
        Self::S65,
        Self::S66,
        Self::S67,
        Self::S68,
        Self::S69,
        Self::S70,
        Self::S71,
        Self::S72,
        Self::S73,
        Self::S74,
        Self::S75,
        Self::S76,
        Self::S77,
        Self::S78,
        Self::S79,
        Self::S80,
        Self::S81,
        Self::S82,
        Self::S83,
        Self::S84,
        Self::S85,
        Self::S86,
        Self::S87,
        Self::S88,
    ];

    /// 值表下标。
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// 需求编号字符串（`S-01` 等）。只用于测试与日志断言。
    #[cfg(test)]
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::S01 => "S-01",
            Self::S02 => "S-02",
            Self::S03 => "S-03",
            Self::S04 => "S-04",
            Self::S05 => "S-05",
            Self::S06 => "S-06",
            Self::S10 => "S-10",
            Self::S11 => "S-11",
            Self::S12 => "S-12",
            Self::S13 => "S-13",
            Self::S14 => "S-14",
            Self::S15 => "S-15",
            Self::S16 => "S-16",
            Self::S17 => "S-17",
            Self::S18 => "S-18",
            Self::S19 => "S-19",
            Self::S20 => "S-20",
            Self::S21 => "S-21",
            Self::S22 => "S-22",
            Self::S23 => "S-23",
            Self::S30 => "S-30",
            Self::S31 => "S-31",
            Self::S32 => "S-32",
            Self::S33 => "S-33",
            Self::S34 => "S-34",
            Self::S35 => "S-35",
            Self::S36 => "S-36",
            Self::S37 => "S-37",
            Self::S40 => "S-40",
            Self::S41 => "S-41",
            Self::S42 => "S-42",
            Self::S43 => "S-43",
            Self::S44 => "S-44",
            Self::S45 => "S-45",
            Self::S46 => "S-46",
            Self::S47 => "S-47",
            Self::S48 => "S-48",
            Self::S49 => "S-49",
            Self::S50 => "S-50",
            Self::S51 => "S-51",
            Self::S52 => "S-52",
            Self::S53 => "S-53",
            Self::S54 => "S-54",
            Self::S55 => "S-55",
            Self::S56 => "S-56",
            Self::S57 => "S-57",
            Self::S58 => "S-58",
            Self::S59 => "S-59",
            Self::S60 => "S-60",
            Self::S61 => "S-61",
            Self::S62 => "S-62",
            Self::S63 => "S-63",
            Self::S64 => "S-64",
            Self::S65 => "S-65",
            Self::S66 => "S-66",
            Self::S67 => "S-67",
            Self::S68 => "S-68",
            Self::S69 => "S-69",
            Self::S70 => "S-70",
            Self::S71 => "S-71",
            Self::S72 => "S-72",
            Self::S73 => "S-73",
            Self::S74 => "S-74",
            Self::S75 => "S-75",
            Self::S76 => "S-76",
            Self::S77 => "S-77",
            Self::S78 => "S-78",
            Self::S79 => "S-79",
            Self::S80 => "S-80",
            Self::S81 => "S-81",
            Self::S82 => "S-82",
            Self::S83 => "S-83",
            Self::S84 => "S-84",
            Self::S85 => "S-85",
            Self::S86 => "S-86",
            Self::S87 => "S-87",
            Self::S88 => "S-88",
        }
    }

    /// 控件类型与范围元数据。
    #[must_use]
    pub const fn meta(self) -> SettingMeta {
        match self {
            Self::S01 => SettingMeta::toggle(1),
            // 开机自启动默认开（G4 用户拍板；显式写 0 的旧配置仍保持关）。
            Self::S02 => SettingMeta::toggle(1),
            Self::S03 => SettingMeta::toggle(1),
            Self::S04 => SettingMeta::dropdown(0, 3),
            Self::S05 => SettingMeta::readonly(),
            Self::S06 => SettingMeta::button(),
            Self::S10 => SettingMeta::dropdown(0, 3),
            Self::S11 => SettingMeta::toggle(1),
            Self::S12 => SettingMeta::slider(500, 300, 700, 10),
            Self::S13 => SettingMeta::dropdown(0, 2),
            Self::S14 => SettingMeta::color(0xFFFF_FFFF),
            Self::S15 => SettingMeta::color(0xFF00_0000),
            Self::S16 => SettingMeta::slider(1000, 500, 5000, 100),
            Self::S17 => SettingMeta::slider(3, 1, 20, 1),
            Self::S18 => SettingMeta::slider(300, 50, 1000, 50),
            Self::S19 => SettingMeta::toggle(0),
            Self::S20 => SettingMeta::slider(0, 0, 50, 1),
            // 上限 100：与栏匠共用同一套「图标区宽度」滑块的取值范围。
            Self::S21 => SettingMeta::slider(33, 0, 100, 1),
            Self::S22 => SettingMeta::slider(0, 0, 45, 1),
            Self::S23 => SettingMeta::readonly(),
            Self::S30 => SettingMeta::toggle(1),
            Self::S31 => SettingMeta::toggle(1),
            Self::S32 => SettingMeta::toggle(1),
            Self::S33 => SettingMeta::toggle(1),
            Self::S34 => SettingMeta::dropdown(0, 2),
            Self::S35 => SettingMeta::color(0x38FF_FFFF),
            Self::S36 => SettingMeta::dropdown(0, 2),
            Self::S37 => SettingMeta::color(0x38FF_FFFF),
            Self::S40 => SettingMeta::dropdown(0, 3),
            Self::S41 => SettingMeta::dropdown(0, 2),
            Self::S42 => SettingMeta::toggle(0),
            Self::S43 => SettingMeta::toggle(1),
            Self::S44 => SettingMeta::dropdown(0, 3),
            Self::S45 => SettingMeta::dropdown(2, 4),
            Self::S46 => SettingMeta::button(),
            Self::S47 => SettingMeta::dropdown(0, 2),
            Self::S48 => SettingMeta::toggle(1),
            Self::S49 => SettingMeta::toggle(1),
            Self::S50 => SettingMeta::toggle(1),
            Self::S51 => SettingMeta::dropdown(2, 3),
            Self::S52 => SettingMeta::color(0xFFFF_FFFF),
            Self::S53 => SettingMeta::color(0xFF00_0000),
            Self::S54 => SettingMeta::color(0xFFFF_FFFF),
            Self::S55 => SettingMeta::color(0xFF00_0000),
            Self::S56 => SettingMeta::color(0xFFFF_FFFF),
            Self::S57 => SettingMeta::color(0xFF00_0000),
            Self::S58 => SettingMeta::color(0xFFFF_FFFF),
            Self::S59 => SettingMeta::color(0xFF00_0000),
            Self::S60 => SettingMeta::slider(45, 0, 100, 1),
            // 0 橙 / 1 蓝 / 2 绿 / 3 紫 / 4 粉（落盘下标保持旧映射，粉色追加）。
            Self::S61 => SettingMeta::dropdown(0, 5),
            // 0 跟随系统 / 1 浅色 / 2 深色 / 3 自定义。
            Self::S62 => SettingMeta::dropdown(0, 4),
            // 0 单击打开主界面 / 1 双击打开主界面。
            Self::S63 => SettingMeta::dropdown(0, 2),
            Self::S64 => SettingMeta::color(0xFFFF_FFFF),
            Self::S65 => SettingMeta::color(0xFF00_0000),
            Self::S66 => SettingMeta::slider(50, 0, 100, 1),
            // 7.5 四态背景与图标边框：白/黑默认端色。
            Self::S67 => SettingMeta::color(0xFFFF_FFFF),
            Self::S68 => SettingMeta::color(0xFF00_0000),
            Self::S69 => SettingMeta::color(0xFFFF_FFFF),
            Self::S70 => SettingMeta::color(0xFF00_0000),
            Self::S71 => SettingMeta::color(0xFFFF_FFFF),
            Self::S72 => SettingMeta::color(0xFF00_0000),
            Self::S73 => SettingMeta::color(0xFFFF_FFFF),
            Self::S74 => SettingMeta::color(0xFF00_0000),
            Self::S75 => SettingMeta::color(0xFFFF_FFFF),
            Self::S76 => SettingMeta::color(0xFF00_0000),
            // 7.6 其余三态背景透明度：默认态 0%（与系统一致）；选中 50%；
            // 通知 70%——系统那个 0xFF 是闪烁峰值，常驻会太抢眼（2026-12-07 用户要求）。
            Self::S77 => SettingMeta::slider(0, 0, 100, 1),
            Self::S78 => SettingMeta::slider(50, 0, 100, 1),
            Self::S79 => SettingMeta::slider(70, 0, 100, 1),
            // 7.7 图标边框开关：默认关。
            Self::S80 => SettingMeta::toggle(0),
            // 迁移标记：默认 1，界面上不出现。
            Self::S81 => SettingMeta::toggle(1),
            Self::S82 => SettingMeta::toggle(1),
            Self::S83 => SettingMeta::toggle(1),
            // 图标边框透明度：默认 50%，与同名背景一致。
            Self::S84 => SettingMeta::slider(50, 0, 100, 1),
            Self::S85 => SettingMeta::slider(50, 0, 100, 1),
            // 迁移标记：默认 1，界面上不出现。
            Self::S86 => SettingMeta::toggle(1),
            // 左键单击托盘图标：默认无操作（0 无操作 / 1 打开软件界面）。
            Self::S87 => SettingMeta::dropdown(0, 2),
            // 左键双击托盘图标：默认打开软件界面。
            Self::S88 => SettingMeta::dropdown(1, 2),
        }
    }

    /// 颜色项的值规范化（写入路径 [`Config::set`] 与加载路径 [`Config::sanitize`] 共用）。
    ///
    /// 端色（S-14/S-15）**alpha 恒为 0xFF**：`argb_to_rgba()` 本来就丢弃 alpha，
    /// 端色的半透明对屏幕零影响，留着只会让 HEX 框显示 `#80FFFFFF` 而屏幕是纯白
    /// ——那种"显示值与实际效果不一致"最难排查。
    /// S-35/S-37 是叠加在任务栏上的填充/描边色，alpha 有实际语义，必须原样保留。
    #[must_use]
    const fn normalize_color(self, value: i64) -> i64 {
        match self {
            Self::S14
            | Self::S15
            | Self::S52
            | Self::S53
            | Self::S54
            | Self::S55
            | Self::S56
            | Self::S57
            | Self::S58
            | Self::S59
            | Self::S64
            | Self::S65
            | Self::S67
            | Self::S68
            | Self::S69
            | Self::S70
            | Self::S71
            | Self::S72
            | Self::S73
            | Self::S74
            | Self::S75
            | Self::S76 => value | 0xFF00_0000,
            _ => value,
        }
    }
}

/// 控件类型。只用于把任意输入钳到合法范围，不再承载界面语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// 开关。
    Toggle,
    /// 滑块。
    Slider,
    /// 下拉。
    Dropdown,
    /// ARGB 颜色选择器。
    Color,
    /// 动作按钮（已从新窗口移除，保留旧配置的钳制语义）。
    Button,
    /// 只读展示（同上）。
    ReadOnly,
}

/// 单个设置项的元数据（全 `const`，零分配）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingMeta {
    /// 控件类型。
    pub kind: ControlKind,
    /// 默认值。
    pub default_value: i64,
    /// 滑块/下拉下限（滑块为最小值，下拉恒 0）。
    pub min: i64,
    /// 滑块上限 / 下拉选项数 - 1。
    pub max: i64,
    /// 滑块步进。
    pub step: i64,
}

impl SettingMeta {
    const fn toggle(def: i64) -> Self {
        Self {
            kind: ControlKind::Toggle,
            default_value: def,
            min: 0,
            max: 1,
            step: 1,
        }
    }
    const fn slider(def: i64, min: i64, max: i64, step: i64) -> Self {
        Self {
            kind: ControlKind::Slider,
            default_value: def,
            min,
            max,
            step,
        }
    }
    const fn dropdown(def: i64, count: i64) -> Self {
        Self {
            kind: ControlKind::Dropdown,
            default_value: def,
            min: 0,
            max: count - 1,
            step: 1,
        }
    }
    const fn color(def: i64) -> Self {
        Self {
            kind: ControlKind::Color,
            default_value: def,
            min: 0,
            max: 0xFFFF_FFFF,
            step: 1,
        }
    }
    const fn button() -> Self {
        Self {
            kind: ControlKind::Button,
            default_value: 0,
            min: 0,
            max: 0,
            step: 0,
        }
    }
    const fn readonly() -> Self {
        Self {
            kind: ControlKind::ReadOnly,
            default_value: 0,
            min: 0,
            max: 0,
            step: 0,
        }
    }

    /// 把任意输入钳到合法范围（NFR-16：字段越界回退，不崩溃）。
    #[must_use]
    pub const fn clamp(self, value: i64) -> i64 {
        match self.kind {
            ControlKind::Toggle => {
                if value != 0 {
                    1
                } else {
                    0
                }
            }
            ControlKind::Slider | ControlKind::Dropdown => {
                let v = if value < self.min {
                    self.min
                } else if value > self.max {
                    self.max
                } else {
                    value
                };
                if self.step > 1 {
                    self.min + ((v - self.min) / self.step) * self.step
                } else {
                    v
                }
            }
            ControlKind::Color => {
                // 禁用全透明：alpha 最低 1。
                let a = (value >> 24) & 0xFF;
                if a == 0 {
                    value | 0x0100_0000
                } else {
                    value & 0xFFFF_FFFF
                }
            }
            ControlKind::Button | ControlKind::ReadOnly => 0,
        }
    }
}

/// 配置快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    values: [i64; SETTING_COUNT],
    version: u64,
}

/// 兼容读取的下限项数。
///
/// 新增配置项一律追加在 `SettingKey` 末尾，旧 `config.json` 的数组会短于
/// 当前 `SETTING_COUNT`；缺失的尾部按默认值补齐即可，不能因此判定文件损坏
/// （否则升级一次就把用户设置全清）。过短的数组仍按损坏处理，保留 NFR-16 兜底。
const MIN_LEGACY_COUNT: usize = 30;

impl Default for Config {
    fn default() -> Self {
        let mut values = [0i64; SETTING_COUNT];
        for key in SettingKey::ALL {
            values[key.index()] = key.meta().default_value;
        }
        Self { values, version: 1 }
    }
}

impl Config {
    /// 读值。
    #[must_use]
    pub const fn get(&self, key: SettingKey) -> i64 {
        self.values[key.index()]
    }

    /// 写值并钳制；返回是否真的改变（避免无谓的落盘与 `version` 抖动）。
    pub fn set(&mut self, key: SettingKey, raw: i64) -> bool {
        let v = key.normalize_color(key.meta().clamp(raw));
        if self.values[key.index()] == v {
            return false;
        }
        self.values[key.index()] = v;
        // 端色改了但「颜色策略」还是纯黑白时，同步切到自定义。
        // `recolor::runtime_cfg` 在 S-13 == 0 时强制黑白，不切的话用户选完颜色
        // 任务栏毫无反应——看起来像设置没生效。
        if matches!(key, SettingKey::S14 | SettingKey::S15)
            && self.values[SettingKey::S13.index()] == 0
        {
            self.values[SettingKey::S13.index()] = 1;
        }
        self.version = self.version.wrapping_add(1).max(1);
        true
    }

    /// 当前配置版本（热重载计数）。测试用来断言"值没变就不落盘"。
    #[cfg(test)]
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// 全量钳制（加载损坏配置后调用）。手改 `config.json` 写入半透明端色时，
    /// 这里负责把 alpha 收回 0xFF，与 [`Config::set`] 完全同一套规范化。
    pub fn sanitize(&mut self) {
        for key in SettingKey::ALL {
            let v = key.normalize_color(key.meta().clamp(self.values[key.index()]));
            self.values[key.index()] = v;
        }
    }

    /// 序列化为单行 JSON（带 `"schema"`；落盘细节见 `wb_shell::config_store`）。
    #[must_use]
    pub fn to_json(&self) -> String {
        wb_shell::config_store::encode(self.version, &self.values)
    }

    /// 从 JSON 文本解析。缺失的尾部配置项按默认值补齐；结构/数值异常返回 `None`。
    ///
    /// `"schema"` 缺省按 1 处理（v1.5.6 及更早的落盘形态）；高于当前 schema 的
    /// 未知版本不猜测，返回 `None` 由调用方走兜底。
    #[cfg(test)]
    #[must_use]
    pub fn from_json(text: &str) -> Option<Self> {
        let parsed = wb_shell::config_store::parse(text, MIN_LEGACY_COUNT, SETTING_COUNT)?;
        Some(Self::from_parsed(&parsed))
    }

    /// 把壳解析出的值表填进定长数组：尾部缺项保留默认值，再统一规范化。
    fn from_parsed(parsed: &wb_shell::config_store::Parsed) -> Self {
        // 以默认值为底：旧版本的 config.json 缺 S-61 等新增项时，尾部取默认值。
        let mut cfg = Self::default();
        for (slot, v) in cfg.values.iter_mut().zip(parsed.values.iter()) {
            *slot = *v;
        }
        // 一次性迁移，按"标记项是否存在"判断，不能用 `len < SETTING_COUNT`：
        // 每加一个新标记项数就变，老配置会被**反复**迁移，用户主动调回去也会被覆盖。
        //
        // 悬停 50% → 70%（系统实测 `0xB3FFFFFF`），判据是缺 S-81。
        if parsed.values.len() <= SettingKey::S81.index() {
            cfg.values[SettingKey::S66.index()] = 70;
        }
        // 选中 0% → 50%、通知 0% → 70%：随影这三项一直是 0（不可见），
        // 与栏匠和系统原生都不一致。判据是缺 S-82。
        if parsed.values.len() <= SettingKey::S82.index() {
            cfg.values[SettingKey::S78.index()] = 50;
            cfg.values[SettingKey::S79.index()] = 70;
        }
        // 悬停 70% → 50%（2026-12-07 第二次验收）：系统原生分两种，未选中图标 50%、
        // 已选中图标 70%，那 20 个百分点由载荷在运行时补。上一次迁移把基础值写成了 70，
        // 等于"任何时候都按选中态渲染"。判据是缺 S-83。
        if parsed.values.len() <= SettingKey::S83.index() {
            cfg.values[SettingKey::S66.index()] = 50;
        }
        // 图标区宽度 50% → 33%（2026-12-08 用户指定）。只迁**恰好等于旧默认 50** 的配置：
        // 用户手动拖成 30 / 60 的必须原样保留（2026-12-08 实测：真机配置里存的是 30）。
        // 判据是缺 S-86，写过之后尊重用户选择。
        if parsed.values.len() <= SettingKey::S86.index()
            && cfg.values[SettingKey::S21.index()] == 50
        {
            cfg.values[SettingKey::S21.index()] = 33;
        }
        // 托盘点击两项（2026-12-15）：旧 S-63 的 0=单击模式、1=双击模式
        // 映射为「单击打开/双击无操作」或「单击无操作/双击打开」。
        // 判据是缺 S-87；新配置写过后不再覆盖。
        if parsed.values.len() <= SettingKey::S87.index() {
            let old_double = cfg.values[SettingKey::S63.index()] == 1;
            cfg.values[SettingKey::S87.index()] = i64::from(!old_double);
            cfg.values[SettingKey::S88.index()] = i64::from(old_double);
        }
        // 加载后热重载计数从 1 重新开始（只关心"变没变"，不关心绝对值）。
        cfg.version = 1;
        cfg.sanitize();
        cfg
    }

    /// 配置文件路径。
    #[must_use]
    pub fn config_path() -> PathBuf {
        wb_shell::config_store::config_path()
    }

    /// 从磁盘加载；损坏/越界/不可读时回退默认并把损坏文件改名为 `.bak`（NFR-16）。
    ///
    /// 返回值第二项让调用方区分"没有文件 / 正常 / 损坏"，用于写一行启动日志。
    #[must_use]
    pub fn load() -> (Self, LoadOutcome) {
        match wb_shell::config_store::load(&Self::config_path(), MIN_LEGACY_COUNT, SETTING_COUNT) {
            LoadOutcome::Missing => (Self::default(), LoadOutcome::Missing),
            LoadOutcome::Ok(parsed) => (Self::from_parsed(&parsed), LoadOutcome::Ok(parsed)),
            LoadOutcome::Corrupt { backup } => {
                // 损坏文件保留现场，不静默覆盖。
                let where_ = backup.as_ref().map_or_else(
                    || "backup failed".to_string(),
                    |p| format!("backup={}", p.display()),
                );
                note(&format!("config corrupted, fallback to defaults; {where_}"));
                (Self::default(), LoadOutcome::Corrupt { backup })
            }
        }
    }

    /// 落盘到指定路径（原子替换：先写 `.tmp` 再改名）。
    ///
    /// # Errors
    ///
    /// 目录不可建或文件不可写时返回 [`SbError::PathNotWritable`]。
    pub fn save_to(&self, path: &Path) -> SbResult<()> {
        wb_shell::config_store::save_atomic(path, &self.to_json())
    }
}

/// `0xAARRGGBB` → 不透明 sRGB（alpha 只用于 L3 悬停块，判定色恒不透明）。
#[must_use]
pub const fn argb_to_rgba(v: i64) -> Rgba {
    let argb = v as u32;
    Rgba::opaque((argb >> 16) as u8, (argb >> 8) as u8, argb as u8)
}

/// 极简日志：配置加载/损坏/落盘失败都留痕，不含任何用户隐私内容。
///
/// 每行统一前缀 `[pid=<进程号> <HH:MM:SS.mmm>]`，可以区分真实宿主与测试进程；
/// **测试进程不落盘**：单测没有初始化产品身份，数据目录会落到默认身份，
/// fixture 文案会混进用户日志（2026-12-07 一键预览串台）。
///
/// 追加写宿主在壳里（[`wb_shell::logging`]）；本函数只填本产品的文件名与正文标签。
pub fn note(line: &str) {
    if cfg!(test) {
        return;
    }
    wb_shell::logging::note("shadebar.log", "config", line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_52_settings_with_unique_indices() {
        assert_eq!(SettingKey::ALL.len(), SETTING_COUNT);
        let mut seen = [false; SETTING_COUNT];
        for k in SettingKey::ALL {
            assert!(!seen[k.index()], "duplicate index for {}", k.id());
            seen[k.index()] = true;
        }
        assert!(seen.iter().all(|&b| b));
    }

    #[test]
    fn border_alpha_defaults_and_round_trip() {
        let c = Config::default();
        assert_eq!(c.get(SettingKey::S84), 50, "边框·悬停透明度默认 50%");
        assert_eq!(c.get(SettingKey::S85), 50, "边框·选中透明度默认 50%");

        let mut c = Config::default();
        assert!(c.set(SettingKey::S84, 30));
        assert!(c.set(SettingKey::S85, 80));
        let back = Config::from_json(&c.to_json()).expect("落盘后必须能读回");
        assert_eq!(back.get(SettingKey::S84), 30);
        assert_eq!(back.get(SettingKey::S85), 80);

        // 上一版配置没有这两项：尾部缺失按默认 50% 补齐。
        let mut values: Vec<i64> = (0..SETTING_COUNT)
            .map(|i| back.get(SettingKey::ALL[i]))
            .collect();
        values.truncate(SettingKey::S84.index());
        let legacy = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            values.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let old = Config::from_json(&legacy).expect("旧文件必须能读");
        assert_eq!(old.get(SettingKey::S84), 50);
        assert_eq!(old.get(SettingKey::S85), 50);
    }

    #[test]
    fn defaults_match_requirements_table() {
        let c = Config::default();
        assert_eq!(c.get(SettingKey::S01), 1);
        assert_eq!(c.get(SettingKey::S02), 1, "开机自启动默认开");
        assert_eq!(c.get(SettingKey::S03), 1);
        assert_eq!(c.get(SettingKey::S04), 0);
        assert_eq!(c.get(SettingKey::S12), 500);
        assert_eq!(c.get(SettingKey::S16), 1000);
        assert_eq!(c.get(SettingKey::S17), 3);
        assert_eq!(c.get(SettingKey::S18), 300);
        assert_eq!(c.get(SettingKey::S19), 0);
        assert_eq!(c.get(SettingKey::S21), 33, "图标区宽度默认 33%");
        assert_eq!(c.get(SettingKey::S41), 0);
        assert_eq!(c.get(SettingKey::S45), 2);
        assert_eq!(c.get(SettingKey::S35), 0x38FF_FFFF);
        assert_eq!(c.get(SettingKey::S37), 0x38FF_FFFF);
        assert_eq!(c.get(SettingKey::S61), 0, "主题色默认橙");
        assert_eq!(c.get(SettingKey::S62), 0, "明暗默认跟随系统");
        assert_eq!(c.get(SettingKey::S63), 0, "旧托盘动作槽位保留默认值");
        assert_eq!(c.get(SettingKey::S87), 0, "左键单击默认无操作");
        assert_eq!(c.get(SettingKey::S88), 1, "左键双击默认打开软件界面");
    }

    /// 托盘点击两项：新配置可往返；旧配置按 S-63 映射；越界值回默认范围。
    #[test]
    fn tray_click_actions_default_and_migrate_from_s63() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S87, 1));
        assert!(c.set(SettingKey::S88, 0));
        let back = Config::from_json(&c.to_json()).expect("落盘后必须能读回");
        assert_eq!(back.get(SettingKey::S87), 1);
        assert_eq!(back.get(SettingKey::S88), 0);

        // 旧配置（缺 S-87/S-88）：S-63=0（单击模式）→ 单击打开 / 双击无操作。
        let mut values: Vec<i64> = (0..SETTING_COUNT)
            .map(|i| c.get(SettingKey::ALL[i]))
            .collect();
        values.truncate(SettingKey::S87.index());
        values[SettingKey::S63.index()] = 0;
        let json = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            values.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let legacy = Config::from_json(&json).expect("旧文件必须能读");
        assert_eq!(legacy.get(SettingKey::S87), 1);
        assert_eq!(legacy.get(SettingKey::S88), 0);

        // S-63=1（双击模式）→ 单击无操作 / 双击打开。
        values[SettingKey::S63.index()] = 1;
        let json = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            values.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let legacy = Config::from_json(&json).expect("旧文件必须能读");
        assert_eq!(legacy.get(SettingKey::S87), 0);
        assert_eq!(legacy.get(SettingKey::S88), 1);

        // 新配置里写过 S-87/S-88 后，不再受旧 S-63 值影响。
        let mut fresh = Vec::from(values.clone());
        fresh.push(1);
        fresh.push(1);
        fresh[SettingKey::S63.index()] = 1;
        let json = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            fresh.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let parsed = Config::from_json(&json).expect("新文件必须能读");
        assert_eq!(parsed.get(SettingKey::S87), 1);
        assert_eq!(parsed.get(SettingKey::S88), 1);
    }

    #[test]
    fn json_roundtrip_preserves_all_values() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S16, 2000));
        assert!(c.set(SettingKey::S04, 2));
        assert!(c.set(SettingKey::S61, 3));
        assert!(c.set(SettingKey::S62, 2));
        let text = c.to_json();
        let parsed = Config::from_json(&text);
        assert!(parsed.is_some(), "own JSON must parse");
        let Some(back) = parsed else {
            return;
        };
        assert_eq!(back.get(SettingKey::S16), 2000);
        assert_eq!(back.get(SettingKey::S04), 2);
        assert_eq!(back.get(SettingKey::S61), 3);
        assert_eq!(back.get(SettingKey::S62), 2);
        assert_eq!(back.get(SettingKey::S35), c.get(SettingKey::S35));
    }

    #[test]
    fn file_declares_schema_version() {
        let text = Config::default().to_json();
        assert!(
            text.starts_with("{\"schema\":1,\"version\":1,\"values\":["),
            "落盘形态不符：{text}"
        );
    }

    /// v1.5.6 及更早的文件没有 `"schema"` 字段，必须仍按 schema 1 读回。
    #[test]
    fn legacy_file_without_schema_field_is_read_as_schema_one() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S16, 2400));
        assert!(c.set(SettingKey::S04, 2));
        let legacy = c.to_json().replacen("{\"schema\":1,", "{", 1);
        assert!(
            !legacy.contains("\"schema\""),
            "构造的旧文件不该含 schema：{legacy}"
        );
        let back = Config::from_json(&legacy).expect("旧文件必须能读");
        for k in SettingKey::ALL {
            assert_eq!(back.get(k), c.get(k), "{} 读回后不一致", k.id());
        }
    }

    /// 老解析器靠 `"values"` 标记定位数组、忽略其余键；新文件多出的 `"schema"`
    /// 不能让那段逻辑失效，否则用户降级回 v1.5.6 就读不到配置了。
    #[test]
    fn file_with_schema_is_still_readable_by_legacy_parser() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S16, 2000));
        let text = c.to_json();
        let marker = "\"values\"";
        let key_at = text.find(marker).expect("新格式必须仍保留 values 键");
        let rest = &text[key_at + marker.len()..];
        let open = rest.find('[').expect("values 必须是数组");
        let body = &rest[open + 1..];
        let close = body.find(']').expect("数组必须闭合");
        let values: Vec<i64> = body[..close]
            .split(',')
            .map(|t| t.trim().parse::<i64>().expect("数组元素必须是整数"))
            .collect();
        assert_eq!(values.len(), SETTING_COUNT);
        assert_eq!(values[SettingKey::S16.index()], 2000);
        assert_eq!(values[SettingKey::S01.index()], c.get(SettingKey::S01));
    }

    #[test]
    fn unknown_schema_version_is_rejected_not_guessed() {
        let text = Config::default().to_json();
        for bad in ["\"schema\":99", "\"schema\":0"] {
            let t = text.replacen("\"schema\":1", bad, 1);
            assert!(Config::from_json(&t).is_none(), "未知 schema 必须拒绝：{t}");
        }
        assert!(
            Config::from_json("{\"schema\":,\"values\":[1]}").is_none(),
            "schema 不是整数时按损坏处理"
        );
    }

    #[test]
    fn corrupt_json_is_rejected_not_panicking() {
        assert!(Config::from_json("{ this is not json").is_none());
        assert!(Config::from_json("{\"values\":[1,2,3]}").is_none());
        assert!(Config::from_json("{\"version\":1,\"values\":[]}").is_none());
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let text = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            vec!["999999"; SETTING_COUNT].join(",")
        );
        let parsed = Config::from_json(&text);
        assert!(parsed.is_some(), "structure valid");
        let Some(c) = parsed else {
            return;
        };
        for k in SettingKey::ALL {
            let m = k.meta();
            let v = c.get(k);
            match m.kind {
                ControlKind::Slider | ControlKind::Dropdown => {
                    assert!(v >= m.min && v <= m.max, "{} out of range: {v}", k.id());
                }
                ControlKind::Toggle => assert!(v == 0 || v == 1),
                _ => {}
            }
        }
    }

    #[test]
    fn set_bumps_version_only_on_real_change() {
        let mut c = Config::default();
        let v = c.version();
        assert!(!c.set(SettingKey::S01, 1));
        assert_eq!(c.version(), v);
        assert!(c.set(SettingKey::S01, 0));
        assert_eq!(c.version(), v + 1);
    }

    #[test]
    fn color_field_never_allows_fully_transparent() {
        let m = SettingKey::S14.meta();
        assert_eq!(m.clamp(0x00FF_FFFF), 0x01FF_FFFF);
        assert_eq!(m.clamp(0xFFFF_FFFF), 0xFFFF_FFFF);
    }

    #[test]
    fn end_colours_are_forced_opaque_but_fill_colours_keep_alpha() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S14, 0x8012_3456));
        assert_eq!(
            c.get(SettingKey::S14),
            0xFF12_3456,
            "端色 alpha 必须收回 0xFF"
        );
        assert!(c.set(SettingKey::S15, 0x8011_2233));
        assert_eq!(c.get(SettingKey::S15), 0xFF11_2233);
        // alpha=0 的输入先被 clamp 抬到 1，再被规范化为 0xFF
        assert!(c.set(SettingKey::S15, 0x0011_2234));
        assert_eq!(c.get(SettingKey::S15), 0xFF11_2234);
        // S-35/S-37 的 alpha 有实际语义（默认 0x38），不能被抹平
        assert!(!c.set(SettingKey::S35, 0x38FF_FFFF), "同值不应抖动");
        assert_eq!(c.get(SettingKey::S35), 0x38FF_FFFF);
        assert!(c.set(SettingKey::S35, 0x38E5_484D));
        assert_eq!(c.get(SettingKey::S35), 0x38E5_484D);
        assert!(c.set(SettingKey::S37, 0x20E5_484D));
        assert_eq!(c.get(SettingKey::S37), 0x20E5_484D);
        // 加载路径同样规范化：手改 config.json 写了半透明端色也收得回来
        let mut d = Config::default();
        d.values[SettingKey::S14.index()] = 0x8012_3456;
        d.values[SettingKey::S35.index()] = 0x38FF_FFFF;
        d.sanitize();
        assert_eq!(d.get(SettingKey::S14), 0xFF12_3456);
        assert_eq!(d.get(SettingKey::S35), 0x38FF_FFFF);
    }

    #[test]
    fn changing_end_colour_switches_strategy_to_custom() {
        let mut c = Config::default();
        assert_eq!(c.get(SettingKey::S13), 0);
        assert!(c.set(SettingKey::S14, 0x8012_3456));
        assert_eq!(
            c.get(SettingKey::S13),
            1,
            "端色改动必须把颜色策略切到自定义"
        );
        // 值没变就不该动 S-13（避免用户什么都没改却被切策略）
        let mut d = Config::default();
        assert!(!d.set(SettingKey::S14, 0xFFFF_FFFF));
        assert_eq!(d.get(SettingKey::S13), 0);
    }

    #[test]
    fn argb_to_rgba_always_drops_alpha() {
        assert_eq!(argb_to_rgba(0x8012_3456).a, 255);
        assert_eq!(argb_to_rgba(0x8012_3456), Rgba::opaque(0x12, 0x34, 0x56));
    }

    /// S-21 的宽度范围与栏匠同一口径（0~100，默认 50）。
    #[test]
    fn region_width_uses_shared_range() {
        let m = SettingKey::S21.meta();
        assert_eq!((m.min, m.max), (0, 100));
        let mut c = Config::default();
        assert!(c.set(SettingKey::S21, 120));
        assert_eq!(c.get(SettingKey::S21), 100);
        assert!(c.set(SettingKey::S21, 0));
        assert_eq!(c.get(SettingKey::S21), 0);
    }

    /// 新增的 S-62 追加在末尾：旧 50 项文件（含 S-61）的每一项都必须保持不变。
    #[test]
    fn legacy_50_item_file_keeps_every_old_value() {
        let mut c = Config::default();
        assert!(c.set(SettingKey::S16, 2400));
        assert!(c.set(SettingKey::S60, 70));
        assert!(c.set(SettingKey::S61, 2));
        let full = c.to_json();
        // 把 S-62 那一位删掉，模拟 C 组时的 50 项文件。
        let marker = "\"values\"";
        let key_at = full.find(marker).expect("values");
        let open =
            key_at + marker.len() + full[key_at + marker.len()..].find('[').expect("open") + 1;
        let close = open + full[open..].find(']').expect("close");
        let mut values: Vec<i64> = full[open..close]
            .split(',')
            .map(|t| t.trim().parse().expect("int"))
            .collect();
        values.truncate(SETTING_COUNT - 1);
        let legacy = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            values
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        let back = Config::from_json(&legacy).expect("50 项旧文件必须能读");
        assert_eq!(back.get(SettingKey::S16), 2400);
        assert_eq!(back.get(SettingKey::S60), 70);
        assert_eq!(back.get(SettingKey::S61), 2, "旧主题色必须原样保留");
        assert_eq!(back.get(SettingKey::S62), 0, "缺项取默认跟随系统");
    }

    /// 悬停透明度迁移：上一轮把它改成了 70%，这一轮迁回 50%。
    ///
    /// 系统原生其实分两种：悬停在未选中图标上 50%，悬停在已选中图标上 70%；
    /// 那 20 个百分点由载荷在运行时补，所以配置里存的"基础值"应该是 50%。
    #[test]
    fn hover_alpha_migrates_back_to_50_once() {
        fn build(c: &mut Config, cut: usize) -> String {
            let values: Vec<i64> = (0..SETTING_COUNT).map(|i| c.get(SettingKey::ALL[i])).collect();
            let head = &values[..cut];
            format!(
                "{{\"version\":1,\"values\":[{}]}}",
                head.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
            )
        }

        // 场景 1：很老的文件（连 S-81 标记都没有）。它会被 7.8 那条迁到 70，
        // 紧接着又被本轮这条覆盖成 50——最终落在 50%。
        // 默认值本来就是 50，这里不需要 set（改成本值会返回 false，那是"没变化"）。
        let mut c = Config::default();
        let legacy = build(&mut c, SettingKey::S81.index());
        let back = Config::from_json(&legacy).expect("旧文件必须能读");
        assert_eq!(back.get(SettingKey::S66), 50, "两个标记都缺时最终是 50%");

        // 场景 2：上一轮迁过（有 S-81、缺 S-83），文件里存的是 70% → 迁回 50%。
        // 截断位置按标记项下标算，不能用 SETTING_COUNT - 1：每加一个标记项数就变。
        let mut c = Config::default();
        assert!(c.set(SettingKey::S66, 70));
        let legacy = build(&mut c, SettingKey::S83.index());
        let back = Config::from_json(&legacy).expect("旧文件必须能读");
        assert_eq!(back.get(SettingKey::S66), 50, "70% 迁回系统原生基础值 50%");

        // 场景 3：迁完之后用户主动调回 70%，再次加载必须保持 70%。
        let mut saved: Vec<i64> =
            (0..SETTING_COUNT).map(|i| back.get(SettingKey::ALL[i])).collect();
        saved[SettingKey::S66.index()] = 70;
        let text = format!(
            "{{\"schema\":1,\"version\":1,\"values\":[{}]}}",
            saved.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let parsed = Config::from_json(&text).expect("迁移后的文件必须能读");
        assert_eq!(parsed.get(SettingKey::S66), 70, "写过标记后尊重用户的 70%");
    }

    /// 选中/通知透明度迁移：随影这两项一直是 0%（不可见），一次换成 50% / 70%。
    #[test]
    fn selected_and_attention_alpha_migrate_to_defaults_once() {
        // 迁移前的文件：截到 S-82 之前（没有标记），三项透明度都是 0。
        let mut c = Config::default();
        for k in [SettingKey::S77, SettingKey::S78, SettingKey::S79] {
            // `set` 返回"有没有变化"，默认本来就是 0 的项会返回 false，不能用它断言。
            let _ = c.set(k, 0);
        }
        let mut values: Vec<i64> = (0..SETTING_COUNT).map(|i| c.get(SettingKey::ALL[i])).collect();
        values.truncate(SettingKey::S82.index());
        let legacy = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            values.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );

        let back = Config::from_json(&legacy).expect("旧文件必须能读");
        assert_eq!(back.get(SettingKey::S77), 0, "默认态仍与系统一致（透明）");
        assert_eq!(back.get(SettingKey::S78), 50, "选中迁到系统原生 50%");
        assert_eq!(back.get(SettingKey::S79), 70, "通知迁到默认 70%");

        // 迁移后用户主动把通知调回 0，再次加载必须保持 0。
        let mut saved: Vec<i64> =
            (0..SETTING_COUNT).map(|i| back.get(SettingKey::ALL[i])).collect();
        saved[SettingKey::S79.index()] = 0;
        let text = format!(
            "{{\"schema\":1,\"version\":1,\"values\":[{}]}}",
            saved.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let parsed = Config::from_json(&text).expect("迁移后的文件必须能读");
        assert_eq!(parsed.get(SettingKey::S79), 0, "写过标记后尊重用户的 0%");
    }

    /// 图标区宽度迁移：老配置（缺 S-86）里的 50 迁到 33；写过标记后尊重用户选择。
    #[test]
    fn region_width_migrates_to_33_once() {
        // 迁移前的文件：截到 S-86 之前（没有标记），宽度存的是旧默认 50。
        let mut c = Config::default();
        assert!(c.set(SettingKey::S21, 50));
        let mut values: Vec<i64> =
            (0..SETTING_COUNT).map(|i| c.get(SettingKey::ALL[i])).collect();
        values.truncate(SettingKey::S86.index());
        let legacy = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            values.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let back = Config::from_json(&legacy).expect("旧文件必须能读");
        assert_eq!(back.get(SettingKey::S21), 33, "旧默认 50 迁到 33");

        // 用户手动调过的 30 不能被迁移覆盖（真机实测存在这种配置）。
        let mut c = Config::default();
        assert!(c.set(SettingKey::S21, 30));
        let mut own: Vec<i64> =
            (0..SETTING_COUNT).map(|i| c.get(SettingKey::ALL[i])).collect();
        own.truncate(SettingKey::S86.index());
        let legacy = format!(
            "{{\"version\":1,\"values\":[{}]}}",
            own.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let kept = Config::from_json(&legacy).expect("旧文件必须能读");
        assert_eq!(kept.get(SettingKey::S21), 30, "用户手动值 30 必须保留");

        // 迁完之后用户主动拖到 50，再次加载必须保持 50。
        let mut saved: Vec<i64> =
            (0..SETTING_COUNT).map(|i| back.get(SettingKey::ALL[i])).collect();
        saved[SettingKey::S21.index()] = 50;
        let text = format!(
            "{{\"schema\":1,\"version\":1,\"values\":[{}]}}",
            saved.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
        );
        let parsed = Config::from_json(&text).expect("迁移后的文件必须能读");
        assert_eq!(parsed.get(SettingKey::S21), 50, "写过标记后尊重用户的 50%");
    }

    #[test]
    fn save_to_then_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "shadebar-cfg-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("config.json");
        let mut c = Config::default();
        assert!(c.set(SettingKey::S61, 2));
        c.save_to(&path).expect("落盘");
        let text = std::fs::read_to_string(&path).expect("读回");
        let back = Config::from_json(&text).expect("解析");
        assert_eq!(back.get(SettingKey::S61), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
