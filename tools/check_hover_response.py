#!/usr/bin/env python3
"""悬停过渡自检（XAML 原生动效）。

走过两条弯路，都写在这里防止回头：

1. 软件补间 110/140 ms —— 验收"太慢"；
2. 软件补间 70/55 ms + 抢占 + 可唤醒等待 —— 验收"还是卡顿"。

根因不是参数：每帧一次跨 ABI 的 `put_Color` 会触发依赖属性变更与重绘，帧还要走
"主循环线程 → PostToUi → UI 线程"两跳，任务栏一忙就掉帧。

现在的做法与系统同源：**颜色一次设到位，过渡只动 `Opacity`**。`DoubleAnimation`
动 Opacity 属于独立动画，由动画线程插值，UI 线程只在状态变化时 `Begin()` 一次。

本脚本守这些不变式：

1. 不许再把逐帧补间加回来（`g_fades` / `UiFade` / `LerpArgb` …）；
2. 必须有 Storyboard + DoubleAnimation，且目标是 `Opacity`；
3. `From` 必须传 null（从当前值接着走，快速扫过反向不跳）；
4. 只有目标态可见时才改画刷颜色——否则"先变透明再淡出"等于瞬灭；
5. 通知脉动接管前必须 `StopPlateFade`（动画值优先于本地值）；
6. 时长常量：进入 > 离开（扫过不拖尾）；
7. 通知闪烁是"往复 + 闪两下就停"，不是一直闪（系统原生行为）。

用法：
  python tools/check_hover_response.py
"""

from __future__ import annotations

import argparse
import os
import re
import sys

# 注意别用 "PlateFade"：StopPlateFade 合法，会误判。
BANNED = ["g_fades", "g_fadeActive", "UiFade", "LerpArgb", "kFadeInMs", "kFadeOutMs",
          "FadeProgress", "struct PlateFade", "g_wakeEvent"]

DUR_RE = re.compile(r"kFadeInTicks\s*=\s*(\d+)\s*\*\s*10000")
DUR_OUT_RE = re.compile(r"kFadeOutTicks\s*=\s*(\d+)\s*\*\s*10000")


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
            errs.append(f"源码仍引用已废弃的软件补间符号 {name}")
    if "PostToUi(UiFade)" in text or "case UiFade" in text:
        errs.append("主循环仍在投递 UiFade（逐帧补间已删除）")
    return errs


def check_storyboard(text: str) -> list[str]:
    errs: list[str] = []
    if "Windows.UI.Xaml.Media.Animation.Storyboard" not in text:
        errs.append("没有创建 Storyboard")
    if "Windows.UI.Xaml.Media.Animation.DoubleAnimation" not in text:
        errs.append("没有创建 DoubleAnimation")
    if 'HStringReference(L"Opacity")' not in text:
        errs.append("动画目标属性不是 Opacity")
    if "static void FadePlateTo(" not in text:
        errs.append("缺少 FadePlateTo 过渡入口")
    if "put_From(nullptr)" not in text:
        errs.append("From 没有传 null（快速扫过时会跳变）")
    # 缓动必须是缓出三次（前段更急，用户反馈"轻微不跟手"后从二次换的）
    if "CubicEase" not in text or "EasingMode_EaseOut" not in text:
        errs.append("缺少缓出三次缓动（CubicEase + EaseOut）")
    return errs


