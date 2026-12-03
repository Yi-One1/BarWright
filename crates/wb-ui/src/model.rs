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

use crate::field::{ChoiceCondition, Field};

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

/// 自动更新状态。
///
/// 这是**可选**能力：产品没有更新器时窗口拿到的就是 `None`，前端据此
/// 不渲染更新卡片。窗口层只认识这几个字段，不认识"GitHub / tag / 安装包"。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// 状态：`idle` / `checking` / `up-to-date` / `available` / `downloading` / `error`。
    pub state: String,
    /// 当前版本。
    pub current: String,
    /// 可用新版本（没有时为 `None`）。
    pub latest: Option<String>,
    /// 当前运行的是不是安装版（只有安装版能自动替换）。
    pub installed: bool,
    /// 给用户看的一行说明（失败原因、已是最新等）。
    pub note: Option<String>,
    /// 新版本的更新内容（Release 正文压成的纯文本）；拿不到时为 `None`。
    pub notes: Option<String>,
    /// 能不能直接点按钮完成安装。
    pub can_install: bool,
}

/// 这个产品带哪些节。
///
/// 「关于」不受控制——每个产品都有，否则用户连版本号都看不到。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// 「任务栏」节：不合并、隐藏标签。**只有栏匠有**。
    pub taskbar: bool,
    /// 「颜色」节：自动/固定取色、四处颜色、判定与采样。栏匠与随影都有。
    pub color: bool,
    /// 「外观」节：主题与强调色。两个产品共用一套窗口，所以都该有。
    pub appearance: bool,
    /// 「通用」节：开机自启动、启动时最小化、关窗行为与数据目录。
    pub app: bool,
    /// 「关于」节：版本、作者与许可。
    ///
    /// 默认有；产品若把功能页与设置页拆成两份模型，可以把它只放进设置页。
    pub about: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self::none()
    }
}

impl Capabilities {
    /// 只剩「关于」的最小能力集。
    #[must_use]
    pub const fn none() -> Self {
        Self {
            taskbar: false,
            color: false,
            appearance: false,
            app: false,
            about: true,
        }
    }

    /// 这个能力集是否允许出现某一节。
    #[must_use]
    pub const fn allows(&self, section: SectionId) -> bool {
        match section {
            SectionId::Taskbar => self.taskbar,
            SectionId::Color => self.color,
            SectionId::Appearance => self.appearance,
            SectionId::App => self.app,
            SectionId::About => self.about,
        }
    }
}

/// 左侧导航的一项。导航顺序由 [`SectionId::ALL`] 决定，不是这里的声明顺序。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SectionId {
    /// 任务栏按钮：不合并、隐藏标签。
    Taskbar,
    /// 文字与图标颜色（含折叠的判定与采样）。
    Color,
    /// 外观：主题与强调色（将来的语言也在这里）。
    Appearance,
    /// 通用：自启、关窗行为、语言、数据目录。
    App,
    /// 版本、仓库、许可。
    About,
}

impl SectionId {
    /// 全部节的**固定顺序**。导航按它排，与调用方传内容的顺序无关。
    ///
    /// 「通用」排在「外观」之前：设置页的阅读顺序是"启动与关闭 → 配色 →
    /// 版本与许可"。功能页只带前两节（任务栏 / 颜色），不受这一处影响。
    pub const ALL: [Self; 5] = [
        Self::Taskbar,
        Self::Color,
        Self::App,
        Self::Appearance,
        Self::About,
    ];

