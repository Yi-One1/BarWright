/*
 * 颜色契约测试（组 4）。
 *
 * 界面在 1.13.0 已经把底色从暖灰改成 Win11 中性灰，并提供粉/绿/蓝/紫四套自定义主题。
 * 但那几道阴影的底色仍写死成暖棕 (32, 29, 25)——深色档与彩色主题下会露出棕边，
 * 肉眼几乎看不出，放大截图就明显。这个测试要求所有阴影底色走变量。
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

describe("阴影走主题变量", () => {
  it("--shadow-rgb 定义在中性黑", () => {
    expect(ROOT["--shadow-rgb"]).toBe("0, 0, 0");
  });

  it("样式表里不再出现暖棕硬编码", () => {
    // 暖棕会穿透到粉 / 绿 / 蓝 / 紫主题，是最容易漏的残留。
    expect(CSS.includes("rgba(32, 29, 25")).toBe(false);
  });

  it("每个 box-shadow 的阴影色都引用 --shadow-rgb（描边式与 inset 除外）", () => {
    const offenders = RULES.flatMap((r) => {
      const shadow = r.decls["box-shadow"];
      if (shadow === undefined) {
        return [];
      }
      if (shadow.includes("inset")) {
        return [];
      }
      if (/rgba?\(\s*\d/.test(shadow)) {
        return [`${r.selector} → box-shadow: ${shadow}`];
      }
      return [];
    });
    expect(offenders, offenders.join("\n")).toEqual([]);
  });
});

describe("深色档把该换的颜色都换了", () => {
  const dark = RULES.find((r) => r.selector === '[data-theme="dark"]')?.decls ?? {};

  it("底色 / 卡片 / 三级文字 / 三级边框齐全", () => {
    for (const key of ["--bg", "--card", "--ink", "--ink-2", "--ink-3", "--line", "--line-strong"]) {
      expect(dark[key], key).toBeDefined();
    }
  });

  it("深色不用纯黑底，卡片比底色亮一档", () => {
    expect(dark["--bg"]).toBe("#202020");
    expect(dark["--card"]).toBe("#2b2b2b");
  });
});
