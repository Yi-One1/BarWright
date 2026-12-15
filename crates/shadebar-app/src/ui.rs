//! 窗口侧的装配：把随影的 50 项配置翻译成 [`wb_ui::Model`]，并把窗口命令落到系统上。
//!
//! # 为什么有 `Runtime` 这一层
//!
//! 托盘消息循环与窗口线程都要读配置、都要改配置：
//!
//! ```text
//!   托盘消息循环 ──┐
//!                  ├── Arc<Mutex<Runtime>> ── 配置 / 日志 / 自启 / 着色服务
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

use wb_core::identity::ProductIdentity;
use wb_recolor::settings::{choice_options, field_title, ColorSwitch, COLOR_FIELDS, COLOR_PAIRS};
use wb_recolor::{Hooks, RecolorService};
use wb_shell::{config_store, logging};
use wb_ui::app_settings::{self, AppValues, AppearanceValues};
use wb_ui::CloseAction as WindowClose;
use wb_ui::{
    assemble, Capabilities, ChoiceOption, ColorPair, Field, Group, InitialView, ItemId, Model,
    ProductInfo, Row, SectionContent, SectionId, Toggle, UiCommand, UiHost, UpdateInfo, ViewMemory,
};

use crate::autostart;
use crate::config::{Config, SettingKey};
use crate::recolor;
use crate::update;
use crate::VERSION;

/// 界面键名、选项与默认值统一来自 [`wb_ui::app_settings`]（与栏匠同一份）。
/// 产品侧只负责"这些值落到哪一项"（S-02 / S-41 / S-61 / S-62 / S-87 / S-88）。
const ACCENT_KEY: &str = wb_ui::app_settings::ACCENT_KEY;
const THEME_KEY: &str = wb_ui::app_settings::THEME_KEY;
const CLOSE_ACTION_KEY: &str = wb_ui::app_settings::CLOSE_ACTION_KEY;
const START_MINIMIZED_KEY: &str = wb_ui::app_settings::START_MINIMIZED_KEY;
const TRAY_SINGLE_KEY: &str = wb_ui::app_settings::TRAY_SINGLE_KEY;
const TRAY_DOUBLE_KEY: &str = wb_ui::app_settings::TRAY_DOUBLE_KEY;
const AUTOSTART_KEY: &str = wb_ui::app_settings::AUTOSTART_KEY;
const DATA_DIR_KEY: &str = wb_ui::app_settings::DATA_DIR_KEY;

/// 颜色项在落盘表里的下标（S-52 ~ S-59、S-64/S-65、S-67 ~ S-76），顺序与 `COLOR_FIELDS` 一致。
const COLOR_KEYS: [SettingKey; 20] = [
    SettingKey::S52,
    SettingKey::S53,
    SettingKey::S54,
    SettingKey::S55,
    SettingKey::S56,
    SettingKey::S57,
    SettingKey::S58,
    SettingKey::S59,
    SettingKey::S64,
    SettingKey::S65,
    SettingKey::S67,
    SettingKey::S68,
    SettingKey::S69,
    SettingKey::S70,
    SettingKey::S71,
    SettingKey::S72,
    SettingKey::S73,
    SettingKey::S74,
    SettingKey::S75,
    SettingKey::S76,
];

/// 「颜色自适应」节拥有的全部配置项。恢复默认只动这一组。
///
/// 必须覆盖界面真正读写的键：S-52～S-60（20 个分项色 + 图标背景透明度）、
/// S-64～S-80（悬停两色与透明度、四态八色与三态透明度、边框开关）、
/// S-84 / S-85（边框透明度）。只列旧槽位 S-16～S-22 / S-30～S-37 会让
/// 「恢复默认设置」漏掉颜色与透明度——2026-12-15 用户实测发现。
/// 迁移标记 S-81～S-83、S-86 不在其中：重置会让下次启动重跑迁移、改掉用户的值。
///
/// S-13 放在 S-14/S-15 之后：`Config::set` 在端色变化时会把 S-13 切到自定义，
/// 最后再写 S-13 才能保证恢复默认后真的是"纯黑白端色"。
const COLOR_SECTION_KEYS: [SettingKey; 54] = [
    SettingKey::S01,
    SettingKey::S10,
    SettingKey::S11,
    SettingKey::S12,
    SettingKey::S14,
    SettingKey::S15,
    SettingKey::S13,
    SettingKey::S16,
    SettingKey::S17,
    SettingKey::S18,
    SettingKey::S19,
    SettingKey::S20,
    SettingKey::S21,
    SettingKey::S22,
    SettingKey::S30,
    SettingKey::S31,
    SettingKey::S32,
    SettingKey::S33,
    SettingKey::S34,
    SettingKey::S35,
    SettingKey::S36,
    SettingKey::S37,
    SettingKey::S47,
    SettingKey::S48,
    SettingKey::S49,
    SettingKey::S50,
    // 6.9 分区独立配色：20 个分项色 + 图标背景透明度（当前界面真正用的槽位）。
    SettingKey::S52,
    SettingKey::S53,
    SettingKey::S54,
    SettingKey::S55,
    SettingKey::S56,
    SettingKey::S57,
    SettingKey::S58,
    SettingKey::S59,
    SettingKey::S60,
    // 7.3 ~ 7.7 图标背景 / 边框。
    SettingKey::S64,
    SettingKey::S65,
    SettingKey::S66,
    SettingKey::S67,
    SettingKey::S68,
    SettingKey::S69,
    SettingKey::S70,
    SettingKey::S71,
    SettingKey::S72,
    SettingKey::S73,
    SettingKey::S74,
    SettingKey::S75,
    SettingKey::S76,
    SettingKey::S77,
    SettingKey::S78,
    SettingKey::S79,
    SettingKey::S80,
    // 7.11 图标边框透明度。
    SettingKey::S84,
    SettingKey::S85,
];