    /// 导航上显示的名字。改文案只改这里。
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Taskbar => "任务栏图标",
            Self::Color => "颜色自适应",
            Self::Appearance => "外观",
            Self::App => "通用",
            Self::About => "关于",
        }
    }

    /// 进这一节时标题下面那行说明。改文案只改这里。
    #[must_use]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Taskbar => "图标合并与标签显示。",
            Self::Color => "按壁纸明暗自动决定文字与图标的深浅，可微调判定区域。",
            Self::Appearance => "主题与强调色。",
            Self::App => "启动、关闭与数据目录。",
            Self::About => "版本、作者与许可。",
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
    /// 只有这些开关全部打开时，本开关才可操作（灰显但保持可见）。空 = 不受影响。
    ///
    /// 与 [`Self::available`] 的分工：`available` 是"功能本身不可用"、要写明原因；
    /// 本字段是"总开关关着"这类联动禁用，界面只灰显、不解释原因。
    /// 用列表是因为存在"总开关 **且** 所属分区都打开才可调"的组合（图标区参数）。
    pub enabled_when: Vec<ItemId>,
    /// 只有这些下拉**当前值都等于指定值**时才可操作（灰显但保持可见）。
    ///
    /// 与 [`Self::enabled_when`] 互补，语义同 [`crate::field::Field::choice_when`]。
    /// 用在"判定粒度选了全任务栏统一，分区开关就没有意义"这类联动上。
    pub choice_when: Vec<ChoiceCondition>,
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
            enabled_when: Vec::new(),
            choice_when: Vec::new(),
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
            enabled_when: Vec::new(),
            choice_when: Vec::new(),
        }
    }

    /// 补一行副标题。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// 指定"只有这个开关打开时才可操作"（灰显但保持可见）。可多次调用叠加条件。
    #[must_use]
    pub fn enabled_when(mut self, toggle: impl Into<ItemId>) -> Self {
        self.enabled_when.push(toggle.into());
        self
    }

    /// 指定"只有这个下拉等于这个值时才可操作"（灰显但保持可见）。可多次调用叠加条件。
    #[must_use]
    pub fn enabled_when_choice(
        mut self,
        choice: impl Into<ItemId>,
        value: impl Into<String>,
    ) -> Self {
        self.choice_when.push(ChoiceCondition::new(choice, value));
        self
    }
}

/// 节内部的一组开关（界面上是一张卡片）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// 稳定 ID，仅用于前端渲染 key 与测试断言。
    pub id: String,
    /// 卡片上方的子标题。**必须有**：一张没有名字的卡片，用户只能靠猜。
    ///
    /// 早先还允许一个 `note`（标题下面那行小字说明）。用户明确「子标题不应该有
    /// 小字」，那行灰字一律删掉，于是能力本身也从模型里移除——留着字段只会让人
    /// 下次又把它填上。
    pub title: String,
    /// 卡片里的行，**顺序即显示顺序**。
    ///
    /// 早先是 `toggles` + `fields` 两个平行数组，字段永远排在开关之后。
    /// 那套在"判定区域"这种"先选粒度、再每个区一组、区的参数跟在区后面"的
    /// 结构里排不出来——只能靠拆成四张卡片凑，而四张卡片各装一个开关更难看。
    /// 改成有序行之后，排布由装配点自己决定。
    pub rows: Vec<Row>,
}

/// 卡片里的一行。
///
/// `Colors` 变体比另外两个大（两格颜色 + 可选行内滑块），但行数是个位数，
/// 用 `Vec<Row>` 存整体不会造成可观浪费；装箱反而让构造与前端序列化更绕。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[allow(clippy::large_enum_variant)]
pub enum Row {
    /// 一个开关。
    Toggle(Toggle),
    /// 一个非布尔控件（滑块 / 颜色 / 下拉）。
    Field(Field),
    /// 一行两个颜色：暗底 / 亮底。
    ///
    /// 分两行时用户要来回扫两行才能确认"这是一对"；并排之后标签只剩
    /// 「暗底」「亮底」，读起来是"这个元素在两个底上的颜色"。
    Colors(ColorPair),
}

/// 并排的两个颜色格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorPair {
    /// 行的稳定 ID（给前端做 key，不是控件 ID）。
    pub id: String,
    /// 行标题，例如「正常态指示条」。
    pub label: String,
    /// 暗底那一格。
    pub dark: Field,
    /// 亮底那一格。
    pub light: Field,
    /// 可选的行内透明度滑块（四种图标背景才有）。
    ///
    /// 放在同一行里是用户指定的：滑块与颜色属于同一个元素，分两行会让
    /// 用户误以为它是独立设置。
    pub alpha: Option<Field>,
}

impl ColorPair {
    /// 造一行两格（不带透明度滑块）。
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, dark: Field, light: Field) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            dark,
            light,
            alpha: None,
        }
    }

    /// 附带一个行内透明度滑块。
    #[must_use]
    pub fn with_alpha(mut self, alpha: Field) -> Self {
        self.alpha = Some(alpha);
        self
    }
}

impl Row {
    /// 这一行用到的控件 ID（去重、测试与"每个控件都能反查"都用它）。
    #[must_use]
    pub fn ids(&self) -> Vec<&ItemId> {
        match self {
            Self::Toggle(t) => vec![&t.id],
            Self::Field(f) => vec![&f.id],
            Self::Colors(p) => {
                let mut ids = vec![&p.dark.id, &p.light.id];
                if let Some(alpha) = &p.alpha {
                    ids.push(&alpha.id);
                }
                ids
            }
        }
    }
}

