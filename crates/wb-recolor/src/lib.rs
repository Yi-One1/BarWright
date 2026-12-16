//! 任务栏自适应配色：宿主侧（IPC + 注入 + 采样 + 策略）。
//!
//! # 职责
//!
//! 1. **采样**：在任务栏上方取三段（时钟区 / 托盘区 / 图标区）的壁纸亮度；
//! 2. **策略**：按分区亮度各自二值化（可切换全局统一），产出五个元素的颜色；
//! 3. **下发**：把颜色写进共享内存，注入载荷读取并上屏；
//! 4. **兜底**：explorer 重启后自动重新注入；退出时下发还原指令。
//!
//! # 边界（`docs/00-repo-layout.md`）
//!
//! 本 crate 是**功能本体**：只依赖 `wb-core` + 第三方，**不依赖壳**，也不认识
//! 产品设置表与界面。三样本 crate 不该知道的事由装配层（产品 exe）注入：
//!
//! * 日志出口 [`LogFn`]；
//! * 每拍诊断快照的落点 [`Hooks::diag`]；
//! * 1 Hz 唤醒 UI 的动作 [`Hooks::notify`]；
//! * 内嵌载荷的释放路径（装配层用壳的 `payload` 释放后把路径传进 [`RecolorService::start`]）。
//!
//! # 为什么用自声明 FFI
//!
//! 本模块只用到 6 个 Win32 调用，且都不涉及 COM。直接声明签名比依赖
//! `windows` crate 的版本细节更可控，也不会因升级 crate 而漂移。
//!
//! # 线程模型
//!
//! 独立线程，500 ms 一拍；不碰 UI 线程、不持有窗口句柄。退出由
//! [`RecolorService::stop`] 置位标志，线程自行下发还原并 join。

#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use wb_core::color::Rgba;
use wb_core::engine::ScreenBuffer;

pub mod screen;
pub mod settings;

use crate::screen::GdiScreenSource;

/// 日志出口。装配层传入自己的日志实现（通常是壳的 `logging::note`），
/// 功能本体因此不含产品名、不拼日志路径。
pub type LogFn = fn(&str);

// ---------------------------------------------------------------------------
// 原始 FFI
// ---------------------------------------------------------------------------

mod raw {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;
    pub const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

    pub const PAGE_READWRITE: u32 = 0x04;
    pub const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    pub const MEM_COMMIT: u32 = 0x1000;
    pub const MEM_RESERVE: u32 = 0x2000;
    pub const MEM_RELEASE: u32 = 0x8000;

    pub const PROCESS_CREATE_THREAD: u32 = 0x0002;
    pub const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    pub const PROCESS_VM_OPERATION: u32 = 0x0008;
    pub const PROCESS_VM_WRITE: u32 = 0x0020;
    pub const PROCESS_VM_READ: u32 = 0x0010;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateFileMappingW(
            file: Handle,
            attrs: *const c_void,
            protect: u32,
            size_high: u32,
            size_low: u32,
            name: *const u16,
        ) -> Handle;
        pub fn MapViewOfFile(
            map: Handle,
            access: u32,
            off_high: u32,
            off_low: u32,
            view: usize,
        ) -> *mut c_void;
        pub fn UnmapViewOfFile(base: *const c_void) -> i32;
        pub fn CloseHandle(h: Handle) -> i32;

        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        pub fn VirtualAllocEx(
            proc: Handle,
            addr: *mut c_void,
            size: usize,
            alloc_type: u32,
            protect: u32,
        ) -> *mut c_void;
        pub fn VirtualFreeEx(proc: Handle, addr: *mut c_void, size: usize, free_type: u32) -> i32;
        pub fn WriteProcessMemory(
            proc: Handle,
            base: *mut c_void,
            buf: *const c_void,
            size: usize,
            written: *mut usize,
        ) -> i32;
        pub fn CreateRemoteThread(
            proc: Handle,
            attrs: *const c_void,
            stack: usize,
            start: Option<unsafe extern "system" fn(*mut c_void) -> u32>,
            param: *mut c_void,
            flags: u32,
            tid: *mut u32,
        ) -> Handle;
        pub fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
        pub fn GetExitCodeThread(h: Handle, code: *mut u32) -> i32;
        pub fn GetModuleHandleW(name: *const u16) -> Handle;
        pub fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
        pub fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
        pub fn GetWindowRect(hwnd: Handle, rect: *mut [i32; 4]) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {}
}

/// 共享内存名（与 `crates/shadebar-inject/src/ipc.rs` 严格一致）。
const IPC_NAME: &str = "Local\\ShadeBar.Ipc.v1";
const IPC_MAGIC: u32 = 0x5342_5231;
const IPC_VERSION: u32 = 1;

/// 扩展共享内存名（与 `crates/shadebar-inject/src/ipc.rs` 严格一致）。
const IPC_EXT_NAME: &str = "Local\\ShadeBar.Ipc.ext.v2";
const IPC_EXT_MAGIC: u32 = 0x5342_5832; // "SBX2"
const IPC_EXT_VERSION: u32 = 1;

/// 主结构 `reserved[5]` 的协议标记：载荷看到它才启用四态背景与边框。
pub const IPC_PROTOCOL_V2: u32 = 0x0002_0000;

/// 协议标记所在槽位（与 `crates/shadebar-inject/src/ipc.rs` 一致）。
pub const PROTOCOL_INDEX: usize = 5;

/// 扩展共享内存布局（64 字节）。
/// **字段顺序/类型必须与 `crates/shadebar-inject/src/ipc.rs` 的 `ShadeBarIpcExt` 逐字节一致**。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ShadeBarIpcExt {
    /// 魔数，用于识别本产品创建的映射。
    pub magic: u32,
    /// 协议版本。
    pub version: u32,
    /// 图标背景·默认色（`0xAARRGGBB`）。
    pub default_bg: u32,
    /// 图标背景·选中色。
    pub selected_bg: u32,
    /// 图标背景·通知色。
    pub attention_bg: u32,
    /// 图标边框 · 悬停。
    pub border_hover: u32,
    /// 图标边框 · 选中。
    pub border_selected: u32,
    /// 位标记：bit0 = 图标边框开关。
    pub flags: u32,
    /// 保留槽位，保持 64 字节。
    pub reserved: [u32; 8],
}
const _STATUS_READY: i32 = 1;

/// 共享内存布局。**字段顺序/类型必须与 `crates/shadebar-inject/src/ipc.rs` 逐字节一致**。
///
/// `reserved` 槽位契约：`[0]` 元素掩码、`[1]` 载荷代际、`[2]` HitTest 探针触发位、
/// `[4]` 图标背景·悬停色、`[6]` 载荷活跃计数，`[3]/[5]` 保留。
/// 新增用途只能占空闲槽位，不得改 80 字节布局。
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct ShadeBarIpc {
    /// 魔数，用于识别本产品创建的映射。
    pub magic: u32,
    /// 协议版本。
    pub version: u32,
    /// 下发序号，每次写入 +1。
    pub seq: i32,
    /// 是否启用着色（1 = 启用）。
    pub enabled: i32,
    /// 宿主退出信号（1 = 要求载荷还原并退出）。
    pub shutdown: i32,
    /// 宿主心跳，载荷据此判断宿主是否存活。
    pub heartbeat: i32,
    /// 载荷回报状态。
    pub status: i32,
    /// 载荷已应用的序号。
    pub tap_seq: i32,
    /// 时间文字颜色（`0xAARRGGBB`）。
    pub time_color: u32,
    /// 日期文字颜色（`0xAARRGGBB`）。
    pub date_color: u32,
    /// 托盘字形图标颜色（`0xAARRGGBB`）。
    pub tray_glyph_color: u32,
    /// 正常态指示条颜色（`0xAARRGGBB`）。
    pub indicator_normal_color: u32,
    /// 选中态指示条颜色（`0xAARRGGBB`）。
    pub indicator_selected_color: u32,
    /// 保留槽位，契约见结构体文档。
    pub reserved: [u32; 7],
}

// ---------------------------------------------------------------------------
// 颜色计划
// ---------------------------------------------------------------------------

/// HitTest 只读探针触发位在 IPC `reserved` 中的下标（与 `crates/shadebar-inject/src/ipc.rs` 一致）。
/// 默认恒为 0；只在冷开机取证时由哨兵文件驱动一次，不参与任何染色路径。
pub const PROBE_TRIGGER_INDEX: usize = 2;

/// 探针哨兵文件名：用户创建 `%LOCALAPPDATA%\ShadeBar\probe.trigger` 即触发一次。
pub const PROBE_TRIGGER_FILE: &str = "probe.trigger";

/// 图标背景·悬停色在 IPC `reserved` 中的下标（与 `crates/shadebar-inject/src/ipc.rs` 一致）。
pub const HOVER_COLOR_INDEX: usize = 4;

