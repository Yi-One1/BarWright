//! 栏匠家族共享窗口层。
//!
//! 两个产品（随影 ShadeBar / 栏匠 BarWright）**共用这一套窗口**，靠
//! [`Capabilities`] 决定各自看到哪些节。分层是这样切的：
//!
//! | 层 | 文件 | 认不认识 Tauri |
//! |---|---|---|
//! | 数据契约（节/组/开关/命令） | [`model`] | 不认识，纯逻辑，可单测 |
//! | 命令分发与装配点接口 | [`host`] | 不认识，纯逻辑，可单测 |
//! | Tauri 窗口与 IPC | [`window`] | 认识，只做接线 |
//!
//! 这样"谁能看到什么、命令怎么校验"这些真正容易写错的东西全部落在可测的两层里，
//! Tauri 那层只剩"把窗口开出来、把命令转过去"。
//!
//! # 典型用法
//!
//! ```
//! use std::sync::Arc;
//! use wb_ui::{Capabilities, Model, ProductInfo, UiCommand, Window, WindowSpec};
//!
//! # struct Host;
//! # impl wb_ui::UiHost for Host {
//! #     fn model(&self) -> Model { unimplemented!() }
//! #     fn command(&self, _cmd: UiCommand) -> Result<(), String> { Ok(()) }
//! #     fn data_dir(&self) -> Option<std::path::PathBuf> { None }
//! # }
//! # fn demo(host: Host) -> Result<(), String> {
//! let window = Window::open(Arc::new(host), WindowSpec::new("栏匠 BarWright"))?;
//! window.show();
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]

pub mod app_settings;
pub mod field;
pub mod host;
pub mod model;
pub mod window;

pub use app_settings::{
    accent_index, accent_key, accent_options, app_group, appearance_group, close_options,
    theme_index, theme_key, theme_options, tray_action_index, tray_action_key,
    tray_action_options, Accent, AppValues, AppearanceValues, CloseAction as AppCloseAction,
    ThemeChoice, TrayAction,
};
pub use field::{ChoiceCondition, ChoiceOption, Control, Field};
pub use host::{
    dispatch, set_toggle_value, CloseAction, InitialView, UiHost, ViewMemory, WindowSpec,
};
pub use model::{
    assemble, Capabilities, ColorPair, Group, ItemId, Model, ProductInfo, Row, Section,
    SectionContent, SectionId, Toggle, UiCommand, UpdateInfo,
};
pub use window::Window;
