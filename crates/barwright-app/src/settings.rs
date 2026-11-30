//! 栏匠自己的配置项：两项开关，落盘走共享壳（[`wb_shell::config_store`]）。
//!
//! 落盘是**位置数组**，下标含义见 [`ITEM_UNMERGE`] / [`ITEM_HIDE_LABELS`]；
//! 数组长度与顺序一旦发布就不可变，新增项只能追加在尾部。
//!
//! 两项**默认关闭**：功能装好不等于启用，必须由用户在托盘菜单里显式打开。

use std::path::Path;

use wb_core::SbResult;
use wb_shell::config_store;

/// 配置项数（落盘数组长度）。
pub const ITEM_COUNT: usize = 2;

/// 下标 0：「任务栏按钮不合并」开关。
pub const ITEM_UNMERGE: usize = 0;

/// 下标 1：「隐藏任务栏标签」开关。
pub const ITEM_HIDE_LABELS: usize = 1;

/// 栏匠的配置值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    /// 任务栏按钮不合并。
    pub unmerge: bool,
    /// 隐藏任务栏按钮上的标签。
    pub hide_labels: bool,
}

impl Settings {
    /// 由位置数组还原配置；缺项按默认值（关闭）处理。
    ///
    /// 缺项不做补齐写回：写回由调用方在用户改动时触发，避免启动即改写用户文件。
    #[must_use]
    pub fn from_values(values: &[i64]) -> Self {
        Self {
            unmerge: is_on(values.get(ITEM_UNMERGE)),
            hide_labels: is_on(values.get(ITEM_HIDE_LABELS)),
        }
    }

    /// 序列化为位置数组（长度恒为 [`ITEM_COUNT`]）。
    #[must_use]
    pub fn to_values(self) -> Vec<i64> {
        vec![on_off(self.unmerge), on_off(self.hide_labels)]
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
        assert_eq!(Settings::default().to_values(), vec![0, 0]);
    }

    #[test]
    fn values_roundtrip_in_declared_order() {
        let settings = Settings {
            unmerge: true,
            hide_labels: false,
        };
        assert_eq!(settings.to_values(), vec![1, 0]);
        assert_eq!(Settings::from_values(&settings.to_values()), settings);
        // 非 0 即开：手工编辑成 2 也按开处理。
        assert!(Settings::from_values(&[2, 0]).unmerge);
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
