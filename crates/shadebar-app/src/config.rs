//! 随影的用户配置：schema 2 结构化设置 + 旧格式（schema 1）迁移。
//!
//! # 设计
//!
//! * 运行时只有一份 [`Settings`]（与栏匠同一个结构，见 `wb-settings`）：
//!   颜色自适应、端色、外观、应用行为按节存放，读写都走字段访问。
//! * 落盘为单个 JSON 文件 `%LOCALAPPDATA%\ShadeBar\config.json`，形态为
//!   `{"schema":2,"version":N,"settings":{...}}`（见 `wb_settings::store`）。
//!   解析失败时回退默认值并把损坏文件改名为 `config.json.bak`（NFR-16），绝不崩溃。
//! * 旧文件是 `{"schema":1,"version":N,"values":[...]}` 的位置数组：
//!   [`migrate`] 是**唯一**一处「旧槽位 → 字段」的映射，只在升级时跑一次，
//!   迁移成功后立刻写回 schema 2。
//! * 回退旧版本会读到 `schema:2`：旧代码按「未知版本 → `.bak` 备份 + 默认值启动」
//!   处理——丢设置但不崩溃（已与用户确认接受）。
//!
//! # 为什么还留着 [`SettingKey`]
//!
//! 它只描述**旧位置数组**的下标，供迁移与迁移测试使用，不再参与日常读写。
//! 新增设置项直接加在 [`Settings`] 的字段上，不需要动这张表。

use std::path::{Path, PathBuf};

use wb_core::SbResult;
use wb_recolor::settings::{ColorSwitch, COLOR_FIELDS};
use wb_settings::{Settings, Taskbar};

/// 旧格式（schema 1）的槽位总数。
pub const SETTING_COUNT: usize = 77;

/// 旧格式的槽位编号。`as usize` 即数组下标；只用于迁移与迁移测试。
///
/// 未在 `migrate()` 里出现的变体是**占位**：旧文件按位置存值，
/// 删掉任何一个都会让后续槽位的下标错位，所以整份编号必须原样保留。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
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
    /// 全部 77 项，按落盘顺序。只有测试需要它（校验编号稠密且唯一）。
    #[cfg(test)]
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
}

/// 旧格式里「第 N 个分项色」对应的槽位，顺序与 [`COLOR_FIELDS`] 一致。
const COLOR_SLOTS: [(usize, SettingKey); 20] = [
    (0, SettingKey::S52),
    (1, SettingKey::S53),
    (2, SettingKey::S54),
    (3, SettingKey::S55),
    (4, SettingKey::S56),
    (5, SettingKey::S57),
    (6, SettingKey::S58),
    (7, SettingKey::S59),
    (8, SettingKey::S64),
    (9, SettingKey::S65),
    (10, SettingKey::S67),
    (11, SettingKey::S68),
    (12, SettingKey::S69),
    (13, SettingKey::S70),
    (14, SettingKey::S71),
    (15, SettingKey::S72),
    (16, SettingKey::S73),
    (17, SettingKey::S74),
    (18, SettingKey::S75),
    (19, SettingKey::S76),
];

/// 兼容读取的下限项数。
///
/// 旧 `config.json` 的数组可能短于当前 `SETTING_COUNT`（新增项追加在末尾），
/// 缺失的尾部按默认值补齐即可，不能因此判定文件损坏；过短的数组仍按损坏处理。
const MIN_LEGACY_COUNT: usize = 30;

/// 随影的产品默认值：颜色自适应默认开启、采样 1 秒、亮度阈值 500‰。
///
/// 任务栏两位必须为 `false`：随影没有「不合并 / 隐藏标签」功能，若沿用共享
/// 默认（`true`），运行时会把任务栏标签隐藏掉。
#[must_use]
pub fn defaults() -> Settings {
    let mut s = Settings {
        taskbar: Taskbar {
            unmerge: false,
            hide_labels: false,
        },
        ..Settings::default()
    };
    s.color.set(ColorSwitch::Enabled, true);
    s.color.set_number("color.interval", 1000);
    s.color.set_number("color.threshold", 500);
    s
}

