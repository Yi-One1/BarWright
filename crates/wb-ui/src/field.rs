//! 开关之外的控件：数值（滑块）、颜色、下拉、路径。
//!
//! # 为什么不把开关也塞进同一个类型
//!
//! 开关是布尔、可以"设为"、可以在灰显时只显示原因；数值/颜色/下拉各有取值范围与
//! 选项集。硬合成一个 `Item { kind }` 会让每个读取点都写一遍 `match`，而开关是
//! 绝对多数——那笔税要由所有调用方常年支付。
//!
//! 所以分成两个平行概念：**开关**（[`crate::model::Toggle`]）与**字段**（[`Field`]），
//! 排布由 [`crate::model::Row`] 决定（顺序即显示顺序）。代价是每条命令各有一个
//! 变体（见 [`crate::model::UiCommand`]），收益是两侧都不用为对方的形状写分支。

use serde::{Deserialize, Serialize};

use crate::model::ItemId;

/// 一个非布尔控件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Control {
    /// 整数滑块。`unit` 是显示用的后缀（`"ms"`、`"%"`、空串）。
    Number {
        /// 当前值。
        value: i64,
        /// 下限（含）。
        min: i64,
        /// 上限（含）。
        max: i64,
        /// 步长。
        step: i64,
        /// 后缀，空串表示不带单位。
        unit: String,
        /// 显示时的除数（例如毫秒显示为秒时是 1000）。
        scale: i64,
        /// 显示时保留的小数位。
        decimals: u8,
    },
    /// 颜色。`0xAARRGGBB`——与 `wb-core` 的落盘口径一致，前端只负责拆成 `#rrggbb`。
    Color {
        /// 当前颜色。
        argb: u32,
    },
    /// 下拉。
    Choice {
        /// 当前选中的 `value`。
        value: String,
        /// 可选值，按显示顺序。
        options: Vec<ChoiceOption>,
    },
    /// 磁贴选项：语义与 [`Self::Choice`] 完全一致（从 N 项里选一项、命令仍是
    /// `SetChoice`），只是界面画成一排带预览缩略图的按钮。
    ///
    /// 单独一个变体而不是给 `Choice` 加"样式"字段：窗口层按控件种类决定怎么画，
    /// 塞一个样式字符串会让"这是数据还是外观"从此说不清。
    Tiles {
        /// 当前选中的 `value`。
        value: String,
        /// 可选值，按显示顺序（横排从左到右）。
        options: Vec<ChoiceOption>,
    },
    /// 分段控件：2~4 个短选项横向平铺，一次点中，不用展开。
    ///
    /// 语义与 [`Self::Choice`] 完全一致（命令仍是 `SetChoice`），只是画法不同——
    /// 与 [`Self::Tiles`] 同一条规矩：控件种类只决定怎么画，不新增命令。
    /// 选项多于 4 个或文案较长时继续用下拉，否则一排按钮会挤成一条缝。
    Segmented {
        /// 当前选中的 `value`。
        value: String,
        /// 可选值，按显示顺序（横排从左到右）。
        options: Vec<ChoiceOption>,
    },
    /// 路径。前端只读展示，并提供「打开」与「更改…」两个按钮。
    ///
    /// 窗口层不知道这是"数据目录"还是别的路径——选完之后的落地由装配点负责。
    Path {
        /// 当前路径。
        value: String,
    },
}

impl Control {
    /// 人读的种类名。命令类型不匹配时用它报错，避免只说"参数不对"。
    #[must_use]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Number { .. } => "数值",
            Self::Color { .. } => "颜色",
            Self::Choice { .. } => "下拉",
            Self::Tiles { .. } => "磁贴",
            Self::Segmented { .. } => "分段",
            Self::Path { .. } => "路径",
        }
    }
}

/// 下拉里的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceOption {
    /// 稳定值（落盘用，不随文案变化）。
    pub value: String,
    /// 显示文案。
    pub label: String,
}

