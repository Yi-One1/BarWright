//! 系统原生的「选择文件夹」对话框。
//!
//! 只在窗口线程调用（模态对话框会阻塞该线程的事件循环）。标题由调用方传入，
//! 本模块不含产品名。

use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

/// `HRESULT` 成功码。
const S_OK: i32 = 0;
/// 已经以同一套间初始化：仍要配对 `CoUninitialize`。
const S_FALSE: i32 = 1;
/// 本线程已经是另一种套间：沿用即可，不配对 `CoUninitialize`。
const RPC_E_CHANGED_MODE: i32 = -2_147_417_850;
/// `COINIT_APARTMENTTHREADED`。
const COINIT_APARTMENTTHREADED: u32 = 0x2;

const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
const BIF_EDITBOX: u32 = 0x0010;
const BIF_NEWDIALOGSTYLE: u32 = 0x0040;
const BIF_USENEWUI: u32 = BIF_EDITBOX | BIF_NEWDIALOGSTYLE;

/// `SHGetPathFromIDListW` 只接受 `MAX_PATH` 缓冲区。
const MAX_PATH: usize = 260;

/// `BROWSEINFOW`。回调与参数都置空：不需要自定义行为。
#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: *mut c_void,
    pidl_root: *mut c_void,
    psz_display_name: *const u16,
    ul_flags: u32,
    lpfn: *mut c_void,
    l_param: isize,
    i_image: i32,
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(info: *mut BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(ptr: *mut c_void);
}

/// 弹出系统「选择文件夹」对话框，返回选中的目录；用户取消返回 `Ok(None)`。
///
/// # Errors
///
/// COM 初始化失败，或选中的项无法转成本地路径时返回一句中文原因。
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>, String> {
    // SAFETY: 无前置条件；返回码决定是否需要配对 CoUninitialize。
    let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
    let need_uninit = hr == S_OK || hr == S_FALSE;
    if hr < 0 && hr != RPC_E_CHANGED_MODE {
        return Err(format!("初始化 COM 失败（hr=0x{:08X}）", hr as u32));
    }
    let result = browse(title);
    if need_uninit {
        // SAFETY: 与上面成功的 CoInitializeEx 成对。
        unsafe { CoUninitialize() };
    }
    result
}

fn browse(title: &str) -> Result<Option<PathBuf>, String> {
    let title_wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = BrowseInfoW {
        hwnd_owner: std::ptr::null_mut(),
        pidl_root: std::ptr::null_mut(),
        psz_display_name: title_wide.as_ptr(),
        ul_flags: BIF_RETURNONLYFSDIRS | BIF_USENEWUI,
        lpfn: std::ptr::null_mut(),
        l_param: 0,
        i_image: 0,
    };
    // SAFETY: info 各指针要么为空，要么指向在本函数内有效的以 0 结尾的 UTF-16。
    let pidl = unsafe { SHBrowseForFolderW(&mut info) };
    if pidl.is_null() {
        // 用户点了取消。
        return Ok(None);
    }

    let mut buf = [0u16; MAX_PATH];
    // SAFETY: buf 为 MAX_PATH 个 u16，API 最多写入同样长度并以 0 结尾。
    let ok = unsafe { SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) };
    // SAFETY: pidl 由 SHBrowseForFolderW 分配，必须用 CoTaskMemFree 释放，且只释放一次。
    unsafe { CoTaskMemFree(pidl) };

    if ok == 0 {
        return Err(String::from("选中的文件夹无法转换为本地路径"));
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    if len == 0 {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(std::ffi::OsString::from_wide(
        &buf[..len],
    ))))
}
