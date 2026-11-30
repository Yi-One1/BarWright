//! 内嵌载荷的释放宿主：把编译期内嵌的字节落到产品数据目录，返回可用路径。
//!
//! 只做"落盘 + 同名复用"，不关心载荷内容与文件名——这些由调用方传入。
//! 同一时间只允许一个实例（单实例守卫保证），因此不存在覆盖正在使用的文件。

use std::path::PathBuf;

/// 把 `bytes` 释放到 `<产品数据目录>\<file_name>` 并返回路径。
///
/// 策略（与随影既有实现一致）：
///
/// * 先尝试覆盖写：正常情况下去覆盖旧文件，保证磁盘上的就是当前版本；
/// * 写失败时最常见的成因是**该文件已被目标进程映射**（按需加载锁）；
///   此时只要磁盘文件大小与内嵌字节一致就复用——调用方的文件名应含内容指纹，
///   "同名即同内容"因此成立；
/// * 目录建不出来或复用条件不成立时返回 `None`。
#[must_use]
pub fn ensure_embedded(file_name: &str, bytes: &[u8]) -> Option<PathBuf> {
    let dir = crate::config_store::data_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let path = dir.join(file_name);
    if std::fs::write(&path, bytes).is_ok() {
        return Some(path);
    }
    match std::fs::metadata(&path) {
        Ok(m) if m.len() == bytes.len() as u64 => Some(path),
        _ => None,
    }
}