impl ChoiceOption {
    /// 造一项。
    #[must_use]
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// 「某个下拉当前等于某个值」的条件。
///
/// 用在"强调色只在主题=自定义时可编辑"这类联动上：界面按它灰显，不隐藏。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceCondition {
    /// 被观察的下拉控件 ID。
    pub id: ItemId,
    /// 期望的当前值。
    pub value: String,
}

impl ChoiceCondition {
    /// 造一个条件。
    #[must_use]
    pub fn new(id: impl Into<ItemId>, value: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
        }
    }
}

/// 一个非布尔设置项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// 稳定 ID，与开关共用同一个命名空间（[`ItemId`]）。
    pub id: ItemId,
    /// 标题。
    pub label: String,
    /// 副标题。
    pub hint: Option<String>,
    /// 现在能不能改。
    pub available: bool,
    /// 不可用的原因；`available == false` 时必有值。
    pub unavailable_reason: Option<String>,
    /// 只有这个开关打开时才**显示**。`None` = 一直显示。
    ///
    /// 用在"某区的参数"上：区关掉了，它的起点与宽度留着只会让人以为还能调。
    /// 注意只影响**显示**，值仍然照常保存——重开该区时用户不必再调一遍。
    pub visible_when: Option<ItemId>,
    /// 只有这些开关全部打开时才**可操作**（灰显但保持可见）。空 = 不受影响。
    ///
    /// 与 [`Self::visible_when`] 的区别：这个不隐藏，只禁用。总开关关闭时，
    /// 其下所有项都靠它灰显——用户看得见现状，但点不动。
    pub enabled_when: Vec<ItemId>,
    /// 只有这些下拉**当前值都等于指定值**时才可操作（灰显但保持可见）。
    ///
    /// 与 [`Self::enabled_when`] 互补：那个看开关的开/关，这个看另一个下拉选到了
    /// 哪一项。「强调色只在主题=自定义时可编辑」用的就是它。
    pub choice_when: Vec<ChoiceCondition>,
    /// 是否隐藏左侧标签（只藏字，不丢语义）。
    ///
    /// 「外观」卡片里那行主题磁贴用得到：卡片标题已经写着「主题」，行里再写一遍是重复。
    /// `label` 仍保留给读屏与命令报错用，前端的 `aria-label` 也还指着它。
    pub hide_label: bool,
    /// 控件本体。
    pub control: Control,
}

impl Field {
    fn base(id: ItemId, label: impl Into<String>, control: Control) -> Self {
        Self {
            id,
            label: label.into(),
            hint: None,
            available: true,
            unavailable_reason: None,
            visible_when: None,
            enabled_when: Vec::new(),
            choice_when: Vec::new(),
            hide_label: false,
            control,
        }
    }

