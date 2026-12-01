//! 随影 ShadeBar —— 进程入口。
//!
//! # 现在有什么
//!
//! * 双击 = 单实例常驻托盘；第二次双击只唤醒既有实例并打开设置；
//! * **一个 Tauri 窗口**，跑在独立线程上，与栏匠共用同一套前端；窗口内分两页：
//!   功能页（颜色自适应）与设置页（通用 / 外观 / 关于）；
//! * 着色本体在 `wb-recolor`，本 crate 只做载荷释放与设置换算（`recolor.rs`）；
//! * 配置落 `%LOCALAPPDATA%\ShadeBar\config.json`，日志落同目录；
//! * `--version` / `--ui` / `--help` 保留，`--verify` 仍只在 `verify` 特性下编译。
//!
//! # 为什么窗口另起一条线程
//!
//! 托盘那条 Win32 消息循环已经过多轮实机验收，不能为了塞一个 WebView 去动它。
//! 代价与备选见 `docs/adr/0001-adopt-tauri-webview2.md`。
//!
//! # 退出
//!
//! 退出时停掉着色服务：服务线程会先把颜色还原、再关闭载荷，**任务栏回到系统原样**。
//! 配置一个字都不改——它记的是用户意愿，下次启动仍按它重新应用。
//!
//! # 退出码
//!
//! * `0` 正常（含 `--help`，以及第二实例被激活后自行退出）；
//! * `2` 未知参数；
//! * `3` 运行时失败（宿主窗口创建不出来）。

// 窗口子系统：双击时不弹控制台；stdout 仍可被管道捕获，`--version` 在脚本里可用。
#![windows_subsystem = "windows"]

mod autostart;
mod config;
mod engine;
mod ipc_server;
mod recolor;
mod tray;
mod ui;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;

use wb_core::identity::{self, ProductIdentity, SHADEBAR};
use wb_shell::host::{self, Host, HostAction, HostHwnd, HostMessage};
use wb_shell::single_instance;
use wb_shell::tray::{TRAY_LBUTTONDBLCLK, TRAY_RBUTTONUP};
use wb_shell::{config_store, logging};
use wb_ui::{ItemId, Window, WindowSpec};

use crate::config::SettingKey;
use crate::ipc_server::MAIN_WINDOW_CLASS;
use crate::tray::{
    click_plan, is_left_click, ClickPlan, TrayIcon, MENU_AUTOSTART, MENU_EXIT, MENU_OPEN,
    MENU_VERSION,
};

/// 随影产品版本。**唯一来源是本 crate 的 `Cargo.toml` 的 `[package] version`**。
///
/// 刻意**不用** `wb_core::VERSION`：那是家族共享库的版本，与产品版本是两个东西。
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 退出命令。托盘「退出」与窗口「关闭时退出」都走这一条路径。
///
/// 窗口线程的 `request_quit` 也投递这条命令（见 `ui::WindowHost`），
/// 所以它对 crate 内可见。
pub(crate) const CMD_QUIT: u32 = MENU_EXIT;

/// 挂起的单击到点后投递的命令基址。
///
/// 命令号只有低 16 位有效，所以基址取 `0x5200`，用低 12 位携带令牌；
/// 令牌用来让"上一轮双击之后才到点的旧定时器"自动作废。
const CMD_TRAY_SINGLE_BASE: u32 = 0x5200;
/// 令牌掩码。
const TRAY_TOKEN_MASK: u32 = 0x0FFF;

/// 正常退出。
const EXIT_OK: u8 = 0;
/// 未知参数。
const EXIT_USAGE: u8 = 2;
/// 运行时失败（宿主窗口创建不出来）。
const EXIT_RUNTIME: u8 = 3;

