import { invoke, isTauri } from "@tauri-apps/api/core";
import type { AppState, MenuItem, MenuState, SendToEntry, StartEntry } from "./types";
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
    inTauri ? invoke<StartEntry[]>("remove_start", { path }) : mock.removeStart(path)
};
