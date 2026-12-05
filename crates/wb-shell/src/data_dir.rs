//! 数据目录的通用文件操作：复制、清理、首启迁移单个配置文件。
//!
//! 本模块不含产品名，也不判断"哪些文件算自己的"——那由调用方用谓词传入。
//! 所有函数只碰传入的目录，不读环境变量、不碰注册表。

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// 复制 `from` 根目录下满足 `pred` 的普通文件到 `to`，返回复制个数。
///
/// 数据目录是扁平的（配置、日志、载荷 dll、状态文件都在根下），所以不递归。
/// 必须带谓词：旧目录可能就是 exe 所在目录，那里除了数据文件还有 exe、pdb
/// 与别的 dll，照单全收会把整个程序目录抄一遍。
///
/// # Errors
///
/// 目录建不出来或任一文件复制失败时返回底层错误——调用方据此保持旧目录不动。
pub fn copy_files(from: &Path, to: &Path, pred: impl Fn(&OsStr) -> bool) -> io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut copied = 0usize;
    for entry in std::fs::read_dir(from)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        if !pred(name) {
            continue;
        }
        std::fs::copy(&path, to.join(name))?;
        copied += 1;
    }
    Ok(copied)
}

/// 尽力删除整个目录；返回是否删干净（目录本来就不存在也算干净）。
///
/// 正在被别的进程映射的 dll 会让删除失败，这种失败不当成错误——下次启动再试。
#[must_use]
pub fn remove_dir_best_effort(dir: &Path) -> bool {
    if !dir.exists() {
        return true;
    }
    std::fs::remove_dir_all(dir).is_ok()
}

/// 删除目录下满足 `pred` 的普通文件，返回删除成功的个数。
///
/// 给"旧目录就是 exe 所在目录"用：那里不能整目录删，只清本产品自己的文件。
pub fn remove_files_where(dir: &Path, pred: impl Fn(&OsStr) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(name) = path.file_name() {
            if pred(name) && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// 目录能否写入：建得出来，并且能写一个探针文件。
///
/// 探针文件名带进程号，避免两个进程同时探测时互相删掉对方的文件。
#[must_use]
pub fn is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".wb-write-probe-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// 把程序目录里的旧数据搬进 `data` 子目录的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrateOwnedReport {
    /// 实际复制过去的文件个数（目标已存在的不算）。
    pub copied: usize,
    /// 从旧目录删掉的源文件个数。
    pub removed: usize,
}

/// 把 `old` 根目录下满足 `pred` 的文件搬进 `new`（`old\data`）。
///
/// 与 [`migrate_config_only`] 的区别：这里搬**全部**本产品自己的文件
/// （配置、日志、载荷 dll、状态文件），因为新旧目录是父子关系，旧文件留在
/// 原地会让下一次启动分不清哪份才是当前配置。目标已存在的文件不覆盖，但源文件
/// 仍会删掉——目标那份才是权威副本。
///
/// # Errors
///
/// 建目录或复制失败时返回底层错误；此时不删除任何源文件。
pub fn migrate_owned_files(
    old: &Path,
    new: &Path,
    pred: impl Fn(&OsStr) -> bool,
) -> io::Result<MigrateOwnedReport> {
    if !old.is_dir() {
        return Ok(MigrateOwnedReport {
            copied: 0,
            removed: 0,
        });
    }
    if canonical(old) == canonical(new) {
        return Ok(MigrateOwnedReport {
            copied: 0,
            removed: 0,
        });
    }
    std::fs::create_dir_all(new)?;
    let mut copied = 0usize;
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(old)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        if !pred(name) {
            continue;
        }
        let target = new.join(name);
        if !target.exists() {
            std::fs::copy(&path, &target)?;
            copied += 1;
        }
        sources.push(path);
    }
    let mut removed = 0usize;
    for path in sources {
        if std::fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    Ok(MigrateOwnedReport { copied, removed })
}

/// 首启迁移的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrateReport {
    /// 是否真的把 `config.json` 搬了过去（目标已有配置时为 `false`）。
    pub moved_config: bool,
    /// 旧目录是否已删干净。
    pub removed_old: bool,
}

