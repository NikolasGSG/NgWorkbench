interface StatusBarProps {
  position: string;
  detail?: string | null;
  bytes: string;
  saved: string;
  dirty?: boolean;
}

/// Shared editor status bar (E1): position and context detail on the left,
/// byte size and saved state/time on the right. Labels are formatted by the
/// pure `editor-status` helpers so the rules stay testable.
export function StatusBar({ position, detail = null, bytes, saved, dirty = false }: StatusBarProps) {
  return (
    <footer className="editor-statusbar" aria-label="Editor status">
      <span className="editor-statusbar__position">{position}</span>
      {detail !== null && detail !== '' ? (
        <span className="editor-statusbar__detail">{detail}</span>
      ) : null}
      <span className="editor-statusbar__spacer" />
      <span className="editor-statusbar__bytes">{bytes}</span>
      <span
        className={
          dirty
            ? 'editor-statusbar__saved editor-statusbar__saved--dirty'
            : 'editor-statusbar__saved'
        }
      >
        {saved}
      </span>
    </footer>
  );
}
