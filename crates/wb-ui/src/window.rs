//! Tauri 窗口的装配与 IPC。
//!
//! # 为什么起在独立线程
//!
//! 两个产品的主线程都在跑自己的 Win32 消息循环（托盘回调、第二实例激活、
//! `TaskbarCreated`）。Tauri 的事件循环会独占一条线程，所以这里**新开一条**：
//! 托盘的既有行为一行都不用改，窗口出问题也拖不垮托盘。完整理由见
//! `docs/adr/0001-adopt-tauri-webview2.md`。
//!
//! # 窗口不会被销毁
//!
//! 点关闭 = 隐藏（或按装配点的「关闭时退出」设置请求退出）。销毁再建会让
//! WebView2 反复初始化，用户每次点开都要等一次冷启动。
//!
//! # 前端只认十个命令
//!
//! | 命令 | 用途 |
//! |---|---|
//! | `ui_model` | 取当前完整状态 |
//! | `ui_command` | 执行一条 [`crate::model::UiCommand`]，回新状态 |
//! | `ui_open_data_dir` | 用资源管理器打开数据目录 |
//! | `ui_open_url` | 用默认浏览器打开 http(s) 链接 |
//! | `ui_close` | 隐藏窗口（不退出进程） |
//! | `ui_request_close` | 按「关闭窗口时」的设置隐藏或退出（Esc 用） |
//! | `ui_take_initial_page` | 取走"首次打开先切到哪一页"（取走即清空） |
//! | `ui_update_info` | 取自动更新状态（没有更新器时为 `null`） |
//! | `ui_check_update` | 立刻检查一次更新 |
//! | `ui_apply_update` | 下载并安装（便携版则打开发布页） |

use std::sync::{mpsc, Arc};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use serde::Serialize;

use crate::host::{dispatch, CloseAction, UiHost, WindowSpec};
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

#[tauri::command]
fn ui_close(window: tauri::WebviewWindow) {
    let _ = window.hide();
}

/// 按「关闭窗口时」的设置关窗口：隐藏，或请求退出。
///
/// 前端按 Esc 时用它，保证与点右上角 × 走同一条策略；`ui_close` 只管隐藏，
/// 不适合这里。
#[tauri::command]
fn ui_request_close(window: tauri::WebviewWindow) {
    let state = window.app_handle().state::<UiState>();
    match state.host.close_action() {
        CloseAction::Quit => state.host.request_quit(),
        CloseAction::Hide => {
            let _ = window.hide();
        }
    }
}

/// 前端启动后取一次"要先切到哪一页"（`main` / `settings` / `None`）。
///
/// 托盘菜单在窗口还没建时就要指定页面，而那时候前端还没加载、事件必丢；
/// 所以先把页面存在装配点里，由前端加载完主动取走。
#[tauri::command]
fn ui_take_initial_page(state: tauri::State<'_, UiState>) -> Option<String> {
    state.host.take_initial_page()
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

/// 打开着的窗口。持有它就能在不重启线程的前提下显示、隐藏、推送新状态。
pub struct Window {
    app: AppHandle,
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

        let spawned = std::thread::Builder::new()
            .name(String::from("wb-ui-window"))
            .spawn(move || {
                let setup_spec = spec.clone();
                let result = tauri::Builder::default()
                    // **必须调**：tao 默认拒绝在主线程之外创建事件循环
                    // （`Initializing the event loop outside of the main thread is a
                    // significant cross-platform compatibility hazard`），不调就是
                    // 窗口线程 panic、release 下 `panic=abort` 直接把进程带走。
                    // 这个开关只存在于 Windows/Linux——macOS 没有对应物，本项目也不出 macOS。
                    .any_thread()
                    .manage(UiState { host })
                    .invoke_handler(tauri::generate_handler![
                        ui_model,
                        ui_command,
                        ui_open_data_dir,
                        ui_open_url,
                        ui_close,
                        ui_request_close,
                        ui_take_initial_page,
                        ui_update_info,
                        ui_check_update,
                        ui_apply_update
                    ])
                    // 点关闭：隐藏，或按装配点的要求请求退出。**不销毁窗口**——
                    // 销毁后重建要重新初始化 WebView2，用户会看到一次白屏。
                    .on_window_event(|window, event| {
                        if let WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                            let state = window.app_handle().state::<UiState>();
                            match state.host.close_action() {
                                CloseAction::Quit => state.host.request_quit(),
                                CloseAction::Hide => {
                                    let _ = window.hide();
                                }
                            }
                        }
                    })
                    .setup(move |app| {
                        let built = WebviewWindowBuilder::new(
                            app,
                            LABEL,
                            WebviewUrl::App(String::from("index.html").into()),
                        )
                        .title(&setup_spec.title)
                        // 原生标题栏与暖色界面割裂，改由前端自绘（见 ui/src/App.tsx 的
                        // `.titlebar`）。`title` 仍要设：任务栏与 Alt+Tab 读的是它。
                        .decorations(false)
                        .inner_size(setup_spec.width, setup_spec.height)
                        .min_inner_size(setup_spec.min_width, setup_spec.min_height)
                        .center()
                        .visible(true)
                        .build();
                        match built {
                            Ok(window) => {
                                // 任务栏按钮读的是窗口图标；显式设成渐变 logo，
                                // 避免某些环境退回 Tauri 默认图标（与左上角不一致）。
                                match tauri::image::Image::from_bytes(ICON_PNG) {
                                    Ok(icon) => {
                                        if let Err(e) = window.set_icon(icon) {
                                            eprintln!("窗口图标设置失败（继续用默认图标）：{e}");
                                        }
                                    }
                                    Err(e) => {
                                        eprintln!("窗口图标解码失败（继续用默认图标）：{e}");
                                    }
                                }
                                let _ = window.set_focus();
                                let _ = tx_in_setup.send(Ok(app.handle().clone()));
                                Ok(())
                            }
                            Err(e) => {
                                let message = format!("窗口创建失败：{e}");
                                let _ = tx_in_setup.send(Err(message.clone()));
                                Err(message.into())
                            }
                        }
                    })
                    .run(tauri::generate_context!());

                // 走到这里说明事件循环结束了（正常退出或启动失败）。
                // 没发过就绪信号的话，这里得补一个，否则主线程会干等到超时。
                if let Err(e) = result {
                    let _ = ready_tx.send(Err(format!("窗口线程退出：{e}")));
                }
            });

        if let Err(e) = spawned {
            return Err(format!("窗口线程创建失败：{e}"));
        }

        match ready_rx.recv_timeout(READY_TIMEOUT) {
            Ok(Ok(app)) => Ok(Self { app }),
            Ok(Err(message)) => Err(message),
            Err(_) => Err(String::from("窗口 30 秒内没有就绪")),
        }
    }

    /// 把窗口叫到前面（已隐藏则先显示）。重复调用无副作用。
    pub fn show(&self) {
        let app = self.app.clone();
        let inner = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = inner.get_webview_window(LABEL) {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        });
    }

    /// 推送一份新状态。窗口没开着时是空操作（不影响下次打开时读到的值）。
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
