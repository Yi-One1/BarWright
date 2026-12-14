/*
 * 光标契约测试（2026-12-14）。
 *
 * 为什么值得锁：`body` 为了去掉网页那种文本选择手感写了 `cursor: default`，
 * 而 cursor 是**继承属性**——控件不显式要手型，就会一路继承成箭头，用户只能
 * 靠点一下才知道能不能点。这类漏写肉眼复核抓不住（要逐个悬停），测试能。
 *
 * 本项目是 WebView2 自绘，按 Web 惯例分：
 *   - 能点的控件 → 手型（pointer）；
 *   - 文本框 → I 形（text）；
 *   - 不能点 / 禁用 → 箭头（default）；
 *   - 窗口右上角的最小化 / 最大化 / 关闭属于「窗口外壳」→ 箭头，
 *     与 Windows 原生窗口一致（Barline 也是这么分的）。
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const CSS = readFileSync(fileURLToPath(new URL("../src/styles.css", import.meta.url)), "utf8");

interface Rule {
  selector: string;
  decls: Record<string, string>;
}

/** 极简 CSS 解析：只认「选择器 { 声明 }」，@media 这类块钻进去继续解析。 */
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

/**
 * 取某个选择器的 cursor。按逗号拆开选择器列表再比——`.btn:disabled` 那条规则
 * 把三种禁用态写在同一组里，整串比对会找不到。
 */
function cursor(selector: string): string | undefined {
  for (const rule of RULES) {
    const list = rule.selector.split(",").map((part) => part.trim());
    // 同一个选择器可能出现在「只设尺寸」和「只设光标」两条规则里（body 就是），
    // 所以要继续往后找，不能第一条没写 cursor 就收工。
    if (list.includes(selector) && rule.decls["cursor"] !== undefined) {
      return rule.decls["cursor"];
    }
  }
  return undefined;
}

/** 页内可点控件：全部手型。 */
const POINTER_SELECTORS = [
  ".update-btn",
  ".nav-item",
  ".settings-entry",
  ".switch",
  ".btn",
  ".toast-close",
  ".number-ctl input[type=\"range\"]",
  ".color-ctl",
  ".choice-ctl",
  ".theme-tile",
  ".accent-swatch",
  ".segmented-item",
];

/** 禁用态：给回箭头，别诱导用户点死控件。 */
const DISABLED_SELECTORS = [
  ".switch:disabled",
  ".btn:disabled",
  ".number-ctl input[type=\"range\"]:disabled",
  ".color-ctl:disabled",
  ".choice-ctl:disabled",
  ".theme-tile:disabled",
  ".accent-swatch:disabled",
  ".segmented-item:disabled",
];

describe("光标：能点的手型，不能点的箭头", () => {
  it("body 是箭头（桌面窗口不铺满手型）", () => {
    expect(cursor("body")).toBe("default");
  });

  it("页内可点控件都是手型", () => {
    const missing = POINTER_SELECTORS.filter((selector) => cursor(selector) !== "pointer");
    expect(missing, `这些控件漏了 cursor: pointer：\n${missing.join("\n")}`).toEqual([]);
  });

  it("窗口按钮保持箭头，与 Windows 原生一致", () => {
    expect(cursor(".win-btn")).toBe("default");
  });

  it("禁用态一律箭头", () => {
    const wrong = DISABLED_SELECTORS.filter((selector) => cursor(selector) !== "default");
    expect(wrong, `这些禁用态没有 cursor: default：\n${wrong.join("\n")}`).toEqual([]);
  });

  it("文本框用 I 形光标", () => {
    expect(cursor(".settings-search input")).toBe("text");
  });
});