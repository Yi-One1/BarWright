//! 「任务栏按钮不合并」：写系统原生设置，记录并还原用户原值。
//!
//! 只碰一个值：`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`
//! 下的 `TaskbarGlomLevel`（DWORD）：
//!
//! | 值 | 含义 |
//! |---|---|
//! | 0 | 始终合并 |
//! | 1 | 任务栏满了才合并 |
//! | 2 | 从不合并 |
//!
//! 写完后必须广播 `WM_SETTINGCHANGE`（`"TraySettings"`）才会即时生效——实测
//! 只写注册表不广播时任务栏不变。广播参数与设置页同一动作，不重启 explorer。
//!
//! # 为什么记录原值
//!
//! 用户原本可能选的是 0 或 1。关闭本功能时必须写回**他自己的**原值，
//! 而不是一律写 0；原值（含"原本不存在这个值"）记录在数据目录的
//! [`STATE_FILE_NAME`] 里，关闭功能或被卸载后由本模块还原。
//!
//! # 已知边界
//!
//! 只处理主任务栏的 `TaskbarGlomLevel`。多显示器副任务栏的
//! `MMTaskbarGlomLevel` 不跟随本开关，留待后续单独处理。

use std::path::{Path, PathBuf};

use windows::core::w;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_SAM_FLAGS, REG_VALUE_TYPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};

/// 「始终合并」。
pub const LEVEL_ALWAYS_COMBINE: u32 = 0;
/// 「任务栏满了才合并」。
pub const LEVEL_COMBINE_WHEN_FULL: u32 = 1;
/// 「从不合并」——本功能要写入的档位。
pub const LEVEL_NEVER_COMBINE: u32 = 2;

/// 注册表值名。
pub const VALUE_NAME: &str = "TaskbarGlomLevel";

/// 原值记录文件名（落在产品数据目录）。
pub const STATE_FILE_NAME: &str = "glom-unmerge.state";

/// 记录下来的系统原值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// 原本没有这个值；还原时删掉它。
    Absent,
    /// 原本的值。
    Level(u32),
}

impl Recorded {
    /// 由"读到的当前值"生成记录。
    #[must_use]
    pub const fn from_level(level: Option<u32>) -> Self {
        match level {
            Some(v) => Self::Level(v),
            None => Self::Absent,
        }
    }

    /// 还原时要写回的值；`None` 表示删除该值。
    #[must_use]
    pub const fn as_option(self) -> Option<u32> {
        match self {
            Self::Absent => None,
            Self::Level(v) => Some(v),
        }
    }

    /// 落盘文本（单行）。
    #[must_use]
    pub fn encode(self) -> String {
        match self {
            Self::Absent => String::from("absent\n"),
            Self::Level(v) => format!("level={v}\n"),
        }
    }

    /// 解析落盘文本；无法识别返回 `None`（按"没有记录"处理，不猜）。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text == "absent" {
            return Some(Self::Absent);
        }
        text.strip_prefix("level=")?.parse().ok().map(Self::Level)
    }
}

/// 一个"合并等级"的读写后端。抽成 trait 只为单测：真实现固定是注册表。
trait LevelBackend {
    fn read(&self) -> Result<Option<u32>, String>;
    fn write(&self, level: Option<u32>) -> Result<(), String>;
    fn broadcast(&self);
}

/// 注册表后端。
struct RegistryLevels;

impl LevelBackend for RegistryLevels {
    fn read(&self) -> Result<Option<u32>, String> {
        read_level()
    }

    fn write(&self, level: Option<u32>) -> Result<(), String> {
        match level {
            Some(v) => write_level(v),
            None => delete_level(),
        }
    }

    fn broadcast(&self) {
        let _ = broadcast_settings_change();
    }
}

/// 读当前「合并任务栏按钮」等级；值不存在返回 `Ok(None)`。
///
/// # Errors
///
/// 注册表打不开或读取失败时返回错误描述。
pub fn read_level() -> Result<Option<u32>, String> {
    let key = open_advanced(KEY_QUERY_VALUE)?;
    let mut kind = REG_VALUE_TYPE::default();
    let mut data = 0u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: data/len 指向本栈变量，大小匹配 REG_DWORD。
    let rc = unsafe {
        RegQueryValueExW(
            key,
            w!("TaskbarGlomLevel"),
            None,
            Some(&mut kind),
            Some(std::ptr::addr_of_mut!(data).cast()),
            Some(&mut len),
        )
    };
    // SAFETY: key 由 open_advanced 打开。
    unsafe {
        let _ = RegCloseKey(key);
    }
    match rc {
        ERROR_SUCCESS if kind == REG_DWORD && len as usize == std::mem::size_of::<u32>() => {
            Ok(Some(data))
        }
        ERROR_SUCCESS => Err(format!("{VALUE_NAME} 不是预期的 DWORD")),
        ERROR_FILE_NOT_FOUND => Ok(None),
        other => Err(format!("读取 {VALUE_NAME} 失败（错误码 {}）", other.0)),
    }
}

