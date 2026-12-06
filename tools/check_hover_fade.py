#!/usr/bin/env python3
"""悬停过渡（渐入渐出）自检。

背景：系统原版的悬停高亮是**短过渡**，不是瞬时跳变。载荷的自建图层如果直接换画刷
颜色，观感就是"啪"地出现一块，用户会描述成"不跟手"（2026-12-07 反馈）。

第一版做了 16 ms 软件补间，进入 110 ms、离开 140 ms。验收又暴露两个问题：

* **太慢**——主循环用 `Sleep(16)`（实际 15.6 ms）配阈值 `>= 16`，每拍差零点几毫秒
  凑不够，周期性跳帧，实际只有约 31 fps；
* **多个图标同亮**——离开 140 ms 比进入还长，且每个图标各跑各的补间，鼠标快速扫过
  时屏幕上会同时挂 3~4 个半透明高亮。

本版改为进入 70 ms、离开 55 ms（**离开必须比进入快**），帧阈值降到 11 ms，并加
"抢占"：新图标进入时，别的残影压到 20 ms 内收干净，同一时刻最多两个（交叉淡变）。

本脚本把这几件事锁住：

1. 时长常量（70 / 55 / 20 ms）与源码一致，且 `离开 < 进入`、`抢占 < 进入的一半`；
2. 插值端点必须精确：t<=0 原样、t>=1 目标值——差一个 LSB 就会在收尾时"闪一下"；
3. 首帧必须够快：16 ms 内至少走到目标的三成，否则手感就是"慢"；
4. 只有非通知态才平滑：两处调用点都必须传 `!at`；
5. 快速扫过时同时可见的高亮数必须 ≤ 2（旧参数下是 4，模拟可复现）。

用法：
  python tools/check_hover_fade.py            # 默认即自检
  python tools/check_hover_fade.py --self-test
"""

from __future__ import annotations

import argparse
import math
import os
import re
import sys

FADE_IN_MS = 70
FADE_OUT_MS = 55
YIELD_MS = 20
FRAME_MS = 16          # Windows 默认 Sleep 粒度约 15.6 ms，按 16 模拟
TICK_MS = 11           # 主循环投递阈值（必须小于 Sleep 粒度）

FADE_IN_RE = re.compile(r"kFadeInMs\s*=\s*(\d+)")
FADE_OUT_RE = re.compile(r"kFadeOutMs\s*=\s*(\d+)")
YIELD_RE = re.compile(r"kFadeYieldMs\s*=\s*(\d+)")
LERP_RE = re.compile(
    r"static unsigned LerpArgb\(unsigned from, unsigned to, double t\)\s*\{.*?\n\}", re.S)
CALL_RE = re.compile(r"UpdatePlate\([^;]*?,\s*(!?at)\s*\)\s*;")
TICK_RE = re.compile(r"nowTick\s*-\s*lastFadeTick\s*>=\s*(\d+)")
YIELD_DEF_RE = re.compile(r"static void YieldOtherFades\(InstanceHandle keepBg\)\s*\{")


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


def half_time_ms(dur_ms: int) -> float:
    """缓出二次曲线走到 50% 亮度的时刻。解 1-(1-t)^2 = 0.5 → t = 1-√0.5。"""
    return dur_ms * (1.0 - math.sqrt(0.5))


def sweep_peak(fade_in: int, fade_out: int, yield_ms: int | None,
               step_ms: int = 60, count: int = 6) -> int:
    """模拟鼠标每 step_ms 扫过一个图标，返回"同时可见的高亮"峰值个数。

    可见阈值取 alpha 16/255（约 6%）——低于这个亮度基本看不出来。
    有 yield_ms 表示新图标进入时旧图标被抢占收尾；None 表示旧版行为（各跑各的）。
    """
    enters = [i * step_ms for i in range(count)]
    tail = yield_ms if yield_ms is not None else fade_out
    horizon = enters[-1] + max(fade_in, fade_out) + tail
    peak = 0
    for t in range(horizon + 1):
        visible = 0
        for i, t_in in enumerate(enters):
            t_out = enters[i + 1] if i + 1 < len(enters) else None
            if t < t_in:
                continue
            if t_out is None or t < t_out:
                v = ease_out_quad(min(1.0, (t - t_in) / fade_in))
            else:
                # 离开瞬间的亮度
                v0 = ease_out_quad(min(1.0, (t_out - t_in) / fade_in))
                dur = yield_ms if yield_ms is not None else fade_out
                v = v0 * (1.0 - ease_out_quad(min(1.0, (t - t_out) / dur)))
            if v * 255.0 >= 16.0:
                visible += 1
        peak = max(peak, visible)
    return peak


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
        mids = [a for a in alphas if a not in (alpha_of(frm), alpha_of(to))]
        if not mids:
            errs.append(f"{dur} ms：没有任何中间帧，等于瞬时跳变")
    return errs