/// 元素掩码位。写进 IPC 的 `reserved[0]`，载荷据此决定改哪些元素；
/// **未置位的元素会被还原成系统原色**，从而让设置里的开关即时生效。
pub mod elem_mask {
    /// 时间文字。
    pub const TIME: u32 = 1 << 0;
    /// 日期文字。
    pub const DATE: u32 = 1 << 1;
    /// 托盘系统字形图标。
    pub const TRAY: u32 = 1 << 2;
    /// 图标状态条（正常 + 选中）。
    pub const INDICATOR: u32 = 1 << 3;
    /// 图标背景（默认 / 悬停 / 选中 / 通知四态）。
    pub const HOVER: u32 = 1 << 4;
    /// 图标边框（悬停 / 选中两态，另受「边框开关」控制）。
    pub const BORDER: u32 = 1 << 5;
    /// 全部开启。
    pub const ALL: u32 = TIME | DATE | TRAY | INDICATOR | HOVER | BORDER;
}

/// 图标背景·悬停的默认不透明度（取色器只给 RGB）。
///
/// `0x80` = 50%：Windows 11 悬停在**未选中**图标上的底色（实测 `0x80FFFFFF`）。
/// 悬停在**已选中**图标上时系统用 `0xB3FFFFFF`（70%），这 20 个百分点的差额由载荷在
/// 运行时补（`kHoverOnSelectedBoostPct`），所以这里只放基础值。
pub const HOVER_ALPHA: u8 = 0x80;

/// 五个元素的目标颜色（`0xAARRGGBB`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorPlan {
    /// 时间文字。
    pub time: u32,
    /// 日期文字。
    pub date: u32,
    /// 托盘系统字形图标。
    pub tray_glyph: u32,
    /// 图标状态条 · 正常态。
    pub indicator_normal: u32,
    /// 图标状态条 · 选中态。
    pub indicator_selected: u32,
    /// 图标背景·悬停。
    pub hover: u32,
    /// 图标背景·默认（未交互、未激活、无通知）。
    pub default_bg: u32,
    /// 图标背景·选中（该图标对应窗口已激活）。
    pub selected_bg: u32,
    /// 图标背景·通知（应用请求注意）。
    pub attention_bg: u32,
    /// 图标边框 · 悬停。
    pub border_hover: u32,
    /// 图标边框 · 选中。
    pub border_selected: u32,
    /// 图标边框总开关。
    pub border_on: bool,
    /// 图标背景总开关：关闭时四种背景全部停用。
    pub bg_on: bool,
    /// 本次要应用的 [`elem_mask`] 位集合。
    pub mask: u32,
}

#[allow(dead_code)]
impl ColorPlan {
    /// 全暗（用于"未就绪"）。
    pub const NONE: Self = Self {
        time: 0,
        date: 0,
        tray_glyph: 0,
        indicator_normal: 0,
        indicator_selected: 0,
        hover: 0,
        default_bg: 0,
        selected_bg: 0,
        attention_bg: 0,
        border_hover: 0,
        border_selected: 0,
        border_on: false,
        bg_on: true,
        mask: 0,
    };

    /// 同一前景色派生出全部元素色彩。
    ///
    /// `normal_alpha` 是状态条正常态的透明度（默认 0x72，与系统一致）。
    #[must_use]
    pub fn from_foreground(fg: Rgba, normal_alpha: u8) -> Self {
        let argb = u32::from_be_bytes([fg.a, fg.r, fg.g, fg.b]);
        let rgb = argb & 0x00FF_FFFF;
        Self {
            time: argb,
            date: argb,
            tray_glyph: argb,
            indicator_normal: (u32::from(normal_alpha) << 24) | rgb,
            indicator_selected: 0xFF00_0000 | rgb,
            hover: (u32::from(HOVER_ALPHA) << 24) | rgb,
            // 四态背景的 alpha 由策略（PolicyCfg）叠加；这里只保留 RGB 兜底。
            default_bg: rgb,
            selected_bg: rgb,
            attention_bg: rgb,
            border_hover: argb,
            border_selected: argb,
            border_on: false,
            bg_on: true,
            mask: elem_mask::ALL,
        }
    }
}

/// 配色策略配置。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolicyCfg {
    /// 亮度阈值（0..=1）：高于此值判为亮背景。
    pub threshold: f32,
    /// 双阈值迟滞半宽。
    pub hysteresis: f32,
    /// 暗背景使用的前景色。
    pub on_dark: Rgba,
    /// 亮背景使用的前景色。
    pub on_light: Rgba,
    /// 状态条正常态透明度。
    pub normal_alpha: u8,
    /// 图标背景·悬停透明度。
    pub hover_alpha: u8,
    /// 图标背景·默认透明度。
    pub default_alpha: u8,
    /// 图标背景·选中透明度。
    pub selected_alpha: u8,
    /// 图标背景·通知透明度。
    pub attention_alpha: u8,
    /// 图标边框·悬停透明度。
    pub border_hover_alpha: u8,
    /// 图标边框·选中透明度。
    pub border_selected_alpha: u8,
    /// EWMA 平滑系数（越小越平滑，见 S-18）。
    pub ewma_alpha: f32,
}

impl Default for PolicyCfg {
    fn default() -> Self {
        Self {
            threshold: 0.55,
            hysteresis: 0.06,
            // 暗背景用近白，亮背景用近黑；不用纯黑纯白，避免与 Fluent 观感割裂
            on_dark: Rgba::opaque(0xF2, 0xF2, 0xF2),
            on_light: Rgba::opaque(0x1A, 0x1A, 0x1A),
            normal_alpha: 0x72,
            hover_alpha: HOVER_ALPHA,
            // 默认态与系统一致（透明）；选中取系统原生实测值；
            // 通知默认 70%（0xB2）——系统那个 0xFF 是闪烁峰值，常驻会太抢眼。
            default_alpha: 0,
            selected_alpha: 0x80,
            attention_alpha: 0xB2,
            // 边框默认与同名背景一致（50%）；悬停在已选中图标上时载荷同样 +20。
            border_hover_alpha: 0x80,
            border_selected_alpha: 0x80,
            ewma_alpha: 0.3,
        }
    }
}

/// 分区配色（S-52 ~ S-59、S-64/S-65）：5 项内容 × 2 背景态。
///
/// "偏暗"= 背景偏暗时使用（浅色），"偏亮"= 背景偏亮时使用（深色）。
/// 两种判定粒度都使用这 8 个颜色；判定粒度只决定"用哪个亮/暗结论"。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemColors {
    /// 正常态指示条。
    pub normal_on_dark: Rgba,
    /// 正常态指示条。
    pub normal_on_light: Rgba,
    /// 选中态指示条。
    pub selected_on_dark: Rgba,
    /// 选中态指示条。
    pub selected_on_light: Rgba,
    /// 托盘区图标。
    pub tray_on_dark: Rgba,
    /// 托盘区图标。
    pub tray_on_light: Rgba,
    /// 时间与日期。
    pub clock_on_dark: Rgba,
    /// 时间与日期。
    pub clock_on_light: Rgba,
    /// 图标背景·悬停。
    pub hover_on_dark: Rgba,
    /// 图标背景·悬停。
    pub hover_on_light: Rgba,
    /// 图标背景·默认。
    pub default_bg_on_dark: Rgba,
    /// 图标背景·默认。
    pub default_bg_on_light: Rgba,
    /// 图标背景·选中。
    pub selected_bg_on_dark: Rgba,
    /// 图标背景·选中。
    pub selected_bg_on_light: Rgba,
    /// 图标背景·通知。
    pub attention_on_dark: Rgba,
    /// 图标背景·通知。
    pub attention_on_light: Rgba,
    /// 图标边框 · 悬停。
    pub border_hover_on_dark: Rgba,
    /// 图标边框 · 悬停。
    pub border_hover_on_light: Rgba,
    /// 图标边框 · 选中。
    pub border_selected_on_dark: Rgba,
    /// 图标边框 · 选中。
    pub border_selected_on_light: Rgba,
}

impl Default for ItemColors {
    fn default() -> Self {
        let light = Rgba::opaque(0xFF, 0xFF, 0xFF);
        let dark = Rgba::opaque(0x00, 0x00, 0x00);
        Self {
            normal_on_dark: light,
            normal_on_light: dark,
            selected_on_dark: light,
            selected_on_light: dark,
            tray_on_dark: light,
            tray_on_light: dark,
            clock_on_dark: light,
            clock_on_light: dark,
            hover_on_dark: light,
            hover_on_light: dark,
            default_bg_on_dark: light,
            default_bg_on_light: dark,
            selected_bg_on_dark: light,
            selected_bg_on_light: dark,
            attention_on_dark: light,
            attention_on_light: dark,
            border_hover_on_dark: light,
            border_hover_on_light: dark,
            border_selected_on_dark: light,
            border_selected_on_light: dark,
        }
    }
}

