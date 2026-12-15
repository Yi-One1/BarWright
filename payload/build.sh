#!/usr/bin/env bash
# 注入载荷构建（Rust cdylib，运行时全 Rust）
#
# 产物：
#   payload/build/ShadeBarTap.dll  着色 + 隐藏标签载荷（两个产品共用）
# 约束：静态 CRT、无 VCRUNTIME 依赖、x64、体积尽量小
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET_TRIPLE="x86_64-pc-windows-msvc"
cargo build --profile release-inject -p shadebar-inject --target "$TARGET_TRIPLE"

SRC="target/$TARGET_TRIPLE/release-inject/shadebar_inject.dll"
if [ ! -f "$SRC" ]; then
    echo "[x] 找不到构建产物: $SRC"
    exit 2
fi

mkdir -p payload/build
cp -f "$SRC" payload/build/ShadeBarTap.dll

echo "=== 结果 ==="
ls -la payload/build/ShadeBarTap.dll
echo "=== 依赖检查（不得出现 VCRUNTIME/MSVCP）==="
if grep -aoE "VCRUNTIME[0-9]*\.dll|MSVCP[0-9]*\.dll" payload/build/ShadeBarTap.dll >/dev/null 2>&1; then
    echo "[x] ShadeBarTap.dll 出现动态 CRT 依赖"
    exit 2
fi
echo "  静态 CRT，导入表仅系统 DLL"
echo "OK"
