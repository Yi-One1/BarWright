"""锁住"图标背景四态的优先级与悬停加深"这条不变式。

背景（2026-12-07）：
1. 悬停在**已选中**的图标（当前窗口那个）上时，系统显示的是**悬停底色**，
   我们原来把"选中"排在"悬停"前面，于是悬停对它完全没反应。
2. 系统给"已选中图标"的悬停底色比"未选中图标"高 20 个百分点：
   实测 `0x80FFFFFF`（50%）与 `0xB3FFFFFF`（70%）。所以配置里只存基础值，
   这 20 由载荷在运行时补，封顶 100%。
3. 事件路径（update_button_now）和全量扫描（apply_colors）必须共用同一套优先级：
   2026-12-07 第二次验收就是两条路径各写了一份，事件路径还停在旧顺序，
   悬停已选中图标要等下一次全扫才变色，肉眼是"慢半拍"。

要求（只看源码文本）：
1. 有唯一的 `compute_plate_targets`，优先级为 `通知 > 悬停 > 选中 > 默认`；
2. 悬停且选中时走 alpha 补偿（`boost_alpha(..., HOVER_ON_SELECTED_BOOST_PCT)`）；
3. 补偿比例必须是 20 个百分点；
4. alpha 为 0 时不许补偿（用户把悬停透明度调成 0 就是不要底色，
   不能因为图标恰好选中就冒出一层 20% 的块）；
5. 图标边框同样悬停优先（`hv ? ext.border_hover : sel ? ext.border_selected`），
   且悬停命中已选中图标时边框 alpha 也 +20（用户确认）；
6. `update_button_now` 与 `apply_colors` 都必须调用 `compute_plate_targets`，
   且不再保留旧顺序的内联表达式。

用法：python tools/check_hover_priority.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATE_SRC = ROOT / "crates" / "shadebar-inject" / "src"
SRC = CRATE_SRC / "plates.rs"
OPS_SRC = CRATE_SRC / "ops.rs"

FAILS: list[str] = []


def function_body(text: str, name: str) -> str:
    """按大括号配对取一个函数体；找不到返回空串。"""
    m = re.search(r"\bfn\s+" + re.escape(name) + r"\b[^{]*\{", text)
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
    if not SRC.is_file() or not OPS_SRC.is_file():
        print(f"[FAIL] 找不到 {SRC} 或 {OPS_SRC}")
        return 1
    text = (
        SRC.read_text(encoding="utf-8", errors="replace")
        + "\n"
        + OPS_SRC.read_text(encoding="utf-8", errors="replace")
    )
    flat_all = re.sub(r"\s+", " ", text)

    # 1. 唯一的优先级实现：通知 > 悬停 > 选中 > 默认
    targets = function_body(text, "compute_plate_targets")
    if not targets:
        FAILS.append("找不到 compute_plate_targets（四态优先级的唯一实现）")
    else:
        flat = re.sub(r"\s+", " ", targets)
        want_bg = (
            "t.bg = if at { ext.attention_bg } else if hv { if sel { "
            "boost_alpha(hover_bg, HOVER_ON_SELECTED_BOOST_PCT) } else { hover_bg } } "
            "else if sel { ext.selected_bg } else { ext.default_bg };"
        )
        if want_bg not in flat:
            FAILS.append("compute_plate_targets 的优先级不是 通知 > 悬停 > 选中 > 默认 的形状")
        # 5. 边框悬停优先，且悬停已选中时同样 +20
        want_stroke = (
            "t.stroke = if hv { if sel { boost_alpha(ext.border_hover, "
            "HOVER_ON_SELECTED_BOOST_PCT) } else { ext.border_hover } } "
            "else if sel { ext.border_selected } else { 0 };"
        )
        if want_stroke not in flat:
            FAILS.append("图标边框没有跟着悬停优先，或悬停已选中时没有 +20")

    # 2/3. 补偿比例必须是 20 个百分点，且真的被调用
    if "HOVER_ON_SELECTED_BOOST_PCT: i32 = 20" not in flat_all:
        FAILS.append("悬停加深比例不是 20 个百分点")
    if "boost_alpha(hover_bg, HOVER_ON_SELECTED_BOOST_PCT)" not in text:
        FAILS.append("悬停且选中时没有走 alpha 补偿")

    # 4. alpha 为 0 不许补偿
    body = function_body(text, "boost_alpha")
    if not body:
        FAILS.append("找不到 boost_alpha（悬停加深的实现）")
    else:
        flat_body = re.sub(r"\s+", " ", body)
        if "if a == 0 { return argb; }" not in flat_body:
            FAILS.append("boost_alpha 没有 alpha==0 的守卫（会把「悬停透明度 0」变成 20%）")
        if "255" not in body:
            FAILS.append("boost_alpha 没有封顶 100%")

    # 6. 两条路径都必须调用唯一实现，且不再保留旧顺序的内联表达式
    for fn in ("update_button_now", "apply_colors"):
        fb = function_body(text, fn)
        if not fb:
            FAILS.append(f"找不到 {fn}")
            continue
        if "compute_plate_targets(" not in fb:
            FAILS.append(f"{fn} 没有调用 compute_plate_targets（两条路径必须共用优先级）")
        if re.search(r"if at \{\s*ext\.attention_bg\s*\}\s*else if sel\b", fb):
            FAILS.append(f"{fn} 还保留旧顺序「选中 > 悬停」的内联表达式")

    if FAILS:
        for f in FAILS:
            print(f"[FAIL] {f}")
        print("RESULT: FAIL")
        return 1
    print("[PASS] 优先级：通知 > 悬停 > 选中 > 默认（唯一实现 compute_plate_targets）")
    print("[PASS] 悬停在选中图标上时 alpha 加深 20 个百分点（封顶 100%）")
    print("[PASS] 悬停透明度为 0 时不凭空加深")
    print("[PASS] 图标边框同样悬停优先，悬停已选中时也 +20")
    print("[PASS] 事件路径与全量扫描共用同一套优先级")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
