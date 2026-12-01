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

/** 设置窗口的「返回应用」：收起设置窗口，显示功能窗口。 */
export function backToApp(): Promise<void> {
  return invoke<void>("ui_back_to_app");
}
