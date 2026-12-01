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

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use wb_core::identity::ProductIdentity;
use wb_recolor::settings::{
    choice_options, field_title, ColorSwitch, COLOR_FIELDS, COLOR_PAIRS, NUMBER_DEFAULTS,
    NUMBER_RANGES,
};
use wb_recolor::{Hooks, RecolorService};
use wb_shell::{config_store, logging};
use wb_ui::{
    assemble, Capabilities, ChoiceOption, ColorPair, Field, Group, ItemId, Model, ProductInfo, Row,
    SectionContent, SectionId, Toggle, UiCommand, UiHost,
};
use wb_ui::CloseAction as WindowClose;

use crate::autostart;
use crate::config::{Config, SettingKey};
use crate::recolor;
use crate::VERSION;

/// 「主题色」这一项。产品自己的设置，不属于着色功能。
const ACCENT_KEY: &str = "appearance.accent";
/// 「明暗模式」这一项。
const THEME_KEY: &str = "appearance.theme";
/// 「关闭窗口时」。
const CLOSE_ACTION_KEY: &str = "app.close-action";
/// 「启动时最小化」。
const START_MINIMIZED_KEY: &str = "app.start-minimized";
/// 「托盘左键单击」。
const TRAY_CLICK_KEY: &str = "app.tray-click";
/// 「托盘左键双击」。
const TRAY_DOUBLE_CLICK_KEY: &str = "app.tray-double-click";
/// 「开机自启」。
const AUTOSTART_KEY: &str = "autostart";

/// 主题色四个预设。下标即 S-61 的值。
pub const ACCENT_OPTIONS: [(&str, &str); 4] = [
    ("orange", "橙"),
    ("blue", "蓝"),
    ("green", "绿"),
    ("purple", "紫"),
];

/// 关窗行为。下标即 S-41 的值。
const CLOSE_OPTIONS: [(&str, &str); 2] = [("hide", "隐藏到托盘"), ("quit", "退出程序")];

/// 明暗三档。下标即 S-62 的值。
const THEME_OPTIONS: [(&str, &str); 3] = [
    ("follow", "跟随系统"),
    ("light", "浅色"),
    ("dark", "深色"),
];

/// 托盘左键动作。下标即 S-40 / S-51 的值。
const TRAY_CLICK_OPTIONS: [(&str, &str); 3] = [
    ("settings", "打开设置"),
    ("menu", "打开托盘菜单"),
    ("none", "无操作"),
];

/// 颜色项在落盘表里的下标（S-52 ~ S-59），顺序与 `COLOR_FIELDS` 一致。
const COLOR_KEYS: [SettingKey; 8] = [
    SettingKey::S52,
    SettingKey::S53,
    SettingKey::S54,
    SettingKey::S55,
    SettingKey::S56,
    SettingKey::S57,
    SettingKey::S58,
    SettingKey::S59,
];

/// 「颜色自适应」节拥有的全部配置项。恢复默认只动这一组。
///
/// S-13 放在 S-14/S-15 之后：`Config::set` 在端色变化时会把 S-13 切到自定义，
/// 最后再写 S-13 才能保证恢复默认后真的是"纯黑白端色"。
const COLOR_SECTION_KEYS: [SettingKey; 26] = [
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
];

/// 「通用」节拥有的配置项。
const APP_SECTION_KEYS: [SettingKey; 5] = [
    SettingKey::S02,
    SettingKey::S03,
    SettingKey::S40,
    SettingKey::S41,
    SettingKey::S51,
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
}

