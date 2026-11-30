//! 单实例守卫与第二实例激活：互斥体 + 投递窗口消息。
//!
//! 互斥体名与窗口类名一律由调用方传入（取自 `wb_core::identity`），
//! 本模块不持有任何产品身份，因此两个产品可以共用同一份实现而互不串扰。
//!
//! 激活通道是「`FindWindowW` 找主窗口 + `PostMessageW`」而不是命名管道：
//! 行为判据（连续双击进程数恒为 1、后续实例把既有窗口唤到前台）不变，
//! 但少一个常驻监听线程与一组管道绑定，体积与句柄面都更小。
//! 管道名常量仍保留在 `wb_core`，将来若要跨会话/无窗口激活再复用。

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

use wb_core::win::last_error_code;

/// `ERROR_ALREADY_EXISTS`（183）。写成常量避免依赖 `WIN32_ERROR` 的投影形式。
const ERROR_ALREADY_EXISTS_CODE: u32 = 183;

/// 单实例互斥体句柄的 RAII 守卫；进程存活期间必须一直持有。
pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: 句柄由 CreateMutexW 创建，只在此处释放一次。
            unsafe { CloseHandle(self.handle) }.ok();
        }
    }
}

/// 尝试成为唯一实例。
///
/// 返回 `Some(guard)` 表示本进程是首实例（调用方必须把 guard 活到消息循环结束）；
/// 返回 `None` 表示互斥体已存在或创建失败 —— 调用方应立即激活既有窗口并退出。
#[must_use]
pub fn acquire(mutex_name: &str) -> Option<SingleInstanceGuard> {
    let name = HSTRING::from(mutex_name);
    // SAFETY: 无安全属性、不初始拥有、名称是 NUL 结尾的 HSTRING。
    let result = unsafe { CreateMutexW(None, false, &name) };
    match result {
        Ok(handle) => {
            // `CreateMutexW` 成功但已存在时，GetLastError() == ERROR_ALREADY_EXISTS。
            // 必须紧跟在调用之后读取（见 `win::last_error_code` 文档）。
            if last_error_code() == ERROR_ALREADY_EXISTS_CODE {
                // SAFETY: 句柄有效；重复实例不应持有它。
                unsafe { CloseHandle(handle) }.ok();
                None
            } else {
                Some(SingleInstanceGuard { handle })
            }
        }
        Err(_) => None,
    }
}

/// 第二实例：找到既有主窗口并投递激活消息。返回是否成功投递。
///
/// 找不到窗口（例如首实例正在启动、窗口尚未创建）返回 `false`；调用方仍然
/// 立即退出，进程数恒为 1 的判据不受影响。
#[must_use]
pub fn activate_existing(window_class: &str, message: u32) -> bool {
    let class = HSTRING::from(window_class);
    // SAFETY: class 在调用期间存活；第二个参数为 NULL PCWSTR。
    let found = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) };
    match found {
        Ok(hwnd) if !hwnd.is_invalid() => {
            // SAFETY: hwnd 由调用方自己的窗口类创建；消息号处调用方的 WM_APP 私有区间。
            unsafe { PostMessageW(hwnd, message, WPARAM(0), LPARAM(0)) }.is_ok()
        }
        _ => false,
    }
}

/// 向主窗口投递一条自定义消息（统一入口，避免各处重复 unsafe）。
///
/// 句柄无效时返回 `false`，不触发任何系统调用。
pub fn post_to_main(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    // SAFETY: hwnd 由调用方的窗口创建流程返回；消息号由调用方保证在私有区间。
    unsafe { PostMessageW(hwnd, msg, WPARAM(wp), LPARAM(lp)) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn already_exists_code_matches_win32() {
        assert_eq!(ERROR_ALREADY_EXISTS_CODE, 183);
    }

    #[test]
    fn posting_to_invalid_window_is_a_no_op() {
        assert!(!post_to_main(HWND::default(), 0x8003, 0, 0));
    }
}
