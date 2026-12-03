import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import type { UpdateInfo, UpdateProgress } from "../lib/types";

interface Props {
  info: UpdateInfo;
  onClose: () => void;
}

/** 字节数 → 人看的 MB / KB */
function sizeText(bytes: number): string {
  if (!bytes) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/**
 * 更新流程：说明 → 下载（带进度）→ 校验 → 重启。
 *
 * 真正干活的都在 Rust 侧（`update.rs`）：下载到程序目录、逐个文件算 sha256、起替换器等
 * 本进程退出再换位。这里只负责把进度画出来，以及在换位前**主动退出** —— 替换器要换的是
 * 正在运行的 exe，界面不退出它就没法动。
 *
 * 一旦点了「下载并重启」就不给取消：那一刻起文件已经落在程序目录里，中途关掉只会留下
 * 半套 `.new.*`（下次启动会被 `cleanup_leftovers` 清掉，但用户会以为更新没发生）。
 */
export function UpdateDialog({ info, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    const dlg = ref.current;
    if (!dlg || dlg.open) return;
    dlg.showModal();
  }, []);

  const percent =
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.copied / progress.total) * 100))
      : null;

  const phaseText = (() => {
    if (!busy) return "";
    if (!progress) return "正在连接更新通道…";
    if (progress.phase === "verify") return "正在校验下载结果…";
    if (progress.phase === "launch") return "正在退出并替换文件…";
    return percent === null ? `已下载 ${sizeText(progress.copied)}` : `正在下载 ${percent}%`;
  })();

  const install = async () => {
    setBusy(true);
    setError("");
    const off = api.onUpdateProgress(setProgress);
    try {
      const version = await api.installUpdate();
      setProgress({ phase: "launch", copied: info.size, total: info.size });
      // 替换器已经起来在等本进程退出；这里必须真的退，否则它永远等不到
      void version;
      await api.quitApp();
    } catch (err) {
      off();
      setBusy(false);
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <dialog ref={ref} aria-labelledby="dlg-update-title" onClose={onClose}>
      <div className="dlg__head">
        <h2 id="dlg-update-title">有新版本 {info.version}</h2>
      </div>
      <div className="dlg__body">
        <p className="dlg__text">
          {info.notes || `从 ${info.current} 更新到 ${info.version}。`}
        </p>

        <dl className="upd__meta">
          <dt>当前版本</dt>
          <dd>{info.current}</dd>
          <dt>新版本</dt>
          <dd>{info.version}</dd>
          {info.size > 0 && (
            <>
              <dt>下载大小</dt>
              <dd>{sizeText(info.size)}</dd>
            </>
          )}
        </dl>

        {busy && (
          <div className="upd__prog" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? 0} aria-label="更新下载进度">
            <div className="upd__track">
              <div className="upd__bar" style={{ width: `${percent ?? 8}%` }} />
            </div>
            <span className="upd__phase">{phaseText}</span>
          </div>
        )}

        {error && <p className="dlg__note" style={{ color: "var(--color-bad)" }}>{error}</p>}

        <p className="dlg__note">
          会替换程序目录里的 <code>zokey.exe</code> 与 <code>zokey_shell_ext.dll</code>，
          <code>menu.json</code>、图标与发送到设置都不动。完成后程序会自动重新打开。
        </p>
      </div>
      <div className="dlg__foot">
        <button className="btn btn--ghost" type="button" disabled={busy} onClick={() => ref.current?.close()}>
          稍后
        </button>
        <button className="btn btn--primary" type="button" disabled={busy} onClick={() => void install()}>
          {error ? "重试" : busy ? "正在更新…" : "下载并重启"}
        </button>
      </div>
    </dialog>
  );
}
