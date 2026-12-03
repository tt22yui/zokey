import type { SendToEntry } from "../lib/types";
import { Row, Tile } from "./Row";

interface Props {
  entries: SendToEntry[];
  query: string;
  onToggle: (entry: SendToEntry) => void;
  onRemove: (entry: SendToEntry) => void;
}

export function SendToView({ entries, query, onToggle, onRemove }: Props) {
  const q = query.trim().toLowerCase();
  const shown = entries.filter((e) => !q || `${e.name} ${e.target}`.toLowerCase().includes(q));
  const empty = shown.length === 0;

  return (
    <section className="view view--list" aria-label="发送到菜单">
      <div className={`list list--act${empty ? " is-empty" : ""}`}>
        {shown.map((entry) => (
          <Row
            key={entry.file}
            icon={<Tile name={entry.name} />}
            name={entry.name}
            desc={entry.target}
            mono
            on={entry.enabled}
            toggleTitle={`${entry.enabled ? "禁用" : "启用"} ${entry.name}`}
            onToggle={() => onToggle(entry)}
            onRemove={() => onRemove(entry)}
            removeLabel={`从发送到菜单移除 ${entry.name}`}
          />
        ))}
      </div>

      {empty && (
        <div className="empty">
          <h2>没有匹配的目标</h2>
          <p>换个词试试，或者添加一个新的目标。</p>
        </div>
      )}
    </section>
  );
}
