//! 旧配置格式（schema 1）的只读解析 + 产品数据目录路径。
//!
//! 自 1.16 起，配置的**结构与落盘**都在 `wb-settings`（schema 2）；
//! 这里只留两件事：
//!
//! 1. 读旧文件：`{"schema":1,"version":N,"values":[...]}` 的扁平 `i64` 数组，
//!    由产品的 `migrate()` 转成 [`wb_settings::Settings`]（本模块不认识任何设置项）；
//! 2. 路径：数据目录、`config.json`、导出文件。
//!
//! 旧格式的数组长度下限/上限由调用方传入（`min_items` / `max_items`），
//! 因为"旧文件缺尾部新增项按默认值补齐"属于产品自己的兼容规则。

use std::path::{Path, PathBuf};

use wb_core::{SbError, SbResult};

/// 配置文件名。
pub const CONFIG_FILE_NAME: &str = "config.json";

/// 配置导出文件名。
pub const EXPORT_FILE_NAME: &str = "config-export.json";

/// 产品当前数据目录。
///
/// 默认是 `%LOCALAPPDATA%\<产品数据目录>\`（见 [`default_data_dir`]）；
/// 栏匠启动时会把进程级覆盖指向 exe 所在目录或用户改过的目录
/// （见 `wb_core::data_dir`），日志与载荷因此自动跟随。
#[must_use]
pub fn data_dir() -> PathBuf {
    wb_core::data_dir::current()
}

/// 默认数据目录：`%LOCALAPPDATA%\<产品数据目录>\`。
///
/// 取不到 `LOCALAPPDATA` 时回退到当前工作目录下的 `<产品数据目录>`，
/// 对应 A-11「exe 放在 Program Files 时回退到可写目录」。
/// 目录名取自 [`wb_core::identity::current()`]，两个产品天然互不覆盖。
#[must_use]
pub fn default_data_dir() -> PathBuf {
    wb_core::data_dir::default_dir()
}

/// 配置文件路径（`<数据目录>\config.json`）。
#[must_use]
pub fn config_path() -> PathBuf {
    data_dir().join(CONFIG_FILE_NAME)
}

/// 配置导出文件路径（`<数据目录>\config-export.json`）。
#[must_use]
pub fn export_path() -> PathBuf {
    data_dir().join(EXPORT_FILE_NAME)
}

/// 解析成功后的值表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// 扁平值表，项数在 `[min_items, max_items]` 内。
    pub values: Vec<i64>,
}

/// 解析旧格式文本（`schema` 缺省视为 1）。
///
/// * `schema` 不是 1（缺省或明确写 1 以外）→ `None`，未知格式不猜；
/// * 值表元素个数必须落在 `[min_items, max_items]`，否则视为损坏。
#[must_use]
pub fn parse(text: &str, min_items: usize, max_items: usize) -> Option<Parsed> {
    if parse_schema(text)? != 1 {
        return None;
    }
    let marker = "\"values\"";
    let key_at = text.find(marker)?;
    let rest = &text[key_at + marker.len()..];
    let open = rest.find('[')?;
    let body_start = &rest[open + 1..];
    let close = body_start.find(']')?;
    let body = &body_start[..close];

    let mut values = Vec::with_capacity(max_items.min(64));
    for token in body.split(',') {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        if values.len() >= max_items {
            return None;
        }
        values.push(t.parse::<i64>().ok()?);
    }
    if values.len() < min_items {
        return None;
    }
    Some(Parsed { values })
}

/// 直接写文本文件（导出用，不做 tmp+改名）。
///
/// # Errors
///
/// 目录不可建或文件不可写时返回 [`SbError::PathNotWritable`] /
/// [`SbError::ConfigSerialize`]。
pub fn write_text(path: &Path, text: &str) -> SbResult<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| SbError::PathNotWritable {
        path: format!("{}: {e}", dir.display()),
    })?;
    std::fs::write(path, text).map_err(|e| SbError::ConfigSerialize {
        detail: format!("{}: {e}", path.display()),
    })
}

/// 读取 `"schema"` 字段；缺省视为 1（老文件），字段存在但不是非负整数返回 `None`。
fn parse_schema(text: &str) -> Option<u32> {
    const KEY: &str = "\"schema\"";
    let Some(pos) = text.find(KEY) else {
        return Some(1);
    };
    let rest = text[pos + KEY.len()..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!("wb-shell-{name}-{}-{nanos}", std::process::id()))
    }

    /// v1.5.6 及更早的文件没有 `"schema"` 字段，必须仍按 schema 1 读回。
    #[test]
    fn legacy_text_without_schema_field_is_read_as_schema_one() {
        let text = "{\"version\":5,\"values\":[1,2,3]}\n";
        assert_eq!(
            parse(text, 3, 3),
            Some(Parsed {
                values: vec![1, 2, 3]
            })
        );
    }

    /// schema 2 是结构化对象，不是数组：这里必须拒绝，交给 `wb-settings` 读。
    #[test]
    fn schema_two_and_malformed_schema_are_rejected() {
        for text in [
            "{\"schema\":2,\"settings\":{}}",
            "{\"schema\":99,\"values\":[1,2,3]}",
            "{\"schema\":0,\"values\":[1,2,3]}",
            "{\"schema\":,\"values\":[1,2,3]}",
        ] {
            assert!(parse(text, 1, 3).is_none(), "必须拒绝：{text}");
        }
    }

    #[test]
    fn item_count_bounds_are_enforced() {
        let text = "{\"values\":[1,2,3]}";
        assert!(parse(text, 4, 10).is_none(), "少于下限视为损坏");
        assert!(parse(text, 1, 2).is_none(), "多于上限视为损坏");
        assert!(parse(text, 3, 3).is_some());
    }

    #[test]
    fn malformed_values_are_rejected() {
        for text in [
            "{\"values\":[1,x,3]}",
            "{\"values\":[]}",
            "{\"values\":[1,2,3}",
            "{\"ver\":1}",
        ] {
            assert!(parse(text, 1, 9).is_none(), "必须拒绝：{text}");
        }
    }

    #[test]
    fn write_text_creates_parent_directories() {
        let dir = unique("export");
        let path = dir.join("nested").join(EXPORT_FILE_NAME);
        write_text(&path, "{}").expect("导出必须成功");
        assert_eq!(std::fs::read_to_string(&path).expect("文件可读"), "{}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 路径必须由当前产品身份决定：默认（未 init）身份是随影。
    #[test]
    fn paths_follow_current_identity_data_dir() {
        let data = data_dir();
        assert!(
            data.ends_with(wb_core::identity::SHADEBAR.data_dir),
            "数据目录必须落在身份目录下：{}",
            data.display()
        );
        assert!(config_path().ends_with(CONFIG_FILE_NAME));
        assert!(export_path().ends_with(EXPORT_FILE_NAME));
    }
}
