import type { ReactNode } from 'react';

interface EditorProblemProps {
  problem: string;
  children: ReactNode;
}

/// Shared "this file cannot be rewritten safely" panel for the plain-text
/// editors. Shown instead of the editor; the shell stays clean and Save stays
/// disabled because no change is ever reported.
export function EditorProblem({ problem, children }: EditorProblemProps) {
  return (
    <div className="editor-frame__problem" role="alert">
      <p>{problem}</p>
      <p className="create-studio__hint">{children}</p>
    </div>
  );
}
