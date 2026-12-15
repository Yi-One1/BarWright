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

/// 窗口线程内的窗口状态。窗口销毁期间收到的"再打开"请求先攒在这里，
/// 等 `Destroyed` 回调把新窗口建出来。
struct WindowState {
    spec: WindowSpec,
    destroying: AtomicBool,
    /// `Some(page)` = 有待处理的打开请求；内层 `None` 表示回到记住的界面。
    pending: Mutex<Option<Option<String>>>,
}

impl WindowState {
    fn new(spec: WindowSpec) -> Self {
        Self {
            spec,
            destroying: AtomicBool::new(false),
            pending: Mutex::new(None),
        }
    }
}

#[tauri::command]
fn ui_model(state: tauri::State<'_, UiState>) -> Model {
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
fn destroy_webview(window: &tauri::WebviewWindow) {
    let state = window
        .app_handle()
        .state::<Arc<WindowState>>()
        .inner()
        .clone();
    state.destroying.store(true, Ordering::SeqCst);
    if let Err(e) = window.destroy() {
        state.destroying.store(false, Ordering::SeqCst);
        eprintln!("窗口销毁失败：{e}");
    }
}

/// 建一个窗口。首次打开与关闭后重建走同一条路径，参数完全一致。
fn build_window(app: &AppHandle, spec: &WindowSpec) -> Result<tauri::WebviewWindow, String> {
    let window = WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App(String::from("index.html").into()),
    )
    .title(&spec.title)
    // 原生标题栏与暖色界面割裂，改由前端自绘（见 ui/src/App.tsx 的
    // `.titlebar`）。`title` 仍要设：任务栏与 Alt+Tab 读的是它。
    .decorations(false)
    .inner_size(spec.width, spec.height)
    .min_inner_size(spec.min_width, spec.min_height)
    .center()
    .visible(true)
    .build()
    .map_err(|e| format!("窗口创建失败：{e}"))?;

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
    Ok(window)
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
                                CloseAction::Hide => {
                                    let state = window
                                        .app_handle()
                                        .state::<Arc<WindowState>>()
                                        .inner()
                                        .clone();
                                    state.destroying.store(true, Ordering::SeqCst);
                                    if let Err(e) = window.destroy() {
                                        state.destroying.store(false, Ordering::SeqCst);
                                        eprintln!("窗口销毁失败：{e}");
                                    }
                                }
                            }
                        }
                        WindowEvent::Destroyed => {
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
                            let app2 = app.clone();
                            let _ = app.run_on_main_thread(move || {
                                if let Err(e) = build_window(&app2, &spec) {
                                    eprintln!("窗口重建失败：{e}");
                                }
                            });
                        }
                        _ => {}
                    })
                    .setup(move |app| match build_window(app.handle(), &spec_in_setup) {
                        Ok(window) => {
                            let _ = window.set_focus();
                            let _ = tx_in_setup.send(Ok(app.handle().clone()));
                            Ok(())
                        }
                        Err(message) => {
                            let _ = tx_in_setup.send(Err(message.clone()));
                            Err(message.into())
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
            match build_window(&inner, &spec) {
                Ok(window) => {
                    let _ = window.set_focus();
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
    use super::is_allowed_url;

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
}