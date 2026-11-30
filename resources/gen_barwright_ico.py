#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""生成栏匠 BarWright 的应用图标。

设计（用户 2026-12-01 定稿方向）：
    白色圆角底板，上面三张圆角正方形卡片沿左上→右下堆叠；
    左侧卡片在下层，右侧卡片在上层。整幅图案先铺一条自左上到右下的
    顺滑彩虹渐变，三张卡只是从这条渐变里截取各自的区域，
    卡片之外的留白为白色。因此卡与卡之间的颜色天然连续。

依赖 Pillow（本机已装）。输出：
    resources/barwright.ico          16/20/24/32/40/48/64/128/256 PNG 压缩 ICO
    resources/barwright-icon.png     1024×1024 主图
    scratch/icon-design/final-preview.png  各尺寸在浅底/深底上的实拍预览

小尺寸单独处理：卡片间距加大、去掉描边与阴影、卡内改纯色，
保证 16/24px 仍能看出"三张不同颜色的卡斜向叠放"。
换配色只需改 CARD_STOPS，三组颜色分别对应左、中、右三张卡。

用法：python resources/gen_barwright_ico.py
"""

from __future__ import annotations

import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

# ---- 配色：整幅图案是一条自左上到右下的顺滑彩虹，三张卡各自截取一段 ----
# 用户选定方向：紫 → 红（左上紫、右下红）。
RAINBOW_STOPS = (
    "#AF52DE",  # 紫
    "#007AFF",  # 蓝
    "#00C7BE",  # 青
    "#34C759",  # 绿
    "#FFCC00",  # 黄
    "#FF9500",  # 橙
    "#FF3B30",  # 红
)

PLATE_INSET = 0.055      # 白底板四周留白（占边长）
PLATE_RADIUS = 0.22      # 底板圆角
CARD_SIDE = 0.44         # 单张卡边长
CARD_STEP = 0.125        # 相邻卡的位移
CARD_RADIUS = 0.225      # 卡片圆角
BORDER_RATIO = 50 / 1024  # 描边宽度：用户选定 1024 尺度下 50px
BORDER_COLOR = (255, 255, 255, 235)


def geometry(size: int) -> tuple[float, float, float, float]:
    """按目标尺寸返回 (底板留白, 卡边长, 卡位移, 卡圆角) 比例。

    小尺寸减少留白、加大卡片与间距，抵消像素不够带来的糊。
    """
    if size <= 32:
        return 0.02, 0.46, 0.23, 0.20
    if size <= 64:
        return 0.045, 0.48, 0.16, 0.215
    return PLATE_INSET, CARD_SIDE, CARD_STEP, CARD_RADIUS


def hex_rgb(s: str) -> tuple[int, int, int]:
    s = s.lstrip("#")
    return tuple(int(s[i : i + 2], 16) for i in (0, 2, 4))


def diagonal_gradient(side: int, stops) -> Image.Image:
    """沿左上→右下方向铺满整块区域的多段渐变。

    做法：竖向渐变带旋转 45°，色带长度取区域对角线长，
    保证 stops 的首尾正好落在区域的左上角与右下角。
    """
    length = max(2, round(side * 2**0.5 * 1.02))
    strip = Image.new("RGBA", (1, length))
    px = strip.load()
    segs = len(stops) - 1
    for y in range(length):
        t = (y / max(1, length - 1)) * segs
        i = min(int(t), segs - 1)
        f = t - i
        px[0, y] = tuple(round(stops[i][k] + (stops[i + 1][k] - stops[i][k]) * f) for k in range(4))
    band = strip.resize((length, length), Image.NEAREST).rotate(45, resample=Image.BICUBIC, expand=False)
    off = (length - side) // 2
    return band.crop((off, off, off + side, off + side))


def render(
    size: int,
    stops=RAINBOW_STOPS,
    border_ratio: float | None = None,
    border_color=BORDER_COLOR,
) -> Image.Image:
    """按目标尺寸渲染一张完整图标（含白底板），返回 RGBA 图。"""
    ss = 4 if size <= 256 else 2
    s = size * ss
    tiny = size <= 32
    detailed = size >= 48

    canvas = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    inset_ratio, side_ratio, step_ratio, radius_ratio = geometry(size)
    inset = round(s * inset_ratio)
    plate_side = s - inset * 2
    plate_radius = round(plate_side * PLATE_RADIUS)

    # 底板外阴影：小尺寸不画，避免边缘发灰
    if size >= 64:
        shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        ImageDraw.Draw(shadow).rounded_rectangle(
            (inset, inset + round(s * 0.012), inset + plate_side, inset + plate_side + round(s * 0.012)),
            radius=plate_radius,
            fill=(0, 0, 0, 34),
        )
        canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(s * 0.018)))

    ImageDraw.Draw(canvas).rounded_rectangle(
        (inset, inset, inset + plate_side, inset + plate_side),
        radius=plate_radius,
        fill=(255, 255, 255, 255),
    )

    side = round(s * side_ratio)
    step = round(s * step_ratio)
    radius = round(side * radius_ratio)
    span = side + step * 2
    x0 = (s - span) // 2
    y0 = (s - span) // 2
    positions = [(x0 + i * step, y0 + i * step) for i in range(3)]

    # 卡片投影：>=64 才画；偏移与不透明度都比上一版重，强化层次
    if size >= 64:
        shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        sd = ImageDraw.Draw(shadow)
        for i, (x, y) in enumerate(positions):
            off = round(s * 0.016) + i
            sd.rounded_rectangle(
                (x, y + off, x + side, y + side + off),
                radius=radius,
                fill=(0, 0, 0, 125),
            )
        canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(s * 0.018)))

    border = border_color
    if border_ratio is None:
        border_ratio = BORDER_RATIO
    border_w = max(2, round(s * border_ratio))

    # 一条覆盖整个卡片组的彩虹，三张卡只是从里面裁出各自区域
    rainbow = diagonal_gradient(span, [hex_rgb(c) + (255,) for c in stops])
    for i, (x, y) in enumerate(positions):
        if not detailed:
            color = rainbow.getpixel((i * step + side // 2, i * step + side // 2))
            fill = Image.new("RGBA", (side, side), color)
            bw = max(2, ss)  # 小尺寸也保留 1 物理像素白边，卡片之间不粘连
        else:
            fill = rainbow.crop((i * step, i * step, i * step + side, i * step + side))
            bw = border_w

        mask = Image.new("L", (side, side), 0)
        ImageDraw.Draw(mask).rounded_rectangle((0, 0, side - 1, side - 1), radius=radius, fill=255)
        canvas.paste(fill, (x, y), mask)

        if bw:
            ImageDraw.Draw(canvas).rounded_rectangle(
                (x, y, x + side, y + side), radius=radius, outline=border, width=bw
            )

    return canvas.resize((size, size), Image.LANCZOS)


def png_bytes(image: Image.Image) -> bytes:
    buf = io.BytesIO()
    image.save(buf, format="PNG")
    return buf.getvalue()


def write_ico(path: Path, stops=RAINBOW_STOPS, sizes=(16, 20, 24, 32, 40, 48, 64, 128, 256)) -> None:
    blobs = [(n, png_bytes(render(n, stops))) for n in sizes]
    out = bytearray(struct.pack("<HHH", 0, 1, len(blobs)))
    offset = 6 + 16 * len(blobs)
    for n, blob in blobs:
        out.extend(
            struct.pack(
                "<BBBBHHII",
                0 if n >= 256 else n,
                0 if n >= 256 else n,
                0,
                0,
                1,
                32,
                len(blob),
                offset,
            )
        )
        offset += len(blob)
    for _, blob in blobs:
        out.extend(blob)
    path.write_bytes(bytes(out))


def write_preview(path: Path, stops=RAINBOW_STOPS) -> None:
    """各尺寸在浅底/深底上的 1:1 预览，右侧放大版便于看细节。"""
    sizes = [256, 128, 64, 48, 32, 24, 16]
    cell = 300
    width = cell * len(sizes)
    height = 340 * 2
    board = Image.new("RGBA", (width, height), (0xF2, 0xF4, 0xF7, 255))
    board.paste(Image.new("RGBA", (width, 340), (0x18, 0x1C, 0x22, 255)), (0, 340))

    font_path = r"C:\Windows\Fonts\msyh.ttc"
    font = ImageFont.truetype(font_path, 14)
    for row in range(2):
        for col, n in enumerate(sizes):
            icon = render(n, stops)
            ox = col * cell + (cell - n) // 2
            oy = row * 340 + (340 - n) // 2 - 12
            board.alpha_composite(icon, (ox, oy))
            ImageDraw.Draw(board).text(
                (col * cell + 12, row * 340 + 314),
                f"{n}px",
                font=font,
                fill=(0x55, 0x5D, 0x68, 255) if row == 0 else (0xC8, 0xCE, 0xD6, 255),
            )
    board.convert("RGB").save(path)


def build_compare(path: Path) -> None:
    """两种彩虹方向 × 浅底/深底 的对比图。"""
    variants = [
        ("A  红 → 紫", tuple(reversed(RAINBOW_STOPS))),
        ("B  紫 → 红", RAINBOW_STOPS),
    ]
    rows = [
        ((0xF2, 0xF4, 0xF7, 255), (0x2A, 0x2F, 0x36, 255)),
        ((0x18, 0x1C, 0x22, 255), (0xE8, 0xEC, 0xF2, 255)),
    ]
    cw, ch = 780, 380
    board = Image.new("RGBA", (cw * 2, ch * 2), (255, 255, 255, 255))
    title_font = ImageFont.truetype(r"C:\Windows\Fonts\msyhbd.ttc", 18)
    small_font = ImageFont.truetype(r"C:\Windows\Fonts\msyh.ttc", 11)

    for r, (bg, fg) in enumerate(rows):
        for c, (title, stops) in enumerate(variants):
            x0, y0 = c * cw, r * ch
            ImageDraw.Draw(board).rectangle((x0, y0, x0 + cw - 1, y0 + ch - 1), fill=bg)
            big = render(300, stops)
            board.alpha_composite(big, (x0 + 24, y0 + 46))
            sx, sy = x0 + 360, y0 + 88
            for s in (128, 64, 48, 32, 24, 16):
                board.alpha_composite(render(s, stops), (sx, sy))
                ImageDraw.Draw(board).text((sx, sy + s + 4), f"{s}", font=small_font, fill=fg)
                sx += s + 16
            ImageDraw.Draw(board).text((x0 + 24, y0 + 14), title, font=title_font, fill=fg)

    board.convert("RGB").save(path)


def build_border_compare(path: Path) -> None:
    """同一宽度下白边 / 灰边并排，1024 尺度 10–50px。"""
    widths = [10, 15, 20, 25, 30, 35, 40, 45, 50]
    white = (255, 255, 255, 235)
    gray = (0x8A, 0x92, 0x9C, 235)
    cell_w, cell_h = 450, 470
    icon_area = 195
    board = Image.new("RGBA", (cell_w * 3, cell_h * 3), (0xEE, 0xF1, 0xF5, 255))
    title_font = ImageFont.truetype(r"C:\Windows\Fonts\msyhbd.ttc", 16)
    tag_font = ImageFont.truetype(r"C:\Windows\Fonts\msyh.ttc", 13)

    for idx, width in enumerate(widths):
        c, r = idx % 3, idx // 3
        x0, y0 = c * cell_w, r * cell_h
        d = ImageDraw.Draw(board)
        d.text((x0 + 16, y0 + 10), f"{width}px", font=title_font, fill=(0x1E, 0x23, 0x2A, 255))
        for k, (label, color) in enumerate((("白边", white), ("灰边", gray))):
            ix = x0 + 14 + k * (icon_area + 26)
            board.alpha_composite(
                render(icon_area, border_ratio=width / 1024, border_color=color),
                (ix, y0 + 48),
            )
            d.text((ix, y0 + 48 + icon_area + 6), label, font=tag_font, fill=(0x55, 0x5D, 0x68, 255))

    board.convert("RGB").save(path)


def main() -> None:
    root = Path(__file__).resolve().parent.parent
    ico = root / "resources" / "barwright.ico"
    big = root / "resources" / "barwright-icon.png"
    preview = root / "scratch" / "icon-design" / "final-preview.png"
    compare = root / "scratch" / "icon-design" / "compare-directions.png"
    border_cmp = root / "scratch" / "icon-design" / "border-widths.png"

    write_ico(ico)
    render(1024).save(big)
    write_preview(preview)
    build_compare(compare)
    build_border_compare(border_cmp)
    for p in (ico, big, preview, compare, border_cmp):
        print(f"wrote {p} ({p.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
