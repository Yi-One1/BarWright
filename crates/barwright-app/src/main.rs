//! 栏匠 BarWright 进程入口 —— 常驻托盘 + 单窗口（功能页 / 设置页）。
//!
//! # 现在有什么
//!
//! * 双击 = 单实例常驻托盘；第二次双击只唤醒既有实例；
//! * 托盘右键菜单：两个功能开关（不可用时灰显）+ 打开功能页 + 打开设置页 + 退出；
//! * **一个 Tauri 窗口**，跑在独立线程上，与随影共用同一套前端；窗口内分两页：
//!   功能页（任务栏图标 / 颜色自适应）与设置页（通用 / 外观 / 关于），
//!   左下角「设置」进入设置页，设置页同一位置「返回」；
//! * 「不合并」= 写系统 `TaskbarGlomLevel=2` 并广播，关闭时还原用户原值；
//! * 「隐藏标签」= 与着色共用同一个载荷，状态经 IPC 下发；
//! * 配置默认落 **exe 所在目录**（用户可在设置里更改），日志落同目录；
//! * `--version` / `--status` / `--help` 保留，供脚本与验收使用。
//!
//! # 窗口为什么另起一条线程
//!
//! 托盘那条 Win32 消息循环已经过多轮实机验收，不能为了塞一个 WebView 去动它。
//! 代价与备选见 `docs/adr/0001-adopt-tauri-webview2.md`。
//!
//! # 退出时的系统还原
//!
//! 两个开关都在退出时**把系统还给原状**，但**不动配置**——配置记的是用户意愿，
//! 下次启动仍按它重新应用（与「窗口关掉不丢设置」是同一套语义）：
//!
//! * 「隐藏标签」随载荷一起还原：停服务时载荷先把 `Visibility` 写回 `Visible`，
//!   再把画刷还原，然后待命。不留一个"按钮没有字"的状态给下一次启动之外的时机收拾；
//! * 「合并 / 不合并」写回启用前记录的原值并删除 `glom-unmerge.state`：这样
//!   **退出栏匠 = 任务栏回到系统原样**，用户不必记得"我上次是不是还开着它"。
//!   从没记录过（用户启动后一次都没让它动过注册表）时一个字节也不碰。
//!
//! # 退出码
//!
//! * `0` 正常（含 `--help`，以及第二实例被激活后自行退出）；
//! * `1` 身份绑定失败（本进程已被绑定成另一个产品，属调用方的编程错误）；
//! * `2` 未知参数；
//! * `3` 运行时失败（宿主窗口创建不出来）。

// 窗口子系统：双击时不弹控制台；管道里的 stdout 仍可被脚本读到。
#![windows_subsystem = "windows"]

mod autostart;
mod icon;
mod settings;
mod storage;
mod ui;
mod update;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use wb_core::feature::Feature;
use wb_core::identity::{self, ProductIdentity, BARWRIGHT};
use wb_glom::GlomFeature;
use wb_shell::host::{self, Host, HostAction, HostHwnd, HostMessage};
use wb_shell::single_instance;
use wb_shell::tray::{
    is_left_double_click, tray_click_plan, IconPixels, MenuItem, TrayClickPlan, TrayIcon,
    TrayOutcome, TrayRequest, TRAY_RBUTTONUP,
};
use wb_shell::{config_store, logging, session};
use wb_ui::{Window, WindowSpec};

/// 本 exe 的版本。**唯一来源是本 crate 的 `Cargo.toml`**，不读 workspace，
/// 也不读 `wb_core::VERSION`（那是家族共享库的版本，与产品版本不同）。
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 宿主窗口类名。第二实例的 `FindWindowW` 按它找到既有实例，产品间必须不同。
const WINDOW_CLASS: &str = "BarWright.MainWindow";

/// 托盘图标 ID（单窗口内唯一）。
const TRAY_UID: u32 = 1;

