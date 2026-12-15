//! 栏匠自己的配置项，落盘走共享壳（[`wb_shell::config_store`]）。
//!
//! 落盘是**位置数组**，前两项见 [`ITEM_UNMERGE`] / [`ITEM_HIDE_LABELS`]，
//! 其后紧跟着色功能的布尔项（顺序由 [`ColorSettings`] 决定，见
//! [`wb_recolor::settings::ColorSwitch::ALL`]）。
//!
//! 数组长度与顺序一旦发布就不可变，新增项只能追加在尾部——否则旧配置文件里
//! 的下标会整体错位，用户升级后会发现"我明明关了的开关自己开了"。
//!
//! 键名、选项与默认值来自 [`wb_ui::app_settings`]：随影用的是同一份定义，
//! 本文件只负责"这些值怎么落盘"。
//!
//! 注意总开关**默认关闭**：功能装好不等于启用，用户显式打开才动系统。
//! （着色项里总开关默认关，图标边框也默认关，其余默认开，这样一打开总开关就是一套合理配置。）

use std::path::Path;

use wb_core::SbResult;
use wb_recolor::settings::{
    ColorSettings, ColorSwitch, ATTENTION_ALPHA_DEFAULT, HOVER_ALPHA_DEFAULT,
    SELECTED_ALPHA_DEFAULT,
};
use wb_shell::config_store;
use wb_ui::app_settings;
pub use wb_ui::app_settings::{
    accent_index, accent_key, theme_index, theme_key, Accent, CloseAction, ThemeChoice, TrayAction,
};

/// 下标 0：「任务栏按钮不合并」开关。
pub const ITEM_UNMERGE: usize = 0;

/// 下标 1：「隐藏任务栏标签」开关。
pub const ITEM_HIDE_LABELS: usize = 1;

/// 着色布尔项的起始下标；其后顺序与 [`wb_recolor::settings::ColorSwitch::ALL`] 一致。
pub const ITEM_COLOR_BASE: usize = 2;

/// 主题色（强调色）的下标。
///
/// 着色块按**旧宽度**（8 个分项色）落盘，否则旧配置里排在后面的主题色等项会
/// 整体错位；新增的「图标背景·悬停」两色追加在整个数组末尾（见 [`ITEM_HOVER_DARK`]）。
pub const ITEM_ACCENT: usize = ITEM_COLOR_BASE + ColorSettings::LEGACY_TOTAL_COUNT;

/// 开机自启动的下标。
///
/// 与主题色同理**追加在尾部**：老配置读进来时这一项缺失、取新默认值（开）。
pub const ITEM_AUTOSTART: usize = ITEM_ACCENT + 1;

/// 「关闭功能窗口时怎么做」的下标。追加在尾部，缺项取默认（隐藏到托盘）。
pub const ITEM_CLOSE_ACTION: usize = ITEM_AUTOSTART + 1;

/// 「窗口主题」的下标。追加在尾部，缺项取默认（跟随系统）。
pub const ITEM_THEME: usize = ITEM_CLOSE_ACTION + 1;

/// 旧「托盘左键动作」的下标（0 单击模式 / 1 双击模式）。
///
/// 槽位保留以保证数组布局不变，只用于从旧配置迁移到新增的两项。
pub const ITEM_TRAY_CLICK: usize = ITEM_THEME + 1;

/// 「启动时最小化」的下标。追加在尾部，缺项取默认（开）。
pub const ITEM_START_MINIMIZED: usize = ITEM_TRAY_CLICK + 1;

/// 「图标背景·悬停 · 暗底」的下标（追加在整个配置数组末尾）。
pub const ITEM_HOVER_DARK: usize = ITEM_START_MINIMIZED + 1;

/// 「图标背景·悬停 · 亮底」的下标（同上）。
pub const ITEM_HOVER_LIGHT: usize = ITEM_HOVER_DARK + 1;

/// 「图标背景·悬停透明度」的下标（追加在整个配置数组末尾，默认 50%；
/// 悬停在已选中图标上时由载荷运行时 +20，封顶 100%）。
pub const ITEM_HOVER_ALPHA: usize = ITEM_HOVER_LIGHT + 1;

