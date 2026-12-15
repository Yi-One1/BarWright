//! 原生 Rust 窗口层：布局、主题、Direct2D 渲染与 Win32 宿主。
//!
//! 取代旧的 Tauri/WebView2 前端：运行时不再需要 WebView2、浏览器进程、
//! JavaScript/TypeScript/CSS/HTML。

pub mod draw;
pub mod icon;
pub mod layout;
pub mod render;
pub mod theme;

use std::sync::{Arc, OnceLock};

/// 共用的渐变图标（嵌入 exe，解码一次）。
pub fn logo_data() -> Arc<draw::ImageData> {
    static LOGO: OnceLock<Arc<draw::ImageData>> = OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(
            draw::decode_png(include_bytes!("../logo.png"))
                .expect("内嵌 logo.png 无法解码"),
        )
    })
    .clone()
}
