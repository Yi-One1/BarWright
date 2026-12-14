"""锁住"一键预览只显示本次实例的日志，测试不写真实日志"这条不变式。

背景（2026-12-07 反馈）：用户点开一键预览，cmd 窗口显示
「更新: 发现新版本 v0.4.0。」与两条「配置: …，已保存」。真实版本是 1.11.0，
`--check-update` 也显示已是最新。追查发现：

1. 单元测试直接调用 `Runtime::note`，而测试进程没有初始化产品身份，数据目录
   落到默认身份（随影）的 `%LOCALAPPDATA%\\ShadeBar`；fixture 文案
   「发现新版本 v0.4.0。」因此被写进了真实运行日志。
2. `preview-launch.ps1` 同时把两个产品的数据目录列为候选，并按修改时间选最新。
   被测试写脏的那份日志更新，于是窗口跟随了它，而不是刚启动实例的日志。

要求：
1. 两个产品的 `Runtime::note` 在 `cfg!(test)` 下直接返回，不落盘；
2. 预览脚本按日志名映射到本产品的数据目录，不再扫描另一个产品的目录；
3. 预览脚本启动后优先选「本次启动之后被写过」的日志，而不是只比历史修改时间；
4. 保留启动时间的记录，且早于 `Start-Process`。

只看源码文本。用法：python tools/check_log_isolation.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOG_WRITERS = [
    ("crates/barwright-app/src/ui.rs", "pub fn note(", "栏匠 Runtime::note"),
    ("crates/barwright-app/src/ui.rs", "fn recolor_log(", "栏匠 recolor_log"),
    ("crates/shadebar-app/src/ui.rs", "pub fn note(", "随影 Runtime::note"),
    ("crates/shadebar-app/src/ui.rs", "fn recolor_log(", "随影 recolor_log"),
    ("crates/shadebar-app/src/config.rs", "pub fn note(", "随影 config::note"),
]
PREVIEW = ROOT / "tools" / "preview-launch.ps1"
START = ROOT / "tools" / "preview-start.ps1"

FAILS: list[str] = []


def function_body(text: str, signature: str) -> str:
    """按大括号配对取函数体；找不到返回空串。"""
    at = text.find(signature)
    if at < 0:
        return ""
    brace = text.find("{", at)
    if brace < 0:
        return ""
    depth = 1
    i = brace + 1
    while i < len(text) and depth:
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
        i += 1
    return text[brace + 1 : i - 1]


def main() -> int:
    for rel, signature, label in LOG_WRITERS:
        path = ROOT / rel
        if not path.is_file():
            FAILS.append(f"找不到 {rel}")
            continue
        body = function_body(
            path.read_text(encoding="utf-8", errors="replace"), signature
        )
        if not body:
            FAILS.append(f"{rel} 找不到 {label}")
        elif "cfg!(test)" not in body or "return;" not in body:
            FAILS.append(f"{label} 没有在测试下直接返回")

    if not PREVIEW.is_file():
        FAILS.append(f"找不到 {PREVIEW}")
    else:
        text = PREVIEW.read_text(encoding="utf-8", errors="replace")
        if "$productDir" not in text:
            FAILS.append("预览脚本没有按产品映射数据目录（会读到另一个产品的日志）")
        for other in ("ShadeBar", "BarWright"):
            hard = re.search(
                r"LOCALAPPDATA\s*\(\s*'" + other + r"'\\'\s*\+\s*\$LogName", text
            )
            if hard:
                FAILS.append(f"预览脚本仍硬编码 {other} 作为日志候选目录")
        if "$freshSince" not in text or "Get-LogTime" not in text:
            FAILS.append("预览脚本启动后没有优先选本次写过的日志（仍可能跟随旧文件）")
        start_at = text.find("$started = Get-Date")
        spawn_at = text.find("Start-Process -FilePath $Exe")
        if start_at < 0 or spawn_at < 0 or start_at > spawn_at:
            FAILS.append("预览脚本没有在启动前记录时间（无法判断日志是否本次写过）")

    # 入口脚本按产品传日志名，必须和各产品 storage.rs 的 log_file 一致。
    if not START.is_file():
        FAILS.append(f"找不到 {START}")
    else:
        start_text = START.read_text(encoding="utf-8", errors="replace")
        for product in ("barwright-app", "shadebar-app"):
            storage = ROOT / "crates" / product / "src" / "storage.rs"
            if not storage.is_file():
                FAILS.append(f"找不到 {storage}")
                continue
            storage_text = storage.read_text(encoding="utf-8", errors="replace")
            match = re.search(r'log_file:\s*"([^"]+)"', storage_text)
            if not match:
                FAILS.append(f"{storage} 找不到 log_file")
            elif f"'{match.group(1)}'" not in start_text:
                FAILS.append(
                    f"预览入口没有使用 {product} 的日志名 {match.group(1)}"
                )

    if FAILS:
        for f in FAILS:
            print(f"[FAIL] {f}")
        print("RESULT: FAIL")
        return 1
    print("[PASS] 两个产品的日志出口（note / 着色 / 配置）在测试下不写真实日志")
    print("[PASS] 预览脚本只扫描本产品的数据目录")
    print("[PASS] 预览脚本优先跟随本次启动后写过的日志")
    print("[PASS] 预览入口的日志名与各产品 storage.rs 一致")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