/// 「图标背景·默认 · 暗底 / 亮底」的下标（追加）。
pub const ITEM_DEFAULT_DARK: usize = ITEM_HOVER_ALPHA + 1;
/// 「图标背景·默认 · 亮底」的下标。
pub const ITEM_DEFAULT_LIGHT: usize = ITEM_DEFAULT_DARK + 1;

/// 「图标背景·选中 · 暗底 / 亮底」的下标（追加）。
pub const ITEM_SELECTED_BG_DARK: usize = ITEM_DEFAULT_LIGHT + 1;
/// 「图标背景·选中 · 亮底」的下标。
pub const ITEM_SELECTED_BG_LIGHT: usize = ITEM_SELECTED_BG_DARK + 1;

/// 「图标背景·通知 · 暗底 / 亮底」的下标（追加）。
pub const ITEM_ATTENTION_DARK: usize = ITEM_SELECTED_BG_LIGHT + 1;
/// 「图标背景·通知 · 亮底」的下标。
pub const ITEM_ATTENTION_LIGHT: usize = ITEM_ATTENTION_DARK + 1;

/// 「图标边框 · 悬停 · 暗底 / 亮底」的下标（追加）。
pub const ITEM_BORDER_HOVER_DARK: usize = ITEM_ATTENTION_LIGHT + 1;
/// 「图标边框 · 悬停 · 亮底」的下标。
pub const ITEM_BORDER_HOVER_LIGHT: usize = ITEM_BORDER_HOVER_DARK + 1;

/// 「图标边框 · 选中 · 暗底 / 亮底」的下标（追加）。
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
///
/// 必须与 [`ITEM_ALPHA_DEFAULTS`] 分开：那次的标记早就写成 1 了，复用它会让
/// 新默认值永远轮不到老配置（2026-12-07 实测：改完常量，界面上还是 50%）。
pub const ITEM_HOVER_ALPHA_70: usize = ITEM_ALPHA_DEFAULTS + 1;

/// 「通知透明度已迁到 70%」标记；老配置缺项时执行一次迁移。
///
/// 同样必须独立：复用旧标记会让新默认值永远轮不到已经迁移过的配置。
pub const ITEM_ATTENTION_ALPHA_70: usize = ITEM_HOVER_ALPHA_70 + 1;

/// 「悬停透明度已迁回 50%」标记；老配置缺项时执行一次迁移。
///
/// 上一轮把基础值改成了 70%，但系统原生分两种：未选中图标 50%、已选中图标 70%
/// （那 20 个百分点由载荷在运行时补）。所以基础值要迁回 50%。
pub const ITEM_HOVER_ALPHA_50: usize = ITEM_ATTENTION_ALPHA_70 + 1;

/// 「图标边框·悬停透明度」的下标（追加，默认 50%；悬停已选中图标时载荷 +20）。
pub const ITEM_BORDER_HOVER_ALPHA: usize = ITEM_HOVER_ALPHA_50 + 1;

/// 「图标边框·选中透明度」的下标（追加，默认 50%）。
pub const ITEM_BORDER_SELECTED_ALPHA: usize = ITEM_BORDER_HOVER_ALPHA + 1;

/// 「图标区宽度已迁到 33%」标记；老配置缺项时执行一次迁移。
///
/// 2026-12-08 用户把默认宽度从 50% 改成 33%。老配置里存着当时默认的 50，
/// 用户自己真调过 50 的也认不出区别，所以统一迁一次；写过标记之后尊重用户选择。
pub const ITEM_WIDTH_33: usize = ITEM_BORDER_SELECTED_ALPHA + 1;

/// 「左键单击托盘图标」的下标（追加在末尾；缺项按旧设置迁移）。
pub const ITEM_TRAY_SINGLE: usize = ITEM_WIDTH_33 + 1;

/// 「左键双击托盘图标」的下标（追加在末尾；缺项按旧设置迁移）。
pub const ITEM_TRAY_DOUBLE: usize = ITEM_TRAY_SINGLE + 1;

/// 配置项数（落盘数组长度）。
pub const ITEM_COUNT: usize = ITEM_TRAY_DOUBLE + 1;

/// 默认主题色下标。
pub const DEFAULT_ACCENT: i64 = app_settings::DEFAULT_ACCENT.index();

/// 默认主题下标。
pub const DEFAULT_THEME: i64 = app_settings::DEFAULT_THEME.index();

