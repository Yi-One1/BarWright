//! `wb-ui` 的构建脚本。
//!
//! 只做一件事：让 `tauri-build` 校验 `tauri.conf.json` 并把前端资源接进编译。
//!
//! **显式关掉清单内嵌**（`new_without_app_manifest`）：两个产品各自的 `.rc` 已经
//! 带了 manifest（PerMonitorV2 与 asInvoker），这里再塞一份会变成两份资源打架。
//! 图标同理——`bundle.icon` 留空，产品图标由各自的 `.rc` 提供。

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().windows_attributes(
            tauri_build::WindowsAttributes::new_without_app_manifest(),
        ),
    )
    .expect("tauri-build 失败：tauri.conf.json 不合法或前端资源缺失");
}