/// 配置文件路径。
#[must_use]
pub fn path() -> PathBuf {
    wb_shell::config_store::config_path()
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
        backup: Option<PathBuf>,
    },
}

/// 从磁盘加载。旧格式（schema 1）读一次并立刻写回 schema 2。
#[must_use]
pub fn load() -> (Settings, LoadOutcome) {
    load_from(&path())
}

/// 从指定路径加载（单测用，绝不碰用户真实配置）。
fn load_from(path: &Path) -> (Settings, LoadOutcome) {
    match wb_settings::store::load(path) {
        wb_settings::LoadOutcome::Missing => (defaults(), LoadOutcome::Missing),
        wb_settings::LoadOutcome::Ok(doc) => (doc.settings, LoadOutcome::Ok { migrated: false }),
        wb_settings::LoadOutcome::Legacy(text) => match migrate_text(&text) {
            Some(settings) => {
                // 迁移成功立刻写回：下次启动不再走旧格式。
                if let Err(e) = save(&settings, 1, path) {
                    note(&format!("config migrated but save failed: {e}"));
                }
                (settings, LoadOutcome::Ok { migrated: true })
            }
            None => {
                note("config legacy shape unreadable, fallback to defaults");
                (
                    defaults(),
                    LoadOutcome::Corrupt {
                        backup: wb_settings::store::backup(path),
                    },
                )
            }
        },
        wb_settings::LoadOutcome::Corrupt { backup } => {
            let where_ = backup.as_ref().map_or_else(
                || "backup failed".to_string(),
                |p| format!("backup={}", p.display()),
            );
            note(&format!("config corrupted, fallback to defaults; {where_}"));
            (defaults(), LoadOutcome::Corrupt { backup })
        }
    }
}

/// 解析旧格式文本并迁移。
fn migrate_text(text: &str) -> Option<Settings> {
    let parsed = wb_shell::config_store::parse(text, MIN_LEGACY_COUNT, SETTING_COUNT)?;
    Some(migrate(&parsed.values))
}

