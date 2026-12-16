//! 托盘图标的通用机制：挂载/更新、图标位图生成、右键菜单与点击语义。
//!
//! 本模块不认识任何产品与功能：提示文案、图标像素、菜单项全部由调用方提供。
//! 调用方按自己的节奏调用 [`TrayIcon::refresh`]，由本模块判断这一次是否需要
//! 真的与 explorer 通信（`Shell_NotifyIcon` 是跨进程 IPC，每秒一次足以把常驻
//! CPU 顶高）。
//!
//! 图标由调用方给出的 16×16 BGRA 像素经 `CreateDIBSection` + `CreateIconIndirect`
//! 现场生成，不引入任何图像库。

use wb_core::win::to_wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, BOOL, HINSTANCE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, RGBQUAD,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON,
    NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    GetIconInfo, GetSystemMetrics, LoadImageW, PostMessageW, SetForegroundWindow, TrackPopupMenu,
    HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR, MF_CHECKED, MF_GRAYED, MF_STRING, SM_CXICON,
    SM_CYICON, TPM_RIGHTBUTTON, WM_NULL,
};

/// 图标边长（像素）。
pub const ICON_EDGE: i32 = 16;

/// 图标位图字节数：`16×16×4`（BGRA）。
pub const ICON_BYTES: usize = (ICON_EDGE as usize) * (ICON_EDGE as usize) * 4;

/// 调用方提供的 16×16 BGRA 像素（Windows DIB 口径：蓝、绿、红、alpha）。
pub type IconPixels = [u8; ICON_BYTES];

/// 一次挂载/更新所需的全部输入。
///
/// `pixels` 只在真的需要重建 HICON 时被读取；`tip` 的文本变化会触发一次
/// `NIM_MODIFY`。
pub struct TrayRequest<'a> {
    /// 接收托盘回调消息的窗口。
    pub hwnd: HWND,
    /// 托盘图标 ID（同一窗口内唯一）。
    pub uid: u32,
    /// 托盘回调消息号（`WM_APP + n`）。
    pub callback_msg: u32,
    /// 悬停提示（含产品名，由调用方拼好）。
    pub tip: &'a str,
    /// 图标像素。
    pub pixels: &'a IconPixels,
}

/// 一次刷新尝试的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayOutcome {
    /// 未调用 `Shell_NotifyIcon`：外观未变、已挂载且不强制，或图标生成失败。
    Skipped,
    /// 已成功 `NIM_ADD` / `NIM_MODIFY`。
    Mounted,
    /// 系统调用失败；调用方决定是否记日志（本模块不写日志）。
    Failed {
        /// 失败的是 `NIM_ADD`（`true`）还是 `NIM_MODIFY`（`false`）。
        first: bool,
        /// `GetLastError()` 的错误码。
        code: u32,
    },
}

/// 托盘图标句柄与"上一次成功呈现的提示文案"的 RAII 状态。
pub struct TrayIcon {
    /// 是否已 `NIM_ADD`。
    added: bool,
    /// 当前图标（`NIM_MODIFY` 换图标时销毁旧的）。
    icon: Option<HICON>,
    /// 上一次成功呈现的提示文案。
    ///
    /// 它是唯一的"外观键"：图标像素对同一产品恒定，降级与语言变化最终都体现在
    /// 文案上（`degraded` 追加受限字样、语言只影响该字样），所以文案相同即无需再
    /// 与 explorer 通信。
    last_tip: Option<String>,
}

impl Default for TrayIcon {
    fn default() -> Self {
        Self::new()
    }
}

