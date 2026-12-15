//! 构建脚本：把 `resources/barwright.rc` 编译成 `.res` 交给链接器，
//! 并给内嵌的「隐藏标签」载荷算出内容指纹。
//!
//! # 三件事
//!
//! 1. **版本资源**：由 `CARGO_PKG_VERSION`（= 本 crate `Cargo.toml` 的 `[package] version`，
//!    **不读 workspace**）生成 `OUT_DIR/bw_version.h`，`barwright.rc` 通过 `/I` 包含它。
//!    运行时 `--version` 读同一个来源，故**文件名 / exe 属性 / `--version` 三处不可能漂移**。
//! 2. **编译资源**：调用 SDK 的 `rc.exe` 产出 `.res`，再用 `cargo:rustc-link-arg` 交给链接器。
//!    不用 `embed-resource` crate：本项目只需要"跑一次 rc.exe"，自己调 40 行即可，
//!    且能精确控制 `/I`。
//! 3. **载荷指纹**：载荷 DLL 文件名带内容哈希（见 [`embed_payload_tag`]）。
//!
//! # 为什么这段 rc.exe 定位代码与 `shadebar-app/build.rs` 是两份
//!
//! 随影已是**已发布产品**：它的 `build.rs` 现在产出的资源字节必须保持不动——
//! 为一个新产品的构建便利去改它，收益不值风险。等随影下次因别的原因要大改构建时，
//! 再把两份合并成共享 crate（届时可以一起回归两个产品的资源）。
//!
//! 复制的是**机制**（定位 rc.exe / 生成版本头 / 调 rc），不是产品数据：
//! 宏名（`BW_*`）、产品名、图标、清单各是各的。
//!
//! # 为什么这里允许 `panic!`
//!
//! §11.2 禁止运行时代码 panic；构建脚本是例外：cargo 把 build.rs 的 panic 转成
//! "构建失败 + 完整错误输出"，这正是构建期的正确错误机制（返回 `Result` 只会得到
//! 一句 `build script failed`，反而更难排查）。

use std::path::{Path, PathBuf};
use std::process::Command;

/// 资源与头文件的文件名常量（两处引用，避免拼写漂移）。
const RC_FILE_NAME: &str = "barwright.rc";
const RES_FILE_NAME: &str = "barwright.res";
const VERSION_HEADER_NAME: &str = "bw_version.h";

/// 资源脚本里引用、需要参与增量构建的文件。
const RESOURCE_INPUTS: [&str; 2] = ["barwright.ico", "barwright.manifest"];

