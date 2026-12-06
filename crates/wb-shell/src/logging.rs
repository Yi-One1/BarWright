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

use std::path::{Path, PathBuf};

/// 单个日志文件的体积上限：**2 MiB**。超过后下次启动先归档。
///
/// 上限不是"写到就拦"：运行中换文件会让一键预览的 `Get-Content -Wait`
/// 失去跟随目标，所以只在启动时检查（见 [`rotate_on_start`]）。
pub const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

/// 归档保留份数：`.1` → `.2` → `.3`，更老的丢弃。
pub const KEEP_ARCHIVES: u32 = 3;

/// 启动时把超过上限的日志归档：`x.log` → `x.log.1`，原有 `.1` 顺延成 `.2`。
///
/// 归档后当前文件不存在，下一条日志会重新建一个空文件，历史仍在 `.1`…`.3` 里。
/// 任何失败都静默：日志的事不能挡住启动。
pub fn rotate_on_start(file_name: &str) {
    let dir = crate::config_store::data_dir();
    if let Ok(true) = rotate_log(&dir, file_name, MAX_LOG_BYTES, KEEP_ARCHIVES) {
        note(file_name, "log", "旧日志已归档（超过 2 MiB），本次从空文件开始");
    }
}

/// 归档的纯文件操作：`size > max_bytes` 才动，返回是否真的动过。
///
/// * 目录或文件不存在 → `Ok(false)`，不算错误（首次启动就是这样）。
/// * `keep == 0` 表示不留历史，直接清空当前文件。
/// * 归档失败向上抛错，由调用方决定是否静默。
fn rotate_log(dir: &Path, file_name: &str, max_bytes: u64, keep: u32) -> std::io::Result<bool> {
    let base = dir.join(file_name);
    let size = match std::fs::metadata(&base) {
        Ok(meta) => meta.len(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    // 正好等于上限不算超：省得每次都在边界上反复归档。
    if size <= max_bytes {
        return Ok(false);
    }
    if keep == 0 {
        std::fs::remove_file(&base)?;
        return Ok(true);
    }

    // 先丢最老的一份，再从后往前挪：每一步的目标位置都已腾空，
    // Windows 上 rename 撞上已存在的文件会直接失败，顺序不能反。
    let oldest = dir.join(format!("{file_name}.{keep}"));
    if oldest.exists() {
        std::fs::remove_file(&oldest)?;
    }
    for index in (1..keep).rev() {
        let from = dir.join(format!("{file_name}.{index}"));
        if from.exists() {
            std::fs::rename(&from, dir.join(format!("{file_name}.{}", index + 1)))?;
        }
    }
    std::fs::rename(&base, dir.join(format!("{file_name}.1")))?;
    Ok(true)
}

/// 装上 panic 钩子：崩溃原因先落一行日志，再交给运行时去 abort（release）或 unwind。
///
/// release 构建是 `panic = "abort"`，钩子是崩溃前**唯一**能留下证据的地方：
/// 没有它，用户只看到"软件不见了"，日志里一个字都没有。
///
/// 钩子里只做一次追加写，失败由 [`note`] 内部吞掉——日志写不出来也不能把
/// 崩溃原因变成二次崩溃。
pub fn install_panic_hook(file_name: &'static str) {
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map_or_else(|| String::from("位置未知"), |l| format!("{}:{}", l.file(), l.line()));
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("未命名线程");
        note(
            file_name,
            "panic",
            &format!("线程「{name}」崩溃于 {location}：{}", payload_text(info.payload())),
        );
    }));
}