impl Group {
    /// 造一个组。
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>, rows: Vec<Row>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            rows,
        }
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
    /// 这一节的设置是否全部等于默认值。前端据此把「恢复默认设置」置灰。
    pub at_defaults: bool,
}

impl SectionContent {
    /// 造一份节内容。默认按"已等于默认值"处理，装配点改过设置再显式覆盖。
    #[must_use]
    pub fn new(id: SectionId, groups: Vec<Group>) -> Self {
        Self {
            id,
            groups,
            at_defaults: true,
        }
    }

    /// 标记这一节是否已经等于默认值。
    #[must_use]
    pub fn at_defaults(mut self, at_defaults: bool) -> Self {
        self.at_defaults = at_defaults;
        self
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
    /// 这一节的设置是否全部等于默认值。前端据此把「恢复默认设置」置灰。
    pub at_defaults: bool,
}

/// 窗口看到的全部数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    /// 产品信息。
    pub product: ProductInfo,
    /// 按 [`SectionId::ALL`] 顺序排好的节。
    pub sections: Vec<Section>,
    /// 窗口的强调色：`orange` / `pink` / `green` / `blue` / `purple`。
    ///
    /// 只在主题=`custom` 时生效；其余主题下前端用 `system`（系统风格）。
    /// 前端只把它写成根元素上的 `data-accent`，配色全在样式表里。
    /// 窗口层不知道"为什么是这个色"，只知道"这一套窗口用哪个强调色"。
    pub accent: String,
    /// 窗口主题：`follow` / `light` / `dark` / `custom`。
    ///
    /// 前端按它决定 `data-theme`：`follow` 时用 `prefers-color-scheme` 解析成
    /// 实际明暗；`custom` 固定浅色底、强调色取 [`Self::accent`]；
    /// 另两档直接锁定。窗口层不认识"系统主题"这类概念。
    pub theme: String,
}

/// 没指定时的强调色。
pub const DEFAULT_ACCENT: &str = "orange";

/// 没指定时的明暗：跟随系统。
pub const DEFAULT_THEME: &str = "follow";

impl Model {
    /// 换一个强调色。装配点用它把用户的选择带进窗口。
    #[must_use]
    pub fn with_accent(mut self, accent: impl Into<String>) -> Self {
        self.accent = accent.into();
        self
    }

    /// 换一个明暗偏好。装配点用它把用户的选择带进窗口。
    #[must_use]
    pub fn with_theme(mut self, theme: impl Into<String>) -> Self {
        self.theme = theme.into();
        self
    }

