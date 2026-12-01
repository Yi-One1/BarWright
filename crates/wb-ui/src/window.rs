//! Tauri 窗口的装配与 IPC。
//!
//! # 为什么起在独立线程
//!
//! 两个产品的主线程都在跑自己的 Win32 消息循环（托盘回调、第二实例激活、
//! `TaskbarCreated`）。Tauri 的事件循环会独占一条线程，所以这里**新开一条**：
//! 托盘的既有行为一行都不用改，窗口出问题也拖不垮托盘。完整理由见
//! `docs/adr/0001-adopt-tauri-webview2.md`。
//!
//! # 一个进程，多个窗口
//!
//! 栏匠把「功能」与「软件设置」拆成两个窗口，但它们**共用一条 Tauri 线程与
//! 一个事件循环**：每个窗口有自己的标签与 [`UiHost`]，命令按调用窗口的标签
//! 路由到对应的装配点。这样两个窗口看到的是两份互不干扰的模型，而不是
//! 把一份模型广播给所有窗口。
//!
//! # 窗口不会被销毁
//!
//! 点关闭 = 隐藏。销毁再建会让 WebView2 反复初始化，用户每次点开都要等一次冷启动。
//! 真退出走托盘菜单（或功能窗口的「关闭时退出」设置），进程结束时线程一起消失。
//!
//! # 前端只认五个命令
//!
//! | 命令 | 用途 |
//! |---|---|
//! | `ui_model` | 取当前窗口的完整状态 |
//! | `ui_command` | 执行一条 [`crate::model::UiCommand`]，回新状态 |
//! | `ui_open_data_dir` | 用资源管理器打开数据目录 |
//! | `ui_close` | 隐藏当前窗口（不退出进程） |
//! | `ui_back_to_app` | 关闭设置窗口并显示功能窗口 |

use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::host::{dispatch, CloseAction, UiHost, WindowSpec};
use crate::model::{Model, UiCommand};

/// 功能窗口的标签。设置窗口的「返回应用」按它找回功能窗口。
pub const MAIN_LABEL: &str = "main";

/// 设置窗口的标签。
pub const SETTINGS_LABEL: &str = "settings";

/// 窗口迟迟建不好时的上限。超过就认定起不来，主线程不能无限等。
const READY_TIMEOUT: Duration = Duration::from_secs(30);

/// 一个窗口的定义。
pub struct WindowDef {
    /// 标签、标题与尺寸。
    pub spec: WindowSpec,
    /// 这个窗口的装配点。命令与模型都按标签落到它身上。
    pub host: Arc<dyn UiHost>,
    /// 创建后是否立刻显示。`false` 时只创建、不抢焦点。
    pub visible: bool,
}

impl WindowDef {
    /// 一个创建后立即显示的窗口。
    #[must_use]
    pub fn new(spec: WindowSpec, host: Arc<dyn UiHost>) -> Self {
        Self {
            spec,
            host,
            visible: true,
        }
    }

    /// 创建后先不显示。
    #[must_use]
    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }
}

/// 交给 Tauri 托管的状态：窗口标签 → 装配点。
struct UiState {
    hosts: HashMap<String, Arc<dyn UiHost>>,
}

impl UiState {
    fn host(&self, label: &str) -> Result<Arc<dyn UiHost>, String> {
        self.hosts
            .get(label)
            .cloned()
            .ok_or_else(|| format!("没有标签为 {label} 的窗口"))
    }
}

#[tauri::command]
fn ui_model(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, UiState>,
) -> Result<Model, String> {
    Ok(state.host(window.label())?.model())
}

#[tauri::command]
fn ui_command(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, UiState>,
    cmd: UiCommand,
) -> Result<Model, String> {
    dispatch(state.host(window.label())?.as_ref(), cmd)
}

