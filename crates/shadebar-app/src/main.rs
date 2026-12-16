//! 随影 ShadeBar —— 进程入口。
//!
//! # 现在有什么
//!
//! * 双击 = 单实例常驻托盘；第二次双击只唤醒既有实例并打开设置；
//! * **一个 Tauri 窗口**，跑在独立线程上，与栏匠共用同一套前端；窗口内分两页：
//!   功能页（颜色自适应）与设置页（通用 / 外观 / 关于）；
//! * 着色本体在 `wb-recolor`，本 crate 只做载荷释放与设置换算（`recolor.rs`）；
//! * 配置默认落在**程序所在目录**（用户可改），日志落同目录；
//! * `--version` / `--main` / `--settings` / `--status` / `--check-update` / `--help`
//!   与栏匠保持一致；`--verify` 仍只在 `verify` 特性下编译。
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
mod storage;
mod tray;
mod ui;
mod update;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::HWND;

use wb_core::identity::{self, ProductIdentity, SHADEBAR};
use wb_settings::Settings;
use wb_shell::host::{self, Host, HostAction, HostHwnd, HostMessage};
use wb_shell::single_instance;
use wb_shell::tray::{is_left_double_click, tray_click_plan, TrayClickPlan, TRAY_RBUTTONUP};
use wb_shell::{logging, session};
use wb_ui::{Window, WindowSpec};

use crate::ipc_server::MAIN_WINDOW_CLASS;
use crate::tray::{TrayIcon, MENU_EXIT, MENU_MAIN, MENU_OPEN, MENU_VERSION};

/// 随影产品版本。**唯一来源是本 crate 的 `Cargo.toml` 的 `[package] version`**。
///
/// 刻意**不用** `wb_core::VERSION`：那是家族共享库的版本，与产品版本是两个东西。
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 退出命令。托盘「退出」与窗口「关闭时退出」都走这一条路径。
///
/// 窗口线程的 `request_quit` 也投递这条命令（见 `ui::WindowHost`），
/// 所以它对 crate 内可见。
pub(crate) const CMD_QUIT: u32 = MENU_EXIT;

/// 正常退出。
const EXIT_OK: u8 = 0;
/// 未知参数。
const EXIT_USAGE: u8 = 2;
/// 运行时失败（宿主窗口创建不出来）。
const EXIT_RUNTIME: u8 = 3;

fn main() -> ExitCode {
    // 更新助手分支必须在身份与单实例之前：助手与主进程是同一个产品，
    // 先抢互斥体会被当成"第二个实例"直接退出，安装包就永远等不到文件解锁。
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = update::run_helper_if_requested(&raw) {
        return code;
    }

    // 身份是第一件事：它决定互斥体与数据目录，晚于任何窗口做都不安全。
    if let Err(e) = identity::init(&SHADEBAR) {
        eprintln!("identity init failed: {e}");
    }
    let id = identity::current();

    let mut args = std::env::args_os().skip(1);
    match args.next() {
        // 无参数 = 用户手动启动：**一定**打开主界面（「启动时最小化」只管开机自启）。
        None => run_app(id, None, false),
        Some(raw) => match raw.to_str() {
            Some("--version" | "-V") => print_version(id),
            Some("--help" | "-h" | "/?") => print_usage(id),
            // 由注册表 Run 项调用（开机自启）：这时才允许按「启动时最小化」只留托盘。
            Some("--autostart") => run_app(id, None, true),
            // 直接打开主界面；预览脚本与「只看主界面」的快捷方式用。
            Some("--main") => run_app(id, Some(ui::WindowView::Main), false),
            // 直接打开设置页；参数名与栏匠一致，快捷方式可以照抄。
            Some("--settings") => run_app(id, Some(ui::WindowView::Settings), false),
            Some("--status") => print_status(id),
            Some("--check-update") => print_update(),
            #[cfg(feature = "verify")]
            Some("--verify") => run_verify(&mut args),
            _ => ExitCode::from(EXIT_USAGE),
        },
    }
}

