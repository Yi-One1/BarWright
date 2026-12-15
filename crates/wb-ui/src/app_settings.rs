//! 两个产品共用的设置项：键名、选项、默认值与卡片布局。
//!
//! # 为什么放在窗口层
//!
//! 「通用」与「外观」两节的内容由两个产品**共用同一份定义**：用户要求"今后设置
//! 始终同步修改"。把选项表与行布局放在这里，任何一侧都不可能再单独改文案或默认值。
//! 产品侧只负责"这些值怎么落盘"（位置数组），不认识界面长什么样。
//!
//! # 落盘下标为什么不跟着展示顺序
//!
//! 强调色早先只有四档，落盘下标 0=橙、1=蓝、2=绿、3=紫。新增粉色**只能追加**到
//! 下标 4；如果把展示顺序（橙/粉/绿/蓝/紫）直接当落盘下标，老配置就会整体变义。
//! 因此：[`Accent`] 的声明顺序 = 落盘顺序，[`ACCENT_DISPLAY`] 才是下拉顺序。

use crate::field::{ChoiceOption, Field};
use crate::model::{Group, ItemId, Row, Toggle};

/// 「开机自启动」的稳定键。
pub const AUTOSTART_KEY: &str = "autostart";
/// 「启动时最小化」的稳定键。
pub const START_MINIMIZED_KEY: &str = "app.start-minimized";
/// 「关闭窗口时」的稳定键。
pub const CLOSE_ACTION_KEY: &str = "app.close-action";
/// 「左键单击托盘图标」的稳定键。
pub const TRAY_SINGLE_KEY: &str = "app.tray-single";
/// 「左键双击托盘图标」的稳定键。
pub const TRAY_DOUBLE_KEY: &str = "app.tray-double";
/// 「数据目录」的稳定键。
pub const DATA_DIR_KEY: &str = "app.data-dir";
/// 「主题」的稳定键。
pub const THEME_KEY: &str = "appearance.theme";
/// 「强调色」的稳定键。
pub const ACCENT_KEY: &str = "appearance.accent";

/// 默认开机自启动：开。
pub const DEFAULT_AUTOSTART: bool = true;
/// 默认启动时最小化：开。
pub const DEFAULT_START_MINIMIZED: bool = true;

/// 关闭窗口时的行为。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i64)]
pub enum CloseAction {
    /// 隐藏到托盘，进程继续跑。默认值。
    #[default]
    HideToTray = 0,
    /// 直接退出程序。
    Quit = 1,
}

impl CloseAction {
    /// 落盘值。
    #[must_use]
    pub const fn index(self) -> i64 {
        self as i64
    }

    /// 由落盘值还原；越界一律按默认（隐藏到托盘）。
    #[must_use]
    pub const fn from_index(value: i64) -> Self {
        if value == Self::Quit as i64 {
            Self::Quit
        } else {
            Self::HideToTray
        }
    }

    /// 界面/命令里用的稳定键。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::HideToTray => "hide",
            Self::Quit => "quit",
        }
    }

    /// 界面上的名字。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HideToTray => "隐藏到托盘",
            Self::Quit => "退出程序",
        }
    }

    /// 由稳定键反查。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "hide" => Some(Self::HideToTray),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

/// 托盘左键单击 / 双击各自的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i64)]
pub enum TrayAction {
    /// 无操作。默认值。
    #[default]
    None = 0,
    /// 打开软件界面（回到上次最小化到托盘时的界面）。
    Open = 1,
}

impl TrayAction {
    /// 落盘值。
    #[must_use]
    pub const fn index(self) -> i64 {
        self as i64
    }

    /// 由落盘值还原；越界按默认（无操作）。
    #[must_use]
    pub const fn from_index(value: i64) -> Self {
        if value == Self::Open as i64 {
            Self::Open
        } else {
            Self::None
        }
    }

    /// 稳定键。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Open => "open",
        }
    }

    /// 界面上的名字。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "无操作",
            Self::Open => "打开软件界面",
        }
    }

    /// 由稳定键反查。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "none" => Some(Self::None),
            "open" => Some(Self::Open),
            _ => None,
        }
    }
}

