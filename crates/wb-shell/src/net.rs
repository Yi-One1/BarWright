//! 最小 HTTPS 客户端：只用系统自带的 WinHTTP，不引入 TLS 库。
//!
//! 用途只有一个——更新包：查一次 GitHub Release、下载一次安装包。
//! 因此这里刻意只支持 `https://` GET，不做 POST、不处理 cookie。
//!
//! 为什么不用 `reqwest` / `ureq`：证书校验与 TLS 实现会把几百 KB 链接进 exe，
//! 而本仓库的体积门禁（NFR-01）只剩约 850 KB 余量。WinHTTP 用系统的
//! Schannel，证书校验由 Windows 自己维护，exe 不涨体积，也不随仓库升级
//! TLS 依赖。
//!
//! 证书校验**不能关**：更新包会被直接执行，关掉校验等于给中间人开门。

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::Path;

/// 自动选择代理（Win8.1+）。系统装了什么代理就跟着走，不自己读注册表。
const ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
/// 请求必须走 TLS。
const FLAG_SECURE: u32 = 0x0080_0000;
const QUERY_STATUS_CODE: u32 = 19;
const QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

type Handle = *mut c_void;

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpConnect(session: Handle, server: *const u16, port: u16, reserved: u32) -> Handle;
    fn WinHttpOpenRequest(
        connect: Handle,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> Handle;
    fn WinHttpSetTimeouts(session: Handle, resolve: i32, connect: i32, send: i32, recv: i32)
        -> i32;
    fn WinHttpSendRequest(
        request: Handle,
        headers: *const u16,
        headers_len: u32,
        optional: *mut c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: Handle,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpReadData(request: Handle, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(handle: Handle) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLastError() -> u32;
}

/// 一个 WinHTTP 句柄，离开作用域自动关闭。
struct Owned(Handle);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 句柄由 WinHTTP 创建，只在这里关闭一次。
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error() -> u32 {
    // SAFETY: 无参数，读取调用线程的错误码。
    unsafe { GetLastError() }
}

/// 把 `https://host/path` 拆成主机与请求路径。
///
/// 只接受 `https://`：更新下载必须走 TLS，明文一律拒绝而不是"退化成 http"。
///
/// # Errors
///
/// 协议不是 https、主机为空，或带用户信息（`user@host`，这里不支持）。
pub fn split_url(url: &str) -> Result<(&str, &str), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("只支持 https:// 地址：{url}"))?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        return Err(format!("地址里没有主机名：{url}"));
    }
    if host.contains('@') {
        return Err(format!("不支持带用户信息的地址：{url}"));
    }
    Ok((host, path))
}

/// GET 一个地址，把响应正文读进内存（更新检查用）。
///
/// `agent` 是 User-Agent；GitHub API 要求请求带一个。
///
/// # Errors
///
/// 地址不合法、网络失败、HTTP 状态不是 200。
pub fn get(url: &str, agent: &str, timeout_ms: u32) -> Result<Vec<u8>, String> {
    get_with_headers(url, agent, "", timeout_ms)
}