fn main() {
    let manifest_dir = PathBuf::from(env_or_panic("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env_or_panic("OUT_DIR"));
    let version = env_or_panic("CARGO_PKG_VERSION");

    // crates/barwright-app → crates → workspace 根
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| {
            panic!(
                "无法从 CARGO_MANIFEST_DIR 推导 workspace 根：{}",
                manifest_dir.display()
            )
        });
    let resources_dir = workspace_root.join("resources");

    compile_resources(&resources_dir, &out_dir, &version);
    embed_payload_tag(workspace_root);
}

/// 生成版本头、编译 `barwright.rc`、把 `.res` 交给链接器。
fn compile_resources(resources_dir: &Path, out_dir: &Path, version: &str) {
    let rc_path = resources_dir.join(RC_FILE_NAME);
    if !rc_path.is_file() {
        panic!(
            "找不到资源脚本：{}（workspace 结构见 docs/00-repo-layout.md §1）",
            rc_path.display()
        );
    }

    // 1) 版本头
    let header_path = out_dir.join(VERSION_HEADER_NAME);
    let header = render_version_header(version);
    std::fs::write(&header_path, header.as_bytes())
        .unwrap_or_else(|e| panic!("写出 {} 失败：{e}", header_path.display()));

    // 2) rc.exe
    let rc_exe = find_rc_exe().unwrap_or_else(|| {
        panic!(
            "找不到 rc.exe。请任选一种方式修复：\n\
             1) 安装 \"Windows 11 SDK\"（通过 Visual Studio Installer 勾选）；\n\
             2) 设置环境变量 SB_RC_EXE 指向 rc.exe 的绝对路径（两个产品共用这个变量）；\n\
             3) 在 \"x64 Native Tools Command Prompt\" 中构建（rc.exe 会在 PATH 上）。"
        )
    });

    // 3) 编译资源。工作目录设为 resources/，这样 .rc 里的相对路径
    //    （barwright.ico / barwright.manifest）无需改写即可解析。
    let res_path = out_dir.join(RES_FILE_NAME);
    let output = Command::new(&rc_exe)
        .current_dir(resources_dir)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg("/I")
        .arg(out_dir)
        .arg(RC_FILE_NAME)
        .output()
        .unwrap_or_else(|e| panic!("启动 {} 失败：{e}", rc_exe.display()));

    if !output.status.success() {
        panic!(
            "rc.exe 编译 {} 失败（exit={:?}）\n--- stdout ---\n{}\n--- stderr ---\n{}",
            rc_path.display(),
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
    if !res_path.is_file() {
        panic!("rc.exe 报告成功但未产出 {}", res_path.display());
    }

    // 4) `.res` 是合法的 COFF 输入，直接交给链接器
    println!("cargo:rustc-link-arg={}", res_path.display());

    // 5) 增量构建依赖
    println!("cargo:rerun-if-changed={}", rc_path.display());
    for name in RESOURCE_INPUTS {
        println!(
            "cargo:rerun-if-changed={}",
            resources_dir.join(name).display()
        );
    }
    println!("cargo:rerun-if-env-changed=SB_RC_EXE");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
}

/// 给内嵌的着色载荷算一个内容指纹。
///
/// 载荷 DLL 由 `payload/build.sh` 产出（Rust cdylib `crates/shadebar-inject`，静态 CRT）。文件名带内容指纹：
/// explorer 里若已加载同名模块，`LoadLibraryW` 不会再执行 `DllMain`，指纹可保证
/// **内容变了就换一个文件名**，升级时不必重启 explorer。
fn embed_payload_tag(workspace_root: &Path) {
    // 只有一份载荷：G2 起「隐藏标签」也由这个 DLL 实现——同一 explorer 只允许
    // 一个实时视觉树消费者，两个 DLL 会互相把对方挤成"只有连接瞬间的快照"。
    // 它与随影共用同一个 crate（crates/shadebar-inject），但释放到**各自的**数据目录。
    let payload = workspace_root
        .join("payload")
        .join("build")
        .join("ShadeBarTap.dll");
    println!("cargo:rerun-if-changed={}", payload.display());

    let bytes = std::fs::read(&payload).unwrap_or_else(|e| {
        panic!(
            "缺少载荷 DLL：{}（先运行 payload/build.sh）: {e}",
            payload.display()
        )
    });

    // FNV-1a 64：够区分构建产物，且零依赖。
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in &bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    println!("cargo:rustc-env=BW_TAP_TAG={:08x}", hash & 0xFFFF_FFFF);
}

/// 读取必需的环境变量，缺失时给出可执行的提示。
fn env_or_panic(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("构建期缺少环境变量 {key}（应由 cargo 注入）"))
}

/// 把 `0.3.0` 渲染成 `bw_version.h`。
///
/// 生成两份形态：`FILEVERSION` 需要的逗号数字序列，与字符串资源需要的四点版本号。
fn render_version_header(version: &str) -> String {
    let csv = version_csv(version);
    let quad = version_quad(version);
    // 与 dist 里的便携版文件名一致：<中文名><英文名>_v<版本>.exe
    let original_filename = format!("栏匠BarWright_v{version}.exe");

    let mut s = String::new();
    s.push_str("// 由 crates/barwright-app/build.rs 自动生成，请勿手工编辑。\n");
    s.push_str(
        "// 版本号来源：crates/barwright-app/Cargo.toml 的 [package] version（本 crate 自身）\n",
    );
    s.push_str("#pragma code_page(65001)\n\n");
    s.push_str("#ifndef BW_VERSION_H\n#define BW_VERSION_H\n\n");
    s.push_str(&format!("#define BW_VERSION_CSV {csv}\n"));
    s.push_str(&format!("#define BW_VERSION_STR \"{quad}\"\n"));
    s.push_str("#define BW_COMPANY_NAME \"毅One\"\n");
    s.push_str("#define BW_FILE_DESCRIPTION \"栏匠 BarWright - 任务栏综合工具\"\n");
    s.push_str("#define BW_INTERNAL_NAME \"barwright-app\"\n");
    s.push_str("#define BW_LEGAL_COPYRIGHT \"MIT License\"\n");
    s.push_str("#define BW_PRODUCT_NAME \"栏匠 BarWright\"\n");
    s.push_str(&format!(
        "#define BW_ORIGINAL_FILENAME \"{original_filename}\"\n"
    ));
    s.push_str("\n#endif // BW_VERSION_H\n");
    s
}

/// `0.3.0` → `0,3,0,0`（VERSIONINFO 的 `FILEVERSION` 固定四段）。
fn version_csv(version: &str) -> String {
    let parts = numeric_parts(version);
    format!("{},{},{},{}", parts[0], parts[1], parts[2], parts[3])
}

/// `0.3.0` → `0.3.0.0`（资源字符串里的 `FileVersion`）。
fn version_quad(version: &str) -> String {
    let p = numeric_parts(version);
    format!("{}.{}.{}.{}", p[0], p[1], p[2], p[3])
}

/// 解析出四段数字；预发布后缀（`-rc.1`）被忽略，缺失段补 0。
fn numeric_parts(version: &str) -> [u32; 4] {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut out = [0u32; 4];
    for (i, seg) in core.split('.').take(4).enumerate() {
        out[i] = seg
            .parse::<u32>()
            .unwrap_or_else(|_| panic!("Cargo.toml 的 version 段 `{seg}` 不是数字：{version}"));
    }
    out
}

/// 定位 `rc.exe`：环境变量 → PATH → Windows SDK → MSVC。
fn find_rc_exe() -> Option<PathBuf> {
    // 1) 显式覆盖（build.ps1 会设这个变量，两个产品共用）
    if let Ok(explicit) = std::env::var("SB_RC_EXE") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2) PATH
    if let Some(found) = which("rc.exe") {
        return Some(found);
    }

    // 3) Windows SDK：%ProgramFiles(x86)%\Windows Kits\10\bin\<ver>\x64\rc.exe
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(pf) = std::env::var(key) {
            let base = PathBuf::from(pf)
                .join("Windows Kits")
                .join("10")
                .join("bin");
            if let Some(dir) = newest_versioned_dir(&base) {
                let candidate = dir.join("x64").join("rc.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    // 4) MSVC：…\VC\Tools\MSVC\<ver>\bin\Hostx64\x64\rc.exe
    //    本机 VS 装在自定义目录（不在 Program Files 下），所以要额外看 MSVC_ROOT。
    let mut vs_roots: Vec<PathBuf> = Vec::new();
    if let Ok(root) = std::env::var("MSVC_ROOT") {
        // MSVC_ROOT 形如 <VS 安装目录>/VC/Tools/MSVC/14.52.37025
        if let Some(vs_root) = Path::new(&root).parent().and_then(Path::parent) {
            vs_roots.push(vs_root.to_path_buf());
        }
    }
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(pf) = std::env::var(key) {
            vs_roots.push(
                PathBuf::from(pf)
                    .join("Microsoft Visual Studio")
                    .join("2022"),
            );
        }
    }
    for vs_root in vs_roots {
        let Ok(editions) = std::fs::read_dir(&vs_root) else {
            continue;
        };
        for edition in editions.flatten() {
            let msvc = edition.path().join("VC").join("Tools").join("MSVC");
            if let Some(dir) = newest_versioned_dir(&msvc) {
                let candidate = dir.join("bin").join("Hostx64").join("x64").join("rc.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

/// 在 `base` 下挑出名字形如 `10.0.26100.0` 的最大版本目录。
fn newest_versioned_dir(base: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(base).ok()?;
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(key) = version_sort_key(&name) else {
            continue;
        };
        if best.as_ref().map(|(k, _)| key > *k).unwrap_or(true) {
            best = Some((key, entry.path()));
        }
    }
    best.map(|(_, p)| p)
}

/// `10.0.26100.0` → `[10,0,26100,0]`；非版本名返回 `None`。
fn version_sort_key(name: &str) -> Option<Vec<u32>> {
    let mut key = Vec::new();
    for seg in name.split('.') {
        key.push(seg.parse::<u32>().ok()?);
    }
    if key.is_empty() {
        None
    } else {
        Some(key)
    }
}

/// 极简 `which`：按 PATH 逐段查找可执行文件。
fn which(exe: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

// 注：本文件不写 `#[cfg(test)]` 单测——cargo 不会为 build 脚本构建测试配置，
// 那些测试永远不会被执行（写了等于假测试）。纯函数 `numeric_parts` /
// `version_sort_key` 的正确性由"每次构建都必须成功产出 VERSIONINFO"来保证。
