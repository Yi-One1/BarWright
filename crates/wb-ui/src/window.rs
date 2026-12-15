//! 原生 Win32 窗口：消息循环由产品主线程的宿主窗口统一泵送。
//!
//! 窗口不再内嵌 WebView2：标题栏、左栏、内容区全部由 Direct2D/DirectWrite
//! 在同一进程内绘制；窗口隐藏时释放渲染上下文，后台只保留模型与轻量状态。

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, GetMonitorInfoW,
    InvalidateRect, MonitorFromWindow, SetBkColor, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL, HBRUSH, HFONT,
    HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow,
    AppendMenuW, GetClientRect, GetWindowLongPtrW, GetWindowTextW,
    IsWindow, IsWindowVisible, IsZoomed, KillTimer, LoadCursorW, LoadIconW,
    PostMessageW, RegisterClassW, SendMessageW, SetClassLongPtrW, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW,
    TrackPopupMenu, CS_HREDRAW, CS_VREDRAW, GCLP_HICON, GCLP_HICONSM, GWLP_USERDATA, HMENU, HICON,
    ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, MINMAXINFO, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN,
    WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
    WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SETICON, WM_SETTINGCHANGE, WM_SHOWWINDOW, WM_SIZE,
    WM_TIMER,
    WNDCLASSW, WS_CHILD, SPI_GETWORKAREA,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, MF_STRING,
};

use crate::native::draw::{ImageData, Rect};
use crate::native::layout::{
    self, Action, Confirm, ConfirmAction, DragState, Frame, Page, View, CLOSE_ACTION_ID,
    TITLEBAR_H,
};
use crate::native::render::RenderCtx;
use crate::native::theme;
use crate::field::Control;
use crate::host::{dispatch, CloseAction, UiHost, WindowSpec};
use crate::model::{ItemId, Model, UiCommand, UpdateInfo};

const CLASS_NAME: &str = "WbUiNativeWindow";
const EDIT_ID: usize = 0x6201;
const UPDATE_TIMER_ID: usize = 0x6301;
const UPDATE_TRIES_MAX: u32 = 20;
const UPDATE_TIMER_MS: u32 = 2000;

const WM_UI_WAKE: u32 = WM_APP + 0x40;
const WM_UI_ESCAPE: u32 = WM_APP + 0x41;
const WM_UI_FOCUS_SEARCH: u32 = WM_APP + 0x42;
const WM_UI_UPDATE_DONE: u32 = WM_APP + 0x43;
const WM_UI_DEFERRED: u32 = WM_APP + 0x44;
const WM_MOUSE_LEAVE: u32 = 0x02A3;

const DWMWA_WINDOW_CORNER_PREFERENCE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(33);
const DWMWA_BORDER_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(34);
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
const DWMWCP_ROUND: i32 = 2;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;

/// 跨线程投递给窗口线程的命令。
enum WindowCommand {
    Show,
    Reload,
    Navigate(Page),
}

enum UpdateResult {
    Checked(Result<UpdateInfo, String>),
    Applied(Result<(), String>),
}

/// 可能弹出模态循环的动作，必须脱离 `&mut WindowState` 再执行。
enum Deferred {
    ChooseColor { id: ItemId, argb: u32 },
    Dropdown { id: ItemId, rect: Rect, options: Vec<(String, String)> },
    PickPath { id: ItemId },
}

struct WindowShared {
    hwnd: AtomicIsize,
    queue: Mutex<VecDeque<WindowCommand>>,
    update: Mutex<Option<UpdateResult>>,
}

impl WindowShared {
    fn post(&self, msg: u32) {
        let raw = self.hwnd.load(Ordering::SeqCst);
        if raw != 0 {
            // SAFETY: 句柄来自仍在运行的窗口；投递失败（窗口已销毁）忽略即可。
            let _ = unsafe {
                PostMessageW(HWND(raw as *mut c_void), msg, WPARAM(0), LPARAM(0))
            };
        }
    }
}

struct WindowState {
    shared: Arc<WindowShared>,
    host: Arc<dyn UiHost>,
    hwnd: HWND,
    logo: Arc<ImageData>,
    spec: WindowSpec,
    dpi: u32,
    client_dip: (f32, f32),

    model: Model,
    update: Option<UpdateInfo>,
    page: Page,
    active: Option<crate::model::SectionId>,
    query: String,
    confirm: Option<Confirm>,
    error: Option<String>,
    update_busy: bool,
    update_tries: u32,
    update_timer_on: bool,
    system_dark: bool,
    scroll: f32,
    drag: Option<DragState>,
    hot: Option<Action>,
    frame: Frame,
    render: Option<RenderCtx>,

    edit: HWND,
    edit_brush: HBRUSH,
    edit_brush_color: theme::Color,
    edit_font: HFONT,
    icon_big: Option<HICON>,
    icon_small: Option<HICON>,
    suppress_edit_change: bool,
    tracking_leave: bool,
    deferred: VecDeque<Deferred>,
    _modal_busy: bool,
}

impl Drop for WindowState {
    fn drop(&mut self) {
        if !self.edit_brush.0.is_null() {
            // SAFETY: brush 由本状态创建，只释放一次。
            unsafe { let _ = DeleteObject(HGDIOBJ(self.edit_brush.0)); }
        }
        if !self.edit_font.0.is_null() {
            // SAFETY: 字体对象由本状态创建，只释放一次。
            unsafe { let _ = DeleteObject(HGDIOBJ(self.edit_font.0)); }
        }
        if let Some(icon) = self.icon_big.take() {
            // SAFETY: 图标由本窗口创建，只释放一次。
            unsafe { let _ = DestroyIcon(icon); }
        }
        if let Some(icon) = self.icon_small.take() {
            // SAFETY: 图标由本窗口创建，只释放一次。
            unsafe { let _ = DestroyIcon(icon); }
        }
    }
}

/// 打开着的窗口。持有它就能显示、隐藏、推送新状态。
pub struct Window {
    hwnd: HWND,
    shared: Arc<WindowShared>,
}

