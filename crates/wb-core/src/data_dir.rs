//! 进程级数据目录：默认 `%LOCALAPPDATA%\<身份数据目录>`，产品可在启动时覆盖。
//!
//! # 为什么放在核心库
//!
//! 配置、日志、载荷的所属在壳（`wb-shell`），功能状态文件在功能 crate
//! （`wb-glom`），而功能 crate 按依赖方向不能依赖壳。三者必须指向**同一个**
//! 目录，所以"当前数据目录"这个进程级事实只能落在共同依赖的核心库里。
//!
//! 默认值保持既有行为：随影的数据目录仍是 `%LOCALAPPDATA%\ShadeBar\`；
//! 栏匠在启动时用 [`set`] 指向 exe 所在目录（见 `barwright-app/src/storage.rs`）。

use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

/// 覆盖值。产品启动时写一次；用户改数据目录时再写一次，之后只读。
static OVERRIDE: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();

fn slot() -> &'static RwLock<Option<PathBuf>> {
    OVERRIDE.get_or_init(|| RwLock::new(None))
}

/// 默认数据目录：`%LOCALAPPDATA%\<当前身份的数据目录名>`。
///
/// 取不到 `LOCALAPPDATA` 时回退到当前工作目录下的同名目录（A-11）。
#[must_use]
pub fn default_dir() -> PathBuf {
    let name = crate::identity::current().data_dir;
    match std::env::var_os("LOCALAPPDATA") {
        Some(base) => PathBuf::from(base).join(name),
        None => PathBuf::from(".").join(name),
    }
}

/// 进程当前使用的数据目录：有覆盖用覆盖，否则 [`default_dir`]。
///
/// 读多写少，用 `RwLock`；锁被毒化时退回默认值而不是 panic。
#[must_use]
pub fn current() -> PathBuf {
    let guard = slot().read().unwrap_or_else(|e| e.into_inner());
    match guard.as_ref() {
        Some(dir) => dir.clone(),
        None => default_dir(),
    }
}

/// 覆盖当前数据目录。产品启动时调用一次；用户改目录后再调用一次。
pub fn set(dir: PathBuf) {
    let mut guard = slot().write().unwrap_or_else(|e| e.into_inner());
    *guard = Some(dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 默认值必须跟着身份走：默认（未 init）身份是随影。
    #[test]
    fn default_dir_ends_with_identity_dir() {
        let dir = default_dir();
        assert!(
            dir.ends_with(crate::identity::current().data_dir),
            "数据目录必须落在身份目录下：{}",
            dir.display()
        );
    }

    /// 没设置覆盖时必须回落到默认目录。
    #[test]
    fn current_falls_back_to_default_without_override() {
        assert_eq!(current(), default_dir());
    }
}
