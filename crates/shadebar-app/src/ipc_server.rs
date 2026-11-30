//! 单实例守卫与第二实例激活（架构 §8.4 T04.1 / A-01 / FR-01）。
//!
//! # 与 §7.1 时序图的偏差（有意为之，已记录到 spike-report §11）
//!
//! 架构 §7.1 用 `Local\ShadeBar.SingleInstance` 互斥体 + `\\.\pipe\ShadeBar.activate`
//! 命名管道完成激活。本实现保留**同一个互斥体**（`SINGLE_INSTANCE_MUTEX`），
//! 但把激活通道换成「`FindWindowW` 找主窗口 + `PostMessageW(WM_APP+1)`」：
//!
//! * 行为判据 A-01 不变：连续双击 5 次进程数恒为 1，第 2~5 次 ≤1 s 退出并弹出
//!   既有设置窗口；
//! * 命名管道需要常驻监听线程 + `Win32_System_Pipes` / `Win32_Storage_FileSystem`
//!   两组绑定与 `ReadFile`/`WriteFile` 生命周期；窗口消息是同一线程内的
//!   `PostMessage`，无额外线程、无额外 IPC 状态、无句柄泄漏面；
//! * 体积门禁（<400 KB 软目标）下，少一个监听线程与一组管道绑定是实质收益。
//!
//! `ACTIVATE_PIPE_NAME`（`\\.\pipe\ShadeBar.activate`）常量仍保留在
//! `wb-core::lib.rs`，供后续版本若需要跨会话/无窗口激活时复用。
//!
//! # 与共享壳的关系
//!
//! 互斥体与 "找窗口 + 投递消息" 的机制已在 `wb_shell::single_instance`；
//! 本文件只保留**随影自己的**窗口类名与消息号，并把壳的能力绑定到本产品身份上。
//! 两个产品因此共用同一份实现而互不串扰（互斥体名与窗口类名各不相同）。

use wb_core::SINGLE_INSTANCE_MUTEX;

pub use wb_shell::single_instance::{SingleInstanceGuard, post_to_main};

/// 主窗口类名（`window.rs` 与本模块共用，物理上不可能漂移）。
pub const MAIN_WINDOW_CLASS: &str = "ShadeBar.MainWindow";

/// 自定义激活消息（`WM_APP + 1` = 0x8001），由第二实例投递给既有主窗口。
pub const WM_SHADEBAR_ACTIVATE: u32 = 0x8001;
/// 自定义托盘消息（`WM_APP + 2`）。
pub const WM_SHADEBAR_TRAY: u32 = 0x8002;
/// 自定义诊断刷新消息（`WM_APP + 3`，采样线程 1 Hz 节流投递）。
pub const WM_SHADEBAR_DIAG: u32 = 0x8003;

/// 尝试成为唯一实例。
///
/// 返回 `Some(guard)` 表示本进程是首实例（调用方必须把 guard 活到消息循环结束）；
/// 返回 `None` 表示互斥体已存在或创建失败 —— 调用方应立即激活既有窗口并退出。
#[must_use]
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    wb_shell::single_instance::acquire(SINGLE_INSTANCE_MUTEX)
}

/// 第二实例：找到既有主窗口并投递激活消息。返回是否成功投递。
///
/// 找不到窗口（例如首实例正在启动、窗口尚未创建）返回 `false`；调用方仍然
/// 立即退出，进程数恒为 1（A-01 的「进程数」判据不受影响）。
#[must_use]
pub fn activate_existing() -> bool {
    wb_shell::single_instance::activate_existing(MAIN_WINDOW_CLASS, WM_SHADEBAR_ACTIVATE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::HWND;

    #[test]
    fn window_class_is_stable_and_non_empty() {
        assert_eq!(MAIN_WINDOW_CLASS, "ShadeBar.MainWindow");
        assert!(!MAIN_WINDOW_CLASS.is_empty());
    }

    #[test]
    fn custom_messages_are_in_wm_app_private_range_and_unique() {
        for m in [WM_SHADEBAR_ACTIVATE, WM_SHADEBAR_TRAY, WM_SHADEBAR_DIAG] {
            assert!((0x8000..=0xBFFF).contains(&m), "{m} 不在 WM_APP 私有区间");
        }
        assert_ne!(WM_SHADEBAR_ACTIVATE, WM_SHADEBAR_TRAY);
        assert_ne!(WM_SHADEBAR_TRAY, WM_SHADEBAR_DIAG);
        assert_ne!(WM_SHADEBAR_ACTIVATE, WM_SHADEBAR_DIAG);
    }

    #[test]
    fn posting_to_invalid_window_is_a_no_op() {
        assert!(!post_to_main(HWND::default(), WM_SHADEBAR_DIAG, 0, 0));
    }
}
