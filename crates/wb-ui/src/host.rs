//! 窗口与进程之间的契约：`UiHost` 与命令分发。
//!
//! 窗口（WebView）不能直接改系统——它只能发 [`UiCommand`]。命令交给实现了
//! [`UiHost`] 的装配点（两个 `main.rs` 里的 `App`）执行，执行完再回一份新的
//! [`Model`]。这一层是纯逻辑，**不需要 Tauri 就能测**（见文件末尾的 `FakeHost`）。

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::field::{Control, Field};
use crate::model::{ItemId, Model, Row, UiCommand, UpdateInfo};

/// 窗口的尺寸与标题。产品自己决定，本 crate 不猜。
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSpec {
    /// 窗口标题，通常就是产品全名。
    pub title: String,
    /// 初始宽（逻辑像素）。
    pub width: f64,
    /// 初始高（逻辑像素）。
    pub height: f64,
    /// 最小宽。
    pub min_width: f64,
    /// 最小高。
    pub min_height: f64,
}

impl WindowSpec {
    /// 按产品名造一份默认尺寸（880×620，最小 720×520）。
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: 880.0,
            height: 620.0,
            min_width: 720.0,
            min_height: 520.0,
        }
    }
}

/// 窗口打开时要落到哪一页、哪一节。
///
/// 关闭窗口会连同 WebView2 一起销毁，React 里的页面状态留不住，
/// 所以「上次停在哪」由装配点记在内存里，重开时再喂给前端。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitialView {
    /// 页面名：`main` 或 `settings`。
    pub page: String,
    /// 节 id；`None` 表示该页的第一节。
    pub section: Option<String>,
}

impl Default for InitialView {
    fn default() -> Self {
        Self {
            page: String::from("main"),
            section: None,
        }
    }
}

impl InitialView {
    /// 校验页面名后造一个视图；页面名不合法时返回 `None`。
    #[must_use]
    pub fn new(page: &str, section: Option<&str>) -> Option<Self> {
        if page != "main" && page != "settings" {
            return None;
        }
        Some(Self {
            page: page.to_owned(),
            section: section.map(str::to_owned),
        })
    }
}

/// 「下次打开落到哪」与「上次关窗停在哪」。
///
/// 两者分开存：托盘「设置…」这类显式入口要指定页面，而托盘左键要回到记住的界面。
/// 只存内存——重启软件回到默认的主界面，这是 1.15.0 起就定下的行为。
#[derive(Default)]
pub struct ViewMemory {
    next: Mutex<Option<InitialView>>,
    remembered: Mutex<InitialView>,
}

impl ViewMemory {
    /// 指定下一次打开用哪一个视图；`None` = 用记住的界面。
    pub fn set_next(&self, view: Option<InitialView>) {
        *self.next.lock().unwrap_or_else(|e| e.into_inner()) = view;
    }

