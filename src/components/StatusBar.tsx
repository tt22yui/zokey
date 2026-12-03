interface Props {
  text: string;
  error: boolean;
  path: string;
}

export function StatusBar({ text, error, path }: Props) {
  return (
    <footer className="statusbar">
      <span id="status-msg" style={error ? { color: "var(--color-bad)" } : undefined}>
        {text}
      </span>
      <span className="statusbar__path" id="status-path">
        {path}
      </span>
    </footer>
  );
}
