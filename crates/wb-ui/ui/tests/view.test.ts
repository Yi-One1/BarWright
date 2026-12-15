import { describe, expect, it } from "vitest";

import { parseInitialView } from "../src/view";

/*
 * 窗口关闭即销毁，重开时页面与所在节完全靠 `ui_take_initial_view` 喂回来。
 * 这条 IPC 是运行时边界：后端坏了、版本不匹配、字段改名，前端都不能因此
 * 卡在空白页——认不出来的视图一律当成"没指定"，落回主界面。
 */
describe("初始视图解析", () => {
  it("接受后端给的合法页面", () => {
    expect(parseInitialView({ page: "settings", section: "appearance" })).toEqual({
      page: "settings",
      section: "appearance",
    });
    expect(parseInitialView({ page: "main", section: null })).toEqual({
      page: "main",
      section: null,
    });
  });

  it("拒绝未知页面与脏数据", () => {
    expect(parseInitialView(null)).toBeNull();
    expect(parseInitialView(undefined)).toBeNull();
    expect(parseInitialView("settings")).toBeNull();
    expect(parseInitialView({ page: "about", section: null })).toBeNull();
    expect(parseInitialView({ section: "app" })).toBeNull();
  });

  it("section 只接受非空字符串", () => {
    expect(parseInitialView({ page: "main", section: "" })?.section).toBeNull();
    expect(parseInitialView({ page: "main", section: 3 })?.section).toBeNull();
    expect(parseInitialView({ page: "main" })?.section).toBeNull();
  });
});