    /// 取这一次打开要用的视图（`next` 取走即清空，`remembered` 保留）。
    #[must_use]
    pub fn take(&self) -> InitialView {
        if let Some(view) = self.next.lock().unwrap_or_else(|e| e.into_inner()).take() {
            return view;
        }
        self.remembered.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 前端报告当前显示的页面与节；页面名不合法时忽略。
    pub fn note(&self, page: &str, section: Option<&str>) {
        let Some(view) = InitialView::new(page, section) else {
            return;
        };
        *self.remembered.lock().unwrap_or_else(|e| e.into_inner()) = view;
    }

    /// 当前记住的视图（测试与日志用）。
    #[must_use]
    pub fn remembered(&self) -> InitialView {
        self.remembered.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// 点窗口右上角关闭按钮时该怎么做。
///
/// 由装配点决定（读用户的「关闭窗口行为」设置），窗口层只负责执行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    /// 隐藏窗口，进程留在托盘。
    Hide,
    /// 请求退出整个程序。窗口层不自己退出，因为托盘与系统还原都在产品线程上。
    Quit,
}

/// 装配点必须实现的东西。窗口线程会跨线程调用它，所以要求 `Send + Sync`。
///
/// 实现方自己负责线程安全（通常是一个 `Mutex` 包住运行期状态）。
pub trait UiHost: Send + Sync + 'static {
    /// 当前完整状态。窗口每次刷新都读一遍，所以必须便宜（克隆，不要做系统调用）。
    fn model(&self) -> Model;

    /// 执行一条命令。**返回 `Err` 表示没改成**，窗口会把错误原样显示给用户。
    ///
    /// 语义是"设为"，不是"取反"：同一条命令重复发送，结果必须相同。
    fn command(&self, cmd: UiCommand) -> Result<(), String>;

    /// 数据目录。窗口里的"打开数据目录"按钮用。
    fn data_dir(&self) -> Option<PathBuf>;

    /// 点关闭按钮时怎么做。默认隐藏。
    fn close_action(&self) -> CloseAction {
        CloseAction::Hide
    }

    /// 指定下一次打开窗口要落到哪一页；`None` = 用记住的界面。
    ///
    /// 窗口已存在时不需要调：那条路径直接给前端发 `navigate` 事件。
    fn set_next_view(&self, _view: Option<InitialView>) {}

    /// 取这一次打开要用的视图。前端启动后主动取一次（取走即清空）。
    ///
    /// 窗口关闭即销毁，前端每次加载都是新的，所以这一页必须由这里给。
    fn take_initial_view(&self) -> InitialView {
        InitialView::default()
    }

    /// 前端报告当前显示的页面与节，关窗销毁后靠它恢复。
    fn note_view(&self, _page: &str, _section: Option<&str>) {}

    /// 用户要求退出程序时调用。默认什么都不做。
    ///
    /// 窗口层不直接退出进程：托盘图标、系统还原都在产品主线程上，
    /// 必须由装配点把"退出"送回那条线程。
    fn request_quit(&self) {}

    /// 自动更新状态。默认 `None`（这个产品没有更新器，前端不显示更新卡片）。
    fn update_info(&self) -> Option<UpdateInfo> {
        None
    }

    /// 立刻检查一次更新（可能联网）。默认不支持。
    ///
    /// # Errors
    ///
    /// 产品没有更新器，或检查失败。
    fn check_update(&self) -> Result<UpdateInfo, String> {
        Err(String::from("这个产品不支持更新检查"))
    }

    /// 执行更新（安装版静默替换并重启；便携版打开下载页）。默认不支持。
    ///
    /// # Errors
    ///
    /// 产品没有更新器，或下载/启动失败。
    fn apply_update(&self) -> Result<(), String> {
        Err(String::from("这个产品不支持自动更新"))
    }
}

/// 命令的校验 + 执行 + 回新状态。窗口的 IPC 入口与单测走同一条路径。
///
/// 校验放在这里而不是交给装配点，是因为它是**窗口契约**的一部分：
/// 只有模型里真的存在的开关才能被改；灰显的开关就算前端被绕过也不许改。
///
/// # Errors
///
/// * 命令指向模型里不存在的开关；
/// * 开关存在但当前不可用；
/// * 装配点执行失败。
pub fn dispatch(host: &dyn UiHost, cmd: UiCommand) -> Result<Model, String> {
    let current = host.model();
    match &cmd {
        UiCommand::SetToggle { id, on } => {
            let Some(toggle) = current.toggle(id) else {
                return Err(format!("窗口发来了未知开关：{id}"));
            };
            if !toggle.available {
                let reason = toggle
                    .unavailable_reason
                    .as_deref()
                    .unwrap_or("这个功能当前不可用");
                return Err(format!("{}：{reason}", toggle.label));
            }
            let _ = on;
        }
        UiCommand::SetNumber { id, value } => {
            let field = usable_field(&current, id)?;
            match &field.control {
                Control::Number { min, max, .. } => {
                    if value < min || value > max {
                        return Err(format!("{} 的取值要在 {min}~{max} 之间", field.label));
                    }
                }
                other => return Err(expect_kind(field, other, "数值")),
            }
        }
        UiCommand::SetColor { id, .. } => {
            let field = usable_field(&current, id)?;
            if !matches!(field.control, Control::Color { .. }) {
                return Err(expect_kind(field, &field.control, "颜色"));
            }
        }
        UiCommand::SetChoice { id, choice } => {
            let field = usable_field(&current, id)?;
            match &field.control {
                // 磁贴 / 分段与下拉是同一套"从 N 项里选一项"的语义，只是画法不同。
                Control::Choice { options, .. }
                | Control::Tiles { options, .. }
                | Control::Segmented { options, .. } => {
                    if !options.iter().any(|o| &o.value == choice) {
                        return Err(format!("{} 没有「{choice}」这个选项", field.label));
                    }
                }
                other => return Err(expect_kind(field, other, "下拉")),
            }
        }
        UiCommand::PickPath { id } => {
            let field = usable_field(&current, id)?;
            if !matches!(field.control, Control::Path { .. }) {
                return Err(expect_kind(field, &field.control, "路径"));
            }
        }
        UiCommand::ResetSection { section } => {
            if !current.has_section(*section) {
                return Err(format!("窗口发来了不存在的分区：{}", section.title()));
            }
        }
    }
    host.command(cmd)?;
    Ok(host.model())
}

/// 找一个存在且可用的字段。两条拒绝理由分开说，用户才知道是"没这个开关"还是"它是灰的"。
fn usable_field<'a>(model: &'a Model, id: &ItemId) -> Result<&'a Field, String> {
    let Some(field) = model.field(id) else {
        return Err(format!("窗口发来了未知控件：{id}"));
    };
    if !field.available {
        let reason = field
            .unavailable_reason
            .as_deref()
            .unwrap_or("这个功能当前不可用");
        return Err(format!("{}：{reason}", field.label));
    }
    Ok(field)
}

