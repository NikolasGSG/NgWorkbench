import { useState } from 'react';
import {
  guardPrompt,
  type GuardChoice,
  type PendingGuard,
  type SaveResult,
} from '../../workspace/close-guard';
import { EditorDialog } from './EditorDialog';

interface UnsavedChangesDialogProps {
  pending: PendingGuard;
  onResolve: (choice: GuardChoice) => Promise<SaveResult>;
}

/// One shared Save / Discard / Cancel dialog for a dirty container tab. A
/// failed save keeps the dialog open with the error and the text intact.
export function UnsavedChangesDialog({ pending, onResolve }: UnsavedChangesDialogProps) {
  const [busy, setBusy] = useState<GuardChoice | null>(null);
  const [error, setError] = useState<string | null>(null);
  const prompt = guardPrompt(pending.action, pending.title);

  const choose = async (choice: GuardChoice) => {
    if (busy !== null) return;
    setError(null);
    setBusy(choice);
    try {
      const result = await onResolve(choice);
      if (!result.ok) {
        setError(result.error ?? 'Could not save the changes.');
        setBusy(null);
      }
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : 'Could not save the changes.');
      setBusy(null);
    }
  };

  return (
    <EditorDialog
      title={prompt.title}
      role="alertdialog"
      busy={busy !== null}
      onClose={() => {
        void choose('cancel');
      }}
    >
      <p className="editor-dialog__message">{prompt.message}</p>
      {error !== null ? (
        <p className="error-text" role="alert">
          {error}
        </p>
      ) : null}
      <div className="editor-dialog__actions">
        <button
          type="button"
          className="create-studio__btn"
          disabled={busy !== null}
          onClick={() => void choose('save')}
        >
          {busy === 'save' ? 'Saving…' : 'Save'}
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--danger"
          disabled={busy !== null}
          onClick={() => void choose('discard')}
        >
          Discard
        </button>
        <button
          type="button"
          className="create-studio__btn"
          disabled={busy !== null}
          onClick={() => void choose('cancel')}
        >
          Cancel
        </button>
      </div>
    </EditorDialog>
  );
}
