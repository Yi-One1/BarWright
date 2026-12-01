//! 随影的托盘：统一图标、4 项菜单与左键动作。
//!
//! 挂载/更新、图标位图生成、菜单弹出与单击/双击判别都在 `wb_shell::tray`；
//! 本文件只保留**随影自己的**东西：托盘 ID、菜单命令 ID、文案与左键动作语义。
//!
//! * 图标自 C 组起与栏匠统一：优先从本 exe 的 `1 ICON "barwright.ico"` 资源
//!   取 16×16 像素；取不到时回退到程序生成的 A·对分图案，绝不挂空白图标。
//! * 菜单 4 项：打开设置 / 开机自启动（勾选）/ 版本号（灰显）/ 退出。
//! * S-40 左键单击、S-51 左键双击各三选一；双击动作非「无操作」时单击会等待
//!   双击窗口（`click_plan`），由装配点负责挂起与取消。
//! * 权限模型：全程普通权限，无 `runas`、无提权入口（FR-20 / NFR-11）。

use wb_core::PRODUCT_NAME;
use windows::Win32::Foundation::HWND;

use crate::config::{Config, SettingKey};

pub use wb_shell::tray::{click_plan, is_left_click, ClickPlan, IconPixels};

/// 托盘图标 ID（本进程唯一）。
pub const TRAY_UID: u32 = 1;
/// 托盘菜单命令 ID 基址。
pub const MENU_ID_BASE: u32 = 0x5100;
/// 打开设置。
pub const MENU_OPEN: u32 = 0x5100;
/// 开机自启动（勾选项）。
pub const MENU_AUTOSTART: u32 = 0x5101;
/// 版本号（灰显只读项，不发命令，仅展示）。
pub const MENU_VERSION: u32 = 0x5102;
/// 退出。
pub const MENU_EXIT: u32 = 0x5103;

/// 图标边长（像素）。必须与壳的像素缓冲边长一致（见测试）。
const ICON_SIZE: i32 = 16;

/// 随影的托盘图标：壳负责系统调用，本类型负责随影的文案与像素。
pub struct TrayIcon {
    inner: wb_shell::tray::TrayIcon,
}

impl TrayIcon {
    /// 创建托盘图标。失败时内部状态为"未挂载"，调用方仍可继续（不崩溃）。
    #[must_use]
    pub fn add(hwnd: HWND) -> Self {
        Self {
            inner: wb_shell::tray::TrayIcon::add(&request(hwnd, PRODUCT_NAME)),
        }
    }

    /// explorer 重启后重新对齐图标状态（先 `NIM_MODIFY` 探测，失败再 `NIM_ADD`）。
    pub fn reattach(&mut self, hwnd: HWND) -> wb_shell::tray::TrayOutcome {
        let outcome = self.inner.reattach(&request(hwnd, PRODUCT_NAME));
        if let wb_shell::tray::TrayOutcome::Failed { first, code } = outcome {
            log_tray_failure(first, code);
        }
        outcome
    }

    /// 移除托盘图标。
    pub fn remove(&mut self, hwnd: HWND) {
        self.inner.remove(hwnd, TRAY_UID);
    }

    /// 是否已成功添加。
    #[must_use]
    pub fn is_added(&self) -> bool {
        self.inner.is_added()
    }

    /// 首启气泡引导用户开启自启（S-02 默认关）。
    pub fn show_balloon(hwnd: HWND) {
        wb_shell::tray::TrayIcon::balloon(
            hwnd,
            TRAY_UID,
            PRODUCT_NAME,
            "右键托盘图标可以打开设置；需要开机自启时在「通用」里打开。",
        );
    }

    /// 弹出 4 项右键菜单：设置 / 开机启动 / 版本号（灰显）/ 退出。
    pub fn show_menu(hwnd: HWND, cfg: &Config) {
        let autostart = cfg.get(SettingKey::S02) != 0;
        let version = format!("版本 v{}", env!("CARGO_PKG_VERSION"));
        let rows: [(u32, &str, bool, bool); 4] = [
            (MENU_OPEN, "打开设置", false, false),
            (MENU_AUTOSTART, "开机自启动", autostart, false),
            (MENU_VERSION, version.as_str(), false, true),
            (MENU_EXIT, "退出", false, false),
        ];
        let items: Vec<wb_shell::tray::MenuItem<'_>> = rows
            .iter()
            .map(|(id, text, checked, grayed)| wb_shell::tray::MenuItem {
                id: *id,
                text,
                checked: *checked,
                grayed: *grayed,
            })
            .collect();
        wb_shell::tray::TrayIcon::show_menu(hwnd, &items);
    }
}

/// S-40 / S-51 左键动作：0=打开设置，1=打开托盘菜单，2=无操作。
pub fn handle_left_action(hwnd: HWND, action: i64, cfg: &Config) {
    match action {
        0 => {
            // 交给主窗口的激活消息，与单实例激活走同一条路径。
            let _ = wb_shell::single_instance::post_to_main(
                hwnd,
                wb_shell::host::ACTIVATE_MSG,
                0,
                0,
            );
        }
        1 => TrayIcon::show_menu(hwnd, cfg),
        _ => {}
    }
}

/// 组装一次挂载/更新所需的输入。
fn request<'a>(hwnd: HWND, tip: &'a str) -> wb_shell::tray::TrayRequest<'a> {
    wb_shell::tray::TrayRequest {
        hwnd,
        uid: TRAY_UID,
        callback_msg: wb_shell::host::TRAY_MSG,
        tip,
        pixels: icon_bgra(),
    }
}

