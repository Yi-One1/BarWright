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
//!                  ├── Arc<Mutex<Runtime>> ── 配置 / 日志 / 系统操作 / 着色服务
//!   窗口线程 ──────┘
//! ```
//!
//! 锁的边界就是 [`Runtime`] 的边界：**持有锁期间不做窗口操作、不再取锁**，
//! 所以不会死锁。系统操作在锁内做——它们本身很快，而且本来就该串行。
//!
//! # 开关的键为什么是字符串
//!
//! 窗口层（`wb-ui`）服务两个产品，不能认识任何功能名，所以 `ItemId` 是字符串。
//! 拼错的代价在这里补回来：[`Key`] 是"字符串 → 具体动作"**唯一**的转换点，
//! 未知字符串一律拒绝并记日志。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use wb_core::feature::{Availability, Feature};
use wb_core::identity::ProductIdentity;
use wb_glom::{unmerge, GlomFeature};
use wb_recolor::settings::{choice_options, field_title, ColorSwitch, COLOR_FIELDS, COLOR_PAIRS};
use wb_recolor::{Hooks, RecolorService};
use wb_shell::host;
use wb_shell::{config_store, logging};
use wb_ui::app_settings::{self, AppValues, AppearanceValues};
use wb_ui::CloseAction as WindowClose;
use wb_ui::{
    assemble, Capabilities, ChoiceOption, ColorPair, Field, Group, InitialView, ItemId, Model,
    ProductInfo, Row, SectionContent, SectionId, Toggle, UiCommand, UiHost, UpdateInfo, ViewMemory,
};

use crate::autostart;
use crate::settings;
use crate::update;

use crate::VERSION;

/// 「主题色」这一项的稳定键。
///
/// 它**不属于着色功能**（`wb-recolor` 不认识窗口配色），所以键不用 `color.` 前缀，
/// 由本产品自己解释。
const ACCENT_KEY: &str = wb_ui::app_settings::ACCENT_KEY;

/// 「明暗模式」这一项的稳定键。
const THEME_KEY: &str = wb_ui::app_settings::THEME_KEY;

/// 「关闭窗口时怎么做」的稳定键。
const CLOSE_ACTION_KEY: &str = wb_ui::app_settings::CLOSE_ACTION_KEY;

/// 「左键单击托盘图标」的稳定键。
const TRAY_SINGLE_KEY: &str = wb_ui::app_settings::TRAY_SINGLE_KEY;

/// 「左键双击托盘图标」的稳定键。
const TRAY_DOUBLE_KEY: &str = wb_ui::app_settings::TRAY_DOUBLE_KEY;

/// 「开机自启动」的稳定键。
const AUTOSTART_KEY: &str = wb_ui::app_settings::AUTOSTART_KEY;

/// 「启动时最小化」的稳定键。
const START_MINIMIZED_KEY: &str = wb_ui::app_settings::START_MINIMIZED_KEY;

/// 「数据目录」的稳定键。
pub(crate) const DATA_DIR_KEY: &str = wb_ui::app_settings::DATA_DIR_KEY;

/// 内嵌的着色载荷。与随影是**同一个 DLL**，但释放到栏匠自己的数据目录，
/// 文件名带栏匠的版本与内容指纹——两个产品各有一份拷贝，互不覆盖。
static TAP_DLL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../payload/build/ShadeBarTap.dll"
));

/// 栏匠认识的全部开关。
///
/// 这是"窗口发来的字符串"与"具体动作"之间唯一的转换点：新加开关要同时改这里、
/// [`Key::from_id`] 与 [`build_model_with`]，漏一处测试就会红。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// 合并任务栏图标。
    ///
    /// 落盘位仍是 `unmerge`（`1` = 不合并），所以这里存的是它的**反**：
    /// 老配置（`1` = 用户曾打开「不合并」）升级后语义不变，不需要迁移。
    /// 界面上"打开即合并"对应的正是把 `unmerge` 写成 `false`。
    Merge,
    /// 隐藏任务栏标签。
    HideLabels,
    /// 开机自启动。与任务栏功能无关，所以不受 glom 可用性影响。
    Autostart,
    /// 启动时最小化（只进托盘）。
    StartMinimized,
    /// 图标边框总开关（追加项，不在 [`ColorSwitch`] 里）。
    Border,
    /// 图标背景总开关（追加项，不在 [`ColorSwitch`] 里）。
    Background,
    /// 着色功能的一个布尔开关。
    Color(ColorSwitch),
}

impl Key {
    /// 窗口里用的稳定 ID。
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::HideLabels => "hide-labels",
            Self::Autostart => AUTOSTART_KEY,
            Self::StartMinimized => START_MINIMIZED_KEY,
            Self::Border => "color.border-on",
            Self::Background => "color.bg-on",
            Self::Color(switch) => switch.key(),
        }
    }

    /// 由窗口发来的 ID 反查。未知 ID 返回 `None`，调用方据此拒绝。
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "merge" => Some(Self::Merge),
            "hide-labels" => Some(Self::HideLabels),
            AUTOSTART_KEY => Some(Self::Autostart),
            START_MINIMIZED_KEY => Some(Self::StartMinimized),
            "color.border-on" => Some(Self::Border),
            "color.bg-on" => Some(Self::Background),
            other => ColorSwitch::from_key(other).map(Self::Color),
        }
    }
}

