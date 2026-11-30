//! 「隐藏任务栏标签」的控制通道与载荷注入。
//!
//! # 通道
//!
//! 载荷与宿主之间只用一个文件传递开关状态：
//! `<数据目录>\labels.state`，内容为 `hide` 或 `show`（单行）。
//!
//! * 文件不存在 = 显示标签（安全默认）；
//! * 宿主每次切换都原子替换该文件，载荷每 500 ms 轮询一次，读到变化就应用；
//! * 载荷所在 explorer 重启后会丢失，宿主在 `TaskbarCreated` 时重新注入。
//!
//! # 为什么不用命名管道
//!
//! 状态只有两态、变化频率以"用户点菜单"计，文件足够；管道需要载荷侧维护
//! 连接与断线重连，失败模式比一个哨兵文件多得多。着色用共享内存是因为它要
//! 每 2 s 下发颜色，与本功能不是一个量级。
//!
//! # 防重复注入
//!
//! 同一个 explorer 里第二次订阅 XAML 诊断会拿到失效连接（实测：一部分元素
//! 永远不更新，只能重启 explorer 恢复）。因此载荷一进 `DllMain` 就创建命名
//! 互斥体 [`PAYLOAD_MUTEX`]，宿主注入前先探测它；存在即说明本 explorer 里
//! 已有载荷，绝不再注入第二份。
//!
//! # 已知边界
//!
//! 同一进程里若有别的 XAML 诊断消费者（例如另一个产品的着色载荷），
//! "最后连接者"会独占实时事件流；两个产品同时开启时谁先谁后都会让另一方
//! 只剩连接瞬间的快照。本组不做共存仲裁，只保证自己的失败域独立。

use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::core::{s, w, HSTRING, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenMutexW, OpenProcess, WaitForSingleObject,
    LPTHREAD_START_ROUTINE, PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};

/// 状态文件名（落在产品数据目录）。
pub const STATE_FILE_NAME: &str = "labels.state";

/// 载荷加载后创建的命名互斥体。宿主据此判断"这个 explorer 里已有载荷"。
///
/// 带协议版本 `.v1`：控制通道语义变了就升级版本，旧载荷不会挡住新载荷；
/// 通道不变时保持同名，避免同一功能在 explorer 里叠多份。
pub const PAYLOAD_MUTEX: &str = r"Local\BarWright.GlomTap.Loaded.v1";

const HIDE_TEXT: &str = "hide\n";
const SHOW_TEXT: &str = "show\n";

/// 状态文件路径（`<数据目录>\labels.state`）。
#[must_use]
pub fn state_path() -> PathBuf {
    crate::data_dir().join(STATE_FILE_NAME)
}

/// 把开关状态写到状态文件（原子替换）。
///
/// # Errors
///
/// 目录无法创建或文件无法替换时返回错误描述。
pub fn set_hidden(hidden: bool) -> Result<(), String> {
    write_state_file(&state_path(), hidden)
}

/// 读状态文件；文件不存在或内容无法识别时返回 `None`（按显示处理）。
#[must_use]
pub fn read_state(path: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(path).ok()?;
    match text.trim() {
        "hide" => Some(true),
        "show" => Some(false),
        _ => None,
    }
}

fn write_state_file(path: &Path, hidden: bool) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败：{e}"))?;
    let tmp = path.with_extension("state.tmp");
    std::fs::write(&tmp, if hidden { HIDE_TEXT } else { SHOW_TEXT })
        .map_err(|e| format!("写状态临时文件失败：{e}"))?;
    // 载荷可能正在读这个文件；Windows 上覆盖一个被打开的文件会共享冲突，
    // 因此做几次短重试，而不是让一次切换失败。
    let mut last = String::new();
    for _ in 0..5 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(format!("替换状态文件失败：{last}"))
}

/// 载荷是否已驻留在当前 explorer（命名互斥体是否存在）。
#[must_use]
pub fn payload_loaded() -> bool {
    let name = HSTRING::from(PAYLOAD_MUTEX);
    // SAFETY: 只查询命名对象；成功时句柄由本函数关闭。
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) } {
        Ok(handle) => {
            // SAFETY: handle 由 OpenMutexW 返回。
            unsafe {
                let _ = CloseHandle(handle);
            }
            true
        }
        Err(_) => false,
    }
}

/// 注入结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Injected {
    /// 载荷已在 explorer 里，本次没有注入。
    AlreadyLoaded,
    /// 本次注入成功，目标进程号。
    Injected(u32),
}

/// 确保载荷驻留在 explorer；已驻留时**不重复注入**。
///
/// # Errors
///
/// 找不到任务栏窗口、打开进程失败、写入失败或远程 `LoadLibraryW` 失败时返回错误描述。
pub fn ensure_injected(dll_path: &Path) -> Result<Injected, String> {
    if payload_loaded() {
        return Ok(Injected::AlreadyLoaded);
    }
    inject(dll_path).map(Injected::Injected)
}

