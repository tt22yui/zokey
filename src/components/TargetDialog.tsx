import { useEffect, useRef, useState } from "react";

interface Props {
  onClose: () => void;
  onSave: (name: string, target: string) => void;
}

export function TargetDialog({ onClose, onSave }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  const [name, setName] = useState("");
  const [target, setTarget] = useState("");
  const [errors, setErrors] = useState<{ name?: string; target?: string }>({});

  useEffect(() => {
    const dlg = ref.current;
    if (!dlg || dlg.open) return;
    dlg.showModal();
    // 同 ItemDialog：焦点给第一个输入框，不要落在关闭按钮上
    nameRef.current?.focus();
  }, []);

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const next: typeof errors = {};
    if (!name.trim()) next.name = "请填写名称。";
    if (!target.trim()) next.target = "请填写目标路径。";
    setErrors(next);
    if (Object.keys(next).length > 0) return;
    onSave(name.trim(), target.trim());
  };

  return (
    <dialog ref={ref} aria-labelledby="dlg-target-title" onClose={onClose}>
      <form method="dialog" onSubmit={submit}>
        <div className="dlg__head">
          <h2 id="dlg-target-title">添加发送到目标</h2>
          <button className="iconbtn" type="button" onClick={() => ref.current?.close()} aria-label="关闭">
            <svg width="14" height="14" aria-hidden="true">
              <use href="#i-x" />
            </svg>
          </button>
        </div>

        <div className="dlg__body">
          <div className="field">
            <label htmlFor="nt-name">名称</label>
            <input
              className="input"
              id="nt-name"
              ref={nameRef}
              type="text"
              maxLength={20}
              placeholder="例如：备份到 NAS"
              autoComplete="off"
              value={name}
              aria-invalid={Boolean(errors.name)}
              onChange={(e) => setName(e.target.value)}
            />
          </div>
          <p className="err" role="alert">
            {errors.name}
          </p>

          <div className="field">
            <label htmlFor="nt-path">目标</label>
            <input
              className="input input--mono"
              id="nt-path"
              type="text"
              placeholder="D:\Backup 或 C:\Tools\app.exe"
              autoComplete="off"
              spellCheck={false}
              value={target}
              aria-invalid={Boolean(errors.target)}
              onChange={(e) => setTarget(e.target.value)}
            />
          </div>
          <p className="err" role="alert">
            {errors.target}
          </p>

          <p className="dlg__note">会在 shell:sendto 目录里创建一个指向该路径的快捷方式。</p>
        </div>

        <div className="dlg__foot">
          <button className="btn btn--ghost" type="button" onClick={() => ref.current?.close()}>
            取消
          </button>
          <button className="btn btn--primary" type="submit">
            添加
          </button>
        </div>
      </form>
    </dialog>
  );
}