/// 托盘与窗口共享的运行期状态。
pub struct Runtime {
    /// 产品身份。互斥体 / 数据目录 / 管道名都在里面。
    id: &'static ProductIdentity,
    /// 运行日志文件名（相对数据目录）。
    log_file: String,
    /// 两个任务栏开关 + 着色的一组开关。
    pub settings: settings::Settings,
    /// 配置热重载计数：每次落盘 +1。
    config_version: u64,
    /// 着色服务。`None` = 没在跑（总开关关着，或启动失败）。
    service: Option<RecolorService>,
    /// 配置落盘路径。`None` = 不落盘（单测用：绝不能改用户真实配置）。
    config_path: Option<PathBuf>,
    /// 自动更新状态。启动时后台检查一次，设置页「关于」读它。
    update: update::Status,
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
            service: None,
            config_path: Some(config_store::config_path()),
            update: update::Status::idle(VERSION, update::is_installed()),
        }
    }

    /// 功能此刻可用吗。不可用时**一律不动系统**，配置也不改。
    #[must_use]
    pub fn ready(&self) -> bool {
        GlomFeature.availability().is_ready()
    }

    /// 写一行运行日志。
    pub fn note(&self, tag: &str, line: &str) {
        // 单测不写用户的真实日志。测试进程没有初始化产品身份，数据目录会落到
        // 默认身份（随影）的 `%LOCALAPPDATA%\ShadeBar`；fixture 里的
        // 「发现新版本 v0.4.0」会混进真实运行日志，预览窗口跟着显示，误导用户。
        if cfg!(test) {
            return;
        }
        logging::note(&self.log_file, tag, line);
    }

    /// 把一个开关设成指定值：改配置 → 落盘 → 动系统。
    ///
    /// 托盘与窗口共用这一条路径，**不存在第二套实现**。
    ///
    /// # Errors
    ///
    /// 未知 ID；或该功能当前不可用（返回带原因的错误）。
    pub fn set_toggle(&mut self, id: &ItemId, on: bool) -> Result<(), String> {
        let key = Key::from_id(id.as_str()).ok_or_else(|| format!("未知开关：{id}"))?;
        self.set_key(key, on, GlomFeature.availability())
    }

    /// [`Runtime::set_toggle`] 的本体，可用性由调用方指定。
    ///
    /// 把可用性抽成参数是为了让"不可用时一个字都不许改"这条能被确定性地测出来——
    /// 真机上 glom 通常是可用的，测不到那一支。
    ///
    /// # Errors
    ///
    /// glom 功能不可用时返回带原因的错误。
    pub fn set_key(
        &mut self,
        key: Key,
        on: bool,
        availability: Availability,
    ) -> Result<(), String> {
        match key {
            Key::Merge | Key::HideLabels => {
                if !availability.is_ready() {
                    return Err(format!(
                        "{} 当前不可用：{}",
                        GlomFeature.display_name(),
                        availability.describe()
                    ));
                }
                self.store(key, on);
                if key == Key::Merge {
                    self.apply_merge(on);
                } else {
                    self.apply_hide_labels(on);
                }
            }
            Key::Autostart => {
                // 先把注册表改成功，再记"用户意愿"：写失败时开关必须留在原位，
                // 不能出现"界面开着、开机却不启动"的假象。
                if on == self.settings.app.autostart {
                    return Ok(());
                }
                autostart::apply(on)?;
                self.settings.app.autostart = on;
                self.persist("开机自启动", on);
            }
            Key::StartMinimized => {
                if on != self.settings.app.start_minimized {
                    self.settings.app.start_minimized = on;
                    self.persist("启动时最小化", on);
                }
            }
            Key::Border => {
                if self.settings.color.set_border_on(on) {
                    self.persist("图标边框", on);
                    self.apply_color();
                }
            }
            Key::Background => {
                if self.settings.color.set_bg_on(on) {
                    self.persist("图标背景", on);
                    self.apply_color();
                }
            }
            Key::Color(switch) => {
                if let Some(next) = apply_to_settings(self.settings, key, on) {
                    self.settings = next;
                    self.persist(switch.label(), on);
                }
                self.apply_color();
            }
        }
        Ok(())
    }

    /// 设置一个数值项。范围由功能 crate 收口（越界会夹住，不报错）。
    ///
    /// # Errors
    ///
    /// 未知键。
    pub fn set_number(&mut self, id: &ItemId, value: i64) -> Result<(), String> {
        let key = id.as_str();
        match self.settings.color.set_number(key, value) {
            Some(true) => {
                // 越界值会被夹住，日志要记夹之后的值，否则对不上界面。
                let actual = self.settings.color.number(key).unwrap_or(value);
                let label = field_title(key).unwrap_or(key);
                self.note("配置", &format!("{label} → {actual}，已保存"));
                self.config_version = self.config_version.saturating_add(1);
                self.save_quietly();
                self.apply_color();
                Ok(())
            }
            Some(false) => Ok(()),
            None => Err(format!("未知控件：{id}")),
        }
    }

    /// 设置一个颜色项。
    ///
    /// # Errors
    ///
    /// 未知键。
    pub fn set_color(&mut self, id: &ItemId, argb: u32) -> Result<(), String> {
        let key = id.as_str();
        match self.settings.color.set_color(key, argb) {
            Some(true) => {
                self.note(
                    "配置",
                    &format!("{}，已保存", field_title(key).unwrap_or(key)),
                );
                self.config_version = self.config_version.saturating_add(1);
                self.save_quietly();
                self.apply_color();
                Ok(())
            }
            Some(false) => Ok(()),
            None => Err(format!("未知控件：{id}")),
        }
    }

    /// 设置一个下拉项。
    ///
    /// # Errors
    ///
    /// 未知键，或值不在选项里。
    pub fn set_choice(&mut self, id: &ItemId, choice: &str) -> Result<(), String> {
        let key = id.as_str();
        // 关窗行为是产品自己的选项（窗口层只把它当普通下拉），先在这里拦一道。
        if key == CLOSE_ACTION_KEY {
            let next = settings::CloseAction::from_key(choice)
                .ok_or_else(|| format!("关窗行为没有「{choice}」这个选项"))?;
            if self.settings.app.close_action != next.index() {
                self.settings.app.close_action = next.index();
                self.note("配置", &format!("关闭窗口时 → {}，已保存", next.label()));
                self.config_version = self.config_version.saturating_add(1);
                self.save_quietly();
            }
            return Ok(());
        }
        // 强调色是产品自己的选项（窗口层只把它当普通下拉）。
        if key == ACCENT_KEY {
            let index = settings::accent_index(choice)
                .ok_or_else(|| format!("强调色没有「{choice}」这个选项"))?;
            if self.settings.appearance.accent != index {
                self.settings.appearance.accent = index;
                let label = settings::Accent::from_index(index).label();
                self.note("配置", &format!("强调色 → {label}，已保存"));
                self.config_version = self.config_version.saturating_add(1);
                self.save_quietly();
            }
            return Ok(());
        }
        // 主题同理：它是产品自己的设置，不属于着色功能。
        if key == THEME_KEY {
            let index = settings::theme_index(choice)
                .ok_or_else(|| format!("主题没有「{choice}」这个选项"))?;
            if self.settings.appearance.theme != index {
                self.settings.appearance.theme = index;
                let label = settings::ThemeChoice::from_index(index).label();
                self.note("配置", &format!("主题 → {label}，已保存"));
                self.config_version = self.config_version.saturating_add(1);
                self.save_quietly();
            }
            return Ok(());
        }
        // 托盘点击两项同样是产品自己的设置。
        if key == TRAY_SINGLE_KEY || key == TRAY_DOUBLE_KEY {
            let next = settings::TrayAction::from_key(choice)
                .ok_or_else(|| format!("托盘左键动作没有「{choice}」这个选项"))?;
            let (field, title) = if key == TRAY_SINGLE_KEY {
                (&mut self.settings.app.tray_single, "左键单击托盘图标")
            } else {
                (&mut self.settings.app.tray_double, "左键双击托盘图标")
            };
            if *field != next.index() {
                *field = next.index();
                self.note("配置", &format!("{title} → {}，已保存", next.label()));
                self.config_version = self.config_version.saturating_add(1);
                self.save_quietly();
            }
            return Ok(());
        }
        let options = choice_options(key).ok_or_else(|| format!("未知控件：{id}"))?;
        if !options.iter().any(|(v, _)| *v == choice) {
            return Err(format!(
                "{} 没有「{choice}」这个选项",
                field_title(key).unwrap_or(key)
            ));
        }
        let changed = self.settings.color.set_choice(key, choice).unwrap_or(false);
        if changed {
            let label = field_title(key).unwrap_or(key);
            let shown = options
                .iter()
                .find(|(v, _)| *v == choice)
                .map_or(choice, |(_, label)| label);
            self.note("配置", &format!("{label} → {shown}，已保存"));
            self.config_version = self.config_version.saturating_add(1);
            self.save_quietly();
            self.apply_color();
        }
        Ok(())
    }

    /// 窗口点关闭按钮时该怎么做。
    #[must_use]
    pub fn close_action(&self) -> WindowClose {
        if self.settings.app.close_action == settings::CloseAction::Quit.index() {
            WindowClose::Quit
        } else {
            WindowClose::Hide
        }
    }

    /// 启动时是否只进托盘、不打开窗口。
    #[must_use]
    pub fn start_minimized(&self) -> bool {
        self.settings.app.start_minimized
    }

    /// 更新状态的窗口形态。
    #[must_use]
    pub fn update_info(&self) -> UpdateInfo {
        update::to_info(&self.update)
    }

    /// 存下一次检查/下载的结果，并把一行结论写进日志。
    pub fn set_update(&mut self, status: update::Status) {
        if let Some(line) = status.note.clone() {
            self.note("更新", &line);
        }
        self.update = status;
    }

    /// 把数据目录整体搬到 `target`：复制全部文件 → 写注册表指针 → 切换 → 清理旧目录。
    ///
    /// # Errors
    ///
    /// 新旧目录互相包含、复制失败或注册表写入失败；失败时旧目录与配置保持原样。
    pub fn change_data_dir(&mut self, target: &Path) -> Result<(), String> {
        let report = crate::storage::change_to(target)?;
        // 后续落盘必须写新位置，否则会继续写到不存在（或已删）的旧目录。
        self.config_path = Some(target.join(config_store::CONFIG_FILE_NAME));
        self.config_version = self.config_version.saturating_add(1);
        let cleanup = if report.removed_old {
            "旧目录已清理"
        } else {
            "旧目录未删净，下次启动重试"
        };
        self.note(
            "数据目录",
            &format!(
                "已迁移到 {}（复制 {} 个文件，{cleanup}）",
                target.display(),
                report.copied_files
            ),
        );
        Ok(())
    }

    /// 把某一节恢复成出厂默认值。**只动这一节**，其它节一个字节都不碰。
    ///
    /// # Errors
    ///
    /// 「关于」没有可恢复的设置；或恢复任务栏开关时功能当前不可用；或注册表写入失败。
    pub fn reset_section(&mut self, section: SectionId) -> Result<(), String> {
        let defaults = settings::defaults();
        match section {
            SectionId::Taskbar => {
                if !self.ready() {
                    return Err(format!(
                        "{} 当前不可用：{}",
                        GlomFeature.display_name(),
                        GlomFeature.availability().describe()
                    ));
                }
                self.settings.taskbar.unmerge = defaults.taskbar.unmerge;
                self.settings.taskbar.hide_labels = defaults.taskbar.hide_labels;
                self.apply_merge(!self.settings.taskbar.unmerge);
                self.apply_color();
            }
            SectionId::Color => {
                self.settings.color = defaults.color;
                self.apply_color();
            }
            SectionId::Appearance => {
                self.settings.appearance.accent = defaults.appearance.accent;
                self.settings.appearance.theme = defaults.appearance.theme;
            }
            SectionId::App => {
                // 自启默认是「开」：恢复默认要把注册表也改过来。
                if self.settings.app.autostart != defaults.app.autostart {
                    autostart::apply(defaults.app.autostart)?;
                }
                self.settings.app.autostart = defaults.app.autostart;
                self.settings.app.start_minimized = defaults.app.start_minimized;
                self.settings.app.close_action = defaults.app.close_action;
                self.settings.app.tray_single = defaults.app.tray_single;
                self.settings.app.tray_double = defaults.app.tray_double;
            }
            SectionId::About => {
                return Err(String::from("「关于」没有可恢复的默认设置"));
            }
        }
        self.config_version = self.config_version.saturating_add(1);
        self.save_quietly();
        Ok(())
    }

    /// 把新值写进配置并落盘；值没变就什么都不做。
    ///
    /// **只碰配置，不碰系统**——系统那一步在调用方，测试因此可以只测这一段。
    fn store(&mut self, key: Key, on: bool) {
        let Some(next) = apply_to_settings(self.settings, key, on) else {
            return;
        };
        self.settings = next;
        let label = match key {
            Key::Merge => "合并",
            Key::HideLabels => "隐藏标签",
            Key::Autostart => "开机自启动",
            Key::StartMinimized => "启动时最小化",
            Key::Border => "图标边框",
            Key::Background => "图标背景",
            Key::Color(switch) => switch.label(),
        };
        self.persist(label, on);
    }

    /// 启动时把系统状态收敛到配置：功能可用才动系统。
    ///
    /// 标签与颜色都由 [`Self::apply_color`] 收敛——两者共用同一个载荷，
    /// 启停条件也是同一条（着色开或标签开）。
    pub fn sync_from_settings(&mut self) {
        if self.ready() {
            self.apply_merge(!self.settings.taskbar.unmerge);
        }
        self.apply_color();
    }

    /// explorer 重启后：注册表由系统自己重读，托盘要重挂，载荷要重新注入。
    ///
    /// 着色服务自己会重连载荷，这里只要把配置再推一遍。
    pub fn reapply_enabled(&mut self) {
        if self.ready() {
            self.apply_merge(!self.settings.taskbar.unmerge);
        }
        self.apply_color();
    }

    /// 退出前把系统还给原状：标签恢复显示、颜色还原、合并等级写回原值。
    ///
    /// 前两件是同一件事——停掉着色服务，载荷会先把 Visibility 写回 Visible、
    /// 再把画刷还原，然后待命（见 `crates/shadebar-inject/src/ops.rs` 的 `restore_all`）。
    /// **不改配置**：下次启动仍按配置重新应用。
    pub fn restore_system_on_exit(&mut self) {
        self.stop_color("退出");
        self.restore_taskbar_level();
    }

    /// 按当前配置启动 / 更新 / 停止着色服务。
    ///
    /// 三种情况一条路径：总开关关着就停；已在跑就**热更新**（不重启线程，
    /// 重启会让任务栏闪一下原色）；没在跑就启动。
    fn apply_color(&mut self) {
        let mut cfg = self.settings.color.to_runtime_cfg();
        // 隐藏标签与着色共用同一个载荷，所以"要不要服务"是两者的或：
        // 着色关着、只开标签时也要跑，否则没人去写 Visibility。
        cfg.hide_labels = self.settings.taskbar.hide_labels;
        let needed = cfg.enabled || cfg.hide_labels;
        if !needed {
            self.stop_color("两个开关都关闭");
            return;
        }
        if let Some(service) = &self.service {
            service.update(cfg);
            return;
        }
        let Some(path) = ensure_tap_dll(self.id) else {
            self.note("着色", "载荷释放失败，本次无法着色");
            return;
        };
        let hooks = Hooks {
            log: recolor_log,
            // 新窗口不展示实时诊断（用户已决定删掉诊断页），这里不回传快照。
            diag: Box::new(|_| {}),
            // 窗口靠获得焦点时重读模型刷新，不需要 1 Hz 唤醒。
            notify: Box::new(|| {}),
        };
        match RecolorService::start(path, cfg, hooks) {
            Ok(service) => {
                self.service = Some(service);
                self.note("着色", "着色服务已启动");
            }
            Err(e) => self.note("着色", &format!("着色服务启动失败：{e}")),
        }
    }

    /// 停掉着色服务（它会自己把颜色还原并关闭载荷）。
    fn stop_color(&mut self, why: &str) {
        if let Some(mut service) = self.service.take() {
            service.stop();
            self.note(
                "着色",
                &format!("窗口载荷已停止（{why}），颜色与标签已还原"),
            );
        }
    }

    /// 把「合并 / 不合并」写进系统：打开写「始终合并」，关闭写「从不合并」。
    fn apply_merge(&self, merge: bool) {
        match unmerge::apply_merge(merge) {
            Ok(line) => self.note("任务栏", &line),
            Err(e) => self.note("任务栏", &format!("应用失败：{e}")),
        }
    }

    /// 退出时把合并等级写回用户原值（没记录过就什么都不做）。
    fn restore_taskbar_level(&self) {
        match unmerge::apply(false) {
            Ok(line) => self.note("任务栏", &line),
            Err(e) => self.note("任务栏", &format!("还原失败：{e}")),
        }
    }

    /// 「隐藏标签」不再需要自己的载荷：它和着色共用一条视觉树连接。
    ///
    /// 之前是两个 DLL 各订阅一次，后连接者独占增量事件流，先连的那个只剩
    /// 连接瞬间的快照——实测 `known=0`，开关打开完全没有反应。
    /// 现在只需让着色服务按当前配置收敛一次，它会把意愿写进 IPC。
    fn apply_hide_labels(&mut self, on: bool) {
        self.note(
            "标签",
            if on {
                "已下发「隐藏标签」"
            } else {
                "已下发「显示标签」"
            },
        );
        self.apply_color();
    }

    /// 只落盘、不写"→ 开/关"那行日志。数值与颜色项用它（值不是布尔，写不出"开/关"）。
    fn save_quietly(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return; // 单测：不碰真实配置。
        };
        if let Err(e) = settings::save(&path, self.config_version, &self.settings) {
            self.note("配置", &format!("保存失败：{e}"));
        }
    }

    fn persist(&mut self, what: &str, on: bool) {
        self.config_version = self.config_version.saturating_add(1);
        let Some(path) = self.config_path.clone() else {
            return; // 单测：不碰真实配置。
        };
        let state = if on { "开" } else { "关" };
        match settings::save(&path, self.config_version, &self.settings) {
            Ok(()) => self.note("配置", &format!("{what} → {state}，已保存")),
            Err(e) => self.note("配置", &format!("{what} → {state}，保存失败：{e}")),
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // 兜底：进程以任何方式结束，着色都必须把颜色还原，别把任务栏留在半截状态。
        self.stop_color("进程结束");
    }
}