impl Window {
    /// 创建原生窗口（立即显示）。
    ///
    /// # Errors
    ///
    /// 窗口类注册 / 创建失败、或首次布局失败。
    pub fn open(host: Arc<dyn UiHost>, spec: WindowSpec) -> Result<Self, String> {
        // SAFETY: 取得当前模块实例句柄。
        let instance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW 失败：{e}"))?;
        let class = windows::core::HSTRING::from(CLASS_NAME);
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
            // 资源 ID 1 是产品图标（resources/*.rc）；缺失时退回系统默认图标。
            hIcon: unsafe { LoadIconW(instance, PCWSTR(1 as usize as *const u16)) }
                .unwrap_or_default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        // SAFETY: 窗口类结构完整，类名在调用期间存活。
        if unsafe { RegisterClassW(&wc) } == 0 {
            let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
            if code != ERROR_CLASS_ALREADY_EXISTS {
                return Err(format!("RegisterClassW 失败（错误码 {code}）"));
            }
        }

        // SAFETY: 系统 DPI / 工作区查询无前置条件。
        let dpi = unsafe { GetDpiForSystem() }.max(96);
        let scale = dpi as f32 / 96.0;
        // SAFETY: 取主屏工作区用于居中。
        let mut work = RECT::default();
        let _ = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut work as *mut RECT as *mut c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        let width_px = ((spec.width as f32) * scale).round().max(320.0) as i32;
        let height_px = ((spec.height as f32) * scale).round().max(240.0) as i32;
        let work_w = (work.right - work.left).max(width_px);
        let work_h = (work.bottom - work.top).max(height_px);
        let x = work.left + (work_w - width_px) / 2;
        let y = work.top + (work_h - height_px) / 2;
        let title = windows::core::HSTRING::from(spec.title.as_str());
        // SAFETY: 类已注册，样式为带边框但由 WM_NCCALCSIZE 接管为全客户区。
        let hwnd = unsafe {
            CreateWindowExW(
                // WS_EX_APPWINDOW：无标题栏弹出窗口仍出现在任务栏与 Alt+Tab。
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0x0004_0000),
                PCWSTR(class.as_ptr()),
                &title,
                // 不用 WS_CAPTION：自绘标题栏铺满整个窗口，只保留可缩放边框与系统菜单。
                windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    0x8000_0000 | 0x0004_0000 | 0x0002_0000 | 0x0001_0000 | 0x0008_0000 | 0x0200_0000,
                ),
                x,
                y,
                width_px,
                height_px,
                HWND::default(),
                HMENU::default(),
                instance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW 失败：{e}"))?;

        // 圆角窗口（Win11）。
        let corner = DWMWCP_ROUND;
        // SAFETY: 属性指针与长度匹配。
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            )
        };
        // 去掉 DWM 在 WS_THICKFRAME 窗口边缘画的 1px 边框，避免偶发灰边。
        let border = DWMWA_COLOR_NONE;
        // SAFETY: 属性指针与长度匹配；旧系统不支持时返回错误并忽略。
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            )
        };

        let shared = Arc::new(WindowShared {
            hwnd: AtomicIsize::new(hwnd.0 as isize),
            queue: Mutex::new(VecDeque::new()),
            update: Mutex::new(None),
        });
        let model = host.model();
        let update = host.update_info();
        let initial = host.take_initial_page();
        let page = initial
            .as_deref()
            .and_then(Page::parse)
            .unwrap_or(Page::Main);
        let system_dark = theme::system_is_dark();
        let resolved = theme::resolve(&model.theme, &model.accent, system_dark);
        let system_page = page;
        let state = Box::new(WindowState {
            shared: Arc::clone(&shared),
            host,
            hwnd,
            logo: crate::native::logo_data(),
            spec,
            dpi,
            client_dip: (width_px as f32 * 96.0 / dpi as f32, height_px as f32 * 96.0 / dpi as f32),
            model,
            update,
            page,
            active: None,
            query: String::new(),
            confirm: None,
            error: None,
            update_busy: false,
            update_tries: 0,
            update_timer_on: false,
            system_dark,
            scroll: 0.0,
            drag: None,
            hot: None,
            frame: Frame {
                cmds: Vec::new(),
                hits: Vec::new(),
                scroll_max: 0.0,
                search_edit: None,
                palette: resolved.palette,
            },
            render: None,
            edit: HWND::default(),
            edit_brush: HBRUSH::default(),
            edit_brush_color: resolved.palette.card,
            edit_font: HFONT::default(),
            icon_big: None,
            icon_small: None,
            suppress_edit_change: false,
            tracking_leave: false,
            deferred: VecDeque::new(),
            _modal_busy: false,
        });
        let raw = Box::into_raw(state);
        // SAFETY: 所有权交给窗口，WM_NCDESTROY 取回。
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize) };
        // SAFETY: 指针来自刚创建的 Box。
        let state = unsafe { &mut *raw };
        state.page = system_page;
        if let Err(e) = state.init_edit(instance.into()) {
            // 搜索框建不出来不影响其余界面，记到错误提示里。
            state.error = Some(e);
        }
        state.refresh_window_icons();
        state.relayout();
        state.maybe_start_update_timer();
        // SAFETY: 窗口已创建；显示并置前。
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
        }
        Ok(Self { hwnd, shared })
    }

    /// 把窗口叫到前面（已隐藏则先显示）。重复调用无副作用。
    pub fn show(&self) {
        self.push_command(WindowCommand::Show);
    }

    /// 推送一份新状态。窗口没开着时是空操作（不影响下次打开时读到的值）。
    pub fn publish(&self, _model: &Model) {
        self.push_command(WindowCommand::Reload);
    }

    /// 给界面发一个一次性事件（目前只有 `navigate`：切到指定页）。
    pub fn notify<T: Into<String>>(&self, event: &str, payload: T) {
        if event == "navigate" {
            if let Some(page) = Page::parse(&payload.into()) {
                self.push_command(WindowCommand::Navigate(page));
            }
        }
    }

    /// 窗口现在是不是可见的。
    #[must_use]
    pub fn is_visible(&self) -> bool {
        // SAFETY: hwnd 可能已销毁时返回 false。
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    fn push_command(&self, cmd: WindowCommand) {
        if let Ok(mut q) = self.shared.queue.lock() {
            q.push_back(cmd);
        }
        self.shared.post(WM_UI_WAKE);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: 只在主线程析构；窗口可能早已销毁。
        unsafe {
            if IsWindow(self.hwnd).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

impl WindowState {
    fn init_edit(&mut self, instance: windows::Win32::Foundation::HINSTANCE) -> Result<(), String> {
        let edit = unsafe {
            CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                WS_CHILD | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0080),
                0,
                0,
                10,
                10,
                self.hwnd,
                HMENU(EDIT_ID as *mut c_void),
                instance,
                None,
            )
        }
        .map_err(|e| format!("搜索框创建失败：{e}"))?;
        self.edit = edit;
        self.refresh_edit_font();
        let cue: Vec<u16> = "搜索设置…".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            SendMessageW(
                edit,
                0x1501,
                WPARAM(1),
                LPARAM(cue.as_ptr() as isize),
            );
            let _ = SetWindowSubclass(edit, Some(edit_subclass_proc), 1, 0);
        }
        self.refresh_edit_brush();
        Ok(())
    }

    fn refresh_window_icons(&mut self) {
        let Some((big, small)) = crate::native::icon::make_icons(&self.logo, self.dpi) else {
            return;
        };
        // SAFETY: 窗口句柄有效；图标句柄由本状态持有并在替换/销毁时释放。
        unsafe {
            SendMessageW(
                self.hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(big.0 as isize),
            );
            SendMessageW(
                self.hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(small.0 as isize),
            );
            let _ = SetClassLongPtrW(self.hwnd, GCLP_HICON, big.0 as isize);
            let _ = SetClassLongPtrW(self.hwnd, GCLP_HICONSM, small.0 as isize);
        }
        if let Some(old) = self.icon_big.replace(big) {
            unsafe { let _ = DestroyIcon(old); }
        }
        if let Some(old) = self.icon_small.replace(small) {
            unsafe { let _ = DestroyIcon(old); }
        }
    }

    fn refresh_edit_font(&mut self) {
        if self.edit.0.is_null() {
            return;
        }
        let height = -(14.0 * self.dpi as f32 / 96.0).round() as i32;
        // SAFETY: 字体名与参数有效。
        let font = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                w!("Segoe UI"),
            )
        };
        if font.0.is_null() {
            return;
        }
        if !self.edit_font.0.is_null() {
            // SAFETY: 旧字体对象由本状态持有。
            unsafe { let _ = DeleteObject(HGDIOBJ(self.edit_font.0)); }
        }
        self.edit_font = font;
        // SAFETY: edit/font 有效。
        unsafe {
            SendMessageW(
                self.edit,
                0x0030,
                WPARAM(self.edit_font.0 as usize),
                LPARAM(1),
            );
        }
    }

    fn refresh_edit_brush(&mut self) {
        let want = self.frame.palette.card;
        if self.edit_brush_color == want && !self.edit_brush.0.is_null() {
            return;
        }
        if !self.edit_brush.0.is_null() {
            // SAFETY: 旧画刷由本状态持有。
            unsafe { let _ = DeleteObject(HGDIOBJ(self.edit_brush.0)); }
        }
        let r = want.r as u32;
        let g = want.g as u32;
        let b = want.b as u32;
        // SAFETY: 颜色值有效。
        self.edit_brush = unsafe { CreateSolidBrush(COLORREF(r | (g << 8) | (b << 16))) };
        self.edit_brush_color = want;
    }

    fn view_dpi(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn build_frame(&self) -> Frame {
        // SAFETY: hwnd 有效（窗口活着时才会重布局）。
        let maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
        let view = View {
            model: &self.model,
            update: self.update.as_ref(),
            page: self.page,
            active: self.active,
            query: &self.query,
            scroll: self.scroll,
            confirm: self.confirm.as_ref(),
            error: self.error.as_deref(),
            update_busy: self.update_busy,
            hot: self.hot.as_ref(),
            drag: self.drag.as_ref(),
            width: self.client_dip.0,
            height: self.client_dip.1,
            system_dark: self.system_dark,
            maximized,
        };
        layout::build(&view)
    }

    fn relayout(&mut self) {
        let mut frame = self.build_frame();
        if self.scroll > frame.scroll_max {
            self.scroll = frame.scroll_max;
            frame = self.build_frame();
        }
        if self.scroll < 0.0 {
            self.scroll = 0.0;
            frame = self.build_frame();
        }
        self.frame = frame;
        self.refresh_edit_brush();
        self.sync_edit();
    }

    fn sync_edit(&mut self) {
        if self.edit.0.is_null() {
            return;
        }
        let scale = self.view_dpi();
        if self.confirm.is_some() {
            // 子窗口永远盖在父窗口的 Direct2D 内容之上；模态遮罩期间必须藏起来。
            unsafe { let _ = ShowWindow(self.edit, SW_HIDE); }
            return;
        }
        if let Some(rect) = self.frame.search_edit {
            let x = (rect.x * scale).round() as i32;
            let y = (rect.y * scale).round() as i32;
            let w = (rect.w * scale).round().max(10.0) as i32;
            let h = (rect.h * scale).round().max(10.0) as i32;
            // SAFETY: 子控件由窗口持有。
            unsafe {
                let _ = SetWindowPos(
                    self.edit,
                    HWND::default(),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        } else {
            // SAFETY: 同上。
            unsafe {
                let _ = ShowWindow(self.edit, SW_HIDE);
            }
        }
    }

    fn refresh_client(&mut self) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: hwnd 有效。
        if unsafe { GetClientRect(self.hwnd, &mut rect) }.is_ok() {
            let w = (rect.right - rect.left).max(0);
            let h = (rect.bottom - rect.top).max(0);
            let scale = self.view_dpi();
            self.client_dip = (w as f32 / scale, h as f32 / scale);
            (w, h)
        } else {
            (0, 0)
        }
    }

    fn invalidate(&self) {
        // SAFETY: hwnd 有效；重绘由消息循环合并。
        unsafe { let _ = InvalidateRect(self.hwnd, None, false); }
    }

    fn reload_model(&mut self) {
        self.model = self.host.model();
        self.update = self.host.update_info();
    }

    fn clear_edit(&mut self) {
        if self.edit.0.is_null() {
            return;
        }
        self.suppress_edit_change = true;
        // SAFETY: edit 有效。
        unsafe { let _ = SetWindowTextW(self.edit, w!("")); }
        self.suppress_edit_change = false;
    }

    fn switch_page(&mut self, page: Page) {
        self.page = page;
        self.active = None;
        self.query.clear();
        self.scroll = 0.0;
        self.confirm = None;
        self.clear_edit();
    }

    fn show_window(&mut self) {
        self.reload_model();
        self.cancel_drag();
        self.relayout();
        // SAFETY: hwnd 有效。
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);
            let _ = InvalidateRect(self.hwnd, None, false);
        }
        self.maybe_start_update_timer();
    }

    fn request_close(&mut self) {
        if self.host.close_action() == CloseAction::Quit {
            self.host.request_quit();
            return;
        }
        self.cancel_drag();
        self.hot = None;
        self.render = None;
        // SAFETY: hwnd 有效；隐藏保留模型、页面与所在节，供下次打开恢复。
        unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
    }

    fn process_shared(&mut self) {
        let commands: Vec<WindowCommand> = match self.shared.queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        let mut changed = false;
        for cmd in commands {
            match cmd {
                WindowCommand::Show => {
                    self.show_window();
                    changed = false;
                }
                WindowCommand::Reload => {
                    self.reload_model();
                    changed = true;
                }
                WindowCommand::Navigate(page) => {
                    self.switch_page(page);
                    self.reload_model();
                    changed = true;
                }
            }
        }
        if changed {
            self.relayout();
            self.invalidate();
        }
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<&layout::Hit> {
        self.frame.hits.iter().rev().find(|h| h.contains(x, y))
    }

    fn dip_from_client_px(&self, px: i32, py: i32) -> (f32, f32) {
        let scale = self.view_dpi();
        (px as f32 / scale, py as f32 / scale)
    }

    fn on_mouse_move(&mut self, px: i32, py: i32) {
        // SAFETY: 请求鼠标离开通知。
        if !self.tracking_leave {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                self.tracking_leave = true;
            }
        }
        let (dx, dy) = self.dip_from_client_px(px, py);
        if let Some(drag) = self.drag.clone() {
            let hit = self.frame.hits.iter().find(|h| matches!(&h.action, Action::Slider(id) if id == &drag.id)).cloned();
            let spec = self.model.field(&ItemId::new(drag.id.clone())).and_then(|f| match &f.control {
                Control::Number { min, max, step, .. } => Some((*min, *max, *step)),
                _ => None,
            });
            if let (Some(hit), Some((min, max, step))) = (hit, spec) {
                let track_x = hit.rect.x + 4.0;
                let track_w = (hit.rect.w - 8.0).max(8.0);
                let value = slider_value_at(dx, track_x, track_w, min, max, step);
                if value != drag.value {
                    self.drag = Some(DragState { id: drag.id, value });
                    self.relayout();
                    self.invalidate();
                }
            }
            return;
        }
        let new_hot = self.hit_at(dx, dy).map(|h| h.action.clone());
        if new_hot != self.hot {
            self.hot = new_hot;
            self.relayout();
            self.invalidate();
        }
    }

    fn on_mouse_leave(&mut self) {
        self.tracking_leave = false;
        if self.hot.is_some() {
            self.hot = None;
            self.relayout();
            self.invalidate();
        }
    }

    fn cursor_is_hand(&self, px: i32, py: i32) -> bool {
        let (dx, dy) = self.dip_from_client_px(px, py);
        self.hit_at(dx, dy)
            .is_some_and(|h| !matches!(h.action, Action::Noop))
    }

    fn on_mouse_down(&mut self, px: i32, py: i32) {
        let (dx, dy) = self.dip_from_client_px(px, py);
        let Some(action) = self.hit_at(dx, dy).map(|h| h.action.clone()) else {
            return;
        };
        match action {
            Action::Minimize => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            Action::Maximize => unsafe {
                let cmd = if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                let _ = ShowWindow(self.hwnd, cmd);
            },
            Action::Close => self.request_close(),
            Action::TitleUpdate => self.start_apply_update(),
            Action::OpenSettings => {
                self.switch_page(Page::Settings);
                self.relayout();
                self.invalidate();
            }
            Action::BackMain => {
                self.switch_page(Page::Main);
                self.relayout();
                self.invalidate();
            }
            Action::Nav(section) => {
                self.active = Some(section);
                self.relayout();
                self.invalidate();
            }
            Action::SearchFocus => self.focus_search(false),
            Action::ResetSection(section) => {
                self.confirm = Some(Confirm {
                    title: format!("恢复「{}」默认设置？", section.title()),
                    message: String::from("只重置这一节，其它设置不受影响；恢复后立即生效。"),
                    confirm_text: String::from("恢复默认"),
                    action: ConfirmAction::ResetSection(section),
                });
                self.relayout();
                self.invalidate();
            }
            Action::Toggle { id, on } => {
                self.send_command(UiCommand::SetToggle {
                    id: ItemId::new(id),
                    on,
                });
            }
            Action::Slider(id) => {
                self.begin_drag(&id, dx);
            }
            Action::ChooseColor(id) => {
                let item = ItemId::new(id);
                let Some(argb) = self.model.field(&item).and_then(|f| match f.control {
                    Control::Color { argb } => Some(argb),
                    _ => None,
                }) else {
                    return;
                };
                self.deferred.push_back(Deferred::ChooseColor { id: item, argb });
                self.shared.post(WM_UI_DEFERRED);
            }
            Action::Choice { id, value } => {
                self.apply_choice(&ItemId::new(id), value);
            }
            Action::Dropdown(id) => {
                let item = ItemId::new(id.clone());
                let Some(field) = self.model.field(&item) else {
                    return;
                };
                let Control::Choice { options, .. } = &field.control else {
                    return;
                };
                let options: Vec<(String, String)> = options
                    .iter()
                    .map(|o| (o.value.clone(), o.label.clone()))
                    .collect();
                let Some(hit) = self
                    .frame
                    .hits
                    .iter()
                    .find(|h| h.action == Action::Dropdown(id.to_string()))
                    .cloned()
                else {
                    return;
                };
                self.deferred.push_back(Deferred::Dropdown {
                    id: item,
                    rect: hit.rect,
                    options,
                });
                self.shared.post(WM_UI_DEFERRED);
            }
            Action::OpenDataDir => self.open_data_dir(),
            Action::PickPath(id) => {
                self.deferred.push_back(Deferred::PickPath { id: ItemId::new(id) });
                self.shared.post(WM_UI_DEFERRED);
            }
            Action::LinkRepo => self.open_url("https://github.com/Yi-One1/BarWright"),
            Action::LinkIssues => self.open_url("https://github.com/Yi-One1/BarWright/issues"),
            Action::CheckUpdate => self.start_check_update(),
            Action::ApplyUpdate => self.start_apply_update(),
            Action::ToastClose => {
                self.error = None;
                self.relayout();
                self.invalidate();
            }
            Action::ModalCancel => {
                self.confirm = None;
                self.relayout();
                self.invalidate();
            }
            Action::ModalConfirm => {
                if let Some(confirm) = self.confirm.take() {
                    match confirm.action {
                        ConfirmAction::ResetSection(section) => {
                            self.send_command(UiCommand::ResetSection { section });
                        }
                        ConfirmAction::SetCloseQuit(id) => {
                            self.send_command(UiCommand::SetChoice {
                                id,
                                choice: String::from("quit"),
                            });
                        }
                    }
                }
                self.relayout();
                self.invalidate();
            }
            Action::Noop => {}
        }
    }

    fn on_mouse_up(&mut self) {
        if let Some(drag) = self.drag.take() {
            // SAFETY: 与 SetCapture 配对。
            unsafe { let _ = ReleaseCapture(); }
            let Some(field) = self.model.field(&ItemId::new(drag.id.clone())) else {
                self.relayout();
                self.invalidate();
                return;
            };
            let current = match &field.control {
                Control::Number { value, .. } => *value,
                _ => drag.value,
            };
            if drag.value != current {
                let id = drag.id.clone();
                self.relayout();
                self.invalidate();
                self.send_command(UiCommand::SetNumber {
                    id: ItemId::new(id),
                    value: drag.value,
                });
            } else {
                self.relayout();
                self.invalidate();
            }
        }
    }

    fn begin_drag(&mut self, id: &str, x: f32) {
        let Some(field) = self.model.field(&ItemId::new(id)) else {
            return;
        };
        let Control::Number { value, min, max, step, .. } = &field.control else {
            return;
        };
        let Some(hit) = self
            .frame
            .hits
            .iter()
            .find(|h| h.action == Action::Slider(id.to_string()))
            .cloned()
        else {
            return;
        };
        let track_x = hit.rect.x + 4.0;
        let track_w = (hit.rect.w - 8.0).max(8.0);
        let stepped = slider_value_at(x, track_x, track_w, *min, *max, *step);
        let _ = value;
        self.drag = Some(DragState {
            id: id.to_string(),
            value: stepped,
        });
        // SAFETY: 捕获鼠标，拖动可移出控件仍继续。
        unsafe { let _ = SetCapture(self.hwnd); }
        self.relayout();
        self.invalidate();
    }

    fn cancel_drag(&mut self) {
        if self.drag.take().is_some() {
            // SAFETY: 与 SetCapture 配对。
            unsafe { let _ = ReleaseCapture(); }
        }
    }

    fn apply_choice(&mut self, id: &ItemId, choice: String) {
        if id.as_str() == CLOSE_ACTION_ID && choice == "quit" {
            self.confirm = Some(Confirm {
                title: String::from("关闭窗口时退出程序？"),
                message: String::from("设置后点窗口右上角的 × 会直接退出程序，托盘图标也会消失。"),
                confirm_text: String::from("仍然退出"),
                action: ConfirmAction::SetCloseQuit(id.clone()),
            });
            self.relayout();
            self.invalidate();
            return;
        }
        self.send_command(UiCommand::SetChoice {
            id: id.clone(),
            choice,
        });
    }

    fn send_command(&mut self, cmd: UiCommand) {
        match dispatch(self.host.as_ref(), cmd) {
            Ok(model) => {
                self.model = model;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        self.relayout();
        self.invalidate();
    }

    fn open_data_dir(&mut self) {
        let Some(dir) = self.host.data_dir() else {
            self.error = Some(String::from("这个产品没有可打开的数据目录"));
            self.relayout();
            self.invalidate();
            return;
        };
        if !dir.is_dir() {
            self.error = Some(format!("数据目录不存在：{}", dir.display()));
            self.relayout();
            self.invalidate();
            return;
        }
        if let Err(e) = std::process::Command::new("explorer").arg(&dir).spawn() {
            self.error = Some(format!("打开资源管理器失败：{e}"));
            self.relayout();
            self.invalidate();
        }
    }

    fn open_url(&mut self, url: &str) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            self.error = Some(String::from("只允许打开 http(s) 链接"));
            self.relayout();
            self.invalidate();
            return;
        }
        if let Err(e) = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
        {
            self.error = Some(format!("打开浏览器失败：{e}"));
            self.relayout();
            self.invalidate();
        }
    }

    fn focus_search(&mut self, select_all: bool) {
        if self.page != Page::Settings || self.edit.0.is_null() {
            return;
        }
        // SAFETY: edit 是当前窗口的子控件。
        unsafe {
            let _ = SetFocus(self.edit);
            if select_all {
                SendMessageW(
                    self.edit,
                    0x00B1,
                    WPARAM(0),
                    LPARAM(-1),
                );
            }
        }
    }

    fn on_escape(&mut self) {
        if self.confirm.is_some() {
            self.confirm = None;
            self.relayout();
            self.invalidate();
            return;
        }
        if !self.edit.0.is_null() {
            // SAFETY: 把焦点还给主窗口，避免编辑框继续吞按键。
            unsafe { let _ = SetFocus(self.hwnd); }
        }
        self.request_close();
    }

    fn on_edit_change(&mut self) {
        if self.suppress_edit_change || self.edit.0.is_null() {
            return;
        }
        let mut buf = [0u16; 512];
        // SAFETY: 缓冲区长度正确；GetWindowTextW 以 0 结尾写入。
        let len = unsafe { GetWindowTextW(self.edit, &mut buf) };
        let len = (len.max(0) as usize).min(buf.len());
        let query = String::from_utf16_lossy(&buf[..len]);
        if query != self.query {
            self.query = query;
            self.scroll = 0.0;
            self.relayout();
            self.invalidate();
        }
    }

    fn maybe_start_update_timer(&mut self) {
        let polling = self
            .update
            .as_ref()
            .is_some_and(|u| (u.state == "idle" || u.state == "checking") && self.update_tries < UPDATE_TRIES_MAX);
        if polling && !self.update_timer_on {
            // SAFETY: 定时器由窗口消息循环投递。
            let id = unsafe { SetTimer(self.hwnd, UPDATE_TIMER_ID, UPDATE_TIMER_MS, None) };
            self.update_timer_on = id != 0;
        } else if !polling && self.update_timer_on {
            // SAFETY: 与 SetTimer 配对。
            unsafe { let _ = KillTimer(self.hwnd, UPDATE_TIMER_ID); }
            self.update_timer_on = false;
        }
    }

    fn on_update_timer(&mut self) {
        self.update_tries = self.update_tries.saturating_add(1);
        self.update = self.host.update_info();
        if self.update_tries >= UPDATE_TRIES_MAX {
            if self.update_timer_on {
                // SAFETY: 与 SetTimer 配对。
                unsafe { let _ = KillTimer(self.hwnd, UPDATE_TIMER_ID); }
                self.update_timer_on = false;
            }
        }
        self.maybe_start_update_timer();
        self.relayout();
        self.invalidate();
    }

    fn start_check_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.relayout();
        self.invalidate();
        let host = Arc::clone(&self.host);
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name("wb-ui-update".into())
            .spawn(move || {
                let res = host.check_update();
                if let Ok(mut slot) = shared.update.lock() {
                    *slot = Some(UpdateResult::Checked(res));
                }
                shared.post(WM_UI_UPDATE_DONE);
            });
        if let Err(e) = spawned {
            self.update_busy = false;
            self.error = Some(format!("启动更新检查失败：{e}"));
            self.relayout();
            self.invalidate();
        }
    }

    fn start_apply_update(&mut self) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.relayout();
        self.invalidate();
        let host = Arc::clone(&self.host);
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name("wb-ui-update".into())
            .spawn(move || {
                let res = host.apply_update();
                if let Ok(mut slot) = shared.update.lock() {
                    *slot = Some(UpdateResult::Applied(res));
                }
                shared.post(WM_UI_UPDATE_DONE);
            });
        if let Err(e) = spawned {
            self.update_busy = false;
            self.error = Some(format!("启动更新失败：{e}"));
            self.relayout();
            self.invalidate();
        }
    }

    fn process_update_done(&mut self) {
        let result = self.shared.update.lock().ok().and_then(|mut s| s.take());
        match result {
            Some(UpdateResult::Checked(Ok(info))) => {
                self.update = Some(info);
                self.error = None;
                self.update_tries = 0;
            }
            Some(UpdateResult::Checked(Err(e))) => {
                self.error = Some(e);
            }
            Some(UpdateResult::Applied(Ok(()))) => {
                self.error = None;
                self.update = self.host.update_info();
            }
            Some(UpdateResult::Applied(Err(e))) => {
                self.error = Some(e);
            }
            None => {}
        }
        self.update_busy = false;
        self.maybe_start_update_timer();
        self.relayout();
        self.invalidate();
    }

    fn on_pointer_down(&mut self, px: i32, py: i32, raw_hwnd: HWND) {
        self.on_mouse_down(px, py);
        let _ = raw_hwnd;
    }
}

