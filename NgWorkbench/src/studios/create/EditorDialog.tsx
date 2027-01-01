import {
  useEffect,
  useId,
  useRef,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from 'react';

interface EditorDialogProps {
  title: string;
  children: ReactNode;
  onClose: () => void;
  busy?: boolean;
  role?: 'dialog' | 'alertdialog';
}

const FOCUSABLE_SELECTOR =
  'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], [tabindex]:not([tabindex="-1"])';

/// Shared modal dialog for the editor frame (E1). Traps Tab inside the panel,
/// closes on Esc unless busy, closes on a backdrop click, and restores focus
/// to the control that opened it.
export function EditorDialog({
  title,
  children,
  onClose,
  busy = false,
  role = 'dialog',
}: EditorDialogProps) {
  const titleId = useId();
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const busyRef = useRef(busy);
  busyRef.current = busy;

  useEffect(() => {
    const previous =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialogRef.current?.focus();
    // Esc is caught on the window in the capture phase, so it still reaches
    // the dialog when focus moved to the page body and never reaches the
    // shell shortcuts or Focus-mode handlers underneath the modal.
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      if (!busyRef.current) closeRef.current();
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      if (previous !== null && document.contains(previous)) previous.focus();
    };
  }, []);

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key !== 'Tab') return;
    const root = dialogRef.current;
    if (root === null) return;
    const focusables = Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
    if (focusables.length === 0) {
      event.preventDefault();
      root.focus();
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;
    if (event.shiftKey && (active === first || active === root)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
  };

  return (
    <div
      className="overlay"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) closeRef.current();
      }}
    >
      <div
        ref={dialogRef}
        className="editor-dialog"
        role={role}
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={handleKeyDown}
      >
        <header className="editor-dialog__header">
          <h2 id={titleId} className="editor-dialog__title">
            {title}
          </h2>
          <button
            type="button"
            className="editor-dialog__close"
            aria-label="Close dialog"
            onClick={() => {
              if (!busy) closeRef.current();
            }}
            disabled={busy}
          >
            ×
          </button>
        </header>
        <div className="editor-dialog__body">{children}</div>
      </div>
    </div>
  );
}
