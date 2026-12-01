//! 栏匠自己的配置项，落盘走共享壳（[`wb_shell::config_store`]）。
//!
//! 落盘是**位置数组**，前两项见 [`ITEM_UNMERGE`] / [`ITEM_HIDE_LABELS`]，
//! 其后紧跟着色功能的布尔项（顺序由 [`ColorSettings`] 决定，见
//! [`wb_recolor::settings::ColorSwitch::ALL`]）。
//!
//! 数组长度与顺序一旦发布就不可变，新增项只能追加在尾部——否则旧配置文件里
//! 的下标会整体错位，用户升级后会发现"我明明关了的开关自己开了"。
//!
//! 注意总开关**默认关闭**：功能装好不等于启用，用户显式打开才动系统。
//! （着色项里只有总开关默认关，其余默认开，这样一打开总开关就是一套合理配置。）

use std::path::Path;

use wb_core::SbResult;
use wb_recolor::settings::ColorSettings;
use wb_shell::config_store;

/// 配置项数（落盘数组长度）。
pub const ITEM_COUNT: usize = ITEM_TRAY_CLICK + 1;

/// 下标 0：「任务栏按钮不合并」开关。
pub const ITEM_UNMERGE: usize = 0;

/// 下标 1：「隐藏任务栏标签」开关。
pub const ITEM_HIDE_LABELS: usize = 1;

/// 着色布尔项的起始下标；其后顺序与 [`wb_recolor::settings::ColorSwitch::ALL`] 一致。
pub const ITEM_COLOR_BASE: usize = 2;

/// 主题色（强调色）的下标。
///
/// **追加在尾部**：老配置只有前面那些项，读进来时这一项缺失、取默认（橙），
/// 不需要迁移。
pub const ITEM_ACCENT: usize = ITEM_COLOR_BASE + ColorSettings::TOTAL_COUNT;

/// 开机自启的下标。
///
/// 与主题色同理**追加在尾部**：老配置读进来时这一项缺失、取默认（关），
/// 不需要迁移。
pub const ITEM_AUTOSTART: usize = ITEM_ACCENT + 1;

/// 「关闭功能窗口时怎么做」的下标。追加在尾部，缺项取默认（隐藏到托盘）。
pub const ITEM_CLOSE_ACTION: usize = ITEM_AUTOSTART + 1;

/// 「窗口明暗模式」的下标。追加在尾部，缺项取默认（跟随系统）。
pub const ITEM_THEME: usize = ITEM_CLOSE_ACTION + 1;

/// 「托盘左键动作」的下标。追加在尾部，缺项取默认（单击打开主界面）。
pub const ITEM_TRAY_CLICK: usize = ITEM_THEME + 1;

/// 点功能窗口右上角关闭按钮时的行为。
///
/// 只管**功能窗口**：设置窗口关闭永远只是关掉自己。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i64)]
pub enum CloseAction {
    /// 隐藏到托盘，进程继续跑。默认值。
    #[default]
    HideToTray = 0,
    /// 直接退出程序（托盘图标一起消失）。
    Quit = 1,
}

impl CloseAction {
    /// 落盘值。
    #[must_use]
    pub const fn index(self) -> i64 {
        self as i64
    }

    /// 由落盘值还原；越界一律按默认（隐藏到托盘）处理。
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

    /// 由稳定键反查；未知键返回 `None`。
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "hide" => Some(Self::HideToTray),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

/// 关窗行为的选项：`(键, 界面上的名字, 值)`。顺序即下拉顺序。
pub const CLOSE_OPTIONS: [(&str, &str, CloseAction); 2] = [
    ("hide", "隐藏到托盘", CloseAction::HideToTray),
    ("quit", "退出程序", CloseAction::Quit),
];

/// 主题色选项：`(落盘值用的键, 界面上的名字)`。下标即落盘值。
pub const ACCENT_OPTIONS: [(&str, &str); 4] = [
    ("orange", "橙"),
    ("blue", "蓝"),
    ("green", "绿"),
    ("purple", "紫"),
];

/// 默认主题色：橙（2026-12-01 用户拍板，比紫色更贴暖中性灰底）。
pub const DEFAULT_ACCENT: i64 = 0;

/// 明暗模式选项：`(落盘值用的键, 界面上的名字)`。下标即落盘值。
pub const THEME_OPTIONS: [(&str, &str); 3] = [
    ("follow", "跟随系统"),
    ("light", "浅色"),
    ("dark", "深色"),
];

/// 默认明暗：跟随系统。
pub const DEFAULT_THEME: i64 = 0;

/// 托盘左键动作：`(落盘值用的键, 界面上的名字)`。下标即落盘值。
pub const TRAY_CLICK_OPTIONS: [(&str, &str); 2] = [
    ("single", "单击打开主界面"),
    ("double", "双击打开主界面"),
];

/// 默认托盘左键动作：单击。
pub const DEFAULT_TRAY_CLICK: i64 = 0;

/// 由键反查托盘左键动作的下标；未知键返回 `None`。
#[must_use]
pub fn tray_click_index(key: &str) -> Option<i64> {
    TRAY_CLICK_OPTIONS
        .iter()
        .position(|(k, _)| *k == key)
        .map(|i| i as i64)
}

/// 由下标取托盘左键动作的键；越界返回默认（单击）。
#[must_use]
pub fn tray_click_key(index: i64) -> &'static str {
    TRAY_CLICK_OPTIONS
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .unwrap_or(&TRAY_CLICK_OPTIONS[0])
        .0
}

