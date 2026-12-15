//! 自动更新：检查 GitHub Release、下载安装包、静默升级。
//!
//! # 两个产品共用同一份实现
//!
//! 差异只有"怎么认自己的发布"与"安装后拉起的 exe 叫什么"，全部由 [`Policy`]
//! 传入。栏匠与随影都调这里，不再各写一套。
//!
//! # 边界
//!
//! * 只认自己的 tag。仓库里两个产品的 Release 混在一起，用 `releases/latest`
//!   会拿到另一个产品的版本，所以**必须**按 tag 过滤。
//! * **只有安装版能自动替换**。便携版没有可依附的安装目录，只提示、
//!   并把用户送到发布页。
//! * 安装包必须带 GitHub 资产 `digest`（sha256）；拿不到哈希时不自动安装，
//!   避免"下载到什么就执行什么"。
//!
//! # 安装版怎么认
//!
//! 安装器写 `HKCU\<policy.registry_subkey>\InstallDir`；只有当前 exe 所在目录
//! 与它相同才算安装版。便携版解压在任意目录，这个值要么不存在，要么指向别处。
//!
//! # "无感替换"怎么做到
//!
//! 安装器要覆盖正在运行的 exe，所以不能在当前进程里直接执行安装包：
//!
//! 1. 先把当前 exe **复制**到 `%TEMP%`（复制体不再锁住原 exe）；
//! 2. 复制体以 `--apply-update` 启动，等原进程退出后静默运行安装包 `/S`；
//! 3. 安装完由复制体拉起新版本，自己退出。
//!
//! 不用 `.cmd` / PowerShell 脚本：用户名或安装路径可能含中文，批处理按 OEM
//! 代码页解析会损坏路径；复制体之间传参由 `std::process::Command` 负责，
//! 全程 Unicode。

// 测试构建不联网、不碰注册表、不启动进程；相关常量与 API 在单测里"未使用"
// 是预期行为。
#![cfg_attr(test, allow(dead_code))]

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;

/// 发布列表（已按 tag 过滤，不依赖 API 的 latest 语义）。
const RELEASES_API: &str = "https://api.github.com/repos/Yi-One1/BarWright/releases?per_page=30";
/// API 不可用时的回退：公开订阅源没有频率限制，也不要求 `Accept` 头。
///
/// 只能在里面拿到 tag 与发布页，拿不到安装包地址，所以回退时只提示、
/// 不提供一键安装。
const RELEASES_ATOM: &str = "https://github.com/Yi-One1/BarWright/releases.atom";
/// GitHub API 要求的媒体类型与版本；缺了它们，部分出口 IP 会直接 403。
const API_HEADERS: &str =
    "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
/// 给"便携版手动下载"与"发布不完整"两种情况打开的页面。
pub const RELEASE_PAGE: &str = "https://github.com/Yi-One1/BarWright/releases";
/// 安装器写入的安装目录值名。
pub const REG_INSTALL_DIR: &str = "InstallDir";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SYNCHRONIZE: u32 = 0x0010_0000;

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

const HKEY_CURRENT_USER: usize = 0x8000_0001;
const ERROR_SUCCESS: i32 = 0;
const RRF_RT_REG_SZ: u32 = 0x0000_0002;

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: usize,
        sub_key: *const u16,
        value_name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut u8,
        cb_data: *mut u32,
    ) -> i32;
}

/// 一个产品的更新策略。差异只在这里。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// 安装标记所在的注册表子键（与数据目录指针同一处）。
    pub registry_subkey: &'static str,
    /// 自家 Release tag 前缀，例如 `barwright-v`。
    pub tag_prefix: &'static str,
    /// 是否同时接受不带前缀的 `v1.2.3`（随影的历史发布就是这种）。
    pub accept_plain_v: bool,
    /// 安装包文件名里的产品名，例如 `BarWright`（拼成
    /// `BarWright-v<版本>-x64-setup.exe`，见 [`setup_asset_name`]）。
    pub asset_prefix: &'static str,
    /// 安装器写入的程序文件名。
    pub exe_name: &'static str,
    /// HTTP `User-Agent` 里的产品名。
    pub user_agent: &'static str,
    /// `%TEMP%` 里的目录/文件前缀。
    pub temp_prefix: &'static str,
}

/// 交给窗口显示的更新状态。
///
/// 与 `wb_ui::UpdateInfo` 字段一一对应，但**不依赖窗口层**：共享壳不能拖进
/// Tauri。产品侧用一行映射转换。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    /// 状态：`idle` / `checking` / `up-to-date` / `available` / `downloading` / `error`。
    pub state: String,
    /// 当前版本。
    pub current: String,
    /// 可用新版本（没有时为 `None`）。
    pub latest: Option<String>,
    /// 当前运行的是不是安装版。
    pub installed: bool,
    /// 给用户看的一行说明。
    pub note: Option<String>,
    /// 新版本的更新内容（Release 正文压成纯文本）；拿不到时为 `None`。
    pub notes: Option<String>,
    /// 能不能直接点按钮完成安装。
    pub can_install: bool,
}

