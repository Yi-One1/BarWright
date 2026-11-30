//! 随影的托盘外观：A·对分图标像素、4 项菜单与左键动作（架构 §8.3 T03.6 / §8.4 T04.1 / FR-07 / A-06 / A-07 / S-40 / S-43）。
//!
//! 挂载/更新、图标位图生成、菜单弹出与单击/双击判别都在 `wb_shell::tray`；
//! 本文件只保留**随影自己的**东西：图标几何、菜单命令 ID、双语文案与左键动作语义。
//!
//! * 图标**程序生成**（16×16 BGRA 像素 → 壳里 `CreateDIBSection` +
//!   `CreateIconIndirect`）：由 `icon_pixel` 按 A·对分方案的三色几何逐像素绘制，
//!   与 `resources/app.ico`（exe / 标题栏）同构但**不共享同一 HICON**；
//!   深/浅任务栏下轮廓清晰（A-06）。
//! * 菜单 4 项（A-07）：打开设置 / 开机自启动（勾选）/ 版本号（灰显）/ 退出。
//! * S-40 左键单击、S-51 左键双击各三选一；双击动作非「无操作」时单击会等待
//!   双击窗口（`click_plan`），双击命中则取消挂起的单击。
//! * S-43 自 G4 起没有任何视觉表现（用户决定去掉白点，图标限定黑白 + 深灰三色）；
//!   对外签名与缓存键暂不动，避免扩大改动面，降级只影响 tip 的「受限」文案。
//! * 权限模型：全程普通权限，无 `runas`、无提权入口（FR-20 / NFR-11）。

use wb_core::color::Rgba;
use wb_core::PRODUCT_NAME;
use windows::Win32::Foundation::HWND;

use crate::config::{Config, Lang, SettingKey};
use crate::ipc_server::{WM_SHADEBAR_TRAY, post_to_main};
use crate::ui::i18n;

pub use wb_shell::tray::{
    click_plan, is_left_click, menu_id, tray_event, ClickPlan, TRAY_LBUTTONDBLCLK, TRAY_RBUTTONUP,
};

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
    pub fn add(
        hwnd: HWND,
        _decision: Option<Rgba>,
        _show_dot: bool,
        degraded: bool,
        lang: Lang,
    ) -> Self {
        let tip = tip_text(degraded, lang);
        Self {
            inner: wb_shell::tray::TrayIcon::add(&request(hwnd, &tip)),
        }
    }

    /// 刷新图标 / tip（降级只改 tip 的「受限」文案）。
    ///
    /// `_decision` 与 `_show_dot` 保留在公开签名里，只是为了避免改动面扩大：
    /// A 案图标限定三色且已去掉状态点，它们**都不再影响像素**。
    /// **S-43 必须在 G5 删除或改名**，别把它当成还生效的设置。
    pub fn refresh(
        &mut self,
        hwnd: HWND,
        _decision: Option<Rgba>,
        _show_dot: bool,
        degraded: bool,
        lang: Lang,
        first: bool,
    ) {
        let tip = tip_text(degraded, lang);
        if let wb_shell::tray::TrayOutcome::Failed { first, code } =
            self.inner.refresh(&request(hwnd, &tip), first)
        {
            log_tray_failure(first, code);
        }
    }

    /// explorer 重启后重新对齐图标状态（先 `NIM_MODIFY` 探测，失败再 `NIM_ADD`）。
    pub fn reattach(
        &mut self,
        hwnd: HWND,
        _decision: Option<Rgba>,
        _show_dot: bool,
        degraded: bool,
        lang: Lang,
    ) {
        let tip = tip_text(degraded, lang);
        if let wb_shell::tray::TrayOutcome::Failed { first, code } =
            self.inner.reattach(&request(hwnd, &tip))
        {
            log_tray_failure(first, code);
        }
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
    pub fn show_balloon(hwnd: HWND, lang: Lang) {
        wb_shell::tray::TrayIcon::balloon(
            hwnd,
            TRAY_UID,
            PRODUCT_NAME,
            i18n::text("tray.balloon.first_run", lang),
        );
    }

    /// 弹出 4 项右键菜单：设置 / 开机启动 / 版本号（灰显）/ 退出。
    /// 菜单命令由 `WM_COMMAND` 回到 `window.rs` 处理。
    pub fn show_menu(hwnd: HWND, cfg: &Config, lang: Lang) {
        let autostart = cfg.get(SettingKey::S02) != 0;
        let rows: [(u32, &str, bool, bool); 4] = [
            (MENU_OPEN, "tray.open", false, false),
            (MENU_AUTOSTART, "tray.autostart", autostart, false),
            (MENU_VERSION, "tray.version", false, true),
            (MENU_EXIT, "tray.exit", false, false),
        ];
        // 版本号后缀在文案里拼好，壳只负责照单渲染。
        let texts: Vec<(u32, String, bool, bool)> = rows
            .iter()
            .map(|&(id, key, checked, grayed)| {
                let mut text = i18n::text(key, lang).to_string();
                if id == MENU_VERSION {
                    text = format!("{} v{}", text, env!("CARGO_PKG_VERSION"));
                }
                (id, text, checked, grayed)
            })
            .collect();
        let items: Vec<wb_shell::tray::MenuItem<'_>> = texts
            .iter()
            .map(|(id, text, checked, grayed)| wb_shell::tray::MenuItem {
                id: *id,
                text: text.as_str(),
                checked: *checked,
                grayed: *grayed,
            })
            .collect();
        wb_shell::tray::TrayIcon::show_menu(hwnd, &items);
    }
}

