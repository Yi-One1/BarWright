//! 窗口侧的装配：把共享运行期状态翻译成 [`wb_ui::Model`]，并把窗口命令落到系统上。
//!
//! # 为什么有 `Runtime` 这一层
//!
//! 加窗口之前，所有可变状态都归 `App` 独有，且只被消息循环一条线程碰。
//! 加窗口之后，**窗口线程也要读它、改它**（用户在新窗口里拨开关）。
//! 于是把"会被两边同时碰的那部分"收进 [`Runtime`]，用一把锁串起来：
//!
//! ```text
//!   托盘消息循环 ──┐
//!                  ├── Arc<Mutex<Runtime>> ── 配置 / 日志 / 系统操作
//!   窗口线程 ──────┘
//! ```
//!
//! 锁的边界就是 [`Runtime`] 的边界：**持有锁期间不做窗口操作、不再取锁**，
//! 所以不会死锁。系统操作（写注册表、注入载荷）在锁内做——它们本身很快，
//! 而且本来就该串行：两个线程同时改同一个开关是没意义的。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use wb_core::feature::{Availability, Feature};
use wb_core::identity::ProductIdentity;
use wb_glom::{labels, unmerge, GlomFeature};
use wb_shell::{config_store, logging};
use wb_ui::{
    assemble, Capabilities, Group, Model, ProductInfo, SectionContent, SectionId, Toggle, ToggleId,
    UiCommand, UiHost,
};

use crate::settings;
use crate::VERSION;

/// 内嵌的「隐藏标签」载荷。构建前必须先产出 `payload/build/GlomTap.dll`。
static PAYLOAD_DLL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../payload/build/GlomTap.dll"
));

/// 托盘与窗口共享的运行期状态。
pub struct Runtime {
    /// 产品身份。互斥体 / 数据目录 / 管道名都在里面。
    id: &'static ProductIdentity,
    /// 运行日志文件名（相对数据目录）。
    log_file: String,
    /// 两个开关的当前值。
    pub settings: settings::Settings,
    /// 配置热重载计数：每次落盘 +1。
    config_version: u64,
}

impl Runtime {
    /// 用已加载的配置建一份运行期状态。
    #[must_use]
    pub fn new(id: &'static ProductIdentity, settings: settings::Settings) -> Self {
        Self {
            id,
            log_file: log_file_name(id),
            settings,
            config_version: 1,
        }
    }

    /// 功能此刻可用吗。不可用时**一律不动系统**，配置也不改。
    #[must_use]
    pub fn ready(&self) -> bool {
        GlomFeature.availability().is_ready()
    }

    /// 写一行运行日志。
    pub fn note(&self, tag: &str, line: &str) {
        logging::note(&self.log_file, tag, line);
    }

    /// 把一个开关设成指定值：改配置 → 落盘 → 动系统。托盘与窗口共用这一条路径。
    ///
    /// 语义是"设为"而不是"取反"：同一条命令重复发送结果相同。
    ///
    /// # Errors
    ///
    /// 功能当前不可用时返回原因（`available=false` 的开关本来也不该被点到，
    /// 这里是第二道闸）。
    pub fn set_toggle(&mut self, id: ToggleId, on: bool) -> Result<(), String> {
        self.set_toggle_with(id, on, GlomFeature.availability())
    }

    /// [`Runtime::set_toggle`] 的本体，可用性由调用方指定。
    ///
    /// 把可用性抽成参数是为了让"不可用时一个字都不许改"这条能被确定性地测出来——
    /// 真机上这个功能通常是可用的，测不到那一支。
    ///
    /// # Errors
    ///
    /// 功能不可用时返回带原因的错误。
    pub fn set_toggle_with(
        &mut self,
        id: ToggleId,
        on: bool,
        availability: Availability,
    ) -> Result<(), String> {
        if !availability.is_ready() {
            return Err(format!(
                "{} 当前不可用：{}",
                GlomFeature.display_name(),
                availability.describe()
            ));
        }
        match id {
            ToggleId::Unmerge => {
                self.store_toggle(id, on);
                self.apply_unmerge(on);
            }
            ToggleId::HideLabels => {
                self.store_toggle(id, on);
                self.apply_hide_labels(on);
            }
        }
        Ok(())
    }

