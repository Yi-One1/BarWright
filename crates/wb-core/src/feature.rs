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
/// 不用 `bool`：`false` 说不清"为什么不可用"，而对阶段一的栏匠来说，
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
}