/// S-40 / S-51 左键动作：0=打开设置，1=打开托盘菜单，2=无操作。
pub fn handle_left_action(hwnd: HWND, action: i64, cfg: &Config, lang: Lang) {
    match action {
        0 => {
            // 交给主窗口的激活消息，与单实例激活走同一条路径。
            let _ = post_to_main(hwnd, crate::ipc_server::WM_SHADEBAR_ACTIVATE, 0, 0);
        }
        1 => TrayIcon::show_menu(hwnd, cfg, lang),
        _ => {}
    }
}

/// 托盘提示文案：降级时追加「受限」字样。
fn tip_text(degraded: bool, lang: Lang) -> String {
    if degraded {
        format!("{PRODUCT_NAME} — {}", i18n::text("tray.restricted", lang))
    } else {
        PRODUCT_NAME.to_string()
    }
}

/// 组装一次挂载/更新所需的输入。
fn request<'a>(hwnd: HWND, tip: &'a str) -> wb_shell::tray::TrayRequest<'a> {
    wb_shell::tray::TrayRequest {
        hwnd,
        uid: TRAY_UID,
        callback_msg: WM_SHADEBAR_TRAY,
        tip,
        pixels: icon_bgra(),
    }
}

/// 随影图标的 BGRA 像素（只算一次：像素与状态无关，恒定）。
fn icon_bgra() -> &'static wb_shell::tray::IconPixels {
    static PIXELS: std::sync::OnceLock<wb_shell::tray::IconPixels> = std::sync::OnceLock::new();
    PIXELS.get_or_init(|| {
        let mut buf = [0u8; wb_shell::tray::ICON_BYTES];
        let edge = ICON_SIZE as usize;
        for y in 0..edge {
            for x in 0..edge {
                let px = icon_pixel(x, y, false, false);
                let idx = (y * edge + x) * 4;
                buf[idx..idx + 4].copy_from_slice(&px);
            }
        }
        buf
    })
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
/// 深灰 #595959 替代原来的浅灰 #8A8A8A：真机上浅边在白底/深底都会融掉。
const ICON_DARK: [u8; 4] = [0x1A, 0x1A, 0x1A, 0xFF];
const ICON_WHITE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
const ICON_GRAY: [u8; 4] = [0x59, 0x59, 0x59, 0xFF];
const ICON_CLEAR: [u8; 4] = [0x00, 0x00, 0x00, 0x00];

/// 16 px 的轮廓参数：外框 1 px、中缝 2 px、圆角 = 16×22% = 4 px。
const ICON_FRAME: f32 = 1.0;
const ICON_RADIUS: f32 = 4.0;
/// 中缝按 45° 垂直宽度 2 px 计，x+y 方向的间隔是 `2×√2`。
///
/// 用 `std::f32::consts::SQRT_2` 而不是字面量 `1.414_213_6`：后者不是 √2 的
/// f32 最近值（它比最近值大 1 ULP，差 1.19e-7），且会触发 clippy 的
/// `approx_constant`（deny 级，clippy 全仓因此失败）。
/// 换成数学常量后判据阈值从 14.585786 变成 14.5857865，**两者都落在 (14, 15) 之间**，
/// 而 u+v 恒为整数，故每一个像素的归属完全不变（见 `seam_thresholds_sit_between_integers`）。
const ICON_SEAM_HALF: f32 = std::f32::consts::SQRT_2;

