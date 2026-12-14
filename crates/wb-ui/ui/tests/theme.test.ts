/*
 * 外观-主题观感契约（2026-12-14）。
 *
 * 用户要求「设置 → 外观 → 主题」按自有项目 Barline（MIT）的观感改，但只对齐
 * **颜色与悬停**：本项目「标签在上、磁贴在下」的行结构、说明文字与「浅色模式 /
 * 深色模式」文案都保留，不照搬 Barline 的卡片结构。
 *
 * 锁住三件事：
 *   1. 磁贴底色走 `--ctl`（浅 #ffffff / 深 #323232），不是卡片色——深色下磁贴
 *      要比卡片亮一档，才像"放在卡片上的控件"；
 *   2. 磁贴悬停是 4.5% 叠加色（`--hover`），不是实心按钮灰；
 *   3. 主题色块的描边走 1px 内阴影（选中时再加 2px outline 不会改尺寸），
 *      悬停放大 6%，禁用降到 35% 且不放大。
 */
import { describe, expect, it } from "vitest";

import { declOf, parseRules, readStyles } from "./css";

const RULES = parseRules(readStyles());

const decl = (selector: string, property: string): string | undefined =>
  declOf(RULES, selector, property);

describe("主题磁贴：底色与悬停跟 Barline 对齐", () => {
  it("磁贴底色走 --ctl：浅色 #ffffff、深色 #323232", () => {
    expect(decl(".theme-tile", "background")).toBe("var(--ctl)");
    expect(decl(":root", "--ctl")).toBe("#ffffff");
    expect(decl('[data-theme="dark"]', "--ctl")).toBe("#323232");
  });

  it("悬停用 4.5% 叠加色 + 加深描边，不换成实心按钮灰", () => {
    const hover = ".theme-tile:hover:not(:disabled)";
    expect(decl(hover, "background")).toBe("var(--hover)");
    expect(decl(hover, "border-color")).toBe("var(--line-strong)");
  });
});

describe("主题色块：描边与悬停放大", () => {
  it("描边走 1px 内阴影，不用 border（选中态才不会把尺寸顶开）", () => {
    expect(decl(".accent-swatch", "border")).toBe("0");
    expect(decl(".accent-swatch", "box-shadow")).toContain("inset 0 0 0 1px");
    expect(decl(".accent-swatch", "box-shadow")).toContain("12%");
  });

  it("悬停放大 1.06，与 Barline 同款", () => {
    expect(decl(".accent-swatch", "transition")).toBe("transform 0.12s ease");
    expect(decl(".accent-swatch:hover:not(:disabled)", "transform")).toBe("scale(1.06)");
  });

  it("禁用态淡到 35%，且不给放大反馈", () => {
    expect(decl(".accent-swatch:disabled", "opacity")).toBe("0.35");
    expect(decl(".accent-swatch:disabled", "cursor")).toBe("default");
  });
});

describe("颜色自适应的取色按钮：同一套悬停放大", () => {
  it("暗底 / 亮底取色器悬停也放大 1.06", () => {
    expect(decl(".color-ctl", "transition")).toBe("transform 0.12s ease");
    expect(decl(".color-ctl:hover:not(:disabled)", "transform")).toBe("scale(1.06)");
  });

  it("禁用时不放大（hover 选择器已排除 :disabled）", () => {
    expect(decl(".color-ctl:disabled", "cursor")).toBe("default");
  });
});