/// 常驻形态：单实例守卫 → 宿主窗口 → 托盘 → 消息循环。
///
/// `open_view` 有值时启动完就打开对应窗口；无参数与 `--autostart` 走 [`startup_view`]。
fn run_app(
    id: &'static ProductIdentity,
    open_view: Option<ui::WindowView>,
    autostart_launch: bool,
) -> ExitCode {
    // 守卫必须活到消息循环结束；提前 drop 等于放弃单实例。
    let Some(_guard) = single_instance::acquire(id.mutex) else {
        // 第二实例：唤醒既有实例后立即退出。
        let _ = single_instance::activate_existing(MAIN_WINDOW_CLASS, host::ACTIVATE_MSG);
        return ExitCode::from(EXIT_OK);
    };

    // 数据目录必须早于配置与日志：`App::start` 会读配置，晚一步就会读到旧位置。
    // 与栏匠共用同一份策略（注册表指针 → exe 目录 → 回退，并迁移旧目录）。
    storage::prepare();
    // 通知归属身份：绑定产品 AUMID + 稳定图标，通知左上角才显示白底软件图标。
    let _ = wb_shell::notify_identity::register(id.app_id, &id.full_name());
    // 日志超上限就归档（只在启动做：运行中换文件会让一键预览的实时跟随断掉）。
    logging::rotate_on_start(storage::POLICY.log_file);
    // 崩溃留证据：release 是 panic=abort，钩子是崩溃前唯一能写日志的地方。
    logging::install_panic_hook(storage::POLICY.log_file);
    // 上次没正常退出就在这里留一条日志，并清掉写了一半的临时文件；
    // 任务栏颜色与标签由载荷的 5 秒心跳看门狗兜底还原（`crates/shadebar-inject/src/worker.rs`）。
    let _session = session::begin(storage::POLICY.log_file, VERSION);

    let mut app = App::start(id);
    let Some(host) = Host::create(MAIN_WINDOW_CLASS) else {
        app.note("启动", "宿主窗口创建失败，退出");
        return ExitCode::from(EXIT_RUNTIME);
    };
    app.hwnd = Some(host.hwnd());
    app.ensure_tray();
    app.reconcile_autostart();
    app.apply_color();
    app.start_update_check();

    // 窗口必须在消息循环**之前**开：`Host::run` 一旦进去就不再返回。
    // 无参数启动：只有**开机自启**那次才允许按「启动时最小化」只留托盘。
    let view = startup_view(open_view, autostart_launch, app.lock().start_minimized());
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
    /// 托盘单击是否正等待双击判定窗口结束。
    single_click_pending: bool,
}

impl App {
    /// 加载配置、写启动日志。此时还没有窗口。
    fn start(id: &'static ProductIdentity) -> Self {
        let (cfg, outcome) = config::load();
        let app = Self {
            id,
            hwnd: None,
            tray: None,
            runtime: Arc::new(Mutex::new(ui::Runtime::new(id, cfg))),
            window: None,
            single_click_pending: false,
        };
        if let config::LoadOutcome::Corrupt { backup } = outcome {
            let kept = backup.map_or_else(|| "改名失败".to_string(), |p| p.display().to_string());
            app.note(
                "配置",
                &format!("配置文件损坏，已回退默认值（备份：{kept}）"),
            );
        }
        app.note(
            "启动",
            &format!("{} v{}，常驻托盘", id.full_name(), VERSION),
        );
        app
    }

