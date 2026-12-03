import { useEffect, useRef } from "react";
import type { MenuItem, Scope } from "../lib/types";
import { ActionIcon } from "./ActionIcon";
import { Row } from "./Row";

const SCOPE_ORDER: Scope[] = ["file", "folder", "bg", "desktop"];
const SCOPE_SHORT: Record<Scope, string> = { file: "文件", folder: "文件夹", bg: "背景", desktop: "桌面" };
interface Props {
  items: MenuItem[];
  query: string;
  scanning: boolean;
  /** 子菜单末尾那项「打开佐键」是否显示 */
  menuOpen: boolean;
  onToggle: (item: MenuItem) => void;
  onToggleOpen: () => void;
  onOpen: (item: MenuItem) => void;
  onReorder: (ids: string[]) => void;
  onClear: () => void;
}

interface DragState {
  id: string;
  row: HTMLElement;
  ghost: HTMLElement;
  startY: number;
  sourceTop: number;
  height: number;
  moved: boolean;
  target: number;
  others: { r: HTMLElement; top: number; bottom: number }[];
}

const scopeText = (scopes: Scope[]) => SCOPE_ORDER.filter((s) => scopes.includes(s)).map((s) => SCOPE_SHORT[s]).join("、");

const announce = (text: string) => {
  const live = document.getElementById("drag-live");
  if (live) live.textContent = text;
};