/// 写「从不合并」之类的等级并广播即时生效。
///
/// # Errors
///
/// 注册表打不开或写入失败时返回错误描述。
pub fn write_level(level: u32) -> Result<(), String> {
    let key = open_advanced(KEY_SET_VALUE)?;
    let bytes = level.to_le_bytes();
    // SAFETY: bytes 是 4 字节 DWORD 的小端表示。
    let rc = unsafe { RegSetValueExW(key, w!("TaskbarGlomLevel"), 0, REG_DWORD, Some(&bytes)) };
    // SAFETY: key 由 open_advanced 打开。
    unsafe {
        let _ = RegCloseKey(key);
    }
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("写入 {VALUE_NAME} 失败（错误码 {}）", rc.0))
    }
}

/// 删除该值（还原"原本不存在"）。
///
/// # Errors
///
/// 注册表打不开或删除失败时返回错误描述。
pub fn delete_level() -> Result<(), String> {
    let key = open_advanced(KEY_SET_VALUE)?;
    // SAFETY: value 名是静态字符串。
    let rc = unsafe { RegDeleteValueW(key, w!("TaskbarGlomLevel")) };
    // SAFETY: key 由 open_advanced 打开。
    unsafe {
        let _ = RegCloseKey(key);
    }
    // 值本来就不存在也算成功：还原目标是"不存在"。
    if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("删除 {VALUE_NAME} 失败（错误码 {}）", rc.0))
    }
}

/// 广播系统设置变更，让任务栏立即重读 `TaskbarGlomLevel`。
///
/// 返回是否至少有一个窗口应答；超时/无人应答按失败处理，
/// 但调用方通常只需记日志，下一步的用户操作会自然重试。
///
/// # Errors
///
/// 广播超时或失败时返回错误描述。
pub fn broadcast_settings_change() -> Result<(), String> {
    let target: Vec<u16> = "TraySettings"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: target 在调用期间存活；参数与设置页修改时系统发出的广播一致。
    let ret = unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(target.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            2000,
            None,
        )
    };
    if ret.0 == 0 {
        Err("广播 WM_SETTINGCHANGE 超时".to_string())
    } else {
        Ok(())
    }
}

/// 状态文件路径（`<数据目录>\glom-unmerge.state`）。
#[must_use]
pub fn state_path() -> PathBuf {
    crate::data_dir().join(STATE_FILE_NAME)
}

/// 按开关状态收敛系统设置：`true` 写入「从不合并」，`false` 还原记录的原值。
///
/// 返回一句可直接写日志的结果说明。
///
/// # Errors
///
/// 注册表读写失败或状态文件无法落盘时返回错误描述。
pub fn apply(on: bool) -> Result<String, String> {
    apply_with(&RegistryLevels, &state_path(), on)
}

fn apply_with<B: LevelBackend>(backend: &B, path: &Path, on: bool) -> Result<String, String> {
    if on {
        let current = backend.read()?;
        if read_recorded(path).is_none() {
            write_recorded(path, Recorded::from_level(current))?;
        }
        if current == Some(LEVEL_NEVER_COMBINE) {
            return Ok("不合并：系统已是「从不合并」，未改动".to_string());
        }
        backend.write(Some(LEVEL_NEVER_COMBINE))?;
        backend.broadcast();
        Ok(format!(
            "不合并：已写入「从不合并」（原值：{}）",
            describe(current)
        ))
    } else {
        let Some(recorded) = read_recorded(path) else {
            return Ok("不合并：没有记录过系统原值，未改动".to_string());
        };
        backend.write(recorded.as_option())?;
        backend.broadcast();
        remove_recorded(path);
        Ok(format!(
            "不合并：已还原系统原值（{}）",
            describe(recorded.as_option())
        ))
    }
}

/// 按「合并 / 不合并」两个明确状态收敛系统设置。
///
/// 与 [`apply`] 的区别：那一个是"打开就动、关闭就还原"的**单向开关**，
/// 关闭等于放弃控制权；这一组是**两个状态都要写**——打开写「始终合并」、
/// 关闭写「从不合并」，因为界面上它俩是一对反义开关，用户点哪边系统就该是
/// 哪边，而不是点关闭就交给系统自己决定。
///
/// 两种状态都不改用户的原值记录：退出时仍由 [`apply`] 的 `false` 分支写回原值。
///
/// # Errors
///
/// 注册表读写失败或状态文件无法落盘时返回错误描述。
pub fn apply_merge(merge: bool) -> Result<String, String> {
    apply_merge_with(&RegistryLevels, &state_path(), merge)
}