impl TrayIcon {
    /// 创建尚无任何系统资源的托盘状态。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            added: false,
            icon: None,
            last_tip: None,
        }
    }

    /// 创建托盘图标并首次挂载。失败时 `added=false`，调用方仍可继续（不崩溃）。
    #[must_use]
    pub fn add(req: &TrayRequest<'_>) -> Self {
        let mut tray = Self::new();
        let _ = tray.refresh(req, true);
        tray
    }

    /// 刷新图标 / tip。
    ///
    /// `first = true` 表示走 `NIM_ADD`（首次挂载，或上次失败后的重试）；
    /// `false` 走 `NIM_MODIFY`。
    #[must_use]
    pub fn refresh(&mut self, req: &TrayRequest<'_>, first: bool) -> TrayOutcome {
        // 外观没变就不碰系统：`Shell_NotifyIcon` 要过 explorer 的 IPC。
        let unchanged = self.last_tip.as_deref() == Some(req.tip);
        if !needs_shell_call(first, self.added, unchanged) {
            return TrayOutcome::Skipped;
        }
        let Some(new_icon) = make_icon(req.pixels) else {
            // 图标生成失败：静默留待下次重试，不改变已挂载状态（与旧行为一致）。
            return TrayOutcome::Skipped;
        };
        let mut data = base_data(req.hwnd, req.uid);
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = req.callback_msg;
        data.hIcon = new_icon;
        copy_wide(req.tip, &mut data.szTip);
        // SAFETY: data 完整初始化，指针在调用期间存活。
        let ok = unsafe { Shell_NotifyIconW(if first { NIM_ADD } else { NIM_MODIFY }, &data) };
        if ok.as_bool() {
            self.added = true;
            self.last_tip = Some(req.tip.to_string());
            if let Some(old) = self.icon.take() {
                // SAFETY: old 由 CreateIconIndirect 创建，只在此处销毁一次。
                unsafe { DestroyIcon(old) }.ok();
            }
            self.icon = Some(new_icon);
            TrayOutcome::Mounted
        } else {
            // 添加/更新失败：不保留句柄，避免泄漏。
            // SAFETY: new_icon 是本次生成的图标，未被系统接管。
            unsafe { DestroyIcon(new_icon) }.ok();
            // 失败必须把状态退回"未挂载"，否则心跳里的 `first = !is_added()` 永远是
            // false，只会一直发 NIM_MODIFY：图标丢了就再也回不来。
            self.added = false;
            self.last_tip = None;
            // SAFETY: 只读线程本地错误码。
            let err = unsafe { GetLastError() };
            TrayOutcome::Failed { first, code: err.0 }
        }
    }

    /// explorer 重启后重新对齐图标状态。
    ///
    /// 广播 `TaskbarCreated` 只说明"任务栏重建了"，**不代表我们的图标一定没了**：
    /// 图标若仍在，`NIM_ADD` 会撞上已存在的 uID 直接返回 `E_FAIL`（实测
    /// 0x80004005），于是状态被误判成"未挂载"，心跳开始每秒重试失败。
    /// 所以先按"仍在"处理（`NIM_MODIFY`），失败才当丢失重挂（`NIM_ADD`）。
    pub fn reattach(&mut self, req: &TrayRequest<'_>) -> TrayOutcome {
        // 清缓存键，强制真的走一次 Shell_NotifyIcon。
        self.last_tip = None;
        let mut outcome = TrayOutcome::Skipped;
        if self.added {
            outcome = self.refresh(req, false);
        }
        if !self.added {
            outcome = self.refresh(req, true);
        }
        outcome
    }

    /// 移除托盘图标。
    pub fn remove(&mut self, hwnd: HWND, uid: u32) {
        if self.added {
            let data = base_data(hwnd, uid);
            // SAFETY: 只需 hWnd/uID/cbSize 即可 NIM_DELETE。
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
            self.added = false;
        }
        if let Some(icon) = self.icon.take() {
            // SAFETY: 同上。
            unsafe { DestroyIcon(icon) }.ok();
        }
        // 移除后下次 refresh 必须真正重建，不能命中"外观未变"的短路。
        self.last_tip = None;
    }

    /// 弹出气泡（例如首启引导 / 重复启动提示）。`title` / `text` 由调用方提供。
    ///
    /// 标题左侧用本 exe 图标资源（`1 ICON`）里的大尺寸帧，与托盘 / 程序图标
    /// 同源，不再显示系统默认的蓝色信息圈；取不到资源时退回 `NIIF_INFO`。
    pub fn balloon(hwnd: HWND, uid: u32, title: &str, text: &str) {
        let icon = load_balloon_icon();
        let mut data = base_data(hwnd, uid);
        fill_balloon(&mut data, title, text, icon);
        // SAFETY: data 完整初始化；hBalloonIcon 在调用期间有效。
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        if let Some(icon) = icon {
            // SAFETY: icon 由 LoadImageW 创建；Shell_NotifyIconW 已复制，只在此销毁一次。
            unsafe { DestroyIcon(icon) }.ok();
        }
    }

    /// 弹出右键菜单。菜单命令由调用方的 `WM_COMMAND` 处理。
    pub fn show_menu(hwnd: HWND, items: &[MenuItem<'_>]) {
        // SAFETY: 无参数。
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        for item in items {
            let wide = to_wide(item.text);
            let mut flags = MF_STRING;
            if item.checked {
                flags |= MF_CHECKED;
            }
            if item.grayed {
                flags |= MF_GRAYED;
            }
            // SAFETY: menu 有效；wide 在调用期间存活，末尾含 NUL。
            let _ = unsafe { AppendMenuW(menu, flags, item.id as usize, PCWSTR(wide.as_ptr())) };
        }
        let mut pt = POINT::default();
        // SAFETY: pt 为本地可写结构。
        let _ = unsafe { GetCursorPos(&mut pt) };
        // 标准托盘菜单前置动作：先 SetForegroundWindow，再 PostMessage(WM_NULL)。
        // SAFETY: hwnd 有效。
        let _ = unsafe { SetForegroundWindow(hwnd) };
        // SAFETY: menu 有效；RECT 传 None。
        let _ = unsafe { TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, None) };
        // SAFETY: hwnd 有效；WM_NULL 只用于让菜单真正收到"点击外部关闭"。
        let _ = unsafe { PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0)) };
        // SAFETY: menu 由 CreatePopupMenu 创建，只在此处销毁一次。
        unsafe { DestroyMenu(menu) }.ok();
    }

    /// 是否已成功挂载。
    #[must_use]
    pub const fn is_added(&self) -> bool {
        self.added
    }
}