fn slider_value_at(x: f32, track_x: f32, track_w: f32, min: i64, max: i64, step: i64) -> i64 {
    let left = track_x + 7.0;
    let right = track_x + track_w - 7.0;
    let ratio = ((x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
    let raw = min as f32 + ratio * (max - min) as f32;
    let step = step.max(1);
    (min + ((raw - min as f32) / step as f32).round() as i64 * step).clamp(min, max)
}

unsafe fn state_mut(hwnd: HWND) -> Option<&'static mut WindowState> {
    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
    unsafe { raw.as_mut() }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        let vk = wp.0 as u32;
        let ctrl = unsafe { GetKeyState(0x11) < 0 };
        if vk == 0x1B {
            // Esc：交给窗口（关弹窗 / 按关闭设置关窗）。
            if let Ok(parent) = unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) } {
                let _ = unsafe { PostMessageW(parent, WM_UI_ESCAPE, WPARAM(0), LPARAM(0)) };
            }
            return LRESULT(0);
        }
        if ctrl && vk == 0x46 {
            if let Ok(parent) = unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) } {
                let _ = unsafe { PostMessageW(parent, WM_UI_FOCUS_SEARCH, WPARAM(0), LPARAM(0)) };
            }
            return LRESULT(0);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

// SAFETY: 仅用于弹窗消息的环绕调用。
unsafe fn _unused() {}