#[tauri::command]
fn ui_open_data_dir(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, UiState>,
) -> Result<(), String> {
    let Some(dir) = state.host(window.label())?.data_dir() else {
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

#[tauri::command]
fn ui_close(window: tauri::WebviewWindow) {
    let _ = window.hide();
}

/// 设置窗口的「返回应用」：收起设置，把功能窗口叫到前面。
///
/// 功能窗口可能还没显示过（用户直接开的设置），所以这里不是"显示"而是
/// "显示 + 取消最小化 + 抢焦点"。
#[tauri::command]
fn ui_back_to_app(app: AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.hide();
    }
    if let Some(window) = app.get_webview_window(MAIN_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// 打开着的窗口。持有它就能在不重启线程的前提下显示、隐藏、推送新状态。
pub struct Window {
    app: AppHandle,
    /// 第一个窗口的标签。单窗口用法里的 `show` / `publish` 默认指向它。
    primary: String,
}

impl Window {
    /// 起窗口线程并等第一个窗口建好。
    ///
    /// 阻塞到窗口就绪或失败，所以调用方拿到的 [`Window`] 一定是可用的。
    ///
    /// # Errors
    ///
    /// 窗口建不出来（WebView2 缺失、资源损坏）、或 30 秒内没就绪。
    pub fn open(host: Arc<dyn UiHost>, spec: WindowSpec) -> Result<Self, String> {
        Self::open_many(vec![WindowDef::new(spec, host)])
    }

    /// 一条 Tauri 线程里建多个窗口。
    ///
    /// 所有窗口在同一事件循环上，但各自有标签与装配点；命令按调用窗口的标签路由。
    ///
    /// # Errors
    ///
    /// 没有任何窗口；某个窗口建不出来；或 30 秒内没就绪。
    pub fn open_many(defs: Vec<WindowDef>) -> Result<Self, String> {
        let Some(first) = defs.first() else {
            return Err(String::from("至少需要一个窗口"));
        };
        let primary = first.spec.label.clone();
        let hosts: HashMap<String, Arc<dyn UiHost>> = defs
            .iter()
            .map(|def| (def.spec.label.clone(), Arc::clone(&def.host)))
            .collect();
        let specs: Vec<(WindowSpec, bool)> = defs
            .into_iter()
            .map(|def| (def.spec, def.visible))
            .collect();

        let (ready_tx, ready_rx) = mpsc::channel::<Result<AppHandle, String>>();
        let tx_in_setup = ready_tx.clone();

        let spawned = std::thread::Builder::new()
            .name(String::from("wb-ui-window"))
            .spawn(move || {
                let result = tauri::Builder::default()
                    // **必须调**：tao 默认拒绝在主线程之外创建事件循环
                    // （`Initializing the event loop outside of the main thread is a
                    // significant cross-platform compatibility hazard`），不调就是
                    // 窗口线程 panic、release 下 `panic=abort` 直接把进程带走。
                    // 这个开关只存在于 Windows/Linux——macOS 没有对应物，本项目也不出 macOS。
                    .any_thread()
                    .manage(UiState { hosts })
                    .invoke_handler(tauri::generate_handler![
                        ui_model,
                        ui_command,
                        ui_open_data_dir,
                        ui_close,
                        ui_back_to_app
                    ])
                    // 点关闭：隐藏，或按装配点的要求请求退出。**不销毁窗口**——
                    // 销毁后重建要重新初始化 WebView2，用户会看到一次白屏。
                    .on_window_event(|window, event| {
                        if let WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                            let state = window.app_handle().state::<UiState>();
                            match state.host(window.label()).map(|host| host.close_action()) {
                                Ok(CloseAction::Quit) => {
                                    if let Ok(host) = state.host(window.label()) {
                                        host.request_quit();
                                    }
                                }
                                _ => {
                                    let _ = window.hide();
                                }
                            }
                        }
                    })
                    .setup(move |app| {
                        let mut failure = None;
                        for (spec, visible) in specs {
                            let built = WebviewWindowBuilder::new(
                                app,
                                spec.label.clone(),
                                WebviewUrl::App(String::from("index.html").into()),
                            )
                            .title(&spec.title)
                            .inner_size(spec.width, spec.height)
                            .min_inner_size(spec.min_width, spec.min_height)
                            .center()
                            .visible(visible)
                            .build();
                            match built {
                                Ok(window) => {
                                    if visible {
                                        let _ = window.set_focus();
                                    }
                                }
                                Err(e) => {
                                    failure =
                                        Some(format!("窗口「{}」创建失败：{e}", spec.label));
                                    break;
                                }
                            }
                        }
                        match failure {
                            None => {
                                let _ = tx_in_setup.send(Ok(app.handle().clone()));
                                Ok(())
                            }
                            Some(message) => {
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
            Ok(Ok(app)) => Ok(Self { app, primary }),
            Ok(Err(message)) => Err(message),
            Err(_) => Err(String::from("窗口 30 秒内没有就绪")),
        }
    }

    /// 把第一个窗口叫到前面（已隐藏则先显示）。重复调用无副作用。
    pub fn show(&self) {
        self.show_window(&self.primary);
    }

    /// 把指定标签的窗口叫到前面（已隐藏则先显示）。
    pub fn show_window(&self, label: &str) {
        let app = self.app.clone();
        let inner = app.clone();
        let label = label.to_string();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = inner.get_webview_window(&label) {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        });
    }

    /// 隐藏指定窗口。已经隐藏时是空操作。
    pub fn hide_window(&self, label: &str) {
        let app = self.app.clone();
        let inner = app.clone();
        let label = label.to_string();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = inner.get_webview_window(&label) {
                let _ = window.hide();
            }
        });
    }

    /// 给第一个窗口推送一份新状态。
    pub fn publish(&self, model: &Model) {
        self.publish_to(&self.primary, model);
    }

    /// 给指定窗口推送一份新状态。
    ///
    /// 用 `emit_to` 而不是广播：两个窗口的模型不一样，广播会让设置窗口收到
    /// 功能窗口的模型（反之亦然），界面上的开关会莫名其妙地变成另一份值。
    pub fn publish_to(&self, label: &str, model: &Model) {
        let _ = self.app.emit_to(label, "model-changed", model);
    }

    /// 第一个窗口现在是不是可见的。
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.is_visible_window(&self.primary)
    }

    /// 指定窗口现在是不是可见的。测试与"已打开就不再重开"的判据用。
    #[must_use]
    pub fn is_visible_window(&self, label: &str) -> bool {
        self.app
            .get_webview_window(label)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false)
    }
}
