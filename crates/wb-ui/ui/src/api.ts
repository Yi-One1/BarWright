import { invoke } from "@tauri-apps/api/core";
import type { Model, UiCommand } from "./types";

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

/** 隐藏窗口（进程不退出，托盘还在）。 */
export function hideWindow(): Promise<void> {
  return invoke<void>("ui_close");
}

/** 窗口首次打开时要先切到哪一页；取走即清空。 */
export function takeInitialPage(): Promise<string | null> {
  return invoke<string | null>("ui_take_initial_page");
}
