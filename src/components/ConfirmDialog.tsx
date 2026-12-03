import { useEffect, useRef } from "react";

interface Props {
  text: string;
  onClose: () => void;
  onConfirm: () => void;
}

export function ConfirmDialog({ text, onClose, onConfirm }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const dlg = ref.current;
    if (!dlg || dlg.open) return;
    dlg.showModal();
    // 破坏性操作：默认焦点落在「取消」上，回车不会误删
    cancelRef.current?.focus();
  }, []);

  return (
    <dialog ref={ref} aria-labelledby="dlg-confirm-title" onClose={onClose}>
      <div className="dlg__head">
        <h2 id="dlg-confirm-title">确定移除？</h2>
      </div>
      <div className="dlg__body">
        <p className="dlg__text">{text}</p>
        <p className="dlg__note">会从磁盘上删掉这条，不能撤销。</p>
      </div>
      <div className="dlg__foot">
        <button className="btn btn--ghost" type="button" ref={cancelRef} onClick={() => ref.current?.close()}>
          取消
        </button>
        <button
          className="btn btn--danger"
          type="button"
          onClick={() => {
            ref.current?.close();
            onConfirm();
          }}
        >
          移除
        </button>
      </div>
    </dialog>
  );
}