/// 更新状态。字符串形态直接交给窗口显示，窗口层不认识这些语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// 还没检查过（或进程刚起来，后台检查还没回来）。
    Idle,
    /// 正在检查。
    Checking,
    /// 已是最新版本。
    UpToDate,
    /// 有新版本。
    Available,
    /// 正在下载。
    Downloading,
    /// 上一次检查或下载失败。
    Error,
}

impl State {
    fn key(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::UpToDate => "up-to-date",
            Self::Available => "available",
            Self::Downloading => "downloading",
            Self::Error => "error",
        }
    }
}

/// 检查/下载的全部结果。窗口只读其中的 `to_info()`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// 当前状态。
    pub state: State,
    /// 当前版本（本 exe）。
    pub current: String,
    /// 可用的新版本。
    pub latest: Option<String>,
    /// 本进程是不是安装版。
    pub installed: bool,
    /// 给用户看的一行说明。
    pub note: Option<String>,
    /// 新版本的更新内容（纯文本）；订阅源回退时拿不到正文，为 `None`。
    pub notes: Option<String>,
    /// 安装包地址（内部用，不交给窗口）。
    pub setup_url: Option<String>,
    /// 安装包 SHA-256（小写十六进制，来自 GitHub 资产的 `digest`；内部用）。
    pub setup_digest: Option<String>,
    /// 这一版对应的发布页（便携版或发布不完整时打开它）。
    pub page_url: String,
}

impl Status {
    /// 进程刚起来时的状态：还没检查。
    #[must_use]
    pub fn idle(current: &str, installed: bool) -> Self {
        Self {
            state: State::Idle,
            current: current.to_string(),
            latest: None,
            installed,
            note: None,
            notes: None,
            setup_url: None,
            setup_digest: None,
            page_url: RELEASE_PAGE.to_string(),
        }
    }

    /// 窗口读到的形态。
    #[must_use]
    pub fn to_info(&self) -> Info {
        Info {
            state: self.state.key().to_string(),
            current: self.current.clone(),
            latest: self.latest.clone(),
            installed: self.installed,
            note: self.note.clone(),
            notes: self.notes.clone(),
            can_install: self.can_install(),
        }
    }

    /// 能不能直接点「更新」。
    #[must_use]
    pub fn can_install(&self) -> bool {
        self.state == State::Available
            && self.installed
            && self.setup_url.is_some()
            && self.setup_digest.is_some()
    }
}

/// 一个候选版本（从发布列表里挑出来的）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// 版本号（去掉 tag 前缀）。
    pub version: String,
    /// 安装包下载地址。
    pub setup_url: Option<String>,
    /// 安装包 SHA-256（小写十六进制，来自 GitHub 资产的 `digest`）。
    pub setup_digest: Option<String>,
    /// 发布页。
    pub page_url: String,
    /// 发布正文压成的纯文本；订阅源回退或正文为空时为 `None`。
    pub notes: Option<String>,
}

/// 查一次更新。网络失败也返回 `Status`（状态为 `Error`），不向上抛——
/// 调用方只关心"该给窗口看什么"。
#[must_use]
pub fn check(policy: &Policy, current: &str, installed: bool) -> Status {
    // 验收用：仅调试构建可用环境变量伪造"有新版本"，正式发布不编译这段。
    #[cfg(debug_assertions)]
    if let Some(status) = fake_status_from_env(current, installed) {
        return status;
    }
    let agent = format!("{}/{current}", policy.user_agent);
    let status = Status {
        state: State::Checking,
        ..Status::idle(current, installed)
    };
    // 先走 API：能拿到安装包地址与 GitHub 资产哈希，安装版可以一键更新。
    if let Ok(bytes) = crate::net::get_with_headers(RELEASES_API, &agent, API_HEADERS, 6000) {
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(result) = pick_release(policy, &text, current) {
            return finish(status, result, installed);
        }
    }

    // API 失败（403 频率限制、出口 IP 被挡、DNS 等）时回退到订阅源。
    // 订阅源只有 tag 与发布页，但足够回答"有没有新版本"。
    match crate::net::get(RELEASES_ATOM, &agent, 6000) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            finish(
                status,
                pick_release_from_atom(policy, &text, current),
                installed,
            )
        }
        Err(_) => {
            let mut failed = status;
            failed.state = State::Error;
            failed.note = Some(String::from(
                "检查更新失败：无法访问 GitHub（可能是网络或频率限制），请稍后重试。",
            ));
            failed
        }
    }
}

