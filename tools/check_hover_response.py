#!/usr/bin/env python3
"""悬停响应自检（瞬时落色）。

历史：为了做出"系统那样的渐入渐出"，曾用主循环每 16 ms 投一帧、逐帧插值画刷颜色，
做 70/55 ms 的软件补间。两次验收都失败——先"太慢"，再"卡顿"。根因是这条链路本身：

  * 每帧一次跨 ABI 的 `put_Color`（背景 + 边框各一次），触发依赖属性变更与重绘；
  * 帧还要走"主循环线程 → PostToUi → UI 线程"两跳，任务栏一忙就掉帧；
  * explorer 按 vsync 出帧，软件补间很难与它对齐，看着就是抖。

系统原版顺滑，是因为它的过渡由 XAML 动画（动画线程）驱动，不是逐帧写属性。这条链路
做不到同等效果，于是改为**指针事件到达即落色**：一次 `put_Color`，零延迟、零逐帧开销。

本脚本守下面五条，防止有人再把软件补间加回来：

1. 源码里不得出现逐帧补间（`g_fades` / `UiFade` / `LerpArgb` / `kFadeInMs` …）；
2. 指针回调必须直接 `UpdateButtonNow`，不等主循环节流；
3. 单指针不变量：进新按钮时旧悬停记录当场作废（`g_hoverButtons.erase(old)`）；
4. `UpdatePlate` 只在颜色真的变化时写一次（否则全量扫描会反复触发重绘）；
5. `UpdatePlate` 不再有 `animate` 参数（没有"平滑"这条路）。

用法：
  python tools/check_hover_response.py
"""

from __future__ import annotations

import argparse
import os
import re
import sys

BANNED = ["g_fades", "g_fadeActive", "UiFade", "LerpArgb", "kFadeInMs", "kFadeOutMs",
          "FadeProgress", "PlateFade", "YieldOtherFades", "g_wakeEvent"]

CALL_RE = re.compile(r"UpdatePlate\([^;]*?\)\s*;")
PLATE_SIG_RE = re.compile(
    r"static void UpdatePlate\(InstanceHandle bgH, unsigned want, unsigned strokeWant,\s*"
    r"bool borderOn, bool active, bool bgOn\)\s*\{")
DIRECT_WRITE_RE = re.compile(
    r"if \(want != p\.shownBg \|\| stroke != p\.shownStroke\) \{\s*"
    r"ApplyPlateColors\(p, want, stroke\);", re.S)


def source_path() -> str:
    return os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "..", "payload", "ShadeBarTap.cpp")


def read_source(path: str) -> str:
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read()


def check_no_fade(text: str) -> list[str]:
    errs: list[str] = []
    for name in BANNED:
        if name in text:
            errs.append(f"源码仍引用已废弃的补间符号 {name}")
    if "PostToUi(UiFade)" in text or "case UiFade" in text:
        errs.append("主循环仍在投递 UiFade（逐帧补间已删除）")
    return errs


def check_event_path(text: str) -> list[str]:
    errs: list[str] = []
    # 指针回调必须直接重绘
    m = re.search(r"class HoverButtonHandler.*?private:", text, re.S)
    if not m:
        return ["找不到 HoverButtonHandler"]
    body = m.group(0)
    if "UpdateButtonNow(btn_)" not in body:
        errs.append("指针回调没有直接调用 UpdateButtonNow（会等主循环，出现延迟）")
    if "g_hoverButtons[btn_] = true;" not in body:
        errs.append("指针进入没有记录悬停状态")
    if "g_hoverButtons.erase(old)" not in body:
        errs.append("缺少单指针不变量：进新按钮时没有作废旧悬停记录（会多个图标同亮）")
    # 不置 urgent：每次移动都触发全量扫描会更卡
    if "g_urgent" in body and "InterlockedExchange(&g_urgent, 1)" in body:
        errs.append("指针回调不该置 urgent（会触发全量扫描）")
    return errs


def check_plate(text: str) -> list[str]:
    errs: list[str] = []
    if not PLATE_SIG_RE.search(text):
        errs.append("UpdatePlate 签名不符合预期（应已去掉 animate 参数）")
    if not DIRECT_WRITE_RE.search(text):
        errs.append("UpdatePlate 没有走\"颜色变了才写一次\"的直落路径")
    calls = CALL_RE.findall(text)
    if len(calls) != 2:
        errs.append(f"UpdatePlate 调用点应有 2 处，实际 {len(calls)}")
    elif any("at)" in c for c in calls):
        errs.append(f"调用点仍带 animate 参数：{calls}")
    return errs


def self_test() -> int:
    ok = True
    path = source_path()
    if not os.path.isfile(path):
        print(f"[FAIL] 源码不存在：{path}")
        return 1
    text = read_source(path)

    checks = [
        ("无逐帧补间", check_no_fade(text)),
        ("事件直达", check_event_path(text)),
        ("落色路径", check_plate(text)),
    ]
    for name, errs in checks:
        if errs:
            ok = False
            for e in errs:
                print(f"[FAIL] {name}: {e}")
        else:
            print(f"[PASS] {name}")

    print("悬停链路：PointerEntered/Exited → UpdateButtonNow → UpdatePlate → put_Color（一次）")
    print(f"RESULT: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true", help="运行内置自检（默认行为）")
    ap.parse_args()
    return self_test()


if __name__ == "__main__":
    sys.exit(main())