/// 窗口主题。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i64)]
pub enum ThemeChoice {
    /// 跟随系统。默认值。
    #[default]
    Follow = 0,
    /// 浅色模式。
    Light = 1,
    /// 深色模式。
    Dark = 2,
    /// 自定义（固定浅色底 + 用户选的强调色）。
    Custom = 3,
}

impl ThemeChoice {
    /// 落盘值。
    #[must_use]
    pub const fn index(self) -> i64 {
        self as i64
    }

    /// 由落盘值还原；越界按默认（跟随系统）。
    #[must_use]
    pub const fn from_index(value: i64) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::Dark,
            3 => Self::Custom,
            _ => Self::Follow,
        }
    }

    /// 稳定键。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Follow => "follow",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Custom => "custom",
        }
    }

    /// 界面上的名字。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Follow => "跟随系统",
            Self::Light => "浅色模式",
            Self::Dark => "深色模式",
            Self::Custom => "自定义",
        }
    }

    /// 由稳定键反查。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "follow" => Some(Self::Follow),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

/// 自定义主题的强调色。
///
/// **声明顺序就是落盘顺序**（0=橙、1=蓝、2=绿、3=紫、4=粉）。下拉顺序见
/// [`ACCENT_DISPLAY`]，两者不能混用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i64)]
pub enum Accent {
    /// 橙。默认值。
    #[default]
    Orange = 0,
    /// 蓝。
    Blue = 1,
    /// 绿。
    Green = 2,
    /// 紫。
    Purple = 3,
    /// 粉。
    Pink = 4,
}

impl Accent {
    /// 落盘值。
    #[must_use]
    pub const fn index(self) -> i64 {
        self as i64
    }

    /// 由落盘值还原；越界按默认（橙）。
    #[must_use]
    pub const fn from_index(value: i64) -> Self {
        match value {
            1 => Self::Blue,
            2 => Self::Green,
            3 => Self::Purple,
            4 => Self::Pink,
            _ => Self::Orange,
        }
    }

    /// 稳定键（也是样式表里的 `data-accent` 值）。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Orange => "orange",
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }

    /// 界面上的名字。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Orange => "橙",
            Self::Blue => "蓝",
            Self::Green => "绿",
            Self::Purple => "紫",
            Self::Pink => "粉",
        }
    }

    /// 由稳定键反查。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "orange" => Some(Self::Orange),
            "blue" => Some(Self::Blue),
            "green" => Some(Self::Green),
            "purple" => Some(Self::Purple),
            "pink" => Some(Self::Pink),
            _ => None,
        }
    }
}

/// 强调色下拉的**展示顺序**：橙、粉、绿、蓝、紫。
///
/// 与落盘顺序无关——老配置的下标不能因为换了个顺序就指向另一个颜色。
pub const ACCENT_DISPLAY: [Accent; 5] = [
    Accent::Orange,
    Accent::Pink,
    Accent::Green,
    Accent::Blue,
    Accent::Purple,
];

/// 默认强调色。
pub const DEFAULT_ACCENT: Accent = Accent::Orange;
/// 默认主题。
pub const DEFAULT_THEME: ThemeChoice = ThemeChoice::Follow;
/// 默认左键单击托盘图标：无操作。
pub const DEFAULT_TRAY_SINGLE: TrayAction = TrayAction::None;
/// 默认左键双击托盘图标：打开软件界面。
pub const DEFAULT_TRAY_DOUBLE: TrayAction = TrayAction::Open;

/// 由稳定键反查强调色的落盘下标。
#[must_use]
pub fn accent_index(key: &str) -> Option<i64> {
    Accent::from_key(key).map(Accent::index)
}

/// 由落盘下标取强调色键；越界返回默认色。
#[must_use]
pub fn accent_key(index: i64) -> &'static str {
    Accent::from_index(index).key()
}

/// 由稳定键反查主题的落盘下标。
#[must_use]
pub fn theme_index(key: &str) -> Option<i64> {
    ThemeChoice::from_key(key).map(ThemeChoice::index)
}

