//! Tauri 窗口的装配与 IPC。
//!
//! # 为什么起在独立线程
//!
//! 两个产品的主线程都在跑自己的 Win32 消息循环（托盘回调、第二实例激活、
//! `TaskbarCreated`）。Tauri 的事件循环会独占一条线程，所以这里**新开一条**：
//! 托盘的既有行为一行都不用改，窗口出问题也拖不垮托盘。完整理由见
//! `docs/adr/0001-adopt-tauri-webview2.md`。
//!
//! # 关闭即销毁
//!
//! 点关闭 = **销毁窗口**，WebView2 的进程随之退出，常驻内存真正还回去
//! （参考 Barline 的设置窗口：关掉就释放 controller）。窗口线程与 Tauri
//! 事件循环常驻，下次打开时在原线程上按需重建——不重启进程、不重跑托盘初始化。
//!
//! 代价是每次打开多一次 WebView2 初始化（几百毫秒）；换来的是不开窗时
//! 不再养一组 `msedgewebview2.exe`。页面与所在节由 [`UiHost`] 记在内存里，
//! 重开时通过 `ui_take_initial_view` 喂回前端。
//!
//! # 前端只认十一个命令
//!
//! | 命令 | 用途 |
//! |---|---|
//! | `ui_model` | 取当前完整状态 |
//! | `ui_command` | 执行一条 [`crate::model::UiCommand`]，回新状态 |
//! | `ui_open_data_dir` | 用资源管理器打开数据目录 |
//! | `ui_open_url` | 用默认浏览器打开 http(s) 链接 |
//! | `ui_close` | 销毁窗口（进程与托盘保留） |
//! | `ui_request_close` | 按「关闭窗口时」的设置销毁窗口或退出（Esc 用） |
//! | `ui_take_initial_view` | 取走"这次打开落到哪一页、哪一节"（取走即清空） |
//! | `ui_note_view` | 前端报告当前页面与节，关窗后据此恢复 |
//! | `ui_update_info` | 取自动更新状态（没有更新器时为 `null`） |
//! | `ui_check_update` | 立刻检查一次更新 |
//! | `ui_apply_update` | 下载并安装（便携版则打开发布页） |

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::host::{dispatch, CloseAction, InitialView, UiHost, WindowSpec};
use crate::model::{Model, UiCommand, UpdateInfo};

/// 窗口标签。只有一个窗口，标签写成常量避免前后端各写一份字符串。
const LABEL: &str = "main";

/// 窗口图标。任务栏按钮用的是它（`WM_SETICON`），不是 exe 资源里的图标；
/// 不显式设置时，部分环境会退回 Tauri 自带图标，任务栏就与左上角 logo 不一致。
///
/// 用 1024px 的渐变 PNG 而不是 ICO：PNG 解码后由系统按需缩放，
/// 16/24/32px 都能拿到渐变，和 `resources/gen_barwright_ico.py` 是同一套颜色。
const ICON_PNG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../resources/barwright-icon.png"
));

/// 等窗口建好的上限。超过就认定窗口起不来，主线程不能无限等。
const READY_TIMEOUT: Duration = Duration::from_secs(30);

/// 交给 Tauri 托管的状态：就是装配点本身。
struct UiState {
    host: Arc<dyn UiHost>,
}

/// 一个矩形，单位统一是物理像素。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Rect {
    /// 两个矩形是否有交叠。用来判断还原的位置还在不在某块屏幕上。
    fn intersects(self, other: Self) -> bool {
        let self_right = self.x.saturating_add(self.width as i32);
        let other_right = other.x.saturating_add(other.width as i32);
        let self_bottom = self.y.saturating_add(self.height as i32);
        let other_bottom = other.y.saturating_add(other.height as i32);
        self.x < other_right
            && other.x < self_right
            && self.y < other_bottom
            && other.y < self_bottom
    }
}