/// 把载荷 DLL 注入任务栏所属进程（explorer）。
///
/// 调用方应优先用 [`ensure_injected`]：本函数不做"是否已驻留"检查。
///
/// # Errors
///
/// 详见 [`ensure_injected`]。
pub fn inject(dll_path: &Path) -> Result<u32, String> {
    let pid = taskbar_pid().ok_or_else(|| "找不到任务栏窗口 Shell_TrayWnd".to_string())?;
    let wide: Vec<u16> = dll_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();

    // SAFETY: 参数均为合法值；所有句柄与远程内存在本函数内释放。
    unsafe {
        let process = OpenProcess(
            PROCESS_CREATE_THREAD
                | PROCESS_QUERY_INFORMATION
                | PROCESS_VM_OPERATION
                | PROCESS_VM_WRITE
                | PROCESS_VM_READ,
            false,
            pid,
        )
        .map_err(|e| format!("OpenProcess({pid}) 失败：{e}"))?;

        let remote = VirtualAllocEx(
            process,
            None,
            bytes,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if remote.is_null() {
            let _ = CloseHandle(process);
            return Err("VirtualAllocEx 失败".to_string());
        }

        let cleanup = |process, remote| {
            let _ = VirtualFreeEx(process, remote, 0, MEM_RELEASE);
            let _ = CloseHandle(process);
        };

        if let Err(e) = WriteProcessMemory(process, remote, wide.as_ptr().cast(), bytes, None) {
            cleanup(process, remote);
            return Err(format!("WriteProcessMemory 失败：{e}"));
        }

        let kernel = GetModuleHandleW(w!("kernel32.dll")).map_err(|e| {
            cleanup(process, remote);
            format!("GetModuleHandleW(kernel32) 失败：{e}")
        })?;
        let load = GetProcAddress(kernel, s!("LoadLibraryW"));
        if load.is_none() {
            cleanup(process, remote);
            return Err("GetProcAddress(LoadLibraryW) 失败".to_string());
        }
        // SAFETY: LoadLibraryW 的签名是 WINAPI fn(LPCWSTR) -> HMODULE，
        // 与线程启动例程 fn(LPVOID) -> DWORD 在 ABI 上兼容（入参/返回值同宽）。
        let start: LPTHREAD_START_ROUTINE = std::mem::transmute(load);

        let thread = match CreateRemoteThread(process, None, 0, start, Some(remote.cast()), 0, None) {
            Ok(t) => t,
            Err(e) => {
                cleanup(process, remote);
                return Err(format!("CreateRemoteThread 失败：{e}"));
            }
        };

        let _ = WaitForSingleObject(thread, 15_000);
        let mut code = 0u32;
        let _ = GetExitCodeThread(thread, &mut code);
        let _ = CloseHandle(thread);
        cleanup(process, remote);

        if code == 0 {
            return Err("远程 LoadLibraryW 失败（杀软拦截或架构不匹配）".to_string());
        }
        Ok(pid)
    }
}

/// 任务栏窗口所属进程号（explorer）。
fn taskbar_pid() -> Option<u32> {
    // SAFETY: 只查询窗口。
    let hwnd = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
    let mut pid = 0u32;
    // SAFETY: pid 指向本栈变量。
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    (pid != 0).then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "wb-glom-labels-{name}-{}-{nanos}.state",
            std::process::id()
        ))
    }

    #[test]
    fn missing_or_unknown_state_reads_as_none() {
        let path = unique("missing");
        assert_eq!(read_state(&path), None);
        std::fs::write(&path, "oops\n").expect("写文件");
        assert_eq!(read_state(&path), None, "未知内容不得猜");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn state_roundtrips_both_values() {
        let path = unique("roundtrip");
        write_state_file(&path, true).expect("写 hide");
        assert_eq!(read_state(&path), Some(true));
        write_state_file(&path, false).expect("写 show");
        assert_eq!(read_state(&path), Some(false));
        assert!(!path.with_extension("state.tmp").exists(), "不得残留临时文件");
        let _ = std::fs::remove_file(&path);
    }

    /// `set_hidden` 落在产品数据目录下，文件名固定。
    #[test]
    fn state_path_is_in_product_data_dir() {
        let path = state_path();
        assert_eq!(path.file_name().and_then(|n| n.to_str()), Some(STATE_FILE_NAME));
        assert!(
            path.parent()
                .is_some_and(|p| p.ends_with(wb_core::identity::current().data_dir)),
            "状态文件必须落在产品数据目录：{}",
            path.display()
        );
    }
}