/// 把"挑出的候选"落成最终状态。API 与订阅源共用这一段文案。
fn finish(mut status: Status, result: Option<Candidate>, installed: bool) -> Status {
    match result {
        None => {
            status.state = State::UpToDate;
            status.note = Some(format!("已是最新版本 v{}。", status.current));
        }
        Some(candidate) => {
            status.state = State::Available;
            status.latest = Some(candidate.version.clone());
            status.page_url = candidate.page_url.clone();
            status.setup_url = candidate.setup_url.clone();
            status.setup_digest = candidate.setup_digest.clone();
            status.notes = candidate.notes.clone();
            status.note = Some(match (installed, status.can_install()) {
                (false, _) => format!("发现新版本 v{}，便携版请手动下载安装包", candidate.version),
                (true, true) => format!("发现新版本 v{}", candidate.version),
                (true, false) => {
                    format!("发现新版本 v{}，请打开发布页下载安装包", candidate.version)
                }
            });
        }
    }
    status
}

/// 从 `releases.atom` 里挑出比 `current` 新的最高版本。
///
/// 订阅源里的每条 `<entry>` 都有一个指向 `/releases/tag/<tag>` 的链接；
/// 不引入 XML 依赖，直接扫 `href="..."`，只认指向 tag 页的那一个。
#[must_use]
pub fn pick_release_from_atom(policy: &Policy, xml: &str, current: &str) -> Option<Candidate> {
    let base = parse_version(current)?;
    let mut best: Option<(u64, u64, u64, Candidate)> = None;
    for entry in xml.split("<entry").skip(1) {
        let Some(url) = tag_link(entry) else {
            continue;
        };
        let Some(tag_at) = url.find("/releases/tag/") else {
            continue;
        };
        let Some(version) = strip_tag(policy, &url[tag_at + 14..]) else {
            continue;
        };
        let Some(parsed) = parse_version(version) else {
            continue;
        };
        if parsed <= base {
            continue;
        }
        if best
            .as_ref()
            .is_some_and(|(major, minor, patch, _)| (*major, *minor, *patch) >= parsed)
        {
            continue;
        }
        best = Some((
            parsed.0,
            parsed.1,
            parsed.2,
            Candidate {
                version: version.to_string(),
                setup_url: None,
                setup_digest: None,
                page_url: url.to_string(),
                notes: None,
            },
        ));
    }
    best.map(|(_, _, _, candidate)| candidate)
}

/// 在一条 `<entry>` 里找出指向发布 tag 页的链接。
fn tag_link(entry: &str) -> Option<&str> {
    let mut rest = entry;
    while let Some(index) = rest.find("href=\"") {
        let tail = &rest[index + 6..];
        let end = tail.find('"')?;
        let url = &tail[..end];
        if url.contains("/releases/tag/") {
            return Some(url);
        }
        rest = &tail[end..];
    }
    None
}

/// 一版安装包的文件名，例如 `BarWright-v1.13.5-x64-setup.exe`。
///
/// **只认这一种命名**：带架构段 `-x64-`，不做旧命名的兜底。老客户端
/// （≤1.13.4）的匹配规则固化在二进制里，只找 `BarWright-v<版本>-setup.exe`；
/// 1.13.5 的发布页面会额外挂一份该旧名文件，让它们能升上来，仅此一次。
#[must_use]
fn setup_asset_name(policy: &Policy, version: &str) -> String {
    format!("{}-v{version}-x64-setup.exe", policy.asset_prefix)
}

