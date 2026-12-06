//! 栏匠的自动更新策略。
//!
//! 检查、下载、校验、静默替换与助手进程全部在 [`wb_shell::update`]——随影用的是
//! 同一份实现。本文件只声明栏匠自己的 tag / 资产 / 安装标记约定。
//!
//! # 边界
//!
//! * 只认家族版本 tag：统一后是 `v<版本>`，历史发布是 `barwright-v<版本>`。
//!   仓库里同一个 Release 还带着随影的资产，所以**必须**按资产前缀区分，
//!   不能用 `releases/latest`。
//! * **只有安装版能自动替换**。便携版没有可依附的安装目录，只提示、
//!   并把用户送到发布页。
//! * 安装包必须带 GitHub 资产 `digest`（sha256）；拿不到哈希时不自动安装。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use wb_shell::update::{self, Policy};
use wb_ui::UpdateInfo;

// parse_version / REG_INSTALL_DIR / RELEASE_PAGE 只在测试里核对，二进制入口不直接调用。
#[allow(unused_imports)]
pub use wb_shell::update::{
    parse_version, Candidate, State, Status, REG_INSTALL_DIR, RELEASE_PAGE,
};

/// 栏匠的更新策略。
pub const POLICY: Policy = Policy {
    registry_subkey: "Software\\BarWright",
    tag_prefix: "barwright-v",
    // 统一版本线后使用不带前缀的 `v1.7.0`；历史 tag（barwright-v*）继续认。
    accept_plain_v: true,
    // GitHub 会滤掉 Release 资产名里的中文（本地/发布说明仍用中文名），
    // 因此匹配名只保留英文部分。
    asset_prefix: "BarWright",
    asset_suffix: "_setup.exe",
    exe_name: "barwright-app.exe",
    user_agent: "BarWright",
    temp_prefix: "barwright-update",
};

/// 数据目录指针与安装标记共用的注册表位置。
#[allow(dead_code)] // 只在测试里核对与 POLICY 的一致性
pub const REG_SUBKEY: &str = POLICY.registry_subkey;
/// 栏匠自己的 Release tag 前缀。
#[allow(dead_code)] // 只在测试里核对与 POLICY 的一致性
pub const TAG_PREFIX: &str = POLICY.tag_prefix;
/// 安装器写入的程序文件名。
#[allow(dead_code)] // 只在测试里核对与 POLICY 的一致性
const INSTALLED_EXE: &str = POLICY.exe_name;

/// 共享状态 → 窗口层形态。
#[must_use]
pub fn to_info(status: &Status) -> UpdateInfo {
    let info = status.to_info();
    UpdateInfo {
        state: info.state,
        current: info.current,
        latest: info.latest,
        installed: info.installed,
        note: info.note,
        notes: info.notes,
        can_install: info.can_install,
    }
}

/// 查一次更新。网络失败也返回 `Status`，不向上抛。
#[must_use]
pub fn check(current: &str, installed: bool) -> Status {
    update::check(&POLICY, current, installed)
}

/// 从发布列表里挑出比 `current` 新的最高版本（纯函数）。
///
/// # Errors
///
/// 响应不是合法的发布数组。
#[allow(dead_code)] // 产品侧保留的纯函数入口，供诊断与后续接线
pub fn pick_release(json: &str, current: &str) -> Result<Option<Candidate>, String> {
    update::pick_release(&POLICY, json, current)
}

/// 本进程是不是安装版。
#[must_use]
pub fn is_installed() -> bool {
    update::is_installed(&POLICY)
}

/// 纯安装版判据。
#[must_use]
#[allow(dead_code)] // 产品侧保留的纯函数入口，供诊断与后续接线
pub fn is_installed_in(exe_dir: Option<&Path>, install_dir: Option<&Path>) -> bool {
    update::is_installed_in(exe_dir, install_dir)
}

/// 打开发布页（便携版或发布不完整时用）。
///
/// # Errors
///
/// 启动浏览器失败。
pub fn open_release_page(url: &str) -> Result<(), String> {
    update::open_release_page(url)
}

/// 下载并校验安装包，返回本地路径。
///
/// # Errors
///
/// 状态不是"可安装"、下载失败、校验文件缺失或哈希不一致。
pub fn stage(status: &Status) -> Result<PathBuf, String> {
    update::stage(&POLICY, status)
}

/// 把当前 exe 复制到 `%TEMP%` 并以 `--apply-update` 启动。
///
/// # Errors
///
/// 复制或启动失败。
pub fn spawn_helper(setup: &Path, target_exe: &Path) -> Result<(), String> {
    update::spawn_helper(&POLICY, setup, target_exe)
}

/// 安装后要拉起的 exe。
#[must_use]
pub fn installed_exe(current: &Path) -> PathBuf {
    update::installed_exe(&POLICY, current)
}

/// 更新助手的入口。不是助手模式时返回 `None`。
#[must_use]
pub fn run_helper_if_requested(args: &[String]) -> Option<ExitCode> {
    update::run_helper_if_requested(&POLICY, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_location_matches_installer_contract() {
        assert_eq!(REG_SUBKEY, "Software\\BarWright");
        assert_eq!(REG_INSTALL_DIR, "InstallDir");
        assert_eq!(TAG_PREFIX, "barwright-v");
        assert_eq!(INSTALLED_EXE, "barwright-app.exe");
        // GitHub 上的安装包资产名：<英文名>_v<版本>_setup.exe（中文会被滤掉）
        assert_eq!(POLICY.asset_prefix, "BarWright");
    }

    /// 状态到窗口形态的映射必须字段齐全，前端才能照常渲染。
    #[test]
    fn status_maps_to_window_shape() {
        let mut status = Status::idle("0.3.0", true);
        status.state = State::Available;
        status.latest = Some(String::from("0.4.0"));
        let info = to_info(&status);
        assert_eq!(info.state, "available");
        assert_eq!(info.current, "0.3.0");
        assert_eq!(info.latest.as_deref(), Some("0.4.0"));
        assert!(!info.can_install, "缺安装包地址时不能自动安装");
    }
}
