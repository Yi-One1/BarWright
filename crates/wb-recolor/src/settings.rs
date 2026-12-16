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

use crate::{alpha_pct_to_u8, elem_mask, ItemColors, JudgeMode, PolicyCfg, RegionCfg, RuntimeCfg};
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
            Self::Enabled => "开启颜色自适应",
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
            Self::Enabled => "按任务栏背后壁纸的明暗，自动给文字、图标与指示条选深色或浅色。",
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

/// 数值槽位数（落盘数组里留给数值的那一段）。
///
/// 槽位**不随界面增删而变**：改槽位数等于把之后所有项的下标整体挪位，
/// 用户升级后会发现"我明明关了的开关自己开了"。所以"不显示某一项"只是
/// 不再画它，槽位照样留着。
pub const NUMBER_SLOTS: usize = 7;

const N_INTERVAL: usize = 0;
const N_THRESHOLD: usize = 1;
const N_EWMA: usize = 2;
const N_ALPHA: usize = 3;
const N_ANCHOR: usize = 4;
const N_WIDTH: usize = 5;
// 槽位 6 是旧「采样带偏移」（已删）。槽位保留、值恒 0，但代码里不再有名字引用。

/// 每个槽位的默认值。**下标即槽位**，顺序永远不动。
pub const NUMBER_DEFAULTS: [i64; NUMBER_SLOTS] = [
    500, // 采样间隔 ms
    550, // 亮度阈值 ‰（不显示，见下）
    300, // 平滑系数 ‰（不显示）
    45,  // 正常态指示条不透明度 %
    2,   // 图标区起点：0=左侧 1=居中 2=跟随系统（默认，2026-12-16）
    33,  // 图标区宽度 %（2026-12-08 用户指定，原 50）
    0,   // 旧「采样带偏移」，恒 0
];

/// 每个槽位的取值范围，读写都按它夹。隐藏项也要有范围——手工改坏的配置
/// 不该让界面显示一个拖不到的值。
pub const NUMBER_RANGES: [(i64, i64); NUMBER_SLOTS] = [
    (200, 5000),
    (0, 1000),
    (50, 1000),
    (0, 100),
    (0, 2),
    (0, 100),
    (0, 0),
];

/// 滑块的取值位置。
///
/// 绝大多数滑块存在 `numbers` 的固定槽位里；「图标背景 / 图标边框」的透明度是追加项，
/// 为了不让旧配置的下标整体漂移，单独放在各自字段（落盘在数组末尾）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberTarget {
    /// `numbers` 数组里的槽位。
    Slot(usize),
    /// 图标背景·悬停透明度（独立字段）。
    HoverAlpha,
    /// 图标背景·默认透明度（独立字段）。
    DefaultAlpha,
    /// 图标背景·选中透明度（独立字段）。
    SelectedAlpha,
    /// 图标背景·通知透明度（独立字段）。
    AttentionAlpha,
    /// 图标边框·悬停透明度（独立字段）。
    BorderHoverAlpha,
    /// 图标边框·选中透明度（独立字段）。
    BorderSelectedAlpha,
}

/// 一个滑块项。
#[derive(Debug, Clone, Copy)]
pub struct NumberSpec {
    /// 稳定键。
    pub key: &'static str,
    /// 标题。
    pub title: &'static str,
    /// 取值位置。
    pub target: NumberTarget,
    /// 显示后缀。
    pub unit: &'static str,
}

impl NumberSpec {
    /// 默认值。
    #[must_use]
    pub fn default_value(self) -> i64 {
        match self.target {
            NumberTarget::Slot(slot) => NUMBER_DEFAULTS[slot],
            NumberTarget::HoverAlpha => HOVER_ALPHA_DEFAULT,
            NumberTarget::SelectedAlpha => SELECTED_ALPHA_DEFAULT,
            NumberTarget::AttentionAlpha => ATTENTION_ALPHA_DEFAULT,
            NumberTarget::BorderHoverAlpha => BORDER_HOVER_ALPHA_DEFAULT,
            NumberTarget::BorderSelectedAlpha => BORDER_SELECTED_ALPHA_DEFAULT,
            // 默认态在系统里是完全透明的，取 0 才与原生一致。
            NumberTarget::DefaultAlpha => BG_ALPHA_DEFAULT,
        }
    }

    /// 取值范围（闭区间）。
    #[must_use]
    pub fn range(self) -> (i64, i64) {
        match self.target {
            NumberTarget::Slot(slot) => NUMBER_RANGES[slot],
            NumberTarget::HoverAlpha
            | NumberTarget::DefaultAlpha
            | NumberTarget::SelectedAlpha
            | NumberTarget::AttentionAlpha
            | NumberTarget::BorderHoverAlpha
            | NumberTarget::BorderSelectedAlpha => (0, 100),
        }
    }
}

/// 图标背景·悬停透明度的默认值（%）。
///
/// 系统原生的悬停底色**不是一个固定值**，而是看这个图标有没有被选中：
/// - 悬停在**未选中**的图标上：`0x80FFFFFF`，50%；
/// - 悬停在**已选中**（当前窗口）的图标上：`0xB3FFFFFF`，70%。
///
/// 所以这里存的是"基础值" 50%，载荷在"选中图标被悬停"时自动把 alpha 加 20 个百分点
/// （见 `crates/shadebar-inject/src/plates.rs` 的 `HOVER_ON_SELECTED_BOOST_PCT`）。用户把滑块调高时，
/// 那个 +20 仍然生效，封顶 100%。
///
/// 2026-12-07 第二次验收：v1.11 把两个态抄混了，把基础值直接写成 70%，实际上等于
/// "任何时候都按选中态渲染"。
pub const HOVER_ALPHA_DEFAULT: i64 = 50;