export function MenuView({ items, query, scanning, menuOpen, onToggle, onToggleOpen, onOpen, onReorder, onClear }: Props) {
  const listRef = useRef<HTMLDivElement>(null);
  const lineRef = useRef<HTMLDivElement>(null);
  const drag = useRef<DragState | null>(null);

  const q = query.trim().toLowerCase();
  const shown = items.filter((item) => !q || `${item.name} ${item.desc}`.toLowerCase().includes(q));
  const empty = shown.length === 0;

  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      const d = drag.current;
      if (!d) return;
      const dy = e.clientY - d.startY;
      if (Math.abs(dy) > 3) d.moved = true;
      d.ghost.style.transform = `translateY(${dy}px)`;

      const center = d.sourceTop + d.height / 2 + dy;
      let target = 0;
      d.others.forEach((o, i) => {
        if (center > (o.top + o.bottom) / 2) target = i + 1;
      });
      d.target = target;

      const line = lineRef.current;
      if (line) {
        line.style.top = `${target < d.others.length ? d.others[target].top : d.others.length ? d.others[d.others.length - 1].bottom : 0}px`;
        line.hidden = false;
      }
    };

    const onUp = () => {
      const d = drag.current;
      if (!d) return;
      drag.current = null;
      d.ghost.remove();
      d.row.classList.remove("is-source");
      document.body.classList.remove("is-dragging-row");
      if (lineRef.current) lineRef.current.hidden = true;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);

      if (!d.moved) return;
      const without = items.filter((i) => i.id !== d.id);
      const dragged = items.find((i) => i.id === d.id);
      if (!dragged) return;
      without.splice(Math.min(d.target, without.length), 0, dragged);
      onReorder(without.map((i) => i.id));
      announce(`「${dragged.name}」移动到第 ${d.target + 1} 项`);
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
  }, [items, onReorder]);

  const startDrag = (e: React.PointerEvent<HTMLButtonElement>, item: MenuItem) => {
    if (e.button !== 0 || q) return;
    const row = e.currentTarget.closest(".item") as HTMLElement | null;
    if (!row || !listRef.current) return;
    e.preventDefault();

    const rect = row.getBoundingClientRect();
    const ghost = row.cloneNode(true) as HTMLElement;
    ghost.classList.add("item--ghost");
    ghost.style.width = `${rect.width}px`;
    ghost.style.left = `${rect.left}px`;
    ghost.style.top = `${rect.top}px`;
    ghost.setAttribute("aria-hidden", "true");
    document.body.appendChild(ghost);

    row.classList.add("is-source");
    document.body.classList.add("is-dragging-row");
    e.currentTarget.setPointerCapture(e.pointerId);

    // 只取可排序的行：末尾那个固定项（.item--pinned）不参与拖拽，混进来会让落点算错位
    const rows = [...listRef.current.querySelectorAll<HTMLElement>(".item:not(.item--pinned)")];
    drag.current = {
      id: item.id,
      row,
      ghost,
      startY: e.clientY,
      sourceTop: row.offsetTop,
      height: rect.height,
      moved: false,
      target: rows.indexOf(row),
      others: rows.filter((r) => r !== row).map((r) => ({ r, top: r.offsetTop, bottom: r.offsetTop + r.offsetHeight }))
    };
  };

  const moveByKey = (item: MenuItem, dir: -1 | 1) => {
    if (q) return;
    const index = items.findIndex((i) => i.id === item.id);
    const target = index + dir;
    if (target < 0 || target >= items.length) return;
    const without = items.filter((i) => i.id !== item.id);
    without.splice(target, 0, item);
    onReorder(without.map((i) => i.id));
    announce(`「${item.name}」移动到第 ${target + 1} 项`);
    requestAnimationFrame(() => {
      const next = document.querySelector<HTMLButtonElement>(`.item[data-id="${item.id}"] .item__grip`);
      next?.focus();
    });
  };

  return (
    <section className="view view--list" aria-label="佐键新增项">
      <div className="listhead" aria-hidden="true" hidden={empty}>
        <span />
        <span className="listhead__name">名称</span>
        <span className="listhead__meta">出现位置</span>
        <span className="listhead__sw">显示</span>
      </div>

      {scanning ? (
        <div className="sk">
          {[0, 1, 2].map((i) => (
            <div className="sk__row" key={i}>
              <span />
              <span className="sk__b sk__b--dot" />
              <span className="sk__b" />
              <span className="sk__b sk__b--sm" />
              <span className="sk__b sk__b--sw" />
            </div>
          ))}
        </div>
      ) : (
        <div className={`list${empty ? " is-empty" : ""}`} ref={listRef}>
          {shown.map((item) => (
            <Row
              key={item.id}
              dataId={item.id}
              lead={
                <button
                  className="item__grip"
                  type="button"
                  title="拖动排序"
                  aria-label={`拖动排序：${item.name}`}
                  onPointerDown={(e) => startDrag(e, item)}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowUp") {
                      e.preventDefault();
                      moveByKey(item, -1);
                    }
                    if (e.key === "ArrowDown") {
                      e.preventDefault();
                      moveByKey(item, 1);
                    }
                  }}
                >
                  <svg width="14" height="14" aria-hidden="true">
                    <use href="#i-grip" />
                  </svg>
                </button>
              }
              icon={<ActionIcon action={item.action} size={20} />}
              name={item.name}
              desc={item.desc}
              meta={scopeText(item.scopes)}
              on={item.enabled}
              toggleTitle={`${item.enabled ? "在菜单里隐藏" : "在菜单里显示"} ${item.name}`}
              onToggle={() => onToggle(item)}
              onOpen={() => onOpen(item)}
            />
          ))}
          {/* 「打开佐键」是列表的最后一员，跟着列表一起滚 —— 不吸底、不悬浮，
              只靠一条细线跟上面可排序的项分开；它没有拖动把手，也不能被拖到别处 */}
          <Row
            pinned
            icon={<ActionIcon action="zokey" size={20} />}
            name="打开佐键"
            desc="固定在菜单最末，不能拖动排序"
            meta="全部位置"
            on={menuOpen}
            toggleTitle={menuOpen ? "从子菜单里去掉「打开佐键」" : "把「打开佐键」放回子菜单"}
            onToggle={onToggleOpen}
          />
          <div className="dropline" ref={lineRef} hidden />
        </div>
      )}

      {empty && !scanning && (
        <div className="empty">
          <h2>没有可显示的项</h2>
          <p>{items.length ? "当前搜索没有结果。" : "什么都没有，点右上角的「重新读取」刷新一下。"}</p>
          {items.length > 0 && (
            <button className="btn btn--ghost" type="button" onClick={onClear}>
              清除搜索
            </button>
          )}
        </div>
      )}
    </section>
  );
}