/// 随影图标的 BGRA 像素（只算一次：像素与状态无关，恒定）。
///
/// 先取 exe 里的统一图标资源；取不到（旧构建、资源损坏）时回退到 A·对分图案。
fn icon_bgra() -> &'static IconPixels {
    static PIXELS: std::sync::OnceLock<IconPixels> = std::sync::OnceLock::new();
    PIXELS.get_or_init(|| {
        wb_shell::tray::icon_pixels_from_resource(1).unwrap_or_else(programmatic_icon)
    })
}

/// 程序生成的 A·对分图标（兜底）。
fn programmatic_icon() -> IconPixels {
    let mut buf = [0u8; wb_shell::tray::ICON_BYTES];
    let edge = ICON_SIZE as usize;
    for y in 0..edge {
        for x in 0..edge {
            let px = icon_pixel(x, y);
            let idx = (y * edge + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&px);
        }
    }
    buf
}

/// 托盘挂载 / 更新失败最多记 3 行：失败时心跳会按 1 Hz 重试，不设预算会刷爆日志。
fn log_tray_failure(first: bool, err: u32) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static BUDGET: AtomicUsize = AtomicUsize::new(3);
    if BUDGET
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
        .is_ok()
    {
        crate::config::note(&format!(
            "tray {} failed: err={}",
            if first { "NIM_ADD" } else { "NIM_MODIFY" },
            err
        ));
    }
}

/// A·对分图标的三色（BGRA，DIB 口径）；不引入第四色。
const ICON_DARK: [u8; 4] = [0x1A, 0x1A, 0x1A, 0xFF];
const ICON_WHITE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
const ICON_GRAY: [u8; 4] = [0x59, 0x59, 0x59, 0xFF];
const ICON_CLEAR: [u8; 4] = [0x00, 0x00, 0x00, 0x00];

/// 16 px 的轮廓参数：外框 1 px、中缝 2 px、圆角 = 16×22% = 4 px。
const ICON_FRAME: f32 = 1.0;
const ICON_RADIUS: f32 = 4.0;
/// 中缝按 45° 垂直宽度 2 px 计，x+y 方向的间隔是 `2×√2`。
const ICON_SEAM_HALF: f32 = std::f32::consts::SQRT_2;

/// 点是否落在圆角矩形里。
fn in_rounded_rect(u: f32, v: f32, lo: f32, hi: f32, r: f32) -> bool {
    let cx = u.clamp(lo + r, hi - r);
    let cy = v.clamp(lo + r, hi - r);
    (u - cx) * (u - cx) + (v - cy) * (v - cy) <= r * r
}

/// A·对分图标的一个像素（BGRA）。纯函数。
#[must_use]
fn icon_pixel(x: usize, y: usize) -> [u8; 4] {
    let u = x as f32 + 0.5;
    let v = y as f32 + 0.5;

    if !in_rounded_rect(u, v, 0.0, ICON_SIZE as f32, ICON_RADIUS) {
        return ICON_CLEAR;
    }
    if !in_rounded_rect(
        u,
        v,
        ICON_FRAME,
        ICON_SIZE as f32 - ICON_FRAME,
        ICON_RADIUS - ICON_FRAME,
    ) {
        return ICON_GRAY;
    }
    let total = u + v;
    if total <= ICON_SIZE as f32 - ICON_SEAM_HALF {
        ICON_DARK
    } else if total >= ICON_SIZE as f32 + ICON_SEAM_HALF {
        ICON_WHITE
    } else {
        ICON_GRAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_menu_ids_are_sequential_and_unique() {
        let ids = [MENU_OPEN, MENU_AUTOSTART, MENU_VERSION, MENU_EXIT];
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(*id, MENU_ID_BASE + i as u32);
        }
        assert_eq!(ids[0], 0x5100);
        assert_eq!(ids[3], 0x5103);
    }

    /// 双击默认「无操作」，不改变单击手感。
    #[test]
    fn tray_click_defaults_are_documented() {
        let cfg = Config::default();
        assert_eq!(cfg.get(SettingKey::S40), 0, "左键单击默认打开设置");
        assert_eq!(cfg.get(SettingKey::S51), 2, "左键双击默认无操作");
        for key in [SettingKey::S40, SettingKey::S51] {
            let m = key.meta();
            assert_eq!((m.min, m.max), (0, 2));
        }
    }

    /// 像素缓冲边长必须与壳一致，否则 `copy_from_slice` 会当场 panic。
    #[test]
    fn icon_size_matches_shell_pixel_buffer() {
        assert_eq!(ICON_SIZE, wb_shell::tray::ICON_EDGE);
        assert_eq!(
            (ICON_SIZE * ICON_SIZE * 4) as usize,
            wb_shell::tray::ICON_BYTES
        );
        assert_eq!(programmatic_icon().len(), wb_shell::tray::ICON_BYTES);
    }

    #[test]
    fn icon_pixel_corners_are_transparent() {
        for (x, y) in [(0, 0), (15, 0), (0, 15), (15, 15)] {
            assert_eq!(icon_pixel(x, y), ICON_CLEAR, "角落 ({x},{y})");
        }
    }

    #[test]
    fn icon_pixel_is_diagonally_split() {
        assert_eq!(icon_pixel(2, 2), ICON_DARK);
        assert_eq!(icon_pixel(13, 13), ICON_WHITE);
        assert_eq!(icon_pixel(0, 8), ICON_GRAY, "1 px 深灰外框");
        assert_eq!(icon_pixel(8, 7), ICON_GRAY, "中缝");
        assert_eq!(icon_pixel(8, 9), ICON_WHITE);
    }
}
