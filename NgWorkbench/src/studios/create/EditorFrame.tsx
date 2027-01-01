import type { ReactNode } from 'react';
import type { EditorShortcut } from './container-format';
import { EditorDialog } from './EditorDialog';

interface EditorFrameProps {
  title: string;
  kindLabel: string;
  editorLabel: string;
  relativePath: string;
  dirty: boolean;
  saving: boolean;
  focusMode: boolean;
  readOnly?: boolean;
  pinned?: boolean;
  pinError?: string | null;
  controlsDisabled?: boolean;
  settingsDisabled?: boolean;
  settingsOpen: boolean;
  historyOpen?: boolean;
  activityOpen?: boolean;
  shortcutsOpen?: boolean;
  onSettings: () => void;
  onHistory?: () => void;
  onActivity?: () => void;
  onTogglePin?: () => void;
  onToggleReadOnly?: () => void;
  onOpenShortcuts?: () => void;
  onCloseShortcuts?: () => void;
  shortcuts: EditorShortcut[];
  error: string | null;
  errorHint?: ReactNode;
  notice: string | null;
  banner?: ReactNode;
  statusBar: ReactNode;
  onBack: () => void;
  onSave: () => void;
  onDiscard: () => void;
  onReload: () => void;
  onToggleFocus: () => void;
  children: ReactNode;
}

/// Shared frame for the four Create studio editors (E1): header with dirty
/// state and path, a fixed control order, one notice/error region, the editor
/// body, and the shared status bar. Dialogs (shortcuts and unsaved changes)
/// render inside the frame.
export function EditorFrame({
  title,
  kindLabel,
  editorLabel,
  relativePath,
  dirty,
  saving,
  focusMode,
  readOnly = false,
  pinned = false,
  pinError = null,
  controlsDisabled = false,
  settingsDisabled = false,
  settingsOpen,
  historyOpen = false,
  activityOpen = false,
  shortcutsOpen = false,
  onSettings,
  onHistory,
  onActivity,
  onTogglePin,
  onToggleReadOnly,
  onOpenShortcuts,
  onCloseShortcuts,
  shortcuts,
  error,
  errorHint = null,
  notice,
  banner = null,
  statusBar,
  onBack,
  onSave,
  onDiscard,
  onReload,
  onToggleFocus,
  children,
}: EditorFrameProps) {
  return (
    <section
      className={focusMode ? 'editor-frame editor-frame--focus' : 'editor-frame'}
      aria-label={editorLabel === '' ? 'Container editor' : editorLabel}
    >
      <header className="editor-frame__header">
        <div className="editor-frame__heading">
          <h2 className="editor-frame__title">{title}</h2>
          {kindLabel !== '' ? <span className="create-studio__kind">{kindLabel}</span> : null}
          {editorLabel !== '' ? (
            <span className="editor-frame__kind-label">{editorLabel}</span>
          ) : null}
          <span
            className={
              dirty ? 'editor-frame__state editor-frame__state--dirty' : 'editor-frame__state'
            }
          >
            {readOnly ? 'Read-only' : dirty ? 'Unsaved changes' : 'All changes saved'}
          </span>
        </div>
        {relativePath !== '' ? <p className="editor-frame__path">{relativePath}</p> : null}
      </header>

      <div className="editor-frame__toolbar" role="toolbar" aria-label="Editor controls">
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onBack}
          title="Close this tab (asks before discarding unsaved changes)"
        >
          Back
        </button>
        <span className="editor-frame__spacer" />
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onHistory}
          aria-haspopup="dialog"
          aria-expanded={historyOpen}
          disabled={controlsDisabled || onHistory === undefined}
          title="Show saved versions, compare, and restore one"
        >
          History
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onActivity}
          aria-haspopup="dialog"
          aria-expanded={activityOpen}
          disabled={controlsDisabled || onActivity === undefined}
          title="Show saves, backups, restores, drafts, and outside changes"
        >
          Activity
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onTogglePin}
          aria-pressed={pinned}
          disabled={controlsDisabled || onTogglePin === undefined}
          title={
            pinned
              ? 'Unpin this container from Create Pinned and quick open'
              : 'Pin this container to the top of Create and quick open'
          }
        >
          {pinned ? 'Unpin' : 'Pin'}
        </button>
        {pinError !== null ? (
          <span className="create-studio__hint" role="alert">
            {pinError}
          </span>
        ) : null}
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onToggleReadOnly}
          aria-pressed={readOnly}
          disabled={controlsDisabled || onToggleReadOnly === undefined}
          title={
            readOnly
              ? 'Turn Read-only off to edit and save again'
              : 'Turn Read-only on to lock edits, drafts, and saving'
          }
        >
          Read-only
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onToggleFocus}
          aria-pressed={focusMode}
          disabled={controlsDisabled}
          title={
            focusMode
              ? 'Exit Focus mode and show the shell again (Esc)'
              : 'Hide the shell and use the full window for editing'
          }
        >
          {focusMode ? 'Exit focus' : 'Focus'}
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onSettings}
          aria-haspopup="dialog"
          aria-expanded={settingsOpen}
          disabled={controlsDisabled || settingsDisabled}
          title="Open settings for this editor"
        >
          Settings
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onOpenShortcuts}
          aria-haspopup="dialog"
          disabled={
            controlsDisabled || shortcuts.length === 0 || onOpenShortcuts === undefined
          }
          title="Show keyboard shortcuts for this editor"
        >
          Shortcuts
        </button>
      </div>

      <div className="editor-frame__toolbar" role="group" aria-label="Save and file actions">
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onSave}
          disabled={!dirty || saving || readOnly || controlsDisabled}
          title={readOnly ? 'Read-only is on' : 'Save changes (⌘/Ctrl+S)'}
        >
          {saving ? 'Saving…' : 'Save'}
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onDiscard}
          disabled={!dirty || saving || readOnly || controlsDisabled}
          title={
            readOnly
              ? 'Read-only is on'
              : 'Throw away unsaved changes and restore the saved text'
          }
        >
          Discard changes
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={onReload}
          disabled={saving || readOnly || controlsDisabled}
          title={
            readOnly
              ? 'Read-only is on'
              : 'Reload the file from disk (asks before discarding unsaved changes)'
          }
        >
          Reload from disk
        </button>
      </div>

      <div className="editor-frame__messages">
        {readOnly ? (
          <p role="status" className="editor-frame__readonly">
            Read-only is on. Edits, drafts, and Save are off. Turn Read-only off to edit and
            save.
          </p>
        ) : null}
        {error !== null ? (
          <div className="editor-frame__problem" role="alert">
            <p>{error}</p>
            {errorHint}
          </div>
        ) : null}
        {notice !== null ? (
          <p role="status" className="editor-frame__notice">
            {notice}
          </p>
        ) : null}
      </div>

      {banner}

      {children}

      {statusBar}

      {shortcutsOpen && onCloseShortcuts !== undefined ? (
        <EditorDialog title="Keyboard shortcuts" onClose={onCloseShortcuts}>
          {shortcuts.length === 0 ? (
            <p className="editor-dialog__message">No shortcuts for this editor.</p>
          ) : (
            <ul className="editor-dialog__shortcuts">
              {shortcuts.map((shortcut) => (
                <li key={`${shortcut.keys}-${shortcut.label}`}>
                  <kbd>{shortcut.keys}</kbd>
                  <span>{shortcut.label}</span>
                </li>
              ))}
            </ul>
          )}
        </EditorDialog>
      ) : null}
    </section>
  );
}
