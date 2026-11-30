//! 送进窗口的那份数据：产品信息 + 节 + 组 + 开关。
//!
//! 这一层**不认识 Tauri、不碰任何 Win32**，全是可单测的纯数据。窗口层只负责把它
//! 序列化成 JSON 交给前端，前端只负责按它渲染。三件事因此被拆开：
//!
//! 1. **谁能看到哪些节** —— [`Capabilities`]，由装配点（两个 `main.rs`）决定；
//! 2. **每一节里有什么** —— [`SectionContent`]，同样由装配点填；
//! 3. **怎么排、要不要去重、空节怎么显示** —— [`assemble`]，只有一处实现。
//!
//! 把 1 和 2 交给调用方、把 3 收在本模块，是为了让"两个产品共用一套窗口但看到不同的
//! 内容"这件事**只能通过能力集发生**：装配点就算把「颜色」的内容递给栏匠，
//! [`assemble`] 也会把它丢掉（见 `content_for_disabled_section_is_dropped`）。

use serde::{Deserialize, Serialize};

use crate::field::Field;

/// 产品信息。窗口标题与关于节读它。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductInfo {
    /// 产品全名，例如 `栏匠 BarWright`。直接来自 `wb_core::identity`。
    pub name: String,
    /// 产品版本。**必须取产品 crate 的 `CARGO_PKG_VERSION`**，不取家族库版本。
    pub version: String,
    /// 数据目录的展示形态，例如 `%LOCALAPPDATA%\BarWright\`。
    pub data_dir: String,
}

/// 这个产品带哪些节。
///
/// 「关于」不受控制——每个产品都有，否则用户连版本号都看不到。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// 「任务栏」节：不合并、隐藏标签。**只有栏匠有**。
    pub taskbar: bool,
    /// 「颜色」节：自动/固定取色、四处颜色、判定与采样。栏匠与随影都有。
    pub color: bool,
    /// 「程序」节：开机自启、关窗行为、语言、打开数据目录。
    pub app: bool,
}

impl Capabilities {
    /// 只剩「关于」的最小能力集。
    #[must_use]
    pub const fn none() -> Self {
        Self {
            taskbar: false,
            color: false,
            app: false,
        }
    }

    /// 这个能力集是否允许出现某一节。
    #[must_use]
    pub const fn allows(&self, section: SectionId) -> bool {
        match section {
            SectionId::Taskbar => self.taskbar,
            SectionId::Color => self.color,
            SectionId::App => self.app,
            SectionId::About => true,
        }
    }
}

/// 左侧导航的一项。枚举顺序**就是**导航顺序。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SectionId {
    /// 任务栏按钮：不合并、隐藏标签。
    Taskbar,
    /// 文字与图标颜色（含折叠的判定与采样）。
    Color,
    /// 程序：自启、关窗行为、语言、数据目录。
    App,
    /// 版本、仓库、许可。
    About,
}

impl SectionId {
    /// 全部节的**固定顺序**。导航按它排，与调用方传内容的顺序无关。
    pub const ALL: [Self; 4] = [Self::Taskbar, Self::Color, Self::App, Self::About];

    /// 导航上显示的名字。改文案只改这里。
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Taskbar => "任务栏图标",
            Self::Color => "颜色自适应",
            Self::App => "程序",
            Self::About => "关于",
        }
    }

    /// 进这一节时标题下面那行说明。改文案只改这里。
    #[must_use]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Taskbar => "图标合并与标签显示。改完立刻在任务栏上生效。",
            Self::Color => "按壁纸明暗自动决定文字与图标的深浅，可微调判定区域。",
            Self::App => "启动方式、关窗行为与语言。",
            Self::About => "版本、数据目录与许可。",
        }
    }
}