/// 图标背景·选中透明度的默认值（%）。
///
/// 实测 Windows 11 选中态画刷稳定值为 `0x80FFFFFF`，即 alpha 0x80 = 50%。
/// 选中图标被悬停时，系统会换成悬停底色 `0xB3FFFFFF`（70%）——那是**悬停态**的值，
/// 由载荷按"悬停优先 + alpha 加 20"处理，不参与这个默认值。
pub const SELECTED_ALPHA_DEFAULT: i64 = 50;

/// 图标边框·悬停透明度的默认值（%）。
///
/// 与图标背景·悬停的基础值一致（50%）。悬停在已选中图标上时，载荷同样给边框
/// alpha 加 20 个百分点（与背景一致，封顶 100%）。
pub const BORDER_HOVER_ALPHA_DEFAULT: i64 = 50;

/// 图标边框·选中透明度的默认值（%）。
///
/// 与图标背景·选中的默认值一致（50%）。
pub const BORDER_SELECTED_ALPHA_DEFAULT: i64 = 50;

/// 图标背景·通知透明度的默认值（%）。
///
/// 系统通知静态底色实测是 `0xFFE9AFAA`（不透明），但那个 alpha 是**闪烁动画的峰值**；
/// 底色本身常驻会太抢眼，所以产品默认取 70%（比悬停基础值 50% 高 20 个百分点，
/// 通知仍然更醒目），闪烁仍由动画层负责。
/// 2026-12-07 按用户要求从 100% 改为 70%。
pub const ATTENTION_ALPHA_DEFAULT: i64 = 70;

/// 图标背景·默认透明度的默认值（%）。
///
/// 系统默认态完全透明，取 0 表示"与系统一致"；用户想要常亮背景时自行调高。
pub const BG_ALPHA_DEFAULT: i64 = 0;

/// 界面上真正显示的滑块。
///
/// 采样间隔留下：它对应一个用户能理解的问题——"多久看一次壁纸"。
/// 亮度阈值与平滑系数是判定内部的调参旋钮：栏匠不显示，随影显示。
/// 两项都放在这里，`set_number` / 序列化因此自动认得它们；
/// 显示与否由产品侧的清单决定（同一份设置契约，两种界面）。
///
/// 六个不透明度项分别点明作用对象：`default_alpha` / `hover_alpha` /
/// `selected_alpha` / `attention_alpha` 作用于对应状态的图标背景，
/// `border_hover_alpha` / `border_selected_alpha` 作用于图标边框。
/// 它们在界面上不单独成行，而是挂在各自配色行里（见 [`COLOR_PAIRS`] 的 `alpha`）。
pub const SLIDER_FIELDS: [NumberSpec; 11] = [
    NumberSpec {
        key: "color.interval",
        title: "采样间隔",
        target: NumberTarget::Slot(N_INTERVAL),
        unit: "s",
    },
    NumberSpec {
        key: "color.threshold",
        title: "亮度阈值",
        target: NumberTarget::Slot(N_THRESHOLD),
        unit: "‰",
    },
    NumberSpec {
        key: "color.smoothing",
        title: "平滑系数",
        target: NumberTarget::Slot(N_EWMA),
        unit: "‰",
    },
    NumberSpec {
        key: "color.bg-default-alpha",
        title: "图标背景·默认透明度",
        target: NumberTarget::DefaultAlpha,
        unit: "%",
    },
    NumberSpec {
        key: "color.bg-hover-alpha",
        title: "图标背景·悬停透明度",
        target: NumberTarget::HoverAlpha,
        unit: "%",
    },
    NumberSpec {
        key: "color.bg-selected-alpha",
        title: "图标背景·选中透明度",
        target: NumberTarget::SelectedAlpha,
        unit: "%",
    },
    NumberSpec {
        key: "color.bg-attention-alpha",
        title: "图标背景·通知透明度",
        target: NumberTarget::AttentionAlpha,
        unit: "%",
    },
    NumberSpec {
        key: "color.border-hover-alpha",
        title: "图标边框·悬停透明度",
        target: NumberTarget::BorderHoverAlpha,
        unit: "%",
    },
    NumberSpec {
        key: "color.border-selected-alpha",
        title: "图标边框·选中透明度",
        target: NumberTarget::BorderSelectedAlpha,
        unit: "%",
    },
    NumberSpec {
        key: "color.alpha",
        title: "正常态指示条不透明度",
        target: NumberTarget::Slot(N_ALPHA),
        unit: "%",
    },
    NumberSpec {
        key: "color.region-width",
        title: "图标区宽度",
        target: NumberTarget::Slot(N_WIDTH),
        unit: "%",
    },
];

/// 分项色的个数。
pub const COLOR_COUNT: usize = COLOR_FIELDS.len();

/// 分项色：`(稳定键, 标题)`，顺序即落盘下标。
///
/// 白/黑是默认端色：暗背景上用近白、亮背景上用近黑，与系统 Fluent 观感一致。
/// 标题只写元素名——"暗底 / 亮底"由并排两格的角标给出，不必挤进标题。
///
/// **新增项一律追加在末尾**：这里的前 8 项已经被旧配置文件写下标锁死。
/// 8/9 是「图标背景·悬停」，10~19 是后补的四态背景与图标边框（见 [`COLOR_PAIRS`]）。
pub const COLOR_FIELDS: [(&str, &str); 20] = [
    ("color.normal-on-dark", "正常态指示条"),
    ("color.normal-on-light", "正常态指示条"),
    ("color.selected-on-dark", "选中态指示条"),
    ("color.selected-on-light", "选中态指示条"),
    ("color.tray-on-dark", "托盘图标"),
    ("color.tray-on-light", "托盘图标"),
    ("color.clock-on-dark", "时间日期"),
    ("color.clock-on-light", "时间日期"),
    ("color.bg-hover-on-dark", "图标背景·悬停"),
    ("color.bg-hover-on-light", "图标背景·悬停"),
    ("color.bg-default-on-dark", "图标背景·默认"),
    ("color.bg-default-on-light", "图标背景·默认"),
    ("color.bg-selected-on-dark", "图标背景·选中"),
    ("color.bg-selected-on-light", "图标背景·选中"),
    ("color.bg-attention-on-dark", "图标背景·通知"),
    ("color.bg-attention-on-light", "图标背景·通知"),
    ("color.border-hover-on-dark", "图标边框 · 悬停"),
    ("color.border-hover-on-light", "图标边框 · 悬停"),
    ("color.border-selected-on-dark", "图标边框 · 选中"),
    ("color.border-selected-on-light", "图标边框 · 选中"),
];

