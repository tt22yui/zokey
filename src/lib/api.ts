import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppState,
  MenuItem,
  MenuState,
  SendToEntry,
  StartEntry,
  UpdateInfo,
  UpdateProgress
} from "./types";
import { mock } from "./mock";

/** 在 Tauri 窗口里走 Rust 命令；用浏览器跑 `npm run dev` 时走示例数据 */
const inTauri = isTauri();

export const isDesktop = inTauri;

export const api = {
  load: (): Promise<AppState> => (inTauri ? invoke<AppState>("load_state") : mock.load()),

  setMenuEnabled: (id: string, enabled: boolean): Promise<MenuState> =>
    inTauri ? invoke<MenuState>("set_menu_enabled", { id, enabled }) : mock.setMenuEnabled(id, enabled),

  setMenuActive: (enabled: boolean): Promise<MenuState> =>
    inTauri ? invoke<MenuState>("set_menu_active", { enabled }) : mock.setMenuActive(enabled),

  setMenuOpen: (open: boolean): Promise<MenuState> =>
    inTauri ? invoke<MenuState>("set_menu_open", { open }) : mock.setMenuOpen(open),

  updateMenuItem: (item: MenuItem): Promise<MenuState> =>
    inTauri ? invoke<MenuState>("update_menu_item", { item }) : mock.updateMenuItem(item),

  reorderMenu: (ids: string[]): Promise<MenuState> =>
    inTauri ? invoke<MenuState>("reorder_menu", { ids }) : mock.reorderMenu(ids),

  addSendto: (name: string, target: string): Promise<SendToEntry[]> =>
    inTauri ? invoke<SendToEntry[]>("add_sendto", { name, target }) : mock.addSendto(name, target),

  setSendtoEnabled: (file: string, enabled: boolean): Promise<SendToEntry[]> =>
    inTauri ? invoke<SendToEntry[]>("set_sendto_enabled", { file, enabled }) : mock.setSendtoEnabled(file, enabled),

  removeSendto: (file: string): Promise<SendToEntry[]> =>
    inTauri ? invoke<SendToEntry[]>("remove_sendto", { file }) : mock.removeSendto(file),

  setStartEnabled: (path: string, enabled: boolean): Promise<StartEntry[]> =>
    inTauri ? invoke<StartEntry[]>("set_start_enabled", { path, enabled }) : mock.setStartEnabled(path, enabled),

  removeStart: (path: string): Promise<StartEntry[]> =>
    inTauri ? invoke<StartEntry[]>("remove_start", { path }) : mock.removeStart(path),

  /** 查一次更新。`null` = 已经是最新；网络类错误会抛出来，由调用方决定要不要打扰用户 */
  checkUpdate: (): Promise<UpdateInfo | null> =>
    inTauri ? invoke<UpdateInfo | null>("check_update") : Promise.resolve(null),

  /** 下载 + 校验 + 起替换器，返回新版本号。调用方随后要调 `quitApp` 让进程退出 */
  installUpdate: (): Promise<string> => invoke<string>("install_update"),

  /** 退出程序：更新要换 exe，必须由界面主动叫停这个进程，替换器才会开始换位 */
  quitApp: (): Promise<void> => invoke<void>("quit_app"),

  /** 订阅下载进度。返回取消订阅函数；浏览器预览里没有更新，直接返回空函数 */
  onUpdateProgress: (handler: (progress: UpdateProgress) => void): (() => void) => {
    if (!inTauri) return () => {};
    const unlisten = listen<UpdateProgress>("update:progress", (event) => handler(event.payload));
    return () => {
      void unlisten.then((off) => off());
    };
  }
};