    /// 把新值写进配置并落盘；值没变就什么都不做。
    ///
    /// **只碰配置，不碰系统**——系统那一步在调用方，测试因此可以只测这一段。
    fn store_toggle(&mut self, id: ToggleId, on: bool) {
        let Some(next) = apply_to_settings(self.settings, id, on) else {
            return;
        };
        self.settings = next;
        let label = match id {
            ToggleId::Unmerge => "不合并",
            ToggleId::HideLabels => "隐藏标签",
        };
        self.persist(label, on);
    }

    /// 启动时把系统状态收敛到配置：功能可用才动系统。
    pub fn sync_from_settings(&mut self) {
        if !self.ready() {
            return;
        }
        let (unmerge_on, hide_on) = (self.settings.unmerge, self.settings.hide_labels);
        self.apply_unmerge(unmerge_on);
        self.apply_hide_labels(hide_on);
    }

    /// explorer 重启后：注册表由系统自己重读，托盘要重挂，载荷要重新注入。
    pub fn reapply_enabled(&mut self) {
        if !self.ready() {
            return;
        }
        if self.settings.unmerge {
            self.apply_unmerge(true);
        }
        if self.settings.hide_labels {
            self.apply_hide_labels(true);
        }
    }

    /// 退出前把系统还给原状：标签恢复显示，不合并写回原值。
    ///
    /// **不改配置**：下次启动仍按配置重新应用。
    pub fn restore_system_on_exit(&mut self) {
        if let Err(e) = labels::set_hidden(false) {
            self.note("标签", &format!("退出前恢复显示失败：{e}"));
        }
        if crate::should_restore_unmerge(&self.settings) {
            self.apply_unmerge(false);
        }
    }

    fn apply_unmerge(&self, on: bool) {
        match unmerge::apply(on) {
            Ok(line) => self.note("不合并", &line),
            Err(e) => self.note("不合并", &format!("应用失败：{e}")),
        }
    }

    fn apply_hide_labels(&self, on: bool) {
        if let Err(e) = labels::set_hidden(on) {
            self.note("标签", &format!("写状态文件失败：{e}"));
            return;
        }
        if !on {
            self.note("标签", "已下发「显示标签」");
            return;
        }
        let Some(path) = ensure_payload_dll(self.id) else {
            self.note("标签", "载荷释放失败，本次无法隐藏标签");
            return;
        };
        match labels::ensure_injected(&path) {
            Ok(labels::Injected::AlreadyLoaded) => {
                self.note("标签", "载荷已在 explorer 中，状态已下发");
            }
            Ok(labels::Injected::Injected(pid)) => {
                self.note("标签", &format!("载荷已注入 explorer（pid={pid}），状态已下发"));
            }
            Err(e) => self.note("标签", &format!("载荷注入失败：{e}")),
        }
    }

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
}

/// 把一个开关的新值套到配置上。**值没变就返回 `None`**——调用方据此跳过落盘。
///
/// 抽成纯函数是因为"哪个开关写哪个字段"最容易写错：复制粘贴时忘了改字段名，
/// 界面上的开关就会去改另一个开关。这个映射必须能被测试锁住，而它一旦带着
/// 落盘或注册表副作用就没法在单测里碰了。
fn apply_to_settings(
    current: settings::Settings,
    id: ToggleId,
    on: bool,
) -> Option<settings::Settings> {
    let mut next = current;
    match id {
        ToggleId::Unmerge => next.unmerge = on,
        ToggleId::HideLabels => next.hide_labels = on,
    }
    (next != current).then_some(next)
}

/// 运行日志文件名。产品之间靠 `log_prefix` 分开（见 `wb_core::identity`）。
///
/// 单独抽出来是为了让"谁写日志"和"日志叫什么"只有一处定义：
/// 托盘线程与窗口线程写的是同一个文件，名字必须一致。
#[must_use]
pub fn log_file_name(id: &ProductIdentity) -> String {
    format!("{}runtime.log", id.log_prefix)
}

/// 把内嵌载荷释放到产品数据目录并返回可用路径。
///
/// 文件名带版本 + 内容指纹：explorer 已加载同名模块时 `DllMain` 不会再执行，
/// 指纹保证内容变了就一定换一个文件名、加载新代码。
fn ensure_payload_dll(_id: &ProductIdentity) -> Option<PathBuf> {
    let name = format!("GlomTap_v{}_{}.dll", VERSION, env!("BW_GLOM_TAG"));
    wb_shell::payload::ensure_embedded(&name, PAYLOAD_DLL)
}

