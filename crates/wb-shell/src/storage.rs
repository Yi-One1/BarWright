//! 数据目录策略：注册表指针 → exe 所在目录 → `%LOCALAPPDATA%` 回退。
//!
//! # 为什么默认是 exe 目录下的 `data`
//!
//! 便携版（解压目录）与安装版（安装目录）都希望"删掉文件夹 = 彻底干净"，
//! 所以配置文件、日志与载荷 dll 都放在程序自己旁边的 `data` 子目录，
//! 而不是散在 `%LOCALAPPDATA%`，也不会和 exe 混在同一层。
//!
//! 用户把目录改到别处时，指针写 `HKCU\<policy.registry_subkey>\DataDir`——旧目录
//! 要删干净，指针不能留在旧目录里本身。
//!
//! # 产品差异只在一处
//!
//! 两个产品唯一的区别是注册表子键与日志文件名，全部由 [`Policy`] 传入；
//! 选择顺序、迁移与清理逻辑**只有这一份实现**。
//!
//! # 安全边界
//!
//! 旧目录如果就是 exe 所在目录，**绝不**整目录删除，只清本产品自己的文件
//! （见 [`is_owned_file`]）。真正整目录删除只发生在专用数据目录（默认的
//! `%LOCALAPPDATA%\<产品目录>\` 或用户指定的独立目录）。

// 测试构建刻意不碰注册表（读写两支都被 cfg(test) 短路），相关符号与导入
// 在单测里"未使用"是预期行为。
#![cfg_attr(test, allow(dead_code, unused_imports))]

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::config_store;
use crate::data_dir as files;

const HKEY_CURRENT_USER: usize = 0x8000_0001;
const REG_SZ: u32 = 1;
const ERROR_SUCCESS: i32 = 0;
const RRF_RT_REG_SZ: u32 = 0x0000_0002;

/// 数据目录指针的值名（两个产品相同，子键不同）。
pub const REG_VALUE: &str = "DataDir";

/// 默认数据目录相对 exe 目录的子文件夹名。
pub const DATA_SUBDIR: &str = "data";

#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(
        hkey: usize,
        sub_key: *const u16,
        value_name: *const u16,
        kind: u32,
        data: *const u8,
        cb_data: u32,
    ) -> i32;
    fn RegGetValueW(
        hkey: usize,
        sub_key: *const u16,
        value_name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut u8,
        cb_data: *mut u32,
    ) -> i32;
}

/// 一个产品的数据目录策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// 注册表子键，例如 `Software\BarWright`。
    pub registry_subkey: &'static str,
    /// 运行日志文件名（相对数据目录），例如 `barwright-runtime.log`。
    pub log_file: &'static str,
}

/// 数据目录是从哪来的。启动日志与 `--status` 用它解释"为什么是这个路径"。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// 注册表指针（用户改过目录，或上次改过之后一直沿用）。
    Registry,
    /// exe 所在目录下的 `data` 子目录（默认值）。
    ExeDir,
    /// 前两者都不可写，回退到 `%LOCALAPPDATA%\<产品数据目录>`。
    Fallback,
}

impl Source {
    /// 日志/状态里的一行说明。
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Registry => "注册表指针",
            Self::ExeDir => "exe 目录下的 data",
            Self::Fallback => "%LOCALAPPDATA% 回退",
        }
    }
}

/// 搬家结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeReport {
    /// 复制过去的文件个数。
    pub copied_files: usize,
    /// 旧目录是否已清理干净。
    pub removed_old: bool,
}

/// 选目录的纯策略：注册表指针 → exe 目录 → 回退，逐个用 `usable` 判定。
///
/// 抽成纯函数是为了让"三种来源的优先级"能被确定性地测出来；真机上三种情况
/// 不可能都出现。
#[must_use]
pub fn choose(
    pointer: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
    fallback: PathBuf,
    usable: impl Fn(&Path) -> bool,
) -> (PathBuf, Source) {
    if let Some(dir) = pointer {
        if usable(&dir) {
            return (dir, Source::Registry);
        }
    }
    if let Some(dir) = exe_dir {
        if usable(&dir) {
            return (dir, Source::ExeDir);
        }
    }
    (fallback, Source::Fallback)
}

/// 解析数据目录（不迁移、不写全局覆盖）。`--status` 与 [`prepare`] 共用。
#[must_use]
pub fn resolve(policy: &Policy) -> (PathBuf, Source) {
    choose(
        read_pointer(policy.registry_subkey),
        current_exe_dir().map(|dir| dir.join(DATA_SUBDIR)),
        config_store::default_data_dir(),
        files::is_writable,
    )
}