/// 旧位置数组 → 结构化设置。
///
/// **这是唯一一处「旧槽位 → 字段」的映射**，只在升级时跑一次；
/// 日常读写全部走 [`Settings`] 的字段与 `ColorSettings` 的键访问器。
#[must_use]
pub fn migrate(values: &[i64]) -> Settings {
    let mut s = defaults();
    let get = |key: SettingKey| values.get(key.index()).copied();
    let has = |key: SettingKey| values.len() > key.index();

    // 布尔项。
    for (key, switch) in [
        (SettingKey::S01, ColorSwitch::Enabled),
        (SettingKey::S11, ColorSwitch::Follow),
        (SettingKey::S30, ColorSwitch::Time),
        (SettingKey::S31, ColorSwitch::Date),
        (SettingKey::S32, ColorSwitch::Tray),
        (SettingKey::S33, ColorSwitch::Indicator),
        (SettingKey::S48, ColorSwitch::RegionClock),
        (SettingKey::S49, ColorSwitch::RegionTray),
        (SettingKey::S50, ColorSwitch::RegionIcons),
    ] {
        if let Some(v) = get(key) {
            s.color.set(switch, v != 0);
        }
    }
    // 数值项（`set_number` 自带范围钳制）。
    for (key, target) in [
        (SettingKey::S12, "color.threshold"),
        (SettingKey::S16, "color.interval"),
        (SettingKey::S18, "color.smoothing"),
        (SettingKey::S60, "color.alpha"),
        (SettingKey::S21, "color.region-width"),
    ] {
        if let Some(v) = get(key) {
            let _ = s.color.set_number(target, v);
        }
    }
    // 两个下拉。
    if let Some(v) = get(SettingKey::S47) {
        let _ = s
            .color
            .set_choice("color.mode", if v == 0 { "per-region" } else { "global" });
    }
    if let Some(v) = get(SettingKey::S20) {
        // schema 1 只有「左 / 中」两态：旧默认「左侧」（0）一次性迁到新默认
        // 「跟随系统」，显式「居中」保留；迁移后立刻改写 schema 2。
        let _ = s.color.set_choice(
            "color.region-anchor",
            if v == 0 { "follow" } else { "center" },
        );
    }
    // 二十个分项色：旧值可能带半透明 alpha，颜色项一律收回不透明。
    for (slot, key) in COLOR_SLOTS {
        if let Some(v) = get(key) {
            let _ = s
                .color
                .set_color(COLOR_FIELDS[slot].0, (v as u32) | 0xFF00_0000);
        }
    }
    // 其余透明度。
    for (key, target) in [
        (SettingKey::S66, "color.bg-hover-alpha"),
        (SettingKey::S77, "color.bg-default-alpha"),
        (SettingKey::S78, "color.bg-selected-alpha"),
        (SettingKey::S79, "color.bg-attention-alpha"),
        (SettingKey::S84, "color.border-hover-alpha"),
        (SettingKey::S85, "color.border-selected-alpha"),
    ] {
        if let Some(v) = get(key) {
            let _ = s.color.set_number(target, v);
        }
    }
    if let Some(v) = get(SettingKey::S80) {
        s.color.set_border_on(v != 0);
    }
    // 端色：旧值可能是半透明，端色一律不透明。
    if let Some(v) = get(SettingKey::S13) {
        s.endpoints.custom = v != 0;
    }
    if let Some(v) = get(SettingKey::S14) {
        s.endpoints.dark = (v as u32) | 0xFF00_0000;
    }
    if let Some(v) = get(SettingKey::S15) {
        s.endpoints.light = (v as u32) | 0xFF00_0000;
    }
    // 外观。
    if let Some(v) = get(SettingKey::S61) {
        s.appearance.accent = v;
    }
    if let Some(v) = get(SettingKey::S62) {
        s.appearance.theme = v;
    }
    // 应用行为。S-41 旧值三档：只有 1 表示「退出程序」，其余都按隐藏到托盘。
    if let Some(v) = get(SettingKey::S02) {
        s.app.autostart = v != 0;
    }
    if let Some(v) = get(SettingKey::S03) {
        s.app.start_minimized = v != 0;
    }
    if let Some(v) = get(SettingKey::S41) {
        s.app.close_action = i64::from(v == 1);
    }
    if let Some(v) = get(SettingKey::S87) {
        s.app.tray_single = i64::from(v != 0);
    }
    if let Some(v) = get(SettingKey::S88) {
        s.app.tray_double = i64::from(v != 0);
    }

    // 一次性迁移：与旧 `from_parsed` 逐条一致，判据是「缺哪个标记项」，
    // 不能用 `len < SETTING_COUNT`，否则每次加项都会重跑、覆盖用户选择。
    if !has(SettingKey::S83) {
        // 悬停 70% → 50%（系统原生：未选中 50%，已选中 +20 由载荷补）。
        let _ = s.color.set_number("color.bg-hover-alpha", 50);
    } else if !has(SettingKey::S81) {
        // 更老的配置：悬停 50% → 70%。
        let _ = s.color.set_number("color.bg-hover-alpha", 70);
    }
    if !has(SettingKey::S82) {
        // 选中 0% → 50%、通知 0% → 70%。
        let _ = s.color.set_number("color.bg-selected-alpha", 50);
        let _ = s.color.set_number("color.bg-attention-alpha", 70);
    }
    if !has(SettingKey::S86) && get(SettingKey::S21) == Some(50) {
        // 图标区宽度 50% → 33%；只迁恰好等于旧默认的配置。
        let _ = s.color.set_number("color.region-width", 33);
    }
    if !has(SettingKey::S87) {
        // 旧 S-63：0 = 单击模式、1 = 双击模式。
        let old_double = get(SettingKey::S63) == Some(1);
        s.app.tray_single = i64::from(!old_double);
        s.app.tray_double = i64::from(old_double);
    }
    s
}

