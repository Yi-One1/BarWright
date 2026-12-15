//! 栏匠家族共享配置模型：schema 2 的结构化设置。
//!
//! # 为什么单独一层
//!
//! 两个产品在"设置"上有同一套值（颜色自适应、外观、托盘行为），但此前各存一份：
//! 随影是 77 项扁平数组 + 手写的"节 → 键"表，栏匠是结构体 + 另一套位置数组。
//! 同功能出现两套实现，任何一侧改字段都可能漏同步。
//!
//! 本 crate 把"值长什么样、怎么序列化、怎么换算成运行时配置"收成一份：
//!
//! * [`Settings`] 按功能分节（颜色 / 端色 / 外观 / 应用 / 任务栏）；
//! * 序列化由 `ColorSettings` 的 serde 实现与各节的 derive 完成，
//!   没有任何"第 N 项对应哪个设置"的手写表；
//! * 旧文件的 77 / N 项数组仍由各产品读一次并迁移，迁移代码只跑一次，
//!   之后落盘只写 schema 2。
//!
//! 产品差异（默认值、界面显示哪些项）留在各产品 crate，不在这一层判断产品名。

pub mod app;
pub mod settings;
pub mod store;

pub use app::{
    accent_index, accent_key, theme_index, theme_key, tray_action_index, tray_action_key, Accent,
    CloseAction, ThemeChoice, TrayAction, ACCENT_DISPLAY, ACCENT_KEY, AUTOSTART_KEY,
    CLOSE_ACTION_KEY, DATA_DIR_KEY, DEFAULT_ACCENT, DEFAULT_AUTOSTART, DEFAULT_START_MINIMIZED,
    DEFAULT_THEME, DEFAULT_TRAY_DOUBLE, DEFAULT_TRAY_SINGLE, START_MINIMIZED_KEY, THEME_KEY,
    TRAY_DOUBLE_KEY, TRAY_SINGLE_KEY,
};
pub use settings::{App, Appearance, Endpoints, Settings, Taskbar};
pub use store::{
    backup, encode, load, parse, save_atomic, Document, LoadOutcome, CONFIG_FILE_NAME,
    SCHEMA_VERSION,
};