/*
 * 字体梯度契约测试（组 1）。
 *
 * 锁住的东西只有一件：`styles.css` 里的字号、字重、行高必须落在 Windows 官方
 * 类型梯度上。官方的梯度是 12 / 14 / 18 / 20 / 28 / 40 / 68，下限 12px Regular、
 * 14px Semibold；字重只有 Regular 400 与 Semibold 600。
 *
 * 为什么值得用测试锁：13.5 / 12.5 / 11.5 这种"半档"看着只是差半个像素，但它们
 * 不在字体的设计网格上——中英混排的行高、字面大小都会比预期偏一格，而且 500 / 650
 * 这类字重会被字体就近吸附，不同 DPI 下吸附结果可能不同（"设计稿好好的、真机上
 * 字重不对"）。靠人眼复查抓不住，靠测试能。
 *
 * 官方出处：learn.microsoft.com/windows/apps/design/style/typography
 * 核对日期：2026-12-12
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const CSS_PATH = fileURLToPath(new URL("../src/styles.css", import.meta.url));
const CSS = readFileSync(CSS_PATH, "utf8");

/** 官方字号梯度（px）。40 / 68 目前没用到，留着防以后加。 */
const OFFICIAL_SIZES = [12, 14, 18, 20, 28, 40, 68] as const;

/** 字号 → 行高的官方配对（px）。 */
const LINE_HEIGHT_PAIRS: Record<number, number> = {
  12: 16,
  14: 20,
  18: 24,
  20: 28,
  28: 36,
  40: 52,
  68: 92,
};

/** 允许用无单位行高（比值）的选择器——只有长文阅读面板。 */
const RATIO_LINE_HEIGHT_ALLOWED = new Set([".about-notes-body"]);

interface Rule {
  selector: string;
  decls: Record<string, string>;
}

function stripComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

/** 极简 CSS 解析：只认「选择器 { 声明 }」，遇到 @media 这类块就钻进里面继续解析。 */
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

/** 取某个选择器（可含伪类后缀）的第一条规则的声明；找不到返回 undefined。 */
function ruleOf(selector: string): Record<string, string> | undefined {
  return RULES.find((r) => r.selector === selector)?.decls;
}

function px(value: string | undefined): number | null {
  if (value === undefined) {
    return null;
  }
  const match = /^(-?\d+(?:\.\d+)?)px$/.exec(value.trim());
  return match === null ? null : Number(match[1]);
}