/// 重建窗口时用的几何。字段为 `None` 表示"没记录，用默认值"。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Geometry {
    /// 外框左上角（物理像素）。`None` = 屏幕居中。
    position: Option<(i32, i32)>,
    /// 客户区大小（物理像素）。`None` = `WindowSpec` 里的默认尺寸。
    size: Option<(u32, u32)>,
    /// 关窗时是不是最大化。
    maximized: bool,
}

/// 关窗前的窗口几何。只记"普通状态"的尺寸与位置：
/// 最大化时的 `Resized` 拿到的是满屏尺寸，写进去会把用户原来的窗口大小冲掉。
#[derive(Debug, Default)]
struct GeometryMemory {
    position: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    maximized: bool,
}

impl GeometryMemory {
    fn note_moved(&mut self, x: i32, y: i32, maximized: bool, minimized: bool) {
        if maximized || minimized {
            return;
        }
        self.position = Some((x, y));
    }

    fn note_resized(&mut self, width: u32, height: u32, maximized: bool, minimized: bool) {
        if maximized || minimized {
            return;
        }
        self.size = Some((width, height));
    }

    fn note_maximized(&mut self, maximized: bool) {
        self.maximized = maximized;
    }

    fn snapshot(&self) -> Geometry {
        Geometry {
            position: self.position,
            size: self.size,
            maximized: self.maximized,
        }
    }
}

/// 窗口线程内的窗口状态。窗口销毁期间收到的"再打开"请求先攒在这里，
/// 等 `Destroyed` 回调把新窗口建出来。
struct WindowState {
    spec: WindowSpec,
    destroying: AtomicBool,
    /// `Some(page)` = 有待处理的打开请求；内层 `None` 表示回到记住的界面。
    pending: Mutex<Option<Option<String>>>,
    /// 关窗前的几何，重开时还原。
    geometry: Mutex<GeometryMemory>,
    /// 窗口建出来但还没显示：等前端第一次读到模型再 show，避免白屏闪一下。
    first_paint: AtomicBool,
    /// 首帧显示时要最大化：隐藏态调 `maximize()` 不可靠，挪到显示前一刻做。
    maximize_on_show: AtomicBool,
}

impl WindowState {
    fn new(spec: WindowSpec) -> Self {
        Self {
            spec,
            destroying: AtomicBool::new(false),
            pending: Mutex::new(None),
            geometry: Mutex::new(GeometryMemory::default()),
            first_paint: AtomicBool::new(false),
            maximize_on_show: AtomicBool::new(false),
        }
    }
}

/// 首帧到了就显示窗口；要最大化就先最大化再显示，避免先露一下普通尺寸。
fn show_first_paint(window: &tauri::WebviewWindow, state: &WindowState) {
    if !state.first_paint.swap(false, Ordering::SeqCst) {
        return;
    }
    if state.maximize_on_show.swap(false, Ordering::SeqCst) {
        let _ = window.maximize();
    }
    let _ = window.show();
}

#[tauri::command]
fn ui_model(window: tauri::WebviewWindow, state: tauri::State<'_, UiState>) -> Model {
    // 窗口建出来时是隐藏的，等前端真的读到模型再显示：避免 WebView2 加载期
    // 露出白底（深色主题下尤其明显）。5 秒兜底见 `arm_first_paint_fallback`。
    let window_state = window
        .app_handle()
        .state::<Arc<WindowState>>()
        .inner()
        .clone();
    show_first_paint(&window, &window_state);
    state.host.model()
}

#[tauri::command]
fn ui_command(state: tauri::State<'_, UiState>, cmd: UiCommand) -> Result<Model, String> {
    dispatch(state.host.as_ref(), cmd)
}

#[tauri::command]
fn ui_open_data_dir(state: tauri::State<'_, UiState>) -> Result<(), String> {
    let Some(dir) = state.host.data_dir() else {
        return Err(String::from("这个产品没有可打开的数据目录"));
    };
    if !dir.is_dir() {
        return Err(format!("数据目录不存在：{}", dir.display()));
    }
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开资源管理器失败：{e}"))
}

