/*
 * 几何契约测试。
 *
 * Windows 官方（learn.microsoft.com/windows/apps/design/signature-experiences/geometry）
 * 只有两级圆角：8px（顶层容器：窗口、Flyout、Dialog）与 4px（页内元素：按钮、输入框、
 * 列表背板、条状控件），由 ControlCornerRadius / OverlayCornerRadius 两个变量控制。
 *
 * 本项目有意偏离为 12 / 6，理由不是"看着更柔和"，而是按元素尺寸算出的比例：
 *   - 内容区宽 719px，12/719 = 1.7%，与微软 ContentDialog（约 500px 宽、8px、1.6%）
 *     同一比例；沿用官方的 8px 只有 1.1%，在这么大的面板上偏方硬。
 *   - 按钮 32px 高，6/32 = 18.8%，落在 WinUI 的 12.5% 与 macOS 的 21% 之间；
 *     用 8px 时 24px 高的分段选中块会到 33%，接近胶囊。
 * 这是登记过的例外，写在 PROJECT-DESIGN.md §3。改值要同时改这里，并且先改记录。
 *
 * 落地前这里混了 5 / 6 / 7 / 10 / 12 五个值——单看每一处都"更柔和"，
 * 合起来就成了第三套规范。这个测试把两级钉死，并顺带看住间距网格。
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const CSS = readFileSync(fileURLToPath(new URL("../src/styles.css", import.meta.url)), "utf8");

interface Rule {
  selector: string;
  decls: Record<string, string>;
}

function parseRules(input: string): Rule[] {
  const css = input.replace(/\/\*[\s\S]*?\*\//g, "");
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
const ROOT = RULES.find((r) => r.selector === ":root")?.decls ?? {};

function rule(selector: string): Record<string, string> {
  const found = RULES.find((r) => r.selector === selector);
  if (found === undefined) {
    throw new Error(`styles.css 里找不到规则 ${selector}`);
  }
  return found.decls;
}

/** 二级圆角 + 胶囊/圆/细条。字面量与走变量的写法等价——写死时只要值对就行。 */
const ALLOWED_RADIUS = new Set([
  "var(--radius-card)",
  "var(--radius-ctl)",
  "12px",
  "6px",
  "999px",
  "50%",
  "2px",
]);

/** 4px 只留给"比控件更小的内嵌小件"：
 *  18px / 26px 的图标、取色器内填充（外 6 内 4 才不出现角上的白月牙）、
 *  磁贴里模拟任务栏的小色块（缩略图内部的演示件，不是真控件）。
 *  除此之外出现 4px 就说明有元素在偷偷用第三档。 */
const SMALL_PART_SELECTORS = new Set([
  ".titlebar-logo",
  ".brand img",
  ".color-ctl::-webkit-color-swatch",
  ".theme-preview::after",
]);

describe("圆角只有两级（12 容器 / 6 控件）", () => {
  it("--radius-card = 12、--radius-ctl = 6（有意偏离官方的 8/4，见文件头）", () => {
    expect(ROOT["--radius-card"]).toBe("12px");
    expect(ROOT["--radius-ctl"]).toBe("6px");
  });

  it("不出现第三级圆角，4px 只能落在内嵌小件上", () => {
    const offenders = RULES.flatMap((r) => {
      const value = r.decls["border-radius"];
      if (value === undefined) {
        return [];
      }
      if (ALLOWED_RADIUS.has(value)) {
        return [];
      }
      if (value === "4px" && SMALL_PART_SELECTORS.has(r.selector)) {
        return [];
      }
      return [`${r.selector} → border-radius: ${value}`];
    });
    expect(offenders, offenders.join("\n")).toEqual([]);
  });

  it("卡片/对话框用容器档，控件用控件档", () => {
    for (const selector of [".card", ".modal", ".empty"]) {
      expect(rule(selector)["border-radius"], selector).toBe("var(--radius-card)");
    }
    for (const selector of [
      ".nav-item",
      ".settings-entry",
      ".settings-search",
      ".btn",
      ".choice-ctl",
      ".segmented",
      ".segmented-item",
      ".theme-tile",
      ".color-ctl",
      ".accent-swatch",
      ".about-notes",
    ]) {
      expect(rule(selector)["border-radius"], selector).toBe("var(--radius-ctl)");
    }
  });
});

describe("主题色块与取色器同尺寸", () => {
  it("色块 44×26、圆角走控件档（与 .color-ctl 一致）", () => {
    const swatch = rule(".accent-swatch");
    const color = rule(".color-ctl");
    expect(swatch["width"]).toBe("44px");
    expect(swatch["height"]).toBe("26px");
    expect(swatch["width"]).toBe(color["width"]);
    expect(swatch["height"]).toBe(color["height"]);
  });
});

describe("关于页三行左中右垂直居中", () => {
  it("键名、值与右侧按钮按行居中，链接行不再单独对齐自己", () => {
    expect(rule(".about-list")["align-items"]).toBe("center");
    expect(rule(".about-link")["align-self"]).toBeUndefined();
    expect(rule(".about-link")["align-items"]).toBe("center");
    expect(rule(".about-link")["justify-content"]).toBe("space-between");
  });
});

describe("间距回到 4 的网格", () => {
  // 允许的例外，都是"结构上必须"的微值：
  //   1px —— 卡片边框补偿（组标题左对齐要靠它）
  //   2px —— 分段控件的凹槽内缩、内嵌色块的内圆角
  //   6px —— 滑块滑轨与右侧数值的间距（三项目统一滑块标准，2026-12-16 用户裁定）
  //  10px —— 分段按钮的水平内边距（进 Tab 的胶囊按钮，10 比 12 更贴字）
  const ALLOWED_PX = new Set([0, 1, 2, 6, 10]);
  const SPACING_PROPS = ["padding", "gap", "row-gap", "column-gap", "margin"];

  it("padding / gap / margin 只用 4 的倍数", () => {
    const offenders: string[] = [];
    for (const r of RULES) {
      for (const prop of SPACING_PROPS) {
        const value = r.decls[prop];
        if (value === undefined) {
          continue;
        }
        for (const match of value.matchAll(/(-?\d+(?:\.\d+)?)px/g)) {
          const n = Number(match[1]);
          if (n % 4 !== 0 && !ALLOWED_PX.has(n)) {
            offenders.push(`${r.selector} → ${prop}: ${value}`);
          }
        }
      }
    }
    expect(offenders, offenders.join("\n")).toEqual([]);
  });

  it("组与组之间 12px（官方「内容区之间 12」）", () => {
    expect(rule(".group + .group")["margin-top"]).toBe("var(--s3)");
    expect(ROOT["--s3"]).toBe("12px");
  });
});
