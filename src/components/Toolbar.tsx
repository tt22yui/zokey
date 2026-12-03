import type { ViewKey } from "../lib/types";

const TITLES: Record<ViewKey, string> = {
  menu: "右键菜单",
  sendto: "发送到菜单",
  start: "开始菜单"
};

interface Props {
  view: ViewKey;
  subtitle: string;
  onNewTarget: () => void;
  onRescan: () => void;
  sort: "group" | "name";
  onSort: (value: "group" | "name") => void;
  /** 右键菜单的总开关 */
  active: boolean;
  onActive: (value: boolean) => void;
}

export function Toolbar({ view, subtitle, onNewTarget, onRescan, sort, onSort, active, onActive }: Props) {
  return (
    <div className="toolbar">
      <div className="toolbar__title">
        <h1>{TITLES[view]}</h1>
        <p className="toolbar__sub">{subtitle}</p>
      </div>

      <div className="toolbar__actions">
        {view === "start" && (
          <>
            <label className="toolbar__label" htmlFor="sort-start">
              排序
            </label>
            <select
              className="select"
              id="sort-start"
              value={sort}
              onChange={(e) => onSort(e.target.value as "group" | "name")}
            >
              <option value="group">按文件夹</option>
              <option value="name">按名称</option>
            </select>
          </>
        )}

        {view === "menu" && (
          <div className="toolbar__toggle">
            {/* 文字也能点：开关本身是 a11y 控件，这里只是给鼠标多一块落点 */}
            <span className="toolbar__label" id="menu-active-label" onClick={() => onActive(!active)}>
              启用
            </span>
            <button
              className="switch"
              type="button"
              role="switch"
              aria-checked={active}
              aria-labelledby="menu-active-label"
              title={active ? "关闭后，资源管理器里不会出现佐键的项" : "打开后，这些项才会出现在右键菜单里"}
              onClick={() => onActive(!active)}
            >
              <span className="switch__k" />
            </button>
          </div>
        )}

        <button className="iconbtn" type="button" onClick={onRescan} aria-label="重新读取" title="重新读取">
          <svg width="15" height="15" aria-hidden="true">
            <use href="#i-refresh" />
          </svg>
        </button>

        {view === "sendto" && (
          <button className="btn btn--primary" type="button" onClick={onNewTarget}>
            <svg width="14" height="14" aria-hidden="true">
              <use href="#i-plus" />
            </svg>
            添加目标
          </button>
        )}
      </div>
    </div>
  );
}
