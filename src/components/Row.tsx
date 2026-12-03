import type { ReactNode } from "react";

interface RowProps {
  /** 拖拽排序要求行带 id，键盘移动后要把焦点还给把手 */
  dataId?: string;
  /** 最左边那一格：右键菜单页放拖动把手，其余视图留空 */
  lead?: ReactNode;
  icon: ReactNode;
  name: string;
  desc: string;
  /** 描述是路径这类需要等宽字体的内容 */
  mono?: boolean;
  /** 开关左边那一列：右键菜单页是「出现位置」，其余视图留空 */
  meta?: string;
  on: boolean;
  toggleTitle: string;
  onToggle: () => void;
  /** 有这一项，整行就是可点的（打开编辑对话框） */
  onOpen?: () => void;
  onRemove?: () => void;
  removeLabel?: string;
  /** 固定项（不可拖、不可编辑）：上面多一道亮一档的线，跟可排序的行分开 */
  pinned?: boolean;
}

/**
 * 三个视图共用的一行。
 *
 * 结构固定成六格：把手 · 图标 · 名称/描述 · meta · 开关 · 操作。
 * 列宽由 CSS 变量控制、和表头共用同一份模板，所以同一视图里每一行都对齐；
 * 没有的格子由 CSS 显式定位，不会因为少一个元素就整体左移。
 */
export function Row({
  dataId,
  lead,
  icon,
  name,
  desc,
  mono,
  meta,
  on,
  toggleTitle,
  onToggle,
  onOpen,
  onRemove,
  removeLabel,
  pinned
}: RowProps) {
  const body = (
    <>
      <span className="item__ico" aria-hidden="true">
        {icon}
      </span>
      <span className="item__body">
        <span className="item__name">{name}</span>
        <span className={`item__desc${mono ? " item__desc--mono" : ""}`} title={desc}>
          {desc}
        </span>
      </span>
    </>
  );

  return (
    <div
      className={`item${onOpen ? " item--openable" : ""}${pinned ? " item--pinned" : ""}`}
      data-id={dataId}
      data-on={String(on)}
    >
      <div className="item__lead">{lead}</div>

      {onOpen ? (
        <button className="item__open" type="button" aria-label={`编辑 ${name}`} onClick={onOpen}>
          {body}
        </button>
      ) : (
        <div className="item__open">{body}</div>
      )}

      <span className="item__meta">{meta}</span>

      <button
        className="switch"
        type="button"
        role="switch"
        aria-checked={on}
        aria-label={toggleTitle}
        title={toggleTitle}
        onClick={onToggle}
      >
        <span className="switch__k" />
      </button>

      {/* 没有移除操作的视图不渲染这一格：菜单页的开关要顶到行尾 */}
      {onRemove && (
        <div className="item__act">
          <button className="rowact" type="button" aria-label={removeLabel ?? `移除 ${name}`} onClick={onRemove}>
            移除
          </button>
        </div>
      )}
    </div>
  );
}
/** 拿不到真实应用图标时的首字方块 */
export function Tile({ name }: { name: string }) {
  return (
    <span className="tile" aria-hidden="true">
      {name.trim().slice(0, 1).toUpperCase()}
    </span>
  );
}
