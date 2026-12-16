//! 栏匠的配置：结构、序列化、默认值与落盘都在 [`wb_settings`]。
//!
//! 本文件只剩两件事：
//!
//! 1. 本产品的默认值（[`defaults`]）：「按钮不合并 + 隐藏标签 + 着色总开关开」
//!    只属于栏匠，随影不受影响；
//! 2. 旧位置数组（schema 1）的一次性迁移（[`migrate`]）。
//!
//! 旧数组的长度与顺序一旦发布就不可变：新增项只能追加在尾部——否则旧配置文件里
//! 的下标会整体错位，用户升级后会发现「我明明关了的开关自己开了」。
//! 下面的 `ITEM_*` 常量只为迁移保留，日常读写全部走 [`Settings`] 的字段。

use std::path::Path;

use wb_core::SbResult;
use wb_recolor::settings::{
    choice_value, ColorSettings, ColorSwitch, ATTENTION_ALPHA_DEFAULT, HOVER_ALPHA_DEFAULT,
    SELECTED_ALPHA_DEFAULT,
};
pub use wb_settings::app::{
    accent_index, accent_key, theme_index, theme_key, Accent, CloseAction, ThemeChoice, TrayAction,
};
pub use wb_settings::{Settings, Taskbar};

/// 下标 0：「任务栏按钮不合并」开关。
pub const ITEM_UNMERGE: usize = 0;

/// 下标 1：「隐藏任务栏标签」开关。
pub const ITEM_HIDE_LABELS: usize = 1;

/// 着色块的起始下标。
pub const ITEM_COLOR_BASE: usize = 2;

/// 主题色（强调色）的下标。
///
/// 着色块按**旧宽度**（8 个分项色）落盘，否则旧配置里排在后面的主题色等项会
/// 整体错位；新增的「图标背景·悬停」两色追加在整个数组末尾（见 [`ITEM_HOVER_DARK`]）。
pub const ITEM_ACCENT: usize = ITEM_COLOR_BASE + ColorSettings::LEGACY_TOTAL_COUNT;

/// 开机自启动的下标。
pub const ITEM_AUTOSTART: usize = ITEM_ACCENT + 1;

/// 「关闭功能窗口时怎么做」的下标。
pub const ITEM_CLOSE_ACTION: usize = ITEM_AUTOSTART + 1;

/// 「窗口主题」的下标。
pub const ITEM_THEME: usize = ITEM_CLOSE_ACTION + 1;

/// 旧「托盘左键动作」的下标（0 单击模式 / 1 双击模式）。
///
/// 槽位保留以保证数组布局不变，只用于从旧配置迁移到新增的两项。
pub const ITEM_TRAY_CLICK: usize = ITEM_THEME + 1;

/// 「启动时最小化」的下标。
pub const ITEM_START_MINIMIZED: usize = ITEM_TRAY_CLICK + 1;

/// 「图标背景·悬停 · 暗底」的下标（追加在整个配置数组末尾）。
pub const ITEM_HOVER_DARK: usize = ITEM_START_MINIMIZED + 1;

/// 「图标背景·悬停 · 亮底」的下标（同上）。
pub const ITEM_HOVER_LIGHT: usize = ITEM_HOVER_DARK + 1;

/// 「图标背景·悬停透明度」的下标（追加在整个配置数组末尾，默认 50%；
/// 悬停在已选中图标上时由载荷运行时 +20，封顶 100%）。
pub const ITEM_HOVER_ALPHA: usize = ITEM_HOVER_LIGHT + 1;

/// 「图标背景·默认 · 暗底」的下标（追加）。
pub const ITEM_DEFAULT_DARK: usize = ITEM_HOVER_ALPHA + 1;
/// 「图标背景·默认 · 亮底」的下标。
pub const ITEM_DEFAULT_LIGHT: usize = ITEM_DEFAULT_DARK + 1;

/// 「图标背景·选中 · 暗底」的下标（追加）。
pub const ITEM_SELECTED_BG_DARK: usize = ITEM_DEFAULT_LIGHT + 1;
/// 「图标背景·选中 · 亮底」的下标。
pub const ITEM_SELECTED_BG_LIGHT: usize = ITEM_SELECTED_BG_DARK + 1;

/// 「图标背景·通知 · 暗底」的下标（追加）。
pub const ITEM_ATTENTION_DARK: usize = ITEM_SELECTED_BG_LIGHT + 1;
/// 「图标背景·通知 · 亮底」的下标。
pub const ITEM_ATTENTION_LIGHT: usize = ITEM_ATTENTION_DARK + 1;

/// 「图标边框 · 悬停 · 暗底」的下标（追加）。
pub const ITEM_BORDER_HOVER_DARK: usize = ITEM_ATTENTION_LIGHT + 1;
/// 「图标边框 · 悬停 · 亮底」的下标。
pub const ITEM_BORDER_HOVER_LIGHT: usize = ITEM_BORDER_HOVER_DARK + 1;

/// 「图标边框 · 选中 · 暗底」的下标（追加）。
pub const ITEM_BORDER_SELECTED_DARK: usize = ITEM_BORDER_HOVER_LIGHT + 1;
/// 「图标边框 · 选中 · 亮底」的下标。
pub const ITEM_BORDER_SELECTED_LIGHT: usize = ITEM_BORDER_SELECTED_DARK + 1;