/// S-60 百分比 → 0~255 的 alpha（截断，45% → 114 = 0x72，与旧默认一致）。
#[must_use]
pub fn alpha_pct_to_u8(pct: i64) -> u8 {
    u8::try_from((pct.clamp(0, 100) * 255) / 100).unwrap_or(0)
}

/// 带迟滞的亮度判定器（每个分区各持一个）。
#[derive(Debug, Clone, Copy)]
pub struct RegionJudge {
    /// 当前是否判为亮背景。
    pub is_light: bool,
    /// 平滑后的亮度。
    pub luma: f32,
}

impl Default for RegionJudge {
    fn default() -> Self {
        Self {
            is_light: false,
            luma: 0.0,
        }
    }
}

impl RegionJudge {
    /// 用新亮度更新判定（EWMA 平滑 + 双阈值迟滞）。
    pub fn update(&mut self, luma: f32, cfg: &PolicyCfg) {
        if !luma.is_finite() {
            return;
        }
        self.luma = if self.luma <= 0.0 {
            luma
        } else {
            self.luma + (luma - self.luma) * cfg.ewma_alpha
        };
        let hi = cfg.threshold + cfg.hysteresis;
        let lo = cfg.threshold - cfg.hysteresis;
        if self.luma >= hi {
            self.is_light = true;
        } else if self.luma <= lo {
            self.is_light = false;
        }
    }

    /// 分项配色：按本分区的判定端，从一对"偏暗/偏亮"里选色。
    #[must_use]
    pub fn item_color(&self, on_dark: Rgba, on_light: Rgba) -> Rgba {
        if self.is_light {
            on_light
        } else {
            on_dark
        }
    }
}

// ---------------------------------------------------------------------------
// 共享内存
// ---------------------------------------------------------------------------

/// 共享内存视图（宿主持有写端）。
pub struct Ipc {
    map: raw::Handle,
    view: *mut ShadeBarIpc,
    ext_map: raw::Handle,
    ext: *mut ShadeBarIpcExt,
    log: LogFn,
}

// SAFETY: 视图指针指向进程内映射内存，仅本结构访问；跨线程使用由调用方保证不并发写。
unsafe impl Send for Ipc {}

