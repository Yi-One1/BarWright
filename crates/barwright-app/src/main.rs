//! 栏匠 BarWright 进程入口 —— **阶段二 G5a：接共享壳，常驻托盘**。
//!
//! # 现在有什么
//!
//! * 双击 = 单实例常驻托盘（无设置窗口）：第二次双击只唤醒既有实例；
//! * 托盘右键菜单：功能开关（不可用时灰显）+ 退出；
//! * 配置落 `%LOCALAPPDATA%\BarWright\config.json`，日志落同目录；
//! * `--version` / `--status` / `--help` 保留，供脚本与验收使用。
//!
//! # 现在没有什么（以及为什么）
//!
//! * **没有设置页面**：两个产品的设置页要统一重做，现在搬旧页面等于搬两遍。
//! * **功能尚未接线**：`wb-glom` 的 `availability` 仍是"不可用"，菜单项据此灰显；
//!   真正的「不合并 + 隐藏标签」在下一组接入。
//!
//! # 退出码
//!
//! * `0` 正常（含 `--help`，以及第二实例被激活后自行退出）；
//! * `1` 身份绑定失败（本进程已被绑定成另一个产品，属调用方的编程错误）；
//! * `2` 未知参数；
//! * `3` 运行时失败（宿主窗口创建不出来）。

// 窗口子系统：双击时不弹控制台；管道里的 stdout 仍可被脚本读到。
#![windows_subsystem = "windows"]

mod icon;
mod settings;

use std::process::ExitCode;

use wb_core::feature::Feature;
use wb_core::identity::{self, ProductIdentity, BARWRIGHT};
use wb_glom::GlomFeature;
use wb_shell::host::{self, Host, HostAction, HostHwnd, HostMessage};
use wb_shell::single_instance;
use wb_shell::tray::{IconPixels, MenuItem, TrayIcon, TrayOutcome, TrayRequest, TRAY_LBUTTONUP};
use wb_shell::{config_store, logging};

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
/// 菜单命令：退出。
const CMD_QUIT: u32 = 3;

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
        None => run_app(id),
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
fn run_app(id: &'static ProductIdentity) -> ExitCode {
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

    // 处理函数接管 App 的所有权；消息循环结束时一并释放。
    let code = host.run(Box::new(move |message| app.handle(message)));
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_RUNTIME)
    }
}

/// 运行期状态。除消息循环外不再对外暴露。
struct App {
    id: &'static ProductIdentity,
    hwnd: Option<HostHwnd>,
    tray: TrayIcon,
    pixels: IconPixels,
    tip: String,
    settings: settings::Settings,
    /// 配置热重载计数：每次落盘 +1，只写不读。
    config_version: u64,
    log_file: String,
}