/// 把 panic 的 payload 变成人话：`panic!("x")` 与 `panic!("{}", x)` 都要能读。
fn payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        String::from("非文本 panic（payload 不是 &str / String）")
    }
}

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

    /// 每个用例独占一个临时目录，避免并行测试互相踩文件。
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "wb-log-{}-{}-{tag}",
                std::process::id(),
                // 单调递增的计数，同一毫秒也不会重名。
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
            std::fs::create_dir_all(&dir).expect("建临时目录");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn write(&self, name: &str, bytes: usize) {
            std::fs::write(self.0.join(name), vec![b'x'; bytes]).expect("写测试文件");
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).expect("读测试文件")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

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

    /// 没到上限就一个字都不动：日常启动不该平白多出归档文件。
    #[test]
    fn log_below_limit_is_left_alone() {
        let dir = TempDir::new("below");
        dir.write("app.log", 100);
        assert!(!rotate_log(dir.path(), "app.log", 1000, 3).expect("归档"));
        assert_eq!(dir.read("app.log").len(), 100);
        assert!(!dir.path().join("app.log.1").exists());
    }

    /// 正好等于上限也不归档：边界上反复归档会让"每两次启动丢一次"。
    #[test]
    fn log_at_limit_is_not_rotated() {
        let dir = TempDir::new("at-limit");
        dir.write("app.log", 1000);
        assert!(!rotate_log(dir.path(), "app.log", 1000, 3).expect("归档"));
        assert!(!dir.path().join("app.log.1").exists());
    }

    /// 首次启动：目录里没这个文件也要安静返回，不当错误。
    #[test]
    fn missing_log_is_skipped() {
        let dir = TempDir::new("missing");
        assert!(!rotate_log(dir.path(), "app.log", 10, 3).expect("归档"));
    }

    /// 超上限：当前文件变成 `.1`，原文件内容不丢，当前文件等下次写入重建。
    #[test]
    fn oversized_log_becomes_first_archive() {
        let dir = TempDir::new("rotate");
        dir.write("app.log", 1200);
        assert!(rotate_log(dir.path(), "app.log", 1000, 3).expect("归档"));
        assert_eq!(dir.read("app.log.1").len(), 1200);
        assert!(!dir.path().join("app.log").exists(), "当前文件应已腾空");
    }

    /// 连续归档：`.1`→`.2`→`.3`，第 4 次把最老的一份丢掉，永远只留 3 份。
    #[test]
    fn archives_are_shifted_and_capped_at_three() {
        let dir = TempDir::new("cap");
        for round in 1..=4 {
            // 每轮内容不同，便于确认"最老的被丢了、顺序没乱"。
            std::fs::write(dir.path().join("app.log"), vec![b'0' + round as u8; 1200])
                .expect("写当前日志");
            assert!(rotate_log(dir.path(), "app.log", 1000, 3).expect("归档"));
        }
        // 第 4 轮之后：.1 = 第 4 轮，.2 = 第 3 轮，.3 = 第 2 轮；第 1 轮的 '1' 已被丢弃。
        for (name, byte) in [("app.log.1", b'4'), ("app.log.2", b'3'), ("app.log.3", b'2')] {
            let text = dir.read(name);
            assert_eq!(text.len(), 1200, "{name} 内容被截断");
            assert_eq!(text.as_bytes()[0], byte, "{name} 顺序错了");
        }
        assert!(!dir.path().join("app.log.4").exists(), "只保留 3 份");
    }

    /// `keep = 0` 表示不留历史：直接清掉当前文件。
    #[test]
    fn zero_keep_just_truncates() {
        let dir = TempDir::new("keep0");
        dir.write("app.log", 1200);
        assert!(rotate_log(dir.path(), "app.log", 1000, 0).expect("归档"));
        assert!(!dir.path().join("app.log").exists());
        assert!(!dir.path().join("app.log.1").exists());
    }

    /// 上限常量是产品承诺，被随手改小会让用户看不到历史。
    #[test]
    fn limits_are_the_documented_values() {
        assert_eq!(MAX_LOG_BYTES, 2 * 1024 * 1024);
        assert_eq!(KEEP_ARCHIVES, 3);
    }

    /// panic 的两种常见 payload 都要能读成人话。
    #[test]
    fn panic_payload_is_readable() {
        let literal: Box<dyn std::any::Any + Send> = Box::new("磁盘满了");
        assert_eq!(payload_text(literal.as_ref()), "磁盘满了");
        let formatted: Box<dyn std::any::Any + Send> = Box::new(String::from("第 3 步失败"));
        assert_eq!(payload_text(formatted.as_ref()), "第 3 步失败");
        let other: Box<dyn std::any::Any + Send> = Box::new(7u8);
        assert!(payload_text(other.as_ref()).starts_with("非文本 panic"));
    }
}
