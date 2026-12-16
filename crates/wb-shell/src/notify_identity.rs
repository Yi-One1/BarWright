//! 系统通知的归属身份：让 Windows 11 的托盘气泡 toast 用产品自己的名字与图标。
//!
//! # 为什么需要它
//!
//! `Shell_NotifyIcon` 的气泡在 Windows 11 会变成一条 toast。进程没有显式
//! AppUserModelID 时，shell 会临时生成 `NotifyIconGeneratedAumid_*`，并把图标
//! 快照到 `%TEMP%`；快照被清理或首次生成失败时，通知归属区（左上角的应用图标）
//! 会退化成反色的深底图标，与产品自己的白底图标不一致。
//!
//! 这里在启动时做三件事（全部尽力而为，失败不阻塞启动）：
//!
//! 1. `SetCurrentProcessExplicitAppUserModelID(app_id)` 绑定产品身份；
//! 2. 把内嵌的产品 PNG 写进数据目录（稳定路径，不随 `%TEMP%` 清理）；
//! 3. 写 `HKCU\Software\Classes\AppUserModelId\<app_id>` 的 `DisplayName` +
//!    `IconUri`，让 shell 按产品身份显示名称与图标。
//!
//! 两个产品共用同一份 exe 图标资源（`resources/barwright.ico`），因此这里也
//! 内嵌同一份全尺寸 PNG。

use std::path::{Path, PathBuf};

use wb_core::win::to_wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_OPTION_NON_VOLATILE,
    REG_SZ, KEY_WRITE,
};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

/// 稳定图标文件名（位于产品数据目录下）。
pub const ICON_FILE_NAME: &str = "notification-icon.png";

/// 内嵌的产品图标 PNG（与 exe 的 `1 ICON` 同源）。
pub const ICON_PNG: &[u8] = include_bytes!("../../../resources/barwright-icon.png");

/// 稳定图标的落盘路径：`<数据目录>\notification-icon.png`。
#[must_use]
pub fn icon_path() -> PathBuf {
    crate::config_store::data_dir().join(ICON_FILE_NAME)
}

/// 当前用户下某 AUMID 的注册表子键。
#[must_use]
pub fn reg_subkey(app_id: &str) -> String {
    format!(r"Software\Classes\AppUserModelId\{app_id}")
}

/// 把当前进程绑定到产品通知身份（AUMID + 名称 + 稳定图标）。
///
/// `app_id` 用 [`wb_core::identity::ProductIdentity::app_id`]，`display_name`
/// 用 [`wb_core::identity::ProductIdentity::full_name`]。返回全部步骤是否成功。
#[must_use]
pub fn register(app_id: &str, display_name: &str) -> bool {
    let icon = icon_path();
    if let Some(parent) = icon.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    if std::fs::write(&icon, ICON_PNG).is_err() {
        return false;
    }
    let app_id_wide = to_wide(app_id);
    // SAFETY: app_id_wide 末尾含 NUL，且在调用期间存活。
    let aumid_ok = unsafe {
        SetCurrentProcessExplicitAppUserModelID(PCWSTR(app_id_wide.as_ptr()))
    }
    .is_ok();
    let registry_ok = write_registry(app_id, display_name, &icon);
    aumid_ok && registry_ok
}

/// 写入 `DisplayName` 与 `IconUri` 两个字符串值。
fn write_registry(app_id: &str, display_name: &str, icon: &Path) -> bool {
    let subkey = to_wide(&reg_subkey(app_id));
    let name_display = to_wide("DisplayName");
    let value_display = to_wide(display_name);
    let name_icon = to_wide("IconUri");
    let value_icon = to_wide(&icon.to_string_lossy());
    // SAFETY: 所有宽字符串均在调用期间存活且末尾含 NUL；key 只在本函数内创建与关闭。
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let display_ok = set_sz(key, &name_display, &value_display);
        let icon_ok = set_sz(key, &name_icon, &value_icon);
        let _ = RegCloseKey(key);
        display_ok && icon_ok
    }
}

/// 写一个 `REG_SZ` 值（`value` 是含末尾 NUL 的宽字符串）。
fn set_sz(key: HKEY, name: &[u16], value: &[u16]) -> bool {
    // SAFETY: u16 切片按字节视图传递，长度乘以 2，调用期间存活。
    let bytes = unsafe { std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2) };
    // SAFETY: key 有效；name 末尾含 NUL；bytes 为 value 的完整字节视图（含 NUL）。
    unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes)) == ERROR_SUCCESS }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aumid_registry_key_is_under_current_user_classes() {
        assert_eq!(
            reg_subkey("Yi-One1.BarWright"),
            r"Software\Classes\AppUserModelId\Yi-One1.BarWright"
        );
        assert_eq!(
            reg_subkey("Yi-One1.ShadeBar"),
            r"Software\Classes\AppUserModelId\Yi-One1.ShadeBar"
        );
    }

    #[test]
    fn embedded_notification_icon_is_a_png() {
        assert!(ICON_PNG.len() > 1000);
        assert_eq!(&ICON_PNG[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(ICON_FILE_NAME, "notification-icon.png");
        assert!(icon_path().ends_with(ICON_FILE_NAME));
    }
}