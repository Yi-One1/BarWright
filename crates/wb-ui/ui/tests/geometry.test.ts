/*
 * 几何契约测试（组 3）。
 *
 * Windows 官方只有两级圆角：8px（顶层容器：窗口、Flyout、Dialog、卡片）与 4px
 * （页内元素：按钮、输入框、列表项、条状控件）。出处：
 * learn.microsoft.com/windows/apps/design/signature-experiences/geometry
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

/** 官方只认 8 / 4；圆与胶囊（999 / 50%）和小细节（2px）另行放行。
 *  字面量 4px / 8px 与走变量的写法等价——写死时只要值对就行。 */
const OFFICIAL_RADIUS = ["var(--radius-card)", "var(--radius-ctl)", "8px", "4px"];
const ALLOWED_LITERAL_RADIUS = new Set(["999px", "50%", "2px"]);

describe("圆角只有官方两级", () => {
  it("--radius-card = 8、--radius-ctl = 4", () => {
    expect(ROOT["--radius-card"]).toBe("8px");
    expect(ROOT["--radius-ctl"]).toBe("4px");
  });

  it("不存在第三级圆角（5/6/7/10/12 全部禁止）", () => {
    const offenders = RULES.flatMap((r) => {
      const value = r.decls["border-radius"];
      if (value === undefined) {
        return [];
      }
      if (OFFICIAL_RADIUS.includes(value) || ALLOWED_LITERAL_RADIUS.has(value)) {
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

describe("间距回到 4 的网格", () => {
  // 允许的例外，都是"结构上必须"的微值：
  //   1px —— 卡片边框补偿（组标题左对齐要靠它）
  //   2px —— 分段控件的凹槽内缩、内嵌色块的内圆角
  //  10px —— 分段按钮的水平内边距（进 Tab 的胶囊按钮，10 比 12 更贴字）
  const ALLOWED_PX = new Set([0, 1, 2, 10]);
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
