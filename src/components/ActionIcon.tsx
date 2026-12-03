/**
 * 动作图标：和右键菜单里那套 .ico 是同一份图形。
 *
 * 菜单用的是编译进 exe 的 ico 文件，这里用同源的 SVG 画 —— 同一套配色、同一套字形，
 * 界面里和资源管理器里看起来才是同一个东西。
 */

const TINTS: Record<string, [string, string]> = {
  "copy-name": ["#8f9bff", "#141824"],
  "copy-path": ["#c3a0ff", "#1b1526"],
  duplicate: ["#f2949b", "#2a1216"],
  "open-terminal": ["#6fdb9f", "#10231a"],
  collect: ["#f7ba4d", "#241d10"],
  "send-to-start": ["#5ccfe0", "#0d2026"],
  scatter: ["#8e97a8", "#14171c"],
  unblock: ["#8fb8e8", "#0f1a26"],
  custom: ["#7b8496", "#111318"]
};

/**
 * 应用标记：深色方块 + 琥珀色钥匙（Z 形钥柄 + 圆环 + 齿）。
 * 和 app 图标、菜单里「打开佐键」那一项是同一份图形。
 */
function KeyMark({ size }: { size: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <rect x="0.5" y="0.5" width="23" height="23" rx="5.2" fill="#1c1e22" stroke="#3d434d" />
      <g
        transform="translate(0.8 1.9) scale(0.38)"
        fill="none"
        stroke="#f7ba4d"
        strokeWidth="5"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M17 17h11l-11 12h11" />
        <path d="M28 23h9a5 5 0 0 1 0 10h-2.6" />
        <path d="M34.4 29v8" strokeWidth="3.8" />
      </g>
    </svg>
  );
}

/**
 * 24 网格上的字形，和 icons 生成脚本里的一一对应。
 *
 * 收成函数是因为有的字形要拿底色填一块、盖掉后画的交叉线（比如「建副本」后面那张纸）。
 */
const GLYPHS: Record<string, (bg: string) => React.ReactNode> = {
  "copy-name": () => (
    <>
      <rect x="5.4" y="3.4" width="13.2" height="17.2" rx="2.4" />
      <path d="M9 9.4h6M9 13.4h6M9 17.4h3.6" />
    </>
  ),
  "copy-path": () => (
    <>
      <path d="M4.2 18.6v-4.4a2 2 0 0 1 2-2h8" />
      <path d="M12.6 9.6l3.2 2.6-3.2 2.6" />
      <circle cx="4.2" cy="19" r="2" fill="currentColor" stroke="none" />
    </>
  ),
  // 两张错开的纸：后面那张先画，前面这张用底色盖住交叉线
  duplicate: (bg) => (
    <>
      <rect x="9.4" y="3.4" width="10.4" height="13" rx="2.2" />
      <rect x="4.2" y="7.6" width="10.4" height="13" rx="2.2" fill={bg} />
    </>
  ),
  "open-terminal": () => (
    <>
      <rect x="3.4" y="5" width="17.2" height="14" rx="2.2" />
      <path d="M8 10.4l2.6 2.1-2.6 2.1" />
      <path d="M13 14.6h3.6" />
    </>
  ),
  collect: () => (
    <>
      <path d="M2.8 14.6V11a2 2 0 0 1 2-2h4.6l2.2 2.2h7.6a2 2 0 0 1 2 2v4.4a2 2 0 0 1-2 2H4.8a2 2 0 0 1-2-2z" />
      <path d="M12 2.2v6.2M9.2 5.8 12 8.6 14.8 5.8" />
    </>
  ),
  scatter: () => (
    <>
      <path d="M2.8 14.6V11a2 2 0 0 1 2-2h4.6l2.2 2.2h7.6a2 2 0 0 1 2 2v4.4a2 2 0 0 1-2 2H4.8a2 2 0 0 1-2-2z" />
      <path d="M12 14V3.2M9.2 6 12 3.2 14.8 6" />
    </>
  ),
  // 一块竖长的面板 + 一支指进面板的箭头：东西被「放进去」
  "send-to-start": () => (
    <>
      <rect x="11.4" y="3.6" width="9.2" height="16.8" rx="2.4" />
      <path d="M3.4 12h6.8" />
      <path d="M7.4 9.2 10.4 12 7.4 14.8" />
    </>
  ),
  // 锁梁右边留一道豁口：开着的那一侧才叫「解除」
  unblock: () => (
    <>
      <rect x="4.4" y="10.6" width="14.4" height="9.8" rx="2.4" />
      <path d="M7.4 10.6V8.2a4.2 4.2 0 0 1 8.4 0v1" />
      <path d="M11.6 15.2v2.6" />
    </>
  ),
  custom: () => (
    <>
      <path d="M6.4 9.2l3.4 2.8-3.4 2.8" />
      <path d="M12.6 15h5" />
      <path d="M6.4 4.6h11.2" />
    </>
  )
};

export function ActionIcon({ action, size = 18 }: { action: string | null; size?: number }) {
  // 「打开佐键」不是动作，是应用本身，用它自己的标记
  if (action === "zokey") return <KeyMark size={size} />;
  const key = action && TINTS[action] ? action : "custom";
  const [bg, ink] = TINTS[key];
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      <rect width="24" height="24" rx="5.2" fill={bg} />
      <g
        transform="translate(3.6 3.6) scale(0.7)"
        fill="none"
        stroke={ink}
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
        color={ink}
      >
        {GLYPHS[key](bg)}
      </g>
    </svg>
  );
}

/** 标题栏左边那枚应用标记：和 app 图标同一份图形 */
export function AppMark({ size = 20 }: { size?: number }) {
  return <KeyMark size={size} />;
}
