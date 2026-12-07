//! 开机自启动：写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`。
//!
//! 做法与随影一致（见 `crates/shadebar-app/src/autostart.rs` 的说明）：
//! `HKCU` 写入不需要提权，交付物仍是单个 exe，用户可在任务管理器「启动」页
//! 停用。两个产品用**不同的值名**，互不覆盖。
//!
//! 配置里的值是"用户意图"，注册表是"实际状态"。两者可能不一致（用户把 exe
//! 挪了位置、在任务管理器里禁用了），所以启动时用 [`reconcile`] 以配置为准
//! 修正一次。

// 测试构建刻意不碰注册表，写入相关符号在单测里"未使用"是预期行为。
#![cfg_attr(test, allow(dead_code))]

const HKEY_CURRENT_USER: usize = 0x8000_0001;
const REG_SZ: u32 = 1;
const ERROR_SUCCESS: i32 = 0;
const ERROR_FILE_NOT_FOUND: i32 = 2;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// 启动项名称。固定的英文名，便于用户在注册表/任务管理器里辨认。
const VALUE_NAME: &str = "BarWright";

#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(
        hkey: usize,
        sub_key: *const u16,
        value_name: *const u16,
        kind: u32,
        data: *const u8,
        cb_data: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(hkey: usize, sub_key: *const u16, value_name: *const u16) -> i32;
    fn RegGetValueW(
        hkey: usize,
        sub_key: *const u16,
        value_name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut u8,
        cb_data: *mut u32,
    ) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn exe_path() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok()
}

/// 开机自启专用标志：注册表 Run 项里的命令带它。
///
/// 没有这个标志就分不出"用户双击"和"登录时系统拉起"——Windows 不给可靠信号，
/// 只能自己加一个参数。`main` 看到它就允许按「启动时最小化」只留托盘；
/// 手动启动一律开主界面（2026-12-08 用户要求）。
pub const AUTOSTART_FLAG: &str = "--autostart";

/// 注册表里应该写的完整命令行（路径带引号，含自启标志）。
///
/// 更新器按完整字符串比对，所以**改这里等于改判据**：老版本写下的不带标志的命令
/// 会在下一次启动时被自动改写（`reconcile` 发现不一致就重写）。
fn startup_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {}", exe.display(), AUTOSTART_FLAG)
}

/// 开启或关闭开机自启动。
///
/// # Errors
/// 注册表写入/删除失败时返回错误描述（调用方据此把开关状态回滚并显示原因）。
pub fn apply(enabled: bool) -> Result<(), String> {
    // 单测绝不写真实注册表：测试二进制的 current_exe() 是 deps 下的测试程序，
    // 一旦写进去，开机就会启动测试 exe。随影 2026-11-27 实测踩过这个坑。
    #[cfg(test)]
    {
        let _ = enabled;
        Ok(())
    }
    #[cfg(not(test))]
    {
        let sub = wide(RUN_KEY);
        let name = wide(VALUE_NAME);
        if enabled {
            let exe = exe_path().ok_or_else(|| "取不到当前 exe 路径".to_string())?;
            // 带引号：路径含空格时注册表启动才不会截断；末尾带自启标志。
            let value = startup_command(&exe);
            let mut data: Vec<u16> = value.encode_utf16().collect();
            data.push(0);
            let cb = (data.len() * 2) as u32;
            // SAFETY: 字符串均为合法 UTF-16 且以 0 结尾；data 长度与 cb 一致。
            let rc = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    sub.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    cb,
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(format!("RegSetKeyValueW 失败 rc={rc}"));
            }
            Ok(())
        } else {
            // SAFETY: 同上；值不存在时返回 ERROR_FILE_NOT_FOUND，视作成功。
            let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), name.as_ptr()) };
            if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteKeyValueW 失败 rc={rc}"))
            }
        }
    }
}

/// 读取注册表当前登记的启动命令（`None` 表示没有启动项）。
#[must_use]
pub fn current_command() -> Option<String> {
    let sub = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let mut buf = [0u16; 1024];
    let mut cb = (buf.len() * 2) as u32;
    // SAFETY: buf 为 1024 个 u16，cb 与之一致，API 会回写实际长度。
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            name.as_ptr(),
            0x0000_0002, // RRF_RT_REG_SZ
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut cb,
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let len = (cb as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len.min(buf.len())]))
}

/// 以配置为准修正注册表（启动时调用一次）。
///
/// 返回是否真的做了改动，便于日志区分"无事发生"和"修复了漂移"。
pub fn reconcile(want_enabled: bool) -> bool {
    let want_cmd = exe_path().map(|p| startup_command(&p));
    let have = current_command();
    match (want_enabled, have.as_deref(), want_cmd.as_deref()) {
        (true, Some(h), Some(w)) if h.eq_ignore_ascii_case(w) => false,
        (false, None, _) => false,
        _ => apply(want_enabled).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_key_path_and_value_name_are_stable() {
        assert_eq!(RUN_KEY, "Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        assert_eq!(VALUE_NAME, "BarWright", "两个产品的启动项名字必须不同");
    }

    /// 注册表里写的命令必须带 `--autostart`，否则开机启动会被当成手动启动开窗。
    #[test]
    fn startup_command_quotes_path_and_sets_flag() {
        let cmd = startup_command(std::path::Path::new("C:\\Program Files\\App\\app.exe"));
        assert_eq!(
            cmd,
            "\"C:\\Program Files\\App\\app.exe\" --autostart",
            "路径必须带引号，末尾必须带自启标志"
        );
        assert!(cmd.ends_with(AUTOSTART_FLAG), "标志必须在末尾，便于比对");
    }

    #[test]
    fn wide_is_nul_terminated_utf16() {
        assert_eq!(wide("ab"), vec![0x61, 0x62, 0x00]);
    }

    /// 回归：测试进程调用 apply 绝不能污染真实 HKCU\Run。
    #[test]
    fn apply_is_noop_under_test_build() {
        let before = current_command();
        assert!(apply(true).is_ok());
        assert_eq!(current_command(), before, "测试构建不得写真实注册表");
        assert!(apply(false).is_ok());
        assert_eq!(current_command(), before, "测试构建不得删真实注册表");
    }
}
