import type { AppState, MenuItem, MenuState, SendToEntry, StartEntry } from "./types";

/** 浏览器里开发界面用的示例数据；Tauri 里不会走到这里 */
const seed: AppState = {
  menu: {
    title: "佐键",
    enabled: false,
    open: true,
    items: [
      { id: "copy-name", name: "复制文件名", desc: "复制所选项目的名称", scopes: ["file"], enabled: true, action: "copy-name" },
      { id: "copy-path", name: "复制路径", desc: "复制完整路径，可直接粘贴到命令行", scopes: ["file", "folder"], enabled: true, action: "copy-path", quoted: false },
      { id: "duplicate", name: "建副本", desc: "在同一个位置留一份「名字 - 副本」", scopes: ["file"], enabled: true, action: "duplicate" },
      { id: "open-terminal", name: "打开终端", desc: "在当前位置打开 Windows Terminal", scopes: ["folder", "bg", "desktop"], enabled: true, action: "open-terminal" },
      { id: "collect", name: "收进目录", desc: "把所选项目移进你命名的文件夹", scopes: ["file", "folder"], enabled: true, action: "collect" },
      { id: "send-to-start", name: "发送到开始菜单", desc: "在开始菜单放一个指向它的快捷方式", scopes: ["file", "folder"], enabled: true, action: "send-to-start" },
      { id: "scatter", name: "解散目录", desc: "把内容上移一层，删掉空目录", scopes: ["folder"], enabled: false, action: "scatter" },
      { id: "unblock", name: "解除锁定", desc: "去掉「来自网络」的标记，下载的文件不再被拦", scopes: ["file", "folder"], enabled: true, action: "unblock" }
    ]
  },
  sendto: [
    { file: "MailRecipient.MAPIMail", name: "邮件收件人", target: "MailRecipient.MAPIMail", enabled: true },
    { file: "Bluetooth File Transfer.LNK", name: "蓝牙设备", target: "Bluetooth File Transfer.LNK", enabled: true },
    { file: "Desktop (create shortcut).DeskLink", name: "桌面快捷方式", target: "Desktop (create shortcut).DeskLink", enabled: true },
    { file: "Documents.mydocs", name: "文档", target: "Documents.mydocs", enabled: true },
    { file: "Compressed (zipped) Folder.ZFSendToTarget", name: "压缩文件夹", target: "Compressed (zipped) Folder.ZFSendToTarget", enabled: true },
    { file: "Fax Recipient.lnk", name: "传真收件人", target: "Fax Recipient.lnk", enabled: false }
  ],
  start: [
    { path: "C:\\Start\\Visual Studio Code.lnk", name: "Visual Studio Code", target: "Visual Studio Code.lnk", group: "开发工具", enabled: true },
    { path: "C:\\Start\\Windows Terminal.lnk", name: "Windows Terminal", target: "Windows Terminal.lnk", group: "开发工具", enabled: true },
    { path: "C:\\Start\\PowerShell 7.lnk", name: "PowerShell 7", target: "PowerShell 7.lnk", group: "开发工具", enabled: true },
    { path: "C:\\Start\\Taskmgr.lnk", name: "任务管理器", target: "Taskmgr.lnk", group: "系统工具", enabled: true },
    { path: "C:\\Start\\regedit.lnk", name: "注册表编辑器", target: "regedit.lnk", group: "系统工具", enabled: false },
    { path: "C:\\Start\\notepad.lnk", name: "记事本", target: "notepad.lnk", group: "附件", enabled: true }
  ]
};

let data: AppState = structuredClone(seed);

const same = <T extends { id?: string; file?: string; path?: string }>(a: T, b: T) =>
  (a.id ?? a.file ?? a.path) === (b.id ?? b.file ?? b.path);

export const mock = {
  load: async (): Promise<AppState> => structuredClone(data),
  setMenuEnabled: async (id: string, enabled: boolean): Promise<MenuState> => {
    data.menu.items = data.menu.items.map((i) => (i.id === id ? { ...i, enabled } : i));
    return structuredClone(data.menu);
  },
  setMenuActive: async (enabled: boolean): Promise<MenuState> => {
    data.menu.enabled = enabled;
    return structuredClone(data.menu);
  },
  setMenuOpen: async (open: boolean): Promise<MenuState> => {
    data.menu.open = open;
    return structuredClone(data.menu);
  },
  updateMenuItem: async (item: MenuItem): Promise<MenuState> => {
    data.menu.items = data.menu.items.map((i) => (same(i, item) ? item : i));
    return structuredClone(data.menu);
  },
  reorderMenu: async (ids: string[]): Promise<MenuState> => {
    data.menu.items = ids.map((id) => data.menu.items.find((i) => i.id === id)!).filter(Boolean);
    return structuredClone(data.menu);
  },
  addSendto: async (name: string, target: string): Promise<SendToEntry[]> => {
    data.sendto = [...data.sendto, { file: `${name}.lnk`, name, target, enabled: true }];
    return structuredClone(data.sendto);
  },
  setSendtoEnabled: async (file: string, enabled: boolean): Promise<SendToEntry[]> => {
    data.sendto = data.sendto.map((e) => (e.file === file ? { ...e, enabled } : e));
    return structuredClone(data.sendto);
  },
  removeSendto: async (file: string): Promise<SendToEntry[]> => {
    data.sendto = data.sendto.filter((e) => e.file !== file);
    return structuredClone(data.sendto);
  },
  setStartEnabled: async (path: string, enabled: boolean): Promise<StartEntry[]> => {
    data.start = data.start.map((e) => (e.path === path ? { ...e, enabled } : e));
    return structuredClone(data.start);
  },
  removeStart: async (path: string): Promise<StartEntry[]> => {
    data.start = data.start.filter((e) => e.path !== path);
    return structuredClone(data.start);
  }
};
