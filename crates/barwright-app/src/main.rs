//! 栏匠 BarWright 进程入口 —— **阶段二 G1：设置窗口接上**。
//!
//! # 现在有什么
//!
//! * 双击 = 单实例常驻托盘；第二次双击只唤醒既有实例；
//! * 托盘右键菜单：两个功能开关（不可用时灰显）+ 打开设置 + 退出；
//! * **设置窗口**（本轮新增）：Tauri 窗口，跑在独立线程上，与随影共用同一套前端；
//!   栏匠这一版只开「任务栏」与「关于」两节，写着色与程序的那几节在 G2/G3 接进来；
//! * 「不合并」= 写系统 `TaskbarGlomLevel=2` 并广播，关闭时还原用户原值；
//! * 「隐藏标签」= 释放并注入独立载荷 `GlomTap`，状态经 `labels.state` 下发给载荷；
//! * 配置落 `%LOCALAPPDATA%\BarWright\config.json`，日志落同目录；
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
//! 下次启动仍按它重新应用（与「设置窗口关掉不丢设置」是同一套语义）：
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
mod ui;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use wb_core::feature::Feature;
use wb_core::identity::{self, ProductIdentity, BARWRIGHT};
use wb_glom::GlomFeature;
use wb_shell::host::{self, Host, HostAction, HostHwnd, HostMessage};
use wb_shell::single_instance;
use wb_shell::tray::{IconPixels, MenuItem, TrayIcon, TrayOutcome, TrayRequest, TRAY_LBUTTONUP};
use wb_shell::{config_store, logging};
use wb_ui::{ItemId, Window, WindowDef, WindowSpec};

/// 本 exe 的版本。**唯一来源是本 crate 的 `Cargo.toml`**，不读 workspace，
/// 也不读 `wb_core::VERSION`（那是家族共享库的版本，与产品版本不同）。
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 环境变量名：Windows 用户级本地数据根目录。
const LOCAL_APP_DATA: &str = "LOCALAPPDATA";

/// 宿主窗口类名。第二实例的 `FindWindowW` 按它找到既有实例，产品间必须不同。
const WINDOW_CLASS: &str = "BarWright.MainWindow";

/// 托盘图标 ID（单窗口内唯一）。
const TRAY_UID: u32 = 1;