/// 由键反查明暗模式的下标；未知键返回 `None`。
#[must_use]
pub fn theme_index(key: &str) -> Option<i64> {
    THEME_OPTIONS
        .iter()
        .position(|(k, _)| *k == key)
        .map(|i| i as i64)
}

/// 由下标取明暗模式的键；越界返回默认（跟随系统）。
#[must_use]
pub fn theme_key(index: i64) -> &'static str {
    THEME_OPTIONS
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .unwrap_or(&THEME_OPTIONS[0])
        .0
}

/// 由键反查强调色的下标；未知键返回 `None`。
#[must_use]
pub fn accent_index(key: &str) -> Option<i64> {
    ACCENT_OPTIONS
        .iter()
        .position(|(k, _)| *k == key)
        .map(|i| i as i64)
}

/// 由下标取键；越界返回默认色。
#[must_use]
pub fn accent_key(index: i64) -> &'static str {
    ACCENT_OPTIONS
        .get(usize::try_from(index).unwrap_or(0))
        .unwrap_or(&ACCENT_OPTIONS[0])
        .0
}

/// 栏匠的配置值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    /// 任务栏按钮不合并。
    pub unmerge: bool,
    /// 隐藏任务栏按钮上的标签。
    pub hide_labels: bool,
    /// 着色功能的布尔项。
    pub color: ColorSettings,
    /// 主题色下标（见 [`ACCENT_OPTIONS`]）。
    pub accent: i64,
    /// 开机自启。
    pub autostart: bool,
    /// 关闭功能窗口时的行为。
    pub close_action: CloseAction,
    /// 窗口明暗模式下标（见 [`THEME_OPTIONS`]）。
    pub theme: i64,
    /// 托盘左键动作下标（见 [`TRAY_CLICK_OPTIONS`]）：0 单击、1 双击。
    pub tray_click: i64,
}

impl Settings {
    /// 由位置数组还原配置；缺项按默认值（关闭）处理。
    ///
    /// 缺项不做补齐写回：写回由调用方在用户改动时触发，避免启动即改写用户文件。
    #[must_use]
    pub fn from_values(values: &[i64]) -> Self {
        // 切片越界由 `ColorSettings::from_values` 自己处理（缺项取默认值），
        // 所以旧的两项配置文件读进来仍是"两项按原值、着色按默认"。
        let tail = values.get(ITEM_COLOR_BASE..).unwrap_or(&[]);
        Self {
            unmerge: is_on(values.get(ITEM_UNMERGE)),
            hide_labels: is_on(values.get(ITEM_HIDE_LABELS)),
            color: ColorSettings::from_values(tail),
            // 越界值夹回选项表范围：手工改坏的配置不该让界面显示一个不存在的颜色。
            accent: values
                .get(ITEM_ACCENT)
                .copied()
                .unwrap_or(DEFAULT_ACCENT)
                .clamp(0, ACCENT_OPTIONS.len() as i64 - 1),
            autostart: is_on(values.get(ITEM_AUTOSTART)),
            close_action: CloseAction::from_index(
                values.get(ITEM_CLOSE_ACTION).copied().unwrap_or(0),
            ),
            // 越界值夹回选项表范围：手工改坏的配置不该让窗口显示一个不存在的明暗。
            theme: values
                .get(ITEM_THEME)
                .copied()
                .unwrap_or(DEFAULT_THEME)
                .clamp(0, THEME_OPTIONS.len() as i64 - 1),
            tray_click: values
                .get(ITEM_TRAY_CLICK)
                .copied()
                .unwrap_or(DEFAULT_TRAY_CLICK)
                .clamp(0, TRAY_CLICK_OPTIONS.len() as i64 - 1),
        }
    }