/// 只允许 http(s)：不接受 `file:`、`javascript:` 等会被系统外壳解释的协议。
fn is_allowed_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// 用默认浏览器打开链接。只接受 http(s)，避免把任意字符串交给系统外壳。
#[tauri::command]
fn ui_open_url(url: String) -> Result<(), String> {
    if !is_allowed_url(&url) {
        return Err(String::from("只允许打开 http(s) 链接"));
    }
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开浏览器失败：{e}"))
}

/// 销毁窗口：WebView2 随之释放，进程与托盘都不受影响。
#[tauri::command]
fn ui_close(window: tauri::WebviewWindow) {
    destroy_webview(&window);
}

/// 按「关闭窗口时」的设置关窗口：销毁，或请求退出。
///
/// 前端按 Esc 时用它，保证与点右上角 × 走同一条策略；`ui_close` 只管销毁，
/// 不适合这里。
#[tauri::command]
fn ui_request_close(window: tauri::WebviewWindow) {
    let state = window.app_handle().state::<UiState>();
    match state.host.close_action() {
        CloseAction::Quit => state.host.request_quit(),
        CloseAction::Hide => destroy_webview(&window),
    }
}

/// 前端启动后取一次"这次打开先落到哪一页、哪一节"（取走即清空）。
///
/// 窗口关闭即销毁，React 状态留不住；页面与所在节由装配点记着，这里喂回去。
#[tauri::command]
fn ui_take_initial_view(state: tauri::State<'_, UiState>) -> InitialView {
    state.host.take_initial_view()
}

/// 前端报告当前显示的页面与节，关窗销毁后靠它恢复。
#[tauri::command]
fn ui_note_view(state: tauri::State<'_, UiState>, page: String, section: Option<String>) {
    state.host.note_view(&page, section.as_deref());
}

/// 自动更新状态。产品没有更新器时返回 `null`，前端不渲染更新卡片。
#[tauri::command]
fn ui_update_info(state: tauri::State<'_, UiState>) -> Option<UpdateInfo> {
    state.host.update_info()
}

/// 检查更新会联网（最慢几秒），必须是 async 命令：同步命令跑在主线程上，
/// 会连带把窗口拖动、重绘一起冻住。`async` 让 Tauri 把它放到运行时线程池。
#[tauri::command]
async fn ui_check_update(state: tauri::State<'_, UiState>) -> Result<UpdateInfo, String> {
    state.host.check_update()
}

/// 下载安装包同理；安装版成功后主进程会退出，便携版只是打开浏览器。
#[tauri::command]
async fn ui_apply_update(state: tauri::State<'_, UiState>) -> Result<(), String> {
    state.host.apply_update()
}

/// 销毁一个 WebView 窗口。先置标记，让销毁期间再次点"打开"的请求排队，
/// 而不是在窗口还没拆干净时硬建一个同标签的新窗口。
///
/// **最大化状态必须在这里记**：前端点 × / 按 Esc 走的是 `ui_request_close`，
/// 直接销毁，不经过 `WindowEvent::CloseRequested`。
fn destroy_webview(window: &tauri::WebviewWindow) {
    let state = window
        .app_handle()
        .state::<Arc<WindowState>>()
        .inner()
        .clone();
    {
        let mut geometry = state.geometry.lock().unwrap_or_else(|e| e.into_inner());
        let maximized = window.is_maximized().unwrap_or(false);
        geometry.note_maximized(maximized);
        // 事件累积值可能停在还原动画的中间帧，关闭这一瞬间读一次才准。
        if !maximized && !window.is_minimized().unwrap_or(false) {
            if let Ok(pos) = window.outer_position() {
                geometry.note_moved(pos.x, pos.y, false, false);
            }
            if let Ok(size) = window.inner_size() {
                geometry.note_resized(size.width, size.height, false, false);
            }
        }
    }
    state.destroying.store(true, Ordering::SeqCst);
    if let Err(e) = window.destroy() {
        state.destroying.store(false, Ordering::SeqCst);
        eprintln!("窗口销毁失败：{e}");
    }
}