/// 着色服务的日志出口。
///
/// `wb-recolor` 只接受 `fn(&str)`（不捕获环境），而日志路径是运行期数据，
/// 所以这里用产品身份重新算一次文件名——[`log_file_name`] 是唯一来源，不会分叉。
fn recolor_log(line: &str) {
    // 单测不写用户的真实日志（原因见 [`Runtime::note`]）。
    if cfg!(test) {
        return;
    }
    logging::note(&log_file_name(&wb_core::identity::BARWRIGHT), "着色", line);
}

/// 把一个开关的新值套到配置上。**值没变就返回 `None`**——调用方据此跳过落盘。
///
/// 抽成纯函数是因为"哪个开关写哪个字段"最容易写错：复制粘贴时忘了改字段名，
/// 界面上的开关就会去改另一个开关。这个映射必须能被测试锁住，而它一旦带着
/// 落盘或注册表副作用就没法在单测里碰了。
fn apply_to_settings(
    current: settings::Settings,
    key: Key,
    on: bool,
) -> Option<settings::Settings> {
    let mut next = current;
    match key {
        Key::Merge => next.taskbar.unmerge = !on,
        Key::HideLabels => next.taskbar.hide_labels = on,
        Key::Autostart => next.app.autostart = on,
        // 「启动时最小化」由 `set_key` 自己处理（不在通用映射里）。
        Key::StartMinimized => return None,
        // 「图标边框」由 `set_key` 自己处理（它有自己的 getter/setter）。
        Key::Border => return None,
        // 「图标背景」同样由 `set_key` 自己处理。
        Key::Background => return None,
        Key::Color(switch) => {
            if !next.color.set(switch, on) {
                return None;
            }
            return Some(next);
        }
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

/// 释放着色载荷。
///
/// 文件名前缀 `ShadeBarTap` 不变（载荷自身与随影共用），但落在栏匠的数据目录、
/// 带栏匠的版本与内容指纹，所以两个产品各有一份，谁升级都不会覆盖对方。
fn ensure_tap_dll(_id: &ProductIdentity) -> Option<PathBuf> {
    let name = format!("ShadeBarTap_v{}_{}.dll", VERSION, env!("BW_TAP_TAG"));
    wb_shell::payload::ensure_embedded(&name, TAP_DLL)
}

/// 窗口里的两个页面。**同一个窗口**，只是切换内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowView {
    /// 功能页：任务栏图标 + 颜色自适应。
    Main,
    /// 设置页：通用 + 外观 + 关于。
    Settings,
}

impl WindowView {
    /// 传给前端的页面名（`navigate` 事件与首次页面提示都用它）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Settings => "settings",
        }
    }
}

/// 窗口那头看到的装配点。
///
/// 它只做两件事：读模型、转发命令。真正的系统操作在 [`Runtime`] 里，
/// 与托盘共用同一份实现——**两条入口不会各写一套逻辑**。
pub struct WindowHost {
    runtime: Arc<Mutex<Runtime>>,
    /// 宿主窗口句柄（整数形态）。「关闭时退出」要靠它把退出消息送回主线程。
    ///
    /// 存 `isize` 而不是 `HWND`：`HWND` 是裸指针、不满足 `Send`，而窗口线程的
    /// 装配点必须 `Send + Sync`。
    hwnd: Option<isize>,
    /// 「下次打开落到哪」与「上次关窗停在哪」。窗口关闭即销毁，
    /// React 状态留不住，页面与所在节只能记在这里（只存内存）。
    views: ViewMemory,
    /// 前端第一次取模型时置位。用来把"窗口开出来了"和"页面真的渲染了"分开记：
    /// 只有前者成功时日志会停在「窗口已打开」，之后再没有下文——
    /// 那正是白屏的样子，排查时没有这一行会走很多弯路。
    frontend_ready: AtomicBool,
}

impl WindowHost {
    /// 用共享状态造一个装配点。
    #[must_use]
    pub fn new(runtime: Arc<Mutex<Runtime>>, hwnd: Option<isize>) -> Self {
        Self {
            runtime,
            hwnd,
            views: ViewMemory::default(),
            frontend_ready: AtomicBool::new(false),
        }
    }

    /// 指定下一次打开窗口要落到哪一页；`None` = 用记住的界面。
    pub fn set_next_view(&self, view: Option<InitialView>) {
        self.views.set_next(view);
    }

    /// 指定下一次打开窗口落到哪一页（该页第一节）。
    pub fn set_next_page(&self, page: WindowView) {
        self.set_next_view(InitialView::new(page.as_str(), None));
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
        // 选文件夹是模态操作，可能停留很久：**不能持运行期锁**，否则托盘线程
        // 会在这期间取不到锁、消息循环卡住。所以这一支在取锁之前处理。
        if let UiCommand::PickPath { id } = &cmd {
            if id.as_str() != DATA_DIR_KEY {
                return Err(format!("未知控件：{id}"));
            }
            let Some(folder) = wb_shell::dialog::pick_folder("选择数据目录")? else {
                return Ok(()); // 用户取消
            };
            return self.lock().change_data_dir(&folder);
        }
        let mut runtime = self.lock();
        match cmd {
            UiCommand::SetToggle { id, on } => runtime.set_toggle(&id, on),
            UiCommand::SetNumber { id, value } => runtime.set_number(&id, value),
            UiCommand::SetColor { id, argb } => runtime.set_color(&id, argb),
            UiCommand::SetChoice { id, choice } => runtime.set_choice(&id, &choice),
            UiCommand::ResetSection { section } => runtime.reset_section(section),
            // 已在上面的早返回分支处理；这里只为穷尽匹配。
            UiCommand::PickPath { .. } => Ok(()),
        }
    }

