//! 「任务栏按钮不合并 + 隐藏标签」功能（栏匠 BarWright）。
//!
//! # 本模块将来的实现路径，与着色**不同级**
//!
//! 随影的着色只改 XAML 的**视觉属性**（画刷/前景色）：注入 explorer 之后拿到
//! `IVisualTreeService`，`SetProperty` 就完事，进程崩了任务栏也只是颜色不对，
//! 失败域被限制在"视觉"里。
//!
//! 「不合并 + 隐藏标签」不一样，它有两个可能的实现路线，**都超出改属性的范畴**：
//!
//! 1. **explorer 二进制补丁**：改 `TaskbandHWND` 的合并策略判定处（`IsPinned` /
//!    窗口组聚合逻辑）。explorer 版本一变，偏移全变；补丁错位会直接崩 explorer，
//!    用户看到的是整个桌面重启。
//! 2. **函数 hook**：在 explorer 进程内 hook 聚合/布局函数，改变分组与标签可见性。
//!    与补丁同样受版本影响，且 hook 期间的任何未捕获异常都会带走宿主进程。
//!
//! 因此在架构约束上：
//!
//! * **必须独立载荷**：不能与着色的注入载荷共用一个 DLL，否则定位失败会连带把着色一起弄挂；
//! * **必须独立失败域**：本功能失败时着色照常工作，反之亦然；
//! * **必须默认关闭**：装好不等于启用，用户显式打开才生效，且要能一键关回原状。
//!
//! # 阶段一状态
//!
//! 只落地契约（[`Feature`] 的四个方法），不接线、不加载、不碰 explorer。
//! [`GlomFeature::availability`] 恒为 [`Availability::Unsupported`]，
//! 产品界面据此把开关置灰并显示原因。
//!
//! 阶段一 [`Feature::settings`] 返回空切片——这个功能目前**没有设置项**
//! （不合并 / 隐藏标签都是开关本身，没有可调参数）。
//! **阶段二接入时返回真实的设置项登记**（如「按窗口类型分别处理」「仅对固定窗口生效」
//! 这类开关，会以 [`wb_core::feature::SettingSpec`] 登记键与中英标签）。

#![warn(missing_docs)]

use wb_core::feature::{Availability, Feature, SettingSpec};

/// 「不合并与隐藏标签」功能。
///
/// 零尺寸标记类型：构造它没有副作用，也不代表功能可用——是否可用一律问
/// [`Feature::availability`]。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GlomFeature;

impl GlomFeature {
    /// 阶段二之前不可用的原因，界面与 `--status` 共用这一句。
    pub const UNSUPPORTED_REASON: &'static str = "需要 explorer 二进制补丁，阶段二实现";

    /// 构造一个功能句柄（等同 `GlomFeature`，为调用方写法统一）。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Feature for GlomFeature {
    fn id(&self) -> &'static str {
        "glom"
    }

    fn display_name(&self) -> &'static str {
        "不合并与隐藏标签"
    }

    fn availability(&self) -> Availability {
        Availability::Unsupported(Self::UNSUPPORTED_REASON)
    }

    /// 阶段一**没有设置项**：不合并 / 隐藏标签本身就是开关，没有可调参数。
    ///
    /// 阶段二接入时在这里返回真实的设置项登记
    /// （[`wb_core::feature::SettingSpec`] 的静态切片）。
    fn settings(&self) -> &'static [SettingSpec] {
        &[]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_stable_snake_case() {
        // id 进配置 key 与日志，不随文案改动；改了等于用户配置失效。
        assert_eq!(GlomFeature.id(), "glom");
    }

    #[test]
    fn display_name_is_the_user_facing_chinese_name() {
        assert_eq!(GlomFeature.display_name(), "不合并与隐藏标签");
    }

    #[test]
    fn availability_is_unsupported_with_reason_in_phase_one() {
        assert_eq!(
            GlomFeature.availability(),
            Availability::Unsupported(GlomFeature::UNSUPPORTED_REASON)
        );
        // 原因必须能被界面直接显示，且不能是空壳占位文案。
        let reason = GlomFeature.availability().describe();
        assert!(
            reason.contains("explorer"),
            "原因需说明改动的是什么：{reason}"
        );
        assert!(reason.contains("阶段二"), "原因需给出何时可用：{reason}");
    }

    /// 阶段一没有设置项：不合并 / 隐藏标签本身是开关，没有可调参数。
    /// 壳按空切片渲染即可，不会多出空分组。
    #[test]
    fn settings_are_empty_in_phase_one() {
        assert!(
            GlomFeature.settings().is_empty(),
            "阶段一不应有设置项，实际：{:?}",
            GlomFeature.settings()
        );
    }

    /// 契约四项一起钉死：改 trait 的方法数或语义时，这条会第一个响。
    #[test]
    fn feature_contract_is_unchanged() {
        let f = GlomFeature;
        assert_eq!(f.id(), "glom");
        assert_eq!(f.display_name(), "不合并与隐藏标签");
        assert_eq!(
            f.availability(),
            Availability::Unsupported("需要 explorer 二进制补丁，阶段二实现")
        );
        assert!(f.settings().is_empty());
    }
}
