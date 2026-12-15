"""锁住"注入后连不上 XAML 时不许空等"这条不变式。

背景（2026-12-07 实测）：explorer 重启后，载荷很快被注入，但任务栏 XAML 还没建好，
`InitializeXamlDiagnosticsEx` 一直返回 `ERROR_NOT_FOUND`。原来的实现会把 60 个连接
槽位一个个试过去，每次失败 `Sleep(500)`，等于**白等 30 秒**，然后主循环还要再等 2 秒。
表现就是"重启资源管理器后，隐藏标签要十几秒才生效"——其实是所有功能都慢。

现在的要求：
1. 遇到 `ERROR_NOT_FOUND` 立刻返回（XAML 没起来，扫 60 个槽位没有意义）；
2. 这个判断必须**在** `Sleep(500)` 之前，否则还是会睡满；
3. 外层的重试间隔必须有快档（≤ 500 ms），不能只有 2 s / 10 s；
4. 槽位循环本身要保留（多客户端并存时靠它找空位）。

只看源码文本，不需要真机。用法：python tools/check_inject_retry.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "crates" / "shadebar-inject" / "src" / "worker.rs"

FAILS: list[str] = []


def read_source() -> str:
    if not SRC.is_file():
        print(f"[FAIL] 找不到 {SRC}")
        sys.exit(1)
    return SRC.read_text(encoding="utf-8", errors="replace")


def check_not_found_short_circuit(text: str) -> None:
    """XAML 未就绪时必须立刻返回，而不是把 60 个槽位扫完。"""
    if "ERROR_NOT_FOUND" not in text:
        FAILS.append("没有处理 ERROR_NOT_FOUND：XAML 未就绪时会白等 30 秒")
        return

    # 找到判断那一行，确认它在同一个循环体内、且在 Sleep(500) 之前。
    loop_at = text.find("for slot in 1..=60 {")
    if loop_at < 0:
        FAILS.append("找不到槽位循环（for slot in 1..=60）")
        return
    start = text.find("{", loop_at) + 1
    depth = 1
    i = start
    while i < len(text) and depth:
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
        i += 1
    body = text[start:i - 1]

    guard = re.search(r"if last_hr == util::HR_ERROR_NOT_FOUND \{", body)
    # 只认真正的调用（带分号）：注释里也会出现 “Sleep(500)” 字样。
    sleep = re.search(r"Sleep\(500\);", body)
    if not guard:
        FAILS.append("ERROR_NOT_FOUND 判断不在槽位循环里")
        return
    if sleep and guard.start() > sleep.start():
        FAILS.append("ERROR_NOT_FOUND 判断写在了 Sleep(500) 之后，还是会先睡满")
        return
    # 判断分支里必须有 return false（交给外层重试），不能只是 continue。
    after = body[guard.end() : guard.end() + 400]
    if "return false;" not in after:
        FAILS.append("ERROR_NOT_FOUND 分支没有 return false（会继续扫其余槽位）")


def check_retry_gap(text: str) -> None:
    """外层重试要有快档，端点一就绪就能连上。"""
    m = re.search(r"let gap\s*=\s*(.+?);", text, re.S)
    if not m:
        FAILS.append("找不到重试间隔（let gap）")
        return
    expr = re.sub(r"\s+", " ", m.group(1))
    if "300" not in expr:
        FAILS.append(f"重试间隔没有快档 300 ms：{expr}")
    if "2000" not in expr:
        FAILS.append("重试间隔缺少 2 s 的中档（避免一直 300 ms 空转）")
    if "10000" not in expr:
        FAILS.append("重试间隔缺少 10 s 的长档（长期失败要退避）")


def main() -> int:
    text = read_source()
    check_not_found_short_circuit(text)
    check_retry_gap(text)

    if FAILS:
        for f in FAILS:
            print(f"[FAIL] {f}")
        print("RESULT: FAIL")
        return 1
    print("[PASS] XAML 未就绪立即返回（不再扫满 60 个槽位）")
    print("[PASS] 判断在 Sleep(500) 之前")
    print("[PASS] 外层重试有 300 ms 快档 + 2 s / 10 s 退避")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