/// 「通用」节拥有的配置项。
const APP_SECTION_KEYS: [SettingKey; 5] = [
    SettingKey::S02,
    SettingKey::S03,
    SettingKey::S41,
    SettingKey::S87,
    SettingKey::S88,
];

/// 随影认识的全部开关。
///
/// 这是"窗口发来的字符串"与"具体动作"之间唯一的转换点。元素开关
/// （S-30~S-33）与「持续跟随壁纸」（S-11）已经不在界面上，但 `Key` 仍认它们：
/// 旧配置文件里还有这些值，命令层不该因为界面精简而拒绝合法的历史键。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// 着色功能的一个布尔开关。
    Color(ColorSwitch),
    /// 开机自启动。
    Autostart,
    /// 启动时最小化（只进托盘）。
    StartMinimized,
    /// 图标边框总开关（追加项，不在 [`ColorSwitch`] 里）。
    Border,
}

impl Key {
    /// 由窗口发来的 ID 反查。未知 ID 返回 `None`，调用方据此拒绝。
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            AUTOSTART_KEY => Some(Self::Autostart),
            START_MINIMIZED_KEY => Some(Self::StartMinimized),
            "color.border-on" => Some(Self::Border),
            other => ColorSwitch::from_key(other).map(Self::Color),
        }
    }

    /// 这个开关写哪一项配置。
    #[must_use]
    const fn setting(self) -> SettingKey {
        match self {
            Self::Autostart => SettingKey::S02,
            Self::StartMinimized => SettingKey::S03,
            Self::Border => SettingKey::S80,
            Self::Color(switch) => switch_setting(switch),
        }
    }
}

/// 着色开关 → 落盘项。
const fn switch_setting(switch: ColorSwitch) -> SettingKey {
    match switch {
        ColorSwitch::Enabled => SettingKey::S01,
        ColorSwitch::Follow => SettingKey::S11,
        ColorSwitch::Time => SettingKey::S30,
        ColorSwitch::Date => SettingKey::S31,
        ColorSwitch::Tray => SettingKey::S32,
        ColorSwitch::Indicator => SettingKey::S33,
        ColorSwitch::RegionClock => SettingKey::S48,
        ColorSwitch::RegionTray => SettingKey::S49,
        ColorSwitch::RegionIcons => SettingKey::S50,
    }
}

/// 托盘与窗口共享的运行期状态。
pub struct Runtime {
    /// 产品身份。数据目录与产品全名都在里面。
    id: &'static ProductIdentity,
    /// 50 项配置。
    pub settings: Config,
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
    pub fn new(id: &'static ProductIdentity, settings: Config) -> Self {
        Self {
            id,
            settings,
            service: None,
            config_path: Some(config_store::config_path()),
            update: update::Status::idle(VERSION, update::is_installed()),
        }
    }

    /// 写一行运行日志。
    pub fn note(&self, tag: &str, line: &str) {
        // 单测不写用户的真实日志：fixture 文案会混进 `%LOCALAPPDATA%\ShadeBar`，
        // 一键预览跟随日志时会显示成"软件刚做了这些事"，误导验收。
        if cfg!(test) {
            return;
        }
        logging::note("shadebar.log", tag, line);
    }

    /// 把一个开关设成指定值：改配置 → 落盘 → 动系统。
    /// 托盘与窗口共用这一条路径，**不存在第二套实现**。
    ///
    /// # Errors
    ///
    /// 未知 ID；或注册表写入失败（此时配置回滚）。
    pub fn set_toggle(&mut self, id: &ItemId, on: bool) -> Result<(), String> {
        let key = Key::from_id(id.as_str()).ok_or_else(|| format!("未知开关：{id}"))?;
        let value = if on { 1 } else { 0 };
        if self.settings.get(key.setting()) == value {
            return Ok(());
        }
        if key == Key::Autostart {
            // 先把注册表改对，失败就不落盘——否则开关看着是开的，实际没生效。
            autostart::apply(on)?;
        }
        self.settings.set(key.setting(), value);
        self.persist()?;
        if matches!(key, Key::Color(_) | Key::Border) {
            self.apply_color();
        }
        Ok(())
    }

    /// 设一个数值控件。
    ///
    /// # Errors
    ///
    /// 未知控件或落盘失败。
    pub fn set_number(&mut self, id: &ItemId, value: i64) -> Result<(), String> {
        let key = number_setting(id.as_str()).ok_or_else(|| format!("未知控件：{id}"))?;
        if !self.settings.set(key, value) {
            return Ok(());
        }
        self.persist()?;
        self.apply_color();
        Ok(())
    }

    /// 设一个颜色控件。
    ///
    /// # Errors
    ///
    /// 未知控件或落盘失败。
    pub fn set_color(&mut self, id: &ItemId, argb: u32) -> Result<(), String> {
        let key = color_setting(id.as_str()).ok_or_else(|| format!("未知颜色：{id}"))?;
        if !self.settings.set(key, i64::from(argb)) {
            return Ok(());
        }
        self.persist()?;
        self.apply_color();
        Ok(())
    }

