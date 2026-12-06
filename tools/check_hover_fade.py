#!/usr/bin/env python3
"""悬停过渡（渐入渐出）自检。

背景：系统原版的悬停高亮是**短过渡**，不是瞬时跳变。载荷的自建图层如果直接换画刷
颜色，观感就是"啪"地出现一块，用户会描述成"不跟手"（2026-12-07 反馈）。
载荷因此加了一条 16 ms 的软件补间：进入 110 ms、离开 140 ms，缓出二次曲线。

本脚本把三件事锁住，防止后续改动把它悄悄改坏：

1. **时长常量**（110 / 140 ms）与源码一致；
2. **插值端点必须精确**：t<=0 原样、t>=1 目标值——差一个 LSB 就会在过渡收尾时"闪一下"；
3. **只有非通知态才平滑**：通知是闪烁，平滑会糊掉节奏；两处调用点都必须传 `!at`。

用法：
  python tools/check_hover_fade.py            # 默认即自检
  python tools/check_hover_fade.py --self-test
"""

from __future__ import annotations

import argparse
import os
import re
import sys

FADE_IN_MS = 110
FADE_OUT_MS = 140
FRAME_MS = 16

FADE_IN_RE = re.compile(r"kFadeInMs\s*=\s*(\d+)")
FADE_OUT_RE = re.compile(r"kFadeOutMs\s*=\s*(\d+)")
LERP_RE = re.compile(r"static unsigned LerpArgb.*?\n\}", re.S)
CALL_RE = re.compile(r"UpdatePlate\([^;]*?,\s*(!?at)\s*\)\s*;")


def cpp_source_path() -> str:
    return os.path.join(os.path.dirname(os.path.abspath(__file__)),
                        "..", "payload", "ShadeBarTap.cpp")


def read_source(path: str) -> str:
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read()


def ease_out_quad(t: float) -> float:
    """与 C++ 的 e = 1 - (1-t)^2 一致。"""
    return 1.0 - (1.0 - t) * (1.0 - t)


def lerp_argb(frm: int, to: int, t: float) -> int:
    """与 C++ LerpArgb 一致：端点精确，逐通道四舍五入并夹紧到 0..255。"""
    if t <= 0.0:
        return frm
    if t >= 1.0:
        return to
    out = 0
    for shift in (0, 8, 16, 24):
        a = (frm >> shift) & 0xFF
        b = (to >> shift) & 0xFF
        v = int(a + (b - a) * t + 0.5)
        out |= max(0, min(255, v)) << shift
    return out


def alpha_of(argb: int) -> int:
    return (argb >> 24) & 0xFF


def simulate(frm: int, to: int, dur_ms: int) -> list[tuple[int, int]]:
    """按 16 ms 一帧推进，返回 [(t_ms, argb)]，最后一帧必须精确等于 to。"""
    frames: list[tuple[int, int]] = []
    t_ms = 0
    while True:
        t = min(1.0, t_ms / dur_ms) if dur_ms else 1.0
        frames.append((t_ms, lerp_argb(frm, to, ease_out_quad(t))))
        if t >= 1.0:
            return frames
        t_ms += FRAME_MS


def check_curve() -> list[str]:
    errs: list[str] = []
    if ease_out_quad(0.0) != 0.0:
        errs.append("缓动曲线 t=0 不为 0")
    if ease_out_quad(1.0) != 1.0:
        errs.append("缓动曲线 t=1 不为 1")
    if abs(ease_out_quad(0.5) - 0.75) > 1e-9:
        errs.append(f"缓出中点应为 0.75，实际 {ease_out_quad(0.5)}")
    prev = -1.0
    for i in range(101):
        v = ease_out_quad(i / 100.0)
        if v < prev - 1e-12:
            errs.append(f"缓动曲线在 t={i / 100.0} 处回退")
            break
        prev = v
    return errs


def check_endpoints() -> list[str]:
    errs: list[str] = []
    frm, to = 0x00303030, 0x80F2F2F2
    if lerp_argb(frm, to, 0.0) != frm:
        errs.append("t=0 未返回原值")
    if lerp_argb(frm, to, 1.0) != to:
        errs.append("t=1 未返回目标值")
    if lerp_argb(frm, to, -0.5) != frm:
        errs.append("t<0 未夹回原值")
    if lerp_argb(frm, to, 1.5) != to:
        errs.append("t>1 未夹回目标值")
    return errs