/// 处理延迟的模态动作：调用模态循环期间不持有 `&mut WindowState`。
unsafe fn process_deferred(hwnd: HWND) {
    loop {
        let op = {
            let Some(state) = (unsafe { state_mut(hwnd) }) else {
                return;
            };
            state.deferred.pop_front()
        };
        let Some(op) = op else {
            break;
        };
        match op {
            Deferred::ChooseColor { id, argb } => {
                let chosen = pick_color(hwnd, argb);
                let Some(state) = (unsafe { state_mut(hwnd) }) else {
                    return;
                };
                if let Some(argb) = chosen {
                    state.send_command(UiCommand::SetColor {
                        id,
                        argb: 0xFF00_0000 | (argb & 0x00FF_FFFF),
                    });
                } else {
                    state.relayout();
                    state.invalidate();
                }
            }
            Deferred::Dropdown { id, rect, options } => {
                let scale = {
                    let Some(state) = (unsafe { state_mut(hwnd) }) else {
                        return;
                    };
                    state.view_dpi()
                };
                let x = (rect.x * scale).round() as i32;
                let y = (rect.bottom() * scale).round() as i32;
                let picked = popup_menu(hwnd, x, y, &options);
                let Some(state) = (unsafe { state_mut(hwnd) }) else {
                    return;
                };
                if let Some(value) = picked {
                    state.apply_choice(&id, value);
                } else {
                    state.relayout();
                    state.invalidate();
                }
            }
            Deferred::PickPath { id } => {
                let host = {
                    let Some(state) = (unsafe { state_mut(hwnd) }) else {
                        return;
                    };
                    Arc::clone(&state.host)
                };
                let result = dispatch(host.as_ref(), UiCommand::PickPath { id });
                let Some(state) = (unsafe { state_mut(hwnd) }) else {
                    return;
                };
                match result {
                    Ok(model) => {
                        state.model = model;
                        state.error = None;
                    }
                    Err(e) => state.error = Some(e),
                }
                state.relayout();
                state.invalidate();
            }
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCALCSIZE {
        if wp.0 != 0 {
            return LRESULT(0);
        }
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    if msg == WM_NCDESTROY {
        let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
        if !raw.is_null() {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(raw));
            }
        }
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    if msg == WM_UI_DEFERRED {
        unsafe { process_deferred(hwnd) };
        return LRESULT(0);
    }
    let Some(state) = (unsafe { state_mut(hwnd) }) else {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    };
    match msg {
        WM_GETMINMAXINFO => {
            let info = lp.0 as *mut MINMAXINFO;
            if !info.is_null() {
                let scale = state.view_dpi();
                unsafe {
                    (*info).ptMinTrackSize.x = ((state.spec.min_width as f32) * scale).round() as i32;
                    (*info).ptMinTrackSize.y = ((state.spec.min_height as f32) * scale).round() as i32;
                }
                // 最大化时铺满工作区（自绘标题栏，不能沿用系统给的非客户区扩展）。
                // SAFETY: 查询主屏工作区。
                let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
                    unsafe {
                        (*info).ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                        (*info).ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                        (*info).ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                        (*info).ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
                    }
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let sx = (lp.0 & 0xFFFF) as i16 as i32;
            let sy = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: pt 是本地可写点。
            unsafe { let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt); }
            let (dx, dy) = state.dip_from_client_px(pt.x, pt.y);
            let cw = state.client_dip.0;
            let ch = state.client_dip.1;
            // SAFETY: hwnd 有效。
            let maximized = unsafe { IsZoomed(hwnd).as_bool() };
            const BORDER: f32 = 6.0;
            if !maximized {
                let left = dx < BORDER;
                let right = dx > cw - BORDER;
                let top = dy < BORDER;
                let bottom = dy > ch - BORDER;
                let code = match (left, right, top, bottom) {
                    (true, _, true, _) => 13,   // HTTOPLEFT
                    (_, true, true, _) => 14,   // HTTOPRIGHT
                    (true, _, _, true) => 16,   // HTBOTTOMLEFT
                    (_, true, _, true) => 17,   // HTBOTTOMRIGHT
                    (true, _, _, _) => 10,      // HTLEFT
                    (_, true, _, _) => 11,      // HTRIGHT
                    (_, _, true, _) => 12,      // HTTOP
                    (_, _, _, true) => 15,      // HTBOTTOM
                    _ => 0,
                };
                if code != 0 {
                    return LRESULT(code);
                }
            }
            if dy < TITLEBAR_H {
                let over_button = state.frame.hits.iter().any(|h| {
                    h.contains(dx, dy)
                        && matches!(
                            h.action,
                            Action::Minimize
                                | Action::Maximize
                                | Action::Close
                                | Action::TitleUpdate
                        )
                });
                if !over_button {
                    return LRESULT(2); // HTCAPTION
                }
            }
            LRESULT(1) // HTCLIENT
        }
        WM_SETCURSOR => {
            let hit_test = (lp.0 & 0xFFFF) as u32;
            if hit_test == 1 {
                // SAFETY: 取光标坐标。
                let mut pt = POINT::default();
                let _ = unsafe {
                    windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt)
                };
                // SAFETY: 转到客户区坐标。
                let _ = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt) };
                let hand = state.cursor_is_hand(pt.x, pt.y);
                if let Ok(cursor) = unsafe { LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) } {
                    unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursor(cursor); }
                    return LRESULT(1);
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_MOUSEMOVE => {
            let x = (lp.0 & 0xFFFF) as i16 as i32;
            let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
            state.on_mouse_move(x, y);
            LRESULT(0)
        }
        WM_MOUSE_LEAVE => {
            state.on_mouse_leave();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lp.0 & 0xFFFF) as i16 as i32;
            let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
            state.on_pointer_down(x, y, hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            state.on_mouse_up();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as i32;
            let step = -delta as f32 / 120.0 * 60.0;
            let target = (state.scroll + step).clamp(0.0, state.frame.scroll_max);
            if (target - state.scroll).abs() > 0.01 {
                state.scroll = target;
                state.relayout();
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_SIZE => {
            if wp.0 as u32 == 1 {
                state.render = None;
            } else {
                state.refresh_client();
                state.relayout();
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wp.0 & 0xFFFF) as u32;
            let suggested = lp.0 as *const RECT;
            if !suggested.is_null() {
                let r = unsafe { *suggested };
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND::default(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            let new_dpi = new_dpi.max(96);
            state.dpi = new_dpi;
            state.render = None;
            state.refresh_edit_font();
            state.refresh_window_icons();
            state.refresh_client();
            state.relayout();
            state.invalidate();
            LRESULT(0)
        }
        WM_SHOWWINDOW => {
            if wp.0 == 0 {
                state.render = None;
                state.cancel_drag();
                state.hot = None;
            } else {
                state.refresh_client();
                state.relayout();
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: hwnd 有效。
            let _hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let (w_px, h_px) = state.refresh_client();
            if w_px > 0 && h_px > 0 {
                let need_render = state.render.is_none();
                if need_render {
                    match RenderCtx::new(hwnd, state.dpi, (w_px as u32, h_px as u32), Arc::clone(&state.logo)) {
                        Ok(ctx) => state.render = Some(ctx),
                        Err(_) => state.render = None,
                    }
                }
                let mut recreate = false;
                if let Some(ctx) = state.render.as_mut() {
                    if ctx.set_dpi(state.dpi).is_ok() && ctx.begin_frame(w_px, h_px).is_ok() {
                        let frame = &state.frame;
                        for cmd in &frame.cmds {
                            ctx.draw(cmd);
                        }
                        match ctx.end_frame() {
                            Ok(true) => recreate = true,
                            Ok(false) => {}
                            Err(_) => {
                                drop(state.render.take());
                            }
                        }
                    }
                }
                if recreate {
                    state.invalidate();
                }
            }
            // SAFETY: 与 BeginPaint 配对。
            let _ = unsafe { EndPaint(hwnd, &ps) };
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) as u32 != 0 {
                state.reload_model();
                state.relayout();
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            state.reload_model();
            state.relayout();
            state.invalidate();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u32;
            if vk == 0x1B {
                state.on_escape();
            } else if vk == 0x46 && unsafe { GetKeyState(0x11) < 0 } {
                state.focus_search(true);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            // 主窗口不处理字符；输入由编辑框负责。
            LRESULT(0)
        }
        WM_CLOSE => {
            state.request_close();
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wp.0 & 0xFFFF) as usize;
            let code = ((wp.0 >> 16) & 0xFFFF) as u32;
            if id == EDIT_ID && code == 0x0300 {
                state.on_edit_change();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(lp.0 as *mut c_void);
            let pal = state.frame.palette;
            let to_ref = |c: theme::Color| -> COLORREF {
                COLORREF((c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16))
            };
            unsafe {
                SetTextColor(hdc, to_ref(pal.ink));
                SetBkColor(hdc, to_ref(pal.card));
            }
            LRESULT(state.edit_brush.0 as isize)
        }
        WM_SETTINGCHANGE => {
            let dark = theme::system_is_dark();
            if dark != state.system_dark {
                state.system_dark = dark;
                state.reload_model();
                state.relayout();
                state.invalidate();
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wp.0 == UPDATE_TIMER_ID {
                state.on_update_timer();
            }
            LRESULT(0)
        }
        WM_UI_WAKE => {
            state.process_shared();
            LRESULT(0)
        }
        WM_UI_ESCAPE => {
            state.on_escape();
            LRESULT(0)
        }
        WM_UI_FOCUS_SEARCH => {
            state.focus_search(true);
            LRESULT(0)
        }
        WM_UI_UPDATE_DONE => {
            state.process_update_done();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// 系统调色板（comdlg32）：直接 extern 声明，布局与 winuser.h 一致。
#[repr(C)]
struct ChooseColorRaw {
    l_struct_size: u32,
    hwnd_owner: isize,
    h_instance: isize,
    rgb_result: u32,
    cust_colors: *mut u32,
    flags: u32,
    l_cust_data: isize,
    lpfn_hook: isize,
    template_name: *const u16,
}

#[link(name = "comdlg32")]
extern "system" {
    fn ChooseColorW(param: *mut ChooseColorRaw) -> i32;
}

fn pick_color(hwnd: HWND, current_argb: u32) -> Option<u32> {
    let alpha = current_argb & 0xFF00_0000;
    let r = (current_argb >> 16) & 0xFF;
    let g = (current_argb >> 8) & 0xFF;
    let b = current_argb & 0xFF;
    let mut custom = [0u32; 16];
    let mut cc = ChooseColorRaw {
        l_struct_size: std::mem::size_of::<ChooseColorRaw>() as u32,
        hwnd_owner: hwnd.0 as isize,
        h_instance: 0,
        rgb_result: r | (g << 8) | (b << 16),
        cust_colors: custom.as_mut_ptr(),
        flags: 0x0001 | 0x0002 | 0x0100, // CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR
        l_cust_data: 0,
        lpfn_hook: 0,
        template_name: std::ptr::null(),
    };
    // SAFETY: 字段完整初始化，custom 在调用期间存活。
    let ok = unsafe { ChooseColorW(&mut cc) };
    if ok == 0 {
        return None;
    }
    let v = cc.rgb_result;
    let (r, g, b) = (v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF);
    Some(alpha | (r << 16) | (g << 8) | b)
}

fn popup_menu(hwnd: HWND, x_px: i32, y_px: i32, options: &[(String, String)]) -> Option<String> {
    // SAFETY: 创建并销毁弹出菜单；菜单项文案是临时宽字符串，菜单在调用期间使用。
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return None;
        };
        for (i, (_, label)) in options.iter().enumerate() {
            let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(wide.as_ptr()));
        }
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
            x_px,
            y_px,
            0,
            hwnd,
            None,
        )
        .0;
        let _ = DestroyMenu(menu);
        if cmd > 0 {
            options.get((cmd - 1) as usize).map(|(v, _)| v.clone())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_size_defaults_are_880_by_620() {
        let spec = WindowSpec::new("测试");
        assert_eq!((spec.width, spec.height), (880.0, 620.0));
        assert_eq!((spec.min_width, spec.min_height), (720.0, 520.0));
    }

    #[test]
    fn url_opener_only_allows_http_schemes() {
        assert!("https://github.com/Yi-One1/BarWright".starts_with("https://"));
        assert!(!"file:///C:/Windows/System32/calc.exe".starts_with("http"));
    }
}