fn apply_merge_with<B: LevelBackend>(
    backend: &B,
    path: &Path,
    merge: bool,
) -> Result<String, String> {
    let target = if merge {
        LEVEL_ALWAYS_COMBINE
    } else {
        LEVEL_NEVER_COMBINE
    };
    let current = backend.read()?;
    // 先记原值，再写目标值：中途失败时至少留下"我来过"的痕迹，
    // 下次退出还原不会把用户的 1 当成默认值扔掉。
    if read_recorded(path).is_none() && current != Some(target) {
        write_recorded(path, Recorded::from_level(current))?;
    }
    if current == Some(target) {
        return Ok(format!(
            "合并：系统已是「{}」，未改动",
            describe(Some(target))
        ));
    }
    backend.write(Some(target))?;
    backend.broadcast();
    Ok(format!(
        "合并：已写入「{}」（原值：{}）",
        describe(Some(target)),
        describe(current)
    ))
}

fn describe(level: Option<u32>) -> String {
    match level {
        None => "值不存在".to_string(),
        Some(LEVEL_ALWAYS_COMBINE) => "0 始终合并".to_string(),
        Some(LEVEL_COMBINE_WHEN_FULL) => "1 满了才合并".to_string(),
        Some(LEVEL_NEVER_COMBINE) => "2 从不合并".to_string(),
        Some(other) => other.to_string(),
    }
}

fn open_advanced(access: REG_SAM_FLAGS) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    // SAFETY: 静态子键路径；成功时由调用方负责 RegCloseKey。
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"),
            0,
            access,
            &mut key,
        )
    };
    if rc == ERROR_SUCCESS {
        Ok(key)
    } else {
        Err(format!(
            "打开注册表 Explorer\\Advanced 失败（错误码 {}）",
            rc.0
        ))
    }
}

fn read_recorded(path: &Path) -> Option<Recorded> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| Recorded::parse(&t))
}

