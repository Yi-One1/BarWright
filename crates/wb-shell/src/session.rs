//! 「这次运行有没有正常收尾」的标记，以及崩溃后的收尾清理。
//!
//! # 为什么需要它
//!
//! 进程被强杀、panic（release 构建是 `abort`）、断电时，任何写在退出路径上的代码
//! 都不会执行。用户看到的现象只是"软件不见了"，日志里一个字都没有；支持人员无法
//! 区分"用户自己退的"和"崩了"。
//!
//! 做法很土但可靠：**运行期间在数据目录留一个标记文件**，正常退出时删掉。
//! 下次启动看到标记还在，就说明上次没收尾。
//!
//! # 边界
//!
//! * 本模块不认识任何产品，标记文件名固定、按数据目录天然分开。
//! * 标记与日志失败一律静默：崩溃恢复不能因为写不出文件而挡住启动。
//! * **任务栏与标签的还原不在这里**：载荷有自己的 5 秒心跳看门狗
//!   （`crates/shadebar-inject/src/worker.rs`），宿主一死就还原；下次启动着色服务也会先
//!   `restore` 再 `apply`。这里只负责"留下证据 + 清掉写了一半的临时文件"。

use std::path::{Path, PathBuf};

/// 标记文件名。放在数据目录里，两个产品各自一份。
pub const SESSION_FILE_NAME: &str = "running.session";

/// 上一次没收尾的运行记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviousRun {
    /// 当时的进程号（已被系统回收，仅用于翻日志对时间）。
    pub pid: u32,
    /// 当时的启动时间，形如 `2026-12-07T02:35:10`。
    pub started: String,
    /// 当时的产品版本。
    pub version: String,
}

/// 本次运行的标记。`Drop` 时删除——正常返回会走到，`abort` 不会。
pub struct Session {
    /// 写下标记时的数据目录。用户可能在运行中把数据目录搬走，所以退出时
    /// **这里和当前数据目录都试一次**，两边的残留都不留。
    dir: PathBuf,
    previous: Option<PreviousRun>,
    removed_temps: Vec<String>,
}

/// 启动时调用：读上次标记 → 清理残留 → 写下本次标记。
///
/// 发现上次没收尾时写一条 `session` 日志；这是"崩没崩"的唯一判据。
/// 返回的 [`Session`] 必须活到进程退出（通常 `let _session = session::begin(…)`）。
#[must_use]
pub fn begin(file_name: &str, version: &str) -> Session {
    let session = Session::begin_in(&crate::config_store::data_dir(), version);
    if let Some(previous) = session.previous.as_ref() {
        crate::logging::note(
            file_name,
            "session",
            &format!(
                "上次未正常退出（pid={} 开始于 {} 版本={}），任务栏颜色与标签由载荷看门狗兜底还原",
                previous.pid, previous.started, previous.version
            ),
        );
    }
    for name in &session.removed_temps {
        crate::logging::note(
            file_name,
            "session",
            &format!("已删除上次写了一半的临时文件 {name}"),
        );
    }
    session
}

impl Session {
    /// 上一次运行的记录；上次正常退出时为 `None`。
    #[must_use]
    pub fn previous(&self) -> Option<&PreviousRun> {
        self.previous.as_ref()
    }

    /// 这次启动清掉的临时文件名（相对数据目录）。给日志与测试看。
    #[must_use]
    pub fn removed_temps(&self) -> &[String] {
        &self.removed_temps
    }

    /// 真正的文件操作，不写日志——测试可以直接指向临时目录。
    fn begin_in(dir: &Path, version: &str) -> Self {
        let mut removed_temps = Vec::new();
        // 上次可能在 `save_atomic` 的"写完 tmp 还没改名"之间被杀，留下半截文件。
        // 它们已经没有任何用处（真配置要么是旧的、要么是新的），留着只会让人误会。
        for name in [
            format!("{}.tmp", crate::config_store::CONFIG_FILE_NAME),
            format!("{}.tmp", crate::config_store::EXPORT_FILE_NAME),
        ] {
            let path = dir.join(&name);
            if path.exists() && std::fs::remove_file(&path).is_ok() {
                removed_temps.push(name);
            }
        }

        let path = dir.join(SESSION_FILE_NAME);
        let previous = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| parse_marker(&text));
        // 先删旧标记再写新的：中途被杀也不会留下两条互相矛盾的记录。
        let _ = std::fs::remove_file(&path);
        if std::fs::create_dir_all(dir).is_ok() {
            let text = format!(
                "pid={} started={} version={}\n",
                std::process::id(),
                now_text(),
                version
            );
            let _ = std::fs::write(&path, text);
        }

        Self {
            dir: dir.to_path_buf(),
            previous,
            removed_temps,
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.dir.join(SESSION_FILE_NAME));
        // 运行中改过数据目录时，标记会被一起搬到新目录，这里补一刀。
        let _ = std::fs::remove_file(crate::config_store::data_dir().join(SESSION_FILE_NAME));
    }
}