def check_semantics(text: str) -> list[str]:
    errs: list[str] = []
    flat = re.sub(r"\s+", " ", text)
    # 只有可见时才改颜色
    if "const bool visible = ((want >> 24) & 0xFFu) > 0" not in flat:
        errs.append("UpdatePlate 没有先判断\"目标态是否可见\"（离开会瞬灭）")
    if "if (visible && (want != p.shownBg || stroke != p.shownStroke))" not in flat:
        errs.append("颜色不是\"可见时才写\"")
    # 通知接管前必须停动画
    if "static void StopPlateFade(" not in text:
        errs.append("缺少 StopPlateFade")
    m = re.search(r"static void SyncPulse\(InstanceHandle bgH, bool at\)\s*\{(.*?)\n\}", text, re.S)
    if not m:
        errs.append("找不到 SyncPulse")
    elif "StartPulse" not in m.group(1) or "StopPulse" not in m.group(1):
        errs.append("SyncPulse 没有走 StartPulse/StopPulse")
    elif "->put_Opacity(1.0);" in m.group(1):
        errs.append("通知接管时直接写 Opacity（应由 StartPulse 统一处理）")
    # 闪烁必须是 XAML 往复动画，且"闪两下就停"（系统原生不会一直闪）
    if "put_AutoReverse(TRUE)" not in text:
        errs.append("通知闪烁没有用往复动画（AutoReverse）")
    if "RepeatBehaviorType_Forever" in text:
        errs.append("通知闪烁仍设成 Forever（系统原生是闪两下就停）")
    if "kPulseBlinks" not in text:
        errs.append("通知闪烁没有显式次数（应闪 2 下）")
    # 闪完必须显式收尾：不依赖动画引擎"停在哪一帧"，一律钉回满不透明。
    if "static void UiPulseSettleProc(" not in text:
        errs.append("缺少闪烁收尾（闪够次数后可能停在半透明上）")
    # 不许再有逐帧采样系统 alpha 的逻辑
    if "ReadSystemBgAlpha" in text:
        errs.append("仍在逐帧读系统 alpha（会占 UI 线程，扫过时通知会卡）")
    # 脉动接管必须只做一次：每次指针事件都 StopPlateFade 会把闪烁拉回满不透明。
    if "if (!g_pulsing.count(bgH))" not in flat:
        errs.append("SyncPulse 每次都接管脉动（扫过通知图标时闪烁会被拉平）")

    # 抢占必须是 O(1)：只收上一个悬停图层。
    # 遍历全部图层的版本既慢，又会把选中/通知按下去（"选中闪一下"）。
    if "static void YieldPrevHover(" not in text:
        errs.append("缺少抢占收尾（YieldPrevHover）")
    if "for (auto& kv : g_plates)" in re.sub(r"\s+", " ", text):
        # 允许出现在别处，但抢占函数体内不能有整表遍历
        m = re.search(r"static void YieldPrevHover\(InstanceHandle newBg\)\s*\{(.*?)\n\}",
                      text, re.S)
        if m and "g_plates" in m.group(1) and "for (" in m.group(1):
            errs.append("抢占函数在遍历全部图层（O(n) 且会误伤选中/通知）")
    # 事件路径不许置 dirty：主循环会因此补一次全量扫描，把动画帧挤掉。
    btn = re.search(r"class HoverButtonHandler.*?private:", text, re.S)
    if btn and "InterlockedExchange(&g_dirty, 1)" in btn.group(0):
        errs.append("指针回调仍在置 g_dirty（会触发全量扫描，扫过就卡）")
    # 通知分类要走缓存，不在事件里反复读系统画刷
    if "g_atCache" not in text:
        errs.append("通知态没有缓存（指针事件每次都读系统画刷）")
    return errs


def check_duration(text: str) -> list[str]:
    errs: list[str] = []
    a, b = DUR_RE.search(text), DUR_OUT_RE.search(text)
    if not a or not b:
        return ["找不到 kFadeInTicks / kFadeOutTicks"]
    fin, fout = int(a.group(1)), int(b.group(1))
    if fin <= 0 or fout <= 0:
        errs.append("时长不能为 0（那就是瞬切）")
    if fout >= fin:
        errs.append(f"离开 {fout} ms 不短于进入 {fin} ms，快速扫过会拖尾")
    if fin > 120:
        errs.append(f"进入 {fin} ms 偏慢（验收要求跟手，建议 60~90）")
    return errs


def self_test() -> int:
    path = source_path()
    if not os.path.isfile(path):
        print(f"[FAIL] 源码不存在：{path}")
        return 1
    text = read_source(path)

    ok = True
    for name, errs in [
        ("无逐帧补间", check_no_fade(text)),
        ("原生动效", check_storyboard(text)),
        ("语义正确", check_semantics(text)),
        ("时长", check_duration(text)),
    ]:
        if errs:
            ok = False
            for e in errs:
                print(f"[FAIL] {name}: {e}")
        else:
            print(f"[PASS] {name}")

    a, b = DUR_RE.search(text), DUR_OUT_RE.search(text)
    if a and b:
        print(f"链路：指针事件 → 颜色写一次 → Storyboard(DoubleAnimation/Opacity) "
              f"{a.group(1)}ms 进 / {b.group(1)}ms 出（动画线程插值）")
    print(f"RESULT: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true", help="运行内置自检（默认行为）")
    ap.parse_args()
    return self_test()


if __name__ == "__main__":
    sys.exit(main())
