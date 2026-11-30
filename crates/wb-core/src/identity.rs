//! 产品身份层：一族产品共用同一套逻辑，但**互斥体 / 数据目录 / 管道名必须互不相同**。
//!
//! # 为什么要有这一层
//!
//! 同一台机器上「随影 ShadeBar」与「栏匠 BarWright」可能同时运行。两者共用
//! `wb-core` 的采样与判定逻辑，但绝不能共用运行时资源：
//!
//! * 互斥体同名 → 后启动的产品被判定为"第二实例"直接退出；
//! * 数据目录同名 → 两个产品的配置互相覆盖；
//! * 管道同名 → 注入载荷收到另一个产品的判定。
//!
//! 因此凡是要拼出"全局唯一字符串"的地方，一律走本模块，不再硬编码。
//!
//! # 用法
//!
//! 产品 exe 启动第一件事（早于任何窗口、任何 IPC）：
//!
//! ```no_run
//! // 产品 exe 的 main 第一句；失败说明本进程已绑定成另一个产品，只能退出。
//! if let Err(e) = wb_core::identity::init(&wb_core::identity::BARWRIGHT) {
//!     eprintln!("{e}");
//!     std::process::exit(1);
//! }
//! ```
//!
//! 之后任何深处代码用 [`current()`] 取身份，不需要层层传参。
//!
//! # 兼容性红线
//!
//! [`SHADEBAR`] 的六个字段是**已发布产品的既有值**，注入载荷 DLL（C++，独立编译）
//! 逐字依赖它们。改动其中任何一个都会让整条注入链路静默失效，
//! 所以 `tests::shadebar_identity_matches_legacy_constants` 把它们与 `lib.rs`
//! 的旧常量逐字比对，作为防回归闸门。

use std::sync::OnceLock;

use crate::{push_u32_decimal, PIPE_DEVICE_PREFIX};

/// 一个产品的全部身份字符串。
///
/// 全部是 `&'static str`：这些值要进互斥体、注册表与管道路径，
/// 必须是编译期常量，不允许运行时拼接出第二个来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductIdentity {
    /// 中文名，如 `随影`。
    pub cn_name: &'static str,
    /// 英文名，如 `ShadeBar`。
    pub en_name: &'static str,
    /// 清单与注册表项使用的稳定应用标识，如 `Yi-One1.ShadeBar`。
    pub app_id: &'static str,
    /// 单实例互斥体名（带 `Local\` 前缀，多用户会话互不影响）。
    pub mutex: &'static str,
    /// 数据目录名（`%LOCALAPPDATA%\<data_dir>\`）。
    pub data_dir: &'static str,
    /// 日志文件名前缀，如 `shadebar-`（完整形态 `<prefix>YYYYMMDD.log`）。
    pub log_prefix: &'static str,
    /// 第二实例激活已有实例的管道全名。
    pub activate_pipe: &'static str,
}

impl ProductIdentity {
    /// 中英并列全名：中文 + 一个空格 + 英文，如 `随影 ShadeBar`。
    ///
    /// 用于窗口标题、`关于` 页、`--version` 输出与 VERSIONINFO 的 `ProductName`。
    #[must_use]
    pub fn full_name(&self) -> String {
        let mut s = String::with_capacity(self.cn_name.len() + 1 + self.en_name.len());
        s.push_str(self.cn_name);
        s.push(' ');
        s.push_str(self.en_name);
        s
    }

    /// 判定下发管道名，形如 `\\.\pipe\ShadeBar.12345`（主进程为服务器，DLL 为客户端）。
    ///
    /// PID 用十进制、无前导零、无填充——与载荷 DLL 的期望格式一致，
    /// 故拼接走 [`push_u32_decimal`] 而不是 `format!`。
    #[must_use]
    pub fn decision_pipe_name(&self, pid: u32) -> String {
        let mut s = String::with_capacity(PIPE_DEVICE_PREFIX.len() + 16);
        s.push_str(PIPE_DEVICE_PREFIX);
        s.push_str(self.data_dir);
        s.push('.');
        // u32 十进制最长 10 位，上面 reserve 了 16 字节，不会重分配。
        push_u32_decimal(&mut s, pid);
        s
    }
}