fn main() -> ExitCode {
    // 身份是第一件事：它决定互斥体与数据目录，晚于任何窗口做都不安全。
    if let Err(e) = identity::init(&SHADEBAR) {
        eprintln!("identity init failed: {e}");
    }
    let id = identity::current();

    let mut args = std::env::args_os().skip(1);
    match args.next() {
        // 无参数 = 常驻托盘；「启动时最小化」决定是否顺带打开窗口。
        None => run_app(id, None),
        Some(raw) => match raw.to_str() {
            Some("--version" | "-V") => print_version(id),
            Some("--help" | "-h" | "/?") => print_usage(id),
            // 直接打开设置页；给快捷方式与阶段验收用。
            Some("--ui") => run_app(id, Some(ui::WindowView::Settings)),
            #[cfg(feature = "verify")]
            Some("--verify") => run_verify(&mut args),
            _ => ExitCode::from(EXIT_USAGE),
        },
    }
}

/// 常驻形态：单实例守卫 → 宿主窗口 → 托盘 → 消息循环。
fn run_app(id: &'static ProductIdentity, open_view: Option<ui::WindowView>) -> ExitCode {
    // 守卫必须活到消息循环结束；提前 drop 等于放弃单实例。
    let Some(_guard) = single_instance::acquire(id.mutex) else {
        // 第二实例：唤醒既有实例后立即退出。
        let _ = single_instance::activate_existing(MAIN_WINDOW_CLASS, host::ACTIVATE_MSG);
        return ExitCode::from(EXIT_OK);
    };

    let mut app = App::start(id);
    let Some(host) = Host::create(MAIN_WINDOW_CLASS) else {
        app.note("启动", "宿主窗口创建失败，退出");
        return ExitCode::from(EXIT_RUNTIME);
    };
    app.hwnd = Some(host.hwnd());
    app.ensure_tray();
    app.reconcile_autostart();
    app.apply_color();

    // 窗口必须在消息循环**之前**开：`Host::run` 一旦进去就不再返回。
    let view = open_view.or_else(|| {
        if app.lock().start_minimized() {
            None
        } else {
            Some(ui::WindowView::Main)
        }
    });
    if let Some(view) = view {
        app.open_view(view);
    }

    let code = host.run(Box::new(move |message| app.handle(message)));
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_RUNTIME)
    }
}

/// 运行期状态里**只在消息循环线程上碰**的那部分。
///
/// 会被窗口线程同时读写的状态（配置、日志、系统操作）全部在 [`ui::Runtime`] 里，
/// 由一把锁串起来；这里只留托盘与宿主窗口这类有线程亲和性的东西。
struct App {
    id: &'static ProductIdentity,
    hwnd: Option<HostHwnd>,
    /// 托盘。宿主窗口建好之后再挂；挂载失败时保持 `Some`，下次交互重试。
    tray: Option<TrayIcon>,
    /// 与窗口线程共享的运行期状态。
    runtime: Arc<Mutex<ui::Runtime>>,
    /// 窗口。第一次打开时创建，之后复用（关窗只是隐藏）。
    window: Option<Window>,
    /// 挂起待执行的单击动作（仅当双击动作不是「无操作」时使用）。
    pending_single: Option<i64>,
    /// 每次单击 / 双击都递增，用来作废旧定时器。
    pending_token: u32,
}

impl App {
    /// 加载配置、写启动日志。此时还没有窗口。
    fn start(id: &'static ProductIdentity) -> Self {
        let (cfg, outcome) = config::Config::load();
        let app = Self {
            id,
            hwnd: None,
            tray: None,
            runtime: Arc::new(Mutex::new(ui::Runtime::new(id, cfg))),
            window: None,
            pending_single: None,
            pending_token: 0,
        };
        if let config_store::LoadOutcome::Corrupt { backup } = outcome {
            let kept = backup.map_or_else(|| "改名失败".to_string(), |p| p.display().to_string());
            app.note("配置", &format!("配置文件损坏，已回退默认值（备份：{kept}）"));
        }
        app.note("启动", &format!("{} v{}，常驻托盘", id.full_name(), VERSION));
        app
    }