/// 栏匠的配置值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// 任务栏按钮不合并。
    pub unmerge: bool,
    /// 隐藏任务栏按钮上的标签。
    pub hide_labels: bool,
    /// 着色功能的布尔项。
    pub color: ColorSettings,
    /// 主题色下标（见 [`Accent`]）。
    pub accent: i64,
    /// 开机自启动。
    pub autostart: bool,
    /// 关闭功能窗口时的行为。
    pub close_action: CloseAction,
    /// 窗口主题下标（见 [`ThemeChoice`]）。
    pub theme: i64,
    /// 左键单击托盘图标。
    pub tray_single: TrayAction,
    /// 左键双击托盘图标。
    pub tray_double: TrayAction,
    /// 启动时最小化（只进托盘）。
    pub start_minimized: bool,
}

impl Default for Settings {
    /// 栏匠的产品默认值（2026-12-02 用户指定，**只属于栏匠**，随影不受影响）。
    ///
    /// 以用户当时正在使用的配置为基线：任务栏不合并 + 隐藏标签、着色总开关开、
    /// 采样间隔 1000ms、图标区宽度 33%（2026-12-08 用户指定，原 50）、
    /// 托盘左键动作默认「单击无操作 / 双击打开软件界面」（2026-12-15 用户指定）。
    fn default() -> Self {
        let mut color = ColorSettings::default();
        color.set(ColorSwitch::Enabled, true);
        let _ = color.set_number("color.interval", 1000);
        let _ = color.set_number("color.region-width", 33);
        Self {
            unmerge: true,
            hide_labels: true,
            color,
            accent: DEFAULT_ACCENT,
            autostart: app_settings::DEFAULT_AUTOSTART,
            close_action: CloseAction::default(),
            theme: DEFAULT_THEME,
            tray_single: app_settings::DEFAULT_TRAY_SINGLE,
            tray_double: app_settings::DEFAULT_TRAY_DOUBLE,
            start_minimized: app_settings::DEFAULT_START_MINIMIZED,
        }
    }
}

impl Settings {
    /// 由位置数组还原配置；缺项按默认值处理。
    ///
    /// 缺项不做补齐写回：写回由调用方在用户改动时触发，避免启动即改写用户文件。
    ///
    /// 「开机自启动」「启动时最小化」缺失时取**新默认（开）**，而显式写成 0 的
    /// 仍然保持关——用户的明确选择不能被一次升级覆盖。
    #[must_use]
    pub fn from_values(values: &[i64]) -> Self {
        // 着色块只按旧宽度读：新颜色在数组末尾，不能挤进这个块，
        // 否则旧配置里的主题色、自启动等项会被读成颜色（v1.9.x 实测）。
        let defaults = Self::default();
        // 缺项按**栏匠自己的**默认值补齐，而不是共享的随影默认值。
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
        // 托盘点击两项：新配置以末尾两项为准；旧配置缺这两项时按旧的
        // 「托盘左键动作」映射（0 单击模式 → 单击打开/双击无操作；
        // 1 或缺失 → 单击无操作/双击打开，与栏匠旧默认一致）。
        let legacy = values.get(ITEM_TRAY_CLICK).copied().unwrap_or(1);
        let (legacy_single, legacy_double) = if legacy == 0 {
            (TrayAction::Open, TrayAction::None)
        } else {
            (TrayAction::None, TrayAction::Open)
        };
        let tray_single = values
            .get(ITEM_TRAY_SINGLE)
            .map_or(legacy_single, |value| TrayAction::from_index(*value));
        let tray_double = values
            .get(ITEM_TRAY_DOUBLE)
            .map_or(legacy_double, |value| TrayAction::from_index(*value));
        Self {
            unmerge: value_or(values.get(ITEM_UNMERGE), defaults.unmerge),
            hide_labels: value_or(values.get(ITEM_HIDE_LABELS), defaults.hide_labels),
            color,
            // 越界值夹回选项表范围：手工改坏的配置不该让界面显示一个不存在的颜色。
            accent: values
                .get(ITEM_ACCENT)
                .copied()
                .unwrap_or(defaults.accent)
                .clamp(0, Accent::Pink.index()),
            autostart: value_or(values.get(ITEM_AUTOSTART), defaults.autostart),
            close_action: CloseAction::from_index(
                values.get(ITEM_CLOSE_ACTION).copied().unwrap_or(0),
            ),
            // 越界值夹回选项表范围：手工改坏的配置不该让窗口显示一个不存在的主题。
            theme: values
                .get(ITEM_THEME)
                .copied()
                .unwrap_or(defaults.theme)
                .clamp(0, ThemeChoice::Custom.index()),
            tray_single,
            tray_double,
            start_minimized: value_or(values.get(ITEM_START_MINIMIZED), defaults.start_minimized),
        }
    }

