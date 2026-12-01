//! 随影的宿主窗口类名。
//!
//! 第二实例的 `FindWindowW` 与托盘回调都按这个名字找窗口。它必须与栏匠不同，
//! 否则两个产品会互相唤醒。互斥体、激活投递等通用机制在 `wb_shell` 里。
//!
//! 名字自 v1.5 起就是 `ShadeBar.MainWindow`，**不得改动**：老版本的第二实例
//! 还在按它找窗口。

/// 主窗口类名（第二实例激活与托盘宿主共用）。
pub const MAIN_WINDOW_CLASS: &str = "ShadeBar.MainWindow";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_class_is_stable_and_non_empty() {
        assert_eq!(MAIN_WINDOW_CLASS, "ShadeBar.MainWindow");
        assert!(!MAIN_WINDOW_CLASS.is_empty());
    }
}
