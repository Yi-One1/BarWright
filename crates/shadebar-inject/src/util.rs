//! Win32 小工具：BSTR、宽字符、计时、进程探测与 DLL 路径。

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};

use windows::core::{HRESULT, Interface, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HMODULE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

pub const HR_OK: i32 = 0;
pub const HR_E_FAIL: HRESULT = HRESULT(0x8000_4005u32 as i32);
pub const HR_E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002u32 as i32);
pub const HR_E_POINTER: HRESULT = HRESULT(0x8000_4003u32 as i32);
pub const HR_E_ACCESSDENIED: HRESULT = HRESULT(0x8007_0005u32 as i32);
pub const HR_ERROR_NOT_FOUND: HRESULT = HRESULT(0x8007_0490u32 as i32);
pub const HR_CLASS_E_NOAGGREGATION: HRESULT = HRESULT(0x8004_0110u32 as i32);
pub const HR_E_OUTOFMEMORY: HRESULT = HRESULT(0x8007_000Eu32 as i32);

#[inline]
pub fn succeeded(hr: HRESULT) -> bool {
    hr.0 >= 0
}

#[inline]
pub fn failed(hr: HRESULT) -> bool {
    hr.0 < 0
}

#[link(name = "oleaut32")]
extern "system" {
    fn SysAllocStringLen(psz: *const u16, len: u32) -> *mut u16;
    fn SysFreeString(bstr: *mut u16);
}

pub unsafe fn bstr_alloc(s: &str) -> *mut u16 {
    let wide: Vec<u16> = s.encode_utf16().collect();
    SysAllocStringLen(wide.as_ptr(), wide.len() as u32)
}

pub unsafe fn bstr_free(p: *mut u16) {
    if !p.is_null() {
        SysFreeString(p);
    }
}

pub unsafe fn bstr_len(p: *const u16) -> usize {
    if p.is_null() {
        return 0;
    }
    let byte_len = *((p as *const u8).sub(4) as *const u32);
    byte_len as usize / 2
}

pub unsafe fn bstr_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let len = bstr_len(p);
    let slice = core::slice::from_raw_parts(p, len);
    String::from_utf16_lossy(slice)
}

pub unsafe fn bstr_eq(p: *const u16, expected: &str) -> bool {
    if p.is_null() {
        return expected.is_empty();
    }
    let slice = core::slice::from_raw_parts(p, bstr_len(p));
    let mut it = expected.encode_utf16();
    let mut idx = 0usize;
    loop {
        let exp = it.next();
        let got = slice.get(idx).copied();
        if exp != got {
            return false;
        }
        if exp.is_none() {
            return true;
        }
        idx += 1;
    }
}

pub fn wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub unsafe fn wstr_to_string(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
        if len > 4096 {
            break;
        }
    }
    String::from_utf16_lossy(core::slice::from_raw_parts(p, len))
}

pub unsafe fn path_to_wide(path: &Path) -> Vec<u16> {
    let mut v: Vec<u16> = path.as_os_str().encode_wide().collect();
    v.push(0);
    v
}

pub fn wide_to_os_string(buf: &[u16]) -> OsString {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end])
}

#[inline]
pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

pub fn now_us() -> u64 {
    static FREQ: AtomicI64 = AtomicI64::new(0);
    let mut freq = FREQ.load(Ordering::Relaxed);
    if freq == 0 {
        let mut f = 0i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut f);
        }
        freq = if f != 0 { f } else { 1 };
        FREQ.store(freq, Ordering::Relaxed);
    }
    let mut c = 0i64;
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
    }
    ((c as u128 * 1_000_000u128) / freq as u128) as u64
}

pub fn user_active_recently() -> bool {
    let mut li = LASTINPUTINFO {
        cbSize: core::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut li).as_bool() == false {
            return true;
        }
        GetTickCount().wrapping_sub(li.dwTime) < 15000
    }
}

fn wide_eq_ignore_case(a: *const u16, b: &[u16]) -> bool {
    unsafe {
        for (i, expected) in b.iter().enumerate() {
            let got = *a.add(i);
            if got == 0 {
                return false;
            }
            if ascii_lower(got) != ascii_lower(*expected) {
                return false;
            }
        }
        *a.add(b.len()) == 0
    }
}

fn ascii_lower(c: u16) -> u16 {
    if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c }
}

pub fn process_running(exe_name: &str) -> bool {
    let target: Vec<u16> = exe_name.encode_utf16().collect();
    unsafe {
        let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(_) => return false,
        };
        let mut pe = PROCESSENTRY32W::default();
        pe.dwSize = core::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                if wide_eq_ignore_case(pe.szExeFile.as_ptr(), &target) {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

extern "system" fn module_marker() {}

pub fn current_module_path() -> Option<PathBuf> {
    unsafe {
        let mut hm = HMODULE::default();
        let addr = module_marker as *const () as *const u16;
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(addr),
            &mut hm,
        )
        .ok()?;
        let mut buf = [0u16; 260];
        let n = GetModuleFileNameW(hm, &mut buf) as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        Some(PathBuf::from(wide_to_os_string(&buf[..n])))
    }
}

pub fn file_exists(path: &Path) -> bool {
    path.exists()
}

pub fn delete_file(path: &Path) {
    let _ = std::fs::remove_file(path);
}

pub fn local_appdata_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|v| PathBuf::from(v).join("ShadeBar"))
}

pub fn module_handle(module_name: &str) -> HMODULE {
    let w = wide_null(module_name);
    unsafe {
        windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR(w.as_ptr()))
            .unwrap_or(HMODULE::default())
    }
}

pub fn interface_identity<T: Interface>(obj: &T) -> *mut core::ffi::c_void {
    obj.as_raw()
}

/// 对任意 COM 接口指针做 QI，返回拥有一次引用的接口。
pub unsafe fn qi_raw<T: Interface>(ptr: *mut core::ffi::c_void) -> Option<T> {
    if ptr.is_null() {
        return None;
    }
    let vtbl = *(ptr as *const *const windows_core::IUnknown_Vtbl);
    let mut out: *mut core::ffi::c_void = core::ptr::null_mut();
    let hr = ((*vtbl).QueryInterface)(ptr, &T::IID, &mut out);
    if hr.0 >= 0 && !out.is_null() {
        Some(T::from_raw(out))
    } else {
        None
    }
}

pub unsafe fn release_raw(ptr: *mut core::ffi::c_void) {
    if ptr.is_null() {
        return;
    }
    let vtbl = *(ptr as *const *const windows_core::IUnknown_Vtbl);
    let _ = ((*vtbl).Release)(ptr);
}
