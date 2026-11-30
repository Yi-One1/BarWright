//! 构建期：给内嵌的「隐藏标签」载荷算出内容指纹。
//!
//! 载荷 DLL 由 `payload/build.sh` 产出（C++，静态 CRT）。文件名带内容指纹：
//! explorer 里若已加载同名模块，`LoadLibraryW` 不会再执行 `DllMain`，指纹可保证
//! **内容变了就换一个文件名**，升级时不必重启 explorer。

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR 由 cargo 注入"),
    );
    let payload = manifest.join("../../payload/build/GlomTap.dll");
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
    println!("cargo:rustc-env=BW_GLOM_TAG={:08x}", hash & 0xFFFF_FFFF);
}