    /// 处理一条窗口消息。
    fn handle(&mut self, message: HostMessage) -> HostAction {
        self.ensure_tray();
        match message {
            HostMessage::Command(cmd) => self.on_command(cmd),
            HostMessage::Tray(event) => {
                self.on_tray(event);
                HostAction::Continue
            }
            HostMessage::Activate => {
                self.open_view(ui::WindowView::Settings);
                HostAction::Continue
            }
            HostMessage::TaskbarCreated => {
                self.reattach_tray();
                // 旧 explorer 没了，载荷与连接也随它消失：按当前配置重新注入。
                self.lock().apply_color();
                HostAction::Continue
            }
        }
    }

    fn on_command(&mut self, cmd: u32) -> HostAction {
        match cmd {
            MENU_OPEN => {
                self.open_view(ui::WindowView::Settings);
                HostAction::Continue
            }
            MENU_AUTOSTART => {
                self.flip_autostart();
                HostAction::Continue
            }
            MENU_EXIT => self.quit(),
            MENU_VERSION => HostAction::Continue,
            other if (CMD_TRAY_SINGLE_BASE..CMD_TRAY_SINGLE_BASE + TRAY_TOKEN_MASK + 1).contains(&other) => {
                self.fire_pending_single((other - CMD_TRAY_SINGLE_BASE) & TRAY_TOKEN_MASK);
                HostAction::Continue
            }
            other => {
                self.note("菜单", &format!("未知命令 {other}，已忽略"));
                HostAction::Continue
            }
        }
    }

    /// 退出：移除托盘 → 还原系统 → 结束消息循环。
    fn quit(&mut self) -> HostAction {
        if let (Some(hwnd), Some(tray)) = (self.hwnd, self.tray.as_mut()) {
            tray.remove(hwnd);
        }
        {
            let mut runtime = self.lock();
            runtime.restore_system_on_exit();
        }
        self.note("退出", "用户要求退出");
        HostAction::Exit
    }

    /// 托盘左键事件：按 S-40 / S-51 决定立即执行、挂起等双击，还是执行双击。
    fn on_tray(&mut self, event: u32) {
        if event == TRAY_RBUTTONUP {
            self.show_menu();
            return;
        }
        if !(is_left_click(event) || event == TRAY_LBUTTONDBLCLK) {
            return;
        }
        let (single, double) = {
            let runtime = self.lock();
            (runtime.tray_click_action(), runtime.tray_double_action())
        };
        match click_plan(single, double, event) {
            ClickPlan::Immediate(action) => self.left_action(action),
            ClickPlan::DeferSingle => {
                self.pending_single = Some(single);
                self.pending_token = self.pending_token.wrapping_add(1);
                self.schedule_single(self.pending_token);
            }
            ClickPlan::Double(action) => {
                // 双击命中：取消挂起的单击，旧定时器靠令牌作废。
                self.pending_single = None;
                self.pending_token = self.pending_token.wrapping_add(1);
                self.left_action(action);
            }
        }
    }