/// 「图标背景·默认透明度」的下标（追加，默认 0%）。
pub const ITEM_DEFAULT_ALPHA: usize = ITEM_BORDER_SELECTED_LIGHT + 1;
/// 「图标背景·选中透明度」的下标（追加，默认 50%，对齐系统原生）。
pub const ITEM_SELECTED_ALPHA: usize = ITEM_DEFAULT_ALPHA + 1;
/// 「图标背景·通知透明度」的下标（追加，默认 70%）。
pub const ITEM_ATTENTION_ALPHA: usize = ITEM_SELECTED_ALPHA + 1;

/// 「图标边框开关」的下标（追加，默认关）。
pub const ITEM_BORDER_ON: usize = ITEM_ATTENTION_ALPHA + 1;

/// 「图标背景总开关」的下标（追加，默认开）。
pub const ITEM_BG_ON: usize = ITEM_BORDER_ON + 1;

/// 「选中/通知透明度默认值已迁移」标记；老配置缺项时执行一次迁移。
pub const ITEM_ALPHA_DEFAULTS: usize = ITEM_BG_ON + 1;

/// 「悬停透明度已迁到系统原生 70%」标记；老配置缺项时执行一次迁移。
pub const ITEM_HOVER_ALPHA_70: usize = ITEM_ALPHA_DEFAULTS + 1;

/// 「通知透明度已迁到 70%」标记；老配置缺项时执行一次迁移。
pub const ITEM_ATTENTION_ALPHA_70: usize = ITEM_HOVER_ALPHA_70 + 1;

/// 「悬停透明度已迁回 50%」标记；老配置缺项时执行一次迁移。
pub const ITEM_HOVER_ALPHA_50: usize = ITEM_ATTENTION_ALPHA_70 + 1;

/// 「图标边框·悬停透明度」的下标（追加，默认 50%；悬停已选中图标时载荷 +20）。
pub const ITEM_BORDER_HOVER_ALPHA: usize = ITEM_HOVER_ALPHA_50 + 1;

/// 「图标边框·选中透明度」的下标（追加，默认 50%）。
pub const ITEM_BORDER_SELECTED_ALPHA: usize = ITEM_BORDER_HOVER_ALPHA + 1;

/// 「图标区宽度已迁到 33%」标记；老配置缺项时执行一次迁移。
pub const ITEM_WIDTH_33: usize = ITEM_BORDER_SELECTED_ALPHA + 1;

/// 「左键单击托盘图标」的下标（追加在末尾；缺项按旧设置迁移）。
pub const ITEM_TRAY_SINGLE: usize = ITEM_WIDTH_33 + 1;

/// 「左键双击托盘图标」的下标（追加在末尾；缺项按旧设置迁移）。
pub const ITEM_TRAY_DOUBLE: usize = ITEM_TRAY_SINGLE + 1;

/// 旧数组的项数（schema 1 的落盘长度）。
pub const ITEM_COUNT: usize = ITEM_TRAY_DOUBLE + 1;

/// 栏匠的产品默认值。
///
/// 以用户当时正在使用的配置为基线：任务栏不合并 + 隐藏标签、着色总开关开、
/// 采样间隔 1000ms、图标区宽度 33%（2026-12-08 用户指定，原 50）、
/// 托盘左键动作默认「单击无操作 / 双击打开软件界面」（2026-12-15 用户指定）。
#[must_use]
pub fn defaults() -> Settings {
    let mut s = Settings {
        taskbar: Taskbar {
            unmerge: true,
            hide_labels: true,
        },
        ..Settings::default()
    };
    s.color.set(ColorSwitch::Enabled, true);
    let _ = s.color.set_number("color.interval", 1000);
    let _ = s.color.set_number("color.region-width", 33);
    s
}

/// 加载结果（对上层只暴露三态；旧格式迁移成功也算 [`Self::Ok`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// 没有文件（首次运行）。
    Missing,
    /// 读到配置；`migrated` 表示这次是从 schema 1 迁移过来的。
    Ok {
        /// 是否刚从旧格式迁移。
        migrated: bool,
    },
    /// 内容损坏，已备份为 `.bak`。
    Corrupt {
        /// 备份文件路径（改名成功时）。
        backup: Option<std::path::PathBuf>,
    },
}

/// 从磁盘加载。旧格式（schema 1）读一次并立刻写回 schema 2。
#[must_use]
pub fn load(path: &Path) -> (Settings, LoadOutcome) {
    match wb_settings::store::load(path) {
        wb_settings::LoadOutcome::Missing => (defaults(), LoadOutcome::Missing),
        wb_settings::LoadOutcome::Ok(doc) => (doc.settings, LoadOutcome::Ok { migrated: false }),
        wb_settings::LoadOutcome::Legacy(text) => match parse_legacy(&text) {
            Some(settings) => {
                // 迁移成功立刻写回：下次启动不再走旧格式。
                let _ = save(path, 1, &settings);
                (settings, LoadOutcome::Ok { migrated: true })
            }
            None => (
                defaults(),
                LoadOutcome::Corrupt {
                    backup: wb_settings::store::backup(path),
                },
            ),
        },
        wb_settings::LoadOutcome::Corrupt { backup } => {
            (defaults(), LoadOutcome::Corrupt { backup })
        }
    }
}