/// 一个布尔开关。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Toggle {
    /// 稳定 ID。前端发命令、进程校验命令都靠它。
    pub id: ItemId,
    /// 界面上的标题。
    pub label: String,
    /// 副标题（一行解释）。没有就 `None`，前端不占位。
    pub hint: Option<String>,
    /// 当前值。
    pub on: bool,
    /// 这个功能此刻能不能操作。`false` 时前端必须灰显并显示原因。
    pub available: bool,
    /// 不可用的原因，例如「需要 Windows 11 23H2 及以上」。
    ///
    /// **`available == false` 时必须有值**——否则用户看到灰掉的开关却不知道为什么。
    pub unavailable_reason: Option<String>,
}

impl Toggle {
    /// 可用的开关。
    #[must_use]
    pub fn new(id: ItemId, label: impl Into<String>, on: bool) -> Self {
        Self {
            id,
            label: label.into(),
            hint: None,
            on,
            available: true,
            unavailable_reason: None,
        }
    }

    /// 不可用的开关：灰显 + 写明原因。
    #[must_use]
    pub fn unavailable(
        id: ItemId,
        label: impl Into<String>,
        on: bool,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            hint: None,
            on,
            available: false,
            unavailable_reason: Some(reason.into()),
        }
    }

    /// 补一行副标题。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// 节内部的一组开关（界面上是一张卡片）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// 稳定 ID，仅用于前端渲染 key 与测试断言。
    pub id: String,
    /// 卡片标题。
    pub title: String,
    /// 卡片说明（可选）。
    pub note: Option<String>,
    /// 组内的开关，按数组顺序显示。
    pub toggles: Vec<Toggle>,
    /// 组内的其它控件（滑块 / 颜色 / 下拉），排在开关之后。
    pub fields: Vec<Field>,
}

impl Group {
    /// 造一个组。`note` 用 [`Group::with_note`] 补。
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>, toggles: Vec<Toggle>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            note: None,
            toggles,
            fields: Vec::new(),
        }
    }

    /// 追加非布尔控件。它们排在开关之后，顺序即传入顺序。
    #[must_use]
    pub fn with_fields(mut self, fields: Vec<Field>) -> Self {
        self.fields = fields;
        self
    }

    /// 补一行说明。
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// 装配点递给窗口的"某一节里有什么"。
///
/// 与 [`Section`] 的区别：这里没有标题、没有排序、没有空节提示——那些由
/// [`assemble`] 统一决定，调用方改不了。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionContent {
    /// 这一份内容属于哪一节。
    pub id: SectionId,
    /// 这一节里的组。
    pub groups: Vec<Group>,
}

impl SectionContent {
    /// 造一份节内容。
    #[must_use]
    pub fn new(id: SectionId, groups: Vec<Group>) -> Self {
        Self { id, groups }
    }
}

/// 窗口里的一节（装配后的成品）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    /// 节 ID。
    pub id: SectionId,
    /// 导航与页面标题。
    pub title: String,
    /// 页面标题下面那行说明。
    pub subtitle: String,
    /// 组。
    pub groups: Vec<Group>,
    /// 这一节没有任何组时给前端的一句提示，否则 `None`。
    pub empty_note: Option<String>,
}

/// 窗口看到的全部数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    /// 产品信息。
    pub product: ProductInfo,
    /// 按 [`SectionId::ALL`] 顺序排好的节。
    pub sections: Vec<Section>,
}

impl Model {
    /// 按 ID 找开关（跨全部节）。命令校验与测试都用它。
    #[must_use]
    pub fn toggle(&self, id: &ItemId) -> Option<&Toggle> {
        self.sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.toggles.iter())
            .find(|t| &t.id == id)
    }

    /// 按 ID 找字段（跨全部节）。
    #[must_use]
    pub fn field(&self, id: &ItemId) -> Option<&Field> {
        self.sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.fields.iter())
            .find(|f| &f.id == id)
    }

    /// 有没有这一节。
    #[must_use]
    pub fn has_section(&self, id: SectionId) -> bool {
        self.sections.iter().any(|s| s.id == id)
    }
}

