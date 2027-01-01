import type { ReactNode } from 'react';

interface EmptyStateProps {
  title: string;
  children?: ReactNode;
  action?: ReactNode;
}

/// Small shared empty-state block: a short title, one hint line, and an
/// optional action button. Used for loading, missing-file, empty-deck,
/// empty-sheet, and empty-canvas states.
export function EmptyState({ title, children, action }: EmptyStateProps) {
  return (
    <div className="editor-empty">
      <p className="editor-empty__title">{title}</p>
      {children !== undefined && children !== null ? (
        <p className="editor-empty__hint">{children}</p>
      ) : null}
      {action !== undefined && action !== null ? (
        <div className="editor-empty__action">{action}</div>
      ) : null}
    </div>
  );
}