impl Key {
    /// 窗口里用的稳定 ID。
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Color(switch) => switch.key(),
            Self::Autostart => AUTOSTART_KEY,
            Self::StartMinimized => START_MINIMIZED_KEY,
        }
    }

    /// 由窗口发来的 ID 反查。未知 ID 返回 `None`，调用方据此拒绝。
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            AUTOSTART_KEY => Some(Self::Autostart),
            START_MINIMIZED_KEY => Some(Self::StartMinimized),
            other => ColorSwitch::from_key(other).map(Self::Color),
        }
    }

    /// 这个开关写哪一项配置。
    #[must_use]
    const fn setting(self) -> SettingKey {
        match self {
            Self::Autostart => SettingKey::S02,
            Self::StartMinimized => SettingKey::S03,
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
        }
    }

    /// 写一行运行日志。
    pub fn note(&self, tag: &str, line: &str) {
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
        if matches!(key, Key::Color(_)) {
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
        let key = number_setting(id.as_str())
            .ok_or_else(|| format!("未知控件：{id}"))?;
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
                accent_index(choice).ok_or_else(|| format!("未知主题色：{choice}"))?,
                "主题色",
            ),
            THEME_KEY => (
                SettingKey::S62,
                indexed_index(choice, &THEME_OPTIONS)
                    .ok_or_else(|| format!("未知明暗模式：{choice}"))?,
                "明暗模式",
            ),
            CLOSE_ACTION_KEY => (
                SettingKey::S41,
                indexed_index(choice, &CLOSE_OPTIONS)
                    .ok_or_else(|| format!("未知关窗行为：{choice}"))?,
                "关窗行为",
            ),
            TRAY_CLICK_KEY => (
                SettingKey::S40,
                indexed_index(choice, &TRAY_CLICK_OPTIONS)
                    .ok_or_else(|| format!("未知托盘单击动作：{choice}"))?,
                "托盘单击动作",
            ),
            TRAY_DOUBLE_CLICK_KEY => (
                SettingKey::S51,
                indexed_index(choice, &TRAY_CLICK_OPTIONS)
                    .ok_or_else(|| format!("未知托盘双击动作：{choice}"))?,
                "托盘双击动作",
            ),
            "color.mode" => (
                SettingKey::S47,
                if choice == "global" { 1 } else { 0 },
                "判定粒度",
            ),
            "color.force" => (
                SettingKey::S10,
                force_index(choice).ok_or_else(|| format!("未知配色方向：{choice}"))?,
                "强制配色方向",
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

    /// 托盘左键单击动作（S-40）。
    #[must_use]
    pub fn tray_click_action(&self) -> i64 {
        self.settings.get(SettingKey::S40)
    }

    /// 托盘左键双击动作（S-51）。
    #[must_use]
    pub fn tray_double_action(&self) -> i64 {
        self.settings.get(SettingKey::S51)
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
                // 自启恢复默认（关）要同步注册表。
                autostart::apply(false)?;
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
    /// 窗口首次打开时要先切到哪一页。前端启动后取走一次即清空。
    initial_page: Mutex<Option<String>>,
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
            initial_page: Mutex::new(None),
            frontend_ready: AtomicBool::new(false),
        }
    }

    /// 指定窗口首次打开时要先切到哪一页。
    pub fn set_initial_page(&self, page: WindowView) {
        *self.initial_page.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(String::from(page.as_str()));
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
        let mut runtime = self.lock();
        match cmd {
            UiCommand::SetToggle { id, on } => runtime.set_toggle(&id, on),
            UiCommand::SetNumber { id, value } => runtime.set_number(&id, value),
            UiCommand::SetColor { id, argb } => runtime.set_color(&id, argb),
            UiCommand::SetChoice { id, choice } => runtime.set_choice(&id, &choice),
            UiCommand::ResetSection { section } => runtime.reset_section(section),
            // 随影的数据目录由载荷固定，不提供「更改…」。
            UiCommand::PickPath { id } => Err(format!("未知控件：{id}")),
        }
    }

    fn data_dir(&self) -> Option<PathBuf> {
        Some(config_store::data_dir())
    }

    fn close_action(&self) -> WindowClose {
        self.lock().close_action()
    }

    fn take_initial_page(&self) -> Option<String> {
        self.initial_page
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    fn request_quit(&self) {
        // 窗口线程不能自己退出：托盘图标与系统还原都在主线程上。
        if let Some(hwnd) = self.hwnd {
            wb_shell::host::post_command_raw(hwnd, crate::CMD_QUIT);
        }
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
            Row::Field(slider(rt, "color.interval")),
        ],
    );

    let palette = Group::new("color-palette", "配色", {
        let mut rows = Vec::new();
        for (id, label, dark, light) in COLOR_PAIRS {
            rows.push(Row::Colors(ColorPair::new(
                id,
                label,
                color_field(rt, dark),
                color_field(rt, light),
            )));
            if id == "normal" {
                rows.push(Row::Field(slider(rt, "color.alpha")));
            }
        }
        rows
    });

    let regions = Group::new(
        "color-regions",
        "判定区域",
        vec![
            Row::Field(choice(rt, "color.mode")),
            Row::Field(choice(rt, "color.force")),
            Row::Toggle(color_toggle(rt, ColorSwitch::RegionIcons)),
            Row::Field(slider(rt, "color.region-width").shown_when("color.region-icons")),
            Row::Field(choice(rt, "color.region-anchor").shown_when("color.region-icons")),
            Row::Toggle(color_toggle(rt, ColorSwitch::RegionTray)),
            Row::Toggle(color_toggle(rt, ColorSwitch::RegionClock)),
        ],
    );

    let app = vec![Group::new(
        "app-behaviour",
        "启动、关闭与托盘",
        vec![
            Row::Toggle(autostart_toggle(rt)),
            Row::Toggle(start_minimized_toggle(rt)),
            Row::Field(close_action_field(rt)),
            Row::Field(tray_click_field(
                TRAY_CLICK_KEY,
                "左键单击",
                rt.settings.get(SettingKey::S40),
            )),
            Row::Field(tray_click_field(
                TRAY_DOUBLE_CLICK_KEY,
                "左键双击",
                rt.settings.get(SettingKey::S51),
            )),
        ],
    )];

    let appearance = vec![Group::new(
        "appearance-theme",
        "窗口配色",
        vec![Row::Field(accent_field(rt)), Row::Field(theme_field(rt))],
    )];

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
            SectionContent::new(SectionId::Color, vec![basic, palette, regions]),
            SectionContent::new(SectionId::App, app),
            SectionContent::new(SectionId::Appearance, appearance),
        ],
    )
    .with_accent(accent_key(rt.settings.get(SettingKey::S61)))
    .with_theme(theme_key(rt.settings.get(SettingKey::S62)))
}