/// 窗口那头看到的装配点。
///
/// 它只做两件事：读模型、转发命令。真正的系统操作在 [`Runtime`] 里，
/// 与托盘共用同一份实现——**两条入口不会各写一套逻辑**。
pub struct WindowHost {
    runtime: Arc<Mutex<Runtime>>,
    /// 前端第一次取模型时置位。用来把"窗口开出来了"和"页面真的渲染了"分开记：
    /// 只有前者成功时日志会停在「设置窗口已打开」，之后再没有下文——
    /// 那正是白屏的样子，排查时没有这一行会走很多弯路。
    frontend_ready: AtomicBool,
}

impl WindowHost {
    /// 用共享状态造一个装配点。
    #[must_use]
    pub fn new(runtime: Arc<Mutex<Runtime>>) -> Self {
        Self {
            runtime,
            frontend_ready: AtomicBool::new(false),
        }
    }

    /// 取一次锁。锁被毒化（某条线程 panic 时持有锁）不该让窗口整个废掉，
    /// 所以这里用 `into_inner` 继续跑——状态本身没有不变量可言。
    fn lock(&self) -> MutexGuard<'_, Runtime> {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl UiHost for WindowHost {
    fn model(&self) -> Model {
        // 只在第一次记：之后每次窗口获得焦点都会再取一次，重复记会把日志刷满。
        if !self.frontend_ready.swap(true, Ordering::Relaxed) {
            self.lock().note("窗口", "前端已就绪（读到了模型）");
        }
        build_model(&self.lock())
    }

    fn command(&self, cmd: UiCommand) -> Result<(), String> {
        let UiCommand::SetToggle { id, on } = cmd;
        self.lock().set_toggle(id, on)
    }

    fn data_dir(&self) -> Option<PathBuf> {
        data_dir_of(self.lock().id)
    }
}

/// 按真实的功能可用性建模型。
pub fn build_model(rt: &Runtime) -> Model {
    build_model_with(rt, GlomFeature.availability())
}

/// 按指定的可用性建模型。测试用它覆盖"功能不可用"这一支。
pub fn build_model_with(rt: &Runtime, availability: Availability) -> Model {
    let groups = vec![Group::new("behaviour", "行为", toggles(rt, availability))
        .with_note("改完立刻生效，不需要重启资源管理器。")];

    assemble(
        ProductInfo {
            name: rt.id.full_name().to_string(),
            version: VERSION.to_string(),
            data_dir: display_data_dir(rt.id),
        },
        // 栏匠只带「任务栏」。着色（「颜色」节）在 G2 接进来，这里先不开。
        Capabilities {
            taskbar: true,
            ..Capabilities::none()
        },
        vec![SectionContent::new(SectionId::Taskbar, groups)],
    )
}

fn toggles(rt: &Runtime, availability: Availability) -> Vec<Toggle> {
    let specs = [
        (
            ToggleId::Unmerge,
            "不合并任务栏按钮",
            rt.settings.unmerge,
            "任务栏上的窗口按钮逐个排开，不再折叠成一组。",
        ),
        (
            ToggleId::HideLabels,
            "隐藏任务栏标签",
            rt.settings.hide_labels,
            "只留图标，去掉按钮上的文字。",
        ),
    ];
    specs
        .into_iter()
        .map(|(id, label, on, hint)| {
            if availability.is_ready() {
                Toggle::new(id, label, on).with_hint(hint)
            } else {
                Toggle::unavailable(id, label, on, availability.describe()).with_hint(hint)
            }
        })
        .collect()
}

/// `%LOCALAPPDATA%\<数据目录>` 的展示形态；取不到环境变量时退化成可读写法。
fn display_data_dir(id: &ProductIdentity) -> String {
    match std::env::var("LOCALAPPDATA") {
        Ok(base) => format!("{base}\\{}\\", id.data_dir),
        Err(_) => format!("%LOCALAPPDATA%\\{}\\", id.data_dir),
    }
}

