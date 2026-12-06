"""锁住"图标背景四态的优先级与悬停加深"这条不变式。

背景（2026-12-07 第二次验收）：
1. 悬停在**已选中**的图标（当前窗口那个）上时，系统显示的是**悬停底色**，
   我们原来把"选中"排在"悬停"前面，于是悬停对它完全没反应。
2. 系统给"已选中图标"的悬停底色比"未选中图标"高 20 个百分点：
   实测 `0x80FFFFFF`（50%）与 `0xB3FFFFFF`（70%）。所以配置里只存基础值，
   这 20 由载荷在运行时补，封顶 100%。

要求（只看源码文本）：
1. 优先级必须是 `通知 > 悬停 > 选中 > 默认`，即 `at ?` 出现在 `hv ?` 之前，
   且 `hv ?` 出现在 `: sel ? ext.selectedBg` 之前；
2. 悬停且选中时要走 alpha 补偿（`BoostAlpha(..., kHoverOnSelectedBoostPct)`）；
3. 补偿比例必须是 20 个百分点；
4. alpha 为 0 时不许补偿（用户把悬停透明度调成 0 就是不要底色，
   不能因为图标恰好选中就冒出一层 20% 的块）；
5. 图标边框同样悬停优先（`hv ? ext.borderHover : sel ? ext.borderSelected`）。

用法：python tools/check_hover_priority.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "payload" / "ShadeBarTap.cpp"

FAILS: list[str] = []


def main() -> int:
    if not SRC.is_file():
        print(f"[FAIL] 找不到 {SRC}")
        return 1
    text = SRC.read_text(encoding="utf-8", errors="replace")

    # 1. 优先级：通知 > 悬停 > 选中 > 默认
    m = re.search(
        r"want = at \? ext\.attentionBg\s*"
        r": hv \? \(sel \? BoostAlpha\(cmd\.reserved\[4\], kHoverOnSelectedBoostPct\)\s*"
        r": cmd\.reserved\[4\]\)\s*"
        r": sel \? ext\.selectedBg\s*"
        r": ext\.defaultBg;",
        text,
    )
    if not m:
        # 给出更具体的诊断，便于定位被改回了哪种顺序
        if re.search(r"want = at \? ext\.attentionBg\s*: sel \?", text):
            FAILS.append("优先级仍把「选中」排在「悬停」前面（悬停在选中图标上不会变色）")
        else:
            FAILS.append("优先级表达式不是 通知 > 悬停 > 选中 > 默认 的形状")

    # 2/3. 补偿比例必须是 20 个百分点，且真的被调用
    if "kHoverOnSelectedBoostPct = 20" not in text:
        FAILS.append("悬停加深比例不是 20 个百分点")
    if "BoostAlpha(cmd.reserved[4], kHoverOnSelectedBoostPct)" not in text:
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

    # 5. 边框悬停优先
    if not re.search(
        r"strokeWant = !borderOn \? 0u\s*: hv \? ext\.borderHover\s*: sel \? ext\.borderSelected",
        text,
    ):
        FAILS.append("图标边框没有跟着悬停优先（悬停时应使用悬停边框色）")

    if FAILS:
        for f in FAILS:
            print(f"[FAIL] {f}")
        print("RESULT: FAIL")
        return 1
    print("[PASS] 优先级：通知 > 悬停 > 选中 > 默认")
    print("[PASS] 悬停在选中图标上时 alpha 加深 20 个百分点（封顶 100%）")
    print("[PASS] 悬停透明度为 0 时不凭空加深")
    print("[PASS] 图标边框同样悬停优先")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