impl App {
    /// 加载配置、写启动日志。此时还没有窗口。
    fn start(id: &'static ProductIdentity) -> Self {
        let (settings, outcome) = settings::load(&config_store::config_path());
        let app = Self {
            id,
            hwnd: None,
            tray: TrayIcon::new(),
            pixels: icon::pixels(),
            tip: format!("{} v{}", id.full_name(), VERSION),
            settings,
            config_version: 1,
            log_file: format!("{}runtime.log", id.log_prefix),
        };
        if let config_store::LoadOutcome::Corrupt { backup } = outcome {
            let kept = backup.map_or_else(|| "改名失败".to_string(), |p| p.display().to_string());
            app.note("配置", &format!("配置文件损坏，已回退默认值（备份：{kept}）"));
        }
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
                HostAction::Continue
            }
        }
    }

    fn on_command(&mut self, cmd: u32) -> HostAction {
        match cmd {
            CMD_TOGGLE_UNMERGE => {
                self.toggle_unmerge();
                HostAction::Continue
            }
            CMD_TOGGLE_HIDE_LABELS => {
                self.toggle_hide_labels();
                HostAction::Continue
            }
            CMD_QUIT => {
                if let Some(hwnd) = self.hwnd {
                    self.tray.remove(hwnd, TRAY_UID);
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
        let feature = GlomFeature;
        let ready = feature.availability().is_ready();
        let unmerge_label = format!("启用「{}」", feature.display_name());
        let hide_label = String::from("隐藏任务栏标签");
        let quit_label = String::from("退出");
        let (checked, grayed) = menu_flags(&self.settings, ready);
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
                id: CMD_QUIT,
                text: &quit_label,
                checked: false,
                grayed: false,
            },
        ];
        TrayIcon::show_menu(hwnd, &items);
    }

    fn toggle_unmerge(&mut self) {
        if !self.feature_ready() {
            return;
        }
        self.settings.unmerge = !self.settings.unmerge;
        self.persist("不合并", self.settings.unmerge);
    }

    fn toggle_hide_labels(&mut self) {
        if !self.feature_ready() {
            return;
        }
        self.settings.hide_labels = !self.settings.hide_labels;
        self.persist("隐藏标签", self.settings.hide_labels);
    }

    /// 功能可用性闸门：不可用时记一行日志并拒绝改动配置。
    fn feature_ready(&self) -> bool {
        let feature = GlomFeature;
        let availability = feature.availability();
        if availability.is_ready() {
            return true;
        }
        self.note(
            "功能",
            &format!("{} 当前不可用：{}", feature.display_name(), availability.describe()),
        );
        false
    }

    /// 写配置并落盘。
    fn persist(&mut self, what: &str, on: bool) {
        self.config_version = self.config_version.saturating_add(1);
        let state = if on { "开" } else { "关" };
        match settings::save(
            &config_store::config_path(),
            self.config_version,
            self.settings,
        ) {
            Ok(()) => self.note("配置", &format!("{what} → {state}，已保存")),
            Err(e) => self.note("配置", &format!("{what} → {state}，保存失败：{e}")),
        }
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

    fn note(&self, tag: &str, line: &str) {
        logging::note(&self.log_file, tag, line);
    }
}

/// 菜单项状态：`(勾选, 灰显)`，下标与菜单顺序一致。
///
/// 功能不可用时不隐藏开关（用户要知道有这个功能），但一律灰显——
/// 灰显项不会产生 `WM_COMMAND`，避免"点了没反应"。
fn menu_flags(cfg: &settings::Settings, ready: bool) -> ([bool; 2], [bool; 2]) {
    ([cfg.unmerge, cfg.hide_labels], [!ready, !ready])
}

/// `--version` 的一行输出：`<全名> v<版本>`，例如 `栏匠 BarWright v0.2.0`。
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
        String::from("启动形态    : 常驻托盘（无设置页）"),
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
         Windows 11 任务栏综合工具（常驻托盘：右键图标打开菜单）。\n\
         \n\
         用法:\n\
         \x20 barwright-app             启动并常驻托盘\n\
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
        }
    }

    #[test]
    fn version_line_uses_identity_full_name_and_own_crate_version() {
        assert_eq!(
            version_line(&BARWRIGHT),
            format!("栏匠 BarWright v{VERSION}")
        );
        // 版本必须来自本 crate，不能被随影的版本带动。
        assert_eq!(VERSION, "0.2.0");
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
        assert!(lines.contains("不合并与隐藏标签"), "功能名缺失：{lines}");
        assert!(lines.contains("阶段二"), "功能不可用原因缺失：{lines}");
        assert!(lines.contains("常驻托盘"), "启动形态缺失：{lines}");
        assert!(lines.contains("不合并=开"), "配置状态缺失：{lines}");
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
    #[test]
    fn menu_graying_follows_feature_availability() {
        let cfg = sample_settings();
        let (checked, grayed) = menu_flags(&cfg, true);
        assert_eq!(checked, [true, false], "勾选必须跟随配置");
        assert_eq!(grayed, [false, false], "可用时不得灰显");

        let (_, grayed) = menu_flags(&cfg, false);
        assert_eq!(grayed, [true, true], "不可用时所有功能项都必须灰显");
    }
}