    /// 安排一次"双击窗口过去之后"的单击投递。
    fn schedule_single(&self, token: u32) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let raw = hwnd.0 as isize;
        let cmd = CMD_TRAY_SINGLE_BASE | (token & TRAY_TOKEN_MASK);
        // SAFETY: 无参数；返回系统双击间隔（毫秒）。
        let delay = unsafe { GetDoubleClickTime() };
        let _ = std::thread::Builder::new()
            .name(String::from("shadebar-tray-single"))
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(u64::from(delay) + 30));
                host::post_command_raw(raw, cmd);
            });
    }

    /// 定时器到点：只有令牌仍是最新的那一轮才执行。
    fn fire_pending_single(&mut self, token: u32) {
        if token != (self.pending_token & TRAY_TOKEN_MASK) {
            return;
        }
        if let Some(action) = self.pending_single.take() {
            self.left_action(action);
        }
    }

    /// 执行一次左键动作：0 打开设置，1 打开托盘菜单，2 无操作。
    fn left_action(&mut self, action: i64) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let cfg = self.lock().settings.clone();
        tray::handle_left_action(HWND(hwnd.0), action, &cfg);
    }

    /// 弹出托盘右键菜单。
    fn show_menu(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let cfg = self.lock().settings.clone();
        TrayIcon::show_menu(HWND(hwnd.0), &cfg);
    }

    /// 托盘「开机自启动」取反。走与窗口命令同一条路径。
    fn flip_autostart(&mut self) {
        let current = self.lock().settings.get(SettingKey::S02) != 0;
        {
            let mut runtime = self.lock();
            if let Err(e) = runtime.set_toggle(&ItemId::new("autostart"), !current) {
                runtime.note("自启", &e);
                return;
            }
        }
        self.publish_model();
    }

    /// 打开窗口。只有一个窗口：已开就只叫到前面，并按需切页。
    fn open_view(&mut self, view: ui::WindowView) {
        if let Some(window) = &self.window {
            window.show();
            window.notify("navigate", String::from(view.as_str()));
            return;
        }
        let host = Arc::new(ui::WindowHost::new(
            Arc::clone(&self.runtime),
            self.hwnd.map(|h| h.0 as isize),
        ));
        host.set_initial_page(view);
        let host_dyn: Arc<dyn wb_ui::UiHost> = host;
        match Window::open(host_dyn, WindowSpec::new(self.id.full_name())) {
            Ok(window) => {
                self.window = Some(window);
                self.note("窗口", &format!("窗口已打开（{}）", view_name(view)));
            }
            Err(e) => self.note("窗口", &format!("窗口打不开：{e}")),
        }
    }

    /// 把当前状态推给窗口（窗口没开着时是空操作）。
    fn publish_model(&self) {
        let model = {
            let runtime = self.lock();
            ui::build_model(&runtime)
        };
        if let Some(window) = &self.window {
            window.publish(&model);
        }
    }

    /// 启动时按配置对齐开机自启项。
    fn reconcile_autostart(&mut self) {
        self.lock().reconcile_autostart();
    }

    /// 启动时按配置启动着色服务。
    fn apply_color(&mut self) {
        self.lock().apply_color();
    }

    /// 取共享运行期状态的锁。锁被毒化时继续用里面的值。
    fn lock(&self) -> std::sync::MutexGuard<'_, ui::Runtime> {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 托盘未挂上就挂一次（首次启动与失败重试共用一条路径）。
    fn ensure_tray(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        if self.tray.as_ref().is_some_and(TrayIcon::is_added) {
            return;
        }
        let tray = TrayIcon::add(hwnd);
        if tray.is_added() {
            self.tray = Some(tray);
            self.note("托盘", "图标已挂载");
            if self.lock().settings.get(SettingKey::S02) == 0 {
                TrayIcon::show_balloon(hwnd);
            }
        } else {
            self.note("托盘", "图标挂载失败，下次交互重试");
            self.tray = Some(tray);
        }
    }

    /// explorer 重启后重新对齐托盘图标。
    fn reattach_tray(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let Some(tray) = self.tray.as_mut() else {
            return;
        };
        match tray.reattach(hwnd) {
            wb_shell::tray::TrayOutcome::Mounted => {
                self.note("托盘", "explorer 重启，图标已重新挂载");
            }
            wb_shell::tray::TrayOutcome::Skipped => {}
            wb_shell::tray::TrayOutcome::Failed { code, .. } => {
                self.note("托盘", &format!("explorer 重启后重挂失败（错误码 {code}）"));
            }
        }
    }

    /// 写一行运行日志。**不取共享锁**：日志只依赖产品身份。
    fn note(&self, tag: &str, line: &str) {
        logging::note("shadebar.log", tag, line);
    }
}