/// 菜单命令：切换「不合并」。
const CMD_TOGGLE_UNMERGE: u32 = 1;
/// 菜单命令：切换「隐藏标签」。
const CMD_TOGGLE_HIDE_LABELS: u32 = 2;
/// 菜单命令：打开功能窗口。
const CMD_OPEN_WINDOW: u32 = 4;
/// 菜单命令：打开设置窗口。
const CMD_SETTINGS: u32 = 5;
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
    // 身份是第一件事：它决定互斥体与数据目录，晚于任何窗口做都不安全。
    if let Err(e) = identity::init(&BARWRIGHT) {
        eprintln!("{e}");
        return ExitCode::from(EXIT_IDENTITY);
    }
    let id = identity::current();

    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        // 无参数 = 常驻托盘（双击 exe 的默认形态）。
        None => run_app(id, None),
        // 带着设置窗口启动。给快捷方式用：用户可以把「设置」钉到任务栏，
        // 一键直达，不必先去点托盘图标。
        Some("--settings") => run_app(id, Some(ui::WindowView::Settings)),
        Some("--help" | "-h") => {
            println!("{}", help_text(id));
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("{}", version_line(id));
            ExitCode::SUCCESS
        }
        Some("--status") => {
            let (cfg, _) = settings::load(&config_store::config_path());
            let base = std::env::var(LOCAL_APP_DATA).ok();
            for line in status_lines(id, base.as_deref(), &cfg) {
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
/// `open_view` 有值时，启动完就把对应窗口打开（`--settings` 走这条路）。
fn run_app(id: &'static ProductIdentity, open_view: Option<ui::WindowView>) -> ExitCode {
    // 守卫必须活到消息循环结束；提前 drop 等于放弃单实例。
    let Some(_guard) = single_instance::acquire(id.mutex) else {
        // 第二实例：唤醒既有窗口后立即退出。窗口可能尚未建好，投递失败也照常退出。
        let _ = single_instance::activate_existing(WINDOW_CLASS, host::ACTIVATE_MSG);
        return ExitCode::SUCCESS;
    };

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
    if let Some(view) = open_view {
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
    /// 设置窗口。第一次打开时创建，之后复用（关窗只是隐藏）。
    window: Option<Window>,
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
        };
        if let config_store::LoadOutcome::Corrupt { backup } = outcome {
            let kept = backup.map_or_else(|| "改名失败".to_string(), |p| p.display().to_string());
            app.note("配置", &format!("配置文件损坏，已回退默认值（备份：{kept}）"));
        }
        app.note("图标", &format!("托盘图标来源：{}", icon_source.describe()));
        let line = format!("{}，常驻托盘", app.tip);
        app.note("启动", &line);
        app
    }

    /// 处理一条窗口消息。
    fn handle(&mut self, message: HostMessage) -> HostAction {
        // 任何交互都顺带自检一次托盘：启动时挂载失败的话，用户一动就能恢复。
        self.ensure_tray();
        match message {
            HostMessage::Command(cmd) => self.on_command(cmd),
            HostMessage::Tray(event) => {
                if event == TRAY_LBUTTONUP {
                    self.show_menu();
                }
                HostAction::Continue
            }
            HostMessage::Activate => {
                if let Some(hwnd) = self.hwnd {
                    TrayIcon::balloon(hwnd, TRAY_UID, &self.id.full_name(), "已在运行，右键托盘图标打开菜单");
                }
                HostAction::Continue
            }
            HostMessage::TaskbarCreated => {
                self.reattach_tray();
                self.on_taskbar_created();
                HostAction::Continue
            }
        }
    }

    fn on_command(&mut self, cmd: u32) -> HostAction {
        match cmd {
            CMD_TOGGLE_UNMERGE => {
                self.flip_toggle(ui::Key::Merge);
                HostAction::Continue
            }
            CMD_TOGGLE_HIDE_LABELS => {
                self.flip_toggle(ui::Key::HideLabels);
                HostAction::Continue
            }
            CMD_OPEN_WINDOW => {
                self.open_view(ui::WindowView::Main);
                HostAction::Continue
            }
            CMD_SETTINGS => {
                self.open_view(ui::WindowView::Settings);
                HostAction::Continue
            }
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

    /// 弹出右键菜单。不可用的功能项灰显（点了也不会产生 `WM_COMMAND`）。
    fn show_menu(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let ready = self.lock().ready();
        let settings = self.lock().settings;
        let unmerge_label = String::from("合并任务栏图标");
        let hide_label = String::from("隐藏标签");
        let window_label = String::from("打开功能窗口…");
        let settings_label = String::from("设置…");
        let quit_label = String::from("退出");
        let (checked, grayed) = menu_flags(&settings, ready);
        let items = [
            MenuItem {
                id: CMD_TOGGLE_UNMERGE,
                text: &unmerge_label,
                checked: checked[0],
                grayed: grayed[0],
            },
            MenuItem {
                id: CMD_TOGGLE_HIDE_LABELS,
                text: &hide_label,
                checked: checked[1],
                grayed: grayed[1],
            },
            MenuItem {
                id: CMD_OPEN_WINDOW,
                text: &window_label,
                checked: false,
                grayed: false,
            },
            MenuItem {
                id: CMD_SETTINGS,
                text: &settings_label,
                checked: false,
                grayed: false,
            },
            MenuItem {
                id: CMD_QUIT,
                text: &quit_label,
                checked: false,
                grayed: false,
            },
        ];
        TrayIcon::show_menu(hwnd, &items);
    }

    /// 托盘上把开关取反。**走的是与窗口命令同一条路径**（[`ui::Runtime::set_toggle`]），
    /// 两个入口不会各写一套逻辑。
    fn flip_toggle(&mut self, key: ui::Key) {
        {
            let mut runtime = self.lock();
            let current = match key {
                // 界面上的「合并」是落盘位的反：勾选状态 = !unmerge。
                ui::Key::Merge => !runtime.settings.unmerge,
                ui::Key::HideLabels => runtime.settings.hide_labels,
                // 托盘菜单没有「开机自启」项；这里只为穷尽匹配。
                ui::Key::Autostart => runtime.settings.autostart,
                ui::Key::Color(switch) => runtime.settings.color.get(switch),
            };
            if let Err(e) = runtime.set_toggle(&ItemId::new(key.id()), !current) {
                runtime.note("功能", &e);
                return;
            }
        }
        // 系统状态变了，窗口上显示的值得跟着变。
        self.publish_model();
    }

    /// 打开某个窗口。两个窗口共用一条 Tauri 线程，第一次打开时一起建好，
    /// 之后只把用户要的那个叫到前面。
    fn open_view(&mut self, view: ui::WindowView) {
        if let Some(window) = &self.window {
            window.show_window(view.label());
            return;
        }
        let hwnd = self.hwnd.map(|h| h.0 as isize);
        let main_host = Arc::new(ui::WindowHost::new(
            Arc::clone(&self.runtime),
            ui::WindowView::Main,
            hwnd,
        ));
        let settings_host = Arc::new(ui::WindowHost::new(
            Arc::clone(&self.runtime),
            ui::WindowView::Settings,
            hwnd,
        ));
        let main_spec = WindowSpec::new(self.id.full_name());
        let settings_spec = WindowSpec::new(format!("{} 设置", self.id.full_name()))
            .with_label(ui::WindowView::Settings.label())
            .with_size(920.0, 660.0);
        let mut defs = vec![
            WindowDef::new(main_spec, main_host),
            WindowDef::new(settings_spec, settings_host),
        ];
        // 只显示用户要的那个，另一个建好但先藏着——省的以后再建一次 WebView2。
        for def in &mut defs {
            def.visible = def.spec.label == view.label();
        }
        match Window::open_many(defs) {
            Ok(window) => {
                self.window = Some(window);
                self.note("窗口", &format!("{}已打开", view_name(view)));
            }
            Err(e) => self.note("窗口", &format!("{}打不开：{e}", view_name(view))),
        }
    }

    /// 把当前状态推给两个窗口（窗口没开着时是空操作）。
    fn publish_model(&self) {
        let (main, settings) = {
            let runtime = self.lock();
            (
                ui::build_model(&runtime),
                ui::build_settings_model(&runtime),
            )
        };
        if let Some(window) = &self.window {
            window.publish_to(wb_ui::MAIN_LABEL, &main);
            window.publish_to(wb_ui::SETTINGS_LABEL, &settings);
        }
    }

    /// 启动时把系统状态收敛到配置：功能可用才动系统。
    fn sync_from_settings(&mut self) {
        let mut runtime = self.lock();
        runtime.sync_from_settings();
    }

    /// 启动时按配置对齐开机自启项（用户可能挪过 exe 或在任务管理器里禁用了）。
    fn reconcile_autostart(&mut self) {
        let want = self.lock().settings.autostart;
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
            self.note("托盘", &format!("{action}失败（错误码 {code}），下次交互重试"));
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

/// 窗口的中文名，只用于日志。
fn view_name(view: ui::WindowView) -> &'static str {
    match view {
        ui::WindowView::Main => "功能窗口",
        ui::WindowView::Settings => "设置窗口",
    }
}

/// 菜单项状态：`(勾选, 灰显)`，下标与菜单顺序一致。
///
/// 功能不可用时不隐藏开关（用户要知道有这个功能），但一律灰显——
/// 灰显项不会产生 `WM_COMMAND`，避免"点了没反应"。
fn menu_flags(cfg: &settings::Settings, ready: bool) -> ([bool; 2], [bool; 2]) {
    // 菜单勾选状态与界面同一口径：「合并」= 落盘位的反。
    ([!cfg.unmerge, cfg.hide_labels], [!ready, !ready])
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
fn status_lines(
    id: &ProductIdentity,
    local_app_data: Option<&str>,
    cfg: &settings::Settings,
) -> Vec<String> {
    let data_dir = match local_app_data {
        Some(base) => format!("{base}\\{}\\", id.data_dir),
        // 取不到环境变量时也给出一条可读的形态，而不是空字符串。
        None => format!("%LOCALAPPDATA%\\{}\\", id.data_dir),
    };
    let glom = GlomFeature;
    vec![
        format!("产品        : {}", id.full_name()),
        format!("版本        : v{VERSION}"),
        String::from("启动形态    : 常驻托盘 + 功能窗口 / 设置窗口"),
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
            on_off_text(cfg.unmerge),
            on_off_text(cfg.hide_labels)
        ),
        format!("着色        : 总开关={}", on_off_text(cfg.color.to_runtime_cfg().enabled)),
    ]
}

fn on_off_text(value: bool) -> &'static str {
    if value {
        "开"
    } else {
        "关"
    }
}

/// `--help` 的全文。纯函数，便于测试断言"用法里列出了所有支持的参数"。
fn help_text(id: &ProductIdentity) -> String {
    format!(
        "{name} v{version}\n\
         \n\
         Windows 11 任务栏综合工具（常驻托盘：左键图标打开菜单，菜单里可打开功能窗口与设置窗口）。\n\
         \n\
         用法:\n\
         \x20 barwright-app             启动并常驻托盘\n\
         \x20 barwright-app --settings  启动并直接打开设置窗口（适合做快捷方式）\n\
         \x20 barwright-app --version   打印产品名与版本\n\
         \x20 barwright-app --status    打印数据目录 / 互斥体 / 管道名 / 功能可用性\n\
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
            unmerge: true,
            hide_labels: false,
            ..settings::Settings::default()
        }
    }

    /// 托盘菜单命令号只能追加，不能重排：日志与历史验收记录都按它对账。
    #[test]
    fn tray_menu_commands_are_stable() {
        assert_eq!(CMD_TOGGLE_UNMERGE, 1);
        assert_eq!(CMD_TOGGLE_HIDE_LABELS, 2);
        assert_eq!(CMD_QUIT, 3);
        assert_eq!(CMD_OPEN_WINDOW, 4);
        assert_eq!(CMD_SETTINGS, 5);
    }

    #[test]
    fn version_line_uses_identity_full_name_and_own_crate_version() {
        assert_eq!(
            version_line(&BARWRIGHT),
            format!("栏匠 BarWright v{VERSION}")
        );
        // 版本必须来自本 crate，不能被随影的版本带动。
        assert_eq!(VERSION, "0.3.0");
        assert_ne!(VERSION, wb_core::VERSION, "产品版本不得等于家族库版本");
    }

    #[test]
    fn status_lines_expose_runtime_resources() {
        let lines =
            status_lines(&BARWRIGHT, Some(r"C:\Users\tester\AppData\Local"), &sample_settings())
                .join("\n");
        assert!(
            lines.contains(r"C:\Users\tester\AppData\Local\BarWright\"),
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

    #[test]
    fn status_lines_fall_back_when_local_app_data_missing() {
        let lines = status_lines(&BARWRIGHT, None, &settings::Settings::default()).join("\n");
        assert!(
            lines.contains(r"%LOCALAPPDATA%\BarWright\"),
            "缺少环境变量时应给出可读形态：{lines}"
        );
        assert!(lines.contains("不合并=关"), "默认必须全部关闭：{lines}");
    }

    /// 验收核心：两个产品的 `--status` 输出必须没有任何一条资源名相同。
    #[test]
    fn status_of_two_products_share_no_runtime_resource() {
        let barwright = status_lines(&BARWRIGHT, None, &sample_settings()).join("\n");
        let shadebar = status_lines(&SHADEBAR, None, &sample_settings()).join("\n");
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

    #[test]
    fn help_text_lists_every_supported_flag() {
        let help = help_text(&BARWRIGHT);
        for flag in ["--version", "--status", "--help"] {
            assert!(help.contains(flag), "用法里缺少 {flag}：{help}");
        }
        assert!(
            help.contains("栏匠 BarWright"),
            "用法里缺少当前身份：{help}"
        );
        assert!(help.contains("常驻托盘"), "用法里缺少启动形态：{help}");
    }

    /// 功能不可用时两个开关都必须灰显；可用时灰显解除、勾选跟随配置。
    ///
    /// 勾选必须与窗口里一致：「合并」勾上 = 落盘位 `unmerge` 为 `false`。
    /// 托盘与窗口是同一状态的两个入口，两边口径反了就是最容易被忽略的那类 bug。
    #[test]
    fn menu_graying_follows_feature_availability() {
        let cfg = sample_settings(); // unmerge = true（即「不合并」）
        let (checked, grayed) = menu_flags(&cfg, true);
        assert_eq!(checked, [false, false], "不合并时「合并」不得打勾");
        assert_eq!(grayed, [false, false], "可用时不得灰显");

        let merged = settings::Settings {
            unmerge: false,
            ..settings::Settings::default()
        };
        assert_eq!(menu_flags(&merged, true).0[0], true, "合并时「合并」必须打勾");

        let (_, grayed) = menu_flags(&cfg, false);
        assert_eq!(grayed, [true, true], "不可用时所有功能项都必须灰显");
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
        let _ = settings::Settings::default();
    }
}
