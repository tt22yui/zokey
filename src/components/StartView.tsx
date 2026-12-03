import { Fragment, useMemo } from "react";
import type { StartEntry } from "../lib/types";
import { Row, Tile } from "./Row";

interface Props {
  entries: StartEntry[];
  query: string;
  group: string;
  onGroup: (group: string) => void;
  sort: "group" | "name";
  onToggle: (entry: StartEntry) => void;
  onRemove: (entry: StartEntry) => void;
}

export function StartView({ entries, query, group, onGroup, sort, onToggle, onRemove }: Props) {
  const q = query.trim().toLowerCase();

  const counts = useMemo(() => {
    const map = new Map<string, number>();
    entries.forEach((e) => map.set(e.group, (map.get(e.group) ?? 0) + 1));
    return map;
  }, [entries]);

  const shown = useMemo(() => {
    const filtered = entries.filter(
      (e) => (!q || `${e.name} ${e.target}`.toLowerCase().includes(q)) && (group === "all" || e.group === group)
    );
    return filtered.sort((a, b) =>
      sort === "name"
        ? a.name.localeCompare(b.name, "zh-Hans-CN")
        : a.group.localeCompare(b.group, "zh-Hans-CN") || a.name.localeCompare(b.name, "zh-Hans-CN")
    );
  }, [entries, q, group, sort]);

  const groups = useMemo(() => {
    if (sort === "name") return [{ name: "", items: shown }];
    const map = new Map<string, StartEntry[]>();
    shown.forEach((e) => map.set(e.group, [...(map.get(e.group) ?? []), e]));
    return [...map.entries()].map(([name, items]) => ({ name, items }));
  }, [shown, sort]);

  const empty = shown.length === 0;

  return (
    <section className="view view--rail" aria-label="开始菜单">
      <nav className="rail" aria-label="按文件夹筛选">
        <button className="rail__b" type="button" aria-current={group === "all"} onClick={() => onGroup("all")}>
          全部应用 <span className="rail__n">{entries.length}</span>
        </button>
        {[...counts.keys()].sort().map((name) => (
          <button
            key={name}
            className="rail__b"
            type="button"
            aria-current={group === name}
            onClick={() => onGroup(name)}
          >
            {name} <span className="rail__n">{counts.get(name)}</span>
          </button>
        ))}
      </nav>

      <div className="view view--list">
        <div className={`list list--act${empty ? " is-empty" : ""}`}>
          {groups.map((grp) => (
            <Fragment key={grp.name || "all"}>
              {grp.name && (
                <div className="gmark">
                  {grp.name}
                  <span className="n">{grp.items.length}</span>
                </div>
              )}
              {grp.items.map((entry) => (
                <Row
                  key={entry.path}
                  icon={<Tile name={entry.name} />}
                  name={entry.name}
                  desc={entry.target}
                  mono
                  on={entry.enabled}
                  toggleTitle={`${entry.enabled ? "隐藏" : "显示"} ${entry.name}`}
                  onToggle={() => onToggle(entry)}
                  onRemove={() => onRemove(entry)}
                  removeLabel={`移除 ${entry.name} 的快捷方式`}
                />
              ))}
            </Fragment>
          ))}
        </div>

        {empty && (
          <div className="empty">
            <h2>没有匹配的条目</h2>
            <p>换个文件夹或换个词试试。</p>
          </div>
        )}
      </div>
    </section>
  );
}
