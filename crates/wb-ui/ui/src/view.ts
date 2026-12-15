/**
 * 窗口「打开落到哪一页」的前端解析。
 *
 * 后端只保证页面名是 `main` / `settings`（`InitialView::new` 已经校验过），
 * 但 IPC 是运行时边界，这里再挡一次：脏数据不该让界面卡在空白页。
 */

export type Page = "main" | "settings";

export interface InitialView {
  page: Page;
  section: string | null;
}

/** 把后端返回值收窄成合法视图；不认识的一律当成"没有指定"。 */
export function parseInitialView(raw: unknown): InitialView | null {
  if (typeof raw !== "object" || raw === null) {
    return null;
  }
  const value = raw as { page?: unknown; section?: unknown };
  if (value.page !== "main" && value.page !== "settings") {
    return null;
  }
  const section =
    typeof value.section === "string" && value.section !== "" ? value.section : null;
  return { page: value.page, section };
}