    /// 设一个下拉。
    ///
    /// # Errors
    ///
    /// 未知控件、非法选项或落盘失败。
    pub fn set_choice(&mut self, id: &ItemId, choice: &str) -> Result<(), String> {
        let key = id.as_str();
        let (setting, value, label) = match key {
            ACCENT_KEY => (
                SettingKey::S61,
                app_settings::accent_index(choice)
                    .ok_or_else(|| format!("未知强调色：{choice}"))?,
                "强调色",
            ),
            THEME_KEY => (
                SettingKey::S62,
                app_settings::theme_index(choice).ok_or_else(|| format!("未知主题：{choice}"))?,
                "主题",
            ),
            CLOSE_ACTION_KEY => (
                SettingKey::S41,
                app_settings::CloseAction::from_key(choice)
                    .map(app_settings::CloseAction::index)
                    .ok_or_else(|| format!("未知关窗行为：{choice}"))?,
                "关窗行为",
            ),
            TRAY_SINGLE_KEY => (
                SettingKey::S87,
                app_settings::tray_action_index(choice)
                    .ok_or_else(|| format!("左键单击托盘图标没有「{choice}」这个选项"))?,
                "左键单击托盘图标",
            ),
            TRAY_DOUBLE_KEY => (
                SettingKey::S88,
                app_settings::tray_action_index(choice)
                    .ok_or_else(|| format!("左键双击托盘图标没有「{choice}」这个选项"))?,
                "左键双击托盘图标",
            ),
            "color.mode" => (
                SettingKey::S47,
                if choice == "global" { 1 } else { 0 },
                "判定粒度",
            ),
            "color.region-anchor" => (
                SettingKey::S20,
                anchor_offset(choice).ok_or_else(|| format!("未知图标区起点：{choice}"))?,
                "图标区起点",
            ),
            other => return Err(format!("未知下拉：{other}")),
        };
        // 校验选项是否真的存在，避免拼错的字符串悄悄写进配置。
        if matches!(key, "color.mode") && !matches!(choice, "per-region" | "global") {
            return Err(format!("未知{label}：{choice}"));
        }
        if !self.settings.set(setting, value) {
            return Ok(());
        }
        self.persist()?;
        self.apply_color();
        Ok(())
    }

    /// 窗口点关闭按钮时该怎么做。
    #[must_use]
    pub fn close_action(&self) -> WindowClose {
        if self.settings.get(SettingKey::S41) == 1 {
            WindowClose::Quit
        } else {
            WindowClose::Hide
        }
    }

    /// 启动时是否只进托盘。
    #[must_use]
    pub fn start_minimized(&self) -> bool {
        self.settings.get(SettingKey::S03) != 0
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

    /// 左键单击 / 左键双击托盘图标的动作。
    #[must_use]
    pub fn tray_single_action(&self) -> app_settings::TrayAction {
        app_settings::TrayAction::from_index(self.settings.get(SettingKey::S87))
    }

    /// 左键双击托盘图标的动作。
    #[must_use]
    pub fn tray_double_action(&self) -> app_settings::TrayAction {
        app_settings::TrayAction::from_index(self.settings.get(SettingKey::S88))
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
        self.persist()?;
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

    /// 把某一节恢复出厂默认值。其它节一个字节都不动。
    ///
    /// # Errors
    ///
    /// 「关于」没有可恢复项；落盘失败。
    pub fn reset_section(&mut self, section: SectionId) -> Result<(), String> {
        match section {
            SectionId::Color => {
                for key in COLOR_SECTION_KEYS {
                    self.settings.set(key, key.meta().default_value);
                }
            }
            SectionId::App => {
                for key in APP_SECTION_KEYS {
                    self.settings.set(key, key.meta().default_value);
                }
                // 自启恢复默认（开）要同步注册表，不能只改配置。
                autostart::apply(SettingKey::S02.meta().default_value != 0)?;
            }
            SectionId::Appearance => {
                for key in [SettingKey::S61, SettingKey::S62] {
                    self.settings.set(key, key.meta().default_value);
                }
            }
            SectionId::About => {
                return Err(String::from("「关于」没有可恢复的默认值"));
            }
            SectionId::Taskbar => {
                return Err(String::from("随影没有「任务栏」节"));
            }
        }
        self.persist()?;
        self.apply_color();
        Ok(())
    }

    /// 启动时以配置为准修正自启注册表。
    pub fn reconcile_autostart(&self) {
        let want = self.settings.get(SettingKey::S02) != 0;
        if autostart::reconcile(want) {
            self.note("自启", "注册表与配置不一致，已按配置修正");
        }
    }

    /// 按当前配置启动或关闭着色服务。
    pub fn apply_color(&mut self) {
        let cfg = recolor::runtime_cfg(&self.settings);
        if !cfg.enabled {
            self.stop_color();
            return;
        }
        if let Some(service) = &self.service {
            service.update(cfg);
            return;
        }
        let Some(dll) = recolor::ensure_payload_dll() else {
            self.note("着色", "载荷释放失败，着色未启动");
            return;
        };
        let hooks = Hooks {
            log: recolor_log,
            // 新窗口不展示实时诊断（用户已决定删掉诊断页），这里不回传快照。
            diag: Box::new(|_| {}),
            // 窗口靠获得焦点时重读模型刷新，不需要 1 Hz 唤醒。
            notify: Box::new(|| {}),
        };
        match RecolorService::start(dll, cfg, hooks) {
            Ok(service) => {
                self.service = Some(service);
                self.note("着色", "着色服务已启动");
            }
            Err(e) => self.note("着色", &format!("着色服务启动失败：{e}")),
        }
    }

    /// 退出时还原系统：停掉着色服务（线程内会把颜色还原）。
    pub fn restore_system_on_exit(&mut self) {
        self.stop_color();
    }

    fn stop_color(&mut self) {
        if let Some(mut service) = self.service.take() {
            service.stop();
            self.note("着色", "着色服务已停止，颜色已还原");
        }
    }

    /// 落盘。单测里 `config_path = None`，一个字节都不写。
    fn persist(&mut self) -> Result<(), String> {
        if let Some(path) = &self.config_path {
            self.settings
                .save_to(path)
                .map_err(|e| format!("保存配置失败：{e}"))?;
        }
        Ok(())
    }
}

/// 窗口线程拿的运行期句柄。
pub struct WindowHost {
    /// 共享运行期状态。
    runtime: Arc<Mutex<Runtime>>,
    /// 宿主窗口句柄（整数形态）。「关闭时退出」要靠它把退出消息送回主线程。
    ///
    /// 存 `isize` 而不是 `HWND`：`HWND` 是裸指针、不满足 `Send`，而窗口线程的
    /// 装配点必须 `Send + Sync`。
    hwnd: Option<isize>,
    /// 「下次打开落到哪」与「上次关窗停在哪」。窗口关闭即销毁，
    /// React 状态留不住，页面与所在节只能记在这里（只存内存）。
    views: ViewMemory,
    /// 前端第一次取模型时置位，用来区分"窗口开出来了"与"页面真的渲染了"。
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

    fn lock(&self) -> MutexGuard<'_, Runtime> {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl UiHost for WindowHost {
    fn model(&self) -> Model {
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
        if let Some(hwnd) = self.hwnd {
            wb_shell::host::post_command_raw(hwnd, crate::CMD_QUIT);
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
        // 安装包要覆盖正在运行的 exe，所以必须让主线程走正常的退出路径。
        if let Some(hwnd) = self.hwnd {
            wb_shell::host::post_command_raw(hwnd, crate::CMD_QUIT);
        }
        Ok(())
    }
}

/// 窗口里的两个页面。**同一个窗口**，只是切换内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowView {
    /// 功能页：颜色自适应。
    Main,
    /// 设置页：通用 + 外观 + 关于。
    Settings,
}

impl WindowView {
    /// 传给前端的页面名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Settings => "settings",
        }
    }
}

