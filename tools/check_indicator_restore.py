#!/usr/bin/env python3
"""选中态指示条退出还原检查（G4）。

现象：软件退出后，任务栏上（尤其是之前被选中的）指示条仍是软件配置的颜色，
      必须重启 explorer 重建视觉树才恢复系统默认。

根因（两轮日志实证）：
  1. 选中态 Fill 有多层，**首层往往是透明覆盖层**（Color 读回 0x00000000），
     真正渲染的那层在更深层里；只缓存首层会把原色记成 0，还原整体被跳过。
  2. 载荷运行中会建立"新连接"（重连），`ResetTreeHandles` 会丢弃句柄型缓存；
     之后若没有任何图标处于选中态，退出时"按句柄记录的原色"就是空的，
     之前染过的选中态画刷没人还原（`选中层=0 画刷=0/0`）。

修复约定（crates/shadebar-inject/src/ops.rs + xaml.rs）：
  * 染色前 `record_brush_origins` 按画刷对象逐层记录原色，重连时**不清空**；
  * `restore_tinted_layers_of` 按内容把"选中色残留"映射回选中态原色、
    "正常色残留"映射回正常态原色；
  * 选中态再额外 `set_all_brush_colors_of_prop` 逐层写回；
  * 退出最后按句柄表直接写回所有染过的画刷（属性链已摸不到时兜底）。

本脚本做两件事：
  1. --self-test：固定日志 fixture 校验判定 + 核对 C++ 源码约定未漂移；
  2. 读真实 payload.log，判断最后一次退出是否完成了逐层还原。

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
IND_SELECTED_RE = re.compile(r"\[Ind\] .* 选中 ")
# [Restore] restored=15 (cache ...) 选中层=2 正常层=3
RESTORE_RE = re.compile(
    r"\[Restore\] restored=(?P<n>-?\d+).*?选中层=(?P<sel>\d+) 正常层=(?P<norm>\d+)"
    r"(?: 画刷表=(?P<mapok>\d+)/(?P<maptotal>\d+))?")
RESTORE_FAIL_RE = re.compile(r"\[Restore\] .*失败 (?P<n>\d+)")

CPP_EXPECTATIONS = [
    ("染色前逐层记录原色",
     "ops.rs", r'record_brush_origins\(e\.handle,\s*"Fill"\)'),
    ("按内容映射回原色",
     "ops.rs", r'restore_tinted_layers_of\(\s*e\.handle,\s*"Fill"'),
    ("选中态逐层写回",
     "ops.rs", r'set_all_brush_colors_of_prop\(\s*e\.handle,\s*"Fill",\s*target'),
    ("退出时直接写回画刷句柄",
     "ops.rs", r"ind_brush_orig\.iter\(\)[\s\S]*?set_brush_color_direct\(h,\s*orig\)"),
]


def rust_source_path(name: str = "ops.rs") -> str:
    return os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "..", "crates", "shadebar-inject", "src", name)


def verify_source() -> tuple[bool, list[str]]:
    lines: list[str] = []
    ok = True
    cache: dict[str, str] = {}
    for name, filename, pattern in CPP_EXPECTATIONS:
        if filename not in cache:
            path = rust_source_path(filename)
            if not os.path.isfile(path):
                return False, [f"Rust 源码不存在：{path}"]
            with open(path, encoding="utf-8", errors="replace") as fh:
                cache[filename] = fh.read()
        hit = re.search(pattern, cache[filename]) is not None
        lines.append(f"[{'PASS' if hit else 'FAIL'}] 源码约定 {name}")
        ok = ok and hit
    return ok, lines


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
            session["restore"] = {k: int(v) for k, v in m.groupdict().items() if v is not None}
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
    map_ok = r.get("mapok", 0)
    if r["sel"] + r["norm"] == 0 and map_ok == 0:
        return {"status": "FAIL",
                "detail": "染过选中态，但退出时一层都没写回（旧载荷逻辑）"}
    if session["fail"]:
        return {"status": "FAIL", "detail": f"写回失败 {session['fail']} 层"}
    return {"status": "OK",
            "detail": (f"选中层={r['sel']}，正常层={r['norm']}，"
                       f"画刷表={map_ok}/{r.get('maptotal', 0)}")}


SELF_FIXTURES: list[tuple[str, list[str], str]] = [
    ("无会话", ["一行日志"], "NO_SESSION"),
    ("未染选中态", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=6.0 正常 b=0x2 -> 72FFFFFF (elem=1 brush=0 all=0 rb=72FFFFFF ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=00000000) 选中层=0 正常层=6",
    ], "NOT_APPLICABLE"),
    ("选中后逐层还原", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 正常层=6 画刷表=3/3",
    ], "OK"),
    ("重连后按内容收回（退出时已无选中）", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Tap] 全量快照重建开始（新连接首个 Add）",
        "[Ind] h=0x1 w=6.0 正常 b=0x2 -> 72FFFFFF (elem=1 brush=0 all=0 rb=72FFFFFF ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=0 正常层=6 画刷表=3/3",
    ], "OK"),
    ("仅靠画刷表收回（属性链已摸不到）", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Tap] 全量快照重建开始（新连接首个 Add）",
        "[Ind] h=0x1 w=6.0 正常 b=0x2 -> 72FFFFFF (elem=1 brush=0 all=0 rb=72FFFFFF ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=0 正常层=0 画刷表=3/3",
    ], "OK"),
    ("一层都没写回", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=0 正常层=0 画刷表=0/3",
    ], "FAIL"),
    ("写回失败明细", [
        "==== ShadeBar 载荷启动 build=X pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 正常层=6 画刷表=3/3",
        "[Restore] 写回失败 1 层",
    ], "FAIL"),
    ("旧载荷无逐层计数", [
        "==== ShadeBar 载荷启动 build=OLD pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=00000000)",
    ], "FAIL"),
    ("多会话取最后", [
        "==== ShadeBar 载荷启动 build=OLD pid=1 ====",
        "[Ind] h=0x1 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=15 (cache t=0 d=0 g=0 n=72000000 s=00000000) 选中层=0 正常层=0",
        "==== ShadeBar 载荷启动 build=NEW pid=2 ====",
        "[Ind] h=0x2 w=16.0 选中 b=0x0 -> FFFFFFFF (elem=1 brush=1 all=2 rb=00000000 ok=1)",
        "[Restore] restored=15 (cache t=E4000000 d=E4000000 g=E4000000 n=72000000 s=FF0078D4) 选中层=2 正常层=6",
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

    src_ok, detail_lines = verify_source()
    for line in detail_lines:
        print(line)
    ok = ok and src_ok

    print("RESULT:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


def default_log() -> str:
    # v1.12.0 起 payload.log 写在载荷 DLL 旁边（便携 / 预览 = <exe>/data，安装版 =
    # %LOCALAPPDATA%\<产品>），不再固定写 %LOCALAPPDATA%\ShadeBar。按候选列表挑
    # “最新存在”的那一份；都不存在时返回预览那份，报错信息才对得上实际场景。
    env = os.environ.get("SHADEBAR_PAYLOAD_LOG")
    if env:
        return env
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    cands = [os.path.join(root, "dist", "data", "payload.log"),
             os.path.join(root, "data", "payload.log")]
    base = os.environ.get("LOCALAPPDATA")
    if base:
        for prod in ("ShadeBar", "BarWright"):
            cands.append(os.path.join(base, prod, "payload.log"))
    best = None
    for p in cands:
        if os.path.isfile(p):
            m = os.path.getmtime(p)
            if best is None or m > best[0]:
                best = (m, p)
    return best[1] if best else cands[0]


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