/// 界面上的一行两格：`(行 ID, 行标题, 暗底下标, 亮底下标, 透明度键)`。
///
/// 行序即界面顺序（用户指定）：四种图标背景 → 图标边框 → 其余元素。
/// 四种背景与两种边框都带透明度键，它们渲染为同一行里的滑块，紧贴暗底色块左侧。
pub const COLOR_PAIRS: [(&str, &str, usize, usize, Option<&str>); 10] = [
    (
        "bg-default",
        "图标背景·默认",
        10,
        11,
        Some("color.bg-default-alpha"),
    ),
    (
        "bg-hover",
        "图标背景·悬停",
        8,
        9,
        Some("color.bg-hover-alpha"),
    ),
    (
        "bg-selected",
        "图标背景·选中",
        12,
        13,
        Some("color.bg-selected-alpha"),
    ),
    (
        "bg-attention",
        "图标背景·通知",
        14,
        15,
        Some("color.bg-attention-alpha"),
    ),
    (
        "border-hover",
        "图标边框 · 悬停",
        16,
        17,
        Some("color.border-hover-alpha"),
    ),
    (
        "border-selected",
        "图标边框 · 选中",
        18,
        19,
        Some("color.border-selected-alpha"),
    ),
    ("normal", "正常态指示条", 0, 1, Some("color.alpha")),
    ("selected", "选中态指示条", 2, 3, None),
    ("tray", "托盘图标", 4, 5, None),
    ("clock", "时间日期", 6, 7, None),
];

/// 下拉项：`(稳定键, 标题)`。
///
/// 「强制配色方向」已删除（用户确认无意义）：它的落盘槽位仍然保留，
/// 但不再出现在界面上，值一律忽略（见 [`ColorSettings::from_values`]）。
pub const CHOICE_FIELDS: [(&str, &str); 2] = [
    ("color.mode", "判定粒度"),
    ("color.region-anchor", "图标区起点"),
];

const MODE_OPTIONS: [(&str, &str); 2] = [("per-region", "分区独立"), ("global", "全任务栏统一")];

// 「跟随系统」是四个字（分段控件文案上限 4 字），放在第一项并作为默认；
// 完整解释由装配点写进行说明（`with_hint`）。
const ANCHOR_OPTIONS: [(&str, &str); 3] = [
    ("follow", "跟随系统"),
    ("left", "左侧"),
    ("center", "居中"),
];

/// 取某个键的人读标题（数值 / 颜色 / 下拉）。日志与报错都用它，未知键返回 `None`。
#[must_use]
pub fn field_title(key: &str) -> Option<&'static str> {
    SLIDER_FIELDS
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.title)
        .or_else(|| COLOR_FIELDS.iter().find(|f| f.0 == key).map(|f| f.1))
        .or_else(|| CHOICE_FIELDS.iter().find(|f| f.0 == key).map(|f| f.1))
}

/// 取某个下拉键的可选项。未知键返回 `None`。
#[must_use]
pub fn choice_options(key: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match key {
        "color.mode" => Some(&MODE_OPTIONS),
        "color.region-anchor" => Some(&ANCHOR_OPTIONS),
        _ => None,
    }
}

