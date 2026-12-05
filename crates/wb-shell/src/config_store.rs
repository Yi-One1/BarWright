//! 产品配置的落盘层：带 schema 标记的扁平 `i64` 值表 + 原子写 + 损坏备份。
//!
//! 文件形态（单行 JSON）：
//!
//! ```json
//! {"schema":1,"version":N,"values":[...]}
//! ```
//!
//! * `schema` 是**落盘格式版本**（[`SCHEMA_VERSION`]），格式真的变了才升；
//! * `version` 是调用方的热重载计数，本模块只负责写出，不回读；
//! * `values` 是位置数组，下标含义由调用方的设置表定义。
//!
//! 本模块**不认识任何具体设置项**：数组长度下限/上限由调用方传入
//! （`min_items` / `max_items`），因为"旧文件缺尾部新增项按默认值补齐"属于
//! 产品自己的兼容规则，不能写死在壳里。

use std::path::{Path, PathBuf};

use wb_core::{SbError, SbResult};

/// 落盘格式版本（`config.json` 的 `"schema"` 字段）。
///
/// * `1` = 扁平位置数组 `{"schema":1,"version":N,"values":[...]}`；
///   没有该字段的存量文件，读取时等价于 1。
/// * 将来改成按功能分节时再升到 `2` 并写迁移，格式不变时不要凭空加一。
pub const SCHEMA_VERSION: u32 = 1;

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
///
/// `version` 不回读：加载后由调用方的内存态重新计数（既有行为）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// 扁平值表，项数在 `[min_items, max_items]` 内。
    pub values: Vec<i64>,
}

/// 加载结果。区分"没有文件"与"文件坏了"，让调用方决定怎么提示。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// 文件不存在（首次运行）。
    Missing,
    /// 读到且结构有效。
    Ok(Parsed),
    /// 内容损坏：已尝试把原文件改名为 `<名字>.json.bak`；
    /// `backup` 是改名成功后的备份路径，改名失败为 `None`。
    Corrupt {
        /// 备份文件路径（改名成功时）。
        backup: Option<PathBuf>,
    },
}

/// 序列化为单行 JSON（带 schema 标记，以换行结尾）。
///
/// `values` 的长度由调用方保证等于自己的设置项数。
#[must_use]
pub fn encode(version: u64, values: &[i64]) -> String {
    let mut s = String::with_capacity(64 + values.len() * 12);
    s.push_str("{\"schema\":");
    push_u64(&mut s, u64::from(SCHEMA_VERSION));
    s.push_str(",\"version\":");
    push_u64(&mut s, version);
    s.push_str(",\"values\":[");
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        push_i64(&mut s, *v);
    }
    s.push_str("]}\n");
    s
}

/// 从 JSON 文本解析值表。
///
/// * `schema` 缺省按 1 处理（老版本文件没有该字段）；为 0、高于
///   [`SCHEMA_VERSION`] 或不是整数时返回 `None`——未知格式不猜测。
/// * 值表元素个数必须落在 `[min_items, max_items]`，否则视为损坏。
#[must_use]
pub fn parse(text: &str, min_items: usize, max_items: usize) -> Option<Parsed> {
    let schema = parse_schema(text)?;
    if !(1..=SCHEMA_VERSION).contains(&schema) {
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

/// 从磁盘加载；损坏时把原文件改名备份，绝不静默覆盖。
#[must_use]
pub fn load(path: &Path, min_items: usize, max_items: usize) -> LoadOutcome {
    let Ok(text) = std::fs::read_to_string(path) else {
        return LoadOutcome::Missing;
    };
    if let Some(parsed) = parse(&text, min_items, max_items) {
        return LoadOutcome::Ok(parsed);
    }
    // 损坏文件保留现场：改名而不是删除，用户与支持人员还能看到原文。
    let bak = path.with_extension("json.bak");
    let backup = std::fs::rename(path, &bak).ok().map(|()| bak);
    LoadOutcome::Corrupt { backup }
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

fn push_u64(out: &mut String, mut v: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for &b in &buf[i..] {
        out.push(char::from(b));
    }
}

fn push_i64(out: &mut String, v: i64) {
    if v < 0 {
        out.push('-');
        // i64::MIN 的绝对值溢出，先转 u128 再取十进制。
        push_u128(out, (v as i128).unsigned_abs());
    } else {
        push_u64(out, v as u64);
    }
}

fn push_u128(out: &mut String, mut v: u128) {
    let mut buf = [0u8; 40];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for &b in &buf[i..] {
        out.push(char::from(b));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个用例独立的临时路径（进程号 + 纳秒），避免并行测试互踩。
    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!("wb-shell-{name}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn encode_declares_schema_and_exact_shape() {
        assert_eq!(
            encode(7, &[1, -2, 3]),
            "{\"schema\":1,\"version\":7,\"values\":[1,-2,3]}\n"
        );
    }

    #[test]
    fn encode_parse_roundtrip_preserves_values() {
        let values = vec![1i64, 0, -5, i64::MIN, i64::MAX, 0xFFFF_FFFF];
        let parsed = parse(&encode(3, &values), values.len(), values.len());
        assert_eq!(parsed, Some(Parsed { values }));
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

    #[test]
    fn unknown_or_malformed_schema_is_rejected() {
        for text in [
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
    fn load_reports_missing_ok_and_corrupt() {
        let dir = unique("load");
        let path = dir.join(CONFIG_FILE_NAME);
        assert_eq!(load(&path, 1, 9), LoadOutcome::Missing);

        std::fs::create_dir_all(&dir).expect("建临时目录");
        std::fs::write(&path, encode(2, &[4, 5, 6])).expect("写临时配置");
        assert_eq!(
            load(&path, 1, 9),
            LoadOutcome::Ok(Parsed {
                values: vec![4, 5, 6]
            })
        );

        std::fs::write(&path, "{ not json").expect("写坏配置");
        let outcome = load(&path, 1, 9);
        let LoadOutcome::Corrupt { backup } = outcome else {
            panic!("坏文件必须报 Corrupt，实际：{outcome:?}");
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
        save_atomic(&path, "{\"values\":[1]}\n").expect("原子写必须成功");
        assert_eq!(
            std::fs::read_to_string(&path).expect("文件可读"),
            "{\"values\":[1]}\n"
        );
        assert!(!path.with_extension("json.tmp").exists(), "不得残留 .tmp");
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn decimal_helpers_handle_negative_and_extremes() {
        let mut s = String::new();
        push_i64(&mut s, i64::MIN);
        assert_eq!(s, i64::MIN.to_string());
        let mut s = String::new();
        push_i64(&mut s, i64::MAX);
        assert_eq!(s, i64::MAX.to_string());
        let mut s = String::new();
        push_u64(&mut s, u64::MAX);
        assert_eq!(s, u64::MAX.to_string());
    }
}
