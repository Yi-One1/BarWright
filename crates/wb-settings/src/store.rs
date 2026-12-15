//! schema 2 的落盘层：结构化 JSON + 原子写 + 损坏备份。
//!
//! 文件形态（单行 JSON）：
//!
//! ```json
//! {"schema":2,"version":N,"settings":{...}}
//! ```
//!
//! * `schema` 是落盘格式版本；`1`（或没有该字段）是旧的扁平数组，由产品迁移；
//! * `version` 是调用方的热重载计数，本模块只负责写出，不回读；
//! * `settings` 是 [`Settings`] 的完整序列化。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use wb_core::{SbError, SbResult};

use crate::Settings;

/// 落盘格式版本（`config.json` 的 `"schema"` 字段）。
///
/// * `1` = 扁平位置数组（旧格式，只读迁移）；
/// * `2` = 结构化的 [`Settings`]。
pub const SCHEMA_VERSION: u32 = 2;

/// 配置文件名。
pub const CONFIG_FILE_NAME: &str = "config.json";

/// 读出来的文档。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// 调用方的热重载计数。
    pub version: u64,
    /// 完整设置。
    pub settings: Settings,
}

/// 加载结果。区分"没有文件"与"文件坏了"，让调用方决定怎么提示。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// 文件不存在（首次运行）。
    Missing,
    /// 读到 schema 2。
    Ok(Document),
    /// 读到旧格式（schema 1 或没有 `schema` 字段）：原样返回文本，由产品迁移。
    Legacy(String),
    /// 内容损坏：已尝试把原文件改名为 `config.json.bak`；
    /// `backup` 是改名成功后的备份路径，改名失败为 `None`。
    Corrupt {
        /// 备份文件路径（改名成功时）。
        backup: Option<PathBuf>,
    },
}

/// 序列化为单行 JSON（带 schema 标记，以换行结尾）。
#[must_use]
pub fn encode(version: u64, settings: &Settings) -> String {
    #[derive(Serialize)]
    struct File<'a> {
        schema: u32,
        version: u64,
        settings: &'a Settings,
    }
    let mut text = serde_json::to_string(&File {
        schema: SCHEMA_VERSION,
        version,
        settings,
    })
    .unwrap_or_else(|_| String::from("{}"));
    text.push('\n');
    text
}

/// 从 JSON 文本解析。
///
/// * `schema` 缺省按 1 处理（旧文件），返回 [`LoadOutcome::Legacy`]；
/// * `schema` 高于 [`SCHEMA_VERSION`] 或结构不对返回 `None`——未知格式不猜测。
#[must_use]
pub fn parse(text: &str) -> Option<LoadOutcome> {
    #[derive(Deserialize)]
    struct Probe {
        #[serde(default)]
        schema: Option<u32>,
    }
    let probe: Probe = serde_json::from_str(text).ok()?;
    match probe.schema.unwrap_or(1) {
        1 => Some(LoadOutcome::Legacy(text.to_owned())),
        2 => {
            #[derive(Deserialize)]
            struct File {
                #[serde(default)]
                version: u64,
                settings: Settings,
            }
            let file: File = serde_json::from_str(text).ok()?;
            Some(LoadOutcome::Ok(Document {
                version: file.version,
                settings: file.settings,
            }))
        }
        _ => None,
    }
}

/// 从磁盘加载；损坏时把原文件改名备份，绝不静默覆盖。
#[must_use]
pub fn load(path: &Path) -> LoadOutcome {
    let Ok(text) = std::fs::read_to_string(path) else {
        return LoadOutcome::Missing;
    };
    if let Some(outcome) = parse(&text) {
        return outcome;
    }
    LoadOutcome::Corrupt {
        backup: backup(path),
    }
}

/// 把原文件改名为 `config.json.bak`，返回备份路径。
///
/// 产品在旧格式迁移失败时也调这里：保留现场，不静默覆盖。
pub fn backup(path: &Path) -> Option<PathBuf> {
    let bak = path.with_extension("json.bak");
    std::fs::rename(path, &bak).ok().map(|()| bak)
}