/// 点是否落在圆角矩形里（角心用 clamp 求，四角才是圆弧而不是尖角）。
fn in_rounded_rect(u: f32, v: f32, lo: f32, hi: f32, r: f32) -> bool {
    let cx = u.clamp(lo + r, hi - r);
    let cy = v.clamp(lo + r, hi - r);
    (u - cx) * (u - cx) + (v - cy) * (v - cy) <= r * r
}

/// A·对分图标的一个像素（BGRA）。**纯函数**：渲染与单测共用同一份几何。
///
/// 16 px 像素中心采样：外框 `[0,16] r=4`、内裁剪 `[1,15] r=3`，两者角心同为
/// `(4,4)` 等，故深灰边等宽 1 px。对角分界 `u+v=16`，左右各留 √2 得到
/// 中缝垂直宽度 2 px。左上深色、右下白色不变；**不画任何状态点**。
///
/// `show_dot` / `degraded` 仅为兼容 `refresh` 的对外签名保留，函数完全忽略：
/// S-43 自 G4 起没有视觉表现，必须在 G5 删除或改名。
#[must_use]
fn icon_pixel(x: usize, y: usize, _show_dot: bool, _degraded: bool) -> [u8; 4] {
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
        ICON_GRAY // 中缝：与外框同色，不是黑白主体
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_menu_ids_are_sequential_and_unique() {
        let ids = [MENU_OPEN, MENU_AUTOSTART, MENU_VERSION, MENU_EXIT];
        assert_eq!(ids.len(), 4);
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(*id, MENU_ID_BASE + i as u32);
        }
        assert_eq!(ids[0], 0x5100);
        assert_eq!(ids[3], 0x5103);
    }

    #[test]
    fn double_click_setting_matches_single_click_options() {
        let cfg = Config::default();
        assert_eq!(cfg.get(SettingKey::S51), 2, "默认必须是「无操作」，不改变单击手感");
        let m = SettingKey::S51.meta();
        let single = SettingKey::S40.meta();
        assert_eq!((m.min, m.max), (0, 2));
        assert_eq!(m.options, single.options, "选项集必须与左键单击一致");
        assert_eq!(m.group, single.group, "必须与左键单击同属「托盘」页");
    }

    #[test]
    fn left_click_has_three_documented_modes() {
        let cfg = Config::default();
        assert_eq!(cfg.get(SettingKey::S40), 0);
        let m = SettingKey::S40.meta();
        assert_eq!(m.min, 0);
        assert_eq!(m.max, 2);
    }

    /// 像素缓冲边长必须与壳一致，否则 `copy_from_slice` 会当场 panic。
    #[test]
    fn icon_size_matches_shell_pixel_buffer() {
        assert_eq!(ICON_SIZE, wb_shell::tray::ICON_EDGE);
        assert_eq!(
            (ICON_SIZE * ICON_SIZE * 4) as usize,
            wb_shell::tray::ICON_BYTES
        );
        assert_eq!(icon_bgra().len(), wb_shell::tray::ICON_BYTES);
    }

    #[test]
    fn icon_pixel_corners_are_transparent() {
        for (x, y) in [(0, 0), (15, 0), (0, 15), (15, 15)] {
            assert_eq!(icon_pixel(x, y, false, false), ICON_CLEAR, "角落 ({x},{y})");
        }
    }

    #[test]
    fn icon_pixel_is_diagonally_split_dark_upper_left_white_lower_right() {
        // 坐标写死为左上 / 右下，不拿函数自身当期望：深/浅界是 u+v=16。
        assert_eq!(icon_pixel(2, 2, false, false), ICON_DARK);
        assert_eq!(icon_pixel(13, 13, false, false), ICON_WHITE);
        assert_eq!(icon_pixel(4, 4, false, false), ICON_DARK);
        assert_eq!(icon_pixel(11, 11, false, false), ICON_WHITE);
        // 另两角仍归深色侧：分界是斜线，不是竖线/横线
        assert_eq!(icon_pixel(3, 10, false, false), ICON_DARK);
        assert_eq!(icon_pixel(10, 3, false, false), ICON_DARK);
    }

    #[test]
    fn icon_pixel_has_dark_gray_frame_and_two_pixel_diagonal_seam() {
        assert_eq!(icon_pixel(0, 8, false, false), ICON_GRAY, "1 px 深灰外框");
        assert_ne!(ICON_GRAY, [0x8A, 0x8A, 0x8A, 0xFF], "浅灰已弃用");
        // 中轴线 (8,y)：u+v = y+9；15 深、16/17 中缝、18 浅
        assert_eq!(icon_pixel(8, 5, false, false), ICON_DARK);
        assert_eq!(icon_pixel(8, 7, false, false), ICON_GRAY);
        assert_eq!(icon_pixel(8, 8, false, false), ICON_GRAY);
        assert_eq!(icon_pixel(8, 9, false, false), ICON_WHITE);
    }

    /// 中缝判据的两条阈值必须**落在两个整数之间**，这样 √2 的最后一位取舍
    /// （f32 最近值 1.4142135381698608 vs 旧字面量 1.414_213_6，差 1 ULP）
    /// 就不可能改变任何一个像素的归属。
    ///
    /// 理由：判据里的 `u + v = x + y + 1` 恒为整数（x、y 是像素下标），
    /// 而阈值若落在 (14, 15) 之间，则 `total <= 阈值` 对 total=14 恒真、
    /// 对 total=15 恒假——与阈值具体取哪个 f32 无关。上阈值同理落在 (17, 18)。
    /// 这条测试把"改常量不改变渲染"这件事变成可机械复核的断言，
    /// 而不是靠"这次改动肉眼没差别"。
    #[test]
    fn seam_thresholds_sit_between_integers() {
        let lo = ICON_SIZE as f32 - ICON_SEAM_HALF;
        let hi = ICON_SIZE as f32 + ICON_SEAM_HALF;
        assert!(
            lo > 14.0 && lo < 15.0,
            "下阈值 {lo} 必须落在 (14, 15)：否则 √2 的 1 ULP 取舍会改变某个像素"
        );
        assert!(
            hi > 17.0 && hi < 18.0,
            "上阈值 {hi} 必须落在 (17, 18)：否则 √2 的 1 ULP 取舍会改变某个像素"
        );
    }

    /// 旧字面量 `1.414_213_6` 与 `std::f32::consts::SQRT_2` 相差 1 ULP，
    /// 但**渲染结果逐字节相同**。这里把两个常量同时跑一遍全 256 个像素，
    /// 逐字节比对，把"改成数学常量不改变图标"钉死。
    #[test]
    fn replacing_seam_constant_does_not_change_any_pixel() {
        // 旧字面量 1.414_213_6 的 f32 位模式（= 1.4142136573791504，
        // 比 √2 的 f32 最近值大 1 ULP；√2 的位模式是 0x3FB5_04F3）。
        // 用位模式写，避免再写一次近似字面量触发 clippy::approx_constant。
        const LEGACY_SEAM_HALF: f32 = f32::from_bits(0x3FB5_04F4);

        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let total = x as f32 + 0.5 + y as f32 + 0.5;
                let new_class = if total <= ICON_SIZE as f32 - ICON_SEAM_HALF {
                    ICON_DARK
                } else if total >= ICON_SIZE as f32 + ICON_SEAM_HALF {
                    ICON_WHITE
                } else {
                    ICON_GRAY
                };
                let legacy_class = if total <= ICON_SIZE as f32 - LEGACY_SEAM_HALF {
                    ICON_DARK
                } else if total >= ICON_SIZE as f32 + LEGACY_SEAM_HALF {
                    ICON_WHITE
                } else {
                    ICON_GRAY
                };
                assert_eq!(new_class, legacy_class, "像素 ({x},{y}) 归属变了");
            }
        }
    }

    #[test]
    fn icon_pixels_ignore_show_dot_and_degraded() {
        // 用户决定彻底去掉白点：任意组合下像素完全一致。
        // S-43 自 G4 起无视觉表现，必须在 G5 删除或改名。
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let (x, y) = (x as usize, y as usize);
                let base = icon_pixel(x, y, false, false);
                assert_eq!(icon_pixel(x, y, true, false), base, "({x},{y})");
                assert_eq!(icon_pixel(x, y, false, true), base, "({x},{y})");
                assert_eq!(icon_pixel(x, y, true, true), base, "({x},{y})");
            }
        }
    }
}