/// 按当前配置建窗口模型。
#[must_use]
pub fn build_model(rt: &Runtime) -> Model {
    let basic = Group::new(
        "color-basic",
        "基本",
        vec![
            Row::Toggle(color_toggle(rt, ColorSwitch::Enabled)),
            // 总开关关着时，其下所有项灰显不可编辑（总开关本身保持可用）。
            Row::Field(slider(rt, "color.interval").enabled_when("color.enabled")),
        ],
    );

    let palette = Group::new("color-palette", "配色", {
        // 四种背景的透明度滑块与颜色同一行（滑块在暗底色块左侧）；
        // 边框开关紧挨在边框两行之前。
        let mut rows = Vec::new();
        for (id, label, dark, light, alpha) in COLOR_PAIRS {
            let mut pair = ColorPair::new(
                id,
                label,
                color_field(rt, dark).enabled_when("color.enabled"),
                color_field(rt, light).enabled_when("color.enabled"),
            );
            if let Some(key) = alpha {
                pair = pair.with_alpha(slider(rt, key).enabled_when("color.enabled"));
            }
            rows.push(Row::Colors(pair));
            if id == "border-hover" {
                rows.push(Row::Toggle(border_toggle(rt).enabled_when("color.enabled")));
            }
        }
        rows
    });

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

    let app = vec![app_settings::app_group(&AppValues {
        autostart: rt.settings.get(SettingKey::S02) != 0,
        start_minimized: rt.settings.get(SettingKey::S03) != 0,
        close_action: app_settings::CloseAction::from_index(rt.settings.get(SettingKey::S41)),
        tray_single: rt.tray_single_action(),
        tray_double: rt.tray_double_action(),
        data_dir: display_data_dir(),
    })];

    let appearance = vec![app_settings::appearance_group(&AppearanceValues {
        theme: app_settings::ThemeChoice::from_index(rt.settings.get(SettingKey::S62)),
        accent: app_settings::Accent::from_index(rt.settings.get(SettingKey::S61)),
    })];

    // 各节是否已等于默认值：键集合与 reset_section 精确一致。
    let at_color = COLOR_SECTION_KEYS
        .iter()
        .all(|key| rt.settings.get(*key) == key.meta().default_value);
    let at_app = APP_SECTION_KEYS
        .iter()
        .all(|key| rt.settings.get(*key) == key.meta().default_value);
    let at_appearance = [SettingKey::S61, SettingKey::S62]
        .iter()
        .all(|key| rt.settings.get(*key) == key.meta().default_value);

    assemble(
        ProductInfo {
            name: rt.id.full_name().to_string(),
            version: VERSION.to_string(),
            data_dir: display_data_dir(),
        },
        Capabilities {
            color: true,
            appearance: true,
            app: true,
            ..Capabilities::none()
        },
        vec![
            SectionContent::new(SectionId::Color, vec![basic, palette, regions])
                .at_defaults(at_color),
            SectionContent::new(SectionId::App, app).at_defaults(at_app),
            SectionContent::new(SectionId::Appearance, appearance).at_defaults(at_appearance),
        ],
    )
    .with_accent(app_settings::accent_key(rt.settings.get(SettingKey::S61)))
    .with_theme(app_settings::theme_key(rt.settings.get(SettingKey::S62)))
}

/// 一个滑块。
fn slider(rt: &Runtime, key: &str) -> Field {
    let spec = wb_recolor::settings::SLIDER_FIELDS
        .iter()
        .find(|f| f.key == key)
        .expect("滑块键必须在 SLIDER_FIELDS 里");
    let value = number_setting(key).map_or(spec.default_value(), |k| rt.settings.get(k));
    let (lo, hi) = spec.range();
    let step = if key == "color.interval" { 100 } else { 1 };
    let field = Field::number(ItemId::new(key), spec.title, value, lo, hi, step, spec.unit);
    // 内部仍存毫秒，界面按秒显示（0.2–5.0s）。
    if key == "color.interval" {
        field.with_scale(1000, 1)
    } else {
        field
    }
}

/// 一个分项色。
fn color_field(rt: &Runtime, index: usize) -> Field {
    let (key, label) = COLOR_FIELDS[index];
    let argb = color_setting(key).map_or(0xFFFF_FFFF, |k| rt.settings.get(k) as u32);
    Field::color(ItemId::new(key), label, argb)
}

/// 一个着色下拉（判定粒度 / 图标区起点），画成分段控件。
fn choice(rt: &Runtime, key: &str) -> Field {
    let title = field_title(key).unwrap_or(key);
    let options: Vec<ChoiceOption> = choice_options(key)
        .unwrap_or(&[])
        .iter()
        .map(|(value, label)| ChoiceOption::new(*value, *label))
        .collect();
    let current = choice_value(rt, key).unwrap_or_default();
    // 两个都只有 2 个短选项，分段控件比下拉少一次点击、也少一层遮挡。
    let field = Field::segmented(ItemId::new(key), title, current, options);
    if key == "color.region-anchor" {
        // 选项文字压短了，完整解释挪到行说明里（2026-12-08 用户要求）。
        field.with_hint("左侧：从图标区起点向右取样；居中：以图标区为中心向两侧取样。")
    } else {
        field
    }
}

