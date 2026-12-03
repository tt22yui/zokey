/** 与 Rust 侧 menu::Item / sendto::Entry / startmenu::Entry 一一对应 */

export type Scope = "file" | "folder" | "bg" | "desktop";

export interface MenuItem {
  id: string;
  name: string;
  desc: string;
  scopes: Scope[];
  enabled: boolean;
  /** 内置动作；不可能是 null，自定义项已不支持 */
  action: string | null;
  /** 「复制路径」是否给每项包上双引号；老配置里没有这个字段，按不带处理 */
  quoted?: boolean;
  /**
   * 仅单选：true 时选中多项就不显示这一项。
   *
   * 缺省（`null` / 不传）表示老配置里没有这个字段，按动作取默认 —— 目前「打开终端」
   * 默认 true，其余动作默认 false。`false` 是"用户明确要求支持多选"，别和缺省混为一谈。
   */
  single?: boolean | null;
}

export interface SendToEntry {
  file: string;
  name: string;
  target: string;
  enabled: boolean;
}

export interface StartEntry {
  path: string;
  name: string;
  target: string;
  group: string;
  enabled: boolean;
}

/** 右键菜单页：条目 + 结构（收进一个子菜单，或平铺到一级菜单） */
export interface MenuState {
  items: MenuItem[];
  title: string;
  /** 总开关：关着就不往注册表写任何东西 */
  enabled: boolean;
  /** 子菜单末尾固定那项「打开佐键」是否显示 */
  open: boolean;
}

export interface AppState {
  menu: MenuState;
  sendto: SendToEntry[];
  start: StartEntry[];
  /** 启动前注册表里指向的是别的副本的 DLL；多份佐键共存时会出现 */
  conflict?: string | null;
}

export type ViewKey = "menu" | "sendto" | "start";