/// 装配：能力集筛节、固定顺序、跨节去重、空节给提示。
///
/// 三条规则，全部有测试兜底：
///
/// 1. 节按 [`SectionId::ALL`] 的顺序输出，**与 `content` 的顺序无关**；
/// 2. 能力集不允许的节，**连同它的内容一起丢掉**——装配点误传也不会漏到界面；
/// 3. 同一个 [`ItemId`] 只能出现一次，重复的以**先出现的**为准。
#[must_use]
pub fn assemble(product: ProductInfo, caps: Capabilities, content: Vec<SectionContent>) -> Model {
    let mut seen: Vec<ItemId> = Vec::new();
    let mut sections = Vec::with_capacity(SectionId::ALL.len());

    for id in SectionId::ALL {
        if !caps.allows(id) {
            continue;
        }
        // 同一节传了多份内容时只认第一份；后面的忽略，避免"哪个生效"说不清。
        let mut groups = content
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.groups.clone())
            .unwrap_or_default();

        for group in &mut groups {
            group.toggles.retain(|t| {
                if seen.contains(&t.id) {
                    false
                } else {
                    seen.push(t.id.clone());
                    true
                }
            });
            // 字段与开关共用一个命名空间：ID 撞了就说明装配点搞错了，
            // 留先出现的那个，另一个悄悄丢掉——界面上不能出现两个同 ID 的控件。
            group.fields.retain(|f| {
                if seen.contains(&f.id) {
                    false
                } else {
                    seen.push(f.id.clone());
                    true
                }
            });
        }
        // 去重后可能整组空了，空组不显示（用户看到一张没有控件的卡片只会困惑）。
        groups.retain(|g| !g.toggles.is_empty() || !g.fields.is_empty());

        sections.push(Section {
            id,
            title: id.title().to_string(),
            subtitle: id.subtitle().to_string(),
            empty_note: if groups.is_empty() {
                Some(String::from("这一节还没有可调的项目。"))
            } else {
                None
            },
            groups,
        });
    }

    Model { product, sections }
}

/// 前端能发的命令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UiCommand {
    /// 把一个数值控件设成指定值。同样是"设为"，不是"加/减"。
    SetNumber {
        /// 目标字段。
        id: ItemId,
        /// 目标值。
        value: i64,
    },
    /// 把一个颜色控件设成指定颜色（`0xAARRGGBB`）。
    SetColor {
        /// 目标字段。
        id: ItemId,
        /// 目标颜色。
        argb: u32,
    },
    /// 把一个下拉设成指定选项。
    SetChoice {
        /// 目标字段。
        id: ItemId,
        /// 目标选项的 `value`。
        choice: String,
    },
    /// 把一个开关设成指定值。**是"设为"，不是"取反"**——重复发送同一条命令结果相同。
    SetToggle {
        /// 目标开关。
        id: ItemId,
        /// 目标值。
        on: bool,
    },
}

/// 开关的稳定 ID。
///
/// 为什么是字符串而不是枚举：本 crate 服务两个产品、将来还要服务更多功能，
/// 枚举在这里等于**把功能清单写进窗口层**——每加一个功能都要改这里，
/// 而且随影独有的键会出现在栏匠的编译单元里。
///
/// 代价是拼错不会在编译期报错，所以有两条兜底：`dispatch` 拒绝模型里不存在的
/// ID（有测试），装配点那边另有自己的枚举做编译期约束（见 `barwright-app`）。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(String);

impl ItemId {
    /// 由静态字符串造一个 ID。
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// 借出字符串形态（写日志、比对用）。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试里的 ID：字符串化之后没有枚举，用它少写 `ItemId::new`。
    fn id(name: &str) -> ItemId {
        ItemId::new(name)
    }