/// 一个右键菜单项。
pub struct MenuItem<'a> {
    /// `WM_COMMAND` 的命令 ID。
    pub id: u32,
    /// 显示文本（由调用方本地化，版本号等后缀也在调用方拼好）。
    pub text: &'a str,
    /// 是否带勾选标记。
    pub checked: bool,
    /// 是否灰显（灰显项不会产生 `WM_COMMAND`）。
    pub grayed: bool,
}

/// 托盘消息 `LPARAM` 低字：左键抬起（`WM_LBUTTONUP`）。
///
/// **不要写成 `0x0402`**：那是 `NIN_BALLOONSHOW`（气泡开始显示），
/// 会让"弹出首启气泡"被当成"用户左键点了托盘"。
pub const TRAY_LBUTTONUP: u32 = 0x0202;
/// `NIN_SELECT`：新版托盘回调里的"选择"，语义等同左键。
pub const TRAY_NIN_SELECT: u32 = 0x0400;
/// `NIN_KEYSELECT`：键盘回车选中，同样按左键处理。
pub const TRAY_NIN_KEYSELECT: u32 = 0x0401;
/// 托盘消息 `LPARAM` 低字：左键双击（`WM_LBUTTONDBLCLK`）。
///
/// 未调用 `NIM_SETVERSION` 时托盘回调走 legacy 模式，双击会直接投递 `0x0203`，
/// 不需要按时间差猜。
pub const TRAY_LBUTTONDBLCLK: u32 = 0x0203;
/// 托盘消息 `LPARAM` 低字：右键抬起。
pub const TRAY_RBUTTONUP: u32 = 0x0205;