/// 由落盘下标取主题键；越界返回默认（跟随系统）。
#[must_use]
pub fn theme_key(index: i64) -> &'static str {
    ThemeChoice::from_index(index).key()
}

/// 由稳定键反查托盘动作的落盘下标。
#[must_use]
pub fn tray_action_index(key: &str) -> Option<i64> {
    TrayAction::from_key(key).map(TrayAction::index)
}

/// 由落盘下标取托盘动作键；越界返回默认（无操作）。
#[must_use]
pub fn tray_action_key(index: i64) -> &'static str {
    TrayAction::from_index(index).key()
}

/// 关窗行为的下拉选项。
#[must_use]
pub fn close_options() -> Vec<ChoiceOption> {
    [CloseAction::HideToTray, CloseAction::Quit]
        .into_iter()
        .map(|action| ChoiceOption::new(action.key(), action.label()))
        .collect()
}

/// 托盘左键动作的选项。
#[must_use]
pub fn tray_action_options() -> Vec<ChoiceOption> {
    [TrayAction::None, TrayAction::Open]
        .into_iter()
        .map(|action| ChoiceOption::new(action.key(), action.label()))
        .collect()
}

/// 主题的下拉选项。
#[must_use]
pub fn theme_options() -> Vec<ChoiceOption> {
    [
        ThemeChoice::Follow,
        ThemeChoice::Light,
        ThemeChoice::Dark,
        ThemeChoice::Custom,
    ]
    .into_iter()
    .map(|theme| ChoiceOption::new(theme.key(), theme.label()))
    .collect()
}

/// 强调色的下拉选项（展示顺序，不是落盘顺序）。
#[must_use]
pub fn accent_options() -> Vec<ChoiceOption> {
    ACCENT_DISPLAY
        .into_iter()
        .map(|accent| ChoiceOption::new(accent.key(), accent.label()))
        .collect()
}

/// 「通用」卡片需要的值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppValues {
    /// 开机自启动。
    pub autostart: bool,
    /// 启动时最小化。
    pub start_minimized: bool,
    /// 关闭窗口时。
    pub close_action: CloseAction,
    /// 左键单击托盘图标。
    pub tray_single: TrayAction,
    /// 左键双击托盘图标。
    pub tray_double: TrayAction,
    /// 当前数据目录（展示形态，通常以 `\` 结尾）。
    pub data_dir: String,
}

/// 构建「通用」卡片：启动、关闭与数据。
#[must_use]
pub fn app_group(values: &AppValues) -> Group {
    Group::new(
        "app-behaviour",
        "启动、关闭与数据",
        vec![
            Row::Toggle(
                Toggle::new(ItemId::new(AUTOSTART_KEY), "开机自启动", values.autostart)
                    .with_hint("登录 Windows 后自动启动并常驻托盘。"),
            ),
            Row::Toggle(
                Toggle::new(
                    ItemId::new(START_MINIMIZED_KEY),
                    "启动时最小化",
                    values.start_minimized,
                )
                .with_hint("只在开机自启动时生效：不显示窗口，只留托盘图标；手动打开软件仍会显示主界面。"),
            ),
            // 两项都只有 2 个短选项：分段控件比下拉少一次点击，也少一层遮挡。
            Row::Field(Field::segmented(
                ItemId::new(CLOSE_ACTION_KEY),
                "关闭窗口时",
                values.close_action.key(),
                close_options(),
            )),
            Row::Field(Field::segmented(
                ItemId::new(TRAY_SINGLE_KEY),
                "左键单击托盘图标",
                values.tray_single.key(),
                tray_action_options(),
            )),
            Row::Field(Field::segmented(
                ItemId::new(TRAY_DOUBLE_KEY),
                "左键双击托盘图标",
                values.tray_double.key(),
                tray_action_options(),
            )),
            Row::Field(
                Field::path(
                    ItemId::new(DATA_DIR_KEY),
                    "数据目录",
                    values.data_dir.clone(),
                )
                .with_hint("配置、日志与载荷都放在这里；更改时会把现有文件全部搬过去。"),
            ),
        ],
    )
}

/// 「外观」卡片需要的值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceValues {
    /// 主题。
    pub theme: ThemeChoice,
    /// 强调色（只在主题=自定义时生效）。
    pub accent: Accent,
}