    /// 启动时在后台查一次更新。失败静默写进状态，不打断启动、不弹窗。
    ///
    /// 放在独立线程：网络最慢时要等几秒，主线程在这期间要挂托盘、开窗口。
    fn start_update_check(&self) {
        let runtime = Arc::clone(&self.runtime);
        let _ = std::thread::Builder::new()
            .name(String::from("sb-update-check"))
            .spawn(move || {
                let status = update::check(VERSION, update::is_installed());
                let mut rt = runtime.lock().unwrap_or_else(|e| e.into_inner());
                rt.set_update(status);
            });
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
            HostMessage::Timer(id) => {
                self.on_timer(id);
                HostAction::Continue
            }
        }
    }

    fn on_command(&mut self, cmd: u32) -> HostAction {
        match cmd {
            MENU_MAIN => {
                self.open_view(ui::WindowView::Main);
                HostAction::Continue
            }
            MENU_OPEN => {
                self.open_view(ui::WindowView::Settings);
                HostAction::Continue
            }
            MENU_EXIT => self.quit(),
            MENU_VERSION => HostAction::Continue,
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

    /// 托盘左键事件：分别按「左键单击托盘图标」「左键双击托盘图标」两项设置执行。
    ///
    /// legacy 托盘消息在一次双击里会先送一次 `LBUTTONUP`，所以单击打开、
    /// 双击无操作时要把单击挂起等过双击间隔；双击到达就取消挂起、不动作。
    fn on_tray(&mut self, event: u32) {
        if event == TRAY_RBUTTONUP {
            self.cancel_pending_click();
            self.show_menu();
            return;
        }
        let (single_open, double_open) = {
            let rt = self.lock();
            (
                rt.tray_single_action() == wb_ui::app_settings::TrayAction::Open,
                rt.tray_double_action() == wb_ui::app_settings::TrayAction::Open,
            )
        };
        let plan = tray_click_plan(single_open, double_open, event);
        if is_left_double_click(event) {
            self.cancel_pending_click();
        }
        match plan {
            TrayClickPlan::Open => self.open_remembered(),
            TrayClickPlan::DeferSingle => {
                self.single_click_pending = true;
                if let Some(hwnd) = self.hwnd {
                    host::start_timer(
                        hwnd,
                        host::TRAY_CLICK_TIMER_ID,
                        host::double_click_interval_ms(),
                    );
                }
            }
            TrayClickPlan::Nothing => {}
        }
    }

    /// 单击延迟到期：执行挂起的「打开软件界面」。
    fn on_timer(&mut self, timer_id: u32) {
        if timer_id as usize == host::TRAY_CLICK_TIMER_ID && self.single_click_pending {
            self.single_click_pending = false;
            self.open_remembered();
        }
    }

    /// 取消挂起的单击动作与计时器。
    fn cancel_pending_click(&mut self) {
        self.single_click_pending = false;
        if let Some(hwnd) = self.hwnd {
            host::stop_timer(hwnd, host::TRAY_CLICK_TIMER_ID);
        }
    }

    /// 弹出托盘右键菜单。
    fn show_menu(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        TrayIcon::show_menu(HWND(hwnd.0));
    }

    /// 打开窗口。只有一个窗口：已开就只叫到前面，并按需切页。
    fn open_view(&mut self, view: ui::WindowView) {
        self.cancel_pending_click();
        if let Some(window) = &self.window {
            window.show_page(view.as_str());
            return;
        }
        self.create_window(view);
    }

    /// 托盘「打开软件界面」：已存在的窗口只显示/聚焦，**不切页**——
    /// 前端保留隐藏前的页面与所在节；还没有窗口（如开机自启只留托盘）时默认主界面。
    fn open_remembered(&mut self) {
        self.cancel_pending_click();
        if let Some(window) = &self.window {
            window.show();
            return;
        }
        self.create_window(ui::WindowView::Main);
    }

    /// 首次创建窗口；`view` 是前端加载后首先落到哪一页。
    fn create_window(&mut self, view: ui::WindowView) {
        let host = Arc::new(ui::WindowHost::new(
            Arc::clone(&self.runtime),
            self.hwnd.map(|h| h.0 as isize),
        ));
        host.set_next_page(view);
        let host_dyn: Arc<dyn wb_ui::UiHost> = host;
        match Window::open(host_dyn, WindowSpec::new(self.id.full_name())) {
            Ok(window) => {
                self.window = Some(window);
                self.note("窗口", &format!("窗口已打开（{}）", view_name(view)));
            }
            Err(e) => self.note("窗口", &format!("窗口打不开：{e}")),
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
            if !self.lock().settings.app.autostart {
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

/// 打印命令行用法。文案与栏匠同一套，只替换产品名与本产品没有的参数。
fn print_usage(id: &ProductIdentity) -> ExitCode {
    println!("{}", help_text(id));
    ExitCode::from(EXIT_OK)
}

/// `--status`：打印身份、数据目录与关键开关。
///
/// 格式与栏匠逐行对齐；任务栏相关项是栏匠独有的功能，这里不输出。
fn print_status(id: &ProductIdentity) -> ExitCode {
    // 先按真实策略定位数据目录（含首次启动的旧目录清理），再读配置。
    let dir = storage::prepare();
    let (cfg, _) = config::load();
    for line in status_lines(id, &dir.display().to_string(), &cfg) {
        println!("{line}");
    }
    ExitCode::from(EXIT_OK)
}

/// `--status` 的输出行。纯函数，便于单测锁死格式。
fn status_lines(id: &ProductIdentity, data_dir: &str, cfg: &Settings) -> Vec<String> {
    vec![
        format!("产品        : {}", id.full_name()),
        format!("版本        : v{VERSION}"),
        String::from("启动形态    : 常驻托盘 + 单窗口（功能页 / 设置页）"),
        format!("数据目录    : {}", with_trailing_separator(data_dir)),
        format!("单实例互斥体: {}", id.mutex),
        format!("激活管道    : {}", id.activate_pipe),
        format!(
            "着色        : 总开关={}",
            on_off_text(cfg.color.get(wb_recolor::settings::ColorSwitch::Enabled))
        ),
    ]
}

/// 目录展示形态：统一以 `\` 结尾，`--status` 与窗口里的写法不会分叉。
fn with_trailing_separator(dir: &str) -> String {
    if dir.ends_with('\\') {
        dir.to_string()
    } else {
        format!("{dir}\\")
    }
}

fn on_off_text(value: bool) -> &'static str {
    if value {
        "开"
    } else {
        "关"
    }
}

/// `--check-update`：不打开窗口，查一次更新（会联网）。
fn print_update() -> ExitCode {
    let status = update::check(VERSION, update::is_installed());
    for line in update_lines(&status) {
        println!("{line}");
    }
    ExitCode::from(EXIT_OK)
}

/// `--check-update` 的输出行。纯函数，不联网的部分可单测。
fn update_lines(status: &update::Status) -> Vec<String> {
    let info = update::to_info(status);
    let latest = info
        .latest
        .map_or_else(|| String::from("—"), |v| format!("v{v}"));
    let installed = if info.installed { "是" } else { "否" };
    let mut lines = vec![
        format!("更新状态    : {}", info.state),
        format!("当前版本    : v{}", info.current),
        format!("最新版本    : {latest}"),
        format!("安装版      : {installed}"),
        format!(
            "可一键安装  : {}",
            if info.can_install { "是" } else { "否" }
        ),
    ];
    if let Some(note) = info.note {
        lines.push(format!("说明        : {note}"));
    }
    lines
}

/// `--help` 的全文。纯函数，便于测试断言"用法里列出了所有支持的参数"。
/// 启动时该开哪个窗口。
///
/// 显式参数（`--main` / `--settings`）永远优先；无参数时只有**开机自启**那一次才看
/// 「启动时最小化」开关——用户手动双击 exe，开关开不开都必须看到主界面
/// （2026-12-08 用户要求）。
fn startup_view(
    explicit: Option<ui::WindowView>,
    autostart_launch: bool,
    start_minimized: bool,
) -> Option<ui::WindowView> {
    explicit.or(if autostart_launch && start_minimized {
        None
    } else {
        Some(ui::WindowView::Main)
    })
}

fn help_text(id: &ProductIdentity) -> String {
    format!(
        "{name} v{version}\n\
         \n\
         Windows 11 任务栏着色工具（常驻托盘：左键单击/双击动作可在设置里分别选择；右键打开菜单）。\n\
         \n\
         用法:\n\
         \x20 shadebar-app             启动并常驻托盘\n\
         \x20 shadebar-app --main      启动并直接进入功能页（预览脚本用）\n\
         \x20 shadebar-app --settings  启动并直接进入设置页（适合做快捷方式）\n\
         \x20 shadebar-app --autostart 由开机自启调用：按「启动时最小化」只留托盘\n\
         \x20 shadebar-app --version   打印产品名与版本\n\
         \x20 shadebar-app --status    打印数据目录 / 互斥体 / 管道名 / 关键开关\n\
         \x20 shadebar-app --check-update  查一次更新（联网，不打开窗口）\n\
         \x20 shadebar-app --help      打印本说明\n\
         \n\
         当前身份: {full}（数据目录 {data_dir}）",
        name = id.full_name(),
        version = VERSION,
        full = id.full_name(),
        data_dir = id.data_dir,
    )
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
        // 只校验形态与来源：版本取自本 crate 的 CARGO_PKG_VERSION。
        // 不再断言"必须不等于家族库版本"——两者恰好同号是合法巧合（1.6.0）。
        assert!(
            wb_shell::update::parse_version(VERSION).is_some(),
            "产品版本必须是 x.y.z，实际 {VERSION}"
        );
    }

    #[test]
    fn version_line_uses_identity_full_name() {
        let line = format!("{} v{}", SHADEBAR.full_name(), VERSION);
        assert!(line.starts_with("随影 ShadeBar v"), "产品名不对：{line}");
        assert!(line.ends_with(VERSION), "版本号不对：{line}");
    }

    #[test]
    fn window_class_and_mutex_are_product_specific() {
        assert_eq!(MAIN_WINDOW_CLASS, "ShadeBar.MainWindow");
        assert_ne!(MAIN_WINDOW_CLASS, "BarWright.MainWindow");
        assert_ne!(SHADEBAR.mutex, BARWRIGHT.mutex);
        assert_ne!(SHADEBAR.data_dir, BARWRIGHT.data_dir);
    }

    /// 命令行内容与栏匠同一套：设置页参数同名，帮助里列出全部支持的参数。
    /// 启动形态：「启动时最小化」只在开机自启时生效，手动启动一律开主界面。
    #[test]
    fn startup_view_minimizes_only_on_autostart() {
        use crate::ui::WindowView::{Main, Settings};
        // 手动启动：开关不管怎么设，都要看到主界面。
        assert_eq!(startup_view(None, false, true), Some(Main));
        assert_eq!(startup_view(None, false, false), Some(Main));
        // 开机自启：按开关决定（开 = 只留托盘）。
        assert_eq!(startup_view(None, true, true), None);
        assert_eq!(startup_view(None, true, false), Some(Main));
        // 显式参数永远优先，自启与开关都不影响。
        assert_eq!(startup_view(Some(Settings), true, true), Some(Settings));
        assert_eq!(startup_view(Some(Main), false, true), Some(Main));
    }

    #[test]
    fn help_lists_every_supported_flag() {
        let text = help_text(&SHADEBAR);
        for flag in [
            "--main",
            "--settings",
            "--autostart",
            "--version",
            "--status",
            "--check-update",
            "--help",
        ] {
            assert!(text.contains(flag), "帮助里漏了 {flag}");
        }
    }

    /// `--status` 必须能答出"我是谁、数据在哪、着色开没开"。
    #[test]
    fn status_lines_expose_identity_and_data_dir() {
        let cfg = config::defaults();
        let lines = status_lines(&SHADEBAR, "C:\\ShadeBar", &cfg);
        assert!(lines.iter().any(|l| l.contains(&SHADEBAR.full_name())));
        assert!(lines.iter().any(|l| l.contains("C:\\ShadeBar\\")));
        assert!(lines.iter().any(|l| l.contains(SHADEBAR.mutex)));
        assert!(lines.iter().any(|l| l.starts_with("着色")));
    }

    /// 托盘命令必须落在低 16 位，且退出项与菜单 ID 对齐。
    #[test]
    fn tray_menu_commands_are_valid() {
        assert_eq!(MENU_MAIN, crate::tray::MENU_ID_BASE);
        let fits_menu = MENU_VERSION < 0xFFFF;
        assert!(fits_menu);
        assert_eq!(CMD_QUIT, MENU_EXIT);
    }
}