/// 该托盘事件是否应视为"左键点击"。
#[must_use]
pub const fn is_left_click(ev: u32) -> bool {
    matches!(ev, TRAY_LBUTTONUP | TRAY_NIN_SELECT | TRAY_NIN_KEYSELECT)
}

/// 该托盘事件是否应视为"左键双击"。
#[must_use]
pub const fn is_left_double_click(ev: u32) -> bool {
    ev == TRAY_LBUTTONDBLCLK
}

/// 把托盘回调消息的 `LPARAM` 低字解析成事件码。
#[must_use]
pub fn tray_event(lparam: windows::Win32::Foundation::LPARAM) -> u32 {
    (lparam.0 as u32) & 0xFFFF
}

/// 从 `WM_COMMAND` 的 `WPARAM` 取菜单命令 ID（`LOWORD`）。
#[must_use]
pub const fn menu_id(wparam: windows::Win32::Foundation::WPARAM) -> u32 {
    (wparam.0 as u32) & 0xFFFF
}

/// 一次左键事件该怎么处置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayClickPlan {
    /// 不动作。
    Nothing,
    /// 立即打开软件界面。
    Open,
    /// 挂起单击，等双击窗口过去；到期仍未收到双击才打开（双击为无操作时）。
    DeferSingle,
}

/// 单击与双击动作各自独立时的纯决策函数。
///
/// legacy 托盘消息在一次双击里会先送 `WM_LBUTTONUP` 再送 `WM_LBUTTONDBLCLK`：
/// * 单击要打开、双击要打开：单击立即打开即可（双击同样打开，幂等）；
/// * 单击要打开、双击无操作：单击必须挂起等过双击窗口，否则双击会误触发单击；
/// * 单击无操作、双击要打开：单击事件直接忽略，等 `WM_LBUTTONDBLCLK` 再打开；
/// * 两项都无操作：什么都不做。
#[must_use]
pub const fn tray_click_plan(single_open: bool, double_open: bool, event: u32) -> TrayClickPlan {
    if is_left_double_click(event) {
        if double_open {
            TrayClickPlan::Open
        } else {
            TrayClickPlan::Nothing
        }
    } else if is_left_click(event) {
        if !single_open {
            TrayClickPlan::Nothing
        } else if double_open {
            TrayClickPlan::Open
        } else {
            TrayClickPlan::DeferSingle
        }
    } else {
        TrayClickPlan::Nothing
    }
}

/// 是否需要真的调用 `Shell_NotifyIcon`。
///
/// 只有"已挂载 + 外观没变 + 不强制"三者同时成立才跳过。这条短路必须保留，
/// 否则每秒一次的系统 IPC 会把常驻 CPU 顶高；同时它**不能**把"未挂载"也短路，
/// 否则 explorer 重启后图标丢了就再也回不来。
fn needs_shell_call(first: bool, added: bool, unchanged: bool) -> bool {
    first || !added || !unchanged
}

fn base_data(hwnd: HWND, uid: u32) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: u32::try_from(std::mem::size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
        hWnd: hwnd,
        uID: uid,
        ..Default::default()
    }
}

/// 气泡图标取 exe 资源脚本里的 `1 ICON`（与托盘图标同源）。
pub const BALLOON_ICON_RESOURCE_ID: u16 = 1;

/// 加载气泡用的大尺寸程序图标（`SM_CXICON × SM_CYICON`，通常 32×32）。
fn load_balloon_icon() -> Option<HICON> {
    // SAFETY: GetSystemMetrics 无参数、只读系统指标。
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON)) };
    let cx = if cx > 0 { cx } else { 32 };
    let cy = if cy > 0 { cy } else { 32 };
    // SAFETY: 句柄在本函数内取得；失败返回 None。
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let handle = LoadImageW(
            HINSTANCE(module.0),
            PCWSTR(BALLOON_ICON_RESOURCE_ID as usize as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
        .ok()?;
        Some(HICON(handle.0))
    }
}