/// 解析旧格式文本（`{"schema":1,"version":N,"values":[...]}`）。
fn parse_legacy(text: &str) -> Option<Settings> {
    let parsed = wb_shell::config_store::parse(text, 0, ITEM_COUNT)?;
    Some(migrate(&parsed.values))
}

/// 旧位置数组 → 结构化设置。
///
/// **这是唯一一处「旧槽位 → 字段」的映射**，只在升级时跑一次；
/// 日常读写全部走 [`Settings`] 的字段与 `ColorSettings` 的键访问器。
#[must_use]
pub fn migrate(values: &[i64]) -> Settings {
    let defaults = defaults();
    // 着色块只按旧宽度读：新颜色在数组末尾，不能挤进这个块，
    // 否则旧配置里的主题色、自启动等项会被读成颜色（v1.9.x 实测）。
    let mut color_values = defaults.color.to_values();
    let color_end = values.len().min(ITEM_ACCENT);
    color_values[..color_end.saturating_sub(ITEM_COLOR_BASE)]
        .copy_from_slice(&values[ITEM_COLOR_BASE.min(color_end)..color_end]);
    let mut color = ColorSettings::from_values(&color_values);
    // 追加在末尾的颜色：旧配置没有这些项，读不到就保持默认。
    for (index, key) in [
        (ITEM_HOVER_DARK, "color.bg-hover-on-dark"),
        (ITEM_HOVER_LIGHT, "color.bg-hover-on-light"),
        (ITEM_DEFAULT_DARK, "color.bg-default-on-dark"),
        (ITEM_DEFAULT_LIGHT, "color.bg-default-on-light"),
        (ITEM_SELECTED_BG_DARK, "color.bg-selected-on-dark"),
        (ITEM_SELECTED_BG_LIGHT, "color.bg-selected-on-light"),
        (ITEM_ATTENTION_DARK, "color.bg-attention-on-dark"),
        (ITEM_ATTENTION_LIGHT, "color.bg-attention-on-light"),
        (ITEM_BORDER_HOVER_DARK, "color.border-hover-on-dark"),
        (ITEM_BORDER_HOVER_LIGHT, "color.border-hover-on-light"),
        (ITEM_BORDER_SELECTED_DARK, "color.border-selected-on-dark"),
        (ITEM_BORDER_SELECTED_LIGHT, "color.border-selected-on-light"),
    ] {
        if let Some(value) = values.get(index) {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let argb = *value as u32;
            let _ = color.set_color(key, argb);
        }
    }
    // 四个背景透明度同样追加在末尾；旧配置缺项时保持默认（悬停 50%、其余 0%）。
    for (index, key) in [
        (ITEM_HOVER_ALPHA, "color.bg-hover-alpha"),
        (ITEM_DEFAULT_ALPHA, "color.bg-default-alpha"),
        (ITEM_SELECTED_ALPHA, "color.bg-selected-alpha"),
        (ITEM_ATTENTION_ALPHA, "color.bg-attention-alpha"),
    ] {
        if let Some(value) = values.get(index) {
            let _ = color.set_number(key, *value);
        }
    }
    // 图标边框透明度：旧配置没有这两项，读不到就保持默认 50%。
    for (index, key) in [
        (ITEM_BORDER_HOVER_ALPHA, "color.border-hover-alpha"),
        (ITEM_BORDER_SELECTED_ALPHA, "color.border-selected-alpha"),
    ] {
        if let Some(value) = values.get(index) {
            let _ = color.set_number(key, *value);
        }
    }
    // 边框与背景总开关：缺项取默认（开）。
    if let Some(value) = values.get(ITEM_BORDER_ON) {
        let _ = color.set_border_on(*value != 0);
    }
    if let Some(value) = values.get(ITEM_BG_ON) {
        let _ = color.set_bg_on(*value != 0);
    }
    // 一次性迁移：旧版把选中/通知默认写成 0%（不可见），与系统原生不符。
    // 配置里没有迁移标记时改用实测值；之后用户主动调回 0% 会被尊重。
    if values.get(ITEM_ALPHA_DEFAULTS).is_none() {
        let _ = color.set_number("color.bg-selected-alpha", SELECTED_ALPHA_DEFAULT);
        let _ = color.set_number("color.bg-attention-alpha", ATTENTION_ALPHA_DEFAULT);
    }
    // 一次性迁移（历史）：上一轮曾把悬停默认改成 70%，标记就是这一项。
    // 现在 HOVER_ALPHA_DEFAULT 已回到 50，这条只负责给缺项的老配置补当前默认值；
    // 紧随其后的 ITEM_HOVER_ALPHA_50 会统一到 50。只跑一次，写过标记后尊重用户选择。
    if values.get(ITEM_HOVER_ALPHA_70).is_none() {
        let _ = color.set_number("color.bg-hover-alpha", HOVER_ALPHA_DEFAULT);
    }
    // 一次性迁移：通知默认透明度 100% → 70%（2026-12-07 按用户要求）。
    // 只跑一次：写过标记后，用户主动调回 100% 会被尊重。
    if values.get(ITEM_ATTENTION_ALPHA_70).is_none() {
        let _ = color.set_number("color.bg-attention-alpha", ATTENTION_ALPHA_DEFAULT);
    }
    // 一次性迁移：悬停基础透明度 70% → 50%（2026-12-07 第二次验收）。
    // 系统原生：悬停在未选中图标上 50%，悬停在已选中图标上 70%；差额由载荷补。
    // 只跑一次：写过标记后，用户主动调回 70% 会被尊重。
    if values.get(ITEM_HOVER_ALPHA_50).is_none() {
        let _ = color.set_number("color.bg-hover-alpha", HOVER_ALPHA_DEFAULT);
    }
    // 一次性迁移：图标区宽度默认 50% → 33%（2026-12-08 用户指定）。
    // 只迁**恰好等于旧默认 50** 的配置：用户手动拖成 30 / 60 的必须原样保留
    // （2026-12-08 实测：真机配置里存的是 30）。写过标记后尊重用户选择。
    if values.get(ITEM_WIDTH_33).is_none() && color.number("color.region-width") == Some(50) {
        let _ = color.set_number("color.region-width", 33);
    }
    // 一次性迁移（schema 1）：图标区起点旧默认「左侧」→ 新默认「跟随系统」；
    // 旧数组只有左 / 中两态，显式「居中」必须保留。schema 1 迁移后会立刻改写
    // schema 2，之后用户主动选回「左侧」不会被覆盖。
    if choice_value(&color, "color.region-anchor") == Some("left") {
        let _ = color.set_choice("color.region-anchor", "follow");
    }
    // 托盘点击两项：新配置以末尾两项为准；旧配置缺这两项时按旧的
    // 「托盘左键动作」映射（0 单击模式 → 单击打开/双击无操作；
    // 1 或缺失 → 单击无操作/双击打开，与栏匠旧默认一致）。
    let legacy = values.get(ITEM_TRAY_CLICK).copied().unwrap_or(1);
    let (legacy_single, legacy_double) = if legacy == 0 {
        (TrayAction::Open, TrayAction::None)
    } else {
        (TrayAction::None, TrayAction::Open)
    };
    let action = |value: Option<&i64>, fallback: TrayAction| {
        value.map_or(fallback.index(), |v| TrayAction::from_index(*v).index())
    };

    Settings {
        color,
        endpoints: defaults.endpoints,
        appearance: wb_settings::Appearance {
            // 越界值夹回选项表范围：手工改坏的配置不该让界面显示一个不存在的颜色。
            accent: values
                .get(ITEM_ACCENT)
                .copied()
                .unwrap_or(defaults.appearance.accent)
                .clamp(0, Accent::Pink.index()),
            // 越界值夹回选项表范围：手工改坏的配置不该让窗口显示一个不存在的主题。
            theme: values
                .get(ITEM_THEME)
                .copied()
                .unwrap_or(defaults.appearance.theme)
                .clamp(0, ThemeChoice::Custom.index()),
        },
        app: wb_settings::App {
            autostart: value_or(values.get(ITEM_AUTOSTART), defaults.app.autostart),
            start_minimized: value_or(
                values.get(ITEM_START_MINIMIZED),
                defaults.app.start_minimized,
            ),
            // 越界值一律当「隐藏到托盘」：旧三档里只有 1 是退出。
            close_action: if values.get(ITEM_CLOSE_ACTION).copied()
                == Some(CloseAction::Quit.index())
            {
                CloseAction::Quit.index()
            } else {
                CloseAction::HideToTray.index()
            },
            tray_single: action(values.get(ITEM_TRAY_SINGLE), legacy_single),
            tray_double: action(values.get(ITEM_TRAY_DOUBLE), legacy_double),
        },
        taskbar: Taskbar {
            unmerge: value_or(values.get(ITEM_UNMERGE), defaults.taskbar.unmerge),
            hide_labels: value_or(values.get(ITEM_HIDE_LABELS), defaults.taskbar.hide_labels),
        },
    }
}

