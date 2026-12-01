#!/usr/bin/env python3
"""选中态指示条退出还原检查（G4）。

现象：软件退出后，任务栏"选中态"指示条仍是软件配置的颜色，
      必须重启 explorer 重建视觉树才恢复系统默认。

根因：选中态 Fill 有多层，**首层往往是透明覆盖层**（Color 读回 0x00000000），
      真正渲染的那层在更深层里。旧实现只缓存首层原色，得到 indSelected=0，
      退出时整段选中态还原被跳过；"按内容兜底"又只改首层，深层留色。

修复约定（payload/ShadeBarTap.cpp）：
  * 染色前 RecordBrushOrigins(e.handle, L"Fill") 逐层记录每个画刷对象原色；
  * 退出 / 关闭图标区时 RestoreBrushOriginsOf(...) 逐层写回各自原色；
  * RestoreAll 最后再遍历 g_indBrushOrig 兜底（退出时已无选中图标也能还原）。

本脚本做两件事：
  1. --self-test：用固定日志 fixture 校验判定逻辑 + 核对 C++ 源码约定未漂移；
  2. 读真实 payload.log，判断最后一次退出是否真的完成了逐层还原。

用法：
  python tools/check_indicator_restore.py --self-test
  python tools/check_indicator_restore.py
  python tools/check_indicator_restore.py --log <path>
"""

from __future__ import annotations

import argparse
import os
import re
import sys

START_MARK = "载荷启动"
EXIT_MARK = "宿主退出，还原后转入待命"
TIMEOUT_MARK = "宿主心跳超时"
IND_SELECTED_RE = re.compile(r"\[Ind\] .* 选中 ")
# [Restore] restored=18 (cache ...) 选中层=2 画刷=3/3
RESTORE_RE = re.compile(r"\[Restore\] restored=(?P<n>-?\d+).*?选中层=(?P<layers>\d+) 画刷=(?P<ok>\d+)/(?P<total>\d+)")
RESTORE_FAIL_RE = re.compile(r"\[Restore\] 画刷写回失败 (?P<n>\d+) 个")

CPP_EXPECTATIONS = [
    ('染色前逐层记录原色', r"RecordBrushOrigins\(e\.handle,\s*L\"Fill\"\)"),
    ('退出时逐层写回', r"RestoreBrushOriginsOf\(e\.handle,\s*L\"Fill\"\)"),
    ('退出兜底遍历画刷表', r"for\s*\(const\s+auto&\s+kv\s*:\s*g_indBrushOrig\)"),
]


def cpp_source_path() -> str:
    return os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "..", "payload", "ShadeBarTap.cpp")


def verify_cpp_source(path: str) -> tuple[bool, list[str]]:
    if not os.path.isfile(path):
        return False, [f"C++ 源码不存在：{path}"]
    with open(path, encoding="utf-8", errors="replace") as fh:
        text = fh.read()
    lines: list[str] = []
    ok = True
    for name, pattern in CPP_EXPECTATIONS:
        hit = re.search(pattern, text) is not None
        lines.append(f"[{'PASS' if hit else 'FAIL'}] 源码约定 {name}")
        ok = ok and hit
    # 顺序约束：记录必须发生在写目标色之前，否则会把我们染的色当成原色。
    rec = text.find('RecordBrushOrigins(e.handle, L"Fill")')
    write = text.find('SetColorProp(e.handle, L"Fill", want)')
    ordered = rec != -1 and write != -1 and rec < write
    lines.append(f"[{'PASS' if ordered else 'FAIL'}] 源码约定 记录先于染色")
    return ok and ordered, lines


def analyze(lines: list[str]) -> dict:
    session: dict | None = None
    for line in lines:
        if START_MARK in line:
            session = {"selected": False, "restore": None, "fail": 0}
            continue
        if session is None:
            continue
        if IND_SELECTED_RE.search(line):
            session["selected"] = True
            continue
        m = RESTORE_RE.search(line)
        if m:
            session["restore"] = {k: int(v) for k, v in m.groupdict().items()}
            session["fail"] = 0
            continue
        m = RESTORE_FAIL_RE.search(line)
        if m:
            session["fail"] += int(m.group("n"))

    if session is None:
        return {"status": "NO_SESSION", "detail": "日志里没有载荷启动记录"}
    if not session["selected"]:
        return {"status": "NOT_APPLICABLE",
                "detail": "本次会话没有给选中态指示条染过色，无需还原"}
    r = session["restore"]
    if r is None:
        return {"status": "FAIL", "detail": "染过选中态，但退出时没有任何 [Restore] 记录"}
    if r["total"] == 0:
        return {"status": "FAIL",
                "detail": "染过选中态，但退出时没有记录到任何画刷原色（旧载荷逻辑）"}
    if r["ok"] < r["total"] or session["fail"]:
        return {"status": "FAIL",
                "detail": f"画刷逐层写回不完整：{r['ok']}/{r['total']}，失败 {session['fail']} 个"}
    return {"status": "OK",
            "detail": f"选中层={r['layers']}，画刷逐层写回 {r['ok']}/{r['total']}"}


SELF_FIXTURES: list[tuple[str, list[str], str]] = [
    ("无会话", ["一行日志"], "NO_SESSION"),
    ("未染选中态", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=6.0 正常 b=0x2 -> 72FFFFFF (elem=1 brush=0 all=0 rb=72FFFFFF ok=1)",
        "[Restore] restored=17 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=00000000) 选中层=0 画刷=0/0",
    ], "NOT_APPLICABLE"),
    ("逐层还原成功", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Loop] 宿主退出，还原后转入待命",
        "[Restore] restored=18 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 画刷=3/3",
    ], "OK"),
    ("部分画刷没写回", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=18 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 画刷=2/3",
    ], "FAIL"),
    ("写回失败明细", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=18 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 画刷=3/3",
        "[Restore] 画刷写回失败 1 个（句柄可能已失效）",
    ], "FAIL"),
    ("旧载荷无逐层计数", [
        "==== ShadeBar 载荷启动 build=OLD pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=17 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=00000000)",
    ], "FAIL"),
    ("多会话取最后", [
        "==== ShadeBar 载荷启动 build=OLD pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=17 (cache t=0 d=0 g=0 n=72000000 s=00000000) 选中层=0 画刷=0/0",
        "==== ShadeBar 载荷启动 build=NEW pid=2 ====",
        "[Ind] h=0x2 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=18 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 画刷=3/3",
    ], "OK"),
]


def self_test() -> int:
    ok = True
    for name, lines, expect in SELF_FIXTURES:
        got = analyze(lines)["status"]
        flag = "PASS" if got == expect else "FAIL"
        if got != expect:
            ok = False
        print(f"[{flag}] {name}: expect={expect} got={got}")

    src_ok, detail_lines = verify_cpp_source(cpp_source_path())
    for line in detail_lines:
        print(line)
    ok = ok and src_ok

    print("RESULT:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


def default_log() -> str:
    base = os.environ.get("LOCALAPPDATA")
    if base:
        return os.path.join(base, "ShadeBar", "payload.log")
    return os.path.expanduser("~/ShadeBar/payload.log")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--log", default=default_log())
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()

    if args.self_test:
        return self_test()

    if not os.path.isfile(args.log):
        print(f"[FAIL] 日志不存在：{args.log}")
        return 1
    with open(args.log, encoding="utf-8", errors="replace") as fh:
        result = analyze(fh.readlines())
    print(f"status: {result['status']}")
    print(f"detail: {result['detail']}")
    return 0 if result["status"] in ("OK", "NOT_APPLICABLE") else 1


if __name__ == "__main__":
    sys.exit(main())