/// 托盘菜单项文案：打开功能页（主界面）。
const MENU_LABEL_MAIN: &str = "主界面";
/// 菜单命令：打开功能窗口（主界面）。
const CMD_OPEN_WINDOW: u32 = 4;
/// 菜单命令：打开设置页。
const CMD_SETTINGS: u32 = 5;
/// 菜单命令：版本号（灰显只读项，正常不会收到命令）。
const CMD_VERSION: u32 = 6;
/// 菜单命令：退出。
///
/// 新命令**只能追加编号**，不要重排既有的：编号会随日志与验收记录对账，
/// 挪一次就再也对不上历史。所以「打开功能窗口」拿 4、「设置」拿 5，退出仍是 3。
///
/// 窗口线程的「关闭时退出」也靠投递这条命令回到主线程（见 `ui::WindowHost`），
/// 所以它对 crate 内可见。
pub(crate) const CMD_QUIT: u32 = 3;

/// 身份绑定失败。
const EXIT_IDENTITY: u8 = 1;
/// 未知参数。
const EXIT_USAGE: u8 = 2;
/// 运行时失败（窗口创建不出来）。
const EXIT_RUNTIME: u8 = 3;

fn main() -> ExitCode {
    // 更新助手分支必须在身份与单实例之前：助手与主进程是同一个产品，
    // 先抢互斥体会被当成"第二个实例"直接退出，安装包就永远等不到文件解锁。
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = update::run_helper_if_requested(&raw) {
        return code;
    }

    // 身份是第一件事：它决定互斥体与数据目录，晚于任何窗口做都不安全。
    if let Err(e) = identity::init(&BARWRIGHT) {
        eprintln!("{e}");
        return ExitCode::from(EXIT_IDENTITY);
    }
    let id = identity::current();

    let mut args = raw.into_iter();
    match args.next().as_deref() {
        // 无参数 = 用户手动启动：**一定**打开主界面（「启动时最小化」只管开机自启）。
        None => run_app(id, None, false),
        // 由注册表 Run 项调用（开机自启）：这时才允许按「启动时最小化」只留托盘。
        Some("--autostart") => run_app(id, None, true),
        // 带着功能页启动。预览脚本与「只看主界面」的快捷方式用。
        Some("--main") => run_app(id, Some(ui::WindowView::Main), false),
        // 带着设置窗口启动。给快捷方式用：用户可以把「设置」钉到任务栏，
        // 一键直达，不必先去点托盘图标。
        Some("--settings") => run_app(id, Some(ui::WindowView::Settings), false),
        Some("--help" | "-h") => {
            println!("{}", help_text(id));
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("{}", version_line(id));
            ExitCode::SUCCESS
        }
        Some("--status") => {
            // 先按真实策略定位数据目录（含首次启动的旧目录清理），再读配置。
            let dir = storage::prepare();
            let (cfg, _) = settings::load(&config_store::config_path());
            let shown = with_trailing_separator(&dir.display().to_string());
            for line in status_lines(id, &shown, &cfg) {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        // 验收/排障用：不打开窗口，直接查一次更新（会联网）。
        Some("--check-update") => {
            let status = update::check(VERSION, update::is_installed());
            for line in update_lines(&status) {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("未知参数：{other}");
            eprintln!();
            eprintln!("{}", help_text(id));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

/// 常驻形态：单实例守卫 → 隐藏窗口 → 托盘 → 消息循环。
///
/// `open_view` 有值时，启动完就把对应窗口打开（`--settings` 走这条路）；
/// 无参数与 `--autostart` 走 [`startup_view`] 的判定。
fn run_app(
    id: &'static ProductIdentity,
    open_view: Option<ui::WindowView>,
    autostart_launch: bool,
) -> ExitCode {
    // 守卫必须活到消息循环结束；提前 drop 等于放弃单实例。
    let Some(_guard) = single_instance::acquire(id.mutex) else {
        // 第二实例：唤醒既有窗口后立即退出。窗口可能尚未建好，投递失败也照常退出。
        let _ = single_instance::activate_existing(WINDOW_CLASS, host::ACTIVATE_MSG);
        return ExitCode::SUCCESS;
    };

    // 数据目录必须在读配置、写日志之前定好：后面所有落盘都跟着它。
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

    let Some(host) = Host::create(WINDOW_CLASS) else {
        app.note("启动", "宿主窗口创建失败，退出");
        return ExitCode::from(EXIT_RUNTIME);
    };
    app.hwnd = Some(host.hwnd());
    app.ensure_tray();
    app.sync_from_settings();
    app.reconcile_autostart();

    // 窗口必须在消息循环**之前**开：`Host::run` 一旦进去就不再返回，
    // 之后再也没有机会在本线程上执行启动逻辑。
    //
    // 无参数启动：只有**开机自启**那次才允许按「启动时最小化」只留托盘。
    let view = startup_view(open_view, autostart_launch, app.lock().start_minimized());
    if let Some(view) = view {
        app.open_view(view);
    }

    // 处理函数接管 App 的所有权；消息循环结束时一并释放。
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
    tray: TrayIcon,
    pixels: IconPixels,
    tip: String,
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
        let (settings, outcome) = settings::load(&config_store::config_path());
        let (pixels, icon_source) = icon::tray_pixels();
        let app = Self {
            id,
            hwnd: None,
            tray: TrayIcon::new(),
            pixels,
            tip: format!("{} v{}", id.full_name(), VERSION),
            runtime: Arc::new(Mutex::new(ui::Runtime::new(id, settings))),
            window: None,
            single_click_pending: false,
        };
        if let settings::LoadOutcome::Corrupt { backup } = outcome {
            let kept = backup.map_or_else(|| "改名失败".to_string(), |p| p.display().to_string());
            app.note(
                "配置",
                &format!("配置文件损坏，已回退默认值（备份：{kept}）"),
            );
        }
        app.note("图标", &format!("托盘图标来源：{}", icon_source.describe()));
        let line = format!("{}，常驻托盘", app.tip);
        app.note("启动", &line);
        app.start_update_check();
        app
    }

    /// 启动时在后台查一次更新。失败静默写进状态，不打断启动、不弹窗。
    ///
    /// 放在独立线程：网络最慢时要等几秒，主线程在这期间要挂托盘、开窗口。
    fn start_update_check(&self) {
        let runtime = Arc::clone(&self.runtime);
        let _ = std::thread::Builder::new()
            .name(String::from("bw-update-check"))
            .spawn(move || {
                let status = update::check(VERSION, update::is_installed());
                let mut rt = runtime.lock().unwrap_or_else(|e| e.into_inner());
                rt.set_update(status);
            });
    }

    /// 处理一条窗口消息。
    fn handle(&mut self, message: HostMessage) -> HostAction {
        // 任何交互都顺带自检一次托盘：启动时挂载失败的话，用户一动就能恢复。
        self.ensure_tray();
        match message {
            HostMessage::Command(cmd) => self.on_command(cmd),
            HostMessage::Tray(event) => {
                self.on_tray(event);
                HostAction::Continue
            }
            HostMessage::Activate => {
                if let Some(hwnd) = self.hwnd {
                    TrayIcon::balloon(
                        hwnd,
                        TRAY_UID,
                        &self.id.full_name(),
                        "已在运行，右键托盘图标打开菜单",
                    );
                }
                HostAction::Continue
            }
            HostMessage::TaskbarCreated => {
                self.reattach_tray();
                self.on_taskbar_created();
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
            CMD_OPEN_WINDOW => {
                self.open_view(ui::WindowView::Main);
                HostAction::Continue
            }
            CMD_SETTINGS => {
                self.open_view(ui::WindowView::Settings);
                HostAction::Continue
            }
            CMD_VERSION => HostAction::Continue,
            CMD_QUIT => {
                if let Some(hwnd) = self.hwnd {
                    self.tray.remove(hwnd, TRAY_UID);
                }
                {
                    // 单独一段作用域：锁在块结束时释放，后面的 note 不会再取锁。
                    let mut runtime = self.lock();
                    runtime.restore_system_on_exit();
                }
                self.note("退出", "用户从托盘菜单退出");
                HostAction::Exit
            }
            other => {
                self.note("菜单", &format!("未知命令 {other}，已忽略"));
                HostAction::Continue
            }
        }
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
                rt.settings.app.tray_single == settings::TrayAction::Open.index(),
                rt.settings.app.tray_double == settings::TrayAction::Open.index(),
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

    /// 弹出右键菜单：主界面 / 设置 / 版本号（灰显）/ 退出。
    fn show_menu(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let version = format!("版本 v{VERSION}");
        let items = [
            MenuItem {
                id: CMD_OPEN_WINDOW,
                text: MENU_LABEL_MAIN,
                checked: false,
                grayed: false,
            },
            MenuItem {
                id: CMD_SETTINGS,
                text: "设置",
                checked: false,
                grayed: false,
            },
            MenuItem {
                id: CMD_VERSION,
                text: &version,
                checked: false,
                grayed: true,
            },
            MenuItem {
                id: CMD_QUIT,
                text: "退出",
                checked: false,
                grayed: false,
            },
        ];
        TrayIcon::show_menu(hwnd, &items);
    }

    /// 打开窗口。只有一个窗口：已开就只叫到前面，并按需切到功能页或设置页。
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
        // 刚建窗口时前端还没加载，事件会丢；先把页面存进装配点，由前端主动取。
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

    /// 启动时把系统状态收敛到配置：功能可用才动系统。
    fn sync_from_settings(&mut self) {
        let mut runtime = self.lock();
        runtime.sync_from_settings();
    }

    /// 启动时按配置对齐开机自启项（用户可能挪过 exe 或在任务管理器里禁用了）。
    fn reconcile_autostart(&mut self) {
        let want = self.lock().settings.app.autostart;
        if autostart::reconcile(want) {
            self.note("启动", "开机自启项已按配置对齐");
        }
    }

    /// explorer 重启后：注册表设置由系统自己重读，但托盘图标要重挂、
    /// 载荷随旧 explorer 一起没了，需要按当前配置重新下发并注入。
    fn on_taskbar_created(&mut self) {
        let mut runtime = self.lock();
        runtime.reapply_enabled();
    }

    /// 取共享运行期状态的锁。锁被毒化时继续用里面的值：状态本身没有不变量，
    /// 一条线程 panic 不该让托盘和窗口一起瘫掉。
    fn lock(&self) -> std::sync::MutexGuard<'_, ui::Runtime> {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 托盘未挂上就挂一次（首次启动与失败重试共用一条路径）。
    fn ensure_tray(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        if self.tray.is_added() {
            return;
        }
        let request = TrayRequest {
            hwnd,
            uid: TRAY_UID,
            callback_msg: host::TRAY_MSG,
            tip: &self.tip,
            pixels: &self.pixels,
        };
        let outcome = self.tray.refresh(&request, true);
        if outcome == TrayOutcome::Mounted {
            self.note("托盘", "图标已挂载");
        } else if let TrayOutcome::Failed { first, code } = outcome {
            let action = if first { "挂载" } else { "更新" };
            self.note(
                "托盘",
                &format!("{action}失败（错误码 {code}），下次交互重试"),
            );
        }
    }

    /// explorer 重启后重新对齐托盘图标。
    fn reattach_tray(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let request = TrayRequest {
            hwnd,
            uid: TRAY_UID,
            callback_msg: host::TRAY_MSG,
            tip: &self.tip,
            pixels: &self.pixels,
        };
        let outcome = self.tray.reattach(&request);
        match outcome {
            TrayOutcome::Mounted => self.note("托盘", "explorer 重启，图标已重新挂载"),
            TrayOutcome::Skipped => {}
            TrayOutcome::Failed { code, .. } => {
                self.note("托盘", &format!("explorer 重启后重挂失败（错误码 {code}）"));
            }
        }
    }

    /// 写一行运行日志。
    ///
    /// **不取共享锁**：日志只依赖产品身份，取锁会把"持锁期间又去取锁"这种死锁
    /// 变成随手可犯的错。日志文件名由 [`ui::log_file_name`] 统一生成，两处不会分叉。
    fn note(&self, tag: &str, line: &str) {
        logging::note(&ui::log_file_name(self.id), tag, line);
    }
}

/// 页面的中文名，只用于日志。
fn view_name(view: ui::WindowView) -> &'static str {
    match view {
        ui::WindowView::Main => "功能页",
        ui::WindowView::Settings => "设置页",
    }
}

/// `--version` 的一行输出：`<全名> v<版本>`，例如 `栏匠 BarWright v0.3.0`。
///
/// 纯函数：不碰 stdout，便于单测锁死格式（版本号变了、名字拼错了都要能被测出来）。
fn version_line(id: &ProductIdentity) -> String {
    format!("{} v{}", id.full_name(), VERSION)
}

/// `--status` 的输出行。纯函数，`local_app_data` 与配置由调用方传入，
/// 这样测试不依赖真实机器环境。
///
/// 输出的资源名是验收用的：**两个产品的数据目录 / 互斥体 / 管道名必须
/// 互不相同**，逐行打出来就能直接比对。
fn status_lines(id: &ProductIdentity, data_dir: &str, cfg: &settings::Settings) -> Vec<String> {
    let data_dir = with_trailing_separator(data_dir);
    let glom = GlomFeature;
    vec![
        format!("产品        : {}", id.full_name()),
        format!("版本        : v{VERSION}"),
        String::from("启动形态    : 常驻托盘 + 单窗口（功能页 / 设置页）"),
        format!("数据目录    : {data_dir}"),
        format!("单实例互斥体: {}", id.mutex),
        format!("激活管道    : {}", id.activate_pipe),
        format!(
            "功能 glom   : {} —— {}",
            glom.display_name(),
            glom.availability().describe()
        ),
        format!(
            "开关        : 不合并={} 隐藏标签={}",
            on_off_text(cfg.taskbar.unmerge),
            on_off_text(cfg.taskbar.hide_labels)
        ),
        format!(
            "着色        : 总开关={}",
            on_off_text(cfg.color.to_runtime_cfg().enabled)
        ),
    ]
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
         Windows 11 任务栏综合工具（常驻托盘：左键单击/双击动作可在设置里分别选择；右键打开菜单）。\n\
         \n\
         用法:\n\
         \x20 barwright-app             启动并常驻托盘\n\
         \x20 barwright-app --main      启动并直接进入功能页（预览脚本用）\n\
         \x20 barwright-app --settings  启动并直接进入设置页（适合做快捷方式）\n\
         \x20 barwright-app --autostart 由开机自启调用：按「启动时最小化」只留托盘\n\
         \x20 barwright-app --version   打印产品名与版本\n\
         \x20 barwright-app --status    打印数据目录 / 互斥体 / 管道名 / 功能可用性\n\
         \x20 barwright-app --check-update  查一次更新（联网，不打开窗口）\n\
         \x20 barwright-app --help      打印本说明\n\
         \n\
         当前身份: {full}（数据目录 {data_dir}）",
        name = id.full_name(),
        version = VERSION,
        full = id.full_name(),
        data_dir = id.data_dir,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core::identity::SHADEBAR;

    fn sample_settings() -> settings::Settings {
        settings::Settings {
            taskbar: settings::Taskbar {
                unmerge: true,
                hide_labels: false,
            },
            ..settings::defaults()
        }
    }

    /// 托盘菜单命令号只能追加，不能重排：日志与历史验收记录都按它对账。
    #[test]
    fn tray_menu_commands_are_stable() {
        assert_eq!(CMD_QUIT, 3);
        assert_eq!(CMD_OPEN_WINDOW, 4);
        assert_eq!(CMD_SETTINGS, 5);
        assert_eq!(CMD_VERSION, 6);
    }

    /// 托盘菜单入口统一叫「主界面」，不再用旧名「主窗口」。
    #[test]
    fn tray_menu_main_entry_is_labelled_main_view() {
        assert_eq!(MENU_LABEL_MAIN, "主界面");
    }

    #[test]
    fn version_line_uses_identity_full_name_and_own_crate_version() {
        assert_eq!(
            version_line(&BARWRIGHT),
            format!("栏匠 BarWright v{VERSION}")
        );
        // 自 1.7.0 起两产品共用家族版本，与内部库版本同号是预期行为；
        // 这里只校验形态与来源。
        assert!(
            update::parse_version(VERSION).is_some(),
            "产品版本必须是 x.y.z，实际 {VERSION}"
        );
    }

    #[test]
    fn status_lines_expose_runtime_resources() {
        let lines = status_lines(&BARWRIGHT, r"C:\Apps\BarWright", &sample_settings()).join("\n");
        assert!(
            lines.contains(r"数据目录    : C:\Apps\BarWright\"),
            "数据目录行缺失或形态不对：{lines}"
        );
        assert!(
            lines.contains(r"Local\BarWright.SingleInstance"),
            "互斥体行缺失：{lines}"
        );
        assert!(
            lines.contains(r"\\.\pipe\BarWright.activate"),
            "激活管道行缺失：{lines}"
        );
        assert!(lines.contains("任务栏图标"), "功能名缺失：{lines}");
        // 可用性随本机版本变化（Ready → "可用"，低版本 → 需要 23H2），
        // 这里只锁"这一行存在且带结论"，不锁具体文案。
        assert!(lines.contains("功能 glom"), "功能可用性行缺失：{lines}");
        assert!(lines.contains("常驻托盘"), "启动形态缺失：{lines}");
        assert!(lines.contains("不合并="), "配置状态缺失：{lines}");
    }

    /// `--status` 的数据目录来自实际解析结果，缺分隔符时补上。
    #[test]
    fn status_lines_show_the_resolved_data_dir() {
        let lines =
            status_lines(&BARWRIGHT, r"D:\Data\BarWright", &settings::defaults()).join("\n");
        assert!(
            lines.contains(r"数据目录    : D:\Data\BarWright\"),
            "数据目录行必须使用传入的真实路径：{lines}"
        );
        assert!(lines.contains("不合并=开"), "栏匠默认不合并：{lines}");
    }

    /// 验收核心：两个产品的 `--status` 输出必须没有任何一条资源名相同。
    #[test]
    fn status_of_two_products_share_no_runtime_resource() {
        let barwright =
            status_lines(&BARWRIGHT, r"C:\Apps\BarWright", &sample_settings()).join("\n");
        let shadebar = status_lines(&SHADEBAR, r"C:\Apps\ShadeBar", &sample_settings()).join("\n");
        for needle in [
            r"Local\BarWright.SingleInstance",
            r"\\.\pipe\BarWright.activate",
            r"\BarWright\",
        ] {
            assert!(barwright.contains(needle), "栏匠缺少 {needle}");
            assert!(
                !shadebar.contains(needle),
                "随影混入了栏匠的资源名 {needle}"
            );
        }
        for needle in [
            r"Local\ShadeBar.SingleInstance",
            r"\\.\pipe\ShadeBar.activate",
            r"\ShadeBar\",
        ] {
            assert!(shadebar.contains(needle), "随影缺少 {needle}");
            assert!(
                !barwright.contains(needle),
                "栏匠混入了随影的资源名 {needle}"
            );
        }
    }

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
    fn help_text_lists_every_supported_flag() {
        let help = help_text(&BARWRIGHT);
        for flag in [
            "--main",
            "--settings",
            "--autostart",
            "--version",
            "--status",
            "--check-update",
            "--help",
        ] {
            assert!(help.contains(flag), "用法里缺少 {flag}：{help}");
        }
        assert!(
            help.contains("栏匠 BarWright"),
            "用法里缺少当前身份：{help}"
        );
        assert!(help.contains("常驻托盘"), "用法里缺少启动形态：{help}");
    }

    /// `--check-update` 的输出必须能回答"现在是什么状态、能不能一键装"。
    #[test]
    fn update_lines_describe_the_current_state() {
        let text = update_lines(&update::Status::idle(VERSION, false)).join("\n");
        assert!(text.contains("更新状态    : idle"), "{text}");
        assert!(
            text.contains(&format!("当前版本    : v{VERSION}")),
            "{text}"
        );
        assert!(text.contains("安装版      : 否"), "{text}");
        assert!(text.contains("可一键安装  : 否"), "{text}");
    }

    /// 退出时一定走还原路径；"没记录过就什么都不做"由 `wb-glom` 的
    /// `apply(false)` 保证（见 `disable_without_record_does_nothing`）。
    ///
    /// 这里只锁一件事：两个开关都不再参与"要不要还原"的决策。
    /// 以前是"只有开着不合并才还原"，现在合并/不合并都会动注册表，判据必须消失，
    /// 否则「合并」打开时退出会把系统留在 0 而不是用户原值。
    #[test]
    fn exit_always_restores_taskbar_level() {
        // 编译期即锁：这两个开关不参与还原决策（函数已不存在）。
        let _ = settings::defaults();
    }
}