fn data_dir_of(id: &ProductIdentity) -> Option<PathBuf> {
    let base = std::env::var("LOCALAPPDATA").ok()?;
    Some(PathBuf::from(base).join(id.data_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core::identity::BARWRIGHT;

    fn runtime(unmerge: bool, hide_labels: bool) -> Runtime {
        Runtime::new(
            &BARWRIGHT,
            settings::Settings {
                unmerge,
                hide_labels,
            },
        )
    }

    /// 栏匠的窗口只有「任务栏」与「关于」两节。
    #[test]
    fn model_exposes_taskbar_and_about_only() {
        let model = build_model(&runtime(false, false));
        let ids: Vec<SectionId> = model.sections.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![SectionId::Taskbar, SectionId::About]);
        assert!(
            !model.has_section(SectionId::Color),
            "着色在 G2 才接进来，现在不该出现「颜色」节"
        );
    }

    /// 窗口上看到的开关状态必须就是配置里的值，不能各存一份。
    #[test]
    fn toggle_state_mirrors_settings() {
        let model = build_model_with(
            &runtime(true, false),
            Availability::Ready,
        );
        assert_eq!(model.toggle(ToggleId::Unmerge).map(|t| t.on), Some(true));
        assert_eq!(
            model.toggle(ToggleId::HideLabels).map(|t| t.on),
            Some(false)
        );

        let flipped = build_model_with(&runtime(false, true), Availability::Ready);
        assert_eq!(
            flipped.toggle(ToggleId::Unmerge).map(|t| t.on),
            Some(false)
        );
        assert_eq!(
            flipped.toggle(ToggleId::HideLabels).map(|t| t.on),
            Some(true)
        );
    }

    /// 功能不可用时两个开关都灰显，且都带原因——界面要能解释"为什么点不动"。
    #[test]
    fn unavailable_feature_greys_out_every_toggle() {
        let model = build_model_with(
            &runtime(true, true),
            Availability::Unsupported("需要 Windows 11 23H2 及以上"),
        );
        let toggles: Vec<&Toggle> = model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.toggles.iter())
            .collect();
        assert_eq!(toggles.len(), 2, "两个开关都要显示（灰显，不隐藏）");
        for toggle in toggles {
            assert!(!toggle.available, "{} 应当灰显", toggle.label);
            assert_eq!(
                toggle.unavailable_reason.as_deref(),
                Some("需要 Windows 11 23H2 及以上"),
                "{} 缺少原因",
                toggle.label
            );
            // 灰显不影响显示当前值：用户仍要知道"它现在是开还是关"。
            assert!(toggle.on, "{} 应保留当前值", toggle.label);
        }
    }

    /// 每个开关只改自己的字段。复制粘贴改错字段名时这条会立刻红。
    #[test]
    fn each_toggle_maps_to_its_own_field() {
        let base = settings::Settings {
            unmerge: false,
            hide_labels: false,
        };

        let after = apply_to_settings(base, ToggleId::Unmerge, true).expect("值变了要返回新配置");
        assert!(after.unmerge, "「不合并」必须写 unmerge");
        assert!(!after.hide_labels, "「不合并」不许碰 hide_labels");

        let after =
            apply_to_settings(base, ToggleId::HideLabels, true).expect("值变了要返回新配置");
        assert!(after.hide_labels, "「隐藏标签」必须写 hide_labels");
        assert!(!after.unmerge, "「隐藏标签」不许碰 unmerge");
    }

    /// 值没变时返回 `None`：调用方据此跳过落盘，不产生无意义的写。
    #[test]
    fn unchanged_toggle_yields_none() {
        let on = settings::Settings {
            unmerge: true,
            hide_labels: false,
        };
        assert_eq!(apply_to_settings(on, ToggleId::Unmerge, true), None);
        assert_eq!(apply_to_settings(on, ToggleId::HideLabels, false), None);
        // 真的要改时才给新配置。
        assert!(apply_to_settings(on, ToggleId::Unmerge, false).is_some());
    }

    /// 不可用时改任何开关都必须被拒，且配置一个字节都不动。
    ///
    /// 把可用性当参数传，所以这一支在真机上也能测——不必等到一台"功能不可用"的机器。
    #[test]
    fn set_toggle_is_refused_when_feature_unavailable() {
        let mut rt = runtime(false, false);
        let err = rt
            .set_toggle_with(
                ToggleId::Unmerge,
                true,
                Availability::Unsupported("需要 Windows 11 23H2 及以上"),
            )
            .expect_err("不可用时必须拒绝");
        assert!(
            err.contains("需要 Windows 11 23H2 及以上"),
            "错误里要带原因，界面才能显示：{err}"
        );
        assert!(!rt.settings.unmerge, "被拒绝的命令不得改配置");
        assert_eq!(rt.config_version, 1, "被拒绝的命令不得落盘");
    }

    /// 数据目录的展示形态必须带产品名，两个产品不能显示同一个路径。
    #[test]
    fn data_dir_display_mentions_product() {
        let shown = display_data_dir(&BARWRIGHT);
        assert!(
            shown.contains("BarWright"),
            "数据目录没带产品名：{shown}"
        );
        assert!(shown.ends_with('\\'), "展示形态以分隔符结尾：{shown}");
    }
}