/// 解析标记文本；任何不认识的内容都当作"没有记录"，绝不让启动失败。
///
/// 形态：`pid=1234 started=2026-12-07T02:35:10 version=1.10.1`
fn parse_marker(text: &str) -> Option<PreviousRun> {
    let mut pid = None;
    let mut started = None;
    let mut version = None;
    for token in text.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            continue;
        };
        match key {
            "pid" => pid = value.parse::<u32>().ok(),
            "started" => started = Some(value.to_string()),
            "version" => version = Some(value.to_string()),
            _ => {}
        }
    }
    Some(PreviousRun {
        pid: pid?,
        started: started?,
        version: version.unwrap_or_else(|| "未知".to_string()),
    })
}

/// 本地时间，形如 `2026-12-07T02:35:10`。
///
/// 用 `GetLocalTime` 而不是 `SystemTime`：标记是给人看的，UTC 会让人对着日志算时差。
fn now_text() -> String {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime 无前置条件，只读系统时间。
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个用例独占目录，避免并行测试互踩。
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "wb-session-{tag}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).expect("建临时目录");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn marker_is_written_and_nothing_is_reported_on_first_run() {
        let dir = TempDir::new("first");
        let session = Session::begin_in(dir.path(), "1.10.1");
        assert!(session.previous().is_none(), "首次运行不该报「上次没退」");
        assert!(session.removed_temps().is_empty());
        let text = std::fs::read_to_string(dir.path().join(SESSION_FILE_NAME)).expect("标记必须存在");
        let parsed = parse_marker(&text).expect("标记必须可读");
        assert_eq!(parsed.pid, std::process::id());
        assert_eq!(parsed.version, "1.10.1");
        assert_eq!(parsed.started.len(), 19, "时间必须是 YYYY-MM-DDTHH:MM:SS");
    }

    /// 模拟崩溃：第一个标记没被删掉，第二次启动就必须认出来。
    #[test]
    fn leftover_marker_is_reported_as_previous_run() {
        let dir = TempDir::new("crash");
        let first = Session::begin_in(dir.path(), "1.10.1");
        // 模拟"进程被强杀"：绕过 Drop 直接把标记留在原地。
        std::mem::forget(first);

        let second = Session::begin_in(dir.path(), "1.10.2");
        let previous = second.previous().expect("必须认出上次没收尾");
        assert_eq!(previous.pid, std::process::id());
        assert_eq!(previous.version, "1.10.1");
        // 新标记已经写下，记的是这一次。
        let text = std::fs::read_to_string(dir.path().join(SESSION_FILE_NAME)).expect("标记必须存在");
        assert!(text.contains("version=1.10.2"));
    }

    /// 正常退出（Drop）之后，下次启动不该再报警。
    #[test]
    fn clean_exit_leaves_no_marker() {
        let dir = TempDir::new("clean");
        {
            let _session = Session::begin_in(dir.path(), "1.10.1");
        }
        assert!(!dir.path().join(SESSION_FILE_NAME).exists(), "正常退出必须删掉标记");
        let next = Session::begin_in(dir.path(), "1.10.1");
        assert!(next.previous().is_none());
    }

    /// 半截临时文件必须清掉，真配置一个字节都不能动。
    #[test]
    fn half_written_temp_files_are_removed() {
        let dir = TempDir::new("temp");
        let config = dir.path().join(crate::config_store::CONFIG_FILE_NAME);
        std::fs::write(&config, "{\"schema\":1,\"version\":1,\"values\":[1]}\n").expect("写配置");
        let tmp = dir.path().join(format!("{}.tmp", crate::config_store::CONFIG_FILE_NAME));
        let export_tmp = dir.path().join(format!("{}.tmp", crate::config_store::EXPORT_FILE_NAME));
        std::fs::write(&tmp, "{ 半截").expect("写半截配置");
        std::fs::write(&export_tmp, "{ 半截").expect("写半截导出");

        let session = Session::begin_in(dir.path(), "1.10.1");
        assert_eq!(session.removed_temps().len(), 2);
        assert!(!tmp.exists() && !export_tmp.exists());
        assert!(config.exists(), "真配置必须留着");
    }

    /// 标记内容坏了只当"没有记录"，不能挡住启动。
    #[test]
    fn malformed_marker_is_ignored() {
        let dir = TempDir::new("garbage");
        std::fs::write(dir.path().join(SESSION_FILE_NAME), "这不是标记\n").expect("写垃圾");
        let session = Session::begin_in(dir.path(), "1.10.1");
        assert!(session.previous().is_none());
    }

    /// 缺版本号的旧标记也要能认出来（只有 pid 与时间）。
    #[test]
    fn marker_without_version_still_parses() {
        let parsed = parse_marker("pid=42 started=2026-12-07T02:35:10").expect("必须能读");
        assert_eq!(parsed.pid, 42);
        assert_eq!(parsed.version, "未知");
    }

    #[test]
    fn now_text_has_fixed_shape() {
        let text = now_text();
        assert_eq!(text.len(), 19, "必须是 2026-12-07T02:35:10 这种定长");
        assert_eq!(text.as_bytes()[4], b'-');
        assert_eq!(text.as_bytes()[10], b'T');
    }
}