    fn data_dir(&self) -> Option<PathBuf> {
        Some(config_store::data_dir())
    }

    fn close_action(&self) -> WindowClose {
        self.lock().close_action()
    }

    fn set_next_view(&self, view: Option<InitialView>) {
        self.views.set_next(view);
    }

    fn take_initial_view(&self) -> InitialView {
        self.views.take()
    }

    fn note_view(&self, page: &str, section: Option<&str>) {
        self.views.note(page, section);
    }

    fn request_quit(&self) {
        // 窗口线程不能自己退出：托盘图标与系统还原都在主线程上。
        // 投递一条"托盘退出"命令，让主线程走与菜单完全相同的路径。
        if let Some(hwnd) = self.hwnd {
            host::post_command_raw(hwnd, crate::CMD_QUIT);
        }
    }

    fn update_info(&self) -> Option<UpdateInfo> {
        Some(self.lock().update_info())
    }

    fn check_update(&self) -> Result<UpdateInfo, String> {
        // 联网放在锁外面：最慢要等几秒，持锁会卡住托盘线程。
        let status = update::check(VERSION, update::is_installed());
        let info = update::to_info(&status);
        self.lock().set_update(status);
        Ok(info)
    }

    fn apply_update(&self) -> Result<(), String> {
        let status = self.lock().update.clone();
        if status.state != update::State::Available {
            return Err(String::from("当前没有可用的更新"));
        }
        // 便携版（或发布里缺安装包/校验文件）只把用户送到发布页，绝不替换文件。
        if !status.can_install() {
            return update::open_release_page(&status.page_url);
        }

        {
            let mut runtime = self.lock();
            runtime.update.state = update::State::Downloading;
            runtime.update.note = Some(String::from("正在下载更新…"));
        }
        let setup = update::stage(&status).map_err(|e| {
            let mut runtime = self.lock();
            runtime.update.state = update::State::Error;
            runtime.update.note = Some(format!("下载更新失败：{e}"));
            e
        })?;

        let current = std::env::current_exe().map_err(|e| format!("取当前 exe 失败：{e}"))?;
        let target = update::installed_exe(&current);
        update::spawn_helper(&setup, &target).map_err(|e| {
            let mut runtime = self.lock();
            runtime.update.state = update::State::Error;
            runtime.update.note = Some(format!("启动更新失败：{e}"));
            e
        })?;

        {
            let mut runtime = self.lock();
            runtime.update.state = update::State::Downloading;
            runtime.update.note = Some(String::from("更新已下载，正在安装并重启…"));
            runtime.note("更新", "已启动更新助手，本进程即将退出");
        }
        // 安装包要覆盖正在运行的 exe，所以必须让主线程走正常的退出路径：
        // 它会把任务栏与标签还原，再结束进程。
        if let Some(hwnd) = self.hwnd {
            host::post_command_raw(hwnd, crate::CMD_QUIT);
        }
        Ok(())
    }
}

/// 按真实的功能可用性建模型。
pub fn build_model(rt: &Runtime) -> Model {
    build_model_with(rt, GlomFeature.availability())
}

/// 按指定的可用性建模型。测试用它覆盖"功能不可用"这一支。
pub fn build_model_with(rt: &Runtime, availability: Availability) -> Model {
    // 任务栏：一张卡片，子标题说清这张卡在管什么（节名已经叫「任务栏图标」，
    // 所以子标题落到更具体的「图标与标签」上）。
    let taskbar = vec![Group::new(
        "taskbar-toggles",
        "图标与标签",
        glom_rows(rt, availability),
    )];

    // 基本：一个总开关 + 采样间隔。阈值与平滑系数刻意不在这里（见
    // `wb_recolor::settings::SLIDER_FIELDS` 的注释）。
    let basic = Group::new(
        "color-basic",
        "基本",
        vec![
            Row::Toggle(color_toggle(rt, ColorSwitch::Enabled)),
            // 总开关关着时，其下所有项灰显不可编辑（总开关本身保持可用）。
            Row::Field(slider(rt, "color.interval").enabled_when("color.enabled")),
        ],
    );

    // 配色：四态图标背景 + 两种图标边框 + 其余元素。
    //
    // 四种背景的透明度滑块与颜色**同一行**（滑块在暗底色块左侧）；
    // 边框开关紧挨在边框两行之前。
    let palette = Group::new("color-palette", "配色", {
        let mut rows = Vec::new();
        for (id, label, dark, light, alpha) in COLOR_PAIRS {
            // 四种背景只在「图标背景」总开关打开时可编辑。
            let bg_row = id.starts_with("bg-");
            // 两条边框颜色只在「图标边框」开关打开时可编辑。
            let border_row = id == "border-hover" || id == "border-selected";
            let mut dark_field = color_field(rt, dark).enabled_when("color.enabled");
            let mut light_field = color_field(rt, light).enabled_when("color.enabled");
            if bg_row {
                dark_field = dark_field.enabled_when("color.bg-on");
                light_field = light_field.enabled_when("color.bg-on");
            }
            if border_row {
                dark_field = dark_field.enabled_when("color.border-on");
                light_field = light_field.enabled_when("color.border-on");
            }
            let mut pair = ColorPair::new(id, label, dark_field, light_field);
            if let Some(key) = alpha {
                let mut alpha_field = slider(rt, key).enabled_when("color.enabled");
                if bg_row {
                    alpha_field = alpha_field.enabled_when("color.bg-on");
                }
                if border_row {
                    alpha_field = alpha_field.enabled_when("color.border-on");
                }
                pair = pair.with_alpha(alpha_field);
            }
            // 背景总开关放在四种背景的最上方（默认背景那行之前）。
            if id == "bg-default" {
                rows.push(Row::Toggle(bg_toggle(rt).enabled_when("color.enabled")));
            }
            // 边框开关放在两条边框颜色**上面**。
            if id == "border-hover" {
                rows.push(Row::Toggle(border_toggle(rt).enabled_when("color.enabled")));
            }
            rows.push(Row::Colors(pair));
        }
        rows
    });

    // 判定区域：先判定粒度，再按任务栏从左到右排三个区。
    // 总开关关着时整组灰显；图标区的起点与宽度**始终显示**，只有该区关闭时禁用。
    let regions = Group::new(
        "color-regions",
        "判定区域",
        vec![
            Row::Field(choice(rt, "color.mode").enabled_when("color.enabled")),
            Row::Toggle(
                color_toggle(rt, ColorSwitch::RegionIcons)
                    .enabled_when("color.enabled")
                    .enabled_when_choice("color.mode", "per-region"),
            ),
            Row::Field(
                slider(rt, "color.region-width")
                    .enabled_when("color.enabled")
                    .enabled_when("color.region-icons")
                    .enabled_when_choice("color.mode", "per-region"),
            ),
            Row::Field(
                choice(rt, "color.region-anchor")
                    .enabled_when("color.enabled")
                    .enabled_when("color.region-icons")
                    .enabled_when_choice("color.mode", "per-region"),
            ),
            Row::Toggle(
                color_toggle(rt, ColorSwitch::RegionTray)
                    .enabled_when("color.enabled")
                    .enabled_when_choice("color.mode", "per-region"),
            ),
            Row::Toggle(
                color_toggle(rt, ColorSwitch::RegionClock)
                    .enabled_when("color.enabled")
                    .enabled_when_choice("color.mode", "per-region"),
            ),
        ],
    );

    let color = vec![basic, palette, regions];

    // 软件设置：通用（启动与关闭）与外观（主题色）。它们与功能开关在同一个
    // 模型里，由前端按页面分组显示——同一个窗口，不另开进程/窗口。
    let app = vec![app_settings::app_group(&AppValues {
        autostart: rt.settings.app.autostart,
        start_minimized: rt.settings.app.start_minimized,
        close_action: settings::CloseAction::from_index(rt.settings.app.close_action),
        tray_single: settings::TrayAction::from_index(rt.settings.app.tray_single),
        tray_double: settings::TrayAction::from_index(rt.settings.app.tray_double),
        data_dir: display_data_dir(),
    })];
    let appearance = vec![app_settings::appearance_group(&AppearanceValues {
        theme: settings::ThemeChoice::from_index(rt.settings.appearance.theme),
        accent: settings::Accent::from_index(rt.settings.appearance.accent),
    })];

    // 各节是否已等于默认值：只比较"恢复默认"会动的项（数据目录不参与）。
    let defaults = settings::defaults();
    let at_taskbar = rt.settings.taskbar == defaults.taskbar;
    let at_color = rt.settings.color == defaults.color;
    let at_app = rt.settings.app == defaults.app;
    let at_appearance = rt.settings.appearance == defaults.appearance;

    assemble(
        product_info(rt),
        Capabilities {
            taskbar: true,
            color: true,
            appearance: true,
            app: true,
            ..Capabilities::none()
        },
        vec![
            SectionContent::new(SectionId::Taskbar, taskbar).at_defaults(at_taskbar),
            SectionContent::new(SectionId::Color, color).at_defaults(at_color),
            SectionContent::new(SectionId::App, app).at_defaults(at_app),
            SectionContent::new(SectionId::Appearance, appearance).at_defaults(at_appearance),
        ],
    )
    .with_accent(settings::accent_key(rt.settings.appearance.accent))
    .with_theme(settings::theme_key(rt.settings.appearance.theme))
}

/// 窗口唯一的一份产品信息。
fn product_info(rt: &Runtime) -> ProductInfo {
    ProductInfo {
        name: rt.id.full_name().to_string(),
        version: VERSION.to_string(),
        data_dir: display_data_dir(),
    }
}