/// 原子落盘。
///
/// # Errors
///
/// 目录不可建或文件不可写时返回 [`wb_core::SbError::PathNotWritable`]。
pub fn save(path: &Path, version: u64, settings: &Settings) -> SbResult<()> {
    wb_settings::store::save_atomic(path, &wb_settings::store::encode(version, settings))
}

/// 缺项时取默认；显式写过就按写下的值。
fn value_or(value: Option<&i64>, default: bool) -> bool {
    value.map_or(default, |v| *v != 0)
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

    fn on_off(value: bool) -> i64 {
        i64::from(value)
    }

    /// 旧格式（schema 1）的栏匠默认数组：60 项，按下标手写。
    ///
    /// 这是迁移测试的**夹具**，不是产品代码：它把「旧文件长什么样」固定下来，
    /// 迁移逻辑改了、夹具没改，测试就会红。
    fn legacy_defaults() -> Vec<i64> {
        let d = defaults();
        let mut color_values = d.color.to_values();
        color_values.truncate(ColorSettings::LEGACY_TOTAL_COUNT);
        let color_at = |key: &str| i64::from(d.color.color(key).unwrap_or(0));
        let number_at = |key: &str| d.color.number(key).unwrap_or(0);

        let mut v = vec![on_off(d.taskbar.unmerge), on_off(d.taskbar.hide_labels)];
        v.extend(color_values);
        v.push(d.appearance.accent);
        v.push(on_off(d.app.autostart));
        v.push(d.app.close_action);
        v.push(d.appearance.theme);
        v.push(1); // 旧「托盘左键动作」槽位
        v.push(on_off(d.app.start_minimized));
        v.push(color_at("color.bg-hover-on-dark"));
        v.push(color_at("color.bg-hover-on-light"));
        v.push(number_at("color.bg-hover-alpha"));
        v.push(color_at("color.bg-default-on-dark"));
        v.push(color_at("color.bg-default-on-light"));
        v.push(color_at("color.bg-selected-on-dark"));
        v.push(color_at("color.bg-selected-on-light"));
        v.push(color_at("color.bg-attention-on-dark"));
        v.push(color_at("color.bg-attention-on-light"));
        v.push(color_at("color.border-hover-on-dark"));
        v.push(color_at("color.border-hover-on-light"));
        v.push(color_at("color.border-selected-on-dark"));
        v.push(color_at("color.border-selected-on-light"));
        v.push(number_at("color.bg-default-alpha"));
        v.push(number_at("color.bg-selected-alpha"));
        v.push(number_at("color.bg-attention-alpha"));
        v.push(i64::from(d.color.border_on()));
        v.push(i64::from(d.color.bg_on()));
        // 四个一次性迁移标记：写过就等于「用户已经历过那几次默认值调整」。
        v.push(1);
        v.push(1);
        v.push(1);
        v.push(1);
        v.push(number_at("color.border-hover-alpha"));
        v.push(number_at("color.border-selected-alpha"));
        v.push(1);
        v.push(d.app.tray_single);
        v.push(d.app.tray_double);
        assert_eq!(v.len(), ITEM_COUNT, "夹具长度必须与旧数组一致");
        v
    }

    /// 产品默认值：不合并 + 隐藏标签 + 着色开 + 1 秒采样 + 33% 宽度。
    #[test]
    fn defaults_match_product_expectations() {
        let s = defaults();
        assert!(s.taskbar.unmerge, "栏匠默认不合并任务栏按钮");
        assert!(s.taskbar.hide_labels, "栏匠默认隐藏标签");
        assert!(s.color.get(ColorSwitch::Enabled), "着色总开关默认开");
        assert_eq!(s.color.number("color.interval"), Some(1000));
        assert_eq!(s.color.number("color.region-width"), Some(33));
        assert_eq!(
            choice_value(&s.color, "color.region-anchor"),
            Some("follow"),
            "图标区起点默认跟随系统（2026-12-16）"
        );
        assert_eq!(s.color.number("color.alpha"), Some(45));
        assert_eq!(s.appearance.accent, 0, "主题色默认橙");
        assert_eq!(s.appearance.theme, 0, "主题默认跟随系统");
        assert!(s.app.autostart, "开机自启动默认开");
        assert!(s.app.start_minimized, "启动时最小化默认开");
        assert_eq!(s.app.close_action, CloseAction::HideToTray.index());
        assert_eq!(s.app.tray_single, TrayAction::None.index());
        assert_eq!(s.app.tray_double, TrayAction::Open.index());
        assert!(!s.endpoints.custom, "栏匠没有端色入口，恒不启用");
    }

    /// 旧默认数组迁回来必须等于产品默认值：迁移不能额外改任何一项。
    #[test]
    fn migrating_legacy_defaults_recovers_product_defaults() {
        assert_eq!(migrate(&legacy_defaults()), defaults());
    }

    /// 缺项（旧版本的短数组）保持默认，不判损坏。
    #[test]
    fn migrate_short_array_keeps_defaults() {
        let s = migrate(&[1, 1]);
        assert_eq!(s, defaults(), "只有两个任务栏位时其余全取默认");
    }

    /// 旧版（8 个分项色、34 项）配置：主题色等尾部项必须保持原位，不能被读成颜色。
    #[test]
    fn legacy_config_keeps_tail_items_after_hover_colors_added() {
        let mut values = legacy_defaults();
        values.truncate(ITEM_HOVER_DARK); // 去掉末尾两个悬停色 = 旧版长度
        values[ITEM_ACCENT] = 3; // 用户选了紫
        values[ITEM_AUTOSTART] = 0; // 用户关掉了自启
        let parsed = migrate(&values);
        let defaults = defaults();
        assert_eq!(parsed.appearance.accent, 3, "主题色不得被读成悬停色");
        assert!(!parsed.app.autostart, "自启动不得错位");
        assert_eq!(
            parsed.appearance.theme, defaults.appearance.theme,
            "主题不得错位"
        );
        assert_eq!(
            parsed.app.tray_single, defaults.app.tray_single,
            "托盘动作不得错位"
        );
        assert_eq!(
            parsed.app.tray_double, defaults.app.tray_double,
            "托盘动作不得错位"
        );
        assert!(parsed.app.start_minimized, "启动时最小化不得错位");
        assert_eq!(
            parsed.color.color("color.bg-hover-on-dark"),
            defaults.color.color("color.bg-hover-on-dark"),
            "旧配置缺悬停色时取默认"
        );
        assert_eq!(
            parsed.color.number("color.bg-hover-alpha"),
            defaults.color.number("color.bg-hover-alpha"),
            "旧配置缺悬停透明度时取默认 50%"
        );
    }

    /// 旧版（37 项，含悬停色与透明度）配置：新增的四态背景/边框项取默认，
    /// 旧值全部保持原位，不因数组变长而漂移。
    #[test]
    fn legacy_config_without_four_state_items_uses_defaults() {
        let mut values = legacy_defaults();
        values.truncate(ITEM_HOVER_ALPHA + 1); // 旧版长度 37
        values[ITEM_HOVER_ALPHA] = 70;
        let parsed = migrate(&values);
        // 这个 70 是上一轮迁移写进去的，缺"回迁 50"标记时会再迁一次——
        // 系统原生的基础值本来就是 50（选中图标上那 20 个百分点由载荷补）。
        assert_eq!(parsed.color.number("color.bg-hover-alpha"), Some(50));
        assert!(!parsed.color.border_on(), "旧配置没有边框开关，取默认关");
        assert!(parsed.color.bg_on(), "旧配置没有背景总开关，取默认开");
        assert_eq!(parsed.color.number("color.bg-default-alpha"), Some(0));
        assert_eq!(
            parsed.color.number("color.bg-selected-alpha"),
            Some(50),
            "旧配置的选中透明度迁到系统原生 50%"
        );
        assert_eq!(
            parsed.color.number("color.bg-attention-alpha"),
            Some(70),
            "旧配置的通知透明度迁到默认 70%"
        );
        assert_eq!(
            parsed.color.color("color.bg-default-on-dark"),
            defaults().color.color("color.bg-default-on-dark"),
            "旧配置缺默认背景色时取默认"
        );
    }

    /// 迁移只做一次：写过标记后，用户主动把选中/通知调回 0% 必须保留。
    #[test]
    fn alpha_defaults_migrate_once_and_keep_user_zero() {
        let mut legacy = legacy_defaults();
        legacy.truncate(ITEM_ALPHA_DEFAULTS);
        legacy[ITEM_SELECTED_ALPHA] = 0;
        legacy[ITEM_ATTENTION_ALPHA] = 0;
        let migrated = migrate(&legacy);
        assert_eq!(migrated.color.number("color.bg-selected-alpha"), Some(50));
        assert_eq!(migrated.color.number("color.bg-attention-alpha"), Some(70));

        // 迁移后再把值改成 0%（此时四个标记都已写出）：必须原样保留。
        let mut saved = legacy_defaults();
        saved[ITEM_SELECTED_ALPHA] = 0;
        saved[ITEM_ATTENTION_ALPHA] = 0;
        let parsed = migrate(&saved);
        assert_eq!(parsed.color.number("color.bg-selected-alpha"), Some(0));
        assert_eq!(parsed.color.number("color.bg-attention-alpha"), Some(0));
    }

    /// 悬停透明度迁移：上一轮改成了 70%，这一轮迁回 50%。
    #[test]
    fn hover_alpha_migrates_back_to_50_once() {
        let mut legacy = legacy_defaults();
        legacy.truncate(ITEM_HOVER_ALPHA_50);
        legacy[ITEM_HOVER_ALPHA] = 70;
        let migrated = migrate(&legacy);
        assert_eq!(
            migrated.color.number("color.bg-hover-alpha"),
            Some(50),
            "70% 迁回系统原生基础值 50%"
        );

        // 标记写过之后，用户主动调回 70% 必须保留。
        let mut saved = legacy_defaults();
        saved[ITEM_HOVER_ALPHA] = 70;
        let parsed = migrate(&saved);
        assert_eq!(
            parsed.color.number("color.bg-hover-alpha"),
            Some(70),
            "写过标记后尊重用户的 70%"
        );
    }

    /// 通知透明度迁移：老配置里的 100% 一次性换成 70%。
    #[test]
    fn attention_alpha_migrates_to_70_once() {
        let mut legacy = legacy_defaults();
        legacy.truncate(ITEM_ATTENTION_ALPHA_70);
        legacy[ITEM_ATTENTION_ALPHA] = 100;
        let migrated = migrate(&legacy);
        assert_eq!(
            migrated.color.number("color.bg-attention-alpha"),
            Some(70),
            "旧配置的 100% 迁到默认 70%"
        );

        let mut saved = legacy_defaults();
        saved[ITEM_ATTENTION_ALPHA] = 100;
        let parsed = migrate(&saved);
        assert_eq!(
            parsed.color.number("color.bg-attention-alpha"),
            Some(100),
            "写过标记后尊重用户的 100%"
        );
    }

    /// 图标区宽度默认 33%，老配置里的 50 一次性迁到 33。
    ///
    /// 宽度在着色块的第 6 个数值槽（`NUMBER_SLOTS` 的 `N_WIDTH = 5`），
    /// 所以下标是 `着色块起点 + 布尔项数 + 5`。
    #[test]
    fn region_width_defaults_to_33_and_migrates_once() {
        const WIDTH_SLOT: usize = ITEM_COLOR_BASE + ColorSettings::COUNT + 5;
        assert_eq!(
            defaults().color.number("color.region-width"),
            Some(33),
            "默认宽度 33%"
        );

        // 迁移前的配置：宽度是旧默认 50，且没有 33% 标记（截到标记之前）。
        let mut legacy = legacy_defaults();
        legacy.truncate(ITEM_WIDTH_33);
        legacy[WIDTH_SLOT] = 50;
        let migrated = migrate(&legacy);
        assert_eq!(
            migrated.color.number("color.region-width"),
            Some(33),
            "旧默认 50 迁到 33"
        );

        // 用户手动调过的 30 不能被迁移覆盖（真机实测存在这种配置）。
        let mut own = legacy_defaults();
        own.truncate(ITEM_WIDTH_33);
        own[WIDTH_SLOT] = 30;
        assert_eq!(
            migrate(&own).color.number("color.region-width"),
            Some(30),
            "用户手动值 30 必须保留"
        );

        // 标记写过之后，用户主动拖回 50 必须保留。
        let mut back = legacy_defaults();
        back[WIDTH_SLOT] = 50;
        assert_eq!(
            migrate(&back).color.number("color.region-width"),
            Some(50),
            "写过标记后尊重用户的 50%"
        );
    }

    /// 图标区起点：schema 1 旧默认「左侧」一次性迁到「跟随系统」，显式「居中」保留。
    #[test]
    fn legacy_anchor_left_migrates_to_follow_and_center_kept() {
        const ANCHOR_SLOT: usize = ITEM_COLOR_BASE + ColorSettings::COUNT + 4;
        let mut values = legacy_defaults();
        values[ANCHOR_SLOT] = 0; // 旧数组：左侧（旧默认）
        assert_eq!(
            choice_value(&migrate(&values).color, "color.region-anchor"),
            Some("follow")
        );

        let mut values = legacy_defaults();
        values[ANCHOR_SLOT] = 1; // 旧数组：居中
        assert_eq!(
            choice_value(&migrate(&values).color, "color.region-anchor"),
            Some("center")
        );
    }

    /// 图标边框透明度：默认 50/50；老配置缺项取默认。
    #[test]
    fn border_alpha_defaults_and_round_trip() {
        let defaults = defaults();
        assert_eq!(defaults.color.number("color.border-hover-alpha"), Some(50));
        assert_eq!(
            defaults.color.number("color.border-selected-alpha"),
            Some(50)
        );

        let mut legacy = legacy_defaults();
        legacy.truncate(ITEM_BORDER_HOVER_ALPHA);
        let old = migrate(&legacy);
        assert_eq!(old.color.number("color.border-hover-alpha"), Some(50));
        assert_eq!(old.color.number("color.border-selected-alpha"), Some(50));

        let mut values = legacy_defaults();
        values[ITEM_BORDER_HOVER_ALPHA] = 30;
        values[ITEM_BORDER_SELECTED_ALPHA] = 80;
        let parsed = migrate(&values);
        assert_eq!(parsed.color.number("color.border-hover-alpha"), Some(30));
        assert_eq!(parsed.color.number("color.border-selected-alpha"), Some(80));
    }

    /// 老配置（只到主题色）读进来：新项取默认，不判损坏。
    #[test]
    fn legacy_config_without_new_items_uses_defaults() {
        let mut values = legacy_defaults();
        values.truncate(ITEM_ACCENT);
        let parsed = migrate(&values);
        assert!(parsed.app.autostart, "缺项时开机自启动默认开");
        assert_eq!(
            parsed.app.close_action,
            CloseAction::HideToTray.index(),
            "缺项时关窗行为默认隐藏到托盘"
        );
        assert_eq!(parsed.appearance.theme, 0, "缺项时主题默认跟随系统");
        assert_eq!(
            parsed.app.tray_single,
            TrayAction::None.index(),
            "缺项时左键单击取栏匠默认（无操作）"
        );
        assert_eq!(
            parsed.app.tray_double,
            TrayAction::Open.index(),
            "缺项时左键双击取栏匠默认（打开软件界面）"
        );
        assert!(parsed.app.start_minimized, "缺项时启动时最小化默认开");
    }

    /// 显式写成「关」的旧配置不能被升级改成「开」。
    #[test]
    fn explicit_off_autostart_is_preserved() {
        let mut values = legacy_defaults();
        values[ITEM_AUTOSTART] = 0;
        values[ITEM_START_MINIMIZED] = 0;
        let parsed = migrate(&values);
        assert!(!parsed.app.autostart, "用户明确关掉的自启必须保持关");
        assert!(
            !parsed.app.start_minimized,
            "用户明确关掉的最小化必须保持关"
        );
    }

    /// 手工改坏的下标按默认值处理，不能让界面出现一个不存在的行为。
    #[test]
    fn broken_close_action_falls_back_to_hide() {
        let mut values = legacy_defaults();
        values[ITEM_CLOSE_ACTION] = 99;
        assert_eq!(
            migrate(&values).app.close_action,
            CloseAction::HideToTray.index()
        );
    }

    /// 越界的主题色 / 主题夹回选项表范围。
    #[test]
    fn accent_and_theme_are_clamped() {
        let mut values = legacy_defaults();
        values[ITEM_ACCENT] = 99;
        values[ITEM_THEME] = 99;
        let parsed = migrate(&values);
        assert_eq!(parsed.appearance.accent, Accent::Pink.index());
        assert_eq!(parsed.appearance.theme, ThemeChoice::Custom.index());
    }

    /// 托盘两项动作：新槽位优先；旧配置按旧的「托盘左键动作」映射；越界按无操作。
    #[test]
    fn tray_actions_migrate_old_choice() {
        // 旧配置长度（缺末尾两项）：旧槽 0 = 单击模式 → 单击打开 / 双击无操作。
        let mut legacy = legacy_defaults();
        legacy.truncate(ITEM_TRAY_SINGLE);
        legacy[ITEM_TRAY_CLICK] = 0;
        let migrated = migrate(&legacy);
        assert_eq!(migrated.app.tray_single, TrayAction::Open.index());
        assert_eq!(migrated.app.tray_double, TrayAction::None.index());

        // 旧槽 1 = 双击模式 → 单击无操作 / 双击打开。
        legacy[ITEM_TRAY_CLICK] = 1;
        let migrated = migrate(&legacy);
        assert_eq!(migrated.app.tray_single, TrayAction::None.index());
        assert_eq!(migrated.app.tray_double, TrayAction::Open.index());

        // 新配置里显式写的值优先于旧槽位。
        let mut both = legacy_defaults();
        both[ITEM_TRAY_CLICK] = 1;
        both[ITEM_TRAY_SINGLE] = TrayAction::Open.index();
        both[ITEM_TRAY_DOUBLE] = TrayAction::Open.index();
        let parsed = migrate(&both);
        assert_eq!(parsed.app.tray_single, TrayAction::Open.index());
        assert_eq!(parsed.app.tray_double, TrayAction::Open.index());

        // 手工改坏的越界值按无操作处理。
        both[ITEM_TRAY_DOUBLE] = 99;
        assert_eq!(migrate(&both).app.tray_double, TrayAction::None.index());
    }

    /// 旧的两项配置文件读进来：两项按原值，其余取默认——不判损坏、不清空。
    #[test]
    fn legacy_two_item_config_keeps_values_and_defaults_color() {
        let parsed = migrate(&[0, 1]);
        assert!(!parsed.taskbar.unmerge);
        assert!(parsed.taskbar.hide_labels);
        assert_eq!(
            parsed.color,
            defaults().color,
            "着色项缺失时取栏匠自己的默认"
        );
    }

    /// 没有文件：默认值 + Missing。
    #[test]
    fn load_missing_file_yields_defaults() {
        let path = unique("missing").join("config.json");
        let (settings, outcome) = load(&path);
        assert_eq!(settings, defaults());
        assert_eq!(outcome, LoadOutcome::Missing);
    }

    /// 落盘后再读回来必须一模一样，文件是 schema 2。
    #[test]
    fn save_then_load_roundtrip() {
        let dir = unique("roundtrip");
        let path = dir.join("config.json");
        let mut settings = defaults();
        settings.taskbar.hide_labels = false;
        settings.app.autostart = false;
        settings.color.set_number("color.interval", 2000).unwrap();
        save(&path, 3, &settings).expect("落盘必须成功");

        let text = std::fs::read_to_string(&path).expect("文件可读");
        assert!(text.contains("\"schema\":2"), "必须是 schema 2：{text}");
        assert!(!text.contains("\"values\""), "不得再写位置数组");

        let (loaded, outcome) = load(&path);
        assert_eq!(loaded, settings);
        assert_eq!(outcome, LoadOutcome::Ok { migrated: false });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 旧文件（schema 1）：读一次、迁移、立刻写回 schema 2。
    #[test]
    fn legacy_file_is_migrated_and_rewritten() {
        let dir = unique("legacy");
        let path = dir.join("config.json");
        let values = legacy_defaults();
        let text = format!(
            "{{\"schema\":1,\"version\":3,\"values\":[{}]}}\n",
            values
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        std::fs::create_dir_all(&dir).expect("建临时目录");
        std::fs::write(&path, &text).expect("写旧配置");

        let (settings, outcome) = load(&path);
        assert_eq!(outcome, LoadOutcome::Ok { migrated: true });
        assert_eq!(settings, defaults());

        let rewritten = std::fs::read_to_string(&path).expect("文件可读");
        assert!(
            rewritten.contains("\"schema\":2"),
            "迁移后必须写回 schema 2：{rewritten}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 坏文件：备份为 `.bak`，用默认值启动，不崩溃。
    #[test]
    fn corrupt_file_falls_back_to_defaults_and_keeps_backup() {
        let dir = unique("corrupt");
        let path = dir.join("config.json");
        std::fs::create_dir_all(&dir).expect("建临时目录");
        std::fs::write(&path, "{ not json").expect("写坏配置");
        let (settings, outcome) = load(&path);
        assert_eq!(settings, defaults());
        let LoadOutcome::Corrupt { backup } = outcome else {
            panic!("坏文件必须报 Corrupt");
        };
        let backup = backup.expect("必须留下备份");
        assert!(backup.exists(), "备份文件必须存在");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
