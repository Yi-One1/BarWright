#!/usr/bin/env python3
"""项目署名自检：作者/发布者统一为「毅One」。

应用 ID（`Yi-One1.ShadeBar` / `Yi-One1.BarWright`）与 GitHub 账号链接属于
稳定标识与网址，不在本检查范围内，也不得跟着改。

用法：
  python tools/check_author_name.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FAILS: list[str] = []


def read(rel: str) -> str:
    path = ROOT / rel
    if not path.exists():
        FAILS.append(f"缺少文件：{rel}")
        return ""
    return path.read_text(encoding="utf-8")


def need(rel: str, pattern: str, why: str) -> None:
    text = read(rel)
    if text and not re.search(pattern, text, re.M):
        FAILS.append(f"{rel}：{why}")


def main() -> int:
    need("Cargo.toml", r'^authors\s*=\s*\["毅One"\]', "authors 必须是 毅One")
    need("LICENSE", r"^Copyright \(c\) 2026 毅One$", "版权行必须是 毅One")
    need("crates/barwright-app/build.rs", r'BW_COMPANY_NAME \\"毅One\\"', "CompanyName 必须是 毅One")
    need("crates/shadebar-app/build.rs", r'SB_COMPANY_NAME \\"毅One\\"', "CompanyName 必须是 毅One")
    for nsi in ("installer/barwright.nsi", "installer/shadebar.nsi"):
        need(nsi, r'"Publisher"\s+"毅One"', "安装器 Publisher 必须是 毅One")
    need("tools/compare-exe-builds.py", r"^作者: 毅One$", "工具头作者必须是 毅One")

    # 防止旧署名回潮（只查上面这些署名位置，不误伤应用 ID 与仓库链接）。
    stale = [
        ("Cargo.toml", r'^authors\s*=\s*\["Yi-One1"\]'),
        ("LICENSE", r"^Copyright \(c\) 2026 Yi-One1$"),
        ("crates/barwright-app/build.rs", r'BW_COMPANY_NAME \\"Yi-One1\\"'),
        ("crates/shadebar-app/build.rs", r'SB_COMPANY_NAME \\"Yi-One1\\"'),
        ("installer/barwright.nsi", r'"Publisher"\s+"Yi-One1"'),
        ("installer/shadebar.nsi", r'"Publisher"\s+"Yi-One1"'),
        ("tools/compare-exe-builds.py", r"^作者: 后端工程师"),
    ]
    for rel, pattern in stale:
        text = read(rel)
        if text and re.search(pattern, text, re.M):
            FAILS.append(f"{rel}：仍残留旧署名")

    if FAILS:
        print("署名自检失败：")
        for item in FAILS:
            print(f"  - {item}")
        return 1
    print("署名自检通过：Cargo / LICENSE / exe 属性 / 安装器 / 工具头均为 毅One。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