fn glom_rows(rt: &Runtime, availability: Availability) -> Vec<Row> {
    // 界面上的「合并」= 落盘位的 `!unmerge`；两个开关都从 `Key` 取 ID，
    // 保证"模型里有什么"与"能改什么"是同一份清单。
    let specs = [
        (
            Key::Merge,
            "合并任务栏图标",
            !rt.settings.taskbar.unmerge,
            "打开后同一程序的窗口折叠成一个图标；关闭则逐个排开。",
        ),
        (
            Key::HideLabels,
            "隐藏标签",
            rt.settings.taskbar.hide_labels,
            "只留图标，去掉按钮上的文字。",
        ),
    ];
    specs
        .into_iter()
        .map(|(key, label, on, hint)| {
            let toggle = if availability.is_ready() {
                Toggle::new(ItemId::new(key.id()), label, on).with_hint(hint)
            } else {
                Toggle::unavailable(ItemId::new(key.id()), label, on, availability.describe())
                    .with_hint(hint)
            };
            Row::Toggle(toggle)
        })
        .collect()
}

/// 一个滑块。键只认 [`SLIDER_FIELDS`]（界面上真正显示的四个）。
fn slider(rt: &Runtime, key: &str) -> Field {
    let spec = wb_recolor::settings::SLIDER_FIELDS
        .iter()
        .find(|f| f.key == key)
        .expect("滑块键必须在 SLIDER_FIELDS 里");
    let value = rt
        .settings
        .color
        .number(key)
        .unwrap_or(spec.default_value());
    let (lo, hi) = spec.range();
    // 步长：采样间隔 100 ms 一档（细调没有意义），其余 1。
    let step = if key == "color.interval" { 100 } else { 1 };
    let field = Field::number(ItemId::new(key), spec.title, value, lo, hi, step, spec.unit);
    // 内部仍存毫秒，界面按秒显示（0.2–5.0s）。
    if key == "color.interval" {
        field.with_scale(1000, 1)
    } else {
        field
    }
}

/// 一个分项色（下标对应 [`COLOR_FIELDS`]）。
fn color_field(rt: &Runtime, index: usize) -> Field {
    let (key, label) = COLOR_FIELDS[index];
    let argb = rt.settings.color.color(key).unwrap_or(0xFFFF_FFFF);
    Field::color(ItemId::new(key), label, argb)
}

/// 一个着色下拉（判定粒度 / 图标区起点），画成分段控件。
fn choice(rt: &Runtime, key: &str) -> Field {
    let title = wb_recolor::settings::field_title(key).unwrap_or(key);
    let options: Vec<ChoiceOption> = choice_options(key)
        .unwrap_or(&[])
        .iter()
        .map(|(value, label)| ChoiceOption::new(*value, *label))
        .collect();
    let current = wb_recolor::settings::choice_value(&rt.settings.color, key).unwrap_or_default();
    // 选项都是短词（2–4 个字），分段控件比下拉少一次点击、也少一层遮挡。
    let field = Field::segmented(ItemId::new(key), title, current, options);
    if key == "color.region-anchor" {
        // 选项文字压短了，完整解释挪到行说明里（2026-12-08 用户要求）。
        field.with_hint(
            "跟随系统：任务栏图标左对齐时从左侧起算、居中时以图标区为中心；左侧 / 居中为固定起点。",
        )
    } else {
        field
    }
}

/// 图标背景总开关（追加项，不属于 [`ColorSwitch`]，避免旧配置下标漂移）。
fn bg_toggle(rt: &Runtime) -> Toggle {
    Toggle::new(
        ItemId::new("color.bg-on"),
        "图标背景",
        rt.settings.color.bg_on(),
    )
    .with_hint("控制图标背景·默认/悬停/选中/通知四种底色；关闭时完全使用系统原样。")
}

/// 图标边框总开关（追加项，不属于 [`ColorSwitch`]，避免旧配置下标漂移）。
fn border_toggle(rt: &Runtime) -> Toggle {
    Toggle::new(
        ItemId::new("color.border-on"),
        "图标边框",
        rt.settings.color.border_on(),
    )
    .with_hint("给任务栏图标加一圈 1px 边框；关闭时完全使用系统原样。")
}

/// 单个着色开关。
fn color_toggle(rt: &Runtime, switch: ColorSwitch) -> Toggle {
    let on = rt.settings.color.get(switch);
    let hint = switch.hint();
    let toggle = Toggle::new(ItemId::new(switch.key()), switch.label(), on);
    if hint.is_empty() {
        toggle
    } else {
        toggle.with_hint(hint)
    }
}

/// 当前数据目录的展示形态：统一以 `\` 结尾。
fn display_data_dir() -> String {
    with_trailing_separator(&config_store::data_dir())
}