/// 落盘到指定路径（原子替换：先写 `.tmp` 再改名）。
///
/// # Errors
///
/// 目录不可建或文件不可写时返回 [`SbError::PathNotWritable`]。
pub fn save(settings: &Settings, version: u64, path: &Path) -> SbResult<()> {
    wb_settings::store::save_atomic(path, &wb_settings::store::encode(version, settings))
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
    use wb_recolor::settings::ColorSwitch;

    /// 旧格式的完整默认值数组：按旧 `SettingMeta` 的默认值填满 77 项。
    fn legacy_defaults() -> Vec<i64> {
        let mut v = vec![0i64; SETTING_COUNT];
        v[SettingKey::S01.index()] = 1;
        v[SettingKey::S02.index()] = 1;
        v[SettingKey::S03.index()] = 1;
        v[SettingKey::S12.index()] = 500;
        v[SettingKey::S16.index()] = 1000;
        v[SettingKey::S17.index()] = 3;
        v[SettingKey::S18.index()] = 300;
        v[SettingKey::S21.index()] = 33;
        v[SettingKey::S41.index()] = 0;
        v[SettingKey::S45.index()] = 2;
        v[SettingKey::S48.index()] = 1;
        v[SettingKey::S49.index()] = 1;
        v[SettingKey::S50.index()] = 1;
        v[SettingKey::S60.index()] = 45;
        v[SettingKey::S61.index()] = 0;
        v[SettingKey::S62.index()] = 0;
        v[SettingKey::S66.index()] = 50;
        v[SettingKey::S77.index()] = 0;
        v[SettingKey::S78.index()] = 50;
        v[SettingKey::S79.index()] = 70;
        v[SettingKey::S84.index()] = 50;
        v[SettingKey::S85.index()] = 50;
        v[SettingKey::S87.index()] = 0;
        v[SettingKey::S88.index()] = 1;
        for switch in [
            ColorSwitch::Time,
            ColorSwitch::Date,
            ColorSwitch::Tray,
            ColorSwitch::Indicator,
            ColorSwitch::Follow,
            ColorSwitch::RegionClock,
            ColorSwitch::RegionTray,
            ColorSwitch::RegionIcons,
        ] {
            let key = match switch {
                ColorSwitch::Follow => SettingKey::S11,
                ColorSwitch::Time => SettingKey::S30,
                ColorSwitch::Date => SettingKey::S31,
                ColorSwitch::Tray => SettingKey::S32,
                ColorSwitch::Indicator => SettingKey::S33,
                ColorSwitch::RegionClock => SettingKey::S48,
                ColorSwitch::RegionTray => SettingKey::S49,
                ColorSwitch::RegionIcons => SettingKey::S50,
                ColorSwitch::Enabled => SettingKey::S01,
            };
            v[key.index()] = 1;
        }
        // 二十个分项色的默认：交替白/黑。
        for (slot, key) in COLOR_SLOTS {
            let argb = if slot % 2 == 0 {
                0xFFFF_FFFF
            } else {
                0xFF00_0000
            };
            v[key.index()] = argb;
        }
        v
    }

    /// 产品默认值：颜色开、1 秒采样、阈值 500‰，任务栏两位必须关。
    #[test]
    fn defaults_match_product_expectations() {
        let s = defaults();
        assert!(s.color.get(ColorSwitch::Enabled), "颜色自适应默认开");
        assert_eq!(s.color.number("color.interval"), Some(1000));
        assert_eq!(s.color.number("color.threshold"), Some(500));
        assert_eq!(s.color.number("color.smoothing"), Some(300));
        assert_eq!(s.color.number("color.alpha"), Some(45));
        assert_eq!(s.color.number("color.region-width"), Some(33));
        assert!(s.app.autostart);
        assert!(s.app.start_minimized);
        assert_eq!(s.app.tray_single, 0, "左键单击默认无操作");
        assert_eq!(s.app.tray_double, 1, "左键双击默认打开界面");
        assert!(!s.taskbar.unmerge, "随影没有任务栏功能，不得隐藏标签");
        assert!(!s.taskbar.hide_labels);
    }

    /// 图标区起点：schema 1 旧默认「左侧」一次性迁到「跟随系统」，显式「居中」保留。
    #[test]
    fn legacy_anchor_left_migrates_to_follow_and_center_kept() {
        let mut v = legacy_defaults();
        v[SettingKey::S20.index()] = 0; // 旧数组：左侧（旧默认）
        assert_eq!(
            wb_recolor::settings::choice_value(&migrate(&v).color, "color.region-anchor"),
            Some("follow")
        );
        v[SettingKey::S20.index()] = 1; // 旧数组：居中
        assert_eq!(
            wb_recolor::settings::choice_value(&migrate(&v).color, "color.region-anchor"),
            Some("center")
        );
    }

    /// 旧格式全量迁移：关键项逐一落位，且不丢用户改动。
    #[test]
    fn migrate_maps_every_live_slot() {
        let mut v = legacy_defaults();
        v[SettingKey::S16.index()] = 2000;
        v[SettingKey::S12.index()] = 620;
        v[SettingKey::S18.index()] = 450;
        v[SettingKey::S60.index()] = 30;
        v[SettingKey::S21.index()] = 60;
        v[SettingKey::S20.index()] = 25;
        v[SettingKey::S47.index()] = 1;
        v[SettingKey::S52.index()] = 0xFF11_2233;
        v[SettingKey::S76.index()] = 0xFF44_5566;
        v[SettingKey::S66.index()] = 20;
        v[SettingKey::S80.index()] = 1;
        v[SettingKey::S13.index()] = 1;
        v[SettingKey::S14.index()] = 0xFFAA_BBCC;
        v[SettingKey::S15.index()] = 0xFF11_2233;
        v[SettingKey::S61.index()] = 4;
        v[SettingKey::S62.index()] = 2;
        v[SettingKey::S02.index()] = 0;
        v[SettingKey::S03.index()] = 0;
        v[SettingKey::S41.index()] = 1;
        v[SettingKey::S87.index()] = 1;
        v[SettingKey::S88.index()] = 0;

        let s = migrate(&v);
        assert_eq!(s.color.number("color.interval"), Some(2000));
        assert_eq!(s.color.number("color.threshold"), Some(620));
        assert_eq!(s.color.number("color.smoothing"), Some(450));
        assert_eq!(s.color.number("color.alpha"), Some(30));
        assert_eq!(s.color.number("color.region-width"), Some(60));
        assert_eq!(
            wb_recolor::settings::choice_value(&s.color, "color.region-anchor"),
            Some("center")
        );
        assert_eq!(
            wb_recolor::settings::choice_value(&s.color, "color.mode"),
            Some("global")
        );
        assert_eq!(s.color.color("color.normal-on-dark"), Some(0xFF11_2233));
        assert_eq!(
            s.color.color("color.border-selected-on-light"),
            Some(0xFF44_5566)
        );
        assert_eq!(s.color.number("color.bg-hover-alpha"), Some(20));
        assert!(s.color.border_on());
        assert!(s.endpoints.custom);
        assert_eq!(s.endpoints.dark, 0xFFAA_BBCC);
        assert_eq!(s.endpoints.light, 0xFF11_2233);
        assert_eq!(s.appearance.accent, 4);
        assert_eq!(s.appearance.theme, 2);
        assert!(!s.app.autostart);
        assert!(!s.app.start_minimized);
        assert_eq!(s.app.close_action, 1);
        assert_eq!(s.app.tray_single, 1);
        assert_eq!(s.app.tray_double, 0);
        assert_eq!(s.to_runtime_cfg().interval_ms, 2000);
    }

    /// 缺项（旧版本的短数组）保持默认，不判损坏。
    #[test]
    fn migrate_short_array_keeps_defaults() {
        // 只给前三项：S-12 / S-16 / S-21 等全部缺省，应按产品默认补齐。
        let s = migrate(&[1, 1, 1]);
        assert!(s.color.get(ColorSwitch::Enabled));
        assert_eq!(s.color.number("color.region-width"), Some(33));
        assert_eq!(s.color.number("color.interval"), Some(1000));
        assert_eq!(s.color.number("color.threshold"), Some(500));
    }

    /// 一次性迁移：缺标记项时按旧版规则修正，写过之后尊重用户值。
    #[test]
    fn migrate_runs_legacy_fixups_once() {
        // 缺 S-83：悬停回到 50%。
        let mut v = legacy_defaults();
        v.truncate(SettingKey::S83.index());
        v[SettingKey::S66.index()] = 70;
        assert_eq!(
            migrate(&v).color.number("color.bg-hover-alpha"),
            Some(50),
            "缺 S-83 必须把悬停改回 50%"
        );

        // 有 S-83：用户值原样保留。
        let mut v = legacy_defaults();
        v[SettingKey::S66.index()] = 70;
        assert_eq!(migrate(&v).color.number("color.bg-hover-alpha"), Some(70));

        // 缺 S-86 且宽度恰好是旧默认 50：迁到 33%。
        let mut v = legacy_defaults();
        v.truncate(SettingKey::S86.index());
        v[SettingKey::S21.index()] = 50;
        assert_eq!(migrate(&v).color.number("color.region-width"), Some(33));
        // 用户手动调过（30）的必须保留。
        v[SettingKey::S21.index()] = 30;
        assert_eq!(migrate(&v).color.number("color.region-width"), Some(30));

        // 缺 S-87：按 S-63 映射托盘点击。
        let mut v = legacy_defaults();
        v.truncate(SettingKey::S87.index());
        v[SettingKey::S63.index()] = 1;
        let s = migrate(&v);
        assert_eq!(s.app.tray_single, 0);
        assert_eq!(s.app.tray_double, 1);
    }

    /// schema 2 落盘往返：文件里必须是结构化的 `settings`，不是 `values`。
    #[test]
    fn save_and_load_roundtrip_schema_two() {
        let dir = unique_dir("roundtrip");
        let path = dir.join("config.json");

        let mut s = defaults();
        s.color.set_number("color.interval", 2500);
        s.color.set_color("color.clock-on-dark", 0xFF11_2233);
        save(&s, 3, &path).expect("落盘必须成功");

        let text = std::fs::read_to_string(&path).expect("文件可读");
        assert!(text.contains("\"schema\":2"), "必须是 schema 2：{text}");
        assert!(!text.contains("\"values\""), "不得再写位置数组");

        let (back, outcome) = load_from(&path);
        assert_eq!(outcome, LoadOutcome::Ok { migrated: false });
        assert_eq!(back, s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 旧文件：读一次、迁移、立刻写回 schema 2。
    #[test]
    fn legacy_file_is_migrated_and_rewritten() {
        let dir = unique_dir("legacy");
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

        let (settings, outcome) = load_from(&path);
        assert_eq!(outcome, LoadOutcome::Ok { migrated: true });
        assert!(settings.color.get(ColorSwitch::Enabled));

        let rewritten = std::fs::read_to_string(&path).expect("文件可读");
        assert!(
            rewritten.contains("\"schema\":2"),
            "迁移后必须写回 schema 2：{rewritten}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 坏文件：备份为 `.bak`，用默认值启动，不崩溃。
    #[test]
    fn corrupt_file_falls_back_and_backs_up() {
        let dir = unique_dir("corrupt");
        let path = dir.join("config.json");
        std::fs::create_dir_all(&dir).expect("建临时目录");
        std::fs::write(&path, "{ not json").expect("写坏配置");

        let (settings, outcome) = load_from(&path);
        assert_eq!(settings, defaults());
        let LoadOutcome::Corrupt { backup } = outcome else {
            panic!("必须报损坏");
        };
        assert!(backup.expect("必须留备份").exists());
        assert!(!path.exists(), "原文件必须已改名");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 旧槽位下标表必须自洽：77 项、无重复。
    #[test]
    fn setting_key_indices_are_unique_and_dense() {
        assert_eq!(SettingKey::ALL.len(), SETTING_COUNT);
        let mut seen = [false; SETTING_COUNT];
        for key in SettingKey::ALL {
            assert!(!seen[key.index()], "重复下标：{}", key.id());
            seen[key.index()] = true;
        }
        assert!(seen.iter().all(|&b| b));
    }

    fn unique_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "shadebar-config-{name}-{}-{nanos}",
            std::process::id()
        ))
    }
}
