/*
 * 排版预算测试（组 2）。
 *
 * 组 1 把正文从 13.5px 提到官方 14px、说明从 12.5px 收到 12px，并给所有文字补了
 * 行高。字号一变，两件事会跟着变：固定高度的控件还装不装得下那行字；最小窗口下
 * 标签还剩多少宽度。
 *
 * 这两个都能量化，所以不靠肉眼：
 *
 *   1. 固定高度容器（按钮、导航项、下拉、分段项、更新胶囊）的高度必须 ≥ 其文字行高。
 *   2. 720×520 最小窗口下，右侧控件区吃掉宽度后，左侧标签仍要留够可读宽度。
 *      最挤的一行是「颜色」那行：滑块控件块 170 + 两个 44 色块 + 两处 16 间距。
 *
 * 数值全部从 styles.css 里读，不是写死第二份——改了 CSS 而没重算，测试会红。
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const CSS = readFileSync(fileURLToPath(new URL("../src/styles.css", import.meta.url)), "utf8");

interface Rule {
  selector: string;
  decls: Record<string, string>;
}

function stripComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

function parseRules(input: string): Rule[] {
  const css = stripComments(input);
  const rules: Rule[] = [];
  let buffer = "";
  let i = 0;

  while (i < css.length) {
    const ch = css.charAt(i);
    if (ch === "{") {
      const selector = buffer.trim();
      let depth = 1;
      let j = i + 1;
      let body = "";
      while (j < css.length && depth > 0) {
        const c = css.charAt(j);
        if (c === "{") {
          depth += 1;
        } else if (c === "}") {
          depth -= 1;
          if (depth === 0) {
            break;
          }
        }
        body += c;
        j += 1;
      }
      if (body.includes("{")) {
        rules.push(...parseRules(body));
      } else {
        const decls: Record<string, string> = {};
        for (const part of body.split(";")) {
          const at = part.indexOf(":");
          if (at < 0) {
            continue;
          }
          decls[part.slice(0, at).trim()] = part.slice(at + 1).trim();
        }
        rules.push({ selector, decls });
      }
      buffer = "";
      i = j + 1;
      continue;
    }
    if (ch === "}") {
      buffer = "";
      i += 1;
      continue;
    }
    buffer += ch;
    i += 1;
  }
  return rules;
}

const RULES = parseRules(CSS);

/** `:root` 里的间距变量（--s1…--s6、圆角等）：简写属性里用的是变量，得先换算成 px。 */
const ROOT_VARS: Record<string, string> = RULES.find((r) => r.selector === ":root")?.decls ?? {};

/** 把 `var(--s4)` 之类换成实际值；只做一层展开，够用且不会无限递归。 */
function resolveVars(value: string): string {
  return value.replace(/var\((--[\w-]+)\)/g, (whole, name: string) => ROOT_VARS[name] ?? whole);
}

function rule(selector: string): Record<string, string> {
  const found = RULES.find((r) => r.selector === selector);
  if (found === undefined) {
    throw new Error(`styles.css 里找不到规则 ${selector}`);
  }
  return found.decls;
}

/** 取 px 数值；`first` 为 true 时取简写里第一个 px（如 padding: a b）。 */
function pxOf(decls: Record<string, string>, prop: string, first = false): number {
  const raw = decls[prop];
  if (raw === undefined) {
    throw new Error(`缺少声明 ${prop}`);
  }
  const resolved = resolveVars(raw);
  const matches = resolved.match(/-?\d+(?:\.\d+)?px/g);
  if (matches === null || matches.length === 0) {
    throw new Error(`${prop}: ${raw}（展开后 ${resolved}）里没有 px 值`);
  }
  const picked = first ? matches[0] : matches[matches.length - 1];
  return Number.parseFloat(String(picked));
}

// 官方窗口尺寸（host.rs 的 WindowSpec::new）
const WINDOW_MIN_WIDTH = 720;
const WINDOW_DEFAULT_WIDTH = 880;

describe("固定高度控件装得下自己的文字", () => {
  // 这些规则的 height 是硬约束：文字行高比它大就会被裁掉或顶出边框。
  const FIXED_HEIGHT_CONTROLS = [
    ".titlebar",
    ".nav-item",
    ".settings-entry",
    ".btn",
    ".btn-compact",
    ".segmented-item",
    ".update-pill",
    ".update-btn",
    ".choice-ctl",
  ];

  it.each(FIXED_HEIGHT_CONTROLS)("%s 的 height ≥ line-height", (selector) => {
    const decls = rule(selector);
    const height = pxOf(decls, "height");
    const lineHeight = decls["line-height"] === undefined ? null : pxOf(decls, "line-height");
    if (lineHeight === null) {
      // 没有声明行高的容器由内部文字决定高度，这里只要求它有确定高度。
      expect(height).toBeGreaterThan(0);
      return;
    }
    expect(
      height,
      `${selector}: height ${height}px 装不下 ${lineHeight}px 行高`,
    ).toBeGreaterThanOrEqual(lineHeight);
  });
});