fn with_trailing_separator(dir: &Path) -> String {
    let shown = dir.display().to_string();
    if shown.ends_with('\\') {
        shown
    } else {
        format!("{shown}\\")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core::identity::BARWRIGHT;
    use wb_recolor::settings::{COLOR_COUNT, SLIDER_FIELDS};
    use wb_ui::Control;

    fn runtime(unmerge: bool, hide_labels: bool) -> Runtime {
        let defaults = settings::defaults();
        let mut rt = Runtime::new(
            &BARWRIGHT,
            settings::Settings {
                taskbar: settings::Taskbar {
                    unmerge,
                    hide_labels,
                },
                ..defaults
            },
        );
        // 单测绝不能写用户的真实配置。
        rt.config_path = None;
        rt
    }

    fn on(model: &Model, key: &str) -> Option<bool> {
        model.toggle(&ItemId::new(key)).map(|t| t.on)
    }

    /// 窗口里出现的开关必须都能反查回动作，且数量等于 [`Key`] 的全集。
    ///
    /// 这条是字符串化 ID 的兜底：模型里冒出一个 `from_id` 认不出的键，
    /// 用户点它只会得到一句"未知开关"。
    #[test]
    fn every_model_toggle_resolves_back_to_a_key() {
        let model = build_model_with(&runtime(false, false), Availability::Ready);
        let mut seen = 0;
        for toggle in model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| {
                g.rows.iter().filter_map(|row| match row {
                    Row::Toggle(t) => Some(t),
                    _ => None,
                })
            })
        {
            assert!(
                Key::from_id(toggle.id.as_str()).is_some(),
                "模型里的开关 {} 无法反查成动作",
                toggle.id
            );
            seen += 1;
        }
        // 界面上只有 2 个任务栏项 + 总开关 + 三个判定区 + 开机自启。
        // 元素开关（时间/日期/托盘/指示条）与「持续跟随壁纸」已不再显示，
        // 但 `Key` 仍认它们（旧配置文件里还在），所以这里是"至少"。
        assert_eq!(
            seen,
            2 + 1 + 3 + 1 + 1 + 1 + 1,
            "开关数量 = 2 个任务栏项 + 颜色总开关 + 3 个判定区 + 开机自启动 + 启动时最小化 + 图标边框 + 图标背景"
        );
    }

    /// 模型里的每个字段都必须被功能 crate 认出来——滑块拖了没反应是最难查的一类 bug。
    #[test]
    fn every_model_field_is_known_to_the_feature() {
        let rt = runtime(false, false);
        let model = build_model_with(&rt, Availability::Ready);
        let mut seen = 0;
        for row in model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.rows.iter())
        {
            let fields: Vec<&Field> = match row {
                Row::Field(f) => vec![f],
                Row::Colors(p) => {
                    let mut fields = vec![&p.dark, &p.light];
                    if let Some(alpha) = &p.alpha {
                        fields.push(alpha);
                    }
                    fields
                }
                Row::Toggle(_) => Vec::new(),
            };
            for field in fields {
                let key = field.id.as_str();
                let known = match &field.control {
                    Control::Number { .. } => rt.settings.color.number(key).is_some(),
                    Control::Color { .. } => rt.settings.color.color(key).is_some(),
                    // 主题色是产品自己的选项；关窗行为与托盘点击两项是产品选项、
                    // 画成分段控件，不在着色功能里。
                    Control::Choice { .. } => key == ACCENT_KEY,
                    Control::Segmented { .. } => {
                        key == CLOSE_ACTION_KEY
                            || key == TRAY_SINGLE_KEY
                            || key == TRAY_DOUBLE_KEY
                            || wb_recolor::settings::choice_options(key).is_some()
                    }
                    // 主题四档用磁贴画，选项仍归产品自己所有（见 `appearance_group`）。
                    Control::Tiles { .. } => key == THEME_KEY,
                    // 数据目录同样是产品自己的项。
                    Control::Path { .. } => key == DATA_DIR_KEY,
                };
                assert!(known, "字段 {key} 在功能 crate 里不存在");
                seen += 1;
            }
        }
        assert_eq!(
            seen,
            // 亮度阈值与平滑系数只在随影显示，栏匠不画这两项。
            SLIDER_FIELDS.len() - 2 + COLOR_COUNT + 2 + 6,
            "字段数量 = 全部滑块（含配色行内透明度）+ 二十个分项色 + 两个着色下拉 + 主题色 + 明暗 + 关窗行为 + 左键单击/双击托盘图标 + 数据目录"
        );
    }

    /// 短选项必须是分段控件；外观卡片的主题行不重复「主题」；起点第一项是「跟随系统」。
    #[test]
    fn short_choices_render_as_segments_and_theme_row_hides_label() {
        let rt = runtime(false, false);
        let model = build_model_with(&rt, Availability::Ready);
        for key in [
            "color.mode",
            "color.region-anchor",
            CLOSE_ACTION_KEY,
            TRAY_SINGLE_KEY,
            TRAY_DOUBLE_KEY,
        ] {
            let field = model.field(&ItemId::new(key)).expect("字段必须存在");
            assert!(
                matches!(&field.control, Control::Segmented { .. }),
                "{key} 必须是分段控件"
            );
        }
        // 选项文案压短：分段里出现长括号说明会挤成一条缝；默认选中第一项「跟随系统」。
        let anchor_field = model
            .field(&ItemId::new("color.region-anchor"))
            .expect("起点");
        let Control::Segmented { options, value, .. } = &anchor_field.control else {
            panic!("必须是分段控件");
        };
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, vec!["跟随系统", "左侧", "居中"]);
        assert_eq!(value, "follow", "默认选中跟随系统");
        assert!(anchor_field.hint.is_some(), "完整解释要写进说明行");

        // 主题行：标签藏起来（只藏字），但语义还在。
        let theme = model.field(&ItemId::new(THEME_KEY)).expect("主题");
        assert!(theme.hide_label, "外观卡片里的主题行不得再写一遍「主题」");
        assert_eq!(theme.label, "主题", "读屏与报错仍要用这个标签");
        // 「主题色」等其他行不受影响。
        let accent = model.field(&ItemId::new(ACCENT_KEY)).expect("主题色");
        assert!(!accent.hide_label);
    }

    /// 「判定区域」的行序必须与任务栏从左到右一致：先粒度，再三个区。
    ///
    /// 用户按界面上的位置找东西；顺序错了不会报错，但要人重新认一遍。
    /// 图标区的两个参数必须紧跟该区、并且只在该区打开时出现。
    #[test]
    fn region_rows_are_ordered_like_the_taskbar() {
        let model = build_model_with(&runtime(false, false), Availability::Ready);
        let group = model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .find(|g| g.id == "color-regions")
            .expect("判定区域组必须存在");

        let ids: Vec<&str> = group
            .rows
            .iter()
            .map(|row| match row {
                Row::Toggle(t) => t.id.as_str(),
                Row::Field(f) => f.id.as_str(),
                Row::Colors(p) => p.id.as_str(),
            })
            .collect();
        assert_eq!(
            ids,
            vec![
                "color.mode",
                "color.region-icons",
                "color.region-width",
                "color.region-anchor",
                "color.region-tray",
                "color.region-clock",
            ],
            "顺序必须与任务栏从左到右一致，粒度在最上"
        );

        // 图标区的两个参数绑定在图标区开关上：区关掉后仍然显示，但必须灰显不可调
        // （用户口径：不再折叠收起）。
        for row in &group.rows {
            if let Row::Field(f) = row {
                if f.id.as_str() == "color.region-width" || f.id.as_str() == "color.region-anchor" {
                    let deps: Vec<&str> = f.enabled_when.iter().map(ItemId::as_str).collect();
                    assert_eq!(
                        deps,
                        vec!["color.enabled", "color.region-icons"],
                        "{} 必须在总开关或图标区关闭时禁用",
                        f.id
                    );
                    assert_eq!(f.visible_when, None, "{} 不得再随图标区开关折叠", f.id);
                }
            }
        }

        // 全任务栏统一时，粒度下方的所有分区设置都必须灰显（choiceWhen）。
        for row in &group.rows {
            let (id, conditions) = match row {
                Row::Field(f) if f.id.as_str() != "color.mode" => (f.id.as_str(), &f.choice_when),
                Row::Toggle(t) => (t.id.as_str(), &t.choice_when),
                _ => continue,
            };
            assert_eq!(conditions.len(), 1, "{id} 必须受判定粒度约束");
            assert_eq!(conditions[0].id.as_str(), "color.mode");
            assert_eq!(conditions[0].value, "per-region");
        }
    }

    /// 配色区：四态图标背景 → 边框开关 + 两行边框 → 其余元素。
    ///
    /// 四种背景的透明度滑块必须挂在**同一行**里（`pair.alpha`），
    /// 边框开关紧挨在边框两行之前。
    #[test]
    fn palette_rows_pair_dark_and_light() {
        let model = build_model_with(&runtime(false, false), Availability::Ready);
        let group = model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .find(|g| g.id == "color-palette")
            .expect("配色组必须存在");

        let mut labels = Vec::new();
        let mut alphas: Vec<(&str, Option<&str>)> = Vec::new();
        let mut border_on_at = None;
        let mut bg_on_at = None;
        for (index, row) in group.rows.iter().enumerate() {
            match row {
                Row::Colors(pair) => {
                    labels.push(pair.label.as_str());
                    // 一行两格必须一暗一亮，否则界面上看不出区别。
                    assert!(
                        pair.dark.id.as_str().ends_with("on-dark")
                            && pair.light.id.as_str().ends_with("on-light"),
                        "{} 的两格必须分别是暗底与亮底",
                        pair.label
                    );
                    alphas.push((pair.id.as_str(), pair.alpha.as_ref().map(|a| a.id.as_str())));
                }
                Row::Toggle(t) if t.id.as_str() == "color.border-on" => border_on_at = Some(index),
                Row::Toggle(t) if t.id.as_str() == "color.bg-on" => bg_on_at = Some(index),
                _ => {}
            }
        }
        assert_eq!(bg_on_at, Some(0), "图标背景开关必须在四种背景的最上方");
        assert_eq!(border_on_at, Some(5), "边框开关必须在两条边框颜色上面");
        for row in &group.rows {
            let Row::Colors(pair) = row else { continue };
            if !pair.id.as_str().starts_with("bg-") {
                continue;
            }
            for field in [&pair.dark, &pair.light] {
                assert!(
                    field
                        .enabled_when
                        .iter()
                        .any(|d| d.as_str() == "color.bg-on"),
                    "{} 必须在图标背景关闭时禁用",
                    field.id
                );
            }
            if let Some(alpha) = &pair.alpha {
                assert!(
                    alpha
                        .enabled_when
                        .iter()
                        .any(|d| d.as_str() == "color.bg-on"),
                    "{} 必须在图标背景关闭时禁用",
                    alpha.id
                );
            }
        }
        for row in &group.rows {
            let Row::Colors(pair) = row else { continue };
            if pair.id.as_str() != "border-hover" && pair.id.as_str() != "border-selected" {
                continue;
            }
            for field in [&pair.dark, &pair.light] {
                assert!(
                    field
                        .enabled_when
                        .iter()
                        .any(|d| d.as_str() == "color.border-on"),
                    "{} 必须在图标边框关闭时禁用",
                    field.id
                );
            }
            let alpha = pair.alpha.as_ref().expect("边框行必须有透明度滑块");
            assert!(
                alpha
                    .enabled_when
                    .iter()
                    .any(|d| d.as_str() == "color.border-on"),
                "{} 必须在图标边框关闭时禁用",
                alpha.id
            );
        }
        assert_eq!(
            labels,
            vec![
                "图标背景·默认",
                "图标背景·悬停",
                "图标背景·选中",
                "图标背景·通知",
                "图标边框 · 悬停",
                "图标边框 · 选中",
                "正常态指示条",
                "选中态指示条",
                "托盘图标",
                "时间日期"
            ],
            "行序按用户口径：四种背景 → 两种边框 → 其余元素"
        );
        assert_eq!(
            alphas,
            vec![
                ("bg-default", Some("color.bg-default-alpha")),
                ("bg-hover", Some("color.bg-hover-alpha")),
                ("bg-selected", Some("color.bg-selected-alpha")),
                ("bg-attention", Some("color.bg-attention-alpha")),
                ("border-hover", Some("color.border-hover-alpha")),
                ("border-selected", Some("color.border-selected-alpha")),
                ("normal", Some("color.alpha")),
                ("selected", None),
                ("tray", None),
                ("clock", None),
            ],
            "四种背景、两种边框与正常态指示条的透明度必须挂在各自颜色行内"
        );
    }

    /// 每张卡片都要有子标题。
    ///
    /// 用户口径：子标题留下、小字说明删掉；卡片没有名字时用户只能靠内容猜这张卡
    /// 在管什么。小字说明已经从 `Group` 结构里删掉了，那条由编译器保证。
    #[test]
    fn every_group_has_a_title() {
        let model = build_model_with(&runtime(false, false), Availability::Ready);
        let mut seen = 0;
        for group in model.sections.iter().flat_map(|s| s.groups.iter()) {
            assert!(!group.title.trim().is_empty(), "组 {} 没有子标题", group.id);
            seen += 1;
        }
        assert_eq!(seen, 6, "任务栏一张 + 颜色三张 + 通用一张 + 外观一张");
    }

    /// 「外观」节：主题色默认橙，四个选项齐全，改完能落盘再读回来。
    ///
    /// 主题色是产品自己的设置项（窗口层只当普通下拉渲染），最容易在
    /// "模型里有、后端不认"或"存了但读不回"这两处出错。
    #[test]
    fn accent_theme_defaults_to_orange_and_roundtrips() {
        let rt = runtime(false, false);
        let model = build_model(&rt);
        assert_eq!(model.accent, "orange", "默认橙");

        let field = model
            .field(&ItemId::new(ACCENT_KEY))
            .expect("主题色字段必须存在");
        let Control::Choice { value, options } = &field.control else {
            panic!("主题色必须是下拉");
        };
        assert_eq!(value, "orange");
        assert_eq!(
            options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            vec!["orange", "pink", "green", "blue", "purple"],
            "展示顺序：橙、粉、绿、蓝、紫"
        );

        // 改一个、落盘、再读回来。
        assert_eq!(settings::accent_index("purple"), Some(3));
        let mut changed = settings::defaults();
        changed.appearance.accent = settings::accent_index("purple").expect("紫");
        assert_eq!(settings::accent_key(changed.appearance.accent), "purple");
    }

    /// 老配置（没有主题色这一项）读进来取橙，不当成损坏。
    #[test]
    fn legacy_config_without_accent_uses_orange() {
        let mut legacy = vec![0; settings::ITEM_ACCENT];
        legacy[settings::ITEM_UNMERGE] = 1;
        legacy[settings::ITEM_HIDE_LABELS] = 1;
        let parsed = settings::migrate(&legacy);
        assert_eq!(settings::accent_key(parsed.appearance.accent), "orange");
        assert_eq!(settings::theme_key(parsed.appearance.theme), "follow");
    }

    /// 「主题」默认跟随系统、四个选项齐全、改完能读回。
    #[test]
    fn theme_defaults_to_follow_and_roundtrips() {
        let mut rt = runtime(false, false);
        let model = build_model(&rt);
        assert_eq!(model.theme, "follow", "默认跟随系统");
        let field = model
            .field(&ItemId::new(THEME_KEY))
            .expect("主题字段必须存在");
        let Control::Tiles { value, options } = &field.control else {
            panic!("主题必须画成磁贴");
        };
        assert_eq!(value, "follow");
        assert_eq!(
            options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            vec!["follow", "light", "dark", "custom"]
        );
        rt.set_choice(&ItemId::new(THEME_KEY), "dark")
            .expect("深色");
        assert_eq!(
            rt.settings.appearance.theme,
            settings::theme_index("dark").expect("深色")
        );
        assert_eq!(build_model(&rt).theme, "dark");
    }

    /// 未知主题必须被拒绝，且不改配置。
    #[test]
    fn unknown_theme_is_rejected() {
        let mut rt = runtime(false, false);
        let err = rt
            .set_choice(&ItemId::new(THEME_KEY), "sepia")
            .expect_err("未知主题必须被拒绝");
        assert!(err.contains("主题"), "错误要说清楚：{err}");
        assert_eq!(rt.settings.appearance.theme, 0);
    }

    /// 定一个未知的强调色必须被拒绝，且不改配置。
    #[test]
    fn unknown_accent_is_rejected() {
        let mut rt = runtime(false, false);
        let err = rt
            .set_choice(&ItemId::new(ACCENT_KEY), "chartreuse")
            .expect_err("未知强调色必须被拒绝");
        assert!(err.contains("强调色"), "错误要说清楚：{err}");
        assert_eq!(rt.settings.appearance.accent, 0, "被拒绝的命令不得改配置");
        assert_eq!(rt.config_version, 1, "被拒绝的命令不得落盘");
    }

    /// 一个窗口、一份模型：功能页两节 + 设置页三节，顺序固定。
    #[test]
    fn model_has_function_and_settings_sections_in_order() {
        let model = build_model(&runtime(false, false));
        let ids: Vec<SectionId> = model.sections.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            vec![
                SectionId::Taskbar,
                SectionId::Color,
                SectionId::App,
                SectionId::Appearance,
                SectionId::About,
            ]
        );
    }

    /// 设置页看到的三节：通用 + 外观 + 关于，顺序固定。
    #[test]
    fn settings_page_sections_are_general_appearance_and_about() {
        let model = build_model(&runtime(false, false));
        let settings: Vec<SectionId> = model
            .sections
            .iter()
            .map(|s| s.id)
            .filter(|id| {
                matches!(
                    id,
                    SectionId::App | SectionId::Appearance | SectionId::About
                )
            })
            .collect();
        assert_eq!(
            settings,
            vec![SectionId::App, SectionId::Appearance, SectionId::About]
        );
        let general = model
            .sections
            .iter()
            .find(|s| s.id == SectionId::App)
            .expect("通用节必须存在");
        assert_eq!(general.title, "通用");
    }

    /// 「通用」节的三行：开机自启、关闭窗口时、数据目录。顺序即界面顺序。
    #[test]
    fn settings_general_group_lists_startup_close_and_data_dir() {
        let model = build_model(&runtime(false, false));
        let group = model
            .sections
            .iter()
            .find(|s| s.id == SectionId::App)
            .and_then(|s| s.groups.first())
            .expect("通用节必须有一张卡片");
        let ids: Vec<&str> = group
            .rows
            .iter()
            .map(|row| match row {
                Row::Toggle(t) => t.id.as_str(),
                Row::Field(f) => f.id.as_str(),
                Row::Colors(p) => p.id.as_str(),
            })
            .collect();
        assert_eq!(
            ids,
            vec![
                AUTOSTART_KEY,
                START_MINIMIZED_KEY,
                CLOSE_ACTION_KEY,
                TRAY_SINGLE_KEY,
                TRAY_DOUBLE_KEY,
                DATA_DIR_KEY,
            ]
        );
        assert_eq!(on(&model, "autostart"), Some(true), "开机自启动默认开");
        assert_eq!(
            on(&model, "app.start-minimized"),
            Some(true),
            "启动时最小化默认开"
        );

        // 数据目录以只读路径控件出现，值与后端解析出的目录一致。
        let field = model
            .field(&ItemId::new(DATA_DIR_KEY))
            .expect("数据目录字段必须存在");
        let Control::Path { value } = &field.control else {
            panic!("数据目录必须是路径控件");
        };
        assert!(!value.trim().is_empty(), "路径不能为空");
        assert!(value.ends_with('\\'), "展示形态以分隔符结尾：{value}");
    }

    /// 关窗行为的默认值与切换：默认隐藏到托盘，设为「退出程序」后
    /// 窗口层拿到的是 `Quit`。
    #[test]
    fn close_action_follows_settings() {
        let mut rt = runtime(false, false);
        assert_eq!(rt.close_action(), WindowClose::Hide);
        rt.set_choice(&ItemId::new(CLOSE_ACTION_KEY), "quit")
            .expect("退出程序是合法选项");
        assert_eq!(
            rt.settings.app.close_action,
            settings::CloseAction::Quit.index()
        );
        assert_eq!(rt.close_action(), WindowClose::Quit);

        let err = rt
            .set_choice(&ItemId::new(CLOSE_ACTION_KEY), "nope")
            .expect_err("未知行为必须被拒绝");
        assert!(err.contains("关窗行为"), "错误要说清楚：{err}");
        assert_eq!(
            rt.settings.app.close_action,
            settings::CloseAction::Quit.index()
        );
    }

    /// 左键单击 / 双击托盘图标两项独立落盘，默认单击无操作、双击打开软件界面。
    #[test]
    fn tray_click_choices_map_to_two_independent_settings() {
        let mut rt = runtime(false, false);
        assert_eq!(
            rt.settings.app.tray_single,
            settings::TrayAction::None.index()
        );
        assert_eq!(
            rt.settings.app.tray_double,
            settings::TrayAction::Open.index()
        );

        rt.set_choice(&ItemId::new(TRAY_SINGLE_KEY), "open")
            .expect("打开软件界面是合法选项");
        assert_eq!(
            rt.settings.app.tray_single,
            settings::TrayAction::Open.index()
        );
        assert_eq!(
            rt.settings.app.tray_double,
            settings::TrayAction::Open.index()
        );

        rt.set_choice(&ItemId::new(TRAY_DOUBLE_KEY), "none")
            .expect("无操作是合法选项");
        assert_eq!(
            rt.settings.app.tray_single,
            settings::TrayAction::Open.index()
        );
        assert_eq!(
            rt.settings.app.tray_double,
            settings::TrayAction::None.index()
        );

        let err = rt
            .set_choice(&ItemId::new(TRAY_SINGLE_KEY), "single")
            .expect_err("旧选项键不再合法");
        assert!(err.contains("左键单击托盘图标") || err.contains("托盘左键动作"));
        assert_eq!(
            rt.settings.app.tray_single,
            settings::TrayAction::Open.index()
        );

        let model = build_model_with(&rt, Availability::Ready);
        let single = model
            .field(&ItemId::new(TRAY_SINGLE_KEY))
            .expect("左键单击字段");
        let double = model
            .field(&ItemId::new(TRAY_DOUBLE_KEY))
            .expect("左键双击字段");
        assert!(single.hint.is_none());
        assert!(double.hint.is_none());
    }

    /// 首次页面提示取一次就清空：之后前端再怎么刷新都不会被拉回设置页。
    #[test]
    fn initial_view_is_taken_once() {
        let host = WindowHost::new(Arc::new(Mutex::new(runtime(false, false))), None);
        assert_eq!(
            host.take_initial_view(),
            InitialView::default(),
            "没指定时回主界面"
        );
        host.set_next_view(InitialView::new("settings", None));
        assert_eq!(
            host.take_initial_view().page,
            "settings",
            "托盘「设置…」要先落到设置页"
        );
        assert_eq!(
            host.take_initial_view(),
            InitialView::default(),
            "取走即回到记住的界面"
        );
    }

    /// 关窗销毁后重开要回到原来的页面与节——这条锁住"前端上报 → 装配点记住 → 重开取出"。
    #[test]
    fn remembered_view_survives_window_destroy() {
        let host = WindowHost::new(Arc::new(Mutex::new(runtime(false, false))), None);
        host.note_view("settings", Some("appearance"));
        assert_eq!(
            host.take_initial_view(),
            InitialView::new("settings", Some("appearance")).expect("合法页面"),
            "重开必须回到关窗前的页面与所在节"
        );
    }

    /// 恢复默认只动自己那一节：外观变回橙，通用变回默认，任务栏配置不受影响。
    #[test]
    fn reset_section_only_touches_its_own_section() {
        let mut rt = runtime(false, false);
        rt.settings.appearance.accent = 3;
        rt.settings.appearance.theme = 2;
        rt.settings.app.close_action = settings::CloseAction::Quit.index();
        rt.settings.app.autostart = true;
        rt.settings.app.tray_single = settings::TrayAction::Open.index();
        rt.settings.app.tray_double = settings::TrayAction::None.index();

        rt.reset_section(SectionId::Appearance)
            .expect("外观可恢复默认");
        assert_eq!(rt.settings.appearance.accent, 0, "外观恢复成默认橙");
        assert_eq!(rt.settings.appearance.theme, 0, "明暗恢复成跟随系统");
        assert_eq!(
            rt.settings.app.close_action,
            settings::CloseAction::Quit.index(),
            "恢复外观不许碰通用"
        );

        rt.reset_section(SectionId::App).expect("通用可恢复默认");
        assert_eq!(
            rt.settings.app.close_action,
            settings::CloseAction::HideToTray.index(),
            "通用恢复默认关窗行为"
        );
        assert!(rt.settings.app.autostart, "通用恢复默认开启开机自启动");
        assert!(
            rt.settings.app.start_minimized,
            "通用恢复默认开启启动时最小化"
        );
        assert_eq!(
            rt.settings.app.tray_single,
            settings::TrayAction::None.index(),
            "通用恢复默认左键单击无操作"
        );
        assert_eq!(
            rt.settings.app.tray_double,
            settings::TrayAction::Open.index(),
            "通用恢复默认左键双击打开软件界面"
        );
        assert!(!rt.settings.taskbar.unmerge, "恢复通用不许碰任务栏");
        assert!(!rt.settings.taskbar.hide_labels, "恢复通用不许碰任务栏");
    }

    /// 「关于」没有可恢复项，必须明确拒绝而不是悄悄成功。
    #[test]
    fn reset_about_section_is_rejected() {
        let mut rt = runtime(false, false);
        let err = rt
            .reset_section(SectionId::About)
            .expect_err("关于没有可恢复的默认值");
        assert!(err.contains("关于"), "错误要说清楚：{err}");
        assert_eq!(rt.config_version, 1, "被拒绝的恢复不得落盘");
    }

    /// 更新状态默认是"尚未检查"，且能原样交给窗口；便携版不允许一键安装。
    #[test]
    fn update_status_is_exposed_to_the_window() {
        let mut rt = runtime(false, false);
        let info = rt.update_info();
        assert_eq!(info.state, "idle");
        assert_eq!(info.current, VERSION);
        assert!(info.latest.is_none());
        assert!(!info.can_install);

        let mut status = update::Status::idle(VERSION, true);
        status.state = update::State::Available;
        status.latest = Some(String::from("0.4.0"));
        status.setup_url = Some(String::from("https://example/setup"));
        status.setup_digest = Some("a".repeat(64));
        status.note = Some(String::from("发现新版本 v0.4.0。"));
        rt.set_update(status);

        let info = rt.update_info();
        assert_eq!(info.state, "available");
        assert_eq!(info.latest.as_deref(), Some("0.4.0"));
        assert!(info.installed, "安装版才允许一键更新");
        assert!(info.can_install);
        assert_eq!(info.note.as_deref(), Some("发现新版本 v0.4.0。"));
    }

    /// 窗口上看到的开关状态必须就是配置里的值，不能各存一份。
    ///
    /// 「合并」显示的是落盘位的**反**：`unmerge = true`（不合并）时它必须是关的。
    #[test]
    fn toggle_state_mirrors_settings() {
        let model = build_model_with(&runtime(true, false), Availability::Ready);
        assert_eq!(on(&model, "merge"), Some(false), "不合并时「合并」必须关");
        assert_eq!(on(&model, "hide-labels"), Some(false));
        assert_eq!(
            on(&model, "color.enabled"),
            Some(true),
            "栏匠着色总开关默认开"
        );

        let flipped = build_model_with(&runtime(false, true), Availability::Ready);
        assert_eq!(on(&flipped, "merge"), Some(true), "合并时「合并」必须开");
        assert_eq!(on(&flipped, "hide-labels"), Some(true));
    }

    /// 各节要如实报告"是否已等于默认值"，前端据此把恢复按钮置灰。
    #[test]
    fn sections_report_whether_they_are_at_defaults() {
        let model = build_model_with(&runtime(true, true), Availability::Ready);
        for section in &model.sections {
            assert!(section.at_defaults, "{} 初始应等于默认值", section.title);
        }

        // 只改任务栏一项：只有任务栏节变成"非默认"，其它节不受影响。
        let model = build_model_with(&runtime(true, false), Availability::Ready);
        let taskbar = model
            .sections
            .iter()
            .find(|s| s.id == SectionId::Taskbar)
            .expect("任务栏节必须存在");
        assert!(!taskbar.at_defaults);
        for section in model.sections.iter().filter(|s| s.id != SectionId::Taskbar) {
            assert!(section.at_defaults, "{} 不该被连坐", section.title);
        }
    }

    /// glom 不可用时只灰显两个任务栏开关；着色与它无关，不该被连坐。
    #[test]
    fn unavailable_glom_does_not_grey_out_color() {
        let model = build_model_with(
            &runtime(true, true),
            Availability::Unsupported("需要 Windows 11 23H2 及以上"),
        );
        for key in ["merge", "hide-labels"] {
            let toggle = model.toggle(&ItemId::new(key)).expect("开关必须存在");
            assert!(!toggle.available, "{key} 应当灰显");
            assert_eq!(
                toggle.unavailable_reason.as_deref(),
                Some("需要 Windows 11 23H2 及以上")
            );
        }
        let color = model
            .toggle(&ItemId::new("color.enabled"))
            .expect("着色开关必须存在");
        assert!(color.available, "着色不该被 glom 的不可用连坐");
    }

    /// 每个开关只改自己的字段。复制粘贴改错字段名时这条会立刻红。
    ///
    /// 「合并」是**反着存的**：打开写 `unmerge = false`。这条测试就是那个约定的
    /// 唯一说明处——老配置（`1` = 曾打开「不合并」）因此不需要迁移。
    #[test]
    fn each_toggle_maps_to_its_own_field() {
        // 任务的起点显式写死：不受产品默认值（默认不合并、隐藏标签）影响。
        let merged = settings::Settings {
            taskbar: settings::Taskbar {
                unmerge: false,
                hide_labels: false,
            },
            ..settings::defaults()
        };
        let unmerged = settings::Settings {
            taskbar: settings::Taskbar {
                unmerge: true,
                ..merged.taskbar
            },
            ..merged
        };
        let after = apply_to_settings(unmerged, Key::Merge, true).expect("值变了要返回新配置");
        assert!(
            !after.taskbar.unmerge,
            "「合并」打开 = 落盘位 unmerge=false"
        );
        assert!(!after.taskbar.hide_labels, "「合并」不许碰 hide_labels");

        let after = apply_to_settings(merged, Key::Merge, false).expect("值变了要返回新配置");
        assert!(after.taskbar.unmerge, "「合并」关闭 = 落盘位 unmerge=true");

        let after = apply_to_settings(unmerged, Key::HideLabels, true).expect("值变了要返回新配置");
        assert!(after.taskbar.hide_labels, "「隐藏标签」必须写 hide_labels");
        assert!(after.taskbar.unmerge, "「隐藏标签」不许碰 unmerge");

        let after = apply_to_settings(merged, Key::Color(ColorSwitch::Follow), false)
            .expect("值变了要返回新配置");
        assert!(!after.color.get(ColorSwitch::Follow));
        assert_eq!(
            after.color.get(ColorSwitch::Enabled),
            merged.color.get(ColorSwitch::Enabled),
            "改一项颜色开关不许动别的颜色开关"
        );
        assert!(!after.taskbar.unmerge, "改颜色开关不许碰任务栏开关");
    }

    /// 值没变时返回 `None`：调用方据此跳过落盘，不产生无意义的写。
    #[test]
    fn unchanged_toggle_yields_none() {
        let current = settings::Settings {
            taskbar: settings::Taskbar {
                unmerge: true,
                hide_labels: false,
            },
            ..settings::defaults()
        };
        // current.unmerge = true（不合并），「合并」也设成 true → 值不变。
        assert_eq!(apply_to_settings(current, Key::Merge, false), None);
        assert_eq!(apply_to_settings(current, Key::HideLabels, false), None);
        assert_eq!(
            apply_to_settings(current, Key::Color(ColorSwitch::Follow), true),
            None,
            "着色项默认就是开，再设成开不算变化"
        );
        assert!(apply_to_settings(current, Key::Merge, true).is_some());
    }

    /// 未知 ID 必须被拒绝，而且是"拒绝"，不是"猜一个"。
    #[test]
    fn unknown_id_is_rejected() {
        let mut rt = runtime(false, false);
        let err = rt
            .set_toggle(&ItemId::new("color.nope"), true)
            .expect_err("未知开关必须被拒绝");
        assert!(err.contains("未知开关"), "错误要说清楚：{err}");
        assert_eq!(rt.config_version, 1, "被拒绝的命令不得落盘");
    }

    /// glom 不可用时改任务栏开关必须被拒，且配置一个字节都不动。
    #[test]
    fn glom_toggle_is_refused_when_unavailable() {
        let mut rt = runtime(false, false);
        let err = rt
            .set_key(
                Key::Merge,
                true,
                Availability::Unsupported("需要 Windows 11 23H2 及以上"),
            )
            .expect_err("不可用时必须拒绝");
        assert!(
            err.contains("需要 Windows 11 23H2 及以上"),
            "错误里要带原因：{err}"
        );
        assert!(!rt.settings.taskbar.unmerge, "被拒绝的命令不得改配置");
        assert_eq!(rt.config_version, 1, "被拒绝的命令不得落盘");
    }

    /// 数据目录的展示形态必须就是解析结果，且以分隔符结尾。
    #[test]
    fn data_dir_display_follows_resolved_dir() {
        let shown = display_data_dir();
        assert!(shown.ends_with('\\'), "展示形态以分隔符结尾：{shown}");
        assert_eq!(
            shown.trim_end_matches('\\'),
            config_store::data_dir().display().to_string(),
            "展示形态必须是实际使用的数据目录"
        );
    }
}