/// 开机自启开关。
fn autostart_toggle(rt: &Runtime) -> Toggle {
    Toggle::new(
        ItemId::new(Key::Autostart.id()),
        "开机自启",
        rt.settings.get(SettingKey::S02) != 0,
    )
    .with_hint("登录 Windows 后自动启动并常驻托盘。")
}

/// 启动时最小化开关。
fn start_minimized_toggle(rt: &Runtime) -> Toggle {
    Toggle::new(
        ItemId::new(Key::StartMinimized.id()),
        "启动时最小化",
        rt.settings.get(SettingKey::S03) != 0,
    )
    .with_hint("打开程序时不显示窗口，只留托盘图标。")
}

/// 关窗行为下拉。
fn close_action_field(rt: &Runtime) -> Field {
    let value = if rt.settings.get(SettingKey::S41) == 1 {
        "quit"
    } else {
        "hide"
    };
    Field::choice(
        ItemId::new(CLOSE_ACTION_KEY),
        "关闭窗口时",
        value,
        CLOSE_OPTIONS
            .iter()
            .map(|(v, l)| ChoiceOption::new(*v, *l))
            .collect(),
    )
}

/// 托盘左键动作下拉。
fn tray_click_field(key: &str, label: &str, value: i64) -> Field {
    let current = TRAY_CLICK_OPTIONS
        .get(usize::try_from(value).unwrap_or(0))
        .map_or("settings", |(v, _)| *v);
    Field::choice(
        ItemId::new(key),
        label,
        current,
        TRAY_CLICK_OPTIONS
            .iter()
            .map(|(v, l)| ChoiceOption::new(*v, *l))
            .collect(),
    )
}