/// 建一个窗口。首次打开与关闭后重建走同一条路径，参数完全一致。
///
/// 窗口先以隐藏状态建出来，等前端第一次读到模型（`ui_model`）再显示，
/// 避免 WebView2 加载期露出白底；5 秒兜底见 [`arm_first_paint_fallback`]。
fn build_window(
    app: &AppHandle,
    spec: &WindowSpec,
    geometry: Option<&Geometry>,
    state: &Arc<WindowState>,
) -> Result<tauri::WebviewWindow, String> {
    let geometry = geometry.copied().unwrap_or_default();
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);

    let mut builder = WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App(String::from("index.html").into()),
    )
    .title(&spec.title)
    // 原生标题栏与暖色界面割裂，改由前端自绘（见 ui/src/App.tsx 的
    // `.titlebar`）。`title` 仍要设：任务栏与 Alt+Tab 读的是它。
    .decorations(false)
    .min_inner_size(spec.min_width, spec.min_height)
    .visible(false);

    // 尺寸：记录的是物理像素，builder 要逻辑像素。
    let (width, height) = geometry
        .size
        .map(|(w, h)| (f64::from(w) / scale, f64::from(h) / scale))
        .unwrap_or((spec.width, spec.height));
    builder = builder.inner_size(width, height);

    // 位置：还在某块屏幕上才还原，否则居中（避免还原到已经拔掉的显示器）。
    match geometry.position {
        Some((x, y)) => {
            let rect_size = geometry
                .size
                .unwrap_or((spec.width as u32, spec.height as u32));
            let rect = Rect {
                x,
                y,
                width: rect_size.0,
                height: rect_size.1,
            };
            if position_is_visible(rect, &monitor_rects(app)) {
                builder = builder.position(f64::from(x) / scale, f64::from(y) / scale);
            } else {
                builder = builder.center();
            }
        }
        None => builder = builder.center(),
    }

    let window = builder.build().map_err(|e| format!("窗口创建失败：{e}"))?;

    // 任务栏按钮读的是窗口图标；显式设成渐变 logo，
    // 避免某些环境退回 Tauri 默认图标（与左上角不一致）。
    match tauri::image::Image::from_bytes(ICON_PNG) {
        Ok(icon) => {
            if let Err(e) = window.set_icon(icon) {
                eprintln!("窗口图标设置失败（继续用默认图标）：{e}");
            }
        }
        Err(e) => eprintln!("窗口图标解码失败（继续用默认图标）：{e}"),
    }

    state.first_paint.store(true, Ordering::SeqCst);
    state
        .maximize_on_show
        .store(geometry.maximized, Ordering::SeqCst);
    arm_first_paint_fallback(app, state);
    Ok(window)
}

/// 所有显示器的矩形（物理像素）。
fn monitor_rects(app: &AppHandle) -> Vec<Rect> {
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let pos = m.position();
            let size = m.size();
            Rect {
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

/// 窗口矩形是否和任意一块显示器相交。
fn position_is_visible(rect: Rect, monitors: &[Rect]) -> bool {
    monitors.iter().any(|m| rect.intersects(*m))
}

/// 关窗后把工作集还给系统。
///
/// WebView2 加载过的页会留在宿主进程的工作集里，不主动回落——任务管理器
/// 「内存」列看的是活动专用工作集，于是关窗后仍显示开窗时的高位，
/// 看起来像内存只涨不降。`SetProcessWorkingSetSize(-1, -1)` 让系统立刻回收。
///
/// 延迟一秒：`destroy()` 返回时 WebView2 的 controller 还在拆，立刻 trim
/// 会把马上要释放的页算进去。
#[cfg(windows)]
fn trim_working_set_later() {
    use std::ffi::c_void;

    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessWorkingSetSize(process: *mut c_void, min: usize, max: usize) -> i32;
    }

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        // SAFETY: 只影响当前进程的工作集；-1 表示交给系统按需回收。
        unsafe {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    });
}