fn write_recorded(path: &Path, recorded: Recorded) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败：{e}"))?;
    let tmp = path.with_extension("state.tmp");
    std::fs::write(&tmp, recorded.encode()).map_err(|e| format!("写状态文件失败：{e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("落盘状态文件失败：{e}"))?;
    Ok(())
}

fn remove_recorded(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!(
            "wb-glom-unmerge-{name}-{}-{nanos}.state",
            std::process::id()
        ))
    }

    /// 假后端：记录调用顺序与写入值，不碰真实注册表。
    struct FakeLevels {
        current: std::cell::Cell<Option<u32>>,
        writes: std::cell::RefCell<Vec<Option<u32>>>,
        broadcasts: std::cell::Cell<u32>,
    }

    impl FakeLevels {
        fn new(current: Option<u32>) -> Self {
            Self {
                current: std::cell::Cell::new(current),
                writes: std::cell::RefCell::new(Vec::new()),
                broadcasts: std::cell::Cell::new(0),
            }
        }
    }

    impl LevelBackend for FakeLevels {
        fn read(&self) -> Result<Option<u32>, String> {
            Ok(self.current.get())
        }
        fn write(&self, level: Option<u32>) -> Result<(), String> {
            self.writes.borrow_mut().push(level);
            self.current.set(level);
            Ok(())
        }
        fn broadcast(&self) {
            self.broadcasts.set(self.broadcasts.get() + 1);
        }
    }

    #[test]
    fn recorded_roundtrips_through_text() {
        for recorded in [
            Recorded::Absent,
            Recorded::Level(0),
            Recorded::Level(1),
            Recorded::Level(2),
        ] {
            assert_eq!(Recorded::parse(&recorded.encode()), Some(recorded));
        }
        assert_eq!(Recorded::parse("garbage"), None, "未知文本不得猜");
    }

    #[test]
    fn enable_records_original_once_then_writes_never_combine() {
        let backend = FakeLevels::new(Some(LEVEL_COMBINE_WHEN_FULL));
        let path = unique("enable");

        let first = apply_with(&backend, &path, true).expect("启用必须成功");
        assert!(first.contains("从不合并"), "{first}");
        assert_eq!(*backend.writes.borrow(), vec![Some(LEVEL_NEVER_COMBINE)]);
        assert_eq!(read_recorded(&path), Some(Recorded::Level(1)));
        assert_eq!(backend.broadcasts.get(), 1, "写值后必须广播");

        // 第二次启用：已是 2，不得覆盖记录的原值，也不重复写。
        backend.writes.borrow_mut().clear();
        let second = apply_with(&backend, &path, true).expect("重复启用必须成功");
        assert!(second.contains("已是"), "{second}");
        assert!(backend.writes.borrow().is_empty(), "已是目标值时不重复写");
        assert_eq!(
            read_recorded(&path),
            Some(Recorded::Level(1)),
            "原值记录不得被第二次启用覆盖"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn disable_restores_recorded_value_and_clears_state() {
        let backend = FakeLevels::new(Some(LEVEL_NEVER_COMBINE));
        let path = unique("disable");
        write_recorded(&path, Recorded::Level(0)).expect("写记录");

        let msg = apply_with(&backend, &path, false).expect("关闭必须成功");
        assert!(msg.contains("已还原"), "{msg}");
        assert_eq!(*backend.writes.borrow(), vec![Some(LEVEL_ALWAYS_COMBINE)]);
        assert_eq!(backend.current.get(), Some(LEVEL_ALWAYS_COMBINE));
        assert_eq!(backend.broadcasts.get(), 1);
        assert_eq!(read_recorded(&path), None, "还原后必须清掉记录");
    }

    /// 原本没有这个值：关闭时必须删除它，而不是写 0。
    #[test]
    fn disable_deletes_value_that_did_not_exist() {
        let backend = FakeLevels::new(Some(LEVEL_NEVER_COMBINE));
        let path = unique("absent");
        write_recorded(&path, Recorded::Absent).expect("写记录");

        apply_with(&backend, &path, false).expect("关闭必须成功");
        assert_eq!(*backend.writes.borrow(), vec![None]);
        assert_eq!(backend.current.get(), None);
        let _ = std::fs::remove_file(&path);
    }

    /// 没有记录（从未启用过）时关闭不得动系统设置。
    #[test]
    fn disable_without_record_does_nothing() {
        let backend = FakeLevels::new(Some(LEVEL_NEVER_COMBINE));
        let path = unique("norecord");
        let msg = apply_with(&backend, &path, false).expect("关闭必须成功");
        assert!(msg.contains("未改动"), "{msg}");
        assert!(backend.writes.borrow().is_empty());
        assert_eq!(backend.broadcasts.get(), 0);
    }

    /// 「合并」打开 = 写 0（始终合并），而不是还原系统原值。
    ///
    /// 这条锁的是语义：界面上它是一对反义开关，打开必须让系统真的合并，
    /// 不能变成"关掉控制权、交给系统自己决定"。
    #[test]
    fn merge_on_writes_always_combine_and_records_original() {
        let backend = FakeLevels::new(Some(LEVEL_COMBINE_WHEN_FULL));
        let path = unique("merge-on");

        let msg = apply_merge_with(&backend, &path, true).expect("合并必须成功");
        assert!(msg.contains("始终合并"), "{msg}");
        assert_eq!(*backend.writes.borrow(), vec![Some(LEVEL_ALWAYS_COMBINE)]);
        assert_eq!(backend.broadcasts.get(), 1, "写值后必须广播");
        assert_eq!(
            read_recorded(&path),
            Some(Recorded::Level(LEVEL_COMBINE_WHEN_FULL)),
            "必须记下用户原值，退出才能还原"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// 「合并」关闭 = 写 2（从不合并），且不覆盖已记录的原值。
    #[test]
    fn merge_off_writes_never_combine_without_overwriting_record() {
        let backend = FakeLevels::new(Some(LEVEL_ALWAYS_COMBINE));
        let path = unique("merge-off");
        write_recorded(&path, Recorded::Level(LEVEL_COMBINE_WHEN_FULL)).expect("写记录");

        let msg = apply_merge_with(&backend, &path, false).expect("不合并必须成功");
        assert!(msg.contains("从不合并"), "{msg}");
        assert_eq!(*backend.writes.borrow(), vec![Some(LEVEL_NEVER_COMBINE)]);
        assert_eq!(
            read_recorded(&path),
            Some(Recorded::Level(LEVEL_COMBINE_WHEN_FULL)),
            "来回拨开关不得把原值换成上一次的中间值"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// 已经是目标值时：不写注册表、也不留记录。
    ///
    /// 留记录反而有害——退出时"还原"会把一个我们从没改过的值写一遍，
    /// 用户看到的是一次毫无理由的注册表写入。
    #[test]
    fn merge_noop_writes_nothing_and_records_nothing() {
        let backend = FakeLevels::new(Some(LEVEL_ALWAYS_COMBINE));
        let path = unique("merge-noop");

        let msg = apply_merge_with(&backend, &path, true).expect("幂等必须成功");
        assert!(msg.contains("未改动"), "{msg}");
        assert!(backend.writes.borrow().is_empty(), "已是目标值时不写注册表");
        assert_eq!(read_recorded(&path), None, "没动过就不该留记录");
        let _ = std::fs::remove_file(&path);
    }
}