/// 随影 ShadeBar 的身份。
///
/// **六个字段都是已发布版本的既有值**，与 `lib.rs` 的旧常量逐字一致
/// （互斥体、数据目录、日志前缀、激活管道被注入载荷 DLL 依赖）。
pub const SHADEBAR: ProductIdentity = ProductIdentity {
    cn_name: "随影",
    en_name: "ShadeBar",
    app_id: "Yi-One1.ShadeBar",
    mutex: r"Local\ShadeBar.SingleInstance",
    data_dir: "ShadeBar",
    log_prefix: "shadebar-",
    activate_pipe: r"\\.\pipe\ShadeBar.activate",
};

/// 栏匠 BarWright 的身份。
///
/// 与 [`SHADEBAR`] 的互斥体 / 数据目录 / 激活管道 / app_id / 日志前缀全部不同，
/// 保证两个产品可以同时运行且互不干扰。
pub const BARWRIGHT: ProductIdentity = ProductIdentity {
    cn_name: "栏匠",
    en_name: "BarWright",
    app_id: "Yi-One1.BarWright",
    mutex: r"Local\BarWright.SingleInstance",
    data_dir: "BarWright",
    log_prefix: "barwright-",
    activate_pipe: r"\\.\pipe\BarWright.activate",
};

/// 本进程当前生效的产品身份。
static CURRENT: OnceLock<&'static ProductIdentity> = OnceLock::new();

/// 身份初始化失败：本进程已经绑定了**另一个**产品身份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitError {
    /// 已经生效的身份（保持不变）。
    pub existing: &'static ProductIdentity,
    /// 本次试图设置、但被拒绝的身份。
    pub requested: &'static ProductIdentity,
}

impl core::fmt::Display for InitError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "身份已被绑定为 {}，无法改为 {}（身份决定互斥体与数据目录，运行中不可切换）",
            self.existing.full_name(),
            self.requested.full_name()
        )
    }
}

impl std::error::Error for InitError {}

/// 设定本进程的产品身份。产品 exe 的 `main` 第一句调用，早于任何窗口与 IPC。
///
/// # 语义（写清，免得调用方猜）
///
/// * 首次调用**必定成功**；
/// * 再次用**同一个**身份调用视为成功（幂等：库与 app 各自 init 一次也没事）；
/// * 用**不同**身份调用返回 [`Err`]，且**不覆盖**已生效的身份。
///
/// 用 `Result` 而不是 `assert!`：身份决定互斥体与数据目录，运行中切换等于把两个
/// 产品混成一个进程，属于调用方的编程错误，应由调用方打印并退出；
/// 而本 crate 全局禁 `panic!`/`unwrap`（§11.2），内部不允许 assert。
///
/// # Errors
///
/// 本进程已被绑定为另一个产品身份时返回 [`InitError`]，`existing` 给出已生效的身份。
pub fn init(id: &'static ProductIdentity) -> Result<(), InitError> {
    if let Some(existing) = CURRENT.get().copied() {
        return if core::ptr::eq(existing, id) {
            Ok(())
        } else {
            Err(InitError {
                existing,
                requested: id,
            })
        };
    }
    if CURRENT.set(id).is_ok() {
        return Ok(());
    }
    // 竞争失败：另一个线程刚刚设置了身份，取它作为 existing。
    Err(InitError {
        existing: CURRENT.get().copied().unwrap_or(&SHADEBAR),
        requested: id,
    })
}