#[cfg(not(windows))]
fn trim_working_set_later() {}

/// 前端 5 秒内没读到模型（白屏 / 脚本崩了）也要把窗口显示出来，
/// 否则用户看到的是"点了没反应"。
fn arm_first_paint_fallback(app: &AppHandle, state: &Arc<WindowState>) {
    let app = app.clone();
    let state = Arc::clone(state);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let inner = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(window) = inner.get_webview_window(LABEL) else {
                return;
            };
            if state.first_paint.load(Ordering::SeqCst) {
                eprintln!("前端 5 秒内没就绪，先显示窗口");
            }
            show_first_paint(&window, &state);
        });
    });
}

/// 打开着的窗口。窗口销毁后句柄仍然有效——它持有的是 Tauri 事件循环，
/// 随时可以在原线程上把窗口重新建出来。
pub struct Window {
    app: AppHandle,
    host: Arc<dyn UiHost>,
    spec: WindowSpec,
    state: Arc<WindowState>,
}

impl Window {
    /// 起窗口线程并等它把窗口建好。
    ///
    /// 阻塞到窗口就绪或失败，所以调用方拿到的 [`Window`] 一定是可用的。
    ///
    /// # Errors
    ///
    /// 窗口建不出来（WebView2 缺失、资源损坏）、或 30 秒内没就绪。
    pub fn open(host: Arc<dyn UiHost>, spec: WindowSpec) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<AppHandle, String>>();
        let tx_in_setup = ready_tx.clone();
        let state = Arc::new(WindowState::new(spec.clone()));
        let state_in_setup = Arc::clone(&state);
        let spec_in_setup = spec.clone();
        let host_in_setup = Arc::clone(&host);

