//! 产品日志的追加写宿主：一行一条，带本地时间与进程号前缀。
//!
//! 形态（与随影既有日志逐字节一致）：
//!
//! ```text
//! [pid=12345 09:07:05.042] config: <一行正文>
//! ```
//!
//! * 文件名、正文标签由调用方传入——本模块不含产品名，也不猜路径；
//!   目录取 [`crate::config_store::data_dir`]，因此两个产品的日志天然分文件。
//! * 追加写失败一律静默：日志失败绝不能打断产品行为。

use std::path::PathBuf;

/// 追加一行日志到 `<产品数据目录>\<file_name>`。
///
/// `tag` 是正文前缀（如 `config`），最终形态为 `<时间前缀> <tag>: <line>`。
/// 目录建不出来或文件打不开时直接返回，不产生任何副作用。
pub fn note(file_name: &str, tag: &str, line: &str) {
    let dir = crate::config_store::data_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path: PathBuf = dir.join(file_name);
    let mut text = String::with_capacity(line.len() + tag.len() + 48);
    text.push_str(&local_stamp());
    text.push(' ');
    text.push_str(tag);
    text.push_str(": ");
    text.push_str(line);
    text.push('\n');
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(text.as_bytes())
        });
}

/// 生成 `[pid=<id> <HH:MM:SS.mmm>]` 前缀。
///
/// 用 `GetLocalTime`（与载荷侧同款本地时间分量），日志可按时间把宿主与载荷对齐；
/// `SystemTime` 是 UTC，直接换算需额外时区偏移，故不采用。
/// 纯读系统时间 + 进程号，测试构建调用无副作用。
fn local_stamp() -> String {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime 无前置条件，只读系统时间。
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    format!(
        "[pid={} {:02}:{:02}:{:02}.{:03}]",
        std::process::id(),
        st.wHour,
        st.wMinute,
        st.wSecond,
        st.wMilliseconds
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_stamp_has_pid_and_local_hms_ms_prefix() {
        let stamp = local_stamp();
        // 形如 "[pid=12345 09:07:05.042]"：PID 必须是本进程，时间三段+毫秒各就位。
        let body = stamp
            .strip_prefix("[pid=")
            .and_then(|s| s.strip_suffix(']'))
            .expect("必须是 [pid=... ...] 形式");
        let (pid, hms) = body.split_once(' ').expect("PID 与时间之间必须有空格");
        assert_eq!(pid, std::process::id().to_string(), "PID 必须是当前进程");
        let parts: Vec<&str> = hms.split('.').collect();
        assert_eq!(parts.len(), 2, "必须有 HH:MM:SS.mmm 的毫秒部分");
        let (hms_part, ms) = (parts[0], parts[1]);
        assert_eq!(ms.len(), 3, "毫秒必须三位");
        assert!(ms.chars().all(|c| c.is_ascii_digit()));
        let hms_nums: Vec<&str> = hms_part.split(':').collect();
        assert_eq!(hms_nums.len(), 3, "必须有 HH:MM:SS 三段");
        for n in &hms_nums {
            assert_eq!(n.len(), 2, "时分秒必须两位补零");
            assert!(n.chars().all(|c| c.is_ascii_digit()));
        }
    }
}