/// 命令类型与控件类型对不上时的错误。比如前端把滑块发成了 `SetChoice`。
fn expect_kind(field: &Field, actual: &Control, wanted: &str) -> String {
    format!(
        "{} 是{}控件，收到的是{wanted}命令",
        field.label,
        actual.kind_name()
    )
}

/// 把一个开关的新值写进模型里的对应位置。装配点更新自身状态时用它，
/// 免得各写一份"遍历节/组找开关"的代码。
///
/// 找不到该开关时返回 `false`（调用方据此记日志）。
pub fn set_toggle_value(model: &mut Model, id: &ItemId, on: bool) -> bool {
    for section in &mut model.sections {
        for group in &mut section.groups {
            for row in &mut group.rows {
                if let Row::Toggle(toggle) = row {
                    if &toggle.id == id {
                        toggle.on = on;
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::{ChoiceOption, Field};
    use crate::model::{
        assemble, Capabilities, Group, ItemId, ProductInfo, SectionContent, SectionId, Toggle,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// 测试用的 ID。
    fn fake_id(name: &str) -> ItemId {
        ItemId::new(name)
    }

    /// 假装配点：不碰系统，只记下收到的命令。
    struct FakeHost {
        model: Mutex<Model>,
        applied: AtomicUsize,
        hide_labels_available: bool,
    }

    impl FakeHost {
        fn new(available: bool) -> Self {
            let groups = vec![Group::new(
                "behaviour",
                "行为",
                vec![
                    Row::Toggle(if available {
                        Toggle::new(fake_id("unmerge"), "合并任务栏图标", false)
                    } else {
                        Toggle::unavailable(
                            fake_id("unmerge"),
                            "合并任务栏图标",
                            false,
                            "需要 Windows 11 23H2",
                        )
                    }),
                    Row::Toggle(Toggle::new(fake_id("hide-labels"), "隐藏标签", false)),
                    Row::Field(Field::number(
                        fake_id("interval"),
                        "采样间隔",
                        500,
                        200,
                        5000,
                        100,
                        "ms",
                    )),
                    Row::Field(Field::color(
                        fake_id("clock-color"),
                        "时间颜色",
                        0xFFF2_F2F2,
                    )),
                    Row::Field(Field::choice(
                        fake_id("mode"),
                        "判定粒度",
                        "per-region",
                        vec![
                            ChoiceOption::new("per-region", "分区独立"),
                            ChoiceOption::new("global", "全任务栏统一"),
                        ],
                    )),
                    Row::Field(Field::path(fake_id("data-dir"), "数据目录", r"C:\Data")),
                    Row::Field(Field::tiles(
                        fake_id("theme"),
                        "主题",
                        "follow",
                        vec![
                            ChoiceOption::new("follow", "跟随系统"),
                            ChoiceOption::new("light", "浅色模式"),
                            ChoiceOption::new("dark", "深色模式"),
                            ChoiceOption::new("custom", "自定义"),
                        ],
                    )),
                ],
            )];
            let model = assemble(
                ProductInfo {
                    name: String::from("栏匠 BarWright"),
                    version: String::from("0.4.0"),
                    data_dir: String::from(r"%LOCALAPPDATA%\BarWright\"),
                },
                Capabilities {
                    taskbar: true,
                    ..Capabilities::none()
                },
                vec![SectionContent::new(SectionId::Taskbar, groups)],
            );
            Self {
                model: Mutex::new(model),
                applied: AtomicUsize::new(0),
                hide_labels_available: available,
            }
        }

        fn applied(&self) -> usize {
            self.applied.load(Ordering::SeqCst)
        }
    }

    impl UiHost for FakeHost {
        fn model(&self) -> Model {
            self.model.lock().expect("模型锁被毒化").clone()
        }

        fn command(&self, cmd: UiCommand) -> Result<(), String> {
            let mut model = self.model.lock().expect("模型锁被毒化");
            let _ = self.hide_labels_available;
            match cmd {
                UiCommand::SetToggle { id, on } => {
                    if !set_toggle_value(&mut model, &id, on) {
                        return Err(String::from("模型里没有这个开关"));
                    }
                }
                // 假装配点不实现数值/颜色/下垃的落盘——它们由各产品自己实现，
                // 这里只验证"命令走到了装配点"。
                UiCommand::SetNumber { .. }
                | UiCommand::SetColor { .. }
                | UiCommand::SetChoice { .. }
                | UiCommand::PickPath { .. }
                | UiCommand::ResetSection { .. } => {}
            }
            self.applied.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn data_dir(&self) -> Option<PathBuf> {
            None
        }
    }

    #[test]
    fn dispatch_applies_and_returns_fresh_model() {
        let host = FakeHost::new(true);
        let model = dispatch(
            &host,
            UiCommand::SetToggle {
                id: fake_id("unmerge"),
                on: true,
            },
        )
        .expect("可用开关必须能改");
        assert_eq!(host.applied(), 1);
        assert_eq!(model.toggle(&fake_id("unmerge")).map(|t| t.on), Some(true));
        // 没被改的开关保持原值。
        assert_eq!(
            model.toggle(&fake_id("hide-labels")).map(|t| t.on),
            Some(false)
        );
    }

    /// 语义是"设为"，不是"取反"：同一条命令发两次，结果必须一样。
    ///
    /// 反向锁死：谁把开关实现成 `on = !on`，第二次的结果就会翻回去，这条立刻红。
    #[test]
    fn repeated_command_is_idempotent() {
        let host = FakeHost::new(true);
        let cmd = UiCommand::SetToggle {
            id: fake_id("unmerge"),
            on: true,
        };
        let first = dispatch(&host, cmd.clone()).expect("第一次");
        let second = dispatch(&host, cmd).expect("第二次");
        assert_eq!(first, second, "重复发同一条命令结果必须相同");
        assert_eq!(host.applied(), 2, "两次都要真的执行（不做前端侧短路）");
    }

    /// 灰显的开关不许被改——前端坏了或被绕过，后端也得挡住。
    #[test]
    fn unavailable_toggle_is_rejected() {
        let host = FakeHost::new(false);
        let err = dispatch(
            &host,
            UiCommand::SetToggle {
                id: fake_id("unmerge"),
                on: true,
            },
        )
        .expect_err("不可用的开关必须被拒绝");
        assert!(
            err.contains("需要 Windows 11 23H2"),
            "错误里要带原因：{err}"
        );
        assert_eq!(host.applied(), 0, "被拒绝的命令不得传给装配点");
    }

    /// 模型里没有的开关：直接拒绝，不许"猜一个"。
    #[test]
    fn unknown_toggle_is_rejected() {
        let host = FakeHost::new(true);
        // 手工构造一个模型里没有的开关：随影的模型里没有 Unmerge，
        // 这里用"把 taskbar 节整个去掉"来模拟同样的情形。
        {
            let mut model = host.model.lock().expect("锁");
            model.sections.retain(|s| s.id == SectionId::About);
        }
        let err = dispatch(
            &host,
            UiCommand::SetToggle {
                id: fake_id("unmerge"),
                on: true,
            },
        )
        .expect_err("未知开关必须被拒绝");
        assert!(err.contains("未知开关"), "错误要说清楚：{err}");
        assert_eq!(host.applied(), 0);
    }

    /// 数值命令要按字段自己的范围校验：越界一律拒绝，不许"尽力而为"。
    #[test]
    fn number_command_is_range_checked() {
        let host = FakeHost::new(true);
        assert!(dispatch(
            &host,
            UiCommand::SetNumber {
                id: fake_id("interval"),
                value: 1000
            }
        )
        .is_ok());

        for bad in [199, 5001] {
            let err = dispatch(
                &host,
                UiCommand::SetNumber {
                    id: fake_id("interval"),
                    value: bad,
                },
            )
            .expect_err("越界必须被拒绝");
            assert!(err.contains("200~5000"), "错误要带范围：{err}");
        }
    }

    /// 命令类型必须与控件类型对得上——前端把滑块发成下拉，后端要挡住并说清原因。
    #[test]
    fn command_kind_must_match_control() {
        let host = FakeHost::new(true);
        let err = dispatch(
            &host,
            UiCommand::SetChoice {
                id: fake_id("interval"),
                choice: "global".to_string(),
            },
        )
        .expect_err("给数值控件发下拉命令必须被拒绝");
        assert!(err.contains("数值控件"), "错误要说清控件种类：{err}");

        let err = dispatch(
            &host,
            UiCommand::SetColor {
                id: fake_id("mode"),
                argb: 0xFF00_0000,
            },
        )
        .expect_err("给下拉控件发颜色命令必须被拒绝");
        assert!(err.contains("下拉控件"), "错误要说清控件种类：{err}");
    }

    /// 下拉只能选选项里有的值。
    #[test]
    fn unknown_choice_is_rejected() {
        let host = FakeHost::new(true);
        assert!(dispatch(
            &host,
            UiCommand::SetChoice {
                id: fake_id("mode"),
                choice: "global".to_string(),
            }
        )
        .is_ok());

        let err = dispatch(
            &host,
            UiCommand::SetChoice {
                id: fake_id("mode"),
                choice: "whatever".to_string(),
            },
        )
        .expect_err("不在选项里的值必须被拒绝");
        assert!(err.contains("没有「whatever」"), "错误要指出值：{err}");
    }

    /// 磁贴与下拉共用 `SetChoice`：能选、能挡住不在选项里的值、但不接受颜色命令。
    #[test]
    fn tiles_share_the_choice_command() {
        let host = FakeHost::new(true);
        assert!(dispatch(
            &host,
            UiCommand::SetChoice {
                id: fake_id("theme"),
                choice: "dark".to_string(),
            }
        )
        .is_ok());

        let err = dispatch(
            &host,
            UiCommand::SetChoice {
                id: fake_id("theme"),
                choice: "sepia".to_string(),
            },
        )
        .expect_err("不在选项里的值必须被拒绝");
        assert!(err.contains("没有「sepia」"), "错误要指出值：{err}");

        let err = dispatch(
            &host,
            UiCommand::SetColor {
                id: fake_id("theme"),
                argb: 0xFF00_0000,
            },
        )
        .expect_err("磁贴不是颜色控件");
        assert!(err.contains("磁贴控件"), "错误要说清控件种类：{err}");
    }

    /// 选路径命令只接受路径控件；给别的控件发这条命令必须被拒绝。
    #[test]
    fn pick_path_requires_a_path_field() {
        let host = FakeHost::new(true);
        assert!(dispatch(
            &host,
            UiCommand::PickPath {
                id: fake_id("data-dir"),
            }
        )
        .is_ok());
        assert_eq!(host.applied(), 1);

        let err = dispatch(
            &host,
            UiCommand::PickPath {
                id: fake_id("interval"),
            },
        )
        .expect_err("数值控件不接受路径命令");
        assert!(err.contains("数值控件"), "错误要说清控件种类：{err}");

        let err = dispatch(
            &host,
            UiCommand::PickPath {
                id: fake_id("nope"),
            },
        )
        .expect_err("未知控件必须被拒绝");
        assert!(err.contains("未知控件"), "错误要说清楚：{err}");
    }

    /// 未知字段与未知开关一样，直接拒绝。
    #[test]
    fn unknown_field_is_rejected() {
        let host = FakeHost::new(true);
        let err = dispatch(
            &host,
            UiCommand::SetNumber {
                id: fake_id("nope"),
                value: 1,
            },
        )
        .expect_err("未知字段必须被拒绝");
        assert!(err.contains("未知控件"), "错误要说清楚：{err}");
        assert_eq!(host.applied(), 0, "被拒绝的命令不得传给装配点");
    }

    /// 恢复默认：只接受这个窗口真的有的节。窗口发来别的节一律拒绝，
    /// 不许把"不认识的节"当成"没东西可重置"而悄悄成功。
    #[test]
    fn reset_section_checks_the_section_exists() {
        let host = FakeHost::new(true);
        assert!(dispatch(
            &host,
            UiCommand::ResetSection {
                section: SectionId::Taskbar,
            }
        )
        .is_ok());
        assert_eq!(host.applied(), 1);

        let err = dispatch(
            &host,
            UiCommand::ResetSection {
                section: SectionId::Color,
            },
        )
        .expect_err("模型里没有的节必须被拒绝");
        assert!(err.contains("不存在的分区"), "错误要说清楚：{err}");
        assert_eq!(host.applied(), 1, "被拒绝的命令不得传给装配点");
    }

    /// `set_toggle_value` 找不到目标时返回 false，不许静默成功。
    #[test]
    fn set_toggle_reports_missing_target() {
        let host = FakeHost::new(true);
        let mut model = host.model();
        assert!(set_toggle_value(&mut model, &fake_id("unmerge"), true));
        assert_eq!(model.toggle(&fake_id("unmerge")).map(|t| t.on), Some(true));

        model.sections.clear();
        assert!(!set_toggle_value(&mut model, &fake_id("unmerge"), true));
    }

    /// 没有指定过任何界面时，默认回主界面第一节。
    #[test]
    fn view_memory_defaults_to_main() {
        let memory = ViewMemory::default();
        assert_eq!(memory.remembered(), InitialView::default());
        assert_eq!(memory.take(), InitialView::default());
        assert_eq!(memory.take().page, "main");
    }

    /// `next` 优先于 `remembered`，且取走一次就清空，不会一直盖住记住的界面。
    ///
    /// 反向锁死：谁把 `take` 写成不清空 `next`，第二次断言就会拿到 settings。
    #[test]
    fn view_memory_prefers_next_and_clears_it() {
        let memory = ViewMemory::default();
        memory.note("settings", Some("appearance"));
        memory.set_next(InitialView::new("settings", None));

        assert_eq!(
            memory.take(),
            InitialView::new("settings", None).expect("settings 是合法页面")
        );
        assert_eq!(
            memory.take(),
            InitialView::new("settings", Some("appearance")).expect("记忆必须还在")
        );
    }

    /// 页面名只认 `main` / `settings`；乱报的页面不许污染记忆。
    #[test]
    fn view_memory_rejects_unknown_page() {
        let memory = ViewMemory::default();
        memory.note("settings", Some("about"));
        memory.note("whatever", Some("taskbar"));
        assert_eq!(
            memory.remembered(),
            InitialView::new("settings", Some("about")).expect("合法")
        );
        assert!(InitialView::new("settings-page", None).is_none());
    }

    /// 节为 `None` 表示"该页第一节"，与真的选了某一节要区分开。
    #[test]
    fn view_memory_keeps_section_optional() {
        let memory = ViewMemory::default();
        memory.note("main", None);
        assert_eq!(memory.remembered().section, None);
        memory.note("main", Some("color"));
        assert_eq!(memory.remembered().section.as_deref(), Some("color"));
    }
}