    /// 序列化为位置数组（长度恒为 [`ITEM_COUNT`]）。
    #[must_use]
    pub fn to_values(self) -> Vec<i64> {
        let mut values = vec![on_off(self.unmerge), on_off(self.hide_labels)];
        values.extend(self.color.to_values());
        values.push(self.accent);
        values.push(on_off(self.autostart));
        values.push(self.close_action.index());
        values.push(self.theme);
        values.push(self.tray_click);
        debug_assert_eq!(values.len(), ITEM_COUNT);
        values
    }
}

/// 从磁盘加载配置；`outcome` 供调用方区分"首次运行 / 损坏"并记日志。
#[must_use]
pub fn load(path: &Path) -> (Settings, config_store::LoadOutcome) {
    let outcome = config_store::load(path, 0, ITEM_COUNT);
    let settings = match &outcome {
        config_store::LoadOutcome::Ok(parsed) => Settings::from_values(&parsed.values),
        config_store::LoadOutcome::Missing | config_store::LoadOutcome::Corrupt { .. } => {
            Settings::default()
        }
    };
    (settings, outcome)
}

/// 原子落盘。
///
/// # Errors
///
/// 目录不可建或文件不可写时返回 [`wb_core::SbError::PathNotWritable`]。
pub fn save(path: &Path, version: u64, settings: Settings) -> SbResult<()> {
    config_store::save_atomic(path, &config_store::encode(version, &settings.to_values()))
}

fn is_on(value: Option<&i64>) -> bool {
    value.is_some_and(|v| *v != 0)
}

