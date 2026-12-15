//! payload.log 写入：目录为 DLL 所在目录（兜底 %LOCALAPPDATA%\ShadeBar）。

use std::fmt::Arguments;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::util;

const LOG_LIMIT: u64 = 262_144;

struct LogState {
    dir: Option<PathBuf>,
    path: Option<PathBuf>,
    bytes: u64,
}

static LOG: Mutex<LogState> = Mutex::new(LogState {
    dir: None,
    path: None,
    bytes: 0,
});

fn lock() -> std::sync::MutexGuard<'static, LogState> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn setup_logging() {
    let mut st = lock();
    if let Some(file) = util::current_module_path() {
        if let Some(parent) = file.parent() {
            st.dir = Some(parent.to_path_buf());
            st.path = Some(parent.join("payload.log"));
            return;
        }
    }
    if let Some(dir) = util::local_appdata_dir() {
        let _ = std::fs::create_dir_all(&dir);
        st.path = Some(dir.join("payload.log"));
        st.dir = Some(dir);
    }
}

pub fn local_dir() -> Option<PathBuf> {
    lock().dir.clone()
}

pub fn write_log(args: Arguments<'_>) {
    let msg = format!("{args}");
    let st_time = unsafe { GetLocalTime() };
    let line = format!(
        "[{:02}:{:02}:{:02}.{:03}] {}\n",
        st_time.wHour, st_time.wMinute, st_time.wSecond, st_time.wMilliseconds, msg
    );
    let bytes = line.as_bytes();
    let mut st = lock();
    let Some(path) = st.path.clone() else {
        return;
    };
    if st.bytes > LOG_LIMIT {
        if let Ok(f) = File::create(&path) {
            drop(f);
        }
        st.bytes = 0;
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        if f.write_all(bytes).is_ok() {
            st.bytes += bytes.len() as u64;
        }
    }
}

#[macro_export]
macro_rules! logw {
    ($($arg:tt)*) => {{
        $crate::logs::write_log(format_args!($($arg)*));
    }};
}