def check_frames() -> list[str]:
    errs: list[str] = []
    frm, to = 0x00303030, 0x80F2F2F2
    for dur in (FADE_IN_MS, FADE_OUT_MS):
        frames = simulate(frm, to, dur)
        alphas = [alpha_of(a) for _, a in frames]
        if frames[0][1] != frm:
            errs.append(f"{dur} ms：首帧不等于起始色")
        if frames[-1][1] != to:
            errs.append(f"{dur} ms：末帧不等于目标色")
        if frames[-1][0] < dur:
            errs.append(f"{dur} ms：{frames[-1][0]} ms 就结束了，时长不足")
        if any(b < a for a, b in zip(alphas, alphas[1:])):
            errs.append(f"{dur} ms：alpha 出现回退（会闪）")
        # 应该真的"渐"进去：中途至少有一帧既不是起点也不是终点
        mids = [a for a in alphas if a not in (alpha_of(frm), alpha_of(to))]
        if not mids:
            errs.append(f"{dur} ms：没有任何中间帧，等于瞬时跳变")
    return errs


def check_cpp(path: str) -> list[str]:
    errs: list[str] = []
    if not os.path.isfile(path):
        return [f"C++ 源码不存在：{path}"]
    text = read_source(path)

    m_in, m_out = FADE_IN_RE.search(text), FADE_OUT_RE.search(text)
    if not m_in or int(m_in.group(1)) != FADE_IN_MS:
        errs.append(f"kFadeInMs 应为 {FADE_IN_MS}，实际 {m_in.group(1) if m_in else '缺失'}")
    if not m_out or int(m_out.group(1)) != FADE_OUT_MS:
        errs.append(f"kFadeOutMs 应为 {FADE_OUT_MS}，实际 {m_out.group(1) if m_out else '缺失'}")

    body = LERP_RE.search(text)
    if not body:
        errs.append("未找到 LerpArgb 函数")
    else:
        src = re.sub(r"\s+", " ", body.group(0))
        if "if (t <= 0.0) return from;" not in src:
            errs.append("LerpArgb 缺少 t<=0 的端点短路")
        if "if (t >= 1.0) return to;" not in src:
            errs.append("LerpArgb 缺少 t>=1 的端点短路")

    # 两处调用点（事件即时重绘 + 全量扫描）都必须把通知态排除在平滑之外。
    calls = CALL_RE.findall(text)
    if len(calls) != 2:
        errs.append(f"UpdatePlate 调用点应有 2 处，实际 {len(calls)}")
    elif any(c != "!at" for c in calls):
        errs.append(f"调用点必须传 !at（通知态不平滑），实际 {calls}")

    # 主循环必须把帧率收紧到 16 ms，否则过渡会跳帧。
    if "? 16 : 120" not in re.sub(r"\s+", " ", text):
        errs.append("主循环休眠未包含 16 ms 的过渡节奏")
    return errs


def self_test() -> int:
    ok = True
    checks = [
        ("缓动曲线", check_curve()),
        ("插值端点", check_endpoints()),
        ("逐帧模拟", check_frames()),
        ("C++ 源码一致性", check_cpp(cpp_source_path())),
    ]
    for name, errs in checks:
        if errs:
            ok = False
            for e in errs:
                print(f"[FAIL] {name}: {e}")
        else:
            print(f"[PASS] {name}")

    # 给人看的一行实测：0% → 50% 在 110 ms 内的 alpha 轨迹。
    frames = simulate(0x00303030, 0x80F2F2F2, FADE_IN_MS)
    trail = " ".join(str(alpha_of(a)) for _, a in frames)
    print(f"alpha 轨迹（0→128，{FADE_IN_MS} ms）：{trail}")
    print(f"RESULT: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true", help="运行内置自检（默认行为）")
    ap.parse_args()
    return self_test()


if __name__ == "__main__":
    sys.exit(main())
