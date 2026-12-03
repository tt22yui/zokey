import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** 浏览器预览里这些都是空操作，只有 Tauri 窗口里才真的动窗口 */
const available = isTauri();

export const windowShow = () =>
  available
    ? getCurrentWindow()
        .show()
        .catch(() => {})
    : Promise.resolve();

export const windowStartDragging = () =>
  available ? getCurrentWindow().startDragging() : Promise.resolve();

export const windowMinimize = () =>
  available ? getCurrentWindow().minimize() : Promise.resolve();

export const windowClose = () => (available ? getCurrentWindow().close() : Promise.resolve());