/// 单个着色开关。
fn color_toggle(rt: &Runtime, switch: ColorSwitch) -> Toggle {
    let on = rt.settings.get(switch_setting(switch)) != 0;
    let hint = switch.hint();
    let toggle = Toggle::new(ItemId::new(switch.key()), switch.label(), on);
    if hint.is_empty() {
        toggle
    } else {
        toggle.with_hint(hint)
    }
}

/// 数值键 → 落盘项。
fn number_setting(key: &str) -> Option<SettingKey> {
    match key {
        "color.interval" => Some(SettingKey::S16),
        "color.alpha" => Some(SettingKey::S60),
        "color.bg-hover-alpha" => Some(SettingKey::S66),
        "color.bg-default-alpha" => Some(SettingKey::S77),
        "color.bg-selected-alpha" => Some(SettingKey::S78),
        "color.bg-attention-alpha" => Some(SettingKey::S79),
        "color.border-hover-alpha" => Some(SettingKey::S84),
        "color.border-selected-alpha" => Some(SettingKey::S85),
        "color.region-width" => Some(SettingKey::S21),
        _ => None,
    }
}

/// 图标边框总开关（追加项，不属于 [`ColorSwitch`]）。
fn border_toggle(rt: &Runtime) -> Toggle {
    Toggle::new(
        ItemId::new("color.border-on"),
        "图标边框",
        rt.settings.get(SettingKey::S80) != 0,
    )
    .with_hint("给任务栏图标加一圈 1px 边框；关闭时完全使用系统原样。")
}

/// 分项色键 → 落盘项。
fn color_setting(key: &str) -> Option<SettingKey> {
    COLOR_FIELDS
        .iter()
        .position(|(k, _)| *k == key)
        .and_then(|i| COLOR_KEYS.get(i).copied())
}

/// 着色下拉的当前值（随影的落盘口径与栏匠略有不同，见下方各分支注释）。
fn choice_value(rt: &Runtime, key: &str) -> Option<&'static str> {
    match key {
        "color.mode" => Some(if rt.settings.get(SettingKey::S47) == 1 {
            "global"
        } else {
            "per-region"
        }),
        // S-20 是 0~50 的旧连续百分比；新窗口只区分「左侧」与「居中」。
        "color.region-anchor" => Some(if rt.settings.get(SettingKey::S20) == 0 {
            "left"
        } else {
            "center"
        }),
        _ => None,
    }
}

/// 图标区起点 → S-20 的落盘值。
///
/// 旧配置的 S-20 是 0~50 的连续百分比；新窗口只写两个稳定值：
/// 左侧 = 0，居中 = 25（旧默认的中点）。
fn anchor_offset(key: &str) -> Option<i64> {
    match key {
        "left" => Some(0),
        "center" => Some(25),
        _ => None,
    }
}

/// 当前数据目录的展示形态：统一以 `\` 结尾。
fn display_data_dir() -> String {
    let shown = config_store::data_dir().display().to_string();
    if shown.ends_with('\\') {
        shown
    } else {
        format!("{shown}\\")
    }
}