    /// 按 ID 找开关（跨全部节）。命令校验与测试都用它。
    #[must_use]
    pub fn toggle(&self, id: &ItemId) -> Option<&Toggle> {
        self.sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.rows.iter())
            .find_map(|row| match row {
                Row::Toggle(t) if &t.id == id => Some(t),
                _ => None,
            })
    }

    /// 按 ID 找字段（跨全部节）。
    #[must_use]
    pub fn field(&self, id: &ItemId) -> Option<&Field> {
        self.sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.rows.iter())
            .find_map(|row| match row {
                Row::Field(f) if &f.id == id => Some(f),
                Row::Colors(p) if &p.dark.id == id => Some(&p.dark),
                Row::Colors(p) if &p.light.id == id => Some(&p.light),
                Row::Colors(p) if p.alpha.as_ref().is_some_and(|a| &a.id == id) => p.alpha.as_ref(),
                _ => None,
            })
    }

    /// 全部控件 ID，按界面顺序。测试用它断言"每个控件都能被装配点认出来"。
    #[must_use]
    pub fn item_ids(&self) -> Vec<&ItemId> {
        self.sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.rows.iter())
            .flat_map(Row::ids)
            .collect()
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
        let matched = content.iter().find(|c| c.id == id);
        let mut groups = matched.map(|c| c.groups.clone()).unwrap_or_default();
        let at_defaults = matched.is_none_or(|c| c.at_defaults);

        for group in &mut groups {
            // 开关与字段共用一个命名空间：ID 撞了就说明装配点搞错了，
            // 留先出现的那个，另一个悄悄丢掉——界面上不能出现两个同 ID 的控件。
            group.rows.retain(|row| {
                let ids = row.ids();
                if ids.iter().any(|id| seen.contains(id)) {
                    return false;
                }
                seen.extend(ids.into_iter().cloned());
                true
            });
        }
        // 去重后可能整组空了，空组不显示（用户看到一张没有控件的卡片只会困惑）。
        groups.retain(|g| !g.rows.is_empty());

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
            at_defaults,
        });
    }

    Model {
        product,
        sections,
        accent: DEFAULT_ACCENT.to_string(),
        theme: DEFAULT_THEME.to_string(),
    }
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
    /// 为一个路径项弹出系统「选择文件夹」对话框并改过去。
    ///
    /// 命令里不带目标路径：选哪个目录由系统对话框决定，窗口层不猜。
    PickPath {
        /// 目标路径项。
        id: ItemId,
    },
    /// 把某一节的全部项目恢复成出厂默认值。
    ///
    /// 只重置这一节；其它节一个字节都不动。命令里带的是**节**而不是控件清单，
    /// 因为"这一节有哪些默认值"属于装配点，窗口层不该知道。
    ResetSection {
        /// 要重置的节。
        section: SectionId,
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

impl From<&str> for ItemId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl From<String> for ItemId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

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
                Row::Toggle(Toggle::new(id("unmerge"), "合并任务栏图标", true)),
                Row::Toggle(Toggle::new(id("hide-labels"), "隐藏标签", false)),
            ],
        )]
    }

    fn color_groups() -> Vec<Group> {
        vec![Group::new("mode", "取色方式", vec![])]
    }

    /// 每节的 `atDefaults` 原样带到成品里；没有内容的节按"已是默认"处理。
    #[test]
    fn assemble_carries_section_default_state() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                ..Capabilities::none()
            },
            vec![SectionContent::new(SectionId::Taskbar, taskbar_groups()).at_defaults(false)],
        );
        let taskbar = model
            .sections
            .iter()
            .find(|s| s.id == SectionId::Taskbar)
            .expect("任务栏节必须存在");
        assert!(!taskbar.at_defaults);
        let about = model
            .sections
            .iter()
            .find(|s| s.id == SectionId::About)
            .expect("关于节必须存在");
        assert!(about.at_defaults, "没有内容的节按已是默认处理");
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
            vec![SectionContent::new(SectionId::Taskbar, taskbar_groups())],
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

    /// 「关于」可以关掉：栏匠的功能窗口只要功能，不要版本与许可。
    #[test]
    fn about_section_can_be_disabled() {
        let model = assemble(
            product(),
            Capabilities {
                taskbar: true,
                about: false,
                ..Capabilities::none()
            },
            vec![SectionContent::new(SectionId::Taskbar, taskbar_groups())],
        );
        assert_eq!(
            model.sections.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![SectionId::Taskbar],
            "关掉「关于」后不能再出现它"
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
                SectionContent::new(SectionId::Taskbar, taskbar_groups()),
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
            appearance: false,
            app: true,
            about: true,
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
                appearance: false,
                app: true,
                about: true,
            },
            vec![
                SectionContent::new(SectionId::Taskbar, taskbar_groups()),
                SectionContent::new(
                    SectionId::App,
                    vec![Group::new(
                        "dup",
                        "重复",
                        vec![Row::Toggle(Toggle::new(id("unmerge"), "不该出现", false))],
                    )],
                ),
            ],
        );
        let count = model
            .sections
            .iter()
            .flat_map(|s| s.groups.iter())
            .flat_map(|g| g.rows.iter())
            .filter(|row| matches!(row, Row::Toggle(t) if t.id == id("unmerge")))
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
            vec![SectionContent::new(SectionId::Taskbar, taskbar_groups())],
        );
        let value = serde_json::to_value(&model).expect("Model 必须可序列化");

        assert_eq!(value["product"]["name"], "栏匠 BarWright");
        assert_eq!(value["product"]["version"], "0.4.0");
        assert_eq!(value["accent"], "orange");
        assert_eq!(value["theme"], "follow", "默认明暗必须跟随系统");
        assert_eq!(value["sections"][0]["id"], "taskbar");
        assert_eq!(value["sections"][0]["title"], "任务栏图标");
        assert!(
            value["sections"][0]["subtitle"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "每一节都要有非空副标题，否则页面标题下面会空一行"
        );
        assert_eq!(value["sections"][0]["groups"][0]["id"], "behaviour");
        assert_eq!(
            value["sections"][0]["groups"][0]["title"], "行为",
            "每张卡片都要有子标题"
        );
        assert!(
            value["sections"][0]["groups"][0].get("note").is_none(),
            "小字说明已移除，模型里不该再有 note 字段"
        );
        // 行是带标签的联合体：前端按 `kind` 分支渲染，所以 kind 必须在最外层。
        let row = &value["sections"][0]["groups"][0]["rows"][0];
        assert_eq!(row["kind"], "toggle");
        assert_eq!(row["id"], "unmerge");
        assert_eq!(row["on"], true);
        assert_eq!(row["available"], true);
        // 可选字段也必须出现（值为 null），前端才不用区分"键不存在"和"值为空"。
        assert!(row.get("hint").is_some(), "hint 键必须存在");
        assert!(
            row.get("unavailableReason").is_some(),
            "unavailableReason 键必须存在"
        );
        assert!(
            row.get("enabledWhen").is_some(),
            "enabledWhen 键必须存在（None 也要序列化为 null）"
        );
        // `choiceWhen` 只属于非布尔控件，形状在 `field.rs` 的测试里锁定。
        assert_eq!(row["label"], "合并任务栏图标");
    }

    /// 开关也支持 `choiceWhen` 联动（灰显但不隐藏），字段名与 Field 一致。
    #[test]
    fn toggle_choice_when_serializes() {
        let toggle = Toggle::new(id("region-icons"), "图标区", true)
            .enabled_when_choice("color.mode", "per-region");
        let value = serde_json::to_value(&toggle).expect("开关必须可序列化");
        assert_eq!(value["choiceWhen"][0]["id"], "color.mode");
        assert_eq!(value["choiceWhen"][0]["value"], "per-region");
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

    /// 更新状态的字段名就是前端读的名字；可选字段也必须出现（值为 null）。
    #[test]
    fn update_info_json_shape_is_stable() {
        let info = UpdateInfo {
            state: String::from("available"),
            current: String::from("0.3.0"),
            latest: Some(String::from("0.4.0")),
            installed: true,
            note: Some(String::from("发现新版本 v0.4.0。")),
            notes: Some(String::from("修复若干问题")),
            can_install: true,
        };
        let value = serde_json::to_value(&info).expect("更新状态必须可序列化");
        assert_eq!(value["state"], "available");
        assert_eq!(value["current"], "0.3.0");
        assert_eq!(value["latest"], "0.4.0");
        assert_eq!(value["installed"], true);
        assert_eq!(value["canInstall"], true);
        assert!(value.get("note").is_some(), "note 键必须存在");
        assert_eq!(value["notes"], "修复若干问题");

        let idle = UpdateInfo {
            state: String::from("idle"),
            current: String::from("0.3.0"),
            latest: None,
            installed: false,
            note: None,
            notes: None,
            can_install: false,
        };
        let value = serde_json::to_value(&idle).expect("序列化");
        assert!(value["latest"].is_null(), "没有新版时 latest 为 null");
        assert!(value["note"].is_null(), "没有说明时 note 为 null");
        assert!(value["notes"].is_null(), "没有更新内容时 notes 为 null");
    }

    /// 选路径的命令形状：`{"kind":"pickPath","id":"app.data-dir"}`。
    #[test]
    fn pick_path_command_json_shape_is_stable() {
        let cmd = UiCommand::PickPath {
            id: id("app.data-dir"),
        };
        let value = serde_json::to_value(&cmd).expect("命令必须可序列化");
        assert_eq!(value["kind"], "pickPath");
        assert_eq!(value["id"], "app.data-dir");
        let back: UiCommand = serde_json::from_value(value).expect("命令必须可反序列化");
        assert_eq!(back, cmd);
    }

    /// 恢复默认的命令形状：`{"kind":"resetSection","section":"app"}`。
    #[test]
    fn reset_section_command_json_shape_is_stable() {
        let cmd = UiCommand::ResetSection {
            section: SectionId::App,
        };
        let value = serde_json::to_value(&cmd).expect("命令必须可序列化");
        assert_eq!(value["kind"], "resetSection");
        assert_eq!(value["section"], "app");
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
                appearance: false,
                app: true,
                about: true,
            },
            vec![SectionContent::new(SectionId::Taskbar, taskbar_groups())],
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
