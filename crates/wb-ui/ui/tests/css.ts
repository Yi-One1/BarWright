/*
 * 契约测试共用的小工具：读 `src/styles.css` 并解析成「选择器 → 声明」。
 *
 * 只做文本解析，不跑浏览器/组件——现有四份契约测试也是这个路子。
 * 抽出来是为了新的两份测试（光标、主题观感）不必各抄一遍解析器。
 */
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export interface Rule {
  selector: string;
  decls: Record<string, string>;
}

export const STYLES_PATH = fileURLToPath(new URL("../src/styles.css", import.meta.url));

export function readStyles(): string {
  return readFileSync(STYLES_PATH, "utf8");
}

/** 极简解析：只认「选择器 { 声明 }」，@media 这类块钻进去继续解析。 */
export function parseRules(input: string): Rule[] {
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

/**
 * 取某个选择器某条声明的值。
 *
 * 两个细节，都是踩过的：
 *   1. 选择器列表要按逗号拆开再比——`.btn:disabled` 那条规则把三种禁用态写在
 *      同一组里，整串比对会找不到；
 *   2. 同一个选择器可能出现在多条规则里（`body` 先出现在 `html, body, #root`
 *      的尺寸规则里），没写该属性就继续往后找。
 */
export function declOf(
  rules: Rule[],
  selector: string,
  property: string,
): string | undefined {
  for (const rule of rules) {
    const list = rule.selector.split(",").map((part) => part.trim());
    if (list.includes(selector) && rule.decls[property] !== undefined) {
      return rule.decls[property];
    }
  }
  return undefined;
}