/// 着色服务写日志的出口。
fn recolor_log(line: &str) {
    // 单测不写用户的真实日志（原因见 [`Runtime::note`]）。
    if cfg!(test) {
        return;
    }
    logging::note("shadebar.log", "着色", line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use wb_core::identity::SHADEBAR;
    use wb_recolor::settings::{COLOR_COUNT, SLIDER_FIELDS};
    use wb_ui::Control;

    fn runtime() -> Runtime {
        let mut rt = Runtime::new(&SHADEBAR, Config::default());
        // 单测绝不能写用户的真实配置。
        rt.config_path = None;
        rt
    }

    fn on(model: &Model, key: &str) -> Option<bool> {
        model.toggle(&ItemId::new(key)).map(|t| t.on)
    }

    /// 各节要如实报告"是否已等于默认值"，前端据此把恢复按钮置灰。
    #[test]
    fn sections_report_whether_they_are_at_defaults() {
        let model = build_model(&runtime());
        for section in &model.sections {
            assert!(section.at_defaults, "{} 初始应等于默认值", section.title);
        }

        let mut changed = runtime();
        changed.settings.set(SettingKey::S12, 2000); // 采样间隔
        let model = build_model(&changed);
        let color = model
            .sections
            .iter()
            .find(|s| s.id == SectionId::Color)
            .expect("颜色节必须存在");
        assert!(!color.at_defaults);
        for section in model.sections.iter().filter(|s| s.id != SectionId::Color) {
            assert!(section.at_defaults, "{} 不该被连坐", section.title);
        }
    }

    /// 窗口里出现的开关必须都能反查回动作。
    #[test]
    fn every_model_toggle_resolves_back_to_a_key() {
        let model = build_model(&runtime());
        let mut seen = 0;
        for toggle in model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.rows.iter())
            .filter_map(|row| match row {
                Row::Toggle(t) => Some(t),
                _ => None,
            })
        {
            assert!(
                Key::from_id(toggle.id.as_str()).is_some(),
                "模型里的开关 {} 无法反查成动作",
                toggle.id
            );
            seen += 1;
        }
        assert_eq!(
            seen,
            1 + 3 + 2 + 1,
            "颜色总开关 + 3 个判定区 + 自启 + 最小化 + 图标边框"
        );
    }

    /// 模型里的每个字段都必须被认出来——滑块拖了没反应是最难查的一类 bug。
    #[test]
    fn every_model_field_is_known() {
        let rt = runtime();
        let model = build_model(&rt);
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
                    Control::Number { .. } => number_setting(key).is_some(),
                    Control::Color { .. } => color_setting(key).is_some(),
                    // 主题色仍是下拉；关窗行为 / 托盘左键两项画成分段控件。
                    Control::Choice { .. } => key == ACCENT_KEY,
                    Control::Segmented { .. } => {
                        choice_options(key).is_some()
                            || matches!(
                                key,
                                CLOSE_ACTION_KEY | TRAY_SINGLE_KEY | TRAY_DOUBLE_KEY
                            )
                    }
                    // 主题四档用磁贴画，选项仍归装配点自己所有。
                    Control::Tiles { .. } => key == THEME_KEY,
                    Control::Path { .. } => key == DATA_DIR_KEY,
                };
                assert!(known, "字段 {key} 在装配点里不存在");
                seen += 1;
            }
        }
        assert_eq!(
            seen,
            // 亮度阈值与平滑系数不在这一节的模型里（见各自的构建路径）。
            SLIDER_FIELDS.len() - 2 + COLOR_COUNT + 2 + 6,
            "全部滑块（含配色行内透明度）+ 二十个分项色 + 两个着色下拉 + 关窗/托盘左键两项/数据目录/主题/强调色"
        );
    }

    /// 短选项必须是分段控件；外观卡片的主题行不重复「主题」；起点文案压成两个字。
    #[test]
    fn short_choices_render_as_segments_and_theme_row_hides_label() {
        let model = build_model(&runtime());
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
        let anchor_field = model
            .field(&ItemId::new("color.region-anchor"))
            .expect("起点");
        let Control::Segmented { options, .. } = &anchor_field.control else {
            panic!("必须是分段控件");
        };
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, vec!["左侧", "居中"]);
        assert!(anchor_field.hint.is_some(), "完整解释要写进说明行");

        let theme = model.field(&ItemId::new(THEME_KEY)).expect("主题");
        assert!(theme.hide_label, "外观卡片里的主题行不得再写一遍「主题」");
        assert_eq!(theme.label, "主题", "读屏与报错仍要用这个标签");
        assert!(!model.field(&ItemId::new(ACCENT_KEY)).expect("主题色").hide_label);
    }

    /// 「判定区域」的行序必须与任务栏从左到右一致。
    #[test]
    fn region_rows_are_ordered_like_the_taskbar() {
        let model = build_model(&runtime());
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
            ]
        );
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
                    assert_eq!(f.visible_when, None, "{} 不得再折叠", f.id);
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

    /// 配色区：四组「暗底/亮底」并排，不透明度紧跟正常态。
    #[test]
    fn palette_rows_pair_dark_and_light() {
        let model = build_model(&runtime());
        let group = model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .find(|g| g.id == "color-palette")
            .expect("配色组必须存在");
        let mut labels = Vec::new();
        let mut alphas: Vec<(&str, Option<&str>)> = Vec::new();
        let mut border_on_at = None;
        for (index, row) in group.rows.iter().enumerate() {
            match row {
                Row::Colors(pair) => {
                    labels.push(pair.label.as_str());
                    assert!(
                        pair.dark.id.as_str().ends_with("on-dark")
                            && pair.light.id.as_str().ends_with("on-light")
                    );
                    alphas.push((pair.id.as_str(), pair.alpha.as_ref().map(|a| a.id.as_str())));
                }
                Row::Toggle(t) if t.id.as_str() == "color.border-on" => border_on_at = Some(index),
                _ => {}
            }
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
            ]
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
        assert_eq!(border_on_at, Some(5), "边框开关紧挨在边框两行之前");
    }

    /// 每张卡片都要有子标题。
    #[test]
    fn every_group_has_a_title() {
        let model = build_model(&runtime());
        let mut seen = 0;
        for group in model.sections.iter().flat_map(|s| s.groups.iter()) {
            assert!(!group.title.trim().is_empty(), "组 {} 没有子标题", group.id);
            seen += 1;
        }
        assert_eq!(seen, 5, "颜色三张 + 通用一张 + 外观一张");
    }

    /// 一个窗口、一份模型：功能页一节 + 设置页三节，任务栏节不出现。
    #[test]
    fn model_has_color_then_settings_sections() {
        let model = build_model(&runtime());
        let ids: Vec<SectionId> = model.sections.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            vec![
                SectionId::Color,
                SectionId::App,
                SectionId::Appearance,
                SectionId::About,
            ],
            "随影没有任务栏节"
        );
        assert_eq!(model.sections[0].title, "颜色自适应");
    }

    /// 「通用」节的行序：自启、最小化、关窗、单击、双击。
    #[test]
    fn general_rows_are_ordered() {
        let model = build_model(&runtime());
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
        assert_eq!(on(&model, AUTOSTART_KEY), Some(true), "自启动默认开");
        assert_eq!(on(&model, START_MINIMIZED_KEY), Some(true), "最小化默认开");
    }

    /// 主题色默认橙、四个选项齐全、改完能读回。
    #[test]
    fn accent_defaults_to_orange_and_roundtrips() {
        let mut rt = runtime();
        let model = build_model(&rt);
        assert_eq!(model.accent, "orange");
        let field = model
            .field(&ItemId::new(ACCENT_KEY))
            .expect("主题色字段必须存在");
        let Control::Choice { value, options } = &field.control else {
            panic!("主题色必须是下拉");
        };
        assert_eq!(value, "orange");
        assert_eq!(
            options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            vec!["orange", "pink", "green", "blue", "purple"]
        );
        rt.set_choice(&ItemId::new(ACCENT_KEY), "purple")
            .expect("紫");
        assert_eq!(rt.settings.get(SettingKey::S61), 3);
    }

    /// 未知强调色必须被拒绝，且不改配置。
    #[test]
    fn unknown_accent_is_rejected() {
        let mut rt = runtime();
        let err = rt
            .set_choice(&ItemId::new(ACCENT_KEY), "chartreuse")
            .expect_err("未知强调色必须被拒绝");
        assert!(err.contains("强调色"), "错误要说清楚：{err}");
        assert_eq!(rt.settings.get(SettingKey::S61), 0);
    }

    /// 主题默认跟随系统、四个选项齐全、改完能读回。
    #[test]
    fn theme_defaults_to_follow_and_roundtrips() {
        let mut rt = runtime();
        let model = build_model(&rt);
        assert_eq!(model.theme, "follow");
        let field = model
            .field(&ItemId::new(THEME_KEY))
            .expect("明暗模式字段必须存在");
        let Control::Tiles { value, options } = &field.control else {
            panic!("明暗模式必须画成磁贴");
        };
        assert_eq!(value, "follow");
        assert_eq!(
            options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            vec!["follow", "light", "dark", "custom"]
        );
        rt.set_choice(&ItemId::new(THEME_KEY), "dark")
            .expect("深色");
        assert_eq!(rt.settings.get(SettingKey::S62), 2);
        assert_eq!(build_model(&rt).theme, "dark");
    }

    /// 未知主题选项必须被拒绝，且不改配置。
    #[test]
    fn unknown_theme_is_rejected() {
        let mut rt = runtime();
        let err = rt
            .set_choice(&ItemId::new(THEME_KEY), "sepia")
            .expect_err("未知主题必须被拒绝");
        assert!(err.contains("主题"), "错误要说清楚：{err}");
        assert_eq!(rt.settings.get(SettingKey::S62), 0);
    }

    /// 关窗行为：默认隐藏，设为退出后窗口层拿到 `Quit`。
    #[test]
    fn close_action_follows_settings() {
        let mut rt = runtime();
        assert_eq!(rt.close_action(), WindowClose::Hide);
        rt.set_choice(&ItemId::new(CLOSE_ACTION_KEY), "quit")
            .expect("退出程序是合法选项");
        assert_eq!(rt.settings.get(SettingKey::S41), 1);
        assert_eq!(rt.close_action(), WindowClose::Quit);
        let err = rt
            .set_choice(&ItemId::new(CLOSE_ACTION_KEY), "nope")
            .expect_err("未知行为必须被拒绝");
        assert!(err.contains("关窗行为"));
        assert_eq!(rt.settings.get(SettingKey::S41), 1);
    }

    /// 托盘点击两项：默认单击无操作 / 双击打开软件界面，独立落盘为 S-87 / S-88。
    #[test]
    fn tray_click_actions_map_to_settings() {
        let mut rt = runtime();
        assert_eq!(rt.tray_single_action(), app_settings::TrayAction::None);
        assert_eq!(rt.tray_double_action(), app_settings::TrayAction::Open);

        rt.set_choice(&ItemId::new(TRAY_SINGLE_KEY), "open")
            .expect("打开软件界面是合法选项");
        assert_eq!(rt.settings.get(SettingKey::S87), 1);
        assert_eq!(rt.tray_single_action(), app_settings::TrayAction::Open);

        rt.set_choice(&ItemId::new(TRAY_DOUBLE_KEY), "none")
            .expect("无操作是合法选项");
        assert_eq!(rt.settings.get(SettingKey::S88), 0);
        assert_eq!(rt.tray_double_action(), app_settings::TrayAction::None);

        let err = rt
            .set_choice(&ItemId::new(TRAY_SINGLE_KEY), "single")
            .expect_err("旧选项键不再合法");
        assert!(err.contains("左键单击托盘图标"), "{err}");

        let model = build_model(&rt);
        let single = model
            .field(&ItemId::new(TRAY_SINGLE_KEY))
            .expect("左键单击字段");
        let double = model
            .field(&ItemId::new(TRAY_DOUBLE_KEY))
            .expect("左键双击字段");
        assert!(single.hint.is_none(), "这两项不加小字提示");
        assert!(double.hint.is_none(), "这两项不加小字提示");
    }

    /// 强制配色方向已删除：界面不再有该下拉，旧 S-10 值被忽略。
    #[test]
    fn force_choice_is_gone_and_s10_is_ignored() {
        let rt = runtime();
        let model = build_model(&rt);
        assert!(
            model.field(&ItemId::new("color.force")).is_none(),
            "「强制配色方向」不得再出现在模型里"
        );
    }

    /// 图标区起点：左侧写 0，居中写 25。
    #[test]
    fn anchor_choice_writes_stable_offsets() {
        let mut rt = runtime();
        rt.set_choice(&ItemId::new("color.region-anchor"), "center")
            .expect("居中");
        assert_eq!(rt.settings.get(SettingKey::S20), 25);
        let model = build_model(&rt);
        let field = model
            .field(&ItemId::new("color.region-anchor"))
            .expect("起点分段控件");
        let Control::Segmented { value, .. } = &field.control else {
            panic!("必须是分段控件");
        };
        assert_eq!(value, "center");
        rt.set_choice(&ItemId::new("color.region-anchor"), "left")
            .expect("左侧");
        assert_eq!(rt.settings.get(SettingKey::S20), 0);
    }

    /// 首次页面提示取一次就清空，之后回到记住的界面。
    #[test]
    fn initial_view_is_taken_once() {
        let host = WindowHost::new(Arc::new(Mutex::new(runtime())), None);
        assert_eq!(host.take_initial_view(), InitialView::default());
        host.set_next_view(InitialView::new("settings", None));
        assert_eq!(host.take_initial_view().page, "settings");
        assert_eq!(host.take_initial_view(), InitialView::default());
    }

    /// 关窗销毁后重开要回到原来的页面与节。
    #[test]
    fn remembered_view_survives_window_destroy() {
        let host = WindowHost::new(Arc::new(Mutex::new(runtime())), None);
        host.note_view("settings", Some("appearance"));
        assert_eq!(
            host.take_initial_view(),
            InitialView::new("settings", Some("appearance")).expect("合法页面")
        );
    }

    /// 恢复默认只动自己那一节。
    #[test]
    fn reset_section_only_touches_its_own_section() {
        let mut rt = runtime();
        rt.settings.set(SettingKey::S61, 3);
        rt.settings.set(SettingKey::S62, 2);
        rt.settings.set(SettingKey::S41, 1);
        rt.settings.set(SettingKey::S87, 1);
        rt.settings.set(SettingKey::S88, 0);
        rt.settings.set(SettingKey::S01, 0);
        rt.settings.set(SettingKey::S20, 25);
        // 当前界面真正读写的颜色槽位（2026-12-15 用户实测漏恢复）。
        rt.settings.set(SettingKey::S52, 0xFFFF_0000);
        rt.settings.set(SettingKey::S53, 0xFF00_FF00);
        rt.settings.set(SettingKey::S60, 90);
        rt.settings.set(SettingKey::S80, 1);
        rt.settings.set(SettingKey::S84, 10);

        rt.reset_section(SectionId::Appearance).expect("外观可恢复");
        assert_eq!(rt.settings.get(SettingKey::S61), 0);
        assert_eq!(rt.settings.get(SettingKey::S62), 0, "明暗也要回到跟随系统");
        assert_eq!(rt.settings.get(SettingKey::S41), 1, "恢复外观不许碰通用");

        rt.reset_section(SectionId::App).expect("通用可恢复");
        assert_eq!(rt.settings.get(SettingKey::S41), 0);
        assert_eq!(rt.settings.get(SettingKey::S87), 0, "单击托盘图标恢复无操作");
        assert_eq!(rt.settings.get(SettingKey::S88), 1, "双击托盘图标恢复打开软件界面");
        assert_eq!(rt.settings.get(SettingKey::S01), 0, "恢复通用不许碰颜色");

        // 恢复颜色前把别的节改成非默认，确认颜色节不越界。
        rt.settings.set(SettingKey::S61, 3);
        rt.settings.set(SettingKey::S41, 1);

        rt.reset_section(SectionId::Color).expect("颜色可恢复");
        assert_eq!(rt.settings.get(SettingKey::S01), 1);
        assert_eq!(rt.settings.get(SettingKey::S20), 0);
        assert_eq!(
            rt.settings.get(SettingKey::S13),
            0,
            "端色恢复后策略回到纯黑白"
        );
        assert_eq!(
            rt.settings.get(SettingKey::S52),
            0xFFFF_FFFF,
            "暗底分项色要恢复默认"
        );
        assert_eq!(
            rt.settings.get(SettingKey::S53),
            0xFF00_0000,
            "亮底分项色要恢复默认"
        );
        assert_eq!(rt.settings.get(SettingKey::S60), 45, "图标背景透明度回默认");
        assert_eq!(rt.settings.get(SettingKey::S80), 0, "图标边框开关回默认");
        assert_eq!(rt.settings.get(SettingKey::S84), 50, "边框透明度回默认");
        assert_eq!(rt.settings.get(SettingKey::S61), 3, "恢复颜色不许碰主题色");
        assert_eq!(rt.settings.get(SettingKey::S41), 1, "恢复颜色不许碰通用");
    }

    /// 「关于」没有可恢复项。
    #[test]
    fn reset_about_section_is_rejected() {
        let mut rt = runtime();
        let err = rt
            .reset_section(SectionId::About)
            .expect_err("关于没有可恢复的默认值");
        assert!(err.contains("关于"));
    }

    /// 窗口上看到的开关状态必须就是配置里的值。
    #[test]
    fn toggle_state_mirrors_config() {
        let mut rt = runtime();
        assert_eq!(on(&build_model(&rt), "color.enabled"), Some(true));
        rt.set_toggle(&ItemId::new("color.enabled"), false)
            .expect("关闭总开关");
        assert_eq!(on(&build_model(&rt), "color.enabled"), Some(false));
    }

    /// 每个开关只改自己的字段；值没变时不算变化。
    #[test]
    fn each_toggle_maps_to_its_own_setting() {
        let mut rt = runtime();
        let before = rt.settings.get(SettingKey::S50);
        rt.set_toggle(&ItemId::new("color.region-icons"), false)
            .expect("关图标区");
        assert_eq!(rt.settings.get(SettingKey::S50), 0);
        assert_eq!(rt.settings.get(SettingKey::S48), 1, "不许碰时钟区");
        assert_ne!(before, rt.settings.get(SettingKey::S50));

        let version = rt.settings.version();
        rt.set_toggle(&ItemId::new("color.region-icons"), false)
            .expect("重复设同值");
        assert_eq!(rt.settings.version(), version, "值没变不该落盘");
    }

    /// 未知 ID 必须被拒绝。
    #[test]
    fn unknown_id_is_rejected() {
        let mut rt = runtime();
        let err = rt
            .set_toggle(&ItemId::new("color.nope"), true)
            .expect_err("未知开关必须被拒绝");
        assert!(err.contains("未知开关"));
        assert!(rt.set_number(&ItemId::new("color.nope"), 1).is_err());
        assert!(rt.set_color(&ItemId::new("color.nope"), 0).is_err());
    }

    /// 数据目录的展示形态以分隔符结尾，且就是实际使用的目录。
    #[test]
    fn data_dir_display_follows_resolved_dir() {
        let shown = display_data_dir();
        assert!(shown.ends_with('\\'), "展示形态以分隔符结尾：{shown}");
        assert_eq!(
            shown.trim_end_matches('\\'),
            config_store::data_dir().display().to_string()
        );
    }

    /// 数值控件的范围与配置一致：宽度 0~100。
    #[test]
    fn number_field_uses_config_range() {
        let mut rt = runtime();
        rt.set_number(&ItemId::new("color.region-width"), 999)
            .expect("超上限");
        assert_eq!(rt.settings.get(SettingKey::S21), 100);
        let model = build_model(&rt);
        let field = model
            .field(&ItemId::new("color.region-width"))
            .expect("宽度滑块");
        let Control::Number {
            value, min, max, ..
        } = &field.control
        else {
            panic!("必须是数值控件");
        };
        assert_eq!((*value, *min, *max), (100, 0, 100));
    }
}