/// 启动时准备数据目录：解析 → 设置进程级覆盖 → 清理旧目录。
///
/// 返回最终使用的目录；调用方不需要再关心路径。
pub fn prepare(policy: &Policy) -> PathBuf {
    let (dir, source) = resolve(policy);
    wb_core::data_dir::set(dir.clone());

    if source == Source::Fallback {
        note(
            policy,
            &format!("exe 目录不可写，数据目录回退到 {}", dir.display()),
        );
    }

    // 默认位置改成 exe\data 后的首启迁移：把旧版留在 exe 目录根下的
    // 配置、日志、载荷搬进来，否则新目录看起来像"配置丢了"。
    if source == Source::ExeDir {
        if let Some(exe_dir) = current_exe_dir() {
            if canonical(&exe_dir) != canonical(&dir) {
                let owned = |name: &OsStr| is_owned_file(name, policy.log_file);
                match files::migrate_owned_files(&exe_dir, &dir, owned) {
                    Ok(report) => {
                        if report.copied > 0 {
                            note(
                                policy,
                                &format!("旧数据已迁移到 data 目录（{} 个文件）", report.copied),
                            );
                        }
                    }
                    Err(e) => note(policy, &format!("旧数据迁移失败：{e}")),
                }
            }
        }
    }

    // 首次启动（以及每次启动的重试）：把旧的 %LOCALAPPDATA% 目录清掉。
    // 只搬 config.json，日志与载荷可以重建。
    let legacy = config_store::default_data_dir();
    if dir != legacy && legacy.is_dir() {
        match files::migrate_config_only(&legacy, &dir) {
            Ok(report) => {
                if report.moved_config {
                    note(policy, "旧目录里的 config.json 已迁移到当前数据目录");
                }
                if !report.removed_old {
                    note(
                        policy,
                        &format!("旧目录未能删净：{}（下次启动重试）", legacy.display()),
                    );
                }
            }
            Err(e) => note(policy, &format!("旧目录迁移失败：{e}")),
        }
    }

    note(
        policy,
        &format!(
            "数据目录：{}（来源：{}）",
            dir.display(),
            source.describe()
        ),
    );
    dir
}

/// 把数据目录整体搬到一个新位置。
///
/// 顺序：复制全部文件 → 写注册表指针 → 切换进程级目录 → 清理旧目录。
/// 复制或写指针失败时直接返回错误，旧目录保持原样（配置不丢）。
///
/// # Errors
///
/// 新旧目录互相包含、复制失败、注册表写入失败。
pub fn change_to(policy: &Policy, target: &Path) -> Result<ChangeReport, String> {
    let from = config_store::data_dir();
    let target = target.to_path_buf();
    let from_c = canonical(&from);
    let target_c = canonical(&target);

    if from_c == target_c {
        return Ok(ChangeReport {
            copied_files: 0,
            removed_old: true,
        });
    }
    if target_c.starts_with(&from_c) || from_c.starts_with(&target_c) {
        return Err(String::from("新目录不能与当前数据目录互相包含"));
    }

    // 只搬自己的数据文件：旧目录可能是 exe 目录，不能把整个程序目录抄过去。
    let owned = |name: &OsStr| is_owned_file(name, policy.log_file);
    let copied_files =
        files::copy_files(&from, &target, owned).map_err(|e| format!("复制数据目录失败：{e}"))?;
    write_pointer(policy.registry_subkey, &target)?;
    wb_core::data_dir::set(target.clone());

    let dedicated = match current_exe_dir() {
        Some(exe) => canonical(&exe) != from_c,
        None => true,
    };
    let removed_old = if dedicated {
        files::remove_dir_best_effort(&from)
    } else {
        // 旧目录是程序目录：只清自己的文件，绝不能把 exe 一起删了。
        let _ = files::remove_files_where(&from, owned);
        true
    };

    Ok(ChangeReport {
        copied_files,
        removed_old,
    })
}

/// 数据目录里属于本产品的文件名（只在"旧目录 = exe 目录"时用于清理）。
///
/// 判据必须窄：这里运行的目录里还有 exe 与别的 dll，宽判据会误删。
#[must_use]
pub fn is_owned_file(name: &OsStr, log_file: &str) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    matches!(
        name,
        "config.json"
            | "config.json.bak"
            | "config.json.tmp"
            | "config-export.json"
            | "glom-unmerge.state"
    ) || name == log_file
        || name.ends_with("runtime.log")
        || (name.starts_with("ShadeBarTap_") && name.ends_with(".dll"))
        || name.starts_with(".wb-write-probe-")
}

fn note(policy: &Policy, line: &str) {
    crate::logging::note(policy.log_file, "数据目录", line);
}

fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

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

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读注册表指针；没有、读失败或值不是字符串时返回 `None`。
fn read_pointer(subkey: &str) -> Option<PathBuf> {
    // 单测绝不读真实注册表：测试环境里的指针与用户机器无关，读进来只会让
    // "优先级"测试变得不确定。
    #[cfg(test)]
    {
        let _ = subkey;
        None
    }
    #[cfg(not(test))]
    {
        let sub = wide(subkey);
        let name = wide(REG_VALUE);
        let mut buf = [0u16; 4096];
        let mut cb = (buf.len() * 2) as u32;
        // SAFETY: buf 为 4096 个 u16，cb 与之一致，API 会回写实际长度。
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut cb,
            )
        };
        if rc != ERROR_SUCCESS || cb < 2 {
            return None;
        }
        let units = (cb as usize / 2).saturating_sub(1).min(buf.len());
        let text = OsString::from_wide(&buf[..units]);
        let path = PathBuf::from(text);
        if path.as_os_str().is_empty() {
            None
        } else {
            Some(path)
        }
    }
}

/// 写注册表指针（`REG_SZ`，不需要提权）。
fn write_pointer(subkey: &str, dir: &Path) -> Result<(), String> {
    // 与 autostart 同一策略：测试构建不得写真实注册表。
    #[cfg(test)]
    {
        let _ = (subkey, dir);
        Ok(())
    }
    #[cfg(not(test))]
    {
        let sub = wide(subkey);
        let name = wide(REG_VALUE);
        let mut data: Vec<u16> = dir.as_os_str().encode_wide().collect();
        data.push(0);
        let cb = u32::try_from(data.len() * 2).map_err(|_| String::from("路径过长"))?;
        // SAFETY: sub/name 为以 0 结尾的 UTF-16；data 长度与 cb 一致。
        let rc = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                cb,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("写入数据目录指针失败（rc={rc}）"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_POLICY: Policy = Policy {
        registry_subkey: "Software\\TestProduct",
        log_file: "test-runtime.log",
    };

    fn path(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    /// 注册表值名是固定契约：改了就找不到用户上次选的目录。
    #[test]
    fn registry_value_name_is_stable() {
        assert_eq!(REG_VALUE, "DataDir");
    }

    /// 注册表指针优先：只要可用就不看 exe 目录。
    #[test]
    fn choose_prefers_registry_pointer() {
        let (dir, source) = choose(
            Some(path(r"D:\Data")),
            Some(path(r"C:\App")),
            path(r"C:\Fallback"),
            |_| true,
        );
        assert_eq!(dir, path(r"D:\Data"));
        assert_eq!(source, Source::Registry);
    }

    /// 没有指针时用 exe 所在目录。
    #[test]
    fn choose_uses_exe_dir_without_pointer() {
        let (dir, source) = choose(
            None,
            Some(path(r"C:\App")),
            path(r"C:\Fallback"),
            |_| true,
        );
        assert_eq!(dir, path(r"C:\App"));
        assert_eq!(source, Source::ExeDir);
    }

    /// 指针不可用时跳过它，继续看 exe 目录——不能卡在一个坏路径上。
    #[test]
    fn choose_skips_unusable_pointer() {
        let (dir, source) = choose(
            Some(path(r"Z:\Gone")),
            Some(path(r"C:\App")),
            path(r"C:\Fallback"),
            |p| p != Path::new(r"Z:\Gone"),
        );
        assert_eq!(dir, path(r"C:\App"));
        assert_eq!(source, Source::ExeDir);
    }

    /// 两者都不可写时回退到 `%LOCALAPPDATA%` 形态的目录。
    #[test]
    fn choose_falls_back_when_nothing_is_writable() {
        let (dir, source) = choose(
            Some(path(r"Z:\Gone")),
            Some(path(r"C:\App")),
            path(r"C:\Fallback"),
            |_| false,
        );
        assert_eq!(dir, path(r"C:\Fallback"));
        assert_eq!(source, Source::Fallback);
    }

    /// 没有 exe 目录（理论上不可能）时直接回退，不 panic。
    #[test]
    fn choose_without_exe_dir_falls_back() {
        let (dir, source) = choose(None, None, path(r"C:\Fallback"), |_| true);
        assert_eq!(dir, path(r"C:\Fallback"));
        assert_eq!(source, Source::Fallback);
    }

    /// 自有文件判据必须窄：不能把 exe 或无关 dll 当成自己的。
    #[test]
    fn owned_file_predicate_is_narrow() {
        for ours in [
            "config.json",
            "config.json.bak",
            "config-export.json",
            "glom-unmerge.state",
            "barwright-runtime.log",
            "test-runtime.log",
            "ShadeBarTap_v0.4.0_abc123.dll",
        ] {
            assert!(
                is_owned_file(OsStr::new(ours), TEST_POLICY.log_file),
                "{ours} 应判为自有文件"
            );
        }
        for foreign in [
            "barwright-app.exe",
            "unrelated.dll",
            "ShadeBarTap.dll",
            "readme.txt",
            "shadebar.log",
        ] {
            assert!(
                !is_owned_file(OsStr::new(foreign), TEST_POLICY.log_file),
                "{foreign} 不得判为自有文件"
            );
        }
    }
}