        let spawned = std::thread::Builder::new()
            .name(String::from("wb-ui-window"))
            .spawn(move || {
                let built = tauri::Builder::default()
                    // **必须调**：tao 默认拒绝在主线程之外创建事件循环
                    // （`Initializing the event loop outside of the main thread is a
                    // significant cross-platform compatibility hazard`），不调就是
                    // 窗口线程 panic、release 下 `panic=abort` 直接把进程带走。
                    // 这个开关只存在于 Windows/Linux——macOS 没有对应物，本项目也不出 macOS。
                    .any_thread()
                    .manage(UiState { host: host_in_setup })
                    .manage(Arc::clone(&state_in_setup))
                    .invoke_handler(tauri::generate_handler![
                        ui_model,
                        ui_command,
                        ui_open_data_dir,
                        ui_open_url,
                        ui_close,
                        ui_request_close,
                        ui_take_initial_view,
                        ui_note_view,
                        ui_update_info,
                        ui_check_update,
                        ui_apply_update
                    ])
                    // 点关闭：销毁窗口，或按装配点的要求请求退出。
                    // **不隐藏**——隐藏会让 WebView2 进程一直常驻占内存。
                    .on_window_event(|window, event| match event {
                        WindowEvent::CloseRequested { api, .. } => {
                            api.prevent_close();
                            let host = window.app_handle().state::<UiState>().host.clone();
                            match host.close_action() {
                                CloseAction::Quit => host.request_quit(),
                                // 与前端点 × 走同一条路径：几何快照只写一份。
                                CloseAction::Hide => {
                                    if let Some(webview) =
                                        window.app_handle().get_webview_window(LABEL)
                                    {
                                        destroy_webview(&webview);
                                    }
                                }
                            }
                        }
                        // 只记"普通状态"的几何：最大化时的尺寸是满屏，
                        // 写进去会把用户原来的窗口大小冲掉。
                        WindowEvent::Moved(position) => {
                            let state = window
                                .app_handle()
                                .state::<Arc<WindowState>>()
                                .inner()
                                .clone();
                            let maximized = window.is_maximized().unwrap_or(false);
                            let minimized = window.is_minimized().unwrap_or(false);
                            state
                                .geometry
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .note_moved(position.x, position.y, maximized, minimized);
                        }
                        WindowEvent::Resized(size) => {
                            let state = window
                                .app_handle()
                                .state::<Arc<WindowState>>()
                                .inner()
                                .clone();
                            let maximized = window.is_maximized().unwrap_or(false);
                            let minimized = window.is_minimized().unwrap_or(false);
                            state
                                .geometry
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .note_resized(size.width, size.height, maximized, minimized);
                        }
                        WindowEvent::Destroyed => {
                            trim_working_set_later();
                            let app = window.app_handle().clone();
                            let state = app.state::<Arc<WindowState>>().inner().clone();
                            state.destroying.store(false, Ordering::SeqCst);
                            let pending = state
                                .pending
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .take();
                            let Some(page) = pending else {
                                return;
                            };
                            let host = app.state::<UiState>().host.clone();
                            match page {
                                Some(page) => host.set_next_view(InitialView::new(&page, None)),
                                None => host.set_next_view(None),
                            }
                            // 排到下一轮事件循环再建，避免在 WM_DESTROY 里嵌套建窗。
                            let spec = state.spec.clone();
                            let geometry = state
                                .geometry
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .snapshot();
                            let state2 = Arc::clone(&state);
                            let app2 = app.clone();
                            let _ = app.run_on_main_thread(move || {
                                if let Err(e) =
                                    build_window(&app2, &spec, Some(&geometry), &state2)
                                {
                                    eprintln!("窗口重建失败：{e}");
                                }
                            });
                        }
                        _ => {}
                    })
                    .setup(move |app| {
                        match build_window(app.handle(), &spec_in_setup, None, &state_in_setup) {
                            Ok(_) => {
                                // 窗口先隐藏，等前端读到模型（`ui_model`）再显示。
                                let _ = tx_in_setup.send(Ok(app.handle().clone()));
                                Ok(())
                            }
                            Err(message) => {
                                let _ = tx_in_setup.send(Err(message.clone()));
                                Err(message.into())
                            }
                        }
                    })
                    .build(tauri::generate_context!());

                match built {
                    Ok(app) => {
                        app.run(|_app, event| {
                            // 最后一个窗口销毁后 Tauri 默认请求退出；窗口层必须常驻，
                            // 否则托盘还在、点开却没有窗口可建。
                            // 只拦"没有退出码"的自然退出；显式 exit(code) 仍然放行。
                            if let RunEvent::ExitRequested { api, code, .. } = event {
                                if code.is_none() {
                                    api.prevent_exit();
                                }
                            }
                        });
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("窗口线程退出：{e}")));
                    }
                }
            });

        if let Err(e) = spawned {
            return Err(format!("窗口线程创建失败：{e}"));
        }

        match ready_rx.recv_timeout(READY_TIMEOUT) {
            Ok(Ok(app)) => Ok(Self { app, host, spec, state }),
            Ok(Err(message)) => Err(message),
            Err(_) => Err(String::from("窗口 30 秒内没有就绪")),
        }
    }

    /// 把窗口叫到前面：还开着就显示/聚焦，已经销毁就按记住的界面重建。
    pub fn show(&self) {
        self.reveal(None);
    }

    /// 打开指定页面（托盘右键「主窗口 / 设置」这类显式入口）。
    ///
    /// 窗口已经开着时直接发 `navigate`；已经销毁则重建并落到该页第一节。
    pub fn show_page(&self, page: &str) {
        self.reveal(Some(page.to_owned()));
    }

    /// 窗口现在是否真的存在（销毁后为 `false`）。
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.app.get_webview_window(LABEL).is_some()
    }

    fn reveal(&self, page: Option<String>) {
        let app = self.app.clone();
        let inner = app.clone();
        let host = Arc::clone(&self.host);
        let state = Arc::clone(&self.state);
        let spec = self.spec.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = inner.get_webview_window(LABEL) {
                if state.destroying.load(Ordering::SeqCst) {
                    // 正在拆：把请求攒下，等 `Destroyed` 回调建新窗口。
                    *state.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
                    return;
                }
                if state.first_paint.load(Ordering::SeqCst) {
                    // 窗口刚建出来、还在等前端首帧：这里抢先 `show()` 会露出
                    // 白底。让 `ui_model` 去显示（5 秒兜底），只补发导航。
                    if let Some(page) = &page {
                        let _ = window.emit("navigate", page.clone());
                    }
                    return;
                }
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
                if let Some(page) = &page {
                    let _ = window.emit("navigate", page.clone());
                }
                return;
            }

            match &page {
                Some(page) => host.set_next_view(InitialView::new(page, None)),
                None => host.set_next_view(None),
            }
            let geometry = state
                .geometry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .snapshot();
            match build_window(&inner, &spec, Some(&geometry), &state) {
                Ok(_) => {
                    // 窗口先隐藏，等前端读到模型再显示。
                }
                Err(e) => eprintln!("窗口重建失败：{e}"),
            }
        });
    }

    /// 推送一份新状态。窗口没开着时是空操作（下次打开会重新读一次）。
    ///
    /// 托盘菜单改了开关后必须调它，否则窗口上还显示着旧值。
    pub fn publish(&self, model: &Model) {
        let _ = self.app.emit("model-changed", model);
    }

    /// 给前端发一个一次性事件（例如托盘要求切到设置页）。
    pub fn notify<T: Serialize + Clone>(&self, event: &str, payload: T) {
        let _ = self.app.emit(event, payload);
    }

    /// 窗口现在是不是可见的。测试与"已打开就不再重开"的判据用。
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.app
            .get_webview_window(LABEL)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_url, position_is_visible, GeometryMemory, Rect};

    /// 只放行 http(s)，别的协议一律不交给系统外壳。
    #[test]
    fn url_opener_only_allows_http_schemes() {
        assert!(is_allowed_url("https://github.com/Yi-One1/BarWright"));
        assert!(is_allowed_url("http://example.com"));
        assert!(!is_allowed_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_allowed_url("javascript:alert(1)"));
        assert!(!is_allowed_url("github.com/Yi-One1/BarWright"));
        assert!(!is_allowed_url(""));
    }

    /// 窗口只要和某块显示器有交叠就算可见；完全在外面就回退居中。
    #[test]
    fn position_visibility_needs_overlap() {
        let monitors = [
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            Rect {
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080,
            },
        ];
        assert!(position_is_visible(
            Rect {
                x: 100,
                y: 100,
                width: 880,
                height: 620,
            },
            &monitors
        ));
        // 跨两块屏也算可见。
        assert!(position_is_visible(
            Rect {
                x: 1800,
                y: 100,
                width: 880,
                height: 620,
            },
            &monitors
        ));
        // 还原到已经拔掉的第三块屏。
        assert!(!position_is_visible(
            Rect {
                x: 5000,
                y: 100,
                width: 880,
                height: 620,
            },
            &monitors
        ));
        assert!(!position_is_visible(
            Rect {
                x: 100,
                y: -800,
                width: 880,
                height: 620,
            },
            &monitors
        ));
    }

    /// 最大化时的 `Resized` 是满屏尺寸，不许覆盖用户原来的窗口大小。
    #[test]
    fn maximized_resize_does_not_clobber_normal_size() {
        let mut memory = GeometryMemory::default();
        memory.note_resized(880, 620, false, false);
        memory.note_resized(1920, 1040, true, false);
        assert_eq!(memory.snapshot().size, Some((880, 620)));
        memory.note_maximized(true);
        assert!(memory.snapshot().maximized);
        assert_eq!(memory.snapshot().size, Some((880, 620)));
    }

    /// 最小化时的位置是 (-32000, -32000)，不许记进还原位置。
    #[test]
    fn minimized_move_is_ignored() {
        let mut memory = GeometryMemory::default();
        memory.note_moved(100, 120, false, false);
        memory.note_moved(-32000, -32000, false, true);
        assert_eq!(memory.snapshot().position, Some((100, 120)));
    }
}