/// 原子落盘：先写 `config.json.tmp` 再改名，避免写一半留下损坏文件。
///
/// # Errors
///
/// 目录不可建或文件不可写时返回 [`SbError::PathNotWritable`]。
pub fn save_atomic(path: &Path, text: &str) -> SbResult<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| SbError::PathNotWritable {
        path: format!("{}: {e}", dir.display()),
    })?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| SbError::PathNotWritable {
        path: format!("{}: {e}", tmp.display()),
    })?;
    std::fs::rename(&tmp, path).map_err(|e| SbError::PathNotWritable {
        path: format!("{}: {e}", path.display()),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_recolor::settings::ColorSwitch;

    /// 每个用例独立的临时路径（进程号 + 纳秒），避免并行测试互踩。
    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!("wb-settings-{name}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn encode_declares_schema_two_and_roundtrips() {
        let mut settings = Settings::default();
        settings.color.set(ColorSwitch::Enabled, true);
        let text = encode(7, &settings);
        assert!(text.contains("\"schema\":2"), "必须声明 schema 2：{text}");
        assert!(text.contains("\"version\":7"));
        assert!(text.ends_with('\n'));
        assert_eq!(
            parse(&text),
            Some(LoadOutcome::Ok(Document {
                version: 7,
                settings
            }))
        );
    }

    /// 旧格式原样交给产品迁移，不在这一层猜。
    #[test]
    fn legacy_shapes_are_returned_verbatim() {
        for text in [
            r#"{"schema":1,"version":3,"values":[1,0,1]}"#,
            r#"{"version":3,"values":[1,0,1]}"#,
        ] {
            assert_eq!(
                parse(text),
                Some(LoadOutcome::Legacy(text.to_owned())),
                "旧格式必须原样返回：{text}"
            );
        }
    }

    /// 未知版本与坏结构一律拒绝，交给 load 备份。
    #[test]
    fn unknown_schema_and_broken_shapes_are_rejected() {
        for text in [
            r#"{"schema":99,"settings":{}}"#,
            r#"{"schema":2}"#,
            r#"{"schema":2,"settings":"nope"}"#,
            "{ not json",
        ] {
            assert!(parse(text).is_none(), "必须拒绝：{text}");
        }
    }

    #[test]
    fn load_reports_missing_ok_legacy_and_corrupt() {
        let dir = unique("load");
        let path = dir.join(CONFIG_FILE_NAME);
        assert_eq!(load(&path), LoadOutcome::Missing);

        std::fs::create_dir_all(&dir).expect("建临时目录");
        let text = encode(1, &Settings::default());
        std::fs::write(&path, &text).expect("写临时配置");
        assert!(matches!(load(&path), LoadOutcome::Ok(_)));

        std::fs::write(&path, r#"{"values":[1,2,3]}"#).expect("写旧格式");
        assert!(matches!(load(&path), LoadOutcome::Legacy(_)));

        std::fs::write(&path, "{ not json").expect("写坏配置");
        let LoadOutcome::Corrupt { backup } = load(&path) else {
            panic!("坏文件必须报 Corrupt");
        };
        let backup = backup.expect("损坏文件必须留下备份");
        assert_eq!(backup, path.with_extension("json.bak"));
        assert!(backup.exists(), "备份文件必须真实存在");
        assert!(!path.exists(), "原文件必须已被改名");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_atomic_writes_file_and_leaves_no_tmp() {
        let dir = unique("save");
        let path = dir.join(CONFIG_FILE_NAME);
        save_atomic(&path, "{\"schema\":2}\n").expect("原子写必须成功");
        assert_eq!(
            std::fs::read_to_string(&path).expect("文件可读"),
            "{\"schema\":2}\n"
        );
        assert!(!path.with_extension("json.tmp").exists(), "不得残留 .tmp");
        let _ = std::fs::remove_dir_all(&dir);
    }
}