    /// 序列化为位置数组（长度恒为 [`ITEM_COUNT`]）。
    #[must_use]
    pub fn to_values(self) -> Vec<i64> {
        // 着色块按旧宽度落盘；新增的颜色与透明度追加到数组末尾。
        let mut color_values = self.color.to_values();
        color_values.truncate(ColorSettings::LEGACY_TOTAL_COUNT);
        let color_at = |key: &str| i64::from(self.color.color(key).unwrap_or(0));
        let number_at = |key: &str| {
            self.color
                .number(key)
                .unwrap_or(wb_recolor::settings::BG_ALPHA_DEFAULT)
        };

        let mut values = vec![on_off(self.unmerge), on_off(self.hide_labels)];
        values.extend(color_values);
        values.push(self.accent);
        values.push(on_off(self.autostart));
        values.push(self.close_action.index());
        values.push(self.theme);
        // 旧槽位只保留布局兼容：仅「单击打开、双击无操作」记为旧单击模式，其余记为旧双击模式。
        let legacy_tray_click = if self.tray_single == TrayAction::Open
            && self.tray_double != TrayAction::Open
        {
            0
        } else {
            1
        };
        values.push(legacy_tray_click);
        values.push(on_off(self.start_minimized));
        // 悬停背景（旧版本已有）。
        values.push(color_at("color.bg-hover-on-dark"));
        values.push(color_at("color.bg-hover-on-light"));
        values.push(number_at("color.bg-hover-alpha"));
        // 四态背景的其余三态。
        values.push(color_at("color.bg-default-on-dark"));
        values.push(color_at("color.bg-default-on-light"));
        values.push(color_at("color.bg-selected-on-dark"));
        values.push(color_at("color.bg-selected-on-light"));
        values.push(color_at("color.bg-attention-on-dark"));
        values.push(color_at("color.bg-attention-on-light"));
        // 图标边框。
        values.push(color_at("color.border-hover-on-dark"));
        values.push(color_at("color.border-hover-on-light"));
        values.push(color_at("color.border-selected-on-dark"));
        values.push(color_at("color.border-selected-on-light"));
        values.push(number_at("color.bg-default-alpha"));
        values.push(number_at("color.bg-selected-alpha"));
        values.push(number_at("color.bg-attention-alpha"));
        values.push(i64::from(self.color.border_on()));
        values.push(i64::from(self.color.bg_on()));
        // 迁移标记：写 1 表示新默认值已生效，之后不再覆盖用户的 0%。
        values.push(1);
        // 悬停透明度 70% 的迁移标记（同上）。
        values.push(1);
        // 通知透明度 70% 的迁移标记（同上）。
        values.push(1);
        // 悬停透明度回迁 50% 的迁移标记（同上）。
        values.push(1);
        // 图标边框透明度（追加在最后；老配置缺项取默认 50%）。
        values.push(number_at("color.border-hover-alpha"));
        values.push(number_at("color.border-selected-alpha"));
        // 图标区宽度 33% 的迁移标记（同上）。
        values.push(1);
        // 左键单击 / 双击托盘图标（追加在最后；旧配置缺项按旧动作迁移）。
        values.push(self.tray_single.index());
        values.push(self.tray_double.index());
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

/// 缺项时取默认；显式写过就按写下的值。
fn value_or(value: Option<&i64>, default: bool) -> bool {
    value.map_or(default, |v| *v != 0)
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
    fn defaults_match_shared_definition() {
        assert_eq!(Settings::default(), Settings::from_values(&[]));
        let values = Settings::default().to_values();
        assert_eq!(values.len(), ITEM_COUNT, "落盘数组长度必须等于项数");
        assert_eq!(&values[..2], &[1, 1], "栏匠默认不合并按钮、隐藏标签");
        // 栏匠默认：着色总开关开，其余布尔项也开。
        assert_eq!(values[ITEM_COLOR_BASE], 1, "着色总开关默认开");
        let bools_end = ITEM_COLOR_BASE + ColorSettings::COUNT;
        assert!(
            values[ITEM_COLOR_BASE + 1..bools_end]
                .iter()
                .all(|v| *v == 1),
            "着色布尔子项默认全部打开"
        );
        let expected = Settings::default().color.to_values();
        assert_eq!(
            &values[bools_end..ITEM_ACCENT],
            &expected[ColorSettings::COUNT..ColorSettings::LEGACY_TOTAL_COUNT],
            "数值与 8 个颜色项必须按旧宽度原样落盘"
        );
        let defaults = Settings::default();
        assert_eq!(
            values[ITEM_HOVER_DARK],
            i64::from(defaults.color.color("color.bg-hover-on-dark").unwrap_or(0)),
            "悬停背景 · 暗底追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_HOVER_LIGHT],
            i64::from(defaults.color.color("color.bg-hover-on-light").unwrap_or(0)),
            "悬停背景 · 亮底追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_HOVER_ALPHA],
            defaults.color.number("color.bg-hover-alpha").unwrap_or(-1),
            "悬停背景透明度追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_DEFAULT_DARK],
            i64::from(
                defaults
                    .color
                    .color("color.bg-default-on-dark")
                    .unwrap_or(0)
            ),
            "默认背景 · 暗底追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_SELECTED_BG_LIGHT],
            i64::from(
                defaults
                    .color
                    .color("color.bg-selected-on-light")
                    .unwrap_or(0)
            ),
            "选中背景 · 亮底追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_ATTENTION_DARK],
            i64::from(defaults.color.color("color.bg-attention-on-dark").unwrap_or(0)),
            "通知背景 · 暗底追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_BORDER_HOVER_DARK],
            i64::from(
                defaults
                    .color
                    .color("color.border-hover-on-dark")
                    .unwrap_or(0)
            ),
            "边框 · 悬停 · 暗底追加在数组末尾"
        );
        assert_eq!(
            values[ITEM_BORDER_SELECTED_LIGHT],
            i64::from(
                defaults
                    .color
                    .color("color.border-selected-on-light")
                    .unwrap_or(0)
            ),
            "边框 · 选中 · 亮底追加在数组末尾"
        );
        assert_eq!(values[ITEM_DEFAULT_ALPHA], 0, "默认背景透明度默认 0%");
        assert_eq!(values[ITEM_SELECTED_ALPHA], 50, "选中背景透明度对齐系统 50%");
        assert_eq!(values[ITEM_ATTENTION_ALPHA], 70, "通知背景透明度默认 70%");
        assert_eq!(values[ITEM_BORDER_ON], 0, "图标边框默认关");
        assert_eq!(values[ITEM_BG_ON], 1, "图标背景默认开");
        assert_eq!(values[ITEM_ACCENT], DEFAULT_ACCENT, "主题色默认橙");
        assert_eq!(values[ITEM_AUTOSTART], 1, "开机自启动默认开");
        assert_eq!(values[ITEM_CLOSE_ACTION], 0, "关窗行为默认隐藏到托盘");
        assert_eq!(values[ITEM_THEME], DEFAULT_THEME, "主题默认跟随系统");
        assert_eq!(values[ITEM_TRAY_CLICK], 1, "旧动作槽位保留布局兼容");
        assert_eq!(values[ITEM_TRAY_SINGLE], 0, "左键单击默认无操作");
        assert_eq!(values[ITEM_TRAY_DOUBLE], 1, "左键双击默认打开软件界面");
        assert_eq!(values[ITEM_START_MINIMIZED], 1, "启动时最小化默认开");
    }

    /// 开机自启动与关窗行为必须能原样往返，且未知键不许被猜成某个值。
    #[test]
    fn autostart_and_close_action_roundtrip() {
        let settings = Settings {
            autostart: false,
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

    /// 旧版（8 个分项色、34 项）配置：主题色等尾部项必须保持原位，不能被读成颜色。
    #[test]
    fn legacy_config_keeps_tail_items_after_hover_colors_added() {
        let mut values = Settings::default().to_values();
        values.truncate(ITEM_HOVER_DARK); // 去掉末尾两个悬停色 = 旧版长度
        let parsed = Settings::from_values(&values);
        let defaults = Settings::default();
        assert_eq!(parsed.accent, defaults.accent, "主题色不得被读成悬停色");
        assert_eq!(parsed.autostart, defaults.autostart, "自启动不得错位");
        assert_eq!(parsed.theme, defaults.theme, "主题不得错位");
        assert_eq!(parsed.tray_single, defaults.tray_single, "托盘动作不得错位");
        assert_eq!(parsed.tray_double, defaults.tray_double, "托盘动作不得错位");
        assert!(parsed.start_minimized, "启动时最小化不得错位");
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
        let mut values = Settings::default().to_values();
        values.truncate(ITEM_HOVER_ALPHA + 1); // 旧版长度 37
        values[ITEM_HOVER_ALPHA] = 70;
        let parsed = Settings::from_values(&values);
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
            Settings::default().color.color("color.bg-default-on-dark"),
            "旧配置缺默认背景色时取默认"
        );
    }

    /// 迁移只做一次：写过标记后，用户主动把选中/通知调回 0% 必须保留。
    #[test]
    fn alpha_defaults_migrate_once_and_keep_user_zero() {
        // 旧配置（没有迁移标记）里残留 0%：加载后换成系统原生值。
        let mut legacy = Settings::default().to_values();
        legacy.truncate(ITEM_ALPHA_DEFAULTS);
        legacy[ITEM_SELECTED_ALPHA] = 0;
        legacy[ITEM_ATTENTION_ALPHA] = 0;
        let migrated = Settings::from_values(&legacy);
        assert_eq!(migrated.color.number("color.bg-selected-alpha"), Some(50));
        assert_eq!(migrated.color.number("color.bg-attention-alpha"), Some(70));

        // 迁移后用户把它们改回 0%，再次加载必须保持 0%。
        let mut saved = migrated.to_values();
        saved[ITEM_SELECTED_ALPHA] = 0;
        saved[ITEM_ATTENTION_ALPHA] = 0;
        let parsed = Settings::from_values(&saved);
        assert_eq!(parsed.color.number("color.bg-selected-alpha"), Some(0));
        assert_eq!(parsed.color.number("color.bg-attention-alpha"), Some(0));
    }

    /// 悬停透明度迁移：上一轮改成了 70%，这一轮迁回 50%。
    ///
    /// 系统原生其实分两种：悬停在未选中图标上 50%、悬停在已选中图标上 70%；
    /// 那 20 个百分点由载荷在运行时补，所以配置里只存基础值。
    #[test]
    fn hover_alpha_migrates_back_to_50_once() {
        // 上一轮迁过的配置（有 70% 标记、没有 50% 标记），文件里存的是 70%。
        let mut legacy = Settings::default().to_values();
        legacy.truncate(ITEM_HOVER_ALPHA_50);
        legacy[ITEM_HOVER_ALPHA] = 70;
        let migrated = Settings::from_values(&legacy);
        assert_eq!(
            migrated.color.number("color.bg-hover-alpha"),
            Some(50),
            "70% 迁回系统原生基础值 50%"
        );

        // 迁移后用户主动调回 70%，再次加载必须保持 70%。
        let mut saved = migrated.to_values();
        saved[ITEM_HOVER_ALPHA] = 70;
        let parsed = Settings::from_values(&saved);
        assert_eq!(
            parsed.color.number("color.bg-hover-alpha"),
            Some(70),
            "写过标记后尊重用户的 70%"
        );
    }

    /// 图标区宽度默认 33%，老配置里的 50 一次性迁到 33。
    #[test]
    fn region_width_defaults_to_33_and_migrates_once() {
        assert_eq!(
            Settings::default().color.number("color.region-width"),
            Some(33),
            "默认宽度 33%"
        );

        // 迁移前的配置：宽度是旧默认 50，且没有 33% 标记（截到标记之前）。
        let mut old = Settings::default();
        assert_eq!(old.color.set_number("color.region-width", 50), Some(true));
        let mut legacy = old.to_values();
        legacy.truncate(ITEM_WIDTH_33);
        let migrated = Settings::from_values(&legacy);
        assert_eq!(
            migrated.color.number("color.region-width"),
            Some(33),
            "旧默认 50 迁到 33"
        );

        // 用户手动调过的 30 不能被迁移覆盖（真机实测存在这种配置）。
        let mut own = Settings::default();
        assert_eq!(own.color.set_number("color.region-width", 30), Some(true));
        let mut own_values = own.to_values();
        own_values.truncate(ITEM_WIDTH_33);
        assert_eq!(
            Settings::from_values(&own_values)
                .color
                .number("color.region-width"),
            Some(30),
            "用户手动值 30 必须保留"
        );

        // 迁移后用户主动拖回 50（此时标记已在），再次加载必须保持 50。
        let mut back = migrated;
        assert_eq!(back.color.set_number("color.region-width", 50), Some(true));
        let parsed = Settings::from_values(&back.to_values());
        assert_eq!(
            parsed.color.number("color.region-width"),
            Some(50),
            "写过标记后尊重用户的 50%"
        );
    }

    /// 图标边框透明度：默认 50/50；老配置缺项取默认；新值能原样往返。
    #[test]
    fn border_alpha_defaults_and_round_trip() {
        let defaults = Settings::default();
        assert_eq!(
            defaults.color.number("color.border-hover-alpha"),
            Some(50)
        );
        assert_eq!(
            defaults.color.number("color.border-selected-alpha"),
            Some(50)
        );

        let mut s = Settings::default();
        assert_eq!(s.color.set_number("color.border-hover-alpha", 30), Some(true));
        assert_eq!(
            s.color.set_number("color.border-selected-alpha", 80),
            Some(true)
        );
        let parsed = Settings::from_values(&s.to_values());
        assert_eq!(parsed.color.number("color.border-hover-alpha"), Some(30));
        assert_eq!(
            parsed.color.number("color.border-selected-alpha"),
            Some(80)
        );

        // 上一版配置没有这两项：末尾缺失时取默认 50%。
        let mut legacy = s.to_values();
        legacy.truncate(ITEM_BORDER_HOVER_ALPHA);
        let old = Settings::from_values(&legacy);
        assert_eq!(old.color.number("color.border-hover-alpha"), Some(50));
        assert_eq!(old.color.number("color.border-selected-alpha"), Some(50));
    }

    /// 通知透明度迁移：老配置里的 100% 一次性换成 70%。
    #[test]
    fn attention_alpha_migrates_to_70_once() {
        // 迁移前的配置：没有 70% 标记，存的是旧默认 100%。
        let mut legacy = Settings::default().to_values();
        legacy.truncate(ITEM_ATTENTION_ALPHA_70);
        legacy[ITEM_ATTENTION_ALPHA] = 100;
        let migrated = Settings::from_values(&legacy);
        assert_eq!(
            migrated.color.number("color.bg-attention-alpha"),
            Some(70),
            "旧配置的 100% 迁到默认 70%"
        );

        // 迁移后用户主动调回 100%，再次加载必须保持 100%。
        let mut saved = migrated.to_values();
        saved[ITEM_ATTENTION_ALPHA] = 100;
        let parsed = Settings::from_values(&saved);
        assert_eq!(
            parsed.color.number("color.bg-attention-alpha"),
            Some(100),
            "写过标记后尊重用户的 100%"
        );
    }

    /// 老配置（只到主题色）读进来：新项取默认，不判损坏。
    #[test]
    fn legacy_config_without_new_items_uses_defaults() {
        let mut values = Settings::default().to_values();
        values.truncate(ITEM_ACCENT + 1);
        let parsed = Settings::from_values(&values);
        assert!(parsed.autostart, "缺项时开机自启动默认开");
        assert_eq!(
            parsed.close_action,
            CloseAction::HideToTray,
            "缺项时关窗行为默认隐藏到托盘"
        );
        assert_eq!(parsed.theme, DEFAULT_THEME, "缺项时主题默认跟随系统");
        assert_eq!(
            parsed.tray_single,
            TrayAction::None,
            "缺项时左键单击取栏匠默认（无操作）"
        );
        assert_eq!(
            parsed.tray_double,
            TrayAction::Open,
            "缺项时左键双击取栏匠默认（打开软件界面）"
        );
        assert!(parsed.start_minimized, "缺项时启动时最小化默认开");
    }

    /// 显式写成「关」的旧配置不能被升级改成「开」。
    #[test]
    fn explicit_off_autostart_is_preserved() {
        let mut values = Settings::default().to_values();
        values[ITEM_AUTOSTART] = 0;
        values[ITEM_START_MINIMIZED] = 0;
        let parsed = Settings::from_values(&values);
        assert!(!parsed.autostart, "用户明确关掉的自启必须保持关");
        assert!(!parsed.start_minimized, "用户明确关掉的最小化必须保持关");
    }

    /// 启动时最小化必须能原样往返。
    #[test]
    fn start_minimized_roundtrips() {
        let settings = Settings {
            start_minimized: false,
            ..Settings::default()
        };
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
    }

    /// 托盘两项动作必须能原样往返；未知键不许被猜成某个值；旧配置按旧选择迁移。
    #[test]
    fn tray_actions_roundtrip_and_migrate_old_choice() {
        assert_eq!(TrayAction::from_key("single"), None, "旧键不再认");
        assert_eq!(app_settings::tray_action_index("triple"), None);
        assert_eq!(
            app_settings::tray_action_index("open"),
            Some(TrayAction::Open.index())
        );
        let settings = Settings {
            tray_single: TrayAction::Open,
            tray_double: TrayAction::None,
            ..Settings::default()
        };
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        assert_eq!(TrayAction::from_index(settings.tray_single.index()).key(), "open");

        // 旧配置长度（缺末尾两项）：旧槽 0 = 单击模式 → 单击打开 / 双击无操作。
        let mut legacy = Settings::default().to_values();
        legacy.truncate(ITEM_TRAY_SINGLE);
        legacy[ITEM_TRAY_CLICK] = 0;
        let migrated = Settings::from_values(&legacy);
        assert_eq!(migrated.tray_single, TrayAction::Open);
        assert_eq!(migrated.tray_double, TrayAction::None);

        // 旧槽 1 = 双击模式 → 单击无操作 / 双击打开。
        legacy[ITEM_TRAY_CLICK] = 1;
        let migrated = Settings::from_values(&legacy);
        assert_eq!(migrated.tray_single, TrayAction::None);
        assert_eq!(migrated.tray_double, TrayAction::Open);

        // 新配置里显式写的值优先于旧槽位，不会被再次迁移覆盖。
        let mut both = Settings {
            tray_single: TrayAction::Open,
            tray_double: TrayAction::Open,
            ..Settings::default()
        }
        .to_values();
        both[ITEM_TRAY_CLICK] = 1;
        let parsed = Settings::from_values(&both);
        assert_eq!(parsed.tray_single, TrayAction::Open);
        assert_eq!(parsed.tray_double, TrayAction::Open);

        // 手工改坏的越界值按无操作处理。
        both[ITEM_TRAY_DOUBLE] = 99;
        assert_eq!(Settings::from_values(&both).tray_double, TrayAction::None);
        let mut corrupt = Settings::default().to_values();
        corrupt[ITEM_TRAY_SINGLE] = 99;
        assert_eq!(Settings::from_values(&corrupt).tray_single, TrayAction::None);
    }

    /// 主题必须能原样往返，未知键不许被猜成某个值。
    #[test]
    fn theme_roundtrips_and_rejects_unknown() {
        let settings = Settings {
            theme: theme_index("custom").expect("自定义是合法选项"),
            ..Settings::default()
        };
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        assert_eq!(theme_key(settings.theme), "custom");
        assert_eq!(theme_index("sepia"), None);
        // 手工改坏的配置夹回合法范围（99 夹到最后一档）。
        let mut values = Settings::default().to_values();
        values[ITEM_THEME] = 99;
        assert_eq!(
            Settings::from_values(&values).theme,
            ThemeChoice::Custom.index()
        );
    }

    /// 强调色落盘下标保持旧映射，新增粉色只占下标 4。
    #[test]
    fn accent_indices_keep_legacy_meaning() {
        assert_eq!(accent_index("orange"), Some(0));
        assert_eq!(accent_index("blue"), Some(1));
        assert_eq!(accent_index("green"), Some(2));
        assert_eq!(accent_index("purple"), Some(3));
        assert_eq!(accent_index("pink"), Some(4));
        assert_eq!(accent_index("teal"), None);
        let mut values = Settings::default().to_values();
        values[ITEM_ACCENT] = 99;
        assert_eq!(Settings::from_values(&values).accent, Accent::Pink.index());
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
        assert_eq!(
            parsed.color,
            Settings::default().color,
            "着色项缺失时取栏匠自己的默认"
        );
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
