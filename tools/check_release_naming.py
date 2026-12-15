#!/usr/bin/env python3
"""发布资产命名自检（1.13.5 起的新口径）。

锁住四件事，任何一处漂移都会让发布件与更新器对不上：

1. `build.ps1` 的架构段是 `x64`，产物是 `-v<版本>-x64-portable.zip` 与 `-v<版本>-x64-setup.exe`；
2. 便携 zip 里一定有 exe、`LICENSE.txt` 和中文使用说明；
3. 两个 NSIS 脚本的 `OutFile` 都带 `-x64-setup.exe`；
4. `wb-shell/src/update.rs` 只找 `-v<版本>-x64-setup.exe`。

无架构段的旧名（`-v<版本>-setup.exe`）只在 1.13.5 的 Release 页面手工挂一份兼容包，
**不由任何脚本生成**；本检查也会确认脚本里没有留下旧名分支。

用法：
  python tools/check_release_naming.py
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
    need("build.ps1", r"^\$arch\s*=\s*'x64'", "架构段必须是 x64")
    need(
        "build.ps1",
        r'^\$portableName\s*=.*-v\$version-\$arch-portable\.zip"',
        "便携产物必须是 -v<版本>-x64-portable.zip",
    )
    need(
        "build.ps1",
        r'^\$setupName\s*=.*-v\$version-\$arch-setup\.exe"',
        "安装包必须是 -v<版本>-x64-setup.exe",
    )
    need("build.ps1", r"Copy-Item .*'LICENSE'", "zip 里必须放 LICENSE.txt")
    need(
        "build.ps1",
        r"resources\\portable-readme\.txt",
        "zip 里必须放中文使用说明",
    )
    need(
        "build.ps1",
        r"if \(\$entryExeLength -ne",
        "必须校验 zip 里的 exe 与门禁对象一致",
    )

    for nsi in ("installer/barwright.nsi", "installer/shadebar.nsi"):
        need(nsi, r"OutFile .*-v\$\{VERSION\}-x64-setup\.exe", "OutFile 必须带 -x64-setup.exe")

    need(
        "crates/wb-shell/src/update.rs",
        r'format!\("\{\}-v\{version\}-x64-setup\.exe"',
        "更新器必须只拼 -v<版本>-x64-setup.exe",
    )
    # 旧名只允许出现在注释/测试夹具里，不能出现在拼名函数中。
    update = read("crates/wb-shell/src/update.rs")
    if 'format!("{}-v{version}-setup.exe"' in update:
        FAILS.append("update.rs：拼名函数里仍有不带架构的旧名")

    readme = read("resources/portable-readme.txt")
    if readme and "便携版" not in readme:
        FAILS.append("resources/portable-readme.txt：内容不像使用说明")

    if FAILS:
        print("发布命名自检失败：")
        for item in FAILS:
            print(f"  - {item}")
        return 1
    print("发布命名自检通过：x64 命名、zip 内容、NSIS OutFile、更新器四处一致。")
    return 0


if __name__ == "__main__":
    sys.exit(main())