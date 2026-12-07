"""锁住"自建背景层的盒模型必须整套抄系统那块"这条不变式。

背景（2026-12-07 反馈）：自建高亮层看起来比系统原生的"大一圈"。
原因是它只抄了 `CornerRadius` + `Margin`，然后把对齐**强制写成 Stretch**：
系统块如果是居中、或者尺寸由图标内容撑开，Stretch 就会撑满整个格子。

现在的要求：
1. 宽、高、最小/最大宽高、水平/垂直对齐、外边距、内边距、圆角，全部从系统块抄；
2. 代码里**不许再出现**把对齐硬编码成 Stretch 的写法（那正是"大一圈"的来源）；
3. 系统块不是 Stretch 时，要用它的**实测尺寸**兜底——我们这层没有子元素，
   Auto 会算成 0，背景会直接消失；
4. **边框厚度要折算成外边距**（2026-12-07 第二次验收）：系统的背景块
   `BorderThickness=1`，它的 Background 只画边框内侧，所以肉眼看到的块比布局盒
   小 2px；我们这层没有边框，背景铺满布局盒，就会"总是比系统大一圈"。
   像素实测同一按钮：系统 38px、我们 40px，四边各差 1px。这条必须锁死，
   否则改动一次排版就可能悄悄退回去；
5. **边框开 / 关时外层差 1px**（2026-12-07 第三次验收）：
   - 只画背景：外层缩进系统边框厚度，背景可见面积 = 38×38；
   - 边框 + 背景：外层回到系统布局盒 40×40，1px 边框画在外侧，背景仍 38×38。
   `ApplyPlateGeometry` 必须在 `baseMargin` 与 `baseMargin + systemStroke` 之间切换，
   不能一直缩进（边框+背景会变 38），也不能一直不缩（只背景会大一圈）。
6. 保留一条 `[Box]` 对照日志，方便验收时核对。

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
    "get_BorderThickness",
]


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

    # 边框厚度折算成外边距：背景只画边框内侧，不折算就会比系统大 2px
    if not re.search(r"m\.Left\s*\+=\s*bt\.Left", body):
        FAILS.append("没有把系统 BorderThickness 折算成外边距（背景会比系统大一圈）")

    # 边框开 / 关时外层差 1px：只背景 38，边框+背景 外 40 / 内 38
    for field in ("baseMargin", "systemStroke", "appliedBorderOn"):
        if field not in text:
            FAILS.append(f"IconPlate 缺少 {field}（无法在边框开关间切换布局盒）")
    geo = function_body(text, "ApplyPlateGeometry")
    if not geo:
        FAILS.append("找不到 ApplyPlateGeometry（边框开/关的布局盒切换）")
    else:
        if not re.search(r"if \(!borderOn\) \{", geo):
            FAILS.append("ApplyPlateGeometry 没有区分边框开/关")
        if not re.search(r"m\.Left\s*\+=\s*p\.systemStroke\.Left", geo):
            FAILS.append("只画背景时没有缩进系统边框厚度（背景会比系统大一圈）")
        if "put_Margin(m)" not in geo:
            FAILS.append("ApplyPlateGeometry 没有写回外边距")
        if not re.search(
            r"borderOn \? ABI::Windows::UI::Xaml::Thickness\{1, 1, 1, 1\}\s*"
            r": ABI::Windows::UI::Xaml::Thickness\{0, 0, 0, 0\}",
            geo,
        ):
            FAILS.append("ApplyPlateGeometry 没有按边框开关写 1px / 0px 边框厚度")
    update = function_body(text, "UpdatePlate")
    if "ApplyPlateGeometry(p, borderOn)" not in update:
        FAILS.append("UpdatePlate 没有调用 ApplyPlateGeometry（布局盒不会随边框开关变化）")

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
    print("[PASS] 边框厚度已折算成外边距（视觉面积与系统一致）")
    print("[PASS] 只背景 38×38；边框 + 背景 外 40×40 / 内 38×38")
    print("[PASS] 保留 [Box] 对照日志")
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