impl Ipc {
    /// 创建（或打开已存在）共享内存并初始化。
    ///
    /// # Errors
    /// 映射失败时返回错误描述。
    pub fn create(log: LogFn) -> Result<Self, String> {
        let name: Vec<u16> = IPC_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let size = std::mem::size_of::<ShadeBarIpc>();
        // SAFETY: 参数均为本进程合法值；文件句柄用 INVALID_HANDLE_VALUE 表示匿名页文件。
        let map = unsafe {
            raw::CreateFileMappingW(
                raw::INVALID_HANDLE_VALUE,
                std::ptr::null(),
                raw::PAGE_READWRITE,
                0,
                size as u32,
                name.as_ptr(),
            )
        };
        if map.is_null() {
            return Err(format!(
                "CreateFileMappingW failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: 句柄有效，映射长度与创建时一致。
        let view = unsafe { raw::MapViewOfFile(map, raw::FILE_MAP_ALL_ACCESS, 0, 0, size) };
        if view.is_null() {
            // SAFETY: 句柄有效。
            unsafe { raw::CloseHandle(map) };
            return Err(format!(
                "MapViewOfFile failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        // 扩展映射：放四态背景与边框数据。主结构 80 字节不变，新旧载荷据此平滑交接。
        let ext_name: Vec<u16> = IPC_EXT_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let ext_size = std::mem::size_of::<ShadeBarIpcExt>();
        // SAFETY: 参数均为本进程合法值。
        let ext_map = unsafe {
            raw::CreateFileMappingW(
                raw::INVALID_HANDLE_VALUE,
                std::ptr::null(),
                raw::PAGE_READWRITE,
                0,
                ext_size as u32,
                ext_name.as_ptr(),
            )
        };
        if ext_map.is_null() {
            // SAFETY: 主映射有效但无法配套扩展映射，整体失败并回收。
            unsafe {
                raw::UnmapViewOfFile(view.cast::<c_void>());
                raw::CloseHandle(map);
            }
            return Err(format!(
                "CreateFileMappingW(ext) failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: 句柄有效，映射长度与创建时一致。
        let ext_view =
            unsafe { raw::MapViewOfFile(ext_map, raw::FILE_MAP_ALL_ACCESS, 0, 0, ext_size) };
        if ext_view.is_null() {
            // SAFETY: 句柄与主映射均有效。
            unsafe {
                raw::CloseHandle(ext_map);
                raw::UnmapViewOfFile(view.cast::<c_void>());
                raw::CloseHandle(map);
            }
            return Err(format!(
                "MapViewOfFile(ext) failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let this = Self {
            map,
            view: view.cast::<ShadeBarIpc>(),
            ext_map,
            ext: ext_view.cast::<ShadeBarIpcExt>(),
            log,
        };
        // SAFETY: 视图已按各自结构大小映射；首次创建时清零初始化。
        unsafe {
            let p = this.view;
            if (*p).magic != IPC_MAGIC {
                std::ptr::write_bytes(p, 0, 1);
                (*p).magic = IPC_MAGIC;
                (*p).version = IPC_VERSION;
            } else {
                // 复用上一次会话的内存：必须清掉 shutdown，否则载荷会在启动瞬间
                // 又执行一次"宿主已退出"的还原流程（v1.1 实测：先还原再立刻被覆盖）
                (this.log)(&format!(
                    "ipc create: reuse, clear shutdown (was={} enabled={} hb={})",
                    (*p).shutdown,
                    (*p).enabled,
                    (*p).heartbeat
                ));
                (*p).shutdown = 0;
                (*p).enabled = 0;
                // 探针触发位也不能跨会话继承：上次没被载荷消费掉的触发
                // 若留到本次会话，用户一开机就会看到一次来历不明的探测日志。
                (*p).reserved[PROBE_TRIGGER_INDEX] = 0;
            }
            let e = this.ext;
            if (*e).magic != IPC_EXT_MAGIC {
                std::ptr::write_bytes(e, 0, 1);
                (*e).magic = IPC_EXT_MAGIC;
                (*e).version = IPC_EXT_VERSION;
            }
        }
        Ok(this)
    }

    /// 只读取载荷回报状态。
    #[must_use]
    pub fn status(&self) -> (i32, i32) {
        // SAFETY: 视图有效且布局已对齐。
        unsafe { ((*self.view).status, (*self.view).heartbeat) }
    }

    /// 载荷活跃计数（载荷主循环每轮 +1，与宿主开关无关）。
    ///
    /// 宿主凭它判断 explorer 里是否已有活着的载荷，避免重复注入。
    #[must_use]
    pub fn payload_tick(&self) -> u32 {
        // SAFETY: 视图有效且布局已对齐。
        unsafe { (*self.view).reserved[6] }
    }

    /// 下发配色（`enabled = 1`）。
    pub fn apply(&mut self, plan: &ColorPlan) {
        // SAFETY: 视图有效；写入为单字宽字段，载荷侧以 volatile 读。
        unsafe {
            let p = self.view;
            (*p).time_color = plan.time;
            (*p).date_color = plan.date;
            (*p).tray_glyph_color = plan.tray_glyph;
            (*p).indicator_normal_color = plan.indicator_normal;
            (*p).indicator_selected_color = plan.indicator_selected;
            // reserved[0] = 元素掩码，载荷按位决定改哪些、还原哪些
            (*p).reserved[0] = plan.mask;
            (*p).reserved[HOVER_COLOR_INDEX] = plan.hover;
            // 扩展数据：四态背景与边框。先写数据、再写协议标记，最后才置 enabled。
            let e = self.ext;
            (*e).default_bg = plan.default_bg;
            (*e).selected_bg = plan.selected_bg;
            (*e).attention_bg = plan.attention_bg;
            (*e).border_hover = plan.border_hover;
            (*e).border_selected = plan.border_selected;
            (*e).flags = u32::from(plan.border_on) | (u32::from(plan.bg_on) << 1);
            (*p).reserved[PROTOCOL_INDEX] = IPC_PROTOCOL_V2;
            (*p).enabled = 1;
            (*p).seq = (*p).seq.wrapping_add(1);
        }
    }

    /// 下发「隐藏任务栏标签」意愿（`reserved[3]`）。
    ///
    /// 与 [`Self::apply`] 分开是因为两者语义无关：`apply` 会同时把 `enabled` 置 1，
    /// 而这里只改一个意愿位——着色关着时也要能把标签藏起来。
    pub fn set_hide_labels(&mut self, hide: bool) {
        // SAFETY: 视图有效；写入为单字宽字段，载荷侧以 volatile 读。
        unsafe {
            (*self.view).reserved[3] = u32::from(hide);
        }
    }

    /// 要求载荷还原并退出。
    ///
    /// 不变量（见 `crates/shadebar-inject/src/ipc.rs`）：写 `shutdown=1` 前必须先写 `enabled=0`。
    /// 载荷据此把 `enabled=1 && shutdown=1` 判为陈旧值并忽略；若顺序颠倒，
    /// 新宿主接管后旧 shutdown 会让载荷永久待命、颜色不更新（v1.5.5 事故）。
    pub fn shutdown(&mut self) {
        // SAFETY: 同上。
        unsafe {
            let p = self.view;
            (self.log)(&format!(
                "ipc shutdown: write shutdown=1 (thread={:?} seq={} hb={} enabled={})",
                std::thread::current().name().unwrap_or("unnamed"),
                (*p).seq,
                (*p).heartbeat,
                (*p).enabled
            ));
            // 顺序不可交换：先 enabled=0，最后才 shutdown=1。
            (*p).enabled = 0;
            (*p).seq = (*p).seq.wrapping_add(1);
            (*p).shutdown = 1;
        }
    }

    /// 宿主心跳：载荷据此判断宿主是否还活着（超时即自行还原退出）。
    pub fn beat(&mut self) {
        // SAFETY: 视图有效。
        unsafe {
            let p = self.view;
            (*p).heartbeat = (*p).heartbeat.wrapping_add(1);
        }
    }

    /// 触发一次载荷侧 HitTest 只读探针（`reserved[2]=1` + `seq+1`）。
    ///
    /// 载荷读取该位后立即清零；探针只读，不改颜色、不碰订阅状态机。
    /// 与 `app::start_recolor` 同理：单测绝不产生真实 IPC 副作用。
    pub fn request_probe(&mut self) {
        #[cfg(test)]
        {
            let _ = self;
        }
        #[cfg(not(test))]
        {
            // SAFETY: 视图有效；写入为单字宽字段，载荷侧以 InterlockedExchange 读取。
            unsafe {
                let p = self.view;
                (*p).reserved[PROBE_TRIGGER_INDEX] = 1;
                (*p).seq = (*p).seq.wrapping_add(1);
            }
        }
    }

    /// 仅还原（不退出载荷）。
    pub fn restore(&mut self) {
        // SAFETY: 同上。
        unsafe {
            let p = self.view;
            (*p).enabled = 0;
            (*p).reserved[0] = 0;
            (*p).reserved[HOVER_COLOR_INDEX] = 0;
            (*p).reserved[PROTOCOL_INDEX] = 0;
            let e = self.ext;
            (*e).default_bg = 0;
            (*e).selected_bg = 0;
            (*e).attention_bg = 0;
            (*e).border_hover = 0;
            (*e).border_selected = 0;
            (*e).flags = 0;
            (*p).seq = (*p).seq.wrapping_add(1);
        }
    }
}

impl Drop for Ipc {
    fn drop(&mut self) {
        // SAFETY: 视图与句柄均由本结构创建。
        unsafe {
            raw::UnmapViewOfFile(self.ext.cast::<c_void>());
            raw::CloseHandle(self.ext_map);
            raw::UnmapViewOfFile(self.view.cast::<c_void>());
            raw::CloseHandle(self.map);
        }
    }
}

/// 哨兵文件路径。单测返回 `None`：绝不读写用户机器上的真实 `probe.trigger`。
fn probe_trigger_path() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    {
        let _ = PROBE_TRIGGER_FILE;
        None
    }
    #[cfg(not(test))]
    {
        let base = std::env::var_os("LOCALAPPDATA")?;
        // 目录名取自当前产品身份，与配置/日志落在同一个数据目录。
        Some(
            std::path::PathBuf::from(base)
                .join(wb_core::identity::current().data_dir)
                .join(PROBE_TRIGGER_FILE),
        )
    }
}

/// 检测并取走探针哨兵。只有成功删除才返回 `true`，保证一次创建恰好触发一次，
/// 删除失败（权限/占用）时不触发，避免每拍重复探测把日志刷爆。
fn take_probe_trigger(log: LogFn) -> bool {
    let Some(path) = probe_trigger_path() else {
        return false;
    };
    if !path.is_file() {
        return false;
    }
    match std::fs::remove_file(&path) {
        Ok(()) => true,
        Err(e) => {
            log(&format!("probe trigger: cannot remove sentinel: {e}"));
            false
        }
    }
}

// ---------------------------------------------------------------------------
// 注入
// ---------------------------------------------------------------------------

/// 找到宿主任务栏所属进程（即 explorer）。
#[must_use]
pub fn taskbar_pid() -> Option<u32> {
    let class: Vec<u16> = "Shell_TrayWnd"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: 传入合法 UTF-16 字符串指针。
    let hwnd = unsafe { raw::FindWindowW(class.as_ptr(), std::ptr::null()) };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: hwnd 有效，pid 指针合法。
    unsafe { raw::GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid != 0).then_some(pid)
}

/// 把载荷 DLL 注入指定进程。
///
/// # Errors
/// 打开进程 / 分配内存 / 创建远程线程失败时返回错误描述。
pub fn inject(dll_path: &std::path::Path) -> Result<u32, String> {
    let pid = taskbar_pid().ok_or_else(|| "找不到 Shell_TrayWnd".to_string())?;
    let wide: Vec<u16> = dll_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: 参数均为合法值；句柄在使用后关闭。
    unsafe {
        let proc = raw::OpenProcess(
            raw::PROCESS_CREATE_THREAD
                | raw::PROCESS_QUERY_INFORMATION
                | raw::PROCESS_VM_OPERATION
                | raw::PROCESS_VM_WRITE
                | raw::PROCESS_VM_READ,
            0,
            pid,
        );
        if proc.is_null() {
            return Err(format!(
                "OpenProcess({pid}) failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let bytes = wide.len() * 2;
        let remote = raw::VirtualAllocEx(
            proc,
            std::ptr::null_mut(),
            bytes,
            raw::MEM_COMMIT | raw::MEM_RESERVE,
            raw::PAGE_READWRITE,
        );
        if remote.is_null() {
            raw::CloseHandle(proc);
            return Err("VirtualAllocEx failed".to_string());
        }

        let ok = raw::WriteProcessMemory(
            proc,
            remote,
            wide.as_ptr().cast(),
            bytes,
            std::ptr::null_mut(),
        );
        if ok == 0 {
            raw::VirtualFreeEx(proc, remote, 0, raw::MEM_RELEASE);
            raw::CloseHandle(proc);
            return Err("WriteProcessMemory failed".to_string());
        }

        let kernel: Vec<u16> = "kernel32.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let k32 = raw::GetModuleHandleW(kernel.as_ptr());
        let load = raw::GetProcAddress(k32, c"LoadLibraryW".as_ptr().cast());
        if load.is_null() {
            raw::VirtualFreeEx(proc, remote, 0, raw::MEM_RELEASE);
            raw::CloseHandle(proc);
            return Err("GetProcAddress(LoadLibraryW) failed".to_string());
        }

        type ThreadStart = unsafe extern "system" fn(*mut c_void) -> u32;
        let start: ThreadStart = std::mem::transmute(load);
        let th = raw::CreateRemoteThread(
            proc,
            std::ptr::null(),
            0,
            Some(start),
            remote,
            0,
            std::ptr::null_mut(),
        );
        if th.is_null() {
            raw::VirtualFreeEx(proc, remote, 0, raw::MEM_RELEASE);
            raw::CloseHandle(proc);
            return Err(format!(
                "CreateRemoteThread failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        raw::WaitForSingleObject(th, 15_000);
        let mut code = 0u32;
        raw::GetExitCodeThread(th, &mut code);
        raw::CloseHandle(th);
        raw::VirtualFreeEx(proc, remote, 0, raw::MEM_RELEASE);
        raw::CloseHandle(proc);

        if code == 0 {
            return Err("远程 LoadLibraryW 失败（杀软拦截或架构不匹配）".to_string());
        }
        Ok(pid)
    }
}

// ---------------------------------------------------------------------------
// 亮度采样
// ---------------------------------------------------------------------------

/// 任务栏在屏幕上的矩形（含自动隐藏判断）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskbarRect {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
    /// 右。
    pub right: i32,
    /// 下。
    pub bottom: i32,
}

impl TaskbarRect {
    /// 通过 `Shell_TrayWnd` 取主屏任务栏真实矩形（物理像素）。
    #[must_use]
    pub fn bottom_taskbar() -> Option<Self> {
        let class: Vec<u16> = "Shell_TrayWnd"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: 传入合法 UTF-16 字符串指针；失败时返回空指针。
        let hwnd = unsafe { raw::FindWindowW(class.as_ptr(), std::ptr::null()) };
        if hwnd.is_null() {
            return None;
        }
        let mut r = [0i32; 4];
        // SAFETY: hwnd 有效，r 为 4 个 i32（等价 RECT）。
        if unsafe { raw::GetWindowRect(hwnd, &mut r) } == 0 {
            return None;
        }
        let (left, top, right, bottom) = (r[0], r[1], r[2], r[3]);
        if right <= left || bottom <= top {
            return None;
        }
        Some(Self {
            left,
            top,
            right,
            bottom,
        })
    }
}

/// 采样区微调（S-20 ~ S-22，仅作用于**图标区**那一段）。
///
/// 时钟与托盘两段必须贴住任务栏两端，位置固定；中间图标区才允许用户微调，
/// 用来避开某些壁纸上的强色块。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionCfg {
    /// 图标区从哪儿起算。
    pub icons_anchor: IconsAnchor,
    /// 图标区宽度（占任务栏宽度百分比，0~100）。
    ///
    /// 上限不再是托盘区起点：窗口里允许 0~100，用户把整个任务栏都算进来
    /// 也是他的选择（那样判定会被右侧的时钟带走，但那是他要的效果）。
    pub icons_width_pct: u8,
}

/// 图标区起点。
///
/// 早期是"起点百分比 0~50"，但用户实际只有两种意图：**贴着图标左对齐**，
/// 或者**以任务栏中心为轴两侧同时延伸**。给一个连续滑块反而要试。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconsAnchor {
    /// 从任务栏左端起算。
    #[default]
    Left,
    /// 以任务栏中心为轴，向两侧各延伸一半宽度。
    Center,
    /// 跟随系统任务栏对齐方式（默认）：每拍读 `TaskbarAl`，
    /// 0 = 左对齐 → [`IconsAnchor::Left`]，1 / 读不到 → [`IconsAnchor::Center`]。
    Follow,
    /// 连续起点百分比（0~50）。**随影 1.x 的旧口径，仅为兼容保留**。
    ///
    /// 栏匠的新界面只在「跟随系统 / 左侧 / 居中」三选一，不再产生这个值；但随影的旧窗口
    /// 还在用它，而这个采样器是两个产品共用的——把它的行为改掉等于悄悄改变
    /// 一个已发布产品的判定结果。
    Offset(u8),
}

/// 系统任务栏图标对齐：`HKCU\...\Explorer\Advanced\TaskbarAl`，DWORD。
///
/// `0` = 左对齐，`1` = 居中对齐；值缺失或读失败时按 Windows 11 默认的居中处理。
/// 每次采样前现读一次，用户在系统设置里一改，下一拍（≤ 采样间隔）立刻跟上；
/// 不挂注册表监听线程。
#[must_use]
pub fn system_icons_anchor() -> IconsAnchor {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };

    let mut value: u32 = 1;
    let mut size = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
    // SAFETY: 静态子键与值名；写入的缓冲区是一个 u32，大小由 size 给出。
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"),
            w!("TaskbarAl"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    anchor_from_taskbar_al((rc == ERROR_SUCCESS).then_some(value))
}

/// 纯函数：`TaskbarAl` 读数 → 图标区起点（只产出 Left / Center）。
#[must_use]
fn anchor_from_taskbar_al(value: Option<u32>) -> IconsAnchor {
    if value == Some(0) {
        IconsAnchor::Left
    } else {
        IconsAnchor::Center
    }
}

/// 时钟区横向范围（占任务栏宽度）。
pub const CLOCK_SPAN: (f32, f32) = (0.93, 0.99);
/// 托盘图标区横向范围（紧贴时钟左侧）。
pub const TRAY_SPAN: (f32, f32) = (0.84, 0.93);
/// 图标区采样上限：不得越过托盘区起点。
pub const ICONS_SPAN_MAX: f32 = TRAY_SPAN.0;

impl Default for RegionCfg {
    fn default() -> Self {
        // 默认跟随系统任务栏对齐、宽度 33%：2026-12-16 用户指定（原左侧）。
        // 三分之一屏幕宽度覆盖常用图标区，又不会被右侧托盘/时钟的长壁纸颜色带偏。
        Self {
            icons_anchor: IconsAnchor::Follow,
            icons_width_pct: 33,
        }
    }
}

impl RegionCfg {
    /// 图标区水平范围（百分比）。
    #[must_use]
    fn icons_span(self) -> (f32, f32) {
        self.icons_span_for(system_icons_anchor())
    }

    /// 按给定的系统对齐方式计算图标区范围（纯函数，供单测与采样共用）。
    #[must_use]
    fn icons_span_for(self, system: IconsAnchor) -> (f32, f32) {
        let width = (self.icons_width_pct as f32 / 100.0).clamp(0.0, 1.0);
        // 「跟随系统」解析为系统当前对齐；其余值原样。
        let anchor = match self.icons_anchor {
            IconsAnchor::Follow => system,
            other => other,
        };
        match anchor {
            IconsAnchor::Left | IconsAnchor::Follow => (0.0, width),
            // 居中：以 0.5 为轴两侧各一半。宽度超过满宽时贴边收口，
            // 保证不会出现负起点（采样矩形算出来是空的）。
            IconsAnchor::Center => {
                let start = (0.5 - width / 2.0).clamp(0.0, 1.0 - width);
                (start, start + width)
            }
            // 旧口径：起点是绝对值，右端仍旧卡在托盘区起点，保持 1.x 的判定不变。
            IconsAnchor::Offset(pct) => {
                let start = (f32::from(pct) / 100.0).clamp(0.0, 0.5);
                (start, (start + width).min(ICONS_SPAN_MAX))
            }
        }
    }
}

/// 三段亮度：时钟区 / 托盘区 / 图标区。
#[derive(Debug, Clone, Copy, Default)]
pub struct RegionLuma {
    /// 时钟与日期所在区（任务栏最右端文字）。
    pub clock: Option<f32>,
    /// 托盘图标区（时间左侧一段）。
    pub tray: Option<f32>,
    /// 任务栏运行图标区（中部）。
    pub icons: Option<f32>,
    /// 图标区的平均颜色（诊断面板的「代表色」）。采样失败时为 `None`。
    pub icons_rep: Option<wb_core::color::Rgba>,
    /// 图标区实际参与统计的像素数（诊断面板「有效像素」）。
    pub icons_px: u32,
}

/// 常驻的分区采样器：**一次 BitBlt 抓条带，再从内存取点**。
///
/// 为什么不是直接 `GetPixel`：屏幕上的任务栏是 DWM 合成后的画面，
/// `GetPixel` 每次调用都要读回合成表面，按本产品的密度（每拍约 864 点、
/// 间隔 500 ms）常驻 CPU 会被顶到 1% 以上，而 NFR-03 要求 ≤0.1%。
/// 改成「一次抓到复用 DIB + 内存取值」后，单拍只剩一次 BitBlt。
///
/// 与 [`sample_regions`] 的像素口径**完全一致**（同样的行、同样的步长、同样取中位数），
/// 区别只在取值方式。保留旧实现供单测与回退对照。
pub struct RegionSampler {
    src: GdiScreenSource,
    buf: ScreenBuffer,
}

impl Default for RegionSampler {
    fn default() -> Self {
        Self::new()
    }
}

/// 采样条带高度：够覆盖 3/5/7 三行加最大垂直偏移（S-22 上限 45 px）。
const BAND_HEIGHT_PX: u32 = 60;

impl RegionSampler {
    /// 新建采样器（DC 与 DIB 延迟到首次采样按实际尺寸创建）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            src: GdiScreenSource::new(),
            buf: ScreenBuffer::new(),
        }
    }

    /// 采集三段亮度。失败时返回全 `None`（调用方沿用上次判定）。
    pub fn sample(&mut self, region: &RegionCfg) -> RegionLuma {
        let Some(rect) = TaskbarRect::bottom_taskbar() else {
            return RegionLuma::default();
        };
        let width = (rect.right - rect.left).max(1) as u32;
        if self
            .src
            .grab_screen_region(rect.left, rect.top, width, BAND_HEIGHT_PX, &mut self.buf)
            .is_err()
        {
            return RegionLuma::default();
        }
        let bytes = self.buf.as_bytes();
        // 采样带贴任务栏顶边取三行：任务栏本身不高，偏移只会把采样推到图标上，
        // 采到的是图标自己的颜色而不是它背后的壁纸。
        let rows = [3, 5, 7];

        // 行内按步长抽样后取三行中位数（与原实现同口径）。
        // 同时累计平均色与有效像素数，供诊断面板显示「代表色 / 有效像素」。
        let measure =
            |x_ratio0: f32, x_ratio1: f32| -> (Option<f32>, Option<wb_core::color::Rgba>, u32) {
                let x0 = (width as f32 * x_ratio0) as u32;
                let x1 = (width as f32 * x_ratio1) as u32;
                if x1 <= x0 {
                    return (None, None, 0);
                }
                let step = ((x1 - x0) / 96).max(1);
                let mut row_vals: Vec<f32> = Vec::with_capacity(rows.len());
                let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
                let mut total = 0u32;
                let mut rows_used = 0u32;
                for ry in rows {
                    if ry >= BAND_HEIGHT_PX {
                        continue;
                    }
                    rows_used += 1;
                    let mut sum = 0.0f64;
                    let mut n = 0u32;
                    let mut x = x0;
                    while x < x1 {
                        let idx = ((ry * width + x) as usize).saturating_mul(4);
                        if let Some(px) = bytes.get(idx..idx + 3) {
                            let b = f32::from(px[0]);
                            let g = f32::from(px[1]);
                            let r = f32::from(px[2]);
                            sum += f64::from(0.2126 * r + 0.7152 * g + 0.0722 * b);
                            n += 1;
                            sr += u64::from(px[2]);
                            sg += u64::from(px[1]);
                            sb += u64::from(px[0]);
                            total += 1;
                        }
                        x += step;
                    }
                    if n > 0 {
                        row_vals.push((sum / f64::from(n) / 255.0) as f32);
                    }
                }
                row_vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let luma = row_vals.get(row_vals.len() / 2).copied();
                let rep = if total > 0 {
                    Some(wb_core::color::Rgba::opaque(
                        (sr / u64::from(total)) as u8,
                        (sg / u64::from(total)) as u8,
                        (sb / u64::from(total)) as u8,
                    ))
                } else {
                    None
                };
                // 「有效像素」按区域实际可用像素数报，不是抽样点数：
                // 抽样是每行固定约 96 点（性能考虑），拿它比 `SMALL_REGION_VALID_PX`
                // （1500，按真实像素定的）会永远误报"采样区过小"。
                (luma, rep, (x1 - x0).saturating_mul(rows_used))
            };

        // 时钟贴最右、托盘紧随其左，图标区范围可调（S-20/S-21），但不得越进托盘区。
        let (clock, _, _) = measure(CLOCK_SPAN.0, CLOCK_SPAN.1);
        let (tray, _, _) = measure(TRAY_SPAN.0, TRAY_SPAN.1);
        let (i0, i1) = region.icons_span();
        let (icons, icons_rep, icons_px) = measure(i0, i1);
        RegionLuma {
            clock,
            tray,
            icons,
            icons_rep,
            icons_px,
        }
    }
}

// ---------------------------------------------------------------------------
// 服务
// ---------------------------------------------------------------------------

/// 配色是否分区独立判定（S-47）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JudgeMode {
    /// 每个分区各自判定（默认）。
    PerRegion,
    /// 全任务栏统一判定。
    Global,
}

/// 运行时配置快照：UI 线程可随时热更新，采样线程每拍读取。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuntimeCfg {
    /// 总开关（S-01）。关闭时下发还原，但线程保留以便随时恢复。
    pub enabled: bool,
    /// 是否跟随壁纸实时采样（S-11）。关闭则沿用上次判定色。
    pub follow: bool,
    /// 采样间隔（S-16）。
    pub interval_ms: u32,
    /// 分区独立判定 / 全局统一判定。
    pub mode: JudgeMode,
    /// 亮度阈值与端色（S-10/S-12/S-13/S-14/S-15/S-18）。
    pub policy: PolicyCfg,
    /// 分区独立配色的 10 个分项色（仅 `PerRegion` 模式使用）。
    pub items: ItemColors,
    /// 采样区微调（S-20 ~ S-22）。
    pub region: RegionCfg,
    /// 元素开关掩码（S-30 ~ S-33）。
    pub mask: u32,
    /// 图标边框总开关（复用系统 1px BorderBrush 槽位，默认关）。
    pub border_on: bool,
    /// 图标背景总开关（默认开）：关闭时四种背景全部停用。
    pub bg_on: bool,
    /// 隐藏任务栏标签（栏匠的开关，随影恒 `false`）。
    ///
    /// 为什么放在这份配置里：隐藏标签与着色**必须共用同一个载荷**。同一 explorer
    /// 只允许一个实时视觉树消费者，后连接者独占增量事件流；两个 DLL 各订阅一次，
    /// 先连的那个会退化成"只有连接瞬间的快照"，新建按钮一个都收不到（实测
    /// `known=0`、开关毫无反应）。所以它只能作为同一个载荷的另一项意愿下发。
    ///
    /// 与 [`Self::enabled`] 相互独立：着色关着也能单独隐藏标签。
    pub hide_labels: bool,
}

impl Default for RuntimeCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            follow: true,
            interval_ms: 500,
            mode: JudgeMode::PerRegion,
            policy: PolicyCfg::default(),
            items: ItemColors::default(),
            region: RegionCfg::default(),
            mask: elem_mask::ALL,
            border_on: false,
            bg_on: true,
            hide_labels: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 宿主回调
// ---------------------------------------------------------------------------

/// 一拍的诊断快照（着色线程产出，装配层决定写进哪个视图）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiagUpdate {
    /// 图标区亮度（`y * 1000`）；本拍没采到新亮度时为 `None`。
    pub y_milli: Option<u32>,
    /// 图标区代表色；本拍没采到时为 `None`。
    pub rep: Option<Rgba>,
    /// 本拍判定色（正常态指示条颜色）。
    pub decision: Rgba,
    /// 图标区有效像素数。
    pub valid_px: u32,
    /// 本拍采样耗时（微秒）。
    pub cost_us: u64,
    /// 本拍的单调毫秒（`ticks * interval_ms`）。
    pub timestamp_ms: u64,
}

/// 装配层注入的回调：日志、诊断快照、1 Hz 唤醒。
///
/// 本 crate 不依赖壳，也不知道产品名与界面，因此这三件事都从这里出去。
pub struct Hooks {
    /// 写一行日志（装配层通常接壳的 `logging::note`）。
    pub log: LogFn,
    /// 回传一拍的诊断快照。
    pub diag: Box<dyn Fn(&DiagUpdate) + Send>,
    /// 采样线程每秒唤醒一次 UI（是否真的投递消息由装配层决定）。
    pub notify: Box<dyn Fn() + Send>,
}

/// 配色服务：owns IPC + 采样线程 + 注入生命周期。
pub struct RecolorService {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    ipc: Option<Ipc>,
    /// 运行时配置（UI 线程写、采样线程读）。
    cfg: Arc<Mutex<RuntimeCfg>>,
}

impl RecolorService {
    /// 建立服务并启动线程。
    ///
    /// # Errors
    /// 共享内存创建失败时返回错误（此时不启动线程）。
    pub fn start(
        dll_path: std::path::PathBuf,
        cfg: RuntimeCfg,
        hooks: Hooks,
    ) -> Result<Self, String> {
        let mut ipc = Ipc::create(hooks.log)?;
        // 初始下发"未启用"，等第一拍判定后再 apply
        ipc.restore();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let shared = Arc::new(Mutex::new(cfg));
        let cfg_thread = Arc::clone(&shared);

        let handle = std::thread::Builder::new()
            .name("shadebar-recolor".to_string())
            .spawn(move || {
                run_loop(&mut ipc, &dll_path, &cfg_thread, &stop_thread, &hooks);
            })
            .map_err(|e| format!("spawn recolor thread failed: {e}"))?;

        Ok(Self {
            stop,
            handle: Some(handle),
            ipc: None,
            cfg: shared,
        })
    }

    /// 热更新运行时配置（下一拍生效）。UI 线程调用，不阻塞。
    pub fn update(&self, cfg: RuntimeCfg) {
        if let Ok(mut g) = self.cfg.lock() {
            *g = cfg;
        }
    }

    /// 请求停止（线程内会把颜色还原并关闭载荷）。
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for RecolorService {
    fn drop(&mut self) {
        self.stop();
        let _ = self.ipc.take();
    }
}

/// 由三个判定器选出四项颜色：时间/日期用时钟区判定，托盘用托盘区，
/// 正常态 / 选中态指示条用图标区。判定器来自分区还是统一，由调用方决定。
pub fn four_colors(
    cfg: &RuntimeCfg,
    j_clock: &RegionJudge,
    j_tray: &RegionJudge,
    j_icons: &RegionJudge,
) -> (Rgba, Rgba, Rgba, Rgba) {
    (
        j_clock.item_color(cfg.items.clock_on_dark, cfg.items.clock_on_light),
        j_tray.item_color(cfg.items.tray_on_dark, cfg.items.tray_on_light),
        j_icons.item_color(cfg.items.normal_on_dark, cfg.items.normal_on_light),
        j_icons.item_color(cfg.items.selected_on_dark, cfg.items.selected_on_light),
    )
}

fn run_loop(
    ipc: &mut Ipc,
    dll_path: &std::path::Path,
    shared: &Mutex<RuntimeCfg>,
    stop: &AtomicBool,
    hooks: &Hooks,
) {
    let log = hooks.log;
    let mut j_clock = RegionJudge::default();
    let mut j_tray = RegionJudge::default();
    let mut j_icons = RegionJudge::default();
    // 「全任务栏统一」的判定器必须跨拍保留：每拍新建会丢掉 EWMA 平滑与迟滞记忆，
    // 平均值落进迟滞带时还会一律判成暗端（条目 5 的现场）。
    let mut j_global = RegionJudge::default();
    let mut last_mode = JudgeMode::PerRegion;
    let mut injected_pid = 0u32;
    let mut last_inject_err: Option<String> = None;
    let mut last_plan = ColorPlan::NONE;
    let mut ticks: u32 = 0;
    let mut sampler = RegionSampler::new();
    let mut last_diag_post = std::time::Instant::now();

    while !stop.load(Ordering::SeqCst) {
        let cfg = shared.lock().map(|g| *g).unwrap_or_default();

        // 0) 先打心跳：注入会阻塞到远程 LoadLibrary 返回，期间不能让载荷误判宿主已死
        ipc.beat();

        // 0.5) 隐藏标签的意愿：与着色无关，每拍都写（载荷按变化应用，重复写无副作用）。
        ipc.set_hide_labels(cfg.hide_labels);

        // 总开关关闭：下发还原，但保留线程（重新开启时无需重新注入，零卡顿）。
        // **「隐藏标签」还开着时不退出循环**——它同样需要载荷待在 explorer 里。
        if !cfg.enabled {
            if last_plan != ColorPlan::NONE {
                ipc.restore();
                last_plan = ColorPlan::NONE;
            }
            if !cfg.hide_labels {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
        }

        // 1) 保活注入：explorer 重启后 pid 会变，必须重新注入。
        //    但同一个 explorer **绝不重复注入**：第二次订阅会拿到一条失效的
        //    诊断连接，现场表现就是"一部分正常态指示条永远不亮、重启软件也没用"，
        //    只能重启 explorer 恢复。先探一次载荷活跃计数，活着就直接接管颜色。
        let cur = taskbar_pid().unwrap_or(0);
        if cur != 0 && cur != injected_pid {
            let tick0 = ipc.payload_tick();
            std::thread::sleep(Duration::from_millis(700));
            let tick1 = ipc.payload_tick();
            if tick1 != tick0 {
                injected_pid = cur;
                last_plan = ColorPlan::NONE;
                last_inject_err = None;
                log(&format!("payload alive: explorer pid={cur}, skip inject"));
            } else {
                // 注入失败以前是**静默**的（只把 injected_pid 归零），现场表现就是
                // "改色整片失效、日志里什么都没有"。这里至少留一行，便于定位是
                // 杀软拦截、架构不匹配，还是路径被占用。
                match inject(dll_path) {
                    Ok(pid) => {
                        injected_pid = pid;
                        last_plan = ColorPlan::NONE;
                        if last_inject_err.take().is_some() || pid != 0 {
                            log(&format!("inject ok: explorer pid={pid}"));
                        }
                    }
                    Err(e) => {
                        injected_pid = 0;
                        if last_inject_err.as_deref() != Some(e.as_str()) {
                            log(&format!("inject failed: {e}"));
                            last_inject_err = Some(e);
                        }
                    }
                }
            }
        }

        // 1.5) HitTest 只读探针（冷开机取证）：用户创建
        //      %LOCALAPPDATA%\ShadeBar\probe.trigger 即触发一次，取走哨兵后下发。
        //      要求总开关开启且载荷已确认存活，否则不消费哨兵（留给下次机会）。
        if cfg.enabled && injected_pid != 0 && take_probe_trigger(log) {
            ipc.request_probe();
            log("hittest probe: sentinel detected, request_probe sent");
        }

        // 1.8) 只做「隐藏标签」的循环：注入已在上一步保证，采样与下发都不做。
        //      不能落到下面——那条路会 `ipc.apply()` 把 enabled 置 1，等于用户
        //      明明关了着色却被标签开关重新打开。有测试锁这一段的行为。
        if !cfg.enabled {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }

        // 2) 采样 + 判定（S-11 关闭时不再采样，沿用上次判定色）
        let t_sample = std::time::Instant::now();
        let luma = if cfg.follow {
            sampler.sample(&cfg.region)
        } else {
            RegionLuma::default()
        };
        let cost_us = u64::try_from(t_sample.elapsed().as_micros()).unwrap_or(u64::MAX);
        if let Some(v) = luma.clock {
            j_clock.update(v, &cfg.policy);
        }
        if let Some(v) = luma.tray {
            j_tray.update(v, &cfg.policy);
        }
        if let Some(v) = luma.icons {
            j_icons.update(v, &cfg.policy);
        }

        // 配色与判定粒度解耦：判定只决定"取偏暗还是偏亮那一列"，
        // 四项颜色始终来自 S-52~S-59（问题 2）。统一模式让三区共用一次判定。
        // 模式切换时清掉旧的平滑记忆，避免把上一模式的判定带进新模式。
        if cfg.mode != last_mode {
            j_global = RegionJudge::default();
            last_mode = cfg.mode;
        }
        let (c_clock, c_tray, c_normal, c_selected) = match cfg.mode {
            JudgeMode::PerRegion => four_colors(&cfg, &j_clock, &j_tray, &j_icons),
            JudgeMode::Global => {
                // 全局模式：三区平均后统一判定（用同一个判定器平滑跟踪）
                let avg = [luma.clock, luma.tray, luma.icons]
                    .into_iter()
                    .flatten()
                    .fold((0.0f32, 0u32), |(s, n), v| (s + v, n + 1));
                if avg.1 > 0 {
                    j_global.update(avg.0 / avg.1 as f32, &cfg.policy);
                }
                four_colors(&cfg, &j_global, &j_global, &j_global)
            }
        };

        // 图标区的六项（四态背景 + 两种边框）跟随图标区判定；统一模式用全局判定。
        let icons_side = if cfg.mode == JudgeMode::PerRegion {
            &j_icons
        } else {
            &j_global
        };
        let c_hover = icons_side.item_color(cfg.items.hover_on_dark, cfg.items.hover_on_light);
        let c_default_bg =
            icons_side.item_color(cfg.items.default_bg_on_dark, cfg.items.default_bg_on_light);
        let c_selected_bg = icons_side.item_color(
            cfg.items.selected_bg_on_dark,
            cfg.items.selected_bg_on_light,
        );
        let c_attention =
            icons_side.item_color(cfg.items.attention_on_dark, cfg.items.attention_on_light);
        let c_border_hover = icons_side.item_color(
            cfg.items.border_hover_on_dark,
            cfg.items.border_hover_on_light,
        );
        let c_border_selected = icons_side.item_color(
            cfg.items.border_selected_on_dark,
            cfg.items.border_selected_on_light,
        );

        let to_u32 = |c: Rgba| u32::from_be_bytes([c.a, c.r, c.g, c.b]);
        // 背景色只取 RGB，透明度按各自滑块叠加（0% → 完全透明）。
        let with_alpha = |alpha: u8, c: Rgba| (u32::from(alpha) << 24) | (to_u32(c) & 0x00FF_FFFF);

        // 3) 组计划（时间/日期用时钟区，托盘字形用托盘区，背景与边框用图标区）
        let plan = ColorPlan {
            time: to_u32(c_clock),
            date: to_u32(c_clock),
            tray_glyph: to_u32(c_tray),
            indicator_normal: (u32::from(cfg.policy.normal_alpha) << 24)
                | (to_u32(c_normal) & 0x00FF_FFFF),
            indicator_selected: 0xFF00_0000 | (to_u32(c_selected) & 0x00FF_FFFF),
            hover: with_alpha(cfg.policy.hover_alpha, c_hover),
            default_bg: with_alpha(cfg.policy.default_alpha, c_default_bg),
            selected_bg: with_alpha(cfg.policy.selected_alpha, c_selected_bg),
            attention_bg: with_alpha(cfg.policy.attention_alpha, c_attention),
            // 边框颜色同样只取 RGB，透明度按各自滑块叠加（默认 50%）。
            border_hover: with_alpha(cfg.policy.border_hover_alpha, c_border_hover),
            border_selected: with_alpha(cfg.policy.border_selected_alpha, c_border_selected),
            border_on: cfg.border_on,
            bg_on: cfg.bg_on,
            mask: cfg.mask,
        };

        // 3.5) 回传诊断数据（只产出纯数据；装配层决定写进哪个视图）
        if cfg.follow {
            (hooks.diag)(&DiagUpdate {
                y_milli: luma.icons.map(|v| (v * 1000.0) as u32),
                rep: luma.icons_rep,
                decision: c_normal,
                valid_px: luma.icons_px,
                cost_us,
                timestamp_ms: ticks as u64 * u64::from(cfg.interval_ms),
            });
            // 1 Hz 唤醒 UI：视图与托盘色点都靠这条消息刷新。
            // v1.1 之前由引擎线程发；采样搬到这里后没人发了，面板与色点会一直不更新。
            if last_diag_post.elapsed() >= Duration::from_millis(1000) {
                last_diag_post = std::time::Instant::now();
                (hooks.notify)();
            }
        }

        // 4) 变化才下发，避免无谓唤醒载荷
        if plan != last_plan {
            ipc.apply(&plan);
            last_plan = plan;
        } else if ticks.is_multiple_of(2) {
            // 周期重发：任务栏重建、或指示条的视觉状态把 Fill 改回系统色时，
            // 靠这次重发在 2 秒内收敛回目标色（实测选中态切换会覆盖一次）
            ipc.apply(&plan);
        }
        ticks = ticks.wrapping_add(1);

        // 5) 读载荷状态（顺带确认它还活着）
        let _ = ipc.status();

        let sleep_ms = if cfg.follow { cfg.interval_ms } else { 1000 };
        std::thread::sleep(Duration::from_millis(u64::from(sleep_ms)));
    }

    // 退出：先还原再关载荷
    ipc.restore();
    std::thread::sleep(Duration::from_millis(300));
    ipc.shutdown();
    std::thread::sleep(Duration::from_millis(300));
}

// ---------------------------------------------------------------------------
// 自检
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_layout_is_stable() {
        // 与 C 结构体保持 80 字节
        assert_eq!(std::mem::size_of::<ShadeBarIpc>(), 80);
        assert_eq!(std::mem::align_of::<ShadeBarIpc>(), 4);
        // 扩展映射保持 64 字节，协议标记占 reserved[5]。
        assert_eq!(std::mem::size_of::<ShadeBarIpcExt>(), 64);
        assert_eq!(std::mem::align_of::<ShadeBarIpcExt>(), 4);
        assert_eq!(PROTOCOL_INDEX, 5);
        assert_eq!(IPC_PROTOCOL_V2, 0x0002_0000);
    }

    /// 探针触发位只能用空闲槽位 reserved[2]：改位会同时破坏载荷与宿主的契约。
    #[test]
    fn probe_trigger_uses_free_reserved_slot() {
        assert_eq!(PROBE_TRIGGER_INDEX, 2);
        assert_eq!(PROBE_TRIGGER_FILE, "probe.trigger");
        // 与 C 侧注释里的占用槽位逐项核对，防止以后有人把探针挪到已用槽位。
        let occupied = [0usize, 1, 4, 5, 6]; // 掩码 / 代际 / 悬停色 / 协议标记 / 活跃计数
        assert!(!occupied.contains(&PROBE_TRIGGER_INDEX));
        // 单测下哨兵路径必须为空：不得读用户的 LOCALAPPDATA。
        assert!(probe_trigger_path().is_none());
        assert!(!take_probe_trigger(test_log));
    }

    fn test_log(_line: &str) {}

    /// 分项色按"本分区判定端"选。
    #[test]
    fn item_color_follows_side() {
        let dark = Rgba::opaque(0x11, 0x22, 0x33);
        let light = Rgba::opaque(0x44, 0x55, 0x66);
        let mut j = RegionJudge::default();
        assert_eq!(j.item_color(dark, light), dark, "暗背景取偏暗色");
        j.is_light = true;
        assert_eq!(j.item_color(dark, light), light, "亮背景取偏亮色");
    }

    /// 「全任务栏统一」：四项必须共用同一个判定，不能出现时钟亮、图标暗。
    #[test]
    fn global_judge_makes_all_items_take_the_same_side() {
        let cfg = RuntimeCfg::default();
        let items = ItemColors::default();

        // 分区独立：时钟判亮、图标判暗 → 两组颜色分道扬镳。
        let j_clock = RegionJudge {
            is_light: true,
            ..RegionJudge::default()
        };
        let j_icons = RegionJudge::default();
        let (clock, _, normal, _) = four_colors(&cfg, &j_clock, &j_icons, &j_icons);
        assert_eq!(clock, items.clock_on_light, "时钟区走亮端");
        assert_eq!(normal, items.normal_on_dark, "图标区走暗端");

        // 统一模式：同一个判定 → 四项同侧。
        let j_all = RegionJudge {
            is_light: true,
            luma: 0.9,
        };
        let (clock, tray, normal, selected) = four_colors(&cfg, &j_all, &j_all, &j_all);
        assert_eq!(clock, items.clock_on_light);
        assert_eq!(tray, items.tray_on_light);
        assert_eq!(normal, items.normal_on_light);
        assert_eq!(selected, items.selected_on_light);
    }

    #[test]
    fn hysteresis_prevents_flapping() {
        let cfg = PolicyCfg::default();
        let mut j = RegionJudge::default();
        // 亮背景
        for _ in 0..60 {
            j.update(0.9, &cfg);
        }
        assert!(j.is_light);
        // 略微变暗（未越过下阈值）不应翻转
        for _ in 0..30 {
            j.update(0.52, &cfg);
        }
        assert!(j.is_light, "0.52 仍在迟滞带内，不应翻回暗端");
        // 明显变暗才翻转
        for _ in 0..60 {
            j.update(0.2, &cfg);
        }
        assert!(!j.is_light);
    }

    #[test]
    fn plan_derives_indicator_from_foreground() {
        let fg = Rgba::opaque(0xF2, 0xF2, 0xF2);
        let p = ColorPlan::from_foreground(fg, 0x72);
        assert_eq!(p.time, 0xFFF2_F2F2);
        assert_eq!(p.indicator_normal, 0x72F2_F2F2);
        assert_eq!(p.indicator_selected, 0xFFF2_F2F2);
        assert_eq!(p.hover, 0x80F2_F2F2, "悬停背景基础值按系统 50% 透明度叠加（选中图标上由载荷 +20）");
    }

    /// 左对齐：从 0 起，宽度就是要的宽度（上限 100%，不再卡在托盘区起点）。
    #[test]
    fn icons_span_left_anchor_starts_at_zero() {
        let (a, b) = RegionCfg {
            icons_anchor: IconsAnchor::Left,
            icons_width_pct: 30,
        }
        .icons_span();
        assert_eq!(a, 0.0);
        assert!((b - 0.30).abs() < 1e-6);

        let (a, b) = RegionCfg {
            icons_anchor: IconsAnchor::Left,
            icons_width_pct: 100,
        }
        .icons_span();
        assert_eq!(a, 0.0);
        assert!(
            (b - 1.0).abs() < 1e-6,
            "宽度允许到 100%，用户要全宽就是他选的"
        );
    }

    /// 居中：以 0.5 为轴两侧各一半。
    #[test]
    fn icons_span_center_anchor_splits_around_middle() {
        let (a, b) = RegionCfg {
            icons_anchor: IconsAnchor::Center,
            icons_width_pct: 40,
        }
        .icons_span();
        assert!((a - 0.30).abs() < 1e-6, "40% 宽居中 → 从 30% 起");
        assert!((b - 0.70).abs() < 1e-6);

        // 满宽时贴边，不能算出负起点。
        let (a, b) = RegionCfg {
            icons_anchor: IconsAnchor::Center,
            icons_width_pct: 100,
        }
        .icons_span();
        assert_eq!(a, 0.0);
        assert!((b - 1.0).abs() < 1e-6);
        assert!(a >= 0.0, "起点不得为负，否则采样矩形为空、判定永远拿不到值");
    }

    /// TaskbarAl：0 = 左对齐，1 / 缺失 / 读失败 = 居中（Windows 11 默认）。
    #[test]
    fn taskbar_al_maps_to_left_or_center() {
        assert_eq!(anchor_from_taskbar_al(Some(0)), IconsAnchor::Left);
        assert_eq!(anchor_from_taskbar_al(Some(1)), IconsAnchor::Center);
        assert_eq!(anchor_from_taskbar_al(None), IconsAnchor::Center);
        assert_eq!(
            anchor_from_taskbar_al(Some(2)),
            IconsAnchor::Center,
            "未知值按系统默认居中"
        );
        // 真实注册表读数只能是 Left / Center，绝不会把 Follow 透传出来。
        assert!(matches!(
            system_icons_anchor(),
            IconsAnchor::Left | IconsAnchor::Center
        ));
    }

    /// 跟随系统：系统左对齐 → 从 0 起；系统居中 → 以 0.5 为轴；两者都即时生效。
    #[test]
    fn follow_anchor_tracks_system_alignment() {
        let cfg = RegionCfg {
            icons_anchor: IconsAnchor::Follow,
            icons_width_pct: 40,
        };
        let (a, b) = cfg.icons_span_for(IconsAnchor::Left);
        assert_eq!(a, 0.0);
        assert!((b - 0.40).abs() < 1e-6);

        let (a, b) = cfg.icons_span_for(IconsAnchor::Center);
        assert!((a - 0.30).abs() < 1e-6, "40% 宽居中 → 从 30% 起");
        assert!((b - 0.70).abs() < 1e-6);

        // 显式「居中」不受系统左对齐影响。
        let fixed = RegionCfg {
            icons_anchor: IconsAnchor::Center,
            icons_width_pct: 40,
        };
        let (a, b) = fixed.icons_span_for(IconsAnchor::Left);
        assert!((a - 0.30).abs() < 1e-6 && (b - 0.70).abs() < 1e-6);
    }
}