def check_responsiveness() -> list[str]:
    """第一帧（16 ms）必须走到目标的三成以上，否则手感就是"慢"。"""
    errs: list[str] = []
    frames = simulate(0x00303030, 0x80F2F2F2, FADE_IN_MS)
    if len(frames) < 2:
        return [f"进入只有 {len(frames)} 帧，太短"]
    first_gain = alpha_of(frames[1][1]) / 128.0
    if first_gain < 0.30:
        errs.append(f"16 ms 只走到 {first_gain:.0%}，手感会偏慢（应 >= 30%）")
    if FADE_OUT_MS >= FADE_IN_MS:
        errs.append(f"离开 {FADE_OUT_MS} ms 不短于进入 {FADE_IN_MS} ms，"
                    "快速扫过会拖尾（多个图标同时亮）")
    if YIELD_MS * 2 > FADE_IN_MS:
        errs.append(f"抢占时长 {YIELD_MS} ms 超过进入的一半，残影会和新高亮撞车")
    return errs


def check_sweep() -> list[str]:
    """快速扫过时同时可见的高亮数：新版必须显著少于旧版。"""
    errs: list[str] = []
    new_peak = sweep_peak(FADE_IN_MS, FADE_OUT_MS, YIELD_MS)
    old_peak = sweep_peak(110, 140, None)
    if new_peak > 2:
        errs.append(f"扫过时最多同时亮 {new_peak} 个（应 <= 2）")
    if new_peak >= old_peak:
        errs.append(f"新参数峰值 {new_peak} 未低于旧参数 {old_peak}，抢占没起作用")
    return errs


def check_cpp(path: str) -> list[str]:
    errs: list[str] = []
    if not os.path.isfile(path):
        return [f"C++ 源码不存在：{path}"]
    text = read_source(path)
    flat = re.sub(r"\s+", " ", text)

    for regex, want, name in (
        (FADE_IN_RE, FADE_IN_MS, "kFadeInMs"),
        (FADE_OUT_RE, FADE_OUT_MS, "kFadeOutMs"),
        (YIELD_RE, YIELD_MS, "kFadeYieldMs"),
    ):
        m = regex.search(text)
        if not m or int(m.group(1)) != want:
            errs.append(f"{name} 应为 {want}，实际 {m.group(1) if m else '缺失'}")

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

    # 主循环投递阈值必须小于 Sleep 粒度，否则会周期性跳帧。
    m = TICK_RE.search(flat)
    if not m:
        errs.append("未找到主循环的补间投递阈值")
    elif int(m.group(1)) != TICK_MS:
        errs.append(f"投递阈值应为 {TICK_MS} ms（小于 15.6 ms 粒度），实际 {m.group(1)}")
    if "? 16 : 120" not in flat:
        errs.append("主循环休眠未包含过渡期的 16 ms 节奏")

    # 抢占逻辑必须在，且真的在指针进入时被调用。
    if not YIELD_DEF_RE.search(text):
        errs.append("缺少 YieldOtherFades 定义")
    if text.count("YieldOtherFades(") < 2:
        errs.append("YieldOtherFades 只在定义处出现，未被指针事件调用")
    if "g_hoverButtons.erase(old)" not in flat:
        errs.append("指针进入时没有清理旧的悬停记录（会多个图标同亮）")

    # 空闲睡眠必须可被悬停事件打断：否则补间第一帧会迟到 100+ ms，
    # 比 70/55 ms 的过渡本身还长，观感就是"延迟一下再瞬间亮起"。
    if "CreateEventW(nullptr, FALSE, FALSE, nullptr)" not in flat:
        errs.append("缺少可唤醒的事件句柄（g_wakeEvent）")
    if "WaitForSingleObject(g_wakeEvent, idleMs)" not in flat:
        errs.append("主循环仍在用不可打断的 Sleep")
    if text.count("SetEvent(g_wakeEvent)") < 1:
        errs.append("指针事件没有唤醒主循环")
    return errs


def self_test() -> int:
    ok = True
    checks = [
        ("缓动曲线", check_curve()),
        ("插值端点", check_endpoints()),
        ("逐帧模拟", check_frames()),
        ("跟手程度", check_responsiveness()),
        ("扫过重叠", check_sweep()),
        ("C++ 源码一致性", check_cpp(cpp_source_path())),
    ]
    for name, errs in checks:
        if errs:
            ok = False
            for e in errs:
                print(f"[FAIL] {name}: {e}")
        else:
            print(f"[PASS] {name}")

    frames = simulate(0x00303030, 0x80F2F2F2, FADE_IN_MS)
    trail = " ".join(str(alpha_of(a)) for _, a in frames)
    print(f"alpha 轨迹（0→128，{FADE_IN_MS} ms）：{trail}")
    print(f"扫过重叠峰值：旧 110/140 → {sweep_peak(110, 140, None)} 个；"
          f"新 {FADE_IN_MS}/{FADE_OUT_MS}+抢占{YIELD_MS} → "
          f"{sweep_peak(FADE_IN_MS, FADE_OUT_MS, YIELD_MS)} 个")
    print(f"RESULT: {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true", help="运行内置自检（默认行为）")
    ap.parse_args()
    return self_test()


if __name__ == "__main__":
    sys.exit(main())
