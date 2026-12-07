"""锁住"图标背景四态的优先级与悬停加深"这条不变式。

背景（2026-12-07）：
1. 悬停在**已选中**的图标（当前窗口那个）上时，系统显示的是**悬停底色**，
   我们原来把"选中"排在"悬停"前面，于是悬停对它完全没反应。
2. 系统给"已选中图标"的悬停底色比"未选中图标"高 20 个百分点：
   实测 `0x80FFFFFF`（50%）与 `0xB3FFFFFF`（70%）。所以配置里只存基础值，
   这 20 由载荷在运行时补，封顶 100%。
3. 事件路径（UpdateButtonNow）和全量扫描（ApplyColors）必须共用同一套优先级：
   2026-12-07 第二次验收就是两条路径各写了一份，事件路径还停在旧顺序，
   悬停已选中图标要等下一次全扫才变色，肉眼是"慢半拍"。

要求（只看源码文本）：
1. 有唯一的 `ComputePlateTargets`，优先级为 `通知 > 悬停 > 选中 > 默认`；
2. 悬停且选中时走 alpha 补偿（`BoostAlpha(..., kHoverOnSelectedBoostPct)`）；
3. 补偿比例必须是 20 个百分点；
4. alpha 为 0 时不许补偿（用户把悬停透明度调成 0 就是不要底色，
   不能因为图标恰好选中就冒出一层 20% 的块）；
5. 图标边框同样悬停优先（`hv ? ext.borderHover : sel ? ext.borderSelected`），
   且悬停命中已选中图标时边框 alpha 也 +20（用户确认）；
6. `UpdateButtonNow` 与 `ApplyColors` 都必须调用 `ComputePlateTargets`，
   且不再保留旧顺序的内联表达式。

用法：python tools/check_hover_priority.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "payload" / "ShadeBarTap.cpp"

FAILS: list[str] = []


def function_body(text: str, name: str) -> str:
    """按大括号配对取一个函数体；找不到返回空串。"""
    m = re.search(r"static [^\n]*\b" + re.escape(name) + r"\([^)]*\)\s*\{", text)
    if not m:
        return ""
    depth = 1
    i = m.end()
    while i < len(text) and depth:
        ch = text[i]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        i += 1
    return text[m.end():i - 1]


def main() -> int:
    if not SRC.is_file():
        print(f"[FAIL] 找不到 {SRC}")
        return 1
    text = SRC.read_text(encoding="utf-8", errors="replace")

    # 1. 唯一的优先级实现：通知 > 悬停 > 选中 > 默认
    targets = function_body(text, "ComputePlateTargets")
    if not targets:
        FAILS.append("找不到 ComputePlateTargets（四态优先级的唯一实现）")
    else:
        m = re.search(
            r"t\.bg = at \? ext\.attentionBg\s*"
            r": hv \? \(sel \? BoostAlpha\(hoverBg, kHoverOnSelectedBoostPct\)\s*"
            r": hoverBg\)\s*"
            r": sel \? ext\.selectedBg\s*"
            r": ext\.defaultBg;",
            targets,
        )
        if not m:
            FAILS.append("ComputePlateTargets 的优先级不是 通知 > 悬停 > 选中 > 默认 的形状")
        # 5. 边框悬停优先，且悬停已选中时同样 +20
        if not re.search(
            r"t\.stroke = hv \? \(sel \? BoostAlpha\(ext\.borderHover, kHoverOnSelectedBoostPct\)\s*"
            r": ext\.borderHover\)\s*"
            r": sel \? ext\.borderSelected",
            targets,
        ):
            FAILS.append("图标边框没有跟着悬停优先，或悬停已选中时没有 +20")

    # 2/3. 补偿比例必须是 20 个百分点，且真的被调用
    if "kHoverOnSelectedBoostPct = 20" not in text:
        FAILS.append("悬停加深比例不是 20 个百分点")
    if "BoostAlpha(hoverBg, kHoverOnSelectedBoostPct)" not in text:
        FAILS.append("悬停且选中时没有走 alpha 补偿")

    # 4. alpha 为 0 不许补偿
    body = re.search(r"static unsigned BoostAlpha\(.*?\n\}", text, re.S)
    if not body:
        FAILS.append("找不到 BoostAlpha（悬停加深的实现）")
    else:
        if not re.search(r"if \(a == 0u\) return argb;", body.group(0)):
            FAILS.append("BoostAlpha 没有 alpha==0 的守卫（会把「悬停透明度 0」变成 20%）")
        if "255u" not in body.group(0):
            FAILS.append("BoostAlpha 没有封顶 100%")

    # 6. 两条路径都必须调用唯一实现，且不再保留旧顺序的内联表达式
    for fn in ("UpdateButtonNow", "ApplyColors"):
        fb = function_body(text, fn)
        if not fb:
            FAILS.append(f"找不到 {fn}")
            continue
        if "ComputePlateTargets(" not in fb:
            FAILS.append(f"{fn} 没有调用 ComputePlateTargets（两条路径必须共用优先级）")
        if re.search(r"at \? ext\.attentionBg\s*:\s*sel \?", fb):
            FAILS.append(f"{fn} 还保留旧顺序「选中 > 悬停」的内联表达式")

    if FAILS:
        for f in FAILS:
            print(f"[FAIL] {f}")
        print("RESULT: FAIL")
        return 1
    print("[PASS] 优先级：通知 > 悬停 > 选中 > 默认（唯一实现 ComputePlateTargets）")
    print("[PASS] 悬停在选中图标上时 alpha 加深 20 个百分点（封顶 100%）")
    print("[PASS] 悬停透明度为 0 时不凭空加深")
    print("[PASS] 图标边框同样悬停优先，悬停已选中时也 +20")
    print("[PASS] 事件路径与全量扫描共用同一套优先级")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