/// 构建「外观」卡片：主题 + 强调色。
///
/// 主题用**磁贴**（四个带预览缩略图的按钮）而不是下拉：四档的差别是"长什么样"，
/// 只有画出来才看得出，纯文字的下拉要用户先在脑子里模拟一遍。
/// 强调色行**始终可见**，只有主题选到「自定义」时才可编辑——用户要能看见它
/// 的存在，才知道自定义里还能挑颜色。
#[must_use]
pub fn appearance_group(values: &AppearanceValues) -> Group {
    Group::new(
        "appearance-theme",
        "主题",
        vec![
            Row::Field(
                Field::tiles(
                    ItemId::new(THEME_KEY),
                    "主题",
                    values.theme.key(),
                    theme_options(),
                )
                .with_hint("只影响本窗口；任务栏的颜色由功能页单独控制。")
                // 卡片标题已经写着「主题」，行里再写一遍是重复（2026-12-08 用户要求）。
                .with_hidden_label(),
            ),
            Row::Field(
                Field::choice(
                    ItemId::new(ACCENT_KEY),
                    "主题色",
                    values.accent.key(),
                    accent_options(),
                )
                .enabled_when_choice(THEME_KEY, ThemeChoice::Custom.key()),
            ),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Control;

    /// 落盘下标是已发布契约：老配置的下标必须仍指向同一个颜色。
    #[test]
    fn accent_storage_indices_are_stable() {
        assert_eq!(accent_index("orange"), Some(0));
        assert_eq!(accent_index("blue"), Some(1));
        assert_eq!(accent_index("green"), Some(2));
        assert_eq!(accent_index("purple"), Some(3));
        assert_eq!(accent_index("pink"), Some(4));
        for index in 0..=4 {
            assert_eq!(accent_index(accent_key(index)), Some(index));
        }
        // 未知键与越界值都回默认，不能让界面显示一个不存在的颜色。
        assert_eq!(accent_index("teal"), None);
        assert_eq!(accent_key(-1), "orange");
        assert_eq!(accent_key(99), "orange");
    }

    /// 下拉顺序按用户要求：橙、粉、绿、蓝、紫。
    #[test]
    fn accent_display_order_matches_requirement() {
        let labels: Vec<String> = accent_options().into_iter().map(|o| o.label).collect();
        assert_eq!(labels, ["橙", "粉", "绿", "蓝", "紫"]);
    }

    /// 主题四档、键与文案都是固定契约。
    #[test]
    fn theme_options_are_four_and_stable() {
        assert_eq!(theme_index("follow"), Some(0));
        assert_eq!(theme_index("light"), Some(1));
        assert_eq!(theme_index("dark"), Some(2));
        assert_eq!(theme_index("custom"), Some(3));
        assert_eq!(theme_index("sepia"), None);
        assert_eq!(theme_key(99), "follow");
        let options = theme_options();
        assert_eq!(options.len(), 4);
        assert_eq!(options[3].value, "custom");
        assert_eq!(options[3].label, "自定义");
    }

    /// 通用卡片固定 6 行，顺序与文案不许漂移。
    #[test]
    fn app_group_has_six_rows_in_order() {
        let group = app_group(&AppValues {
            autostart: true,
            start_minimized: true,
            close_action: CloseAction::HideToTray,
            tray_single: TrayAction::None,
            tray_double: TrayAction::Open,
            data_dir: String::from(r"C:\Apps\ShadeBar\"),
        });
        assert_eq!(group.title, "启动、关闭与数据");
        let labels: Vec<&str> = group
            .rows
            .iter()
            .map(|row| match row {
                Row::Toggle(toggle) => toggle.label.as_str(),
                Row::Field(field) => field.label.as_str(),
                Row::Colors(pair) => pair.label.as_str(),
            })
            .collect();
        assert_eq!(
            labels,
            [
                "开机自启动",
                "启动时最小化",
                "关闭窗口时",
                "左键单击托盘图标",
                "左键双击托盘图标",
                "数据目录"
            ]
        );
        assert!(matches!(&group.rows[0], Row::Toggle(t) if t.on));
        assert!(matches!(&group.rows[1], Row::Toggle(t) if t.on));
        // 双击/单击两项都是分段控件、没有小字提示，选项固定为 无操作 / 打开软件界面。
        for (index, id, label) in [
            (3, TRAY_SINGLE_KEY, "none"),
            (4, TRAY_DOUBLE_KEY, "open"),
        ] {
            let Row::Field(field) = &group.rows[index] else {
                panic!("第 {} 行必须是字段", index + 1);
            };
            assert_eq!(field.id.as_str(), id);
            assert!(field.hint.is_none(), "这两项不加小字提示");
            let Control::Segmented { value, options } = &field.control else {
                panic!("{id} 必须是分段控件");
            };
            assert_eq!(value, label);
            let option_labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
            assert_eq!(option_labels, ["无操作", "打开软件界面"]);
        }
        assert!(matches!(
            &group.rows[5],
            Row::Field(f) if matches!(&f.control, Control::Path { value } if value == r"C:\Apps\ShadeBar\")
        ));
    }

    /// 强调色行只在主题=自定义时可编辑，并且仍然可见。
    #[test]
    fn accent_row_is_disabled_unless_custom_theme() {
        let group = appearance_group(&AppearanceValues {
            theme: ThemeChoice::Light,
            accent: Accent::Pink,
        });
        assert_eq!(group.title, "主题");
        let Row::Field(accent) = &group.rows[1] else {
            panic!("第二行必须是强调色");
        };
        assert_eq!(accent.id.as_str(), ACCENT_KEY);
        assert_eq!(accent.choice_when.len(), 1);
        assert_eq!(accent.choice_when[0].id.as_str(), THEME_KEY);
        assert_eq!(accent.choice_when[0].value, "custom");
        // 主题行本身不受任何条件限制。
        let Row::Field(theme) = &group.rows[0] else {
            panic!("第一行必须是主题");
        };
        assert!(theme.choice_when.is_empty());
    }

    /// 主题改成磁贴后，`choiceWhen` 的联动判据必须仍然成立：
    /// 前端按"这个控件的当前值"喂条件，磁贴与下拉都要能被读到。
    #[test]
    fn theme_row_is_tiles_with_four_options() {
        let group = appearance_group(&AppearanceValues {
            theme: ThemeChoice::Custom,
            accent: Accent::Orange,
        });
        let Row::Field(theme) = &group.rows[0] else {
            panic!("第一行必须是主题");
        };
        let Control::Tiles { value, options } = &theme.control else {
            panic!("主题必须是磁贴控件，实际：{:?}", theme.control);
        };
        assert_eq!(value, "custom");
        let values: Vec<&str> = options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, ["follow", "light", "dark", "custom"]);
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["跟随系统", "浅色模式", "深色模式", "自定义"]);
        // 磁贴与「A 是磁贴控件」这句报错文案对得上。
        assert_eq!(theme.control.kind_name(), "磁贴");
    }

    /// 关窗与托盘动作的键必须能原样往返。
    #[test]
    fn choice_keys_roundtrip() {
        for action in [CloseAction::HideToTray, CloseAction::Quit] {
            assert_eq!(CloseAction::from_key(action.key()), Some(action));
        }
        for action in [TrayAction::None, TrayAction::Open] {
            assert_eq!(TrayAction::from_key(action.key()), Some(action));
        }
        assert_eq!(CloseAction::from_index(99), CloseAction::HideToTray);
        assert_eq!(TrayAction::from_index(99), TrayAction::None);
        assert_eq!(TrayAction::from_key("single"), None, "旧键不再认");
        assert_eq!(tray_action_index("open"), Some(1));
        assert_eq!(tray_action_key(99), "none");
        let labels: Vec<String> = tray_action_options().into_iter().map(|o| o.label).collect();
        assert_eq!(labels, ["无操作", "打开软件界面"]);
        assert_eq!(DEFAULT_TRAY_SINGLE, TrayAction::None);
        assert_eq!(DEFAULT_TRAY_DOUBLE, TrayAction::Open);
    }
}