/// 同 [`get`]，额外带一组原始请求头（`"Name: value\r\n"` 形式）。
///
/// GitHub API 建议显式声明 `Accept: application/vnd.github+json`；不声明时
/// 某些出口 IP 会被直接 403（不一定是频率限制）。
///
/// # Errors
///
/// 同 [`get`]。
pub fn get_with_headers(
    url: &str,
    agent: &str,
    headers: &str,
    timeout_ms: u32,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    fetch(url, agent, headers, timeout_ms, &mut |chunk| {
        out.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(out)
}

/// GET 一个地址并流式写入文件（更新包下载用），返回字节数。
///
/// 写到一半失败时文件会留在原处，由调用方决定删不删——**不要**在这里替调用方
/// 删，因为重试时可能想覆盖同一个路径。
///
/// # Errors
///
/// 地址不合法、网络失败、HTTP 状态不是 200、写文件失败。
pub fn download(url: &str, dest: &Path, agent: &str, timeout_ms: u32) -> Result<u64, String> {
    let mut file = File::create(dest).map_err(|e| format!("创建 {} 失败：{e}", dest.display()))?;
    let mut total = 0u64;
    fetch(url, agent, "", timeout_ms, &mut |chunk| {
        file.write_all(chunk)
            .map_err(|e| format!("写入 {} 失败：{e}", dest.display()))?;
        total = total.saturating_add(chunk.len() as u64);
        Ok(())
    })?;
    file.flush()
        .map_err(|e| format!("刷新 {} 失败：{e}", dest.display()))?;
    Ok(total)
}

fn fetch(
    url: &str,
    agent: &str,
    headers: &str,
    timeout_ms: u32,
    on_chunk: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    let (host, path) = split_url(url)?;
    let agent_w = wide(agent);
    // SAFETY: `agent_w` 以 0 结尾；其它指针为空表示"不用代理 / 默认值"。
    let session = Owned(unsafe {
        WinHttpOpen(
            agent_w.as_ptr(),
            ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err(format!("WinHttpOpen 失败（错误码 {}）", last_error()));
    }
    let timeout = i32::try_from(timeout_ms).unwrap_or(i32::MAX);
    // SAFETY: 句柄有效。
    unsafe {
        WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout);
    }

    let host_w = wide(host);
    // SAFETY: 句柄与字符串均有效。
    let connect = Owned(unsafe { WinHttpConnect(session.0, host_w.as_ptr(), 443, 0) });
    if connect.0.is_null() {
        return Err(format!("连接 {host} 失败（错误码 {}）", last_error()));
    }

    let verb_w = wide("GET");
    let path_w = wide(path);
    // SAFETY: 句柄与字符串均有效；SECURE 表示 443 端口走 TLS。
    let request = Owned(unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err(format!("构造请求失败（错误码 {}）", last_error()));
    }

    // 请求头按 WinHTTP 约定传"字符数"（不是字节数），且不要自己加结尾 0。
    let headers_w = wide(headers);
    let (headers_ptr, headers_len) = if headers.is_empty() {
        (std::ptr::null(), 0)
    } else {
        (
            headers_w.as_ptr(),
            u32::try_from(headers.encode_utf16().count()).unwrap_or(0),
        )
    };
    // SAFETY: 无请求体；headers_ptr 指向以 0 结尾的 UTF-16 字符串，
    // headers_len 是它的字符数（不含结尾 0）。
    let sent = unsafe {
        WinHttpSendRequest(
            request.0,
            headers_ptr,
            headers_len,
            std::ptr::null_mut(),
            0,
            0,
            0,
        )
    };
    if sent == 0 {
        return Err(format!("发送请求失败（错误码 {}）", last_error()));
    }
    // SAFETY: 句柄有效。
    if unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) } == 0 {
        return Err(format!("读取响应失败（错误码 {}）", last_error()));
    }

    let mut status: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: buffer 指向 u32 且 len 与之一致；询问的是数字型状态码。
    let queried = unsafe {
        WinHttpQueryHeaders(
            request.0,
            QUERY_STATUS_CODE | QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut len,
            std::ptr::null_mut(),
        )
    };
    if queried == 0 {
        return Err(format!("读取状态码失败（错误码 {}）", last_error()));
    }
    if status != 200 {
        return Err(format!("服务器返回 HTTP {status}：{url}"));
    }

    let mut buffer = [0u8; 16 * 1024];
    loop {
        let mut read: u32 = 0;
        // SAFETY: buffer 长度固定为 16 KiB，read 由 API 回写。
        let ok = unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
        };
        if ok == 0 {
            return Err(format!("读取正文失败（错误码 {}）", last_error()));
        }
        if read == 0 {
            break;
        }
        on_chunk(&buffer[..read as usize])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_url_accepts_https_and_defaults_path() {
        assert_eq!(
            split_url("https://api.github.com/repos/x/y/releases?per_page=30").expect("合法"),
            ("api.github.com", "/repos/x/y/releases?per_page=30")
        );
        assert_eq!(
            split_url("https://github.com").expect("合法"),
            ("github.com", "/")
        );
    }

    #[test]
    fn split_url_rejects_plain_http_and_empty_host() {
        assert!(split_url("http://github.com/x").is_err(), "明文必须拒绝");
        assert!(split_url("https:///x").is_err(), "空主机必须拒绝");
        assert!(
            split_url("https://user@host/x").is_err(),
            "用户信息必须拒绝"
        );
    }
}
