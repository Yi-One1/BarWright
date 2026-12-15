//! 两个产品共用的应用级设置项：枚举、稳定键与默认值。
//!
//! 这里只放**值的定义**，不放界面布局（卡片、下拉选项、说明文字仍在 `wb-ui`）。
//! 枚举的落盘值用 `i64`（`index` / `from_index`），与两个产品的内存态一致，
//! 升级时不需要为旧文件做任何转换。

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

#[cfg(test)]
mod tests {
    use super::*;

    /// 下标与键必须能互相还原，越界一律落到默认。
    #[test]
    fn index_and_key_roundtrip() {
        for action in [CloseAction::HideToTray, CloseAction::Quit] {
            assert_eq!(CloseAction::from_index(action.index()), action);
            assert_eq!(CloseAction::from_key(action.key()), Some(action));
        }
        for action in [TrayAction::None, TrayAction::Open] {
            assert_eq!(TrayAction::from_index(action.index()), action);
            assert_eq!(TrayAction::from_key(action.key()), Some(action));
        }
        for theme in [
            ThemeChoice::Follow,
            ThemeChoice::Light,
            ThemeChoice::Dark,
            ThemeChoice::Custom,
        ] {
            assert_eq!(ThemeChoice::from_index(theme.index()), theme);
            assert_eq!(ThemeChoice::from_key(theme.key()), Some(theme));
        }
        for accent in ACCENT_DISPLAY {
            assert_eq!(Accent::from_index(accent.index()), accent);
            assert_eq!(Accent::from_key(accent.key()), Some(accent));
        }
        assert_eq!(ThemeChoice::from_index(99), ThemeChoice::Follow);
        assert_eq!(Accent::from_index(-1), Accent::Orange);
    }

    /// 落盘下标是稳定契约：改了下标等于把老配置整体变义。
    #[test]
    fn persisted_indices_are_stable() {
        assert_eq!(CloseAction::HideToTray.index(), 0);
        assert_eq!(CloseAction::Quit.index(), 1);
        assert_eq!(TrayAction::None.index(), 0);
        assert_eq!(TrayAction::Open.index(), 1);
        assert_eq!(ThemeChoice::Follow.index(), 0);
        assert_eq!(ThemeChoice::Custom.index(), 3);
        assert_eq!(Accent::Orange.index(), 0);
        assert_eq!(Accent::Pink.index(), 4);
    }
}