    /// 指定"只有这个开关打开时才显示"。
    #[must_use]
    pub fn shown_when(mut self, toggle: impl Into<ItemId>) -> Self {
        self.visible_when = Some(toggle.into());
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

    /// 整数滑块。
    #[must_use]
    pub fn number(
        id: ItemId,
        label: impl Into<String>,
        value: i64,
        min: i64,
        max: i64,
        step: i64,
        unit: impl Into<String>,
    ) -> Self {
        Self::base(
            id,
            label,
            Control::Number {
                // 构造时就把越界值收进范围：界面不该显示一个拖不到的值。
                value: value.clamp(min, max),
                min,
                max,
                step: step.max(1),
                unit: unit.into(),
                scale: 1,
                decimals: 0,
            },
        )
    }

    /// 显示换算：内部值仍是原始整数（如毫秒），界面按 `scale` 折算并保留小数。
    #[must_use]
    pub fn with_scale(mut self, scale: i64, decimals: u8) -> Self {
        if let Control::Number {
            scale: current,
            decimals: digits,
            ..
        } = &mut self.control
        {
            *current = scale.max(1);
            *digits = decimals;
        }
        self
    }

    /// 颜色。
    #[must_use]
    pub fn color(id: ItemId, label: impl Into<String>, argb: u32) -> Self {
        Self::base(id, label, Control::Color { argb })
    }

    /// 下拉。
    #[must_use]
    pub fn choice(
        id: ItemId,
        label: impl Into<String>,
        value: impl Into<String>,
        options: Vec<ChoiceOption>,
    ) -> Self {
        Self::base(
            id,
            label,
            Control::Choice {
                value: value.into(),
                options,
            },
        )
    }

    /// 磁贴选项（与 [`Self::choice`] 同一套命令，只是画成一排带预览的按钮）。
    #[must_use]
    pub fn tiles(
        id: ItemId,
        label: impl Into<String>,
        value: impl Into<String>,
        options: Vec<ChoiceOption>,
    ) -> Self {
        Self::base(
            id,
            label,
            Control::Tiles {
                value: value.into(),
                options,
            },
        )
    }

    /// 分段控件（与 [`Self::choice`] 同一套命令，只是画成一排按钮）。
    #[must_use]
    pub fn segmented(
        id: ItemId,
        label: impl Into<String>,
        value: impl Into<String>,
        options: Vec<ChoiceOption>,
    ) -> Self {
        Self::base(
            id,
            label,
            Control::Segmented {
                value: value.into(),
                options,
            },
        )
    }

    /// 隐藏左侧标签：卡片标题已经说明的事，行里不再重复一次。
    #[must_use]
    pub fn with_hidden_label(mut self) -> Self {
        self.hide_label = true;
        self
    }

    /// 路径。
    #[must_use]
    pub fn path(id: ItemId, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self::base(
            id,
            label,
            Control::Path {
                value: value.into(),
            },
        )
    }

    /// 补一行副标题。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// 标记不可用并写明原因。
    #[must_use]
    pub fn unavailable(mut self, reason: impl Into<String>) -> Self {
        self.available = false;
        self.unavailable_reason = Some(reason.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> ItemId {
        ItemId::new(name)
    }

    /// 越界值在构造时就被收进范围——界面不该显示一个拖不到的值。
    #[test]
    fn number_clamps_on_construction() {
        let f = Field::number(id("n"), "间隔", 9000, 200, 5000, 100, "ms");
        let Control::Number {
            value, min, max, ..
        } = f.control
        else {
            panic!("必须是数值控件");
        };
        assert_eq!(value, 5000, "超上限要收到上限");
        assert_eq!((min, max), (200, 5000));

        let f = Field::number(id("n"), "间隔", 1, 200, 5000, 100, "ms");
        let Control::Number { value, .. } = f.control else {
            panic!("必须是数值控件");
        };
        assert_eq!(value, 200, "低于下限要抬到下限");
    }

    /// 显示换算只影响界面，原始值不变。
    #[test]
    fn number_scale_is_display_only() {
        let f = Field::number(id("n"), "间隔", 500, 200, 5000, 100, "s").with_scale(1000, 1);
        let Control::Number {
            value,
            min,
            max,
            unit,
            scale,
            decimals,
            ..
        } = f.control
        else {
            panic!("必须是数值控件");
        };
        assert_eq!((value, min, max), (500, 200, 5000), "原始值不变");
        assert_eq!(unit, "s");
        assert_eq!((scale, decimals), (1000, 1));
    }

    /// 步长为 0 会做出一个拖不动的滑块，构造时兜到 1。
    #[test]
    fn number_step_is_never_zero() {
        let f = Field::number(id("n"), "间隔", 500, 200, 5000, 0, "ms");
        let Control::Number { step, .. } = f.control else {
            panic!("必须是数值控件");
        };
        assert_eq!(step, 1);
    }

    /// 三种控件的 JSON 形状就是前端读的形状。
    #[test]
    fn control_json_shape_is_stable() {
        let n = serde_json::to_value(Field::number(id("i"), "间隔", 500, 200, 5000, 50, "ms"))
            .expect("可序列化");
        assert_eq!(n["control"]["kind"], "number");
        assert_eq!(n["control"]["value"], 500);
        assert_eq!(n["control"]["min"], 200);
        assert_eq!(n["control"]["max"], 5000);
        assert_eq!(n["control"]["step"], 50);
        assert_eq!(n["control"]["unit"], "ms");
        assert_eq!(n["control"]["scale"], 1);
        assert_eq!(n["control"]["decimals"], 0);

        let c =
            serde_json::to_value(Field::color(id("c"), "时间颜色", 0xFF12_3456)).expect("可序列化");
        assert_eq!(c["control"]["kind"], "color");
        assert_eq!(c["control"]["argb"], 0xFF12_3456u32);

        let s = serde_json::to_value(Field::choice(
            id("s"),
            "判定粒度",
            "per-region",
            vec![
                ChoiceOption::new("per-region", "分区独立"),
                ChoiceOption::new("global", "全任务栏统一"),
            ],
        ))
        .expect("可序列化");
        assert_eq!(s["control"]["kind"], "choice");
        assert_eq!(s["control"]["value"], "per-region");
        assert_eq!(s["control"]["options"][1]["value"], "global");
        assert_eq!(s["control"]["options"][1]["label"], "全任务栏统一");

        let p = serde_json::to_value(Field::path(
            id("data-dir"),
            "数据目录",
            r"C:\Apps\BarWright\",
        ))
        .expect("可序列化");
        assert_eq!(p["control"]["kind"], "path");
        assert_eq!(p["control"]["value"], r"C:\Apps\BarWright\");
    }

    /// 下拉联动条件要出现在 JSON 里，前端才能据此灰显。
    #[test]
    fn choice_condition_json_shape_is_stable() {
        let field = Field::choice(
            id("appearance.accent"),
            "主题色",
            "pink",
            vec![ChoiceOption::new("pink", "粉")],
        )
        .enabled_when_choice("appearance.theme", "custom");
        let value = serde_json::to_value(&field).expect("可序列化");
        assert_eq!(value["choiceWhen"][0]["id"], "appearance.theme");
        assert_eq!(value["choiceWhen"][0]["value"], "custom");
        // 不设条件时也必须是数组（前端不用区分"键不存在"）。
        let plain = Field::color(id("c"), "颜色", 0);
        let value = serde_json::to_value(&plain).expect("可序列化");
        assert_eq!(value["choiceWhen"], serde_json::json!([]));
    }

    /// 分段控件的 JSON 形状与下拉一致（前端按 `kind` 决定画法）；`hideLabel` 必须显式给出。
    #[test]
    fn segmented_json_shape_and_hidden_label() {
        let f = Field::segmented(
            id("close"),
            "关闭窗口时",
            "hide",
            vec![
                ChoiceOption::new("hide", "隐藏到托盘"),
                ChoiceOption::new("quit", "退出程序"),
            ],
        )
        .with_hidden_label();
        let v = serde_json::to_value(&f).expect("可序列化");
        assert_eq!(v["control"]["kind"], "segmented");
        assert_eq!(v["control"]["value"], "hide");
        assert_eq!(v["control"]["options"][1]["label"], "退出程序");
        assert_eq!(v["hideLabel"], true);
        // 默认不隐藏：普通行照常显示标题。
        let plain = serde_json::to_value(Field::color(id("c"), "颜色", 0)).expect("可序列化");
        assert_eq!(plain["hideLabel"], false);
    }

    /// 种类名要能说人话，命令类型不匹配时报错用得上。
    #[test]
    fn kind_names_are_readable() {
        assert_eq!(
            Field::number(id("n"), "x", 0, 0, 1, 1, "")
                .control
                .kind_name(),
            "数值"
        );
        assert_eq!(Field::color(id("c"), "x", 0).control.kind_name(), "颜色");
        assert_eq!(
            Field::choice(id("s"), "x", "a", vec![ChoiceOption::new("a", "A")])
                .control
                .kind_name(),
            "下拉"
        );
        assert_eq!(
            Field::segmented(id("g"), "x", "a", vec![ChoiceOption::new("a", "A")])
                .control
                .kind_name(),
            "分段"
        );
        assert_eq!(
            Field::path(id("p"), "x", r"C:\").control.kind_name(),
            "路径"
        );
    }
}