describe("字体梯度", () => {
  it("字号只允许官方梯度内的值", () => {
    const offenders = RULES.flatMap((rule) => {
      const size = rule.decls["font-size"];
      if (size === undefined) {
        return [];
      }
      const value = px(size);
      if (value === null || !OFFICIAL_SIZES.includes(value as never)) {
        return [`${rule.selector} → font-size: ${size}`];
      }
      return [];
    });

    expect(offenders, `以下字号不在官方梯度 ${OFFICIAL_SIZES.join("/")} 内：\n${offenders.join("\n")}`).toEqual([]);
  });

  it("不出现小于 12px 的文字（官方字号下限）", () => {
    const offenders = RULES.filter((rule) => {
      const value = px(rule.decls["font-size"]);
      return value !== null && value < 12;
    }).map((rule) => `${rule.selector} → ${rule.decls["font-size"]}`);

    expect(offenders).toEqual([]);
  });

  it("字重只用 400 / 600", () => {
    const offenders = RULES.flatMap((rule) => {
      const weight = rule.decls["font-weight"];
      if (weight === undefined) {
        return [];
      }
      return weight === "400" || weight === "600" ? [] : [`${rule.selector} → font-weight: ${weight}`];
    });

    expect(offenders, `官方只有 Regular 400 / Semibold 600：\n${offenders.join("\n")}`).toEqual([]);
  });

  it("每个设了字号的规则都有配套行高，且与官方配对一致", () => {
    const offenders: string[] = [];
    for (const rule of RULES) {
      const size = px(rule.decls["font-size"]);
      if (size === null) {
        continue;
      }
      const lineHeightRaw = rule.decls["line-height"];
      if (lineHeightRaw === undefined) {
        offenders.push(`${rule.selector} → ${size}px 没有声明 line-height`);
        continue;
      }
      const lineHeight = px(lineHeightRaw);
      if (lineHeight === null) {
        if (!RATIO_LINE_HEIGHT_ALLOWED.has(rule.selector)) {
          offenders.push(`${rule.selector} → line-height: ${lineHeightRaw} 不是 px，且不在白名单`);
        }
        continue;
      }
      if (lineHeight !== LINE_HEIGHT_PAIRS[size]) {
        offenders.push(
          `${rule.selector} → ${size}px 应配 ${LINE_HEIGHT_PAIRS[size]}px 行高，实际 ${lineHeight}px`,
        );
      }
    }

    expect(offenders, offenders.join("\n")).toEqual([]);
  });

  it("字体族按光学尺寸分三档，且不出现裸名", () => {
    // Windows 11 把 Segoe UI Variable 暴露成三个**静态族名**；裸名
    // `"Segoe UI Variable"` 在浏览器里解析不到（实测与不存在的字体名同宽、
    // 完全跟随 serif / Arial 回退）。所以三档变量各自必须以带后缀的族名开头。
    const root = ruleOf(":root");
    expect(root?.["--font-text"], "正文族").toMatch(/^"Segoe UI Variable Text"/);
    expect(root?.["--font-small"], "小字族").toMatch(/^"Segoe UI Variable Small"/);
    expect(root?.["--font-display"], "标题族").toMatch(/^"Segoe UI Variable Display"/);

    for (const key of ["--font-text", "--font-small", "--font-display"]) {
      // 裸名 = 白写，且会让后来人以为光学尺寸靠写这一个名字就能生效。
      expect(root?.[key], key).not.toMatch(/^"Segoe UI Variable"/);
    }

    expect(ruleOf("body")?.["font-family"]).toBe("var(--font-text)");
    expect(ruleOf(".page-title")?.["font-family"]).toBe("var(--font-display)");
    expect(ruleOf(".mono")?.["font-family"]).toMatch(/^"Cascadia Mono"/);

    // 系统自带的这版没有可用的 opsz 轴：font-optical-sizing 实测零变化，别留着装样子。
    expect(CSS).not.toMatch(/font-optical-sizing\s*:/);
  });

  it("所有 12px 的 UI 文字都走 Small 档", () => {
    // 按官方类型梯度，12/16 就是 Small 档。漏挂的会退回 body 的 Text，
    // 在小字号上字腔偏紧——这正是这次要治的问题，所以逐条钉住。
    const missing = RULES.filter((rule) => {
      if (px(rule.decls["font-size"]) !== 12) {
        return false;
      }
      if (rule.selector === ".mono") {
        return false; // 等宽有自己的族
      }
      return rule.decls["font-family"] !== "var(--font-small)";
    }).map((rule) => rule.selector);
    expect(missing, missing.join("\n")).toEqual([]);
  });

  it("关键位置的字号钉死在官方档位", () => {
    // 这六处是界面的骨架：正文、页标题、组标题、行标签、行说明、对话框标题。
    expect(px(ruleOf("body")?.["font-size"]), "正文").toBe(14);
    expect(px(ruleOf(".page-title")?.["font-size"]), "页标题").toBe(20);
    expect(px(ruleOf(".group-title")?.["font-size"]), "组标题").toBe(14);
    expect(px(ruleOf(".row-label")?.["font-size"]), "行标签").toBe(14);
    expect(px(ruleOf(".row-hint")?.["font-size"]), "行说明").toBe(12);
    expect(px(ruleOf(".modal-title")?.["font-size"]), "对话框标题").toBe(18);
  });
});

describe("数值读数走文字档，不走等宽字体", () => {
  it("滑轨右侧读数：Small 档 12/16 + tabular-nums", () => {
    const val = ruleOf(".number-val") ?? {};
    expect(val["font-family"], "族名").toBe("var(--font-small)");
    expect(px(val["font-size"]), "字号").toBe(12);
    expect(px(val["line-height"]), "行高").toBe(16);
    expect(val["font-variant-numeric"], "等宽数字").toBe("tabular-nums");
  });

  it("等宽字体只给机器字符串：.mono 带中文回退，含中文路径不掉进宋体", () => {
    const mono = ruleOf(".mono")?.["font-family"] ?? "";
    expect(mono).toMatch(/^"Cascadia Mono"/);
    expect(mono).toContain('"Microsoft YaHei UI"');
  });
});