/// 把旧目录的 `config.json` 搬到新目录，然后尽力删旧目录。
///
/// 只搬这一个文件：日志、载荷 dll 与状态文件都能重建。新目录已有配置时不覆盖
/// ——用户的当前配置优先。
///
/// # Errors
///
/// 新目录位于旧目录内部（删旧目录会连新目录一起删）时返回
/// [`io::ErrorKind::InvalidInput`]；建目录或复制失败时返回底层错误。
pub fn migrate_config_only(old: &Path, new: &Path) -> io::Result<MigrateReport> {
    if !old.is_dir() {
        return Ok(MigrateReport {
            moved_config: false,
            removed_old: true,
        });
    }
    let old_c = canonical(old);
    let new_c = canonical(new);
    if new_c == old_c {
        return Ok(MigrateReport {
            moved_config: false,
            removed_old: false,
        });
    }
    if new_c.starts_with(&old_c) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "新数据目录不能位于旧目录内部",
        ));
    }

    let mut moved_config = false;
    let source = old.join(crate::config_store::CONFIG_FILE_NAME);
    let target = new.join(crate::config_store::CONFIG_FILE_NAME);
    if source.is_file() && !target.exists() {
        std::fs::create_dir_all(new)?;
        std::fs::copy(&source, &target)?;
        moved_config = true;
    }

    Ok(MigrateReport {
        moved_config,
        removed_old: remove_dir_best_effort(old),
    })
}