fn on_off(value: bool) -> i64 {
    if value {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!("barwright-{name}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn defaults_are_both_off() {
        assert_eq!(Settings::default(), Settings::from_values(&[]));
        let values = Settings::default().to_values();
        assert_eq!(values.len(), ITEM_COUNT, "落盘数组长度必须等于项数");
        assert_eq!(&values[..2], &[0, 0], "两个任务栏开关默认关");
        // 着色项：总开关关，其余布尔项默认开；数值与颜色取声明的默认值。
        assert_eq!(values[ITEM_COLOR_BASE], 0, "着色总开关默认关");
        let bools_end = ITEM_COLOR_BASE + ColorSettings::COUNT;
        assert!(
            values[ITEM_COLOR_BASE + 1..bools_end].iter().all(|v| *v == 1),
            "着色布尔子项默认全部打开"
        );
        let expected = ColorSettings::default().to_values();
        assert_eq!(
            &values[bools_end..ITEM_ACCENT],
            &expected[ColorSettings::COUNT..],
            "数值与颜色项的默认值必须原样落盘"
        );
        assert_eq!(values[ITEM_ACCENT], DEFAULT_ACCENT, "主题色默认橙");
        assert_eq!(values[ITEM_AUTOSTART], 0, "开机自启默认关");
        assert_eq!(
            values[ITEM_CLOSE_ACTION], 0,
            "关窗行为默认隐藏到托盘"
        );
        assert_eq!(values[ITEM_THEME], DEFAULT_THEME, "明暗默认跟随系统");
        assert_eq!(
            values[ITEM_TRAY_CLICK], DEFAULT_TRAY_CLICK,
            "托盘左键默认单击打开主界面"
        );
    }

    /// 开机自启与关窗行为必须能原样往返，且未知键不许被猜成某个值。
    #[test]
    fn autostart_and_close_action_roundtrip() {
        let settings = Settings {
            autostart: true,
            close_action: CloseAction::Quit,
            ..Settings::default()
        };
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        assert_eq!(CloseAction::from_key("hide"), Some(CloseAction::HideToTray));
        assert_eq!(CloseAction::from_key("quit"), Some(CloseAction::Quit));
        assert_eq!(CloseAction::from_key("nope"), None);
        assert_eq!(CloseAction::HideToTray.key(), "hide");
        assert_eq!(CloseAction::Quit.key(), "quit");
    }

    /// 手工改坏的下标按默认值处理，不能让界面出现一个不存在的行为。
    #[test]
    fn broken_close_action_falls_back_to_hide() {
        let mut values = Settings::default().to_values();
        values[ITEM_CLOSE_ACTION] = 99;
        assert_eq!(
            Settings::from_values(&values).close_action,
            CloseAction::HideToTray
        );
    }

    /// 老配置（只到主题色）读进来：两个新项取默认，不判损坏。
    #[test]
    fn legacy_config_without_new_items_uses_defaults() {
        let mut values = Settings::default().to_values();
        values.truncate(ITEM_ACCENT + 1);
        let parsed = Settings::from_values(&values);
        assert!(!parsed.autostart, "缺项时开机自启默认关");
        assert_eq!(
            parsed.close_action,
            CloseAction::HideToTray,
            "缺项时关窗行为默认隐藏到托盘"
        );
        assert_eq!(parsed.theme, DEFAULT_THEME, "缺项时明暗默认跟随系统");
        assert_eq!(
            parsed.tray_click, DEFAULT_TRAY_CLICK,
            "缺项时托盘左键默认单击"
        );
    }

    /// 托盘左键动作必须能原样往返，未知键不许被猜成某个值。
    #[test]
    fn tray_click_roundtrips_and_rejects_unknown() {
        let settings = Settings {
            tray_click: tray_click_index("double").expect("双击是合法选项"),
            ..Settings::default()
        };
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        assert_eq!(tray_click_key(settings.tray_click), "double");
        assert_eq!(tray_click_index("triple"), None);
        // 手工改坏的配置夹回合法范围。
        let mut values = Settings::default().to_values();
        values[ITEM_TRAY_CLICK] = 99;
        assert_eq!(
            Settings::from_values(&values).tray_click,
            TRAY_CLICK_OPTIONS.len() as i64 - 1
        );
    }

    /// 明暗模式必须能原样往返，未知键不许被猜成某个值。
    #[test]
    fn theme_roundtrips_and_rejects_unknown() {
        let settings = Settings {
            theme: theme_index("dark").expect("深色是合法选项"),
            ..Settings::default()
        };
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        assert_eq!(theme_key(settings.theme), "dark");
        assert_eq!(theme_index("sepia"), None);
        // 手工改坏的配置夹回合法范围（99 夹到最后一档）。
        let mut values = Settings::default().to_values();
        values[ITEM_THEME] = 99;
        assert_eq!(
            Settings::from_values(&values).theme,
            THEME_OPTIONS.len() as i64 - 1
        );
    }

    #[test]
    fn values_roundtrip_in_declared_order() {
        let settings = Settings {
            unmerge: true,
            hide_labels: false,
            ..Settings::default()
        };
        assert_eq!(&settings.to_values()[..2], &[1, 0]);
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        // 非 0 即开：手工编辑成 2 也按开处理。
        assert!(Settings::from_values(&[2, 0]).unmerge);
    }

    /// 旧的两项配置文件读进来：两项按原值，着色项取默认——不判损坏、不清空。
    #[test]
    fn legacy_two_item_config_keeps_values_and_defaults_color() {
        let parsed = Settings::from_values(&[1, 0]);
        assert!(parsed.unmerge);
        assert!(!parsed.hide_labels);
        assert_eq!(parsed.color, ColorSettings::default(), "着色项缺失时取默认");
    }

    #[test]
    fn load_missing_file_yields_defaults() {
        let path = unique("missing").join(config_store::CONFIG_FILE_NAME);
        let (settings, outcome) = load(&path);
        assert_eq!(settings, Settings::default());
        assert_eq!(outcome, config_store::LoadOutcome::Missing);
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = unique("roundtrip");
        let path = dir.join(config_store::CONFIG_FILE_NAME);
        let settings = Settings {
            unmerge: true,
            hide_labels: true,
            ..Settings::default()
        };
        save(&path, 3, settings).expect("落盘必须成功");
        let (loaded, outcome) = load(&path);
        assert_eq!(loaded, settings);
        assert!(matches!(outcome, config_store::LoadOutcome::Ok(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 损坏文件必须回退默认值，且原文件被改名保留（不静默覆盖）。
    #[test]
    fn corrupt_file_falls_back_to_defaults_and_keeps_backup() {
        let dir = unique("corrupt");
        let path = dir.join(config_store::CONFIG_FILE_NAME);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        std::fs::write(&path, "{ not json").expect("写坏配置");
        let (settings, outcome) = load(&path);
        assert_eq!(settings, Settings::default());
        let config_store::LoadOutcome::Corrupt { backup } = outcome else {
            panic!("坏文件必须报 Corrupt");
        };
        let backup = backup.expect("必须留下备份");
        assert!(backup.exists(), "备份文件必须存在");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
