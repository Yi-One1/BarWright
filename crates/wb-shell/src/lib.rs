//! 栏匠家族共享壳：两个产品都要、但与具体功能无关的能力。
//!
//! 边界（`docs/00-repo-layout.md`）：壳**不认识任何功能**，也不出现产品名。
//! 谁带哪个功能由两个 `*-app` 的 `main.rs` 决定。
//!
//! 当前只有配置落盘一层；托盘、日志、注入宿主按阶段二的分组陆续搬入。

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod config_store;
