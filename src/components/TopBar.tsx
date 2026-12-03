import { useEffect, useRef } from "react";
import type { UpdateInfo, ViewKey } from "../lib/types";
import { windowClose, windowMinimize } from "../lib/window";
import { AppMark } from "./ActionIcon";

const TABS: { key: ViewKey; label: string }[] = [
  { key: "menu", label: "右键菜单" },
  { key: "sendto", label: "发送到" },
  { key: "start", label: "开始菜单" }
];

interface Props {
  view: ViewKey;
  onView: (view: ViewKey) => void;
  query: string;
  onQuery: (value: string) => void;
  /** 查到新版本时才有值；按钮只在有更新时出现 */
  update: UpdateInfo | null;
  onUpdateOpen: () => void;
}

/**
 * 顶部这一条同时是标题栏：品牌、页签、搜索、窗口按钮。
 *
 * 拖动不在这里处理——整窗空白处都能拖，统一由 `useWindowDrag` 挂在 window 上管，
 * 这里只把搜索框和窗口按钮标成 `data-no-drag`。系统标题栏是关掉的
 * （decorations:false + 透明窗口），点了页签再拖也不会有原生标题栏把点击吃掉。
 */
export function TopBar({ view, onView, query, onQuery, update, onUpdateOpen }: Props) {
  const search = useRef<HTMLInputElement>(null);
  const tabs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const move = (index: number, dir: 1 | -1) => {
    const next = TABS[(index + dir + TABS.length) % TABS.length];
    onView(next.key);
    tabs.current[TABS.indexOf(next)]?.focus();
  };

  return (
    <header className="topbar">
      <div className="brand">
        <AppMark size={20} />
        <span className="brand__name">佐键</span>
      </div>

      <nav className="tabs" role="tablist" aria-label="管理范围">
        {TABS.map((tab, i) => (
          <button
            key={tab.key}
            ref={(el) => {
              tabs.current[i] = el;
            }}
            className="tab"
            type="button"
            role="tab"
            aria-selected={view === tab.key}
            tabIndex={view === tab.key ? 0 : -1}
            onClick={() => onView(tab.key)}
            onKeyDown={(e) => {
              if (e.key === "ArrowRight") {
                e.preventDefault();
                move(i, 1);
              }
              if (e.key === "ArrowLeft") {
                e.preventDefault();
                move(i, -1);
              }
            }}
          >
            {tab.label}
          </button>
        ))}
      </nav>

      <div className="search" data-no-drag>
        <svg width="14" height="14" aria-hidden="true">
          <use href="#i-search" />
        </svg>
        <input
          ref={search}
          type="search"
          placeholder="搜索"
          aria-label="搜索当前列表"
          autoComplete="off"
          value={query}
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape" && query) {
              e.preventDefault();
              onQuery("");
            }
          }}
        />
      </div>

      {/* 有新版本才出现：不占常驻空间，也不用单独一个「检查更新」入口 */}
      {update && (
        <button
          className="updbtn"
          type="button"
          data-no-drag
          title={`有新版本 ${update.version}，点击更新`}
          onClick={onUpdateOpen}
        >
          <span className="updbtn__dot" aria-hidden="true" />
          新版本 {update.version}
        </button>
      )}

      <div className="win" data-no-drag>
        <button className="win__b" type="button" title="最小化" aria-label="最小化" onClick={() => void windowMinimize()}>
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M0 5h10" stroke="currentColor" strokeWidth="1" />
          </svg>
        </button>
        <button
          className="win__b win__b--close"
          type="button"
          title="关闭"
          aria-label="关闭佐键"
          onClick={() => void windowClose()}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1" />
          </svg>
        </button>
      </div>
    </header>
  );
}