/// 填好气泡所需的 `NIF_INFO` 字段；有产品图标时用 `NIIF_USER | NIIF_LARGE_ICON`。
fn fill_balloon(data: &mut NOTIFYICONDATAW, title: &str, text: &str, icon: Option<HICON>) {
    data.uFlags = NIF_INFO;
    copy_wide(title, &mut data.szInfoTitle);
    copy_wide(text, &mut data.szInfo);
    if let Some(icon) = icon {
        data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        data.hBalloonIcon = icon;
    } else {
        data.dwInfoFlags = NIIF_INFO;
        data.hBalloonIcon = HICON::default();
    }
}

/// 把 UTF-8 文本拷进固定宽字符数组（保留末尾 NUL）。
fn copy_wide(text: &str, dst: &mut [u16]) {
    for (i, &c) in to_wide(text)
        .iter()
        .take(dst.len().saturating_sub(1))
        .enumerate()
    {
        dst[i] = c;
    }
    if !dst.is_empty() {
        dst[dst.len() - 1] = 0;
    }
}

/// 用调用方的 16×16 BGRA 像素生成 HICON。
///
/// 32bpp `CreateDIBSection` 直接写像素，`CreateIconIndirect` 生成 HICON；
/// 不引入任何图像库。
fn make_icon(pixels: &IconPixels) -> Option<HICON> {
    // SAFETY: GetDC(NULL) 取屏幕 DC，返回裸 HDC。
    let screen_dc: HDC = unsafe { GetDC(HWND::default()) };
    if screen_dc.is_invalid() {
        return None;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
            biWidth: ICON_EDGE,
            biHeight: -ICON_EDGE, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD::default(); 1],
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: bmi 完整初始化；bits 是本地输出指针；hsection 为 None。
    let color_bmp: HBITMAP =
        match unsafe { CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) } {
            Ok(b) => b,
            Err(_) => {
                // SAFETY: screen_dc 由 GetDC 取得。
                unsafe { ReleaseDC(HWND::default(), screen_dc) };
                return None;
            }
        };
    if bits.is_null() {
        // SAFETY: 两个句柄均为本函数创建。
        unsafe {
            let _ = DeleteObject(color_bmp);
            let _ = ReleaseDC(HWND::default(), screen_dc);
        }
        return None;
    }
    // SAFETY: bits 指向 CreateDIBSection 分配的 ICON_BYTES 字节，调用期间有效。
    let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), ICON_BYTES) };
    dst.copy_from_slice(pixels);

    // 32bpp alpha 图标的 mask 只需是合法 HBITMAP；内容被忽略。
    // SAFETY: 尺寸与位深合法；lpbits=None 由系统清零。
    let mask: HBITMAP = unsafe { CreateBitmap(ICON_EDGE, ICON_EDGE, 1, 1, None) };
    let info = ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color_bmp,
    };
    // SAFETY: info 完整初始化；两个 HBITMAP 有效。
    let icon = unsafe { CreateIconIndirect(&info) }.ok();
    // 系统已复制位图，源位图必须释放，避免每次刷新泄漏两个 GDI 句柄。
    // SAFETY: 均为本函数创建、只在此处释放。
    unsafe {
        let _ = DeleteObject(mask);
        let _ = DeleteObject(color_bmp);
        let _ = ReleaseDC(HWND::default(), screen_dc);
    }
    icon
}