/// 从 GitHub 的发布列表里挑出比 `current` 新的最高版本。
///
/// 纯函数，单测用样例 JSON 覆盖"只有另一个产品的发布""没有安装包""多个版本
/// 取最高"三种情况，不需要联网。
///
/// # Errors
///
/// 响应不是合法的发布数组。
pub fn pick_release(
    policy: &Policy,
    json: &str,
    current: &str,
) -> Result<Option<Candidate>, String> {
    let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let releases = value
        .as_array()
        .ok_or_else(|| String::from("发布列表不是数组"))?;
    let mut best: Option<Candidate> = None;
    for release in releases {
        if release.get("draft").and_then(Value::as_bool) == Some(true)
            || release.get("prerelease").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let Some(tag) = release.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        let Some(version) = strip_tag(policy, tag) else {
            continue;
        };
        let Some(parsed) = parse_version(version) else {
            continue;
        };
        let Some(base) = parse_version(current) else {
            continue;
        };
        if parsed <= base {
            continue;
        }
        if best
            .as_ref()
            .and_then(|c| parse_version(&c.version))
            .is_some_and(|v| v >= parsed)
        {
            continue;
        }

        let page_url = release
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or(RELEASE_PAGE)
            .to_string();
        let setup_name = setup_asset_name(policy, version);
        let setup_asset = release
            .get("assets")
            .and_then(Value::as_array)
            .and_then(|assets| {
                assets.iter().find(|asset| {
                    asset.get("name").and_then(Value::as_str) == Some(setup_name.as_str())
                })
            });
        let setup_url = setup_asset
            .and_then(|asset| asset.get("browser_download_url"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let setup_digest = setup_asset.and_then(asset_sha256);
        // Release 正文是 Markdown；窗口只显示纯文本，这里先压平。
        let notes = release
            .get("body")
            .and_then(Value::as_str)
            .map(plain_text)
            .filter(|text| !text.is_empty());
        best = Some(Candidate {
            version: version.to_string(),
            setup_url,
            setup_digest,
            page_url,
            notes,
        });
    }
    Ok(best)
}

/// 取 GitHub 资产的 SHA-256 摘要。
///
/// API 返回形如 `sha256:<hex>`；只接受 sha256，其它算法或长度不对一律当作
/// 没有哈希（此时安装版不会自动安装，只提示到发布页手动下载）。
fn asset_sha256(asset: &Value) -> Option<String> {
    let digest = asset.get("digest").and_then(Value::as_str)?;
    let (algorithm, hex) = digest.split_once(':')?;
    if !algorithm.eq_ignore_ascii_case("sha256")
        || hex.len() != 64
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

/// 把 Release 正文的 Markdown 压成可读纯文本。
///
/// 窗口只显示纯文本：保留换行与段落，去掉标题井号、引用与列表符号、强调标记、
/// 链接地址；代码围栏整段丢弃。超长正文截断，避免一条发布把界面撑坏。
fn plain_text(markdown: &str) -> String {
    const LIMIT: usize = 4000;
    let mut lines: Vec<String> = Vec::new();
    let mut in_fence = false;
    for raw in markdown.replace("\r\n", "\n").split('\n') {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.starts_with("<!--") {
            continue;
        }
        let mut text = trimmed;
        while let Some(rest) = text.strip_prefix('#') {
            text = rest.trim_start();
        }
        while let Some(rest) = text.strip_prefix('>') {
            text = rest.trim_start();
        }
        let text = strip_inline(strip_list_marker(text));
        let text = text.trim_end();
        if text.is_empty() {
            if lines.last().is_some_and(|line| !line.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        lines.push(text.to_string());
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let mut out = lines.join("\n");
    if out.chars().count() > LIMIT {
        out = out.chars().take(LIMIT).collect();
        out = format!("{}…", out.trim_end());
    }
    out
}

/// 去掉行首的列表符号（`- ` / `* ` / `+ ` / `1. `）。
fn strip_list_marker(text: &str) -> &str {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = text.strip_prefix(marker) {
            return rest.trim_start();
        }
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        if let Some(rest) = text[digits..].strip_prefix(". ") {
            return rest.trim_start();
        }
    }
    text
}

/// 去掉行内 Markdown：图片/链接只留文字，强调与代码标记删掉。
///
/// `**` / `__` / `~~` 是双字符标记，与单字符的 `` ` `` / `*` 语义不同，
/// 不能合并成一次 `replace(['*','_','~'], "")`（会把单个下划线也删掉）。
#[allow(clippy::collapsible_str_replace)]
fn strip_inline(text: &str) -> String {
    let text = text.replace("![", "[");
    let text = strip_links(&text);
    text.replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "")
        .replace('*', "")
}

/// 把 `[文字](地址)` 换成 `文字`；没有合法地址时原样保留。
fn strip_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(close) = after.find("](") {
            let label = &after[..close];
            let tail = &after[close + 2..];
            if let Some(end) = tail.find(')') {
                out.push_str(label);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push('[');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// 构造一条"有新版本"的状态。debug 环境变量与单测共用。
#[cfg(any(debug_assertions, test))]
fn fake_status(latest: &str, notes: Option<&str>, current: &str, installed: bool) -> Status {
    let latest = latest.trim();
    let mut status = Status::idle(current, installed);
    status.state = State::Available;
    status.latest = Some(latest.to_string());
    status.notes = notes.map(plain_text).filter(|text| !text.is_empty());
    status.note = Some(format!("发现新版本 v{latest}"));
    status
}

/// 读取调试用的环境变量：
///
/// * `BW_FAKE_UPDATE=1.9.0` 伪造"发现新版本"；
/// * `BW_FAKE_UPDATE_NOTES=...` 可选，作为更新内容。
#[cfg(debug_assertions)]
fn fake_status_from_env(current: &str, installed: bool) -> Option<Status> {
    let latest = std::env::var("BW_FAKE_UPDATE").ok()?;
    if latest.trim().is_empty() {
        return None;
    }
    let notes = std::env::var("BW_FAKE_UPDATE_NOTES").ok();
    Some(fake_status(&latest, notes.as_deref(), current, installed))
}

/// 去掉自家 tag 前缀。`accept_plain_v` 为真时也接受 `v1.2.3`。
fn strip_tag<'a>(policy: &Policy, tag: &'a str) -> Option<&'a str> {
    if let Some(rest) = tag.strip_prefix(policy.tag_prefix) {
        return Some(rest);
    }
    if policy.accept_plain_v {
        // 只在"前缀之后是数字"时认，避免把 `version-x` 这类 tag 当成版本。
        let rest = tag.strip_prefix('v')?;
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            return Some(rest);
        }
    }
    None
}

/// 解析 `x.y.z`。预发布后缀（`-beta.1`）按主版本比较，不参与排序。
#[must_use]
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 本进程是不是安装版。
#[must_use]
pub fn is_installed(policy: &Policy) -> bool {
    is_installed_in(current_exe_dir().as_deref(), install_dir(policy).as_deref())
}

/// 纯判据：exe 目录与注册表记录的安装目录是否同一个。
///
/// 比较前统一转小写并去掉尾部反斜杠——Windows 路径不区分大小写，
/// 注册表里存的形态与 `current_exe()` 拼出来的形态经常不一致。
#[must_use]
pub fn is_installed_in(exe_dir: Option<&Path>, install_dir: Option<&Path>) -> bool {
    match (exe_dir, install_dir) {
        (Some(exe), Some(install)) => normalize(exe) == normalize(install),
        _ => false,
    }
}

/// 打开发布页（便携版或发布不完整时用）。
///
/// # Errors
///
/// 启动浏览器失败。
pub fn open_release_page(url: &str) -> Result<(), String> {
    std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开浏览器失败：{e}"))
}

/// 下载并校验安装包，返回本地路径。
///
/// # Errors
///
/// 状态不是"可安装"、下载失败、哈希缺失或哈希不一致。
pub fn stage(policy: &Policy, status: &Status) -> Result<PathBuf, String> {
    if !status.can_install() {
        return Err(String::from("当前发布没有可用的安装包或哈希"));
    }
    let (Some(setup_url), Some(expected), Some(version)) =
        (&status.setup_url, &status.setup_digest, &status.latest)
    else {
        return Err(String::from("更新信息不完整"));
    };

    let dir = std::env::temp_dir().join(format!("{}-{version}", policy.temp_prefix));
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    // 落盘文件名跟发布命名一致；这是临时文件，名字只影响排查时的可读性。
    let setup = dir.join(setup_asset_name(policy, version));
    let agent = format!("{}/{}", policy.user_agent, status.current);

    crate::net::download(setup_url, &setup, &agent, 120_000)?;

    let actual = crate::sha256::hex(
        &crate::sha256::digest_file(&setup).map_err(|e| format!("计算安装包哈希失败：{e}"))?,
    );
    if expected != &actual {
        let _ = std::fs::remove_file(&setup);
        return Err(format!(
            "安装包校验不通过（期望 {expected}，实际 {actual}）"
        ));
    }
    Ok(setup)
}

/// 把当前 exe 复制到 `%TEMP%` 并以 `--apply-update` 启动。
///
/// 复制体的任务是"等原进程退出 → 静默安装 → 拉起新版本"。
///
/// # Errors
///
/// 复制或启动失败。
pub fn spawn_helper(policy: &Policy, setup: &Path, target_exe: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| format!("取当前 exe 失败：{e}"))?;
    let helper = std::env::temp_dir().join(format!(
        "{}-{}-{}.exe",
        policy.temp_prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    ));
    std::fs::copy(&me, &helper).map_err(|e| format!("准备更新助手失败：{e}"))?;
    std::process::Command::new(&helper)
        .arg("--apply-update")
        .arg(setup)
        .arg(target_exe)
        .arg(std::process::id().to_string())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("启动更新助手失败：{e}"))
}

/// 安装后要拉起的 exe：安装目录里的程序文件；不知道安装目录时就用当前 exe。
#[must_use]
pub fn installed_exe(policy: &Policy, current: &Path) -> PathBuf {
    match install_dir(policy) {
        Some(dir) => dir.join(policy.exe_name),
        None => current.to_path_buf(),
    }
}

/// 更新助手的入口。不是助手模式时返回 `None`，`main` 继续走正常流程。
///
/// 这个分支必须在身份初始化与单实例之前：助手与主进程是同一个产品，
/// 若先取互斥体会被当成"第二个实例"直接退出。
#[must_use]
pub fn run_helper_if_requested(policy: &Policy, args: &[String]) -> Option<ExitCode> {
    if args.first().map(String::as_str) != Some("--apply-update") {
        return None;
    }
    let (Some(setup), Some(target), Some(pid)) = (args.get(1), args.get(2), args.get(3)) else {
        return Some(ExitCode::from(2));
    };
    let pid: u32 = pid.parse().unwrap_or(0);

    wait_for_exit(pid);
    let installed = std::process::Command::new(setup)
        .arg("/S")
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if installed {
        let _ = std::process::Command::new(target).spawn();
    }
    let _ = std::fs::remove_file(setup);
    let _ = policy;
    Some(ExitCode::from(if installed { 0 } else { 3 }))
}

/// 等进程退出。拿不到句柄（进程已经没了）就直接返回；最多等 30 秒，
/// 避免用户拒绝安装导致助手永远挂着。
fn wait_for_exit(pid: u32) {
    if pid == 0 {
        return;
    }
    // SAFETY: 只请求同步权限；失败（进程不存在）时返回空句柄。
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return;
    }
    // SAFETY: 句柄有效，超时后照常关闭。超时（进程还在）与正常退出都继续往下走。
    let _ = unsafe { WaitForSingleObject(handle, 30_000) };
    // SAFETY: 句柄由 OpenProcess 创建，只关闭一次。
    unsafe {
        CloseHandle(handle);
    }
}

fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

fn normalize(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    resolved
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读注册表里的安装目录。
fn install_dir(policy: &Policy) -> Option<PathBuf> {
    // 单测绝不读真实注册表：测试机是否装过产品与判据无关。
    #[cfg(test)]
    {
        let _ = policy;
        None
    }
    #[cfg(not(test))]
    {
        read_reg_string(policy.registry_subkey, REG_INSTALL_DIR).map(PathBuf::from)
    }
}

fn read_reg_string(subkey: &str, value_name: &str) -> Option<String> {
    let sub = wide(subkey);
    let name = wide(value_name);
    let mut buf = [0u16; 4096];
    let mut cb = (buf.len() * 2) as u32;
    // SAFETY: buf 为 4096 个 u16，cb 与之一致，API 会回写实际长度。
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut cb,
        )
    };
    if rc != ERROR_SUCCESS || cb < 2 {
        return None;
    }
    let units = (cb as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..units]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_POLICY: Policy = Policy {
        registry_subkey: "Software\\TestProduct",
        tag_prefix: "testproduct-v",
        accept_plain_v: false,
        asset_prefix: "TestProduct",
        exe_name: "testproduct-app.exe",
        user_agent: "TestProduct",
        temp_prefix: "testproduct-update",
    };

    const SAMPLE: &str = r#"[
      {"tag_name":"v1.5.6","draft":false,"prerelease":false,"html_url":"https://example/shade",
       "assets":[{"name":"ShadeBar_v1.5.6.exe","browser_download_url":"https://example/shadebar.exe"}]},
      {"tag_name":"testproduct-v0.3.0","draft":false,"prerelease":false,"html_url":"https://example/tp3",
       "assets":[{"name":"TestProduct-v0.3.0-x64-setup.exe","browser_download_url":"https://example/setup3",
                  "digest":"sha256:3333333333333333333333333333333333333333333333333333333333333333"}]},
      {"tag_name":"testproduct-v0.4.0","draft":false,"prerelease":false,"html_url":"https://example/tp4",
       "assets":[{"name":"TestProduct-v0.4.0-x64-setup.exe","browser_download_url":"https://example/setup4",
                  "digest":"sha256:4444444444444444444444444444444444444444444444444444444444444444"}]}
    ]"#;

    #[test]
    fn version_parsing_and_ordering() {
        assert_eq!(parse_version("0.4.0"), Some((0, 4, 0)));
        assert_eq!(parse_version("10.20.30"), Some((10, 20, 30)));
        assert_eq!(parse_version("0.4"), None);
        assert_eq!(parse_version("x.y.z"), None);
    }

    /// 只认自己的 tag，并且取最高的新版本。
    #[test]
    fn picks_highest_own_release() {
        let candidate = pick_release(&TEST_POLICY, SAMPLE, "0.3.0")
            .expect("样例合法")
            .expect("0.4.0 应被选中");
        assert_eq!(candidate.version, "0.4.0");
        assert_eq!(
            candidate.setup_url.as_deref(),
            Some("https://example/setup4")
        );
        assert_eq!(
            candidate.setup_digest.as_deref(),
            Some("4444444444444444444444444444444444444444444444444444444444444444")
        );
        assert_eq!(candidate.page_url, "https://example/tp4");
        assert_eq!(candidate.notes, None, "没有正文时不带更新内容");
    }

    /// Release 正文要能解析出来，并压成可读纯文本。
    #[test]
    fn release_body_becomes_plain_text() {
        let json = r##"[{
          "tag_name":"testproduct-v0.6.0",
          "html_url":"https://example/tp6",
          "body":"# 新版本\n\n- **修复** [某个问题](https://example/issue)\n- 其它\n",
          "assets":[]
        }]"##;
        let candidate = pick_release(&TEST_POLICY, json, "0.5.0")
            .expect("样例合法")
            .expect("有新版本");
        let notes = candidate.notes.expect("正文应转成更新内容");
        assert!(notes.contains("新版本"), "标题文字要保留：{notes}");
        assert!(notes.contains("修复 某个问题"), "链接只留文字：{notes}");
        assert!(!notes.contains('#'), "标题井号要去掉：{notes}");
        assert!(!notes.contains("https://"), "链接地址要去掉：{notes}");
    }

    /// 纯文本转换：保留段落、丢弃代码围栏、去掉列表符号。
    #[test]
    fn plain_text_keeps_paragraphs_and_drops_fences() {
        let text = plain_text("# v1.9.0\n\n```\ncode\n```\n\n- one\n- two\n");
        assert_eq!(text, "v1.9.0\n\none\ntwo");
        assert_eq!(plain_text("   \n\n"), "");
    }

    /// 超过上限时要截断，不能把整条超长发布塞进窗口。
    #[test]
    fn plain_text_is_bounded() {
        let long = "a".repeat(9000);
        let text = plain_text(&long);
        assert!(text.chars().count() <= 4001, "长度要受限");
        assert!(text.ends_with('…'));
    }

    /// 调试用的伪造状态：有版本号、有更新内容、不能直接安装。
    #[test]
    fn fake_status_marks_available() {
        let status = fake_status("9.9.9", Some("## 内容\n- 一项"), "1.0.0", true);
        assert_eq!(status.state, State::Available);
        assert_eq!(status.latest.as_deref(), Some("9.9.9"));
        assert!(status.notes.as_deref().is_some_and(|n| n.contains("内容")));
        assert!(!status.can_install(), "伪造状态没有安装包地址");
    }

    /// 已经是最新版时返回 `None`，不能把自己当更新。
    #[test]
    fn no_candidate_when_already_current() {
        assert_eq!(pick_release(&TEST_POLICY, SAMPLE, "0.4.0"), Ok(None));
    }

    /// 仓库里只有另一个产品的发布时，不能把对方的版本当成自己的新版。
    #[test]
    fn ignores_other_product_releases() {
        let only_shadebar =
            r#"[{"tag_name":"v1.5.6","assets":[],"html_url":"https://example/shade"}]"#;
        assert_eq!(pick_release(&TEST_POLICY, only_shadebar, "0.3.0"), Ok(None));
    }

    /// 接受不带前缀的 `v1.2.3`（随影的历史发布形态），但只认数字开头。
    #[test]
    fn plain_v_tags_are_accepted_when_enabled() {
        let policy = Policy {
            accept_plain_v: true,
            ..TEST_POLICY
        };
        let json = r#"[{"tag_name":"v2.0.0","assets":[],"html_url":"https://example/shade"}]"#;
        let candidate = pick_release(&policy, json, "1.5.6")
            .expect("样例合法")
            .expect("2.0.0 应被选中");
        assert_eq!(candidate.version, "2.0.0");
        // `version-x` 这类 tag 不是版本号。
        assert_eq!(strip_tag(&policy, "version-x"), None);
    }

    /// 发布里缺安装包或哈希时仍然提示，但不允许自动安装。
    #[test]
    fn release_without_assets_is_not_installable() {
        let json =
            r#"[{"tag_name":"testproduct-v0.5.0","assets":[],"html_url":"https://example/tp5"}]"#;
        let candidate = pick_release(&TEST_POLICY, json, "0.4.0")
            .expect("样例合法")
            .expect("有新版本");
        assert_eq!(candidate.version, "0.5.0");
        assert!(candidate.setup_url.is_none());
        assert!(candidate.setup_digest.is_none());
    }

    /// 只采信 sha256 摘要；其它算法或长度不对时不提供自动安装。
    #[test]
    fn only_sha256_digest_is_accepted() {
        let json = r#"[{"tag_name":"testproduct-v0.6.0","html_url":"https://example/tp6",
          "assets":[
            {"name":"TestProduct-v0.6.0-x64-setup.exe","browser_download_url":"https://example/setup6",
             "digest":"md5:abc"},
            {"name":"TestProduct-v0.6.0-x64-setup.exe.sha256","browser_download_url":"https://example/sha6"}
          ]}]"#;
        let candidate = pick_release(&TEST_POLICY, json, "0.5.0")
            .expect("样例合法")
            .expect("有新版本");
        assert!(candidate.setup_url.is_some());
        assert!(
            candidate.setup_digest.is_none(),
            "非 sha256 的 digest 不能被采信"
        );
    }

    /// 只认带架构段的新命名（`-v…-x64-setup.exe`）。
    /// 无架构段的 1.13.4 旧名（发布页会为老客户端临时挂一份）与下划线旧名都不匹配。
    #[test]
    fn only_new_arch_asset_name_is_installable() {
        let current = r#"[{"tag_name":"testproduct-v1.0.0","html_url":"https://example/tp",
          "assets":[
            {"name":"TestProduct-v1.0.0-x64-setup.exe","browser_download_url":"https://example/current",
             "digest":"sha256:2222222222222222222222222222222222222222222222222222222222222222"}
          ]}]"#;
        let candidate = pick_release(&TEST_POLICY, current, "0.9.0")
            .expect("样例合法")
            .expect("有新版本");
        assert_eq!(
            candidate.setup_url.as_deref(),
            Some("https://example/current")
        );
        assert_eq!(
            candidate.setup_digest.as_deref(),
            Some("2222222222222222222222222222222222222222222222222222222222222222")
        );

        let old_without_arch = r#"[{"tag_name":"testproduct-v1.0.0","html_url":"https://example/tp",
          "assets":[
            {"name":"TestProduct-v1.0.0-setup.exe","browser_download_url":"https://example/legacy-dash",
             "digest":"sha256:3333333333333333333333333333333333333333333333333333333333333333"},
            {"name":"TestProduct_v1.0.0_setup.exe","browser_download_url":"https://example/legacy-underscore",
             "digest":"sha256:4444444444444444444444444444444444444444444444444444444444444444"}
          ]}]"#;
        let candidate = pick_release(&TEST_POLICY, old_without_arch, "0.9.0")
            .expect("样例合法")
            .expect("有新版本");
        assert!(
            candidate.setup_url.is_none(),
            "旧名不再当作安装包，只提示到发布页"
        );
        assert_eq!(candidate.page_url, "https://example/tp");
    }

    /// 名字相近但不是安装包的资产（便携版、别的版本）不能被当成安装包。
    #[test]
    fn similar_asset_names_are_ignored() {
        let json = r#"[{"tag_name":"testproduct-v1.0.0","html_url":"https://example/tp",
          "assets":[
            {"name":"TestProduct-v1.0.0-x64-portable.zip","browser_download_url":"https://example/portable",
             "digest":"sha256:4444444444444444444444444444444444444444444444444444444444444444"},
            {"name":"TestProduct-v0.9.0-x64-setup.exe","browser_download_url":"https://example/older",
             "digest":"sha256:5555555555555555555555555555555555555555555555555555555555555555"}
          ]}]"#;
        let candidate = pick_release(&TEST_POLICY, json, "0.9.0")
            .expect("样例合法")
            .expect("有新版本");
        assert!(candidate.setup_url.is_none(), "不能拿别的资产顶替");
        assert_eq!(candidate.page_url, "https://example/tp");
    }

    const ATOM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <id>tag:github.com,2008:Repository/1/testproduct-v0.4.0</id>
    <link rel="alternate" type="text/html" href="https://github.com/Yi-One1/BarWright/releases/tag/testproduct-v0.4.0"/>
    <title>testproduct-v0.4.0</title>
  </entry>
  <entry>
    <link rel="alternate" type="text/html" href="https://github.com/Yi-One1/BarWright/releases/tag/testproduct-v0.5.0"/>
    <title>testproduct-v0.5.0</title>
  </entry>
  <entry>
    <link rel="alternate" type="text/html" href="https://github.com/Yi-One1/BarWright/releases/tag/v1.5.6"/>
    <title>v1.5.6</title>
  </entry>
