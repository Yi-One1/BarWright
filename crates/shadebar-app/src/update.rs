//! 随影的自动更新策略。
//!
//! 检查、下载、校验、静默替换与助手进程全部在 [`wb_shell::update`]——栏匠用的是
//! 同一份实现。本文件只声明随影自己的 tag / 资产 / 安装标记约定。
//!
//! # 历史发布形态
//!
//! 随影早先的 Release tag 是不带前缀的 `v1.5.6`，资产是便携版
//! `ShadeBar_v1.5.6.exe`（没有安装包与 `.sha256`）。因此这里同时接受
//! `shadebar-v<版本>` 与历史形态；没有安装包时只提示并打开发布页，
//! 绝不尝试替换文件。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use wb_shell::update::{self, Policy};
use wb_ui::UpdateInfo;

pub use wb_shell::update::{State, Status};

/// 随影的更新策略。
pub const POLICY: Policy = Policy {
    registry_subkey: "Software\\ShadeBar",
    tag_prefix: "shadebar-v",
    accept_plain_v: true,
    // GitHub 会滤掉 Release 资产名里的中文（本地/发布说明仍用中文名），
    // 因此匹配名只保留英文部分。
    asset_prefix: "ShadeBar",
    asset_suffix: "_setup.exe",
    exe_name: "shadebar-app.exe",
    user_agent: "ShadeBar",
    temp_prefix: "shadebar-update",
};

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

/// 本进程是不是安装版。
#[must_use]
pub fn is_installed() -> bool {
    update::is_installed(&POLICY)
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
    fn policy_matches_release_contract() {
        assert_eq!(POLICY.registry_subkey, "Software\\ShadeBar");
        let accept_plain_v = POLICY.accept_plain_v;
        assert!(accept_plain_v, "历史发布是不带前缀的 v1.5.6");
        // GitHub 上的安装包资产名：<英文名>_v<版本>_setup.exe（中文会被滤掉）
        assert_eq!(POLICY.asset_prefix, "ShadeBar");
    }

    /// 状态到窗口形态的映射必须字段齐全，前端才能照常渲染。
    #[test]
    fn status_maps_to_window_shape() {
        let mut status = Status::idle("1.5.6", false);
        status.state = State::UpToDate;
        let info = to_info(&status);
        assert_eq!(info.state, "up-to-date");
        assert_eq!(info.current, "1.5.6");
        assert!(!info.can_install, "便携版永远不自动替换");
    }
}