/// 取本进程当前生效的产品身份。
///
/// **未调用 [`init`] 时返回 [`SHADEBAR`]**：随影是既有产品，历史代码与既有测试
/// 全都默认跑在随影身份下，这个默认值保证它们的语义一字不变。
#[must_use]
pub fn current() -> &'static ProductIdentity {
    CURRENT.get().copied().unwrap_or(&SHADEBAR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        decision_pipe_name, ACTIVATE_PIPE_NAME, APP_ID, DATA_DIR_NAME, LOG_FILE_PREFIX,
        PRODUCT_NAME, PRODUCT_NAME_EN, PRODUCT_NAME_ZH, SINGLE_INSTANCE_MUTEX,
    };

    /// 防回归闸门：随影身份必须与 `lib.rs` 的旧常量逐字一致。
    ///
    /// 这七个字符串被独立编译的 C++ 注入载荷逐字依赖，改一个就整条链路失效，
    /// 而失效现场是"任务栏不变色"——没有崩溃、没有日志，最难查。
    /// 因此这里不比对"含义"，只比对**字节**。
    #[test]
    fn shadebar_identity_matches_legacy_constants() {
        assert_eq!(SHADEBAR.cn_name, PRODUCT_NAME_ZH, "cn_name 漂移");
        assert_eq!(SHADEBAR.en_name, PRODUCT_NAME_EN, "en_name 漂移");
        assert_eq!(SHADEBAR.full_name(), PRODUCT_NAME, "full_name 漂移");
        assert_eq!(SHADEBAR.app_id, APP_ID, "app_id 漂移");
        assert_eq!(SHADEBAR.mutex, SINGLE_INSTANCE_MUTEX, "mutex 漂移");
        assert_eq!(SHADEBAR.data_dir, DATA_DIR_NAME, "data_dir 漂移");
        assert_eq!(SHADEBAR.log_prefix, LOG_FILE_PREFIX, "log_prefix 漂移");
        assert_eq!(
            SHADEBAR.activate_pipe, ACTIVATE_PIPE_NAME,
            "activate_pipe 漂移"
        );
    }

    /// 两个产品不许共用任何运行时资源，否则同时运行必然互相踩。
    #[test]
    fn products_never_share_runtime_resources() {
        assert_ne!(SHADEBAR.mutex, BARWRIGHT.mutex, "互斥体同名会互踢");
        assert_ne!(
            SHADEBAR.data_dir, BARWRIGHT.data_dir,
            "数据目录同名会互相覆盖配置"
        );
        assert_ne!(
            SHADEBAR.activate_pipe, BARWRIGHT.activate_pipe,
            "激活管道同名会激活错进程"
        );
        assert_ne!(
            SHADEBAR.app_id, BARWRIGHT.app_id,
            "app_id 同名会混淆重启登记"
        );
        assert_ne!(
            SHADEBAR.log_prefix, BARWRIGHT.log_prefix,
            "日志前缀同名会混日志"
        );
        assert_ne!(
            SHADEBAR.full_name(),
            BARWRIGHT.full_name(),
            "对外名称必须可区分"
        );
    }

    /// 判定管道名的拼接方式必须与旧函数逐字一致（含十进制无前导零）。
    #[test]
    fn decision_pipe_name_matches_legacy_function() {
        for pid in [0u32, 1, 9, 10, 12345, u32::MAX] {
            assert_eq!(
                SHADEBAR.decision_pipe_name(pid),
                decision_pipe_name(pid),
                "pid={pid} 时管道名与旧函数不一致"
            );
        }
        assert_eq!(
            SHADEBAR.decision_pipe_name(12345),
            r"\\.\pipe\ShadeBar.12345"
        );
        assert_eq!(
            BARWRIGHT.decision_pipe_name(12345),
            r"\\.\pipe\BarWright.12345"
        );
        assert_ne!(
            SHADEBAR.decision_pipe_name(1),
            BARWRIGHT.decision_pipe_name(1),
            "同 PID 下两个产品的判定管道必须不同"
        );
    }

    /// 未 init 时默认随影身份——既有调用点与既有测试依赖这个默认值。
    ///
    /// 注意：本 crate 的测试里没有任何一处调用 `init`（身份是进程级全局状态，
    /// 在并行测试里 init 会让其他用例结果依赖执行顺序），所以此断言是确定的。
    #[test]
    fn current_defaults_to_shadebar_before_init() {
        assert_eq!(current(), &SHADEBAR);
    }

    /// init 的失败语义：拒绝把已绑定的身份改掉。
    ///
    /// `InitError` 的文案要能直接打到控制台，所以这里断言它带上了两个产品名。
    #[test]
    fn init_error_message_names_both_products() {
        let err = InitError {
            existing: &SHADEBAR,
            requested: &BARWRIGHT,
        };
        let msg = err.to_string();
        assert!(
            msg.contains("随影 ShadeBar"),
            "错误信息缺少已生效身份：{msg}"
        );
        assert!(
            msg.contains("栏匠 BarWright"),
            "错误信息缺少请求身份：{msg}"
        );
    }
}
