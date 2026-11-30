//! 功能契约：一族产品共享"有哪些功能、现在能不能用"的最小接口。
//!
//! # 为什么放在 `wb-core` 而不是某个功能 crate
//!
//! 第 N 个功能不应该依赖第 1 个功能。如果 [`Feature`] 放在 `wb-glom`，那么将来
//! 的 `wb-xxx` 就得 `use wb_glom::Feature`，功能的依赖图会退化成一条链。
//! 契约下沉到核心库后，每个功能 crate 只依赖 `wb-core`，彼此零依赖。
//!
//! # 一个功能的三种状态
//!
//! 现在的 [`Availability`] 只有两种：可用、不可用（带原因）。
//! 「不可用」必须带**面向人的原因**而不是 `false`，因为产品阶段一大量功能是
//! "已经列在界面上、但还没接线"——用户看到的是灰掉的开关加一行说明，
//! 而不是开关点了没反应。

/// 功能的可用性。
///
/// 不用 `bool`：`false` 说不清"为什么不可用"，而对阶段一的产品来说，
/// 几乎每个功能都是"暂不可用 + 一句解释"，那句解释必须能直接显示给用户。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// 可用。
    Ready,
    /// 暂不可用，附一句面向人的中文原因（直接上界面，不写代码术语之外的占位文案）。
    Unsupported(&'static str),
}

impl Availability {
    /// 是否可用。仅用于需要布尔判断的场合；要展示原因时请用 `match`。
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    /// 面向人的一行描述：可用时 `"可用"`，不可用时原样返回原因。
    ///
    /// 界面与 `--status` 输出共用同一份文案，避免两处各写一套。
    #[must_use]
    pub fn describe(&self) -> &'static str {
        match self {
            Self::Ready => "可用",
            Self::Unsupported(reason) => reason,
        }
    }
}

/// 一条设置项的登记信息。
///
/// 阶段一**只登记键与中英标签**：值类型、默认值、取值范围、迁移策略留到阶段二
/// 随配置分表（`wb-shell` 的 `SettingDef` / `Store`）一起定。
///
/// 为什么现在就把这个类型定下来：设置项是功能与壳之间唯一的交界面，
/// 契约形状一旦有三个实现再改就要动三个 crate；现在只有一个实现
/// （`wb-glom`），成本最低。
///
/// 这里刻意**不出现**值类型、`Config`、窗口或 UI 类型：`Feature` 只能依赖
/// `wb-core`，功能 crate 不得反向依赖壳（docs/00-repo-layout.md §2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingSpec {
    /// 稳定键（小写下划线，落盘与日志用，不随文案变化）。
    pub key: &'static str,
    /// 中文标签（界面显示用，可随文案调整）。
    pub label_zh: &'static str,
    /// 英文标签（界面显示用，可随文案调整）。
    pub label_en: &'static str,
}

/// 一个可开关的产品功能。
///
/// 实现者通常是 `wb-<功能名>` crate 里的零尺寸结构体；构造它不产生任何副作用，
/// 真正的平台接线由产品 exe 在确认 [`Feature::availability`] 为
/// [`Availability::Ready`] 之后再做。
pub trait Feature {
    /// 稳定的功能标识（小写下划线，用于配置 key 与日志，不随文案变化）。
    fn id(&self) -> &'static str;
    /// 界面上显示的功能名（中文，可随文案调整）。
    fn display_name(&self) -> &'static str;
    /// 当前能否使用；不可用时必须给出原因。
    fn availability(&self) -> Availability;
    /// 本功能提供的设置项。阶段一仅用于登记，阶段二由壳统一渲染与落盘。
    ///
    /// 阶段一没有任何功能带设置项，故各实现返回空切片。键必须全局唯一
    /// （落盘时按 `<功能 id>.<设置 key>` 组织，重名会互相覆盖）。
    fn settings(&self) -> &'static [SettingSpec];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_flags_match() {
        assert!(Availability::Ready.is_ready());
        assert!(!Availability::Unsupported("原因").is_ready());
        assert_eq!(Availability::Ready.describe(), "可用");
        assert_eq!(
            Availability::Unsupported("需要补丁").describe(),
            "需要补丁",
            "不可用原因必须原样透出，界面才能直接显示"
        );
    }

    /// 一个只用于测试的实现，用来验证契约本身可用。
    struct DummyFeature;

    impl Feature for DummyFeature {
        fn id(&self) -> &'static str {
            "dummy"
        }
        fn display_name(&self) -> &'static str {
            "测试功能"
        }
        fn availability(&self) -> Availability {
            Availability::Ready
        }
        fn settings(&self) -> &'static [SettingSpec] {
            const SPECS: [SettingSpec; 2] = [
                SettingSpec {
                    key: "alpha",
                    label_zh: "甲",
                    label_en: "Alpha",
                },
                SettingSpec {
                    key: "beta",
                    label_zh: "乙",
                    label_en: "Beta",
                },
            ];
            &SPECS
        }
    }

    #[test]
    fn settings_are_registrable_and_readable() {
        let f = DummyFeature;
        let specs = f.settings();
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].key, "alpha");
        assert_eq!(specs[0].label_zh, "甲");
        assert_eq!(specs[0].label_en, "Alpha");
        assert_eq!(specs[1].key, "beta");
    }

    /// 设置项键必须唯一：落盘按 `<功能 id>.<key>` 组织，重名会互相覆盖。
    /// 契约只能"要求"，不能强制——所以这条测试同时是给实现者的示范。
    #[test]
    fn setting_keys_must_be_unique() {
        let specs = DummyFeature.settings();
        let mut keys: Vec<&str> = specs.iter().map(|s| s.key).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), total, "设置项键重复了：{keys:?}");
    }

    /// 设置项键必须是小写下划线，且非空——它要进落盘文件名与日志。
    #[test]
    fn setting_keys_are_snake_case_and_non_empty() {
        for spec in DummyFeature.settings() {
            assert!(!spec.key.is_empty(), "设置项键不得为空");
            assert!(
                spec.key
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "设置项键必须是小写下划线：{}",
                spec.key
            );
        }
    }
}
