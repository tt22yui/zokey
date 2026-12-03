import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, isDesktop } from "./lib/api";
import type { AppState, MenuItem, SendToEntry, StartEntry, UpdateInfo, ViewKey } from "./lib/types";
import { Sprite } from "./components/Sprite";
import { TopBar } from "./components/TopBar";
import { Toolbar } from "./components/Toolbar";
import { MenuView } from "./components/MenuView";
import { SendToView } from "./components/SendToView";
import { StartView } from "./components/StartView";
import { StatusBar } from "./components/StatusBar";
import { ItemDialog } from "./components/ItemDialog";
import { TargetDialog } from "./components/TargetDialog";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { UpdateDialog } from "./components/UpdateDialog";
import { windowShow } from "./lib/window";
import { useWindowDrag } from "./lib/useWindowDrag";

type DialogState =
  | { kind: "item"; item: MenuItem }
  | { kind: "target" }
  | { kind: "confirm"; text: string; run: () => void }
  | null;

const PATHS: Record<ViewKey, string> = {
  menu: "HKCU\\Software\\Classes\\*\\shell\\ZoKey",
  sendto: "shell:sendto",
  start: "Start Menu\\Programs"
};

export default function App() {
  const [data, setData] = useState<AppState>({
    menu: { items: [], title: "佐键", enabled: false, open: true },
    sendto: [],
    start: []
  });
  const [view, setView] = useState<ViewKey>("menu");
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState("all");
  const [sort, setSort] = useState<"group" | "name">("group");
  const [dialog, setDialog] = useState<DialogState>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updateOpen, setUpdateOpen] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [status, setStatus] = useState({
    text: isDesktop ? "只在当前用户下生效" : "浏览器预览：用的是示例数据",
    error: false
  });
  const statusTimer = useRef(0);

  // 自绘标题栏：整窗空白处都能拖（控件、列表行、对话框除外）
  useWindowDrag();

  const flash = useCallback((text: string, error = false) => {
    setStatus({ text, error });
    clearTimeout(statusTimer.current);
    if (error) {
      statusTimer.current = window.setTimeout(
        () => setStatus({ text: isDesktop ? "只在当前用户下生效" : "浏览器预览：用的是示例数据", error: false }),
        6000
      );
    }
  }, []);

  /** 统一处理命令失败：错误写到状态栏，返回 null 让调用方停下 */
  const call = useCallback(
    async <T,>(fn: () => Promise<T>, ok?: string): Promise<T | null> => {
      try {
        const out = await fn();
        if (ok) flash(ok);
        return out;
      } catch (err) {
        flash(err instanceof Error ? err.message : String(err), true);
        return null;
      }
    },
    [flash]
  );

  useEffect(() => {
    // 窗口是隐藏起的（透明窗口在首帧之前会闪白底）：画完两帧再亮出来
    const id = requestAnimationFrame(() => requestAnimationFrame(() => void windowShow()));
    return () => cancelAnimationFrame(id);
  }, []);

  useEffect(() => {
    let alive = true;
    api.load().then((state) => {
      if (alive) setData(state);
    }).catch((err) => flash(String(err), true));
    return () => {
      alive = false;
      clearTimeout(statusTimer.current);
    };
  }, [flash]);

  // 启动时静默查一次更新：查不到 / 网络不通都不打扰用户，只是不出现那个按钮。
  // 真正下载要用户点按钮才开始 —— 没人喜欢程序自己在后台换掉 exe。
  useEffect(() => {
    if (!isDesktop) return;
    let alive = true;
    api
      .checkUpdate()
      .then((info) => {
        if (alive && info) setUpdate(info);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const subtitle = useMemo(() => {
    // 同一处注册表全机器共用：多份佐键会互相抢占，启动时如果发现刚才归别人，得说一声
    const other = data.conflict
      ? `另检测到一份佐键（${data.conflict}），刚才的右键菜单归它；本次启动已指回当前目录。`
      : "";
    if (view === "menu") {
      const head = !data.menu.enabled
        ? "已关闭：资源管理器里不会出现佐键的项。用右上角的开关打开。"
        : `这 ${data.menu.items.length} 项收在右键菜单的「${data.menu.title}」里，系统自带的项不动。`;
      return other ? `${head} ${other}` : head;
    }
    if (view === "sendto") return `「发送到」里的目标，共 ${data.sendto.length} 个。关掉的仍在系统里，只是不显示。`;
    const hidden = data.start.filter((e) => !e.enabled).length;
    return hidden
      ? `开始菜单里的快捷方式，共 ${data.start.length} 个，${hidden} 个已隐藏。`
      : `开始菜单里的快捷方式，共 ${data.start.length} 个。`;
  }, [view, data]);

  /* ── 右键菜单 ─────────────────────────────────────── */

  const toggleItem = async (item: MenuItem) => {
    const next = await call(() => api.setMenuEnabled(item.id, !item.enabled), item.enabled ? `已关闭「${item.name}」` : `已开启「${item.name}」`);
    if (next) setData((d) => ({ ...d, menu: next }));
  };

  const setActive = async (enabled: boolean) => {
    const next = await call(
      () => api.setMenuActive(enabled),
      enabled ? "右键菜单已启用" : "右键菜单已关闭，注册表里的项已移除"
    );
    if (next) setData((d) => ({ ...d, menu: next }));
  };

  const toggleOpenItem = async () => {
    const next = data.menu.open;
    const res = await call(
      () => api.setMenuOpen(!next),
      next ? "已去掉「打开佐键」，右键菜单里不再有入口" : "已放回「打开佐键」"
    );
    if (res) setData((d) => ({ ...d, menu: res }));
  };

  const reorder = async (ids: string[]) => {
    const next = await call(() => api.reorderMenu(ids), "顺序已更新");
    if (next) setData((d) => ({ ...d, menu: next }));
  };

  const saveItem = async (draft: MenuItem) => {
    const next = await call(() => api.updateMenuItem(draft), `「${draft.name}」已保存`);
    if (next) {
      setData((d) => ({ ...d, menu: next }));
      setDialog(null);
    }
  };

  /* ── 发送到 ───────────────────────────────────────── */

  const toggleSendto = async (entry: SendToEntry) => {
    const next = await call(() => api.setSendtoEnabled(entry.file, !entry.enabled), entry.enabled ? `已关闭「${entry.name}」` : `已开启「${entry.name}」`);
    if (next) setData((d) => ({ ...d, sendto: next }));
  };

  const removeSendto = (entry: SendToEntry) => {
    setDialog({
      kind: "confirm",
      text: `「${entry.name}」会从发送到菜单里删掉。`,
      run: async () => {
        const next = await call(() => api.removeSendto(entry.file), `已移除「${entry.name}」`);
        if (next) setData((d) => ({ ...d, sendto: next }));
      }
    });
  };

  const addSendto = async (name: string, target: string) => {
    const next = await call(() => api.addSendto(name, target), `已添加「${name}」`);
    if (next) {
      setData((d) => ({ ...d, sendto: next }));
      setDialog(null);
    }
  };

  /* ── 开始菜单 ─────────────────────────────────────── */

  const toggleStart = async (entry: StartEntry) => {
    const next = await call(() => api.setStartEnabled(entry.path, !entry.enabled), entry.enabled ? `已隐藏「${entry.name}」` : `已显示「${entry.name}」`);
    if (next) setData((d) => ({ ...d, start: next }));
  };

  const removeStart = (entry: StartEntry) => {
    setDialog({
      kind: "confirm",
      text: `「${entry.name}」的快捷方式会被删掉。`,
      run: async () => {
        const next = await call(() => api.removeStart(entry.path), `已移除「${entry.name}」`);
        if (next) setData((d) => ({ ...d, start: next }));
      }
    });
  };

  /* ── 重新读取 ─────────────────────────────────────── */

  const rescan = async () => {
    setScanning(true);
    const next = await call(() => api.load());
    setScanning(false);
    if (next) {
      setData(next);
      flash("已重新读取");
    }
  };

  return (
    <div className="app">
      <Sprite />
      <TopBar
        view={view}
        onView={setView}
        query={query}
        onQuery={setQuery}
        update={update}
        onUpdateOpen={() => setUpdateOpen(true)}
      />
      <Toolbar
        view={view}
        subtitle={subtitle}
        onNewTarget={() => setDialog({ kind: "target" })}
        onRescan={rescan}
        sort={sort}
        onSort={setSort}
        active={data.menu.enabled}
        onActive={setActive}
      />

      <main className="workspace">
        {view === "menu" && (
          <MenuView
            items={data.menu.items}
            query={query}
            scanning={scanning}
            menuOpen={data.menu.open}
            onToggle={toggleItem}
            onToggleOpen={toggleOpenItem}
            onOpen={(item) => setDialog({ kind: "item", item })}
            onReorder={reorder}
            onClear={() => setQuery("")}
          />
        )}
        {view === "sendto" && (
          <SendToView entries={data.sendto} query={query} onToggle={toggleSendto} onRemove={removeSendto} />
        )}
        {view === "start" && (
          <StartView
            entries={data.start}
            query={query}
            group={group}
            onGroup={setGroup}
            sort={sort}
            onToggle={toggleStart}
            onRemove={removeStart}
          />
        )}
      </main>

      <StatusBar
        text={status.text}
        error={status.error}
        path={view === "menu" && !data.menu.enabled ? "未写入注册表（功能已关闭）" : PATHS[view]}
      />

      <p id="drag-live" className="visually-hidden" role="status" aria-live="polite" />

      {dialog?.kind === "item" && (
        <ItemDialog
          item={dialog.item}
          onClose={() => setDialog(null)}
          onSave={saveItem}
        />
      )}
      {dialog?.kind === "target" && (
        <TargetDialog onClose={() => setDialog(null)} onSave={addSendto} />
      )}
      {dialog?.kind === "confirm" && (
        <ConfirmDialog text={dialog.text} onClose={() => setDialog(null)} onConfirm={dialog.run} />
      )}
      {updateOpen && update && (
        <UpdateDialog info={update} onClose={() => setUpdateOpen(false)} />
      )}
    </div>
  );
}