/// 路径的规范化形态：存在就 canonicalize，不存在就尽量规范化父目录。
///
/// 用 `\\?\` 前缀的形式做比较，能同时消除大小写与 `..` 的差异。
fn canonical(path: &Path) -> PathBuf {
    if let Ok(c) = path.canonicalize() {
        return c;
    }
    match (
        path.parent().and_then(|p| p.canonicalize().ok()),
        path.file_name(),
    ) {
        (Some(parent), Some(name)) => parent.join(name),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!("wb-data-{name}-{}-{nanos}", std::process::id()))
    }

    /// 搬家只复制谓词命中的文件，旧目录原样保留（删不删由调用方决定）。
    #[test]
    fn copy_files_copies_matching_files_and_keeps_source() {
        let from = unique("copy-from");
        let to = unique("copy-to");
        std::fs::create_dir_all(&from).expect("建源目录");
        std::fs::write(from.join("config.json"), "{}").expect("写配置");
        std::fs::write(from.join("barwright-runtime.log"), "log").expect("写日志");
        std::fs::write(from.join("ShadeBarTap_v0.4.0_x.dll"), "dll").expect("写载荷");
        std::fs::write(from.join("barwright-app.exe"), "exe").expect("写 exe");

        let pred = |name: &OsStr| name != OsStr::new("barwright-app.exe");
        assert_eq!(copy_files(&from, &to, pred).expect("复制必须成功"), 3);
        for name in [
            "config.json",
            "barwright-runtime.log",
            "ShadeBarTap_v0.4.0_x.dll",
        ] {
            assert!(to.join(name).is_file(), "{name} 必须被复制");
            assert!(from.join(name).is_file(), "复制不得删除源文件");
        }
        assert!(
            !to.join("barwright-app.exe").exists(),
            "exe 不在谓词里，不许抄"
        );
        let _ = std::fs::remove_dir_all(&from);
        let _ = std::fs::remove_dir_all(&to);
    }

    /// 首启迁移只搬 `config.json`：日志与 dll 不搬，旧目录整个删掉。
    #[test]
    fn migrate_config_only_moves_config_and_removes_old_dir() {
        let old = unique("migrate-old");
        let new = unique("migrate-new");
        std::fs::create_dir_all(&old).expect("建旧目录");
        std::fs::write(old.join("config.json"), "{\"values\":[1]}").expect("写配置");
        std::fs::write(old.join("barwright-runtime.log"), "log").expect("写日志");
        std::fs::write(old.join("ShadeBarTap_v1.dll"), "dll").expect("写载荷");

        let report = migrate_config_only(&old, &new).expect("迁移必须成功");
        assert!(report.moved_config);
        assert!(report.removed_old);
        assert_eq!(
            std::fs::read_to_string(new.join("config.json")).expect("新配置可读"),
            "{\"values\":[1]}"
        );
        assert!(!new.join("barwright-runtime.log").exists(), "日志不应搬");
        assert!(!new.join("ShadeBarTap_v1.dll").exists(), "载荷不应搬");
        assert!(!old.exists(), "旧目录必须被删掉");
        let _ = std::fs::remove_dir_all(&new);
    }

    /// 新目录已有配置时不覆盖：用户的当前配置优先。
    #[test]
    fn migrate_keeps_target_config_when_present() {
        let old = unique("migrate-keep-old");
        let new = unique("migrate-keep-new");
        std::fs::create_dir_all(&old).expect("建旧目录");
        std::fs::create_dir_all(&new).expect("建新目录");
        std::fs::write(old.join("config.json"), "old").expect("写旧配置");
        std::fs::write(new.join("config.json"), "new").expect("写新配置");

        let report = migrate_config_only(&old, &new).expect("迁移必须成功");
        assert!(!report.moved_config, "目标已有配置时不应搬");
        assert_eq!(
            std::fs::read_to_string(new.join("config.json")).expect("配置可读"),
            "new"
        );
        assert!(!old.exists(), "旧目录仍应被清理");
        let _ = std::fs::remove_dir_all(&new);
    }

    /// 新目录在旧目录内部时必须拒绝，否则删旧目录会把新目录一起删掉。
    #[test]
    fn migrate_rejects_target_inside_old() {
        let old = unique("migrate-nested");
        std::fs::create_dir_all(&old).expect("建旧目录");
        let err = migrate_config_only(&old, &old.join("inner")).expect_err("必须拒绝");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(old.exists(), "被拒绝时旧目录必须还在");
        let _ = std::fs::remove_dir_all(&old);
    }

    /// 只删谓词命中的文件：exe 目录里不能整目录删。
    #[test]
    fn remove_files_where_only_touches_matching_files() {
        let dir = unique("remove-where");
        std::fs::create_dir_all(&dir).expect("建目录");
        std::fs::write(dir.join("config.json"), "").expect("写配置");
        std::fs::write(dir.join("barwright-runtime.log"), "").expect("写日志");
        std::fs::write(dir.join("barwright-app.exe"), "").expect("写 exe");
        std::fs::write(dir.join("unrelated.dll"), "").expect("写别的 dll");

        let removed = remove_files_where(&dir, |name| {
            name == OsStr::new("config.json") || name.to_string_lossy().ends_with("runtime.log")
        });
        assert_eq!(removed, 2);
        assert!(!dir.join("config.json").exists());
        assert!(!dir.join("barwright-runtime.log").exists());
        assert!(dir.join("barwright-app.exe").exists(), "exe 不许删");
        assert!(dir.join("unrelated.dll").exists(), "无关 dll 不许删");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 程序目录首启迁移：把自己的文件搬进 data，源文件清掉，exe 与无关文件留下。
    #[test]
    fn migrate_owned_files_moves_owned_and_keeps_exe() {
        let old = unique("owned-old");
        let new = old.join("data");
        std::fs::create_dir_all(&old).expect("建程序目录");
        std::fs::write(old.join("config.json"), "{}").expect("写配置");
        std::fs::write(old.join("barwright-runtime.log"), "log").expect("写日志");
        std::fs::write(old.join("ShadeBarTap_v1.dll"), "dll").expect("写载荷");
        std::fs::write(old.join("barwright-app.exe"), "exe").expect("写 exe");

        let pred = |name: &OsStr| {
            name == OsStr::new("config.json")
                || name.to_string_lossy().ends_with("runtime.log")
                || name.to_string_lossy().starts_with("ShadeBarTap_")
        };
        let report = migrate_owned_files(&old, &new, pred).expect("迁移必须成功");
        assert_eq!(report.copied, 3);
        assert_eq!(report.removed, 3, "源文件必须清掉，避免两份并存");
        for name in ["config.json", "barwright-runtime.log", "ShadeBarTap_v1.dll"] {
            assert!(new.join(name).is_file(), "{name} 必须在 data 里");
            assert!(!old.join(name).exists(), "{name} 不应留在程序目录");
        }
        assert!(old.join("barwright-app.exe").is_file(), "exe 不许动");
        let _ = std::fs::remove_dir_all(&old);
    }

    /// 目标已有同名文件时不覆盖，但仍清掉旧目录里的副本。
    #[test]
    fn migrate_owned_files_keeps_existing_target() {
        let old = unique("owned-keep-old");
        let new = old.join("data");
        std::fs::create_dir_all(&new).expect("建 data");
        std::fs::write(old.join("config.json"), "old").expect("写旧配置");
        std::fs::write(new.join("config.json"), "new").expect("写新配置");

        let pred = |name: &OsStr| name == OsStr::new("config.json");
        let report = migrate_owned_files(&old, &new, pred).expect("迁移必须成功");
        assert_eq!(report.copied, 0, "目标已存在时不再复制");
        assert_eq!(report.removed, 1);
        assert_eq!(
            std::fs::read_to_string(new.join("config.json")).expect("配置可读"),
            "new"
        );
        assert!(!old.join("config.json").exists());
        let _ = std::fs::remove_dir_all(&old);
    }

    /// 可写探测：普通临时目录可写，不存在的路径会被建出来。
    #[test]
    fn writable_probe_creates_and_cleans_up() {
        let dir = unique("writable").join("nested");
        assert!(is_writable(&dir), "临时目录必须可写");
        assert!(dir.is_dir());
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .expect("可读")
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(leftovers.is_empty(), "探针文件必须被清掉：{leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
