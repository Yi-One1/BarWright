//! 栏匠 BarWright 主程序 —— **阶段一只有 CLI 骨架**。
//!
//! # 现在有什么
//!
//! 只有一个控制台 exe，用来把"身份绑定"和"功能契约"两件事跑通并可验收：
//! `--version` 打产品名与版本，`--status` 打本产品的运行时资源名（数据目录 /
//! 单实例互斥体 / 激活管道）以及各功能的可用性。
//!
//! # 现在没有什么（以及为什么）
//!
//! * **没有托盘、没有设置页**：这些是随影已经打磨过的资产，阶段二会先把
//!   `crates/shadebar-app` 里的托盘 / 设置页抽成共享壳，再让两个产品共用；
//!   现在复制一份出来只会制造两套要分别修的同源代码。
//! * **没有单实例互斥体与 IPC 服务**：身份字符串已经就位（[`wb_core::identity`]），
//!   但创建互斥体、起管道服务属于"有了窗口之后"的事，随托盘一起做。
//! * **没有注入载荷**：着色的载荷在阶段二抽成共享；「不合并与隐藏标签」
//!   （`wb-glom`）需要独立的 explorer 补丁载荷，按架构约束必须与着色分开。
//! * **故意不加 `#![windows_subsystem = "windows"]`**：阶段一就是控制台程序，
//!   `--version` / `--status` 要能在脚本里直接读到输出；带窗口子系统后
//!   stdout 会被丢弃，验收脚本没法用。
//!
//! # 退出码
//!
//! * `0` 正常（含 `--help`）；
//! * `1` 身份绑定失败（本进程已被绑定成另一个产品，属调用方的编程错误）；
//! * `2` 未知参数。

use std::process::ExitCode;

use wb_core::feature::Feature;
use wb_core::identity::{self, ProductIdentity, BARWRIGHT};
use wb_glom::GlomFeature;

/// 本 exe 的版本。**唯一来源是本 crate 的 `Cargo.toml`**，不读 workspace，
/// 也不读 `wb_core::VERSION`（那是家族共享库的版本，与产品版本不同）。
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 环境变量名：Windows 用户级本地数据根目录。
const LOCAL_APP_DATA: &str = "LOCALAPPDATA";

fn main() -> ExitCode {
    // 身份是第一件事：它决定互斥体与数据目录，晚于任何窗口做都不安全。
    if let Err(e) = identity::init(&BARWRIGHT) {
        eprintln!("{e}");
        return ExitCode::from(1);
    }
    let id = identity::current();

    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        // 无参数等同于 --help：双击 exe 时至少能看到自己是什么版本。
        None | Some("--help" | "-h") => {
            println!("{}", help_text(id));
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("{}", version_line(id));
            ExitCode::SUCCESS
        }
        Some("--status") => {
            let base = std::env::var(LOCAL_APP_DATA).ok();
            for line in status_lines(id, base.as_deref()) {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("未知参数：{other}");
            eprintln!();
            eprintln!("{}", help_text(id));
            ExitCode::from(2)
        }
    }
}

/// `--version` 的一行输出：`<全名> v<版本>`，例如 `栏匠 BarWright v0.1.0`。
///
/// 纯函数：不碰 stdout，便于单测锁死格式（版本号变了、名字拼错了都要能被测出来）。
fn version_line(id: &ProductIdentity) -> String {
    format!("{} v{}", id.full_name(), VERSION)
}

/// `--status` 的输出行。纯函数，`local_app_data` 由调用方传入，
/// 这样测试不依赖真实机器环境。
///
/// 输出的四类关键信息是验收用的：**两个产品的数据目录 / 互斥体 / 管道名必须
/// 互不相同**，逐行打出来就能直接比对。
fn status_lines(id: &ProductIdentity, local_app_data: Option<&str>) -> Vec<String> {
    let data_dir = match local_app_data {
        Some(base) => format!("{base}\\{}\\", id.data_dir),
        // 取不到环境变量时也给出一条可读的形态，而不是空字符串。
        None => format!("%LOCALAPPDATA%\\{}\\", id.data_dir),
    };
    let glom = GlomFeature;
    vec![
        format!("产品        : {}", id.full_name()),
        format!("版本        : v{VERSION}"),
        format!("数据目录    : {data_dir}"),
        format!("单实例互斥体: {}", id.mutex),
        format!("激活管道    : {}", id.activate_pipe),
        format!(
            "功能 glom   : {} —— {}",
            glom.display_name(),
            glom.availability().describe()
        ),
    ]
}

/// `--help` 的全文。纯函数，便于测试断言"用法里列出了所有支持的参数"。
fn help_text(id: &ProductIdentity) -> String {
    format!(
        "{name} v{version}\n\
         \n\
         Windows 11 任务栏综合工具（阶段一：CLI 骨架，尚无托盘与设置页）。\n\
         \n\
         用法:\n\
         \x20 barwright-app             打印本说明\n\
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

    #[test]
    fn version_line_uses_identity_full_name_and_own_crate_version() {
        assert_eq!(
            version_line(&BARWRIGHT),
            format!("栏匠 BarWright v{VERSION}")
        );
        // 版本必须来自本 crate（0.1.0），不能被随影的 1.5.5 带动。
        assert_eq!(VERSION, "0.1.0");
        assert_ne!(VERSION, wb_core::VERSION, "产品版本不得等于家族库版本");
    }

    #[test]
    fn status_lines_expose_runtime_resources() {
        let lines = status_lines(&BARWRIGHT, Some(r"C:\Users\tester\AppData\Local")).join("\n");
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
    }

    #[test]
    fn status_lines_fall_back_when_local_app_data_missing() {
        let lines = status_lines(&BARWRIGHT, None).join("\n");
        assert!(
            lines.contains(r"%LOCALAPPDATA%\BarWright\"),
            "缺少环境变量时应给出可读形态：{lines}"
        );
    }

    /// 验收核心：两个产品的 `--status` 输出必须没有任何一条资源名相同。
    #[test]
    fn status_of_two_products_share_no_runtime_resource() {
        let barwright = status_lines(&BARWRIGHT, None).join("\n");
        let shadebar = status_lines(&SHADEBAR, None).join("\n");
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
    }
}
