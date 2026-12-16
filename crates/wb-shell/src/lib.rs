//! 栏匠家族共享壳：两个产品都要、但与具体功能无关的能力。
//!
//! 边界（`docs/00-repo-layout.md`）：壳**不认识任何功能**，也不出现产品名。
//! 谁带哪个功能由两个 `*-app` 的 `main.rs` 决定。
//!
//! 已落地：配置落盘（[`config_store`]）、数据目录文件操作（[`data_dir`]）、
//! 数据目录策略与迁移（[`storage`]）、系统文件夹选择框（[`dialog`]）、
//! 单实例与激活投递（[`single_instance`]）、托盘机制（[`tray`]）、
//! 隐藏宿主窗口与消息循环（[`host`]）、日志追加写（[`logging`]）、
//! 内嵌载荷释放（[`payload`]）、最小 HTTPS 客户端（[`net`]）、SHA-256（[`sha256`]）、
//! 系统通知归属身份（[`notify_identity`]）、
//! 运行标记与崩溃收尾（[`session`]）与自动更新（[`update`]）。

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod config_store;
pub mod data_dir;
pub mod dialog;
pub mod host;
pub mod logging;
pub mod net;
pub mod notify_identity;
pub mod payload;
pub mod session;
pub mod sha256;
pub mod single_instance;
pub mod storage;
pub mod tray;
pub mod update;