</feed>"#;

    /// API 403 时回退到订阅源：只认自己的 tag，取最高版本，且不提供安装包地址。
    #[test]
    fn atom_fallback_picks_highest_own_release() {
        let candidate =
            pick_release_from_atom(&TEST_POLICY, ATOM, "0.4.0").expect("订阅源里应有 0.5.0");
        assert_eq!(candidate.version, "0.5.0");
        assert!(candidate.setup_url.is_none(), "订阅源拿不到安装包地址");
        assert!(candidate.setup_digest.is_none());
        assert_eq!(
            candidate.page_url,
            "https://github.com/Yi-One1/BarWright/releases/tag/testproduct-v0.5.0"
        );
    }

    /// 订阅源里只有另一个产品的条目时，不能凭空提示更新。
    #[test]
    fn atom_fallback_ignores_other_product() {
        let only_other = r#"<feed><entry>
            <link rel="alternate" href="https://github.com/Yi-One1/BarWright/releases/tag/v1.5.6"/>
        </entry></feed>"#;
        assert!(pick_release_from_atom(&TEST_POLICY, only_other, "0.4.0").is_none());
    }

    /// 随影接受历史的 `v1.5.6`；订阅源回退路径也要遵守同一条规则。
    #[test]
    fn atom_fallback_accepts_plain_v_for_shadebar() {
        let policy = Policy {
            accept_plain_v: true,
            ..TEST_POLICY
        };
        let candidate = pick_release_from_atom(&policy, ATOM, "1.5.6");
        assert!(candidate.is_none(), "同一版本不算更新");
        let older = pick_release_from_atom(&policy, ATOM, "1.4.0").expect("1.5.6 应被选中");
        assert_eq!(older.version, "1.5.6");
    }

    /// 安装版判据：路径比较不区分大小写与尾部反斜杠。
    #[test]
    fn installed_detection_is_case_insensitive() {
        let exe = Path::new(r"C:\Users\Me\AppData\Local\Programs\TestProduct");
        let reg = Path::new(r"c:\users\me\appdata\local\programs\testproduct");
        assert!(is_installed_in(Some(exe), Some(reg)));
        assert!(!is_installed_in(Some(exe), Some(Path::new(r"D:\Portable"))));
        assert!(!is_installed_in(Some(exe), None));
        assert!(!is_installed_in(None, Some(reg)));
    }

    /// 状态到窗口形态的映射：只有"可用 + 安装版 + 地址与哈希齐全"才给安装按钮。
    #[test]
    fn only_complete_installed_release_is_installable() {
        let mut status = Status::idle("0.3.0", true);
        status.state = State::Available;
        status.latest = Some(String::from("0.4.0"));
        assert!(!status.can_install(), "缺地址时不能自动安装");
        status.setup_url = Some(String::from("https://example/setup"));
        status.setup_digest = Some("a".repeat(64));
        assert!(status.can_install());

        status.installed = false;
        assert!(!status.can_install(), "便携版不能自动替换");
        let info = status.to_info();
        assert_eq!(info.state, "available");
        assert!(!info.can_install);
    }
}
