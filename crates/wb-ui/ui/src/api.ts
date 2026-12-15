import { invoke } from "@tauri-apps/api/core";
import type { Model, UiCommand, UpdateInfo } from "./types";
import type { InitialView } from "./view";

/** 取当前完整状态。窗口每次重新获得焦点都会调一次。 */
export function fetchModel(): Promise<Model> {
  return invoke<Model>("ui_model");
}

/** 执行一条命令，返回执行后的新状态。失败时 reject 的是一条中文消息。 */
export function sendCommand(command: UiCommand): Promise<Model> {
  return invoke<Model>("ui_command", { cmd: command });
}

/** 用资源管理器打开数据目录。 */
export function openDataDir(): Promise<void> {
  return invoke<void>("ui_open_data_dir");
}

/** 用默认浏览器打开 http(s) 链接。 */
export function openUrl(url: string): Promise<void> {
  return invoke<void>("ui_open_url", { url });
}

/** 销毁窗口（进程与托盘不退出）。 */
export function hideWindow(): Promise<void> {
  return invoke<void>("ui_close");
}

/** 按「关闭窗口时」的设置关窗口：销毁或退出（Esc 用）。 */
export function requestClose(): Promise<void> {
  return invoke<void>("ui_request_close");
}

/** 窗口本次打开要落到哪一页、哪一节；取走即清空。 */
export function takeInitialView(): Promise<InitialView | null> {
  return invoke<InitialView | null>("ui_take_initial_view");
}

/** 报告当前显示的页面与节；关窗销毁后据此恢复。 */
export function noteView(
  page: "main" | "settings",
  section: string | null,
): Promise<void> {
  return invoke<void>("ui_note_view", { page, section });
}

/** 取自动更新状态；产品没有更新器时为 null。 */
export function fetchUpdateInfo(): Promise<UpdateInfo | null> {
  return invoke<UpdateInfo | null>("ui_update_info");
}

/** 立刻检查一次更新（可能联网）。 */
export function checkUpdate(): Promise<UpdateInfo> {
  return invoke<UpdateInfo>("ui_check_update");
}

/** 安装更新（安装版静默替换并重启；便携版打开发布页）。 */
export function applyUpdate(): Promise<void> {
  return invoke<void>("ui_apply_update");
}