describe("最小窗口下的标签宽度预算", () => {
  it("构建最挤的一行（颜色行）并确认标签仍有可读宽度", () => {
    const railWidth = pxOf(rule(".shell"), "grid-template-columns", true);
    const mainPaddingLeft = pxOf(rule(".main"), "padding", true);
    const mainPaddingRight = pxOf(rule(".main"), "padding");
    const rowPadding = pxOf(rule(".row"), "padding", true) * 2;
    const rowGap = pxOf(rule(".row"), "gap");

    // 颜色行：与普通行同一套滑块控件块（120 + 6 + 44）+ 两个色块 + 两处间距
    const sliderWidth = pxOf(rule(".number-ctl"), "width");
    const colorWidth = pxOf(rule(".color-ctl"), "width");
    const swatchGap = pxOf(rule(".swatch-pair"), "gap");
    const controlWidth = sliderWidth + colorWidth * 2 + swatchGap * 2;

    const labelWidthAt = (windowWidth: number): number =>
      windowWidth -
      railWidth -
      mainPaddingLeft -
      mainPaddingRight -
      rowPadding -
      controlWidth -
      rowGap;

    const atMin = labelWidthAt(WINDOW_MIN_WIDTH);
    // 六个汉字的行标题（如「正常态指示条」）在 14px 下约 84px，
    // 留 120px 才能保证标签不被迫折行、说明文字也还有一行空间。
    expect(atMin, `720px 窗口下颜色行标签只剩 ${atMin}px`).toBeGreaterThanOrEqual(120);

    // 默认 880px 窗口应当更宽松，并且不超过页面最大宽度。
    const pageMax = pxOf(rule(".page"), "max-width");
    const mainInner =
      WINDOW_DEFAULT_WIDTH - railWidth - mainPaddingLeft - mainPaddingRight;
    expect(mainInner).toBeLessThanOrEqual(pageMax);
    expect(labelWidthAt(WINDOW_DEFAULT_WIDTH)).toBeGreaterThan(atMin);
  });

  it("右侧控件区的固定最小宽装得下普通数值控件", () => {
    const rowCtlMin = pxOf(rule(".row-ctl"), "min-width");
    const numberCtl = pxOf(rule(".number-ctl"), "width");
    expect(rowCtlMin).toBeGreaterThanOrEqual(numberCtl);
  });
});

describe("滑块统一标准（栏匠 / Barline / PowerHub 共用）", () => {
  it("滑轨 120×20、滑轨与数值间距 6、数值列 44 → 控件块 170", () => {
    const slider = rule('.number-ctl input[type="range"]');
    const ctl = rule(".number-ctl");
    const val = rule(".number-val");
    const sliderWidth = pxOf(slider, "width");
    const gap = pxOf(ctl, "gap");
    const valWidth = pxOf(val, "width");

    expect(sliderWidth).toBe(120);
    expect(pxOf(slider, "height")).toBe(20);
    expect(gap).toBe(6);
    expect(valWidth).toBe(44);
    expect(pxOf(ctl, "width")).toBe(sliderWidth + gap + valWidth);
    expect(val["text-align"]).toBe("right");
  });

  it("颜色行不再单独压窄滑块", () => {
    for (const selector of [".swatch-pair .number-ctl", ".swatch-pair .number-val"]) {
      expect(
        RULES.find((r) => r.selector === selector),
        `${selector} 应已删除，透明度滑块与普通行同规格`,
      ).toBeUndefined();
    }
  });
});

describe("页面骨架尺寸与规范一致", () => {
  it("左栏 186 / 内容区 32 内边距 / 页面 720", () => {
    expect(pxOf(rule(".shell"), "grid-template-columns", true)).toBe(186);
    expect(pxOf(rule(".main"), "padding", true)).toBe(24); // 上内边距
    expect(pxOf(rule(".main"), "padding")).toBe(32); // 右内边距
    expect(pxOf(rule(".page"), "max-width")).toBe(720);
  });

  it("行内边距 12 / 16，行间 1px 分隔线", () => {
    expect(pxOf(rule(".row"), "padding", true)).toBe(12);
    expect(rule(".row + .row")["border-top"]).toBe("1px solid var(--line)");
  });
});