    fn product() -> ProductInfo {
        ProductInfo {
            name: String::from("栏匠 BarWright"),
            version: String::from("0.4.0"),
            data_dir: String::from(r"%LOCALAPPDATA%\BarWright\"),
        }
    }

    fn taskbar_groups() -> Vec<Group> {
        vec![Group::new(
            "behaviour",
            "行为",
            vec![
                Toggle::new(id("unmerge"), "不合并任务栏按钮", true),
                Toggle::new(id("hide-labels"), "隐藏任务栏标签", false),
            ],
        )]
    }

    fn color_groups() -> Vec<Group> {
        vec![Group::new("mode", "取色方式", vec![])]
    }

    /// 栏匠只带「任务栏」，随影只带「颜色」，两者都只有「关于」是共有的。
    #[test]
    fn sections_follow_capabilities() {
        let barwright = assemble(
            product(),
            Capabilities {
                taskbar: true,
                ..Capabilities::none()
            },
            vec![SectionContent::new(
                SectionId::Taskbar,
                taskbar_groups(),
            )],
        );
        assert!(barwright.has_section(SectionId::Taskbar));
        assert!(barwright.has_section(SectionId::About));
        assert!(
            !barwright.has_section(SectionId::Color),
            "栏匠不该出现「颜色」节"
        );
        assert!(!barwright.has_section(SectionId::App));

        let shadebar = assemble(
            product(),
            Capabilities {
                color: true,
                ..Capabilities::none()
            },
            vec![SectionContent::new(SectionId::Color, color_groups())],
        );
        assert!(shadebar.has_section(SectionId::Color));
        assert!(
            !shadebar.has_section(SectionId::Taskbar),
            "随影不该出现「任务栏」节"
        );
    }

    /// 装配点误把「颜色」的内容递给栏匠时，内容必须被丢掉，而不是挤进别的节。
    #[test]
    fn content_for_disabled_section_is_dropped() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                ..Capabilities::none()
            },
            vec![
                SectionContent::new(
                    SectionId::Taskbar,
                    taskbar_groups(),
                ),
                SectionContent::new(SectionId::Color, color_groups()),
            ],
        );
        assert_eq!(
            model.sections.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![SectionId::Taskbar, SectionId::About],
            "能力集之外的节连标题都不该出现"
        );
    }

    /// 顺序固定：调用方传什么顺序都不影响导航。
    #[test]
    fn section_order_is_canonical() {
        let caps = Capabilities {
            taskbar: true,
            color: true,
            app: true,
        };
        let model = assemble(
            product(),
            caps,
            vec![
                SectionContent::new(SectionId::About, vec![]),
                SectionContent::new(SectionId::App, vec![]),
                SectionContent::new(SectionId::Color, color_groups()),
            ],
        );
        assert_eq!(
            model.sections.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![
                SectionId::Taskbar,
                SectionId::Color,
                SectionId::App,
                SectionId::About
            ]
        );
    }

    /// 同一个开关被两处声明时只留第一处，不会在界面上出现两个一模一样的开关。
    #[test]
    fn duplicate_toggle_ids_are_kept_once() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                color: true,
                app: true,
            },
            vec![
                SectionContent::new(SectionId::Taskbar, taskbar_groups()),
                SectionContent::new(
                    SectionId::App,
                    vec![Group::new(
                        "dup",
                        "重复",
                        vec![Toggle::new(id("unmerge"), "不该出现", false)],
                    )],
                ),
            ],
        );
        let count = model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.toggles.iter())
            .filter(|t| t.id == id("unmerge"))
            .count();
        assert_eq!(count, 1, "同一个开关只能出现一次");
        // 空掉的组要整组消失，不留一张没有开关的空卡片。
        assert!(
            !model
                .sections
                .iter()
                .flat_map(|s| s.groups.iter())
                .any(|g| g.id == "dup"),
            "去重后变空的组必须被移除"
        );
    }

    /// 空节必须带提示，否则前端只能显示一片空白。
    #[test]
    fn empty_section_carries_note() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                ..Capabilities::none()
            },
            vec![],
        );
        for section in &model.sections {
            assert!(section.groups.is_empty());
            assert!(
                section.empty_note.is_some(),
                "{} 是空节却没有提示",
                section.title
            );
        }
    }

    /// 不可用的开关必须带原因：界面要能回答"为什么它是灰的"。
    #[test]
    fn unavailable_toggle_always_carries_reason() {
        let toggle = Toggle::unavailable(
            id("hide-labels"),
            "隐藏任务栏标签",
            false,
            "需要 Windows 11 23H2 及以上",
        );
        assert!(!toggle.available);
        assert_eq!(
            toggle.unavailable_reason.as_deref(),
            Some("需要 Windows 11 23H2 及以上")
        );

        // 可用的开关不该带原因，否则前端会显示一句莫名其妙的解释。
        let ready = Toggle::new(id("unmerge"), "不合并任务栏按钮", true);
        assert!(ready.available);
        assert_eq!(ready.unavailable_reason, None);
    }

    /// 序列化后的字段名就是前端读的字段名。改了这里前端就白屏，所以锁死。
    #[test]
    fn json_shape_is_stable() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                ..Capabilities::none()
            },
            vec![SectionContent::new(
                SectionId::Taskbar,
                taskbar_groups(),
            )],
        );
        let value = serde_json::to_value(&model).expect("Model 必须可序列化");

        assert_eq!(value["product"]["name"], "栏匠 BarWright");
        assert_eq!(value["product"]["version"], "0.4.0");
        assert_eq!(value["sections"][0]["id"], "taskbar");
        assert_eq!(value["sections"][0]["title"], "任务栏");
        assert!(
            value["sections"][0]["subtitle"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "每一节都要有非空副标题，否则页面标题下面会空一行"
        );
        assert_eq!(value["sections"][0]["groups"][0]["id"], "behaviour");
        let toggle = &value["sections"][0]["groups"][0]["toggles"][0];
        assert_eq!(toggle["id"], "unmerge");
        assert_eq!(toggle["on"], true);
        assert_eq!(toggle["available"], true);
        // 可选字段也必须出现（值为 null），前端才不用区分"键不存在"和"值为空"。
        assert!(toggle.get("hint").is_some(), "hint 键必须存在");
        assert!(
            toggle.get("unavailableReason").is_some(),
            "unavailableReason 键必须存在"
        );
        assert_eq!(toggle["label"], "不合并任务栏按钮");
    }

    /// 命令的 JSON 形状：`{"kind":"setToggle","id":"unmerge","on":false}`。
    #[test]
    fn command_json_shape_is_stable() {
        let cmd = UiCommand::SetToggle {
            id: id("unmerge"),
            on: false,
        };
        let value = serde_json::to_value(&cmd).expect("命令必须可序列化");
        assert_eq!(value["kind"], "setToggle");
        assert_eq!(value["id"], "unmerge");
        assert_eq!(value["on"], false);

        let back: UiCommand = serde_json::from_value(value).expect("命令必须可反序列化");
        assert_eq!(back, cmd);
    }

    /// 模型能原样往返：前端拿到的、和进程再读回来的，是同一份。
    #[test]
    fn model_roundtrips() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                color: true,
                app: true,
            },
            vec![SectionContent::new(
                SectionId::Taskbar,
                taskbar_groups(),
            )],
        );
        let json = serde_json::to_string(&model).expect("序列化");
        let back: Model = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(back, model);
    }

    /// 只有「关于」也是合法窗口——没有任何功能时窗口也不能崩。
    #[test]
    fn about_only_model_is_valid() {
        let model = assemble(product(), Capabilities::none(), vec![]);
        assert_eq!(model.sections.len(), 1);
        assert_eq!(model.sections[0].id, SectionId::About);
    }
}
