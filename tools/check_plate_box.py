"""锁住"自建背景层的盒模型必须整套抄系统那块"这条不变式。

背景（2026-12-07 反馈）：自建高亮层看起来比系统原生的"大一圈"。
原因是它只抄了 `CornerRadius` + `Margin`，然后把对齐**强制写成 Stretch**：
系统块如果是居中、或者尺寸由图标内容撑开，Stretch 就会撑满整个格子。

现在的要求：
1. 宽、高、最小/最大宽高、水平/垂直对齐、外边距、内边距、圆角，全部从系统块抄；
2. 代码里**不许再出现**把对齐硬编码成 Stretch 的写法（那正是"大一圈"的来源）；
3. 系统块不是 Stretch 时，要用它的**实测尺寸**兜底——我们这层没有子元素，
   Auto 会算成 0，背景会直接消失；
4. 保留一条 `[Box]` 对照日志，方便验收时核对。

只看源码文本。用法：python tools/check_plate_box.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "payload" / "ShadeBarTap.cpp"

FAILS: list[str] = []
REQUIRED_GETTERS = [
    "get_Width",
    "get_Height",
    "get_MinWidth",
    "get_MinHeight",
    "get_MaxWidth",
    "get_MaxHeight",
    "get_HorizontalAlignment",
    "get_VerticalAlignment",
    "get_Margin",
    "get_Padding",
    "get_CornerRadius",
]


def main() -> int:
    if not SRC.is_file():
        print(f"[FAIL] 找不到 {SRC}")
        return 1
    text = SRC.read_text(encoding="utf-8", errors="replace")

    m = re.search(r"static void CopyBoxModel\((.*?)\n\}", text, re.S)
    if not m:
        print("[FAIL] 没有 CopyBoxModel（盒模型没有被整套复制）")
        print("RESULT: FAIL")
        return 1
    body = m.group(0)

    for g in REQUIRED_GETTERS:
        if g not in body:
            FAILS.append(f"CopyBoxModel 没有复制 {g[4:]}")

    # 不许再把对齐硬编码成 Stretch
    hard = re.findall(
        r"put_(?:Horizontal|Vertical)Alignment\(\s*ABI::Windows::UI::Xaml::"
        r"(?:Horizontal|Vertical)Alignment_Stretch\s*\)",
        text,
    )
    if hard:
        FAILS.append(f"仍有 {len(hard)} 处把对齐硬编码成 Stretch（会造成背景比系统大一圈）")

    # 实测尺寸兜底
    if "get_ActualWidth" not in body or "get_ActualHeight" not in body:
        FAILS.append("缺少实测尺寸兜底（对齐不是 Stretch 时 Auto 会让背景变成 0 尺寸）")
    if "put_Width(actualW)" not in body or "put_Height(actualH)" not in body:
        FAILS.append("实测尺寸读到了但没有写回去")

    # 对照日志
    if 'L"[Box]' not in text:
        FAILS.append("缺少 [Box] 对照日志")

    if FAILS:
        for f in FAILS:
            print(f"[FAIL] {f}")
        print("RESULT: FAIL")
        return 1
    print("[PASS] 宽/高/最小/最大/对齐/内外边距/圆角 全部从系统块复制")
    print("[PASS] 没有硬编码 Stretch 对齐")
    print("[PASS] 非 Stretch 时用系统实测尺寸兜底")
    print("[PASS] 保留 [Box] 对照日志")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
