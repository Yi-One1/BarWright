//! 着色功能的装配适配层（功能本体在 `wb-recolor`）。
//!
//! 这里只做随影特有的一件事：内嵌载荷的字节、文件名与释放
//! （落盘策略在壳的 [`wb_shell::payload`]）。
//!
//! 「设置 → 运行时配置」的换算已经收进 `wb-settings` 的
//! `Settings::to_runtime_cfg()`，两个产品共用一份，这里不再有第二套映射。

use std::path::PathBuf;

/// 内嵌的载荷 DLL。构建前必须先产出 `payload/build/ShadeBarTap.dll`。
static PAYLOAD_DLL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../payload/build/ShadeBarTap.dll"
));

/// 把内嵌载荷释放到产品数据目录并返回可用路径。
///
/// 文件名带版本 + 内容指纹：explorer 已加载同名模块时 `LoadLibrary` 不会再跑
/// `DllMain`，指纹可保证**内容变了就一定加载新代码**（v1.1 实测踩坑）。
#[must_use]
pub fn ensure_payload_dll() -> Option<PathBuf> {
    let name = format!(
        "ShadeBarTap_v{}_{}.dll",
        env!("CARGO_PKG_VERSION"),
        env!("SB_PAYLOAD_TAG")
    );
    wb_shell::payload::ensure_embedded(&name, PAYLOAD_DLL)
}