/// 某个下拉键当前选中的值。
#[must_use]
pub fn choice_value(settings: &ColorSettings, key: &str) -> Option<&'static str> {
    match key {
        "color.mode" => Some(if settings.mode == 1 {
            "global"
        } else {
            "per-region"
        }),
        "color.region-anchor" => Some(match settings.numbers[N_ANCHOR] {
            0 => "left",
            1 => "center",
            _ => "follow",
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
    /// 数值槽位，含义见 [`NUMBER_DEFAULTS`]。
    numbers: [i64; NUMBER_SLOTS],
    /// 判定粒度：0 分区独立 / 1 全任务栏统一。
    mode: i64,
    /// 二十个分项色（`0xAARRGGBB`），顺序见 [`COLOR_FIELDS`]。
    colors: [u32; COLOR_COUNT],
    /// 图标背景·悬停透明度（0–100%）。追加项，落盘在颜色之后。
    hover_alpha: i64,
    /// 图标背景·默认透明度（0–100%）。
    default_alpha: i64,
    /// 图标背景·选中透明度（0–100%）。
    selected_alpha: i64,
    /// 图标背景·通知透明度（0–100%）。
    attention_alpha: i64,
    /// 图标边框·悬停透明度（0–100%）。
    border_hover_alpha: i64,
    /// 图标边框·选中透明度（0–100%）。
    border_selected_alpha: i64,
    /// 图标边框总开关（默认关，复用系统 1px 边框槽位）。
    border_on: bool,
    /// 图标背景总开关（默认开）：关闭时四种背景全部停用。
    bg_on: bool,
    /// schema 2 一次性迁移标记：图标区起点旧默认「左侧」已迁到「跟随系统」。
    /// 只为落盘区分"旧配置没写过"与"用户主动选回左侧"，界面不显示。
    anchor_follow_migrated: bool,
}

impl Default for ColorSettings {
    fn default() -> Self {
        let mut s = Self {
            bits: 0,
            numbers: NUMBER_DEFAULTS,
            mode: 0,
            colors: ColorSettings::default_colors(),
            hover_alpha: HOVER_ALPHA_DEFAULT,
            default_alpha: BG_ALPHA_DEFAULT,
            selected_alpha: SELECTED_ALPHA_DEFAULT,
            attention_alpha: ATTENTION_ALPHA_DEFAULT,
            border_hover_alpha: BORDER_HOVER_ALPHA_DEFAULT,
            border_selected_alpha: BORDER_SELECTED_ALPHA_DEFAULT,
            border_on: false,
            bg_on: true,
            anchor_follow_migrated: true,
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

    /// 落盘数组总长度（布尔 + 数值槽位 + 两个下拉槽 + 二十个颜色 +
    /// 四个背景透明度 + 两个边框透明度 + 边框开关 + 背景总开关）。
    ///
    /// 第二个下拉槽是已删除的「强制配色方向」：**位置保留、值恒写 0 并忽略**，
    /// 否则它之后的所有项都会整体挪位，用户升级后设置会错乱。
    /// 六个透明度与两个总开关排在最后，老配置读不到时取默认。
    pub const TOTAL_COUNT: usize = Self::COUNT + NUMBER_SLOTS + 2 + COLOR_COUNT + 8;

    /// 8 个分项色时代的落盘长度。
    ///
    /// 产品的配置文件里，着色块后面还有主题色等项。新增颜色若直接写进这个块，
    /// 旧文件后面的项会整体错位。所以**产品持久化仍按旧宽度写前 8 个颜色**，
    /// 新增的 2 个颜色追加到整个配置数组末尾（见栏匠的 `Settings`）。
    pub const LEGACY_TOTAL_COUNT: usize = Self::COUNT + NUMBER_SLOTS + 2 + 8;

    /// 二十个分项色的默认值：暗底用近白、亮底用近黑。
    ///
    /// 四态背景与图标边框只取 RGB，透明度另由各自滑块控制
    /// （默认 0%、悬停 50%、选中 50%、通知 70%；悬停与选中对齐系统实测，悬停在已选中
    /// 图标上由载荷 +20，通知取 70% 见常量注释）。
    const fn default_colors() -> [u32; COLOR_COUNT] {
        const LIGHT: u32 = 0xFFFF_FFFF;
        const DARK: u32 = 0xFF00_0000;
        [
            LIGHT, DARK, // 状态条
            LIGHT, DARK, // 选中条
            LIGHT, DARK, // 托盘
            LIGHT, DARK, // 时钟日期
            LIGHT, DARK, // 图标背景·悬停
            LIGHT, DARK, // 图标背景·默认
            LIGHT, DARK, // 图标背景·选中
            LIGHT, DARK, // 图标背景·通知
            LIGHT, DARK, // 图标边框 · 悬停
            LIGHT, DARK, // 图标边框 · 选中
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
        for (slot, (lo, hi)) in NUMBER_RANGES.iter().enumerate() {
            if let Some(v) = values.get(ColorSettings::COUNT + slot) {
                out.numbers[slot] = (*v).clamp(*lo, *hi);
            }
        }
        let base = ColorSettings::COUNT + NUMBER_SLOTS;
        if let Some(v) = values.get(base) {
            out.mode = i64::from(*v != 0);
        }
        // base + 1 是已删除的「强制配色方向」槽位：读出来也不采用——旧配置里
        // 用户选过「一律深色/浅色」，升级后必须自动退回自适应，不能继续强制。
        for i in 0..COLOR_COUNT {
            if let Some(v) = values.get(base + 2 + i) {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let argb = *v as u32;
                out.colors[i] = argb;
            }
        }
        // 六个透明度与两个总开关排在数组末尾：旧配置读不到就保持默认。
        let alpha_base = base + 2 + COLOR_COUNT;
        if let Some(v) = values.get(alpha_base) {
            out.hover_alpha = (*v).clamp(0, 100);
        }
        if let Some(v) = values.get(alpha_base + 1) {
            out.default_alpha = (*v).clamp(0, 100);
        }
        if let Some(v) = values.get(alpha_base + 2) {
            out.selected_alpha = (*v).clamp(0, 100);
        }
        if let Some(v) = values.get(alpha_base + 3) {
            out.attention_alpha = (*v).clamp(0, 100);
        }
        if let Some(v) = values.get(alpha_base + 4) {
            out.border_on = *v != 0;
        }
        if let Some(v) = values.get(alpha_base + 5) {
            out.bg_on = *v != 0;
        }
        if let Some(v) = values.get(alpha_base + 6) {
            out.border_hover_alpha = (*v).clamp(0, 100);
        }
        if let Some(v) = values.get(alpha_base + 7) {
            out.border_selected_alpha = (*v).clamp(0, 100);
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
        // 已删除的「强制配色方向」槽位：保留位置，恒写 0。
        out.push(0);
        out.extend(self.colors.iter().map(|c| i64::from(*c)));
        out.push(self.hover_alpha);
        out.push(self.default_alpha);
        out.push(self.selected_alpha);
        out.push(self.attention_alpha);
        out.push(i64::from(self.border_on));
        out.push(i64::from(self.bg_on));
        out.push(self.border_hover_alpha);
        out.push(self.border_selected_alpha);
        debug_assert_eq!(out.len(), ColorSettings::TOTAL_COUNT);
        out
    }

    /// 一个滑块的当前值（只认界面上显示的滑块）。
    #[must_use]
    pub fn number(&self, key: &str) -> Option<i64> {
        SLIDER_FIELDS
            .iter()
            .find(|f| f.key == key)
            .map(|f| match f.target {
                NumberTarget::Slot(slot) => self.numbers[slot],
                NumberTarget::HoverAlpha => self.hover_alpha,
                NumberTarget::DefaultAlpha => self.default_alpha,
                NumberTarget::SelectedAlpha => self.selected_alpha,
                NumberTarget::AttentionAlpha => self.attention_alpha,
                NumberTarget::BorderHoverAlpha => self.border_hover_alpha,
                NumberTarget::BorderSelectedAlpha => self.border_selected_alpha,
            })
    }

    /// 写一个滑块，**自动夹进声明的范围**；返回"值是否真的变了"。
    ///
    /// 未知键返回 `None`（与"值没变"区分开：前者是调用方的错，后者是正常情况）。
    pub fn set_number(&mut self, key: &str, value: i64) -> Option<bool> {
        let spec = *SLIDER_FIELDS.iter().find(|f| f.key == key)?;
        let (lo, hi) = spec.range();
        let next = value.clamp(lo, hi);
        let changed = match spec.target {
            NumberTarget::Slot(slot) => {
                let changed = self.numbers[slot] != next;
                self.numbers[slot] = next;
                changed
            }
            NumberTarget::HoverAlpha => {
                let changed = self.hover_alpha != next;
                self.hover_alpha = next;
                changed
            }
            NumberTarget::DefaultAlpha => {
                let changed = self.default_alpha != next;
                self.default_alpha = next;
                changed
            }
            NumberTarget::SelectedAlpha => {
                let changed = self.selected_alpha != next;
                self.selected_alpha = next;
                changed
            }
            NumberTarget::AttentionAlpha => {
                let changed = self.attention_alpha != next;
                self.attention_alpha = next;
                changed
            }
            NumberTarget::BorderHoverAlpha => {
                let changed = self.border_hover_alpha != next;
                self.border_hover_alpha = next;
                changed
            }
            NumberTarget::BorderSelectedAlpha => {
                let changed = self.border_selected_alpha != next;
                self.border_selected_alpha = next;
                changed
            }
        };
        Some(changed)
    }

    /// 图标边框总开关。
    #[must_use]
    pub const fn border_on(self) -> bool {
        self.border_on
    }

    /// 写图标边框总开关，返回"值是否真的变了"。
    pub fn set_border_on(&mut self, on: bool) -> bool {
        let changed = self.border_on != on;
        self.border_on = on;
        changed
    }

    /// 图标背景总开关：关闭时四种背景全部停用。
    #[must_use]
    pub const fn bg_on(self) -> bool {
        self.bg_on
    }

    /// 写图标背景总开关，返回"值是否真的变了"。
    pub fn set_bg_on(&mut self, on: bool) -> bool {
        let changed = self.bg_on != on;
        self.bg_on = on;
        changed
    }

    /// 一个分项色的当前值。
    #[must_use]
    pub fn color(&self, key: &str) -> Option<u32> {
        COLOR_FIELDS
            .iter()
            .position(|f| f.0 == key)
            .map(|i| self.colors[i])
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
        // 两个下拉各有自己的存放位置：判定粒度在独立字段，图标区起点借用数值槽位。
        let changed = match key {
            "color.mode" => {
                let next = i64::from(value == "global");
                let changed = self.mode != next;
                self.mode = next;
                changed
            }
            "color.region-anchor" => {
                let next = match value {
                    "left" => 0,
                    "center" => 1,
                    _ => 2,
                };
                let changed = self.numbers[N_ANCHOR] != next;
                self.numbers[N_ANCHOR] = next;
                changed
            }
            _ => return None,
        };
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
        // 掩码只由「判定区域」决定：单个元素的开关已经不在界面上（用户要求
        // 统一由总开关控制），它们仍按"开"参与换算。关掉某个区时，该区里的
        // 元素一起停用——这才是"这个区不参与判定"该有的表现。
        let mut mask = 0u32;
        if self.get(ColorSwitch::RegionClock) {
            mask |= elem_mask::TIME | elem_mask::DATE;
        }
        if self.get(ColorSwitch::RegionTray) {
            mask |= elem_mask::TRAY;
        }
        if self.get(ColorSwitch::RegionIcons) {
            // 指示条、图标四态背景与图标边框都属于图标区：关掉时一起停用。
            mask |= elem_mask::INDICATOR | elem_mask::HOVER | elem_mask::BORDER;
        }
        let policy = PolicyCfg {
            // 阈值与平滑系数不再显示，但仍在换算链上：用户看不到不等于可以不传。
            threshold: permille(self.numbers[N_THRESHOLD]),
            ewma_alpha: permille(self.numbers[N_EWMA]).clamp(0.05, 1.0),
            normal_alpha: alpha_pct_to_u8(self.numbers[N_ALPHA]),
            hover_alpha: alpha_pct_to_u8(self.hover_alpha),
            default_alpha: alpha_pct_to_u8(self.default_alpha),
            selected_alpha: alpha_pct_to_u8(self.selected_alpha),
            attention_alpha: alpha_pct_to_u8(self.attention_alpha),
            border_hover_alpha: alpha_pct_to_u8(self.border_hover_alpha),
            border_selected_alpha: alpha_pct_to_u8(self.border_selected_alpha),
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
            hover_on_dark: argb_to_rgba(self.colors[8]),
            hover_on_light: argb_to_rgba(self.colors[9]),
            default_bg_on_dark: argb_to_rgba(self.colors[10]),
            default_bg_on_light: argb_to_rgba(self.colors[11]),
            selected_bg_on_dark: argb_to_rgba(self.colors[12]),
            selected_bg_on_light: argb_to_rgba(self.colors[13]),
            attention_on_dark: argb_to_rgba(self.colors[14]),
            attention_on_light: argb_to_rgba(self.colors[15]),
            border_hover_on_dark: argb_to_rgba(self.colors[16]),
            border_hover_on_light: argb_to_rgba(self.colors[17]),
            border_selected_on_dark: argb_to_rgba(self.colors[18]),
            border_selected_on_light: argb_to_rgba(self.colors[19]),
        };
        let region = RegionCfg {
            icons_anchor: match self.numbers[N_ANCHOR] {
                0 => crate::IconsAnchor::Left,
                1 => crate::IconsAnchor::Center,
                _ => crate::IconsAnchor::Follow,
            },
            icons_width_pct: u8::try_from(self.numbers[N_WIDTH].clamp(0, 100)).unwrap_or(33),
        };
        RuntimeCfg {
            enabled: self.get(ColorSwitch::Enabled),
            // 不再有「持续跟随壁纸」开关：颜色自适应的意思就是一直跟。
            // 槽位仍留着（ColorSwitch::Follow），读到的值一律忽略。
            follow: true,
            interval_ms: u32::try_from(self.numbers[N_INTERVAL]).unwrap_or(500),
            mode: if self.mode == 1 {
                JudgeMode::Global
            } else {
                JudgeMode::PerRegion
            },
            policy,
            items,
            region,
            mask,
            border_on: self.border_on,
            bg_on: self.bg_on,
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

// ---------------------------------------------------------------------------
// schema 2：结构化序列化（一份实现，两个产品共用）
// ---------------------------------------------------------------------------
//
// 字段名 = 稳定键去掉 `color.` 前缀；遍历 `ColorSwitch::ALL` / `SLIDER_FIELDS`
// / `COLOR_FIELDS` 生成，新增设置项时序列化自动跟上，不需要再维护一张表。
// 落盘形态是平铺对象，示例：
//
// ```json
// "color": { "enabled": true, "interval": 1000, "mode": "per-region",
//            "normal-on-dark": "#FFFFFFFF", "border-on": false, ... }
// ```

use serde::ser::SerializeMap as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 两个下拉的字段名（完整键见 [`CHOICE_FIELDS`]）。
const ANCHOR_FIELD: &str = "region-anchor";
const MODE_FIELD: &str = "mode";
/// 图标区起点的一次性迁移标记字段（schema 2，隐藏，不是界面设置）。
const ANCHOR_MIGRATED_FIELD: &str = "region-anchor-follow-migrated";

/// 稳定键 → 配置字段名（去掉 `color.` 前缀）。
fn short_key(key: &str) -> &str {
    key.strip_prefix("color.").unwrap_or(key)
}

/// `#AARRGGBB` / `#RRGGBB` → `0xAARRGGBB`；无法解析返回 `None`。
fn parse_argb(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(0xFF00_0000 | value),
        8 => Some(value),
        _ => None,
    }
}

impl Serialize for ColorSettings {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for switch in ColorSwitch::ALL {
            map.serialize_entry(short_key(switch.key()), &self.get(switch))?;
        }
        for spec in SLIDER_FIELDS {
            let value = match spec.target {
                NumberTarget::Slot(slot) => self.numbers[slot],
                NumberTarget::HoverAlpha => self.hover_alpha,
                NumberTarget::DefaultAlpha => self.default_alpha,
                NumberTarget::SelectedAlpha => self.selected_alpha,
                NumberTarget::AttentionAlpha => self.attention_alpha,
                NumberTarget::BorderHoverAlpha => self.border_hover_alpha,
                NumberTarget::BorderSelectedAlpha => self.border_selected_alpha,
            };
            map.serialize_entry(short_key(spec.key), &value)?;
        }
        map.serialize_entry(
            ANCHOR_FIELD,
            match self.numbers[N_ANCHOR] {
                0 => "left",
                1 => "center",
                _ => "follow",
            },
        )?;
        map.serialize_entry(
            MODE_FIELD,
            if self.mode == 1 { "global" } else { "per-region" },
        )?;
        for (index, (key, _)) in COLOR_FIELDS.iter().enumerate() {
            map.serialize_entry(short_key(key), &format!("#{:08X}", self.colors[index]))?;
        }
        map.serialize_entry("border-on", &self.border_on)?;
        map.serialize_entry("bg-on", &self.bg_on)?;
        map.serialize_entry(ANCHOR_MIGRATED_FIELD, &self.anchor_follow_migrated)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for ColorSettings {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // 宽松读取：未知字段忽略、类型不对的字段跳过（保持默认），
        // 手工改坏的单个值不该让整份配置作废。
        let raw = std::collections::BTreeMap::<String, serde_json::Value>::deserialize(deserializer)?;
        let mut out = Self::default();
        let mut anchor_marker_present = false;
        for (field, value) in &raw {
            let full = format!("color.{field}");
            if let Some(switch) = ColorSwitch::from_key(&full) {
                if let Some(on) = value.as_bool() {
                    out.set(switch, on);
                }
                continue;
            }
            if let Some(number) = value.as_i64() {
                let _ = out.set_number(&full, number);
                continue;
            }
            if let Some(text) = value.as_str() {
                if field == MODE_FIELD || field == ANCHOR_FIELD {
                    let _ = out.set_choice(&full, text);
                } else if let Some(argb) = parse_argb(text) {
                    let _ = out.set_color(&full, argb);
                }
                continue;
            }
            if let Some(on) = value.as_bool() {
                match field.as_str() {
                    "border-on" => {
                        out.set_border_on(on);
                    }
                    "bg-on" => {
                        out.set_bg_on(on);
                    }
                    ANCHOR_MIGRATED_FIELD => {
                        out.anchor_follow_migrated = on;
                        anchor_marker_present = true;
                    }
                    _ => {}
                }
            }
        }
        // 1.16.0 及更早的 schema 2 配置没有迁移标记：旧默认「左侧」一次性迁到
        // 新默认「跟随系统」，「居中」保留；之后用户主动选回「左侧」会带着标记落盘，
        // 不再被覆盖（真正的一次性，不靠每次启动猜）。
        if !anchor_marker_present {
            if out.numbers[N_ANCHOR] == 0 {
                out.numbers[N_ANCHOR] = 2;
            }
            out.anchor_follow_migrated = true;
        }
        Ok(out)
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
                assert!(
                    !switch.hint().is_empty()
                        || matches!(
                            switch,
                            ColorSwitch::Time
                                | ColorSwitch::Date
                                | ColorSwitch::Tray
                                | ColorSwitch::Indicator
                        )
                );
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

    /// 掩码只由「判定区域」决定。
    ///
    /// 单个元素的开关已经从界面上去掉（用户要求统一由总开关控制），
    /// 所以它们不再参与与运算——这正是这条测试要锁的行为变化：
    /// 关掉 `color.indicator` 不再影响掩码。
    #[test]
    fn mask_follows_regions_only() {
        let s = ColorSettings::default();
        assert_eq!(s.to_runtime_cfg().mask, elem_mask::ALL);

        // 关时钟区：时间与日期一起关，托盘与指示条不受影响
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::RegionClock, false);
        let m = s.to_runtime_cfg().mask;
        assert_eq!(m & elem_mask::TIME, 0, "时钟区关掉后时间不得下发");
        assert_eq!(m & elem_mask::DATE, 0, "日期与时间同区，必须一起关");
        assert_eq!(m & elem_mask::TRAY, elem_mask::TRAY);
        assert_eq!(m & elem_mask::INDICATOR, elem_mask::INDICATOR);
        assert_eq!(m & elem_mask::HOVER, elem_mask::HOVER, "悬停背景属于图标区");
        assert_eq!(
            m & elem_mask::BORDER,
            elem_mask::BORDER,
            "图标边框属于图标区"
        );

        // 分区关 → 该区元素不下发
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::RegionIcons, false);
        assert_eq!(s.to_runtime_cfg().mask & elem_mask::INDICATOR, 0);
        assert_eq!(
            s.to_runtime_cfg().mask & elem_mask::HOVER,
            0,
            "图标区关掉后悬停背景也不得下发"
        );
        assert_eq!(
            s.to_runtime_cfg().mask & elem_mask::BORDER,
            0,
            "图标区关掉后图标边框也不得下发"
        );

        // 元素开关（旧配置里可能还是 0）不再参与：掩码照样有指示条。
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Indicator, false);
        assert_eq!(
            s.to_runtime_cfg().mask & elem_mask::INDICATOR,
            elem_mask::INDICATOR,
            "元素开关已不在界面上，不得再影响掩码"
        );
    }

    /// 全部项都能往返：布尔 + 数值 + 两个下拉 + 十个颜色。
    ///
    /// 往返失败意味着升级后用户的设置会漂移，所以这条必须锁死。
    #[test]
    fn all_values_roundtrip() {
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Enabled, true);
        s.set_number("color.interval", 1200);
        s.set_number("color.alpha", 30);
        s.set_color("color.clock-on-dark", 0xFF11_2233);
        s.set_choice("color.mode", "global");
        s.set_choice("color.region-anchor", "center");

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

        assert_eq!(s.set_number("color.alpha", -1), Some(true));
        assert_eq!(s.number("color.alpha"), Some(0), "写入要夹到下限");

        // 值没变时返回 false（调用方据此跳过落盘）。
        assert_eq!(s.set_number("color.alpha", 0), Some(false));

        // 已从界面移除的两项现在只由产品决定显示与否，读写本身必须可用。
        assert_eq!(s.set_number("color.threshold", 700), Some(true));
        assert_eq!(s.number("color.threshold"), Some(700));
        assert_eq!(s.set_number("color.smoothing", 400), Some(true));
        assert_eq!(s.number("color.smoothing"), Some(400));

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

        assert_eq!(s.set_choice("color.region-anchor", "center"), Some(true));
        assert_eq!(choice_value(&s, "color.region-anchor"), Some("center"));
    }

    /// 图标区起点：默认「跟随系统」排第一；旧 schema 2 的 left 一次性迁移，
    /// center 保留，迁移后用户主动选回 left 会被落盘标记尊重。
    #[test]
    fn anchor_defaults_to_follow_and_old_left_migrates_once() {
        let s = ColorSettings::default();
        assert_eq!(choice_value(&s, "color.region-anchor"), Some("follow"));
        let labels: Vec<&str> = choice_options("color.region-anchor")
            .expect("选项表")
            .iter()
            .map(|(_, label)| *label)
            .collect();
        assert_eq!(labels, vec!["跟随系统", "左侧", "居中"]);
        assert_eq!(
            s.to_runtime_cfg().region.icons_anchor,
            crate::IconsAnchor::Follow
        );

        // 1.16.0 及更早的 schema 2 没有迁移标记：旧默认 left 一次迁到 follow。
        let old: ColorSettings =
            serde_json::from_str(r#"{"region-anchor":"left"}"#).expect("可读");
        assert_eq!(choice_value(&old, "color.region-anchor"), Some("follow"));

        // 旧配置里的显式 center 必须保留。
        let old_center: ColorSettings =
            serde_json::from_str(r#"{"region-anchor":"center"}"#).expect("可读");
        assert_eq!(choice_value(&old_center, "color.region-anchor"), Some("center"));

        // 迁移后用户主动选回 left：带标记落盘，再读回来仍是 left。
        let mut explicit = old;
        assert_eq!(explicit.set_choice("color.region-anchor", "left"), Some(true));
        let text = serde_json::to_string(&explicit).expect("序列化");
        assert!(
            text.contains("region-anchor-follow-migrated"),
            "迁移标记必须落盘：{text}"
        );
        let back: ColorSettings = serde_json::from_str(&text).expect("可读");
        assert_eq!(choice_value(&back, "color.region-anchor"), Some("left"));
        assert_eq!(back.to_runtime_cfg().region.icons_anchor, crate::IconsAnchor::Left);
        assert_eq!(back, explicit, "带标记往返不得漂移");
    }

    /// 数值、颜色、判定粒度都要真的传到运行时配置里。
    #[test]
    fn runtime_cfg_reflects_every_value_kind() {
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Enabled, true);
        s.set_number("color.interval", 1200);
        s.set_number("color.alpha", 50);
        s.set_number("color.region-width", 60);
        s.set_number("color.border-hover-alpha", 30);
        s.set_number("color.border-selected-alpha", 80);
        s.set_color("color.clock-on-dark", 0xFF11_2233);
        s.set_color("color.bg-hover-on-light", 0xFF44_5566);
        s.set_choice("color.mode", "global");
        s.set_choice("color.region-anchor", "center");

        let cfg = s.to_runtime_cfg();
        assert_eq!(cfg.interval_ms, 1200);
        assert_eq!(cfg.policy.normal_alpha, 127, "50% → 127");
        assert_eq!(cfg.policy.border_hover_alpha, alpha_pct_to_u8(30));
        assert_eq!(cfg.policy.border_selected_alpha, alpha_pct_to_u8(80));
        assert_eq!(cfg.mode, JudgeMode::Global);
        assert_eq!(cfg.region.icons_anchor, crate::IconsAnchor::Center);
        assert_eq!(cfg.region.icons_width_pct, 60);
        assert_eq!(
            cfg.items.clock_on_dark,
            Rgba {
                r: 0x11,
                g: 0x22,
                b: 0x33,
                a: 0xFF
            },
            "分项色要按 ARGB 拆到正确通道"
        );
        assert_eq!(
            cfg.items.hover_on_light,
            Rgba {
                r: 0x44,
                g: 0x55,
                b: 0x66,
                a: 0xFF
            },
            "新增的悬停背景色也要进运行时配置"
        );
    }

    /// 总开关原样传到引擎；「跟随」恒为 true（界面上已经没有这个开关）。
    #[test]
    fn enabled_maps_directly_and_follow_is_always_on() {
        let s = ColorSettings::default();
        assert!(!s.to_runtime_cfg().enabled, "默认关必须传到引擎");
        assert!(s.to_runtime_cfg().follow, "颜色自适应就是一直跟");

        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Enabled, true);
        // 旧配置里 Follow 可能是 0（用户当年关过）。现在它必须被忽略：
        // 留着"关"会导致壁纸换了颜色不更新，而界面上又找不到开关去打开。
        s.set(ColorSwitch::Follow, false);
        let cfg = s.to_runtime_cfg();
        assert!(cfg.enabled);
        assert!(cfg.follow, "旧的 Follow=0 不得让自适应停摆");
    }

    /// 已删除的「强制配色方向」：旧配置里的槽位值必须被忽略。
    #[test]
    fn legacy_force_slot_is_ignored() {
        let mut values = ColorSettings::default().to_values();
        let slot = ColorSettings::COUNT + NUMBER_SLOTS + 1; // 判定粒度之后那一格
        values[slot] = 2; // 旧配置：一律浅色
        let s = ColorSettings::from_values(&values);
        assert_eq!(s.to_values()[slot], 0, "该槽已废弃，回写必须恒为 0");
        assert_eq!(
            s.to_runtime_cfg(),
            ColorSettings::default().to_runtime_cfg(),
            "旧值不得再影响运行时策略"
        );
    }

    /// schema 2 往返必须覆盖每一类值：开关、显示滑块、隐藏滑块、两个下拉、
    /// 二十个颜色、六透明度、两个总开关。
    #[test]
    fn serde_roundtrip_covers_every_value_kind() {
        let mut s = ColorSettings::default();
        s.set(ColorSwitch::Enabled, true);
        s.set(ColorSwitch::RegionTray, false);
        s.set_number("color.interval", 1200);
        s.set_number("color.alpha", 30);
        s.set_number("color.region-width", 60);
        s.set_number("color.bg-attention-alpha", 80);
        s.numbers[N_THRESHOLD] = 620;
        s.numbers[N_EWMA] = 250;
        s.set_choice("color.mode", "global");
        s.set_choice("color.region-anchor", "center");
        s.set_color("color.clock-on-dark", 0xFF11_2233);
        s.set_color("color.normal-on-light", 0xFF44_5566);
        s.set_border_on(true);

        let text = serde_json::to_string(&s).expect("序列化必须成功");
        let back: ColorSettings = serde_json::from_str(&text).expect("反序列化必须成功");
        assert_eq!(back, s, "往返后设置漂移：{text}");
    }

    /// 缺字段按字段默认值处理，不把整份配置判坏。
    #[test]
    fn serde_missing_fields_use_defaults() {
        let s: ColorSettings =
            serde_json::from_str(r#"{"enabled":true}"#).expect("缺字段必须可读");
        assert!(s.get(ColorSwitch::Enabled));
        assert!(s.get(ColorSwitch::RegionClock), "缺项保持默认（开）");
        assert_eq!(s.number("color.interval"), Some(500));
    }

    /// 未知字段、类型不对的单值都跳过，其余照常读。
    #[test]
    fn serde_ignores_unknown_and_bad_values() {
        let s: ColorSettings = serde_json::from_str(
            r#"{"enabled":"yes","interval":"fast","future-field":123,"alpha":50}"#,
        )
        .expect("宽松读取必须成功");
        assert!(!s.get(ColorSwitch::Enabled), "类型不对时保持默认");
        assert_eq!(s.number("color.interval"), Some(500));
        assert_eq!(s.number("color.alpha"), Some(50), "合法项照常读");
    }

    /// 颜色接受 `#RRGGBB`（补不透明）与 `#AARRGGBB`。
    #[test]
    fn serde_accepts_both_hex_forms() {
        let s: ColorSettings = serde_json::from_str(
            r##"{"normal-on-dark":"#112233","normal-on-light":"#80112233"}"##,
        )
        .expect("颜色必须可读");
        assert_eq!(s.color("color.normal-on-dark"), Some(0xFF11_2233));
        assert_eq!(s.color("color.normal-on-light"), Some(0x8011_2233));
    }

    /// 配置字段名必须与稳定键一致：改名等于打断兼容，测试提前拦住。
    #[test]
    fn serde_field_names_match_stable_keys() {
        assert_eq!(
            format!("color.{MODE_FIELD}"),
            CHOICE_FIELDS[0].0,
            "mode 字段名与下拉键必须一致"
        );
        assert_eq!(
            format!("color.{ANCHOR_FIELD}"),
            CHOICE_FIELDS[1].0,
            "anchor 字段名与下拉键必须一致"
        );
        for spec in SLIDER_FIELDS {
            assert!(
                spec.key.starts_with("color."),
                "滑块键必须带 color. 前缀：{}",
                spec.key
            );
        }
    }
}