/// 主题色下拉。
fn accent_field(rt: &Runtime) -> Field {
    Field::choice(
        ItemId::new(ACCENT_KEY),
        "强调色",
        accent_key(rt.settings.get(SettingKey::S61)),
        ACCENT_OPTIONS
            .iter()
            .map(|(v, l)| ChoiceOption::new(*v, *l))
            .collect(),
    )
}

/// 明暗模式下拉。
fn theme_field(rt: &Runtime) -> Field {
    Field::choice(
        ItemId::new(THEME_KEY),
        "明暗模式",
        theme_key(rt.settings.get(SettingKey::S62)),
        THEME_OPTIONS
            .iter()
            .map(|(v, l)| ChoiceOption::new(*v, *l))
            .collect(),
    )
}

/// 一个滑块。
fn slider(rt: &Runtime, key: &str) -> Field {
    let spec = wb_recolor::settings::SLIDER_FIELDS
        .iter()
        .find(|f| f.key == key)
        .expect("滑块键必须在 SLIDER_FIELDS 里");
    let value = number_setting(key)
        .map_or(NUMBER_DEFAULTS[spec.slot], |k| rt.settings.get(k));
    let (lo, hi) = NUMBER_RANGES[spec.slot];
    let step = if key == "color.interval" { 100 } else { 1 };
    Field::number(ItemId::new(key), spec.title, value, lo, hi, step, spec.unit)
}

/// 一个分项色。
fn color_field(rt: &Runtime, index: usize) -> Field {
    let (key, label) = COLOR_FIELDS[index];
    let argb = color_setting(key)
        .map_or(0xFFFF_FFFF, |k| rt.settings.get(k) as u32);
    Field::color(ItemId::new(key), label, argb)
}

/// 一个着色下拉。
fn choice(rt: &Runtime, key: &str) -> Field {
    let title = field_title(key).unwrap_or(key);
    let options: Vec<ChoiceOption> = choice_options(key)
        .unwrap_or(&[])
        .iter()
        .map(|(value, label)| ChoiceOption::new(*value, *label))
        .collect();
    let current = choice_value(rt, key).unwrap_or_default();
    Field::choice(ItemId::new(key), title, current, options)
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
        "color.region-width" => Some(SettingKey::S21),
        _ => None,
    }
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
        // 随影的 S-10：0 自动 / 1 一律浅色 / 2 一律深色。
        "color.force" => Some(match rt.settings.get(SettingKey::S10) {
            1 => "light",
            2 => "dark",
            _ => "auto",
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

/// 主题色键 → 下标。
fn accent_index(key: &str) -> Option<i64> {
    ACCENT_OPTIONS
        .iter()
        .position(|(v, _)| *v == key)
        .map(|i| i as i64)
}

/// 下标 → 主题色键。
fn accent_key(index: i64) -> &'static str {
    ACCENT_OPTIONS
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .map_or("orange", |(v, _)| *v)
}

/// 下标 → 明暗键。
fn theme_key(index: i64) -> &'static str {
    THEME_OPTIONS
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .map_or("follow", |(v, _)| *v)
}

/// 在选项表里查下标。
fn indexed_index(key: &str, options: &[(&str, &str)]) -> Option<i64> {
    options
        .iter()
        .position(|(v, _)| *v == key)
        .map(|i| i as i64)
}

