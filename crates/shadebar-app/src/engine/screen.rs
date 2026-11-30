//! 真实抓屏实现已迁至 `wb-recolor`（着色采样专用）；本模块只保留路径别名，
//! 让 `engine` 侧的既有调用点（`EngineSession` 与 `--verify` 取证档）零改动。
//!
//! 实现与设计说明见 [`wb_recolor::screen`]：复用 `HDC` + `CreateDIBSection` + `BitBlt`，
//! 尺寸不变时不重建 DIB，热路径不触碰分配器。

pub use wb_recolor::screen::*;