/// 页面的中文名，只用于日志。
fn view_name(view: ui::WindowView) -> &'static str {
    match view {
        ui::WindowView::Main => "功能页",
        ui::WindowView::Settings => "设置页",
    }
}

/// 打印 `产品名 v版本`。
fn print_version(id: &ProductIdentity) -> ExitCode {
    println!("{} v{}", id.full_name(), VERSION);
    ExitCode::from(EXIT_OK)
}

/// 打印命令行用法。
fn print_usage(id: &ProductIdentity) -> ExitCode {
    println!("{} v{}", id.full_name(), VERSION);
    println!("Usage:");
    println!("  --version, -V              print version and exit");
    println!("  --ui                       open the settings window");
    println!("  --verify fast|full|endpoints [dir]   evidence capture (verify build only)");
    println!("  (no args)                  single instance + tray resident");
    println!("当前身份: {}（数据目录 {}）", id.full_name(), id.data_dir);
    ExitCode::from(EXIT_OK)
}

/// 真机取证入口（**仅 `verify` 特性下编译**）。
#[cfg(feature = "verify")]
fn run_verify(args: &mut impl Iterator<Item = std::ffi::OsString>) -> ExitCode {
    use std::path::PathBuf;
    let profile = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("fast") => engine::evidence::VerifyProfile::Fast,
        Some("full") => engine::evidence::VerifyProfile::Full,
        Some("endpoints") => engine::evidence::VerifyProfile::Endpoints,
        _ => return ExitCode::from(EXIT_USAGE),
    };
    let out_dir = args
        .next()
        .map_or_else(|| PathBuf::from("evidence/t04"), PathBuf::from);
    let opts = engine::evidence::VerifyOptions { out_dir, profile };
    match engine::evidence::run(&opts) {
        Ok(report) => {
            let obtained = report.items.iter().filter(|i| i.obtained).count();
            println!(
                "T04 verify done: {obtained}/{} obtained; summary={}",
                report.items.len(),
                report.summary_path.display()
            );
            ExitCode::from(EXIT_OK)
        }
        Err(e) => {
            eprintln!("verify failed: {e}");
            ExitCode::from(EXIT_RUNTIME)
        }
    }
}

// `MENU_ID_BASE` 供托盘菜单范围自检；这里显式引用一次，避免"只在测试里用到"。
const _: u32 = crate::tray::MENU_ID_BASE;

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core::identity::BARWRIGHT;

    #[test]
    fn version_comes_from_own_crate() {
        assert_eq!(VERSION, "1.5.6");
        assert_ne!(VERSION, wb_core::VERSION, "产品版本不得等于家族库版本");
    }

    #[test]
    fn version_line_uses_identity_full_name() {
        assert_eq!(
            format!("{} v{}", SHADEBAR.full_name(), VERSION),
            "随影 ShadeBar v1.5.6"
        );
    }

    #[test]
    fn window_class_and_mutex_are_product_specific() {
        assert_eq!(MAIN_WINDOW_CLASS, "ShadeBar.MainWindow");
        assert_ne!(MAIN_WINDOW_CLASS, "BarWright.MainWindow");
        assert_ne!(SHADEBAR.mutex, BARWRIGHT.mutex);
        assert_ne!(SHADEBAR.data_dir, BARWRIGHT.data_dir);
    }

    /// 挂起单击的令牌必须落在命令号低 16 位内，且不与菜单命令重叠。
    #[test]
    fn tray_single_command_range_is_valid() {
        let last = crate::tray::MENU_ID_BASE + 3;
        assert!(last < CMD_TRAY_SINGLE_BASE, "菜单命令不得与定时器命令重叠");
        assert!(CMD_TRAY_SINGLE_BASE + TRAY_TOKEN_MASK <= 0xFFFF, "必须落在低 16 位");
        assert_eq!(CMD_QUIT, MENU_EXIT);
    }
}