/// 配色方向 → S-10 的落盘值。
///
/// 注意与栏匠相反：随影 1.x 的 S-10 约定是 **1 = 一律浅色，2 = 一律深色**，
/// 这里必须按旧口径写，否则升级后"强制深/浅"会整体反过来。
fn force_index(key: &str) -> Option<i64> {
    match key {
        "auto" => Some(0),
        "light" => Some(1),
        "dark" => Some(2),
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
        assert_eq!(seen, 1 + 3 + 2, "颜色总开关 + 3 个判定区 + 自启 + 最小化");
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
                Row::Colors(p) => vec![&p.dark, &p.light],
                Row::Toggle(_) => Vec::new(),
            };
            for field in fields {
                let key = field.id.as_str();
                let known = match &field.control {
                    Control::Number { .. } => number_setting(key).is_some(),
                    Control::Color { .. } => color_setting(key).is_some(),
                    Control::Choice { .. } => {
                        choice_options(key).is_some()
                            || matches!(
                                key,
                                ACCENT_KEY
                                    | THEME_KEY
                                    | CLOSE_ACTION_KEY
                                    | TRAY_CLICK_KEY
                                    | TRAY_DOUBLE_CLICK_KEY
                            )
                    }
                    Control::Path { .. } => false,
                };
                assert!(known, "字段 {key} 在装配点里不存在");
                seen += 1;
            }
        }
        assert_eq!(
            seen,
            SLIDER_FIELDS.len() + COLOR_COUNT + 3 + 5,
            "三个滑块 + 八个分项色 + 三个着色下拉 + 关窗/单击/双击/主题色/明暗模式"
        );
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
                "color.force",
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
                    assert_eq!(
                        f.visible_when.as_ref().map(ItemId::as_str),
                        Some("color.region-icons")
                    );
                }
            }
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
        let mut alpha_after = None;
        for (index, row) in group.rows.iter().enumerate() {
            match row {
                Row::Colors(pair) => {
                    labels.push(pair.label.as_str());
                    assert!(
                        pair.dark.id.as_str().ends_with("on-dark")
                            && pair.light.id.as_str().ends_with("on-light")
                    );
                }
                Row::Field(f) if f.id.as_str() == "color.alpha" => alpha_after = Some(index),
                _ => {}
            }
        }
        assert_eq!(
            labels,
            vec!["正常态指示条", "选中态指示条", "托盘图标", "时间日期"]
        );
        assert_eq!(alpha_after, Some(1));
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
                TRAY_CLICK_KEY,
                TRAY_DOUBLE_CLICK_KEY,
            ]
        );
        assert_eq!(on(&model, AUTOSTART_KEY), Some(false), "自启默认关");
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
            vec!["orange", "blue", "green", "purple"]
        );
        rt.set_choice(&ItemId::new(ACCENT_KEY), "purple").expect("紫");
        assert_eq!(rt.settings.get(SettingKey::S61), 3);
    }

    /// 未知主题色必须被拒绝，且不改配置。
    #[test]
    fn unknown_accent_is_rejected() {
        let mut rt = runtime();
        let err = rt
            .set_choice(&ItemId::new(ACCENT_KEY), "chartreuse")
            .expect_err("未知主题色必须被拒绝");
        assert!(err.contains("主题色"), "错误要说清楚：{err}");
        assert_eq!(rt.settings.get(SettingKey::S61), 0);
    }

    /// 明暗模式默认跟随系统、三个选项齐全、改完能读回。
    #[test]
    fn theme_defaults_to_follow_and_roundtrips() {
        let mut rt = runtime();
        let model = build_model(&rt);
        assert_eq!(model.theme, "follow");
        let field = model
            .field(&ItemId::new(THEME_KEY))
            .expect("明暗模式字段必须存在");
        let Control::Choice { value, options } = &field.control else {
            panic!("明暗模式必须是下拉");
        };
        assert_eq!(value, "follow");
        assert_eq!(
            options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            vec!["follow", "light", "dark"]
        );
        rt.set_choice(&ItemId::new(THEME_KEY), "dark").expect("深色");
        assert_eq!(rt.settings.get(SettingKey::S62), 2);
        assert_eq!(build_model(&rt).theme, "dark");
    }

    /// 未知明暗选项必须被拒绝，且不改配置。
    #[test]
    fn unknown_theme_is_rejected() {
        let mut rt = runtime();
        let err = rt
            .set_choice(&ItemId::new(THEME_KEY), "sepia")
            .expect_err("未知明暗模式必须被拒绝");
        assert!(err.contains("明暗"), "错误要说清楚：{err}");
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

    /// 托盘单击 / 双击动作与旧配置值一一对应。
    #[test]
    fn tray_click_actions_map_to_settings() {
        let mut rt = runtime();
        assert_eq!(rt.tray_click_action(), 0);
        assert_eq!(rt.tray_double_action(), 2);
        rt.set_choice(&ItemId::new(TRAY_CLICK_KEY), "menu").expect("菜单");
        assert_eq!(rt.settings.get(SettingKey::S40), 1);
        rt.set_choice(&ItemId::new(TRAY_DOUBLE_CLICK_KEY), "settings")
            .expect("设置");
        assert_eq!(rt.settings.get(SettingKey::S51), 0);
        assert!(rt
            .set_choice(&ItemId::new(TRAY_CLICK_KEY), "bogus")
            .is_err());
    }

    /// 强制配色方向的落盘口径：深色 = 2、浅色 = 1（与栏匠相反）。
    #[test]
    fn force_choice_keeps_legacy_s10_meaning() {
        let mut rt = runtime();
        rt.set_choice(&ItemId::new("color.force"), "dark").expect("深色");
        assert_eq!(rt.settings.get(SettingKey::S10), 2);
        rt.set_choice(&ItemId::new("color.force"), "light").expect("浅色");
        assert_eq!(rt.settings.get(SettingKey::S10), 1);
        let model = build_model(&rt);
        let field = model.field(&ItemId::new("color.force")).expect("下拉");
        let Control::Choice { value, .. } = &field.control else {
            panic!("必须是下拉");
        };
        assert_eq!(value, "light", "读回时必须还原成浅色");
        rt.set_choice(&ItemId::new("color.force"), "auto").expect("自动");
        assert_eq!(rt.settings.get(SettingKey::S10), 0);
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
            .expect("起点下拉");
        let Control::Choice { value, .. } = &field.control else {
            panic!("必须是下拉");
        };
        assert_eq!(value, "center");
        rt.set_choice(&ItemId::new("color.region-anchor"), "left")
            .expect("左侧");
        assert_eq!(rt.settings.get(SettingKey::S20), 0);
    }

    /// 首次页面提示取一次就清空。
    #[test]
    fn initial_page_is_taken_once() {
        let host = WindowHost::new(Arc::new(Mutex::new(runtime())), None);
        assert_eq!(host.take_initial_page(), None);
        host.set_initial_page(WindowView::Settings);
        assert_eq!(host.take_initial_page().as_deref(), Some("settings"));
        assert_eq!(host.take_initial_page(), None);
    }

    /// 恢复默认只动自己那一节。
    #[test]
    fn reset_section_only_touches_its_own_section() {
        let mut rt = runtime();
        rt.settings.set(SettingKey::S61, 3);
        rt.settings.set(SettingKey::S62, 2);
        rt.settings.set(SettingKey::S41, 1);
        rt.settings.set(SettingKey::S01, 0);
        rt.settings.set(SettingKey::S20, 25);

        rt.reset_section(SectionId::Appearance).expect("外观可恢复");
        assert_eq!(rt.settings.get(SettingKey::S61), 0);
        assert_eq!(rt.settings.get(SettingKey::S62), 0, "明暗也要回到跟随系统");
        assert_eq!(rt.settings.get(SettingKey::S41), 1, "恢复外观不许碰通用");

        rt.reset_section(SectionId::App).expect("通用可恢复");
        assert_eq!(rt.settings.get(SettingKey::S41), 0);
        assert_eq!(rt.settings.get(SettingKey::S01), 0, "恢复通用不许碰颜色");

        rt.reset_section(SectionId::Color).expect("颜色可恢复");
        assert_eq!(rt.settings.get(SettingKey::S01), 1);
        assert_eq!(rt.settings.get(SettingKey::S20), 0);
        assert_eq!(rt.settings.get(SettingKey::S13), 0, "端色恢复后策略回到纯黑白");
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
        let Control::Number { value, min, max, .. } = &field.control else {
            panic!("必须是数值控件");
        };
        assert_eq!((*value, *min, *max), (100, 0, 100));
    }
}
