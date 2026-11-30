//! 「任务栏按钮不合并 + 隐藏标签」功能（栏匠 BarWright）。
//!
//! # 两条实现路径
//!
//! * **合并 / 不合并**：写系统原生设置（`HKCU\...\Explorer\Advanced\TaskbarGlomLevel`）
//!   并向所有顶层窗口广播 `WM_SETTINGCHANGE`（`"TraySettings"`），即时生效。
//!   完全走官方接口，失败域只有一行注册表值。
//! * **隐藏标签**：Windows 11 原生只提供「不合并 + 显示标签」与「合并 + 隐藏标签」
//!   两种组合，目标组合是非原生的。实测可通过 XAML 诊断接口把任务栏按钮里
//!   `LabelControl` 的 `Visibility` 写成 `Collapsed`，属于写视觉属性，与着色同级，
//!   不需要二进制补丁或函数 hook。
//!
//! # 为什么本 crate 里没有「隐藏标签」的载荷代码
//!
//! 同一 explorer 只允许**一个**实时视觉树消费者：后连接者独占增量 Add 事件流，
//! 先连接的那个只剩连接瞬间的快照。所以隐藏标签不能有自己的 DLL——它曾经有
//! （`GlomTap`），结果是与着色同时开启时 `known=0`、开关毫无反应。
//!
//! 现在隐藏标签由着色载荷 `ShadeBarTap.dll` 一并实现（见 `payload/ShadeBarTap.cpp`），
//! 意愿经共享内存下发（`wb_recolor` 的 `RuntimeCfg::hide_labels`）。本 crate 只剩
//! 注册表那一半。
//!
//! # 本模块的职责
//!
//! * [`unmerge`]：读写系统「合并任务栏按钮」等级，记录并还原用户原值；
//! * [`GlomFeature`]：对外只暴露 [`wb_core::feature::Feature`] 契约与可用性判定。
//!
//! 平台细节全部留在本 crate：`wb-core` 不认识注册表与 XAML，壳不认识本功能。

#![warn(missing_docs)]

pub mod unmerge;

use wb_core::feature::{Availability, Feature, SettingSpec};

/// 支持「从不合并」的最早内部版本：Windows 11 23H2（22631）。
///
/// 更早的版本没有原生的「从不合并」档位，写了注册表也不会产生每窗口独立按钮；
/// 因此低于这条线一律判为不可用，而不是"写了没效果"。
pub const MIN_SUPPORTED_BUILD: u32 = 22631;

/// 「不合并与隐藏标签」功能。
///
/// 零尺寸标记类型：构造它没有副作用，也不代表功能可用——是否可用一律问
/// [`Feature::availability`]。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GlomFeature;

impl GlomFeature {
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
        "任务栏图标"
    }

    /// 按当前系统内部版本判定。
    ///
    /// 读取失败（注册表被锁、键被裁剪）时按不可用处理：本功能要改的正是
    /// 系统任务栏行为，连版本都确认不了时贸然启用风险大于收益。
    fn availability(&self) -> Availability {
        availability_for(system_build())
    }

    /// 本功能没有可调参数：两个开关本身就是功能，不登记设置项。
    ///
    /// 开关状态由装配层（`barwright-app`）的配置保存，不属于功能契约。
    fn settings(&self) -> &'static [SettingSpec] {
        &[]
    }
}

/// 纯函数：由一个内部版本号判定可用性。测试与 [`Feature::availability`] 共用。
///
/// `None` 表示读不到版本。
#[must_use]
pub fn availability_for(build: Option<u32>) -> Availability {
    match build {
        Some(b) if b >= MIN_SUPPORTED_BUILD => Availability::Ready,
        Some(_) => Availability::Unsupported("需要 Windows 11 23H2（内部版本 22631）或更高版本"),
        None => Availability::Unsupported("无法读取 Windows 内部版本，暂不启用"),
    }
}

/// 读当前系统内部版本号（`HKLM\...\CurrentVersion\CurrentBuildNumber`，REG_SZ）。
#[must_use]
pub fn system_build() -> Option<u32> {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WOW64_64KEY, REG_SZ,
    };

    let mut key = HKEY::default();
    // SAFETY: 静态子键名；写入的句柄在本函数内关闭。
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut key,
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }

    let mut kind = REG_SZ;
    let mut buf = [0u16; 64];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: buf 足够容纳构建号文本；len 以字节为单位。
    let rc = unsafe {
        RegQueryValueExW(
            key,
            w!("CurrentBuildNumber"),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    // SAFETY: key 由上面的 RegOpenKeyExW 打开。
    unsafe {
        let _ = RegCloseKey(key);
    }
    if rc != ERROR_SUCCESS || kind != REG_SZ {
        return None;
    }
    let units = (len as usize / 2).min(buf.len());
    let text = String::from_utf16_lossy(&buf[..units]);
    text.trim_matches('\0').trim().parse().ok()
}

/// 本功能的状态文件目录：`%LOCALAPPDATA%\<产品数据目录>\`。
///
/// 与壳的配置目录同一处，但本 crate 不依赖壳，故按身份常量自行拼接；
/// 取不到 `LOCALAPPDATA` 时回退当前目录（与壳的 A-11 策略一致）。
pub(crate) fn data_dir() -> std::path::PathBuf {
    let name = wb_core::identity::current().data_dir;
    match std::env::var_os("LOCALAPPDATA") {
        Some(base) => std::path::PathBuf::from(base).join(name),
        None => std::path::PathBuf::from(".").join(name),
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
        assert_eq!(GlomFeature.display_name(), "任务栏图标");
    }

    /// 23H2（22631）起才有原生「从不合并」；低一版必须拒绝并说明原因。
    #[test]
    fn availability_follows_internal_build() {
        assert_eq!(availability_for(Some(22631)), Availability::Ready);
        assert_eq!(availability_for(Some(26300)), Availability::Ready);
        assert_eq!(
            availability_for(Some(22621)),
            Availability::Unsupported(
                "需要 Windows 11 23H2（内部版本 22631）或更高版本"
            )
        );
        let reason = availability_for(Some(19045)).describe();
        assert!(reason.contains("23H2"), "原因需给出所需版本：{reason}");
    }

    /// 读不到版本时不猜测，直接拒绝并给出可显示的原因。
    #[test]
    fn unknown_build_is_unsupported_with_reason() {
        let a = availability_for(None);
        assert!(!a.is_ready());
        assert!(a.describe().contains("内部版本"), "{}", a.describe());
    }

    /// 本机版本读取必须给出一个合理的 Windows 11 构建号（≥ 22000）。
    ///
    /// 这是唯一依赖真实注册表的用例：读不到就失败，提示实现或权限有问题。
    #[test]
    fn system_build_is_readable_on_windows() {
        let build = system_build().expect("必须能从注册表读出内部版本号");
        assert!(build >= 22000, "内部版本号不合理：{build}");
    }

    /// 没有可调参数：壳按空切片渲染，不会多出空分组。
    #[test]
    fn settings_are_empty() {
        assert!(GlomFeature.settings().is_empty());
    }

    /// 契约四项一起钉死：改 trait 的方法数或语义时，这条会第一个响。
    #[test]
    fn feature_contract_is_unchanged() {
        let f = GlomFeature;
        assert_eq!(f.id(), "glom");
        assert_eq!(f.display_name(), "任务栏图标");
        assert!(f.settings().is_empty());
    }
}
