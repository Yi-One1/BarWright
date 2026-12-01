//! 栏匠的数据目录策略参数。
//!
//! 选择顺序、迁移与清理逻辑都在 [`wb_shell::storage`]——随影用的是同一份实现，
//! 本文件只声明栏匠自己的注册表子键与日志文件名。

use std::path::{Path, PathBuf};

use wb_shell::storage::{ChangeReport, Policy};

/// 栏匠的数据目录策略。
pub const POLICY: Policy = Policy {
    registry_subkey: "Software\\BarWright",
    log_file: "barwright-runtime.log",
};

/// 启动时准备数据目录：解析 → 设置进程级覆盖 → 迁移并清理旧目录。
pub fn prepare() -> PathBuf {
    wb_shell::storage::prepare(&POLICY)
}

/// 把数据目录整体搬到一个新位置。
///
/// # Errors
///
/// 新旧目录互相包含、复制失败或注册表写入失败；失败时旧目录与配置保持原样。
pub fn change_to(target: &Path) -> Result<ChangeReport, String> {
    wb_shell::storage::change_to(&POLICY, target)
}