/// 从本进程的图标资源里取出 16×16 像素（BGRA，DIB 口径）。
///
/// 参数是本 exe 资源脚本里 `1 ICON "…"` 的那个 ID。返回 `None` 表示取不到
/// （没有该资源、加载失败、或取到的整幅透明）——**调用方应当回退**到自己
/// 的程序化图标，而不是把空白图标挂上托盘。
///
/// 让系统负责从多尺寸 ICO 里挑 16×16（PNG 压缩帧同样支持），再 `GetDIBits`
/// 取出 BGRA，与 [`IconPixels`] 的口径一致，因此不需要任何图像库。
#[must_use]
pub fn icon_pixels_from_resource(resource_id: u16) -> Option<IconPixels> {
    // SAFETY: 每个句柄都在本函数内成对取得与释放；写入缓冲区的大小与 bmi 声明一致。
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let instance = HINSTANCE(module.0);
        let handle = LoadImageW(
            instance,
            // MAKEINTRESOURCEW：把整数 ID 直接当字符串指针传，系统按低位判断是 ID。
            PCWSTR(resource_id as usize as *const u16),
            IMAGE_ICON,
            ICON_EDGE,
            ICON_EDGE,
            LR_DEFAULTCOLOR,
        )
        .ok()?;
        let icon = HICON(handle.0);

        let mut info = ICONINFO::default();
        if GetIconInfo(icon, &mut info).is_err() {
            let _ = DestroyIcon(icon);
            return None;
        }

        let screen_dc: HDC = GetDC(HWND::default());
        let mut pixels = [0u8; ICON_BYTES];
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
                biWidth: ICON_EDGE,
                biHeight: -ICON_EDGE, // top-down，与 IconPixels 的行序一致
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD::default(); 1],
        };
        let lines = GetDIBits(
            screen_dc,
            info.hbmColor,
            0,
            u32::try_from(ICON_EDGE).unwrap_or(16),
            Some(pixels.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        // 先释放，再判结果：无论成功失败都不能漏 GDI 句柄。
        let _ = ReleaseDC(HWND::default(), screen_dc);
        let _ = DeleteObject(info.hbmColor);
        let _ = DeleteObject(info.hbmMask);
        let _ = DestroyIcon(icon);

        if lines == 0 {
            return None;
        }
        // 整幅透明说明没拿到有效像素，交回调用方回退。
        if pixels.iter().skip(3).step_by(4).all(|a| *a == 0) {
            return None;
        }
        Some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{LPARAM, WPARAM};

    #[test]
    fn double_click_detection_and_click_plan() {
        assert!(is_left_double_click(TRAY_LBUTTONDBLCLK));
        assert!(!is_left_double_click(TRAY_LBUTTONUP));
        assert!(!is_left_double_click(TRAY_RBUTTONUP));

        // 单击无操作 / 双击打开：单击忽略，双击才打开。
        assert_eq!(
            tray_click_plan(false, true, TRAY_LBUTTONUP),
            TrayClickPlan::Nothing
        );
        assert_eq!(
            tray_click_plan(false, true, TRAY_LBUTTONDBLCLK),
            TrayClickPlan::Open
        );

        // 单击打开 / 双击无操作：单击必须挂起等双击窗口，双击取消并不动作。
        assert_eq!(
            tray_click_plan(true, false, TRAY_LBUTTONUP),
            TrayClickPlan::DeferSingle
        );
        assert_eq!(
            tray_click_plan(true, false, TRAY_LBUTTONDBLCLK),
            TrayClickPlan::Nothing
        );
        // 键盘选择事件同样按单击处理。
        assert_eq!(
            tray_click_plan(true, false, TRAY_NIN_SELECT),
            TrayClickPlan::DeferSingle
        );

        // 两项都打开：单击立即打开，双击也打开（幂等）。
        assert_eq!(
            tray_click_plan(true, true, TRAY_LBUTTONUP),
            TrayClickPlan::Open
        );
        assert_eq!(
            tray_click_plan(true, true, TRAY_LBUTTONDBLCLK),
            TrayClickPlan::Open
        );

        // 两项都无操作：左右键都不是左键动作。
        for event in [TRAY_LBUTTONUP, TRAY_LBUTTONDBLCLK, TRAY_RBUTTONUP, 0x0402] {
            assert_eq!(
                tray_click_plan(false, false, event),
                TrayClickPlan::Nothing,
                "event={event:#06X}"
            );
        }
    }

    #[test]
    fn copy_wide_never_overruns_and_keeps_nul() {
        let mut buf = [1u16; 8];
        copy_wide("abcdefghijklmnop", &mut buf);
        assert_eq!(buf[7], 0);
        assert_eq!(buf[0], b'a' as u16);
        let mut empty = [1u16; 4];
        copy_wide("", &mut empty);
        assert_eq!(empty[3], 0);
    }

    #[test]
    fn balloon_show_is_not_a_left_click() {
        // 0x0402 是 NIN_BALLOONSHOW，曾被误当作 "左键抬起"：
        // 首启气泡一弹出就弹出设置窗口。这条断言锁死该回归。
        assert_ne!(TRAY_LBUTTONUP, 0x0402);
        assert!(!is_left_click(0x0402), "NIN_BALLOONSHOW 不是左键");
        assert!(is_left_click(0x0202), "WM_LBUTTONUP 是左键");
        assert!(is_left_click(0x0400), "NIN_SELECT 也按左键处理");
        assert!(is_left_click(0x0401), "NIN_KEYSELECT 也按左键处理");
    }

    #[test]
    fn tray_event_extracts_low_word() {
        assert_eq!(tray_event(LPARAM(TRAY_RBUTTONUP as isize)), TRAY_RBUTTONUP);
        assert_eq!(tray_event(LPARAM(0x1234_0205)), TRAY_RBUTTONUP);
    }

    #[test]
    fn menu_command_id_extracts_low_word() {
        assert_eq!(menu_id(WPARAM(0x5103)), 0x5103);
        assert_eq!(menu_id(WPARAM(0x0001_5100)), 0x5100);
    }

    #[test]
    fn shell_call_is_skipped_only_when_mounted_and_unchanged() {
        // 已挂载 + 外观没变 + 不强制：唯一允许跳过 `Shell_NotifyIcon` 的组合
        // （每秒都发会把常驻 CPU 顶到 1% 以上）。
        assert!(!needs_shell_call(false, true, true));

        // 首次挂载、或上次失败后状态已退回未挂载：必须真发。
        assert!(needs_shell_call(true, true, true), "首次必须发 NIM_ADD");
        assert!(needs_shell_call(true, false, true));
        assert!(
            needs_shell_call(false, false, true),
            "未挂载必须重试，不能被缓存短路"
        );

        // explorer 重启后 reattach 会清掉缓存键：即使"已挂载 + 外观没变"也要真发。
        assert!(
            needs_shell_call(false, true, false),
            "reattach 清缓存后不得被短路"
        );

        // 外观变化（如降级文案切换）也要真发。
        assert!(needs_shell_call(false, true, false));
    }

    #[test]
    fn icon_buffer_size_is_16_by_16_bgra() {
        assert_eq!(ICON_EDGE, 16);
        assert_eq!(ICON_BYTES, 1024);
        assert_eq!(std::mem::size_of::<IconPixels>(), ICON_BYTES);
    }

    #[test]
    fn a_fresh_tray_is_not_mounted() {
        let tray = TrayIcon::new();
        assert!(!tray.is_added());
        assert_eq!(tray.last_tip, None);
    }

    #[test]
    fn balloon_uses_app_icon_when_available_and_falls_back_to_info() {
        let mut data = base_data(HWND::default(), 7);
        let fake = HICON(42usize as *mut std::ffi::c_void);
        fill_balloon(&mut data, "栏匠 BarWright", "已在运行", Some(fake));
        assert_eq!(data.uFlags, NIF_INFO);
        assert_eq!(data.dwInfoFlags, NIIF_USER | NIIF_LARGE_ICON);
        assert_eq!(data.hBalloonIcon.0, fake.0);
        assert_ne!(data.szInfoTitle[0], 0);
        assert_ne!(data.szInfo[0], 0);

        fill_balloon(&mut data, "栏匠 BarWright", "已在运行", None);
        assert_eq!(data.dwInfoFlags, NIIF_INFO);
        assert!(data.hBalloonIcon.0.is_null());
    }
}
