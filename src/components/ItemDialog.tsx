import { useEffect, useRef, useState } from "react";
import type { MenuItem, Scope } from "../lib/types";

const SCOPES: { value: Scope; label: string }[] = [
  { value: "file", label: "文件" },
  { value: "folder", label: "文件夹" },
  { value: "bg", label: "背景" },
  { value: "desktop", label: "桌面" }
];

/** 「复制路径」两种格式对应的说明，列表里显示的就是这一句 */
const PATH_DESC = "复制完整路径，可直接粘贴到命令行";
const PATH_DESC_QUOTED = "复制完整路径，每项加双引号，贴进终端不会断";

interface Props {
  item: MenuItem;
  onClose: () => void;
  onSave: (item: MenuItem) => void;
}

export function ItemDialog({ item, onClose, onSave }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  const [name, setName] = useState(item.name);
  const [scopes, setScopes] = useState<Scope[]>(item.scopes);
  const [quoted, setQuoted] = useState(Boolean(item.quoted));
  // 界面上是正向的「支持多选」，配置里存的是反向的「仅单选」，这里做一次取反。
  // 缺省（老配置没有这个字段）按动作取默认：只有「打开终端」默认关掉多选
  const [multi, setMulti] = useState(!(item.single ?? item.action === "open-terminal"));
  const [errors, setErrors] = useState<{ name?: string; scope?: string }>({});

  /** 只有「复制路径」有引号这个开关 */
  const isPath = item.action === "copy-path";

  useEffect(() => {
    const dlg = ref.current;
    if (!dlg || dlg.open) return;
    dlg.showModal();
    // showModal 会把焦点丢给第一个可聚焦元素，也就是右上角的关闭按钮 ——
    // 那个位置会亮起一圈琥珀色描边，成了弹窗里最抢眼的东西。焦点改给名称输入框
    nameRef.current?.focus();
    nameRef.current?.select();
  }, []);

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const next: typeof errors = {};
    if (!name.trim()) next.name = "请填写名称。";
    if (scopes.length === 0) next.scope = "至少选一个地方，否则它不会出现在菜单里。";
    setErrors(next);
    if (Object.keys(next).length > 0) return;

    onSave({
      ...item,
      name: name.trim(),
      scopes,
      // 引号开关只属于「复制路径」；顺手把列表里那句说明改成对应的版本，
      // 用户不用点进来看设置才知道当前是哪种
      quoted: isPath ? quoted : Boolean(item.quoted),
      desc: isPath ? (quoted ? PATH_DESC_QUOTED : PATH_DESC) : item.desc,
      // 配置里存的是反向的「仅单选」：界面上勾了「支持多选」就是不出这个标记
      single: !multi
    });
  };

  return (
    <dialog ref={ref} aria-labelledby="dlg-item-title" onClose={onClose}>
      <form method="dialog" onSubmit={submit}>
        <div className="dlg__head">
          <h2 id="dlg-item-title">编辑菜单项</h2>
          <button className="iconbtn" type="button" onClick={() => ref.current?.close()} aria-label="关闭">
            <svg width="14" height="14" aria-hidden="true">
              <use href="#i-x" />
            </svg>
          </button>
        </div>

        <div className="dlg__body">
          {/* 没有分组标题：名称之外就六个选项，一列放不下、也没必要占左列标签的位置 */}
          <input
            className="input"
            id="ni-name"
            ref={nameRef}
            type="text"
            maxLength={20}
            placeholder="名称"
            autoComplete="off"
            aria-label="名称"
            aria-invalid={Boolean(errors.name)}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <p className="err err--flat" role="alert">
            {errors.name}
          </p>

          <div className="checks checks--two" role="group" aria-label="出现位置与选项">
            {SCOPES.map((scope) => (
              <label className="check" key={scope.value}>
                <input
                  type="checkbox"
                  value={scope.value}
                  checked={scopes.includes(scope.value)}
                  onChange={(e) =>
                    setScopes((prev) =>
                      e.target.checked ? [...prev, scope.value] : prev.filter((s) => s !== scope.value)
                    )
                  }
                />
                {scope.label}
              </label>
            ))}
            <label className="check">
              <input type="checkbox" checked={multi} onChange={(e) => setMulti(e.target.checked)} />
              支持多选
            </label>
            {/* 引号只属于「复制路径」，其他项没这一格 */}
            {isPath && (
              <label className="check">
                <input type="checkbox" checked={quoted} onChange={(e) => setQuoted(e.target.checked)} />
                加双引号
              </label>
            )}
          </div>
          <p className="err err--flat" role="alert">
            {errors.scope}
          </p>
        </div>

        <div className="dlg__foot">
          <button className="btn btn--ghost" type="button" onClick={() => ref.current?.close()}>
            取消
          </button>
          <button className="btn btn--primary" type="submit">
            保存
          </button>
        </div>
      </form>
    </dialog>
  );
}
