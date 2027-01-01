import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type {
  ContainerConflict,
  ContainerContent,
  ContainerDiskState,
  ContainerDraft,
  ContainerLibrary,
  ContainerVersionInfo,
  SaveOutcome,
} from '../../core-api/types';
import type { SaveResult } from '../../workspace/close-guard';
import { useWorkspace } from '../../workspace/context';
import { ActivityPanel } from './ActivityPanel';
import { CanvasEditor } from './CanvasEditor';
import { ConflictView } from './ConflictView';
import { HistoryPanel } from './HistoryPanel';
import { DocumentEditor } from './DocumentEditor';
import { DraftRecoveryBanner } from './DraftRecovery';
import { EditorDialog } from './EditorDialog';
import { EditorFrame } from './EditorFrame';
import { EditorSettingsPanel } from './EditorSettingsPanel';
import { EmptyState } from './EmptyState';
import { SlidesEditor } from './SlidesEditor';
import { SpreadsheetEditor } from './SpreadsheetEditor';
import { StatusBar } from './StatusBar';
import { editorLabel, formatBytes, kindLabel } from './container-format';
import {
  READ_ONLY_SAVE_ERROR,
  editorCommands,
  editorShortcutSheet,
  type EditorCommandId,
} from './editor-commands';
import { editorByteOverage, overLimitMessage } from './editor-input';
import {
  classifyDrafts,
  conflictActionAvailability,
  conflictSummary,
  draftIsStale,
  draftWindowLabel,
  nextDraftDelayMs,
  orderedDrafts,
  readOnlyEffect,
  recoveryNeedsConfirm,
} from './editor-session';
import {
  defaultEditorSettings,
  effectiveSaveText,
  parseStoredEditorSettings,
  type CanvasSettings,
  type DocumentSettings,
  type EditorSettings,
  type EditorSettingsPayload,
  type SlidesSettings,
  type SpreadsheetSettings,
} from './editor-settings';
import {
  contentByteLabel,
  formatPositionLabel,
  formatSavedAt,
  savedStateLabel,
  type EditorStatus,
} from './editor-status';
import { formatVersionTime, versionTitle } from './editor-versions';
import { locateMatch, type EditorJumpRequest } from './editor-search-location';

interface ContainerEditorProps {
  containerId: string;
}

/// Built-in editor host for one Create studio container tab (E1). The shared
/// EditorFrame shows the header, controls, notices/errors, banners, and
/// status bar. The editor registers a dirty guard with the workspace so
/// closing the tab, switching tabs, or leaving the studio asks Save / Discard
/// / Cancel first. Per-window drafts live under app data (E3): autosave after
/// 1.5 s idle and at least every configured interval, a recovery banner on
/// open with Recover / Compare / Discard, and draft cleanup on Save/Discard.
export function ContainerEditor({ containerId }: ContainerEditorProps) {
  const {
    label: windowLabel,
    closeTab,
    openArtifact,
    registerTabTitle,
    registerEditorGuard,
    pendingGuard,
    pendingJump,
    clearPendingJump,
    focusMode,
    setFocusMode,
    toggleFocusMode,
    registerCommands,
  } = useWorkspace();
  const tabRef = useMemo(
    () => ({ entity_type: 'container', entity_id: containerId }),
    [containerId],
  );
  const [doc, setDoc] = useState<ContainerContent | null>(null);
  const [text, setText] = useState('');
  const [savedText, setSavedText] = useState('');
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [readOnly, setReadOnly] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [pinError, setPinError] = useState<string | null>(null);
  const recordedOpenRef = useRef(false);
  const [findSignal, setFindSignal] = useState(0);
  const [jumpRequest, setJumpRequest] = useState<EditorJumpRequest | null>(null);
  const [confirm, setConfirm] = useState<'discard' | 'reload' | null>(null);
  const [status, setStatus] = useState<EditorStatus | null>(null);
  const [settings, setSettings] = useState<EditorSettings | null>(null);
  const [settingsInvalid, setSettingsInvalid] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsError, setSettingsError] = useState<string | null>(null);
  const [settingsBusy, setSettingsBusy] = useState(false);
  const [drafts, setDrafts] = useState<ContainerDraft[]>([]);
  const [draftNotice, setDraftNotice] = useState<string | null>(null);
  const [draftSavedAt, setDraftSavedAt] = useState<number | null>(null);
  const [draftWarning, setDraftWarning] = useState<string | null>(null);
  const [recoveryBusy, setRecoveryBusy] = useState(false);
  const [compareDraft, setCompareDraft] = useState<ContainerDraft | null>(null);
  const [compareDisk, setCompareDisk] = useState<ContainerDiskState | null>(null);
  const [pendingRecover, setPendingRecover] = useState<ContainerDraft | null>(null);
  const [conflict, setConflict] = useState<ContainerConflict | null>(null);
  const [conflictStep, setConflictStep] = useState<'reload' | 'overwrite' | 'recreate' | null>(
    null,
  );
  const [conflictError, setConflictError] = useState<string | null>(null);
  const [conflictBusy, setConflictBusy] = useState(false);
  const [restoreConflict, setRestoreConflict] = useState<{
    version: ContainerVersionInfo;
    content: string;
  } | null>(null);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [activityOpen, setActivityOpen] = useState(false);
  const [historyBusy, setHistoryBusy] = useState(false);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const textRef = useRef('');
  const docRef = useRef<ContainerContent | null>(null);
  const dirtyRef = useRef(false);
  const readOnlyRef = useRef(false);
  readOnlyRef.current = readOnly;
  const commandActionsRef = useRef<Partial<Record<EditorCommandId, () => void>>>({});
  const savePromiseRef = useRef<Promise<SaveResult> | null>(null);
  const settingsRef = useRef<EditorSettings | null>(null);
  const settingsSeqRef = useRef(0);
  const baseRef = useRef<{ mtime: number | null; size: number | null }>({
    mtime: null,
    size: null,
  });
  const lastEditAtRef = useRef(0);
  const firstEditAtRef = useRef<number | null>(null);
  const lastDraftAtRef = useRef<number | null>(null);
  const draftsRef = useRef<ContainerDraft[]>([]);
  draftsRef.current = drafts;
  const windowLabelRef = useRef(windowLabel);
  windowLabelRef.current = windowLabel;
  const draftQueueRef = useRef<Promise<void>>(Promise.resolve());
  const bannerRef = useRef<HTMLDivElement | null>(null);
  const hadDraftsRef = useRef(false);

  const dirty = doc !== null && text !== savedText;
  dirtyRef.current = dirty;

  const clearDraftForWindow = useCallback(
    async (targetWindow: string): Promise<void> => {
      try {
        await command<void>('discard_container_draft', {
          containerId,
          windowLabel: targetWindow,
        });
      } catch {
        // Draft cleanup is not fatal; a stale draft may reappear on next open.
      }
      const next = draftsRef.current.filter((d) => d.windowLabel !== targetWindow);
      draftsRef.current = next;
      setDrafts(next);
    },
    [containerId],
  );

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    setNotice(null);
    setStatus(null);
    setDraftNotice(null);
    setDraftSavedAt(null);
    setDraftWarning(null);
    setConflict(null);
    setConflictStep(null);
    setConflictError(null);
    setRestoreConflict(null);
    setHistoryBusy(false);
    setHistoryError(null);
    setReadOnly(false);
    setShortcutsOpen(false);
    setFindSignal(0);
    setJumpRequest(null);
    setCompareDraft(null);
    setCompareDisk(null);
    firstEditAtRef.current = null;
    draftsRef.current = [];
    setDrafts([]);
    try {
      const loaded = await command<ContainerContent>('read_container_content', {
        id: containerId,
      });
      docRef.current = loaded;
      textRef.current = loaded.content;
      baseRef.current = { mtime: loaded.mtime, size: loaded.size_bytes };
      lastDraftAtRef.current = null;
      setDoc(loaded);
      setText(loaded.content);
      setSavedText(loaded.content);
      setReloadKey((k) => k + 1);
      try {
        const found = await command<ContainerDraft[]>('list_container_drafts', {
          containerId,
        });
        const view = classifyDrafts(found, loaded.content, windowLabel);
        // A draft equal to the file on disk needs no banner: clear it.
        for (const equal of view.autoClear) {
          void command<void>('discard_container_draft', {
            containerId,
            windowLabel: equal.windowLabel,
          }).catch(() => undefined);
        }
        const kept = orderedDrafts(view);
        draftsRef.current = kept;
        setDrafts(kept);
      } catch {
        draftsRef.current = [];
        setDrafts([]);
      }
    } catch (err: unknown) {
      docRef.current = null;
      setDoc(null);
      setError(errorMessage(err));
      // Even when the file is missing or unreadable, list drafts so the
      // error state can still offer recovery.
      try {
        const found = await command<ContainerDraft[]>('list_container_drafts', {
          containerId,
        });
        const view = classifyDrafts(found, null, windowLabel);
        const kept = orderedDrafts(view);
        draftsRef.current = kept;
        setDrafts(kept);
      } catch {
        draftsRef.current = [];
        setDrafts([]);
      }
    } finally {
      setLoading(false);
    }
  }, [containerId, windowLabel]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (doc !== null) registerTabTitle(tabRef, doc.title);
  }, [doc, tabRef, registerTabTitle]);

  // Library facts (E8): opening this tab records the container once; the pin
  // state is read from the library so the toggle matches the Create list.
  useEffect(() => {
    // One open records once, even when StrictMode re-runs mount effects.
    if (recordedOpenRef.current) return;
    recordedOpenRef.current = true;
    void command<void>('record_container_opened', {
      id: containerId,
      windowLabel,
    }).catch(() => undefined);
  }, [containerId, windowLabel]);
  useEffect(() => {
    let cancelled = false;
    void command<ContainerLibrary>('list_container_library', { projectId: null })
      .then((lib) => {
        if (!cancelled) {
          setPinned(lib.entries.some((e) => e.container.id === containerId && e.pinned));
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [containerId]);
  // Pin feedback has its own slot so a pin action never clears or overwrites a
  // document load/save error or notice.
  const togglePin = useCallback(async () => {
    setPinError(null);
    try {
      await command<void>('set_container_pinned', { id: containerId, pinned: !pinned });
      setPinned((value) => !value);
    } catch (err: unknown) {
      setPinError(errorMessage(err));
    }
  }, [containerId, pinned]);

  // Search jump (E9): resolve the one-shot jump on the loaded text; when the
  // match is gone (file changed since the search), open at the top with a notice.
  useEffect(() => {
    if (pendingJump === null || doc === null) return;
    if (pendingJump.tabKey !== `container:${containerId}`) return;
    const location = locateMatch(
      doc.kind,
      textRef.current,
      pendingJump.query,
      pendingJump.matchIndex,
    );
    if (location === null) {
      setNotice('The match was not found in the file. Opened at the top.');
    } else {
      setJumpRequest({ seq: pendingJump.seq, location });
    }
    clearPendingJump(pendingJump.seq);
  }, [pendingJump, doc, containerId, clearPendingJump]);

  // Per-editor settings live in the app database under editor.settings.<kind>.
  // They load once the kind is known and never touch the project file.
  const docKind = doc?.kind ?? null;
  useEffect(() => {
    if (docKind === null) return;
    let cancelled = false;
    setSettingsError(null);
    void (async () => {
      try {
        const response = await command<EditorSettingsPayload>('get_editor_settings', {
          kind: docKind,
        });
        if (cancelled) return;
        const checked = parseStoredEditorSettings(docKind, response.settings);
        settingsRef.current = checked.settings;
        setSettings(checked.settings);
        setSettingsInvalid(response.invalidStored || checked.invalidStored);
      } catch (err: unknown) {
        if (cancelled) return;
        const fallback = defaultEditorSettings(docKind);
        settingsRef.current = fallback;
        setSettings(fallback);
        setSettingsInvalid(false);
        setSettingsError(errorMessage(err));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [docKind]);

  // One draft write at a time, always reading the latest text and base.
  const writeDraft = useCallback((): Promise<void> => {
    const run = async (): Promise<void> => {
      const currentDoc = docRef.current;
      if (currentDoc === null) return;
      if (readOnlyRef.current) return;
      const currentText = textRef.current;
      if (currentText === currentDoc.content) return;
      const labelNow = windowLabelRef.current;
      // Never overwrite an unresolved draft for this window before the user
      // chooses Recover or Discard, and never write above the editor cap.
      if (draftsRef.current.some((d) => d.windowLabel === labelNow)) return;
      const overage = editorByteOverage(currentText);
      if (overage > 0) {
        setDraftWarning(overLimitMessage(overage));
        return;
      }
      try {
        const saved = await command<ContainerDraft>('save_container_draft', {
          containerId,
          windowLabel: labelNow,
          content: currentText,
          baseMtime: baseRef.current.mtime,
          baseSize: baseRef.current.size,
        });
        lastDraftAtRef.current = saved.savedAt;
        setDraftSavedAt(saved.savedAt);
        setDraftNotice(`Draft saved ${formatSavedAt(saved.savedAt)}.`);
        setDraftWarning(null);
      } catch (err: unknown) {
        setDraftWarning(
          `Draft could not be saved: ${errorMessage(err)}. Your text stays in the editor.`,
        );
      }
    };
    const task = draftQueueRef.current.then(run).catch(() => undefined);
    draftQueueRef.current = task;
    return task;
  }, [containerId]);

  const clearConflict = useCallback(() => {
    setConflict(null);
    setConflictStep(null);
    setConflictError(null);
    setRestoreConflict(null);
  }, []);

  const applySaved = useCallback(
    async (
      saved: ContainerContent,
      rawText: string,
      toSave: string,
      extraNotice?: string,
    ): Promise<SaveResult> => {
      // Anything typed while the save was in flight lives in textRef and in the
      // active editor. Keep it, and keep the editor mounted whenever its text
      // already matches what was saved, so caret, selection, and undo history
      // survive a normal save.
      const currentText = textRef.current;
      docRef.current = saved;
      baseRef.current = { mtime: saved.mtime, size: saved.size_bytes };
      setDoc(saved);
      setSavedText(saved.content);
      const savedLabel = `Saved ${saved.relative_path} (${formatBytes(saved.size_bytes)}).`;
      const noticeText = extraNotice ? `${savedLabel} ${extraNotice}` : savedLabel;
      const currentCanonical = effectiveSaveText(
        saved.kind,
        currentText,
        settingsRef.current ?? defaultEditorSettings(saved.kind),
      );
      if (currentText === saved.content) {
        setText(currentText);
        setNotice(noticeText);
      } else if (currentCanonical === saved.content) {
        // No edits beyond what was saved arrived during the save: show the
        // canonical saved text (for example after trimming trailing spaces).
        textRef.current = saved.content;
        setText(saved.content);
        setReloadKey((k) => k + 1);
        setNotice(noticeText);
      } else if (currentText === rawText && toSave === saved.content) {
        // Same edits, backend normalized the text: show the canonical text.
        textRef.current = saved.content;
        setText(saved.content);
        setReloadKey((k) => k + 1);
        setNotice(noticeText);
      } else {
        // Newer edits arrived during the save; keep the draft for them and
        // let autosave rewrite it with the new base.
        setNotice(`${noticeText} Newer edits are still unsaved.`);
        return { ok: false, error: 'Newer edits are still unsaved.' };
      }
      // Clean: clear this window's draft before reporting success, so an
      // approved window close cannot destroy the window mid-cleanup.
      firstEditAtRef.current = null;
      lastDraftAtRef.current = null;
      setDraftNotice(null);
      setDraftSavedAt(null);
      setDraftWarning(null);
      setError(null);
      await clearDraftForWindow(windowLabelRef.current);
      return { ok: true };
    },
    [clearDraftForWindow],
  );

  const save = useCallback((): Promise<SaveResult> => {
    // A second Save (for example from the guard dialog) joins the in-flight
    // save instead of reporting success before the file is written.
    const inFlight = savePromiseRef.current;
    if (inFlight !== null) return inFlight;
    if (readOnlyRef.current) {
      return Promise.resolve({ ok: false, error: READ_ONLY_SAVE_ERROR });
    }
    const currentDoc = docRef.current;
    if (currentDoc === null || textRef.current === currentDoc.content) {
      return Promise.resolve({ ok: true });
    }
    const rawText = textRef.current;
    const activeSaveSettings = settingsRef.current ?? defaultEditorSettings(currentDoc.kind);
    const toSave = effectiveSaveText(currentDoc.kind, rawText, activeSaveSettings);
    // Send the base the draft was taken from; after recovering a draft this
    // is the original base, so an external change conflicts instead of
    // being overwritten silently.
    const expectedMtime = baseRef.current.mtime;
    const expectedSize = baseRef.current.size;
    setError(null);
    setNotice(null);
    setSaving(true);
    const task = (async (): Promise<SaveResult> => {
      try {
        const outcome = await command<SaveOutcome>('save_container_content', {
          id: containerId,
          content: toSave,
          expectedMtime,
          expectedSize,
          windowLabel: windowLabelRef.current,
        });
        if (outcome.status === 'conflict') {
          // Keep the text and the draft; the conflict view offers the safe
          // resolutions. No file or backup was written.
          setConflict(outcome.conflict);
          setConflictStep(null);
          setConflictError(null);
          const summary = conflictSummary(outcome.conflict);
          setError(`${summary} Your text and draft are kept until you resolve it.`);
          return { ok: false, error: summary, conflict: true };
        }
        return await applySaved(outcome.content, rawText, toSave, outcome.notice);
      } catch (err: unknown) {
        const message = errorMessage(err);
        setError(message);
        return { ok: false, error: message };
      } finally {
        savePromiseRef.current = null;
        setSaving(false);
      }
    })();
    savePromiseRef.current = task;
    return task;
  }, [containerId, applySaved]);

  const keepEditingConflict = () => {
    setError(null);
    clearConflict();
  };

  const confirmReloadConflict = async () => {
    setConflictBusy(true);
    try {
      clearConflict();
      await clearDraftForWindow(windowLabelRef.current);
      await load();
    } finally {
      setConflictBusy(false);
    }
  };

  const currentSavePayload = (): { rawText: string; toSave: string } | null => {
    const currentDoc = docRef.current;
    if (currentDoc === null) return null;
    const rawText = textRef.current;
    const active = settingsRef.current ?? defaultEditorSettings(currentDoc.kind);
    return { rawText, toSave: effectiveSaveText(currentDoc.kind, rawText, active) };
  };

  const resolveOverwrite = async () => {
    if (conflict === null) return;
    const payload = currentSavePayload();
    if (payload === null) return;
    const seenMtime = conflict.disk.mtime;
    const seenSize = conflict.disk.sizeBytes;
    if (seenMtime === null || seenSize === null) return;
    setConflictBusy(true);
    setConflictError(null);
    try {
      const outcome = await command<SaveOutcome>('overwrite_container_content', {
        containerId,
        content: payload.toSave,
        seenMtime,
        seenSize,
        windowLabel: windowLabelRef.current,
      });
      if (outcome.status === 'conflict') {
        setConflict(outcome.conflict);
        setConflictStep(null);
        setConflictError(conflictSummary(outcome.conflict));
        return;
      }
      await applySaved(outcome.content, payload.rawText, payload.toSave, outcome.notice);
      clearConflict();
    } catch (err: unknown) {
      setConflictError(errorMessage(err));
    } finally {
      setConflictBusy(false);
    }
  };

  const resolveRecreate = async () => {
    const payload = currentSavePayload();
    if (payload === null) return;
    setConflictBusy(true);
    setConflictError(null);
    try {
      const outcome = await command<SaveOutcome>('recreate_container_content', {
        containerId,
        content: payload.toSave,
        windowLabel: windowLabelRef.current,
      });
      if (outcome.status === 'conflict') {
        setConflict(outcome.conflict);
        setConflictStep(null);
        setConflictError(conflictSummary(outcome.conflict));
        return;
      }
      await applySaved(outcome.content, payload.rawText, payload.toSave, outcome.notice);
      clearConflict();
    } catch (err: unknown) {
      setConflictError(errorMessage(err));
    } finally {
      setConflictBusy(false);
    }
  };

  const resolveSaveCopy = async () => {
    const payload = currentSavePayload();
    if (payload === null) return;
    setConflictBusy(true);
    setConflictError(null);
    try {
      const outcome = await command<SaveOutcome>('save_container_content_as_copy', {
        containerId,
        content: payload.toSave,
        windowLabel: windowLabelRef.current,
      });
      if (outcome.status === 'conflict') {
        setConflict(outcome.conflict);
        setConflictStep(null);
        setConflictError(conflictSummary(outcome.conflict));
        return;
      }
      const copyId = outcome.content.id;
      clearConflict();
      await clearDraftForWindow(windowLabelRef.current);
      await load();
      dirtyRef.current = false;
      await openArtifact({ entity_type: 'container', entity_id: copyId });
    } catch (err: unknown) {
      setConflictError(errorMessage(err));
    } finally {
      setConflictBusy(false);
    }
  };

  const applyRestored = useCallback(
    async (
      saved: ContainerContent,
      version: ContainerVersionInfo,
      extraNotice?: string,
    ): Promise<void> => {
      docRef.current = saved;
      baseRef.current = { mtime: saved.mtime, size: saved.size_bytes };
      textRef.current = saved.content;
      lastEditAtRef.current = 0;
      firstEditAtRef.current = null;
      lastDraftAtRef.current = null;
      setDoc(saved);
      setText(saved.content);
      setSavedText(saved.content);
      setReloadKey((k) => k + 1);
      setDraftNotice(null);
      setDraftSavedAt(null);
      setDraftWarning(null);
      setError(null);
      setHistoryOpen(false);
      setHistoryError(null);
      setRestoreConflict(null);
      setConflict(null);
      setConflictStep(null);
      setConflictError(null);
      await clearDraftForWindow(windowLabelRef.current);
      const savedLabel = `Restored revision ${version.revision} from ${formatVersionTime(version.savedAt)} (${formatBytes(saved.size_bytes)}).`;
      setNotice(extraNotice ? `${savedLabel} ${extraNotice}` : savedLabel);
    },
    [clearDraftForWindow],
  );

  const restoreVersion = (version: ContainerVersionInfo, content: string) => {
    if (docRef.current === null) return;
    if (readOnlyRef.current) {
      setHistoryError('Read-only is on. Turn it off to restore a version.');
      setHistoryOpen(true);
      return;
    }
    setHistoryBusy(true);
    setHistoryError(null);
    void (async () => {
      try {
        const outcome = await command<SaveOutcome>('restore_container_version', {
          containerId,
          versionId: version.id,
          expectedMtime: baseRef.current.mtime,
          expectedSize: baseRef.current.size,
          windowLabel: windowLabelRef.current,
        });
        if (outcome.status === 'conflict') {
          setRestoreConflict({ version, content });
          setConflict(outcome.conflict);
          setConflictStep(null);
          setConflictError(null);
          setHistoryOpen(false);
          const summary = conflictSummary(outcome.conflict);
          setError(`${summary} The version was not restored; nothing on disk changed.`);
          return;
        }
        await applyRestored(outcome.content, version, outcome.notice);
      } catch (err: unknown) {
        setHistoryError(errorMessage(err));
      } finally {
        setHistoryBusy(false);
      }
    })();
  };

  const resolveVersionOverwrite = async () => {
    if (conflict === null || restoreConflict === null) return;
    if (conflict.disk.mtime === null || conflict.disk.sizeBytes === null) return;
    const version = restoreConflict.version;
    setConflictBusy(true);
    setConflictError(null);
    try {
      const outcome = await command<SaveOutcome>('restore_container_version', {
        containerId,
        versionId: version.id,
        expectedMtime: conflict.disk.mtime,
        expectedSize: conflict.disk.sizeBytes,
        windowLabel: windowLabelRef.current,
      });
      if (outcome.status === 'conflict') {
        setConflict(outcome.conflict);
        setConflictStep(null);
        setConflictError(conflictSummary(outcome.conflict));
        return;
      }
      await applyRestored(outcome.content, version, outcome.notice);
    } catch (err: unknown) {
      setConflictError(errorMessage(err));
    } finally {
      setConflictBusy(false);
    }
  };

  const resolveVersionRecreate = async () => {
    if (restoreConflict === null) return;
    const version = restoreConflict.version;
    setConflictBusy(true);
    setConflictError(null);
    try {
      const outcome = await command<SaveOutcome>('restore_container_version', {
        containerId,
        versionId: version.id,
        expectedMtime: null,
        expectedSize: null,
        windowLabel: windowLabelRef.current,
      });
      if (outcome.status === 'conflict') {
        setConflict(outcome.conflict);
        setConflictStep(null);
        setConflictError(conflictSummary(outcome.conflict));
        return;
      }
      await applyRestored(outcome.content, version, outcome.notice);
    } catch (err: unknown) {
      setConflictError(errorMessage(err));
    } finally {
      setConflictBusy(false);
    }
  };

  const resolveVersionCopy = async () => {
    if (restoreConflict === null) return;
    setConflictBusy(true);
    setConflictError(null);
    try {
      // The version text becomes a new container; the original file and this
      // window's unsaved text and draft stay untouched.
      const outcome = await command<SaveOutcome>('save_container_content_as_copy', {
        containerId,
        content: restoreConflict.content,
        windowLabel: null,
      });
      if (outcome.status === 'conflict') {
        setConflict(outcome.conflict);
        setConflictStep(null);
        setConflictError(conflictSummary(outcome.conflict));
        return;
      }
      const copy = outcome.content;
      clearConflict();
      setNotice(`Saved the version as a copy (${copy.relative_path}).`);
      await openArtifact({ entity_type: 'container', entity_id: copy.id });
    } catch (err: unknown) {
      setConflictError(errorMessage(err));
    } finally {
      setConflictBusy(false);
    }
  };

  const doDiscard = useCallback(async (): Promise<void> => {
    // An explicit Discard (dialog choice) always clears the text and this
    // window's draft, including while Read-only is on.
    const currentDoc = docRef.current;
    if (currentDoc === null) return;
    textRef.current = currentDoc.content;
    baseRef.current = { mtime: currentDoc.mtime, size: currentDoc.size_bytes };
    firstEditAtRef.current = null;
    lastDraftAtRef.current = null;
    setText(currentDoc.content);
    setReloadKey((k) => k + 1);
    setError(null);
    setDraftNotice(null);
    setDraftSavedAt(null);
    setDraftWarning(null);
    setConflict(null);
    setConflictStep(null);
    setConflictError(null);
    setNotice('Discarded unsaved changes.');
    await clearDraftForWindow(windowLabelRef.current);
  }, [clearDraftForWindow]);

  const requestDiscard = () => {
    if (!dirty) return;
    setConfirm('discard');
  };

  const requestReload = () => {
    if (dirty) {
      setConfirm('reload');
      return;
    }
    void load();
  };

  const confirmDiscard = () => {
    setConfirm(null);
    void doDiscard();
  };

  const confirmReload = () => {
    setConfirm(null);
    void clearDraftForWindow(windowLabelRef.current).then(() => load());
  };

  const hasDoc = doc !== null;
  useEffect(() => {
    if (!hasDoc) return;
    return registerEditorGuard(tabRef, {
      isDirty: () => dirtyRef.current,
      save,
      discard: doDiscard,
      flushDraft: () => writeDraft(),
    });
  }, [hasDoc, tabRef, registerEditorGuard, save, doDiscard, writeDraft]);

  // Cmd/Ctrl+S saves from anywhere in the editor, including while a cell
  // draft or toolbar field has focus. It never bypasses an open guard dialog.
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
      if (event.key.toLowerCase() !== 's') return;
      event.preventDefault();
      if (readOnlyRef.current) return;
      if (pendingGuard !== null || conflict !== null || savePromiseRef.current !== null) return;
      if (docRef.current === null || !dirtyRef.current) return;
      void save();
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [pendingGuard, conflict, save]);

  // Warn the WebView/browser before leaving the page with unsaved changes and
  // flush a last-moment draft (the Tauri close guard awaits the same write).
  useEffect(() => {
    if (!dirty) return;
    const handler = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = '';
      void writeDraft();
    };
    window.addEventListener('beforeunload', handler);
    return () => window.removeEventListener('beforeunload', handler);
  }, [dirty, writeDraft]);

  // Draft autosave: 1.5 s after an edit, and at least every configured
  // interval while typing. Drafts never touch the project file.
  useEffect(() => {
    if (doc === null || pendingGuard !== null) return;
    // Read-only pauses draft autosave; existing drafts and unsaved text stay.
    if (readOnlyEffect(readOnly).draftsPaused) return;
    if (dirty) {
      const overage = editorByteOverage(text);
      if (overage > 0) {
        setDraftWarning(overLimitMessage(overage));
        return;
      }
    }
    // Clear a stale limit alert once the text fits or is clean again; keep
    // write-failure warnings until the next successful draft write.
    setDraftWarning((current) =>
      current !== null && current.startsWith('This text is ') ? null : current,
    );
    if (!dirty) return;
    // Leave an unrecovered draft for this window untouched until the user
    // chooses Recover or Discard in the banner.
    if (drafts.some((d) => d.windowLabel === windowLabel)) return;
    const intervalSeconds =
      settings?.autosaveSeconds ?? defaultEditorSettings(doc.kind).autosaveSeconds;
    const delay = nextDraftDelayMs({
      now: Date.now(),
      lastEditAt: lastEditAtRef.current,
      firstEditAt: firstEditAtRef.current ?? lastEditAtRef.current,
      lastDraftAt: lastDraftAtRef.current,
      intervalSeconds,
    });
    const timer = window.setTimeout(() => {
      void writeDraft();
    }, delay);
    return () => window.clearTimeout(timer);
  }, [doc, dirty, text, windowLabel, drafts, settings, writeDraft, pendingGuard, readOnly]);

  // Move focus to the recovery banner when it appears (plan §6.8).
  useEffect(() => {
    if (drafts.length > 0 && !hadDraftsRef.current) {
      bannerRef.current?.focus();
    }
    hadDraftsRef.current = drafts.length > 0;
  }, [drafts.length]);

  // Escape leaves Focus mode unless an editor (presenter view, find bar,
  // cell edit, canvas selection, or dialog) already handled the key.
  useEffect(() => {
    if (!focusMode) return;
    const handler = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      if (document.querySelector('[data-slideshow-open]') !== null) return;
      if (document.querySelector('[aria-modal="true"]') !== null) return;
      setFocusMode(false);
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [focusMode, setFocusMode]);

  // Focus mode belongs to the active editor tab: leaving or switching tabs
  // always shows the shell again.
  useEffect(() => () => setFocusMode(false), [setFocusMode]);

  // Focus mode needs a visible editor: when the file is unavailable (for
  // example a failed reload), show the normal shell around the error state.
  useEffect(() => {
    if (doc === null) setFocusMode(false);
  }, [doc, setFocusMode]);

  const changeText = useCallback((next: string) => {
    if (readOnlyRef.current) return;
    textRef.current = next;
    const now = Date.now();
    lastEditAtRef.current = now;
    if (firstEditAtRef.current === null) firstEditAtRef.current = now;
    setText(next);
    setNotice(null);
  }, []);

  const handleStatus = useCallback((next: EditorStatus) => {
    setStatus(next);
  }, []);

  const changeSettings = async (next: EditorSettings) => {
    if (doc === null) return;
    // Only the newest settings request may apply its response or roll back;
    // an older reply that arrives later is ignored.
    const seq = settingsSeqRef.current + 1;
    settingsSeqRef.current = seq;
    const previous = settingsRef.current;
    settingsRef.current = next;
    setSettings(next);
    setSettingsError(null);
    setSettingsBusy(true);
    try {
      const response = await command<EditorSettingsPayload>('set_editor_settings', {
        kind: doc.kind,
        settings: next,
      });
      if (docRef.current === null || seq !== settingsSeqRef.current) return;
      const checked = parseStoredEditorSettings(doc.kind, response.settings);
      settingsRef.current = checked.settings;
      setSettings(checked.settings);
      setSettingsInvalid(response.invalidStored || checked.invalidStored);
    } catch (err: unknown) {
      if (seq !== settingsSeqRef.current) return;
      if (previous !== null) {
        settingsRef.current = previous;
        setSettings(previous);
      }
      setSettingsError(errorMessage(err));
    } finally {
      if (seq === settingsSeqRef.current) setSettingsBusy(false);
    }
  };

  const recoverDraft = async (draft: ContainerDraft) => {
    setRecoveryBusy(true);
    setError(null);
    try {
      const latest = await command<ContainerDraft>('read_container_draft', {
        containerId,
        windowLabel: draft.windowLabel,
      });
      if (docRef.current === null) {
        // The file is missing or unreadable: recover into an unsaved editor
        // session built from the draft's self-describing metadata.
        const fileName = latest.relativePath.split('/').pop() ?? '';
        const title = fileName.replace(/\.[^.]+$/, '') || 'Recovered draft';
        const recoveredDoc: ContainerContent = {
          id: containerId,
          project_id: latest.projectId,
          kind: latest.kind,
          title,
          relative_path: latest.relativePath,
          content: '',
          size_bytes: 0,
          mtime: latest.baseMtime ?? latest.savedAt,
          revision: 0,
        };
        docRef.current = recoveredDoc;
        setDoc(recoveredDoc);
        setSavedText('');
        setError(null);
      }
      textRef.current = latest.content;
      baseRef.current = { mtime: latest.baseMtime, size: latest.baseSize };
      const now = Date.now();
      lastEditAtRef.current = now;
      firstEditAtRef.current = now;
      lastDraftAtRef.current = latest.savedAt;
      setText(latest.content);
      setReloadKey((k) => k + 1);
      setDraftSavedAt(latest.savedAt);
      setDraftWarning(null);
      setDraftNotice(
        `Recovered draft from ${draftWindowLabel(latest.windowLabel, windowLabelRef.current)} saved ${formatSavedAt(latest.savedAt)}. It is unsaved until you save.`,
      );
      const labelNow = windowLabelRef.current;
      try {
        // Protect the recovered text under this window immediately, then
        // clear the old window's copy when it differs.
        const saved = await command<ContainerDraft>('save_container_draft', {
          containerId,
          windowLabel: labelNow,
          content: latest.content,
          baseMtime: latest.baseMtime,
          baseSize: latest.baseSize,
        });
        lastDraftAtRef.current = saved.savedAt;
        setDraftSavedAt(saved.savedAt);
        if (latest.windowLabel !== labelNow) {
          await command<void>('discard_container_draft', {
            containerId,
            windowLabel: latest.windowLabel,
          }).catch(() => undefined);
        }
        await command<void>('record_container_draft_recovered', {
          containerId,
          windowLabel: latest.windowLabel,
        }).catch(() => undefined);
      } catch (err: unknown) {
        setDraftWarning(
          `Draft could not be saved: ${errorMessage(err)}. Your text stays in the editor.`,
        );
      }
      const next = draftsRef.current.filter(
        (d) => d.windowLabel !== latest.windowLabel && d.windowLabel !== labelNow,
      );
      draftsRef.current = next;
      setDrafts(next);
    } catch (err: unknown) {
      setDraftWarning(`Draft could not be read: ${errorMessage(err)}`);
    } finally {
      setRecoveryBusy(false);
    }
  };

  const requestRecover = (draft: ContainerDraft) => {
    if (recoveryNeedsConfirm('recover', dirty)) {
      setPendingRecover(draft);
      return;
    }
    void recoverDraft(draft);
  };

  const confirmRecover = () => {
    const draft = pendingRecover;
    setPendingRecover(null);
    if (draft !== null) void recoverDraft(draft);
  };

  const discardDraft = async (draft: ContainerDraft) => {
    setRecoveryBusy(true);
    try {
      await command<void>('discard_container_draft', {
        containerId,
        windowLabel: draft.windowLabel,
      });
      const next = draftsRef.current.filter((d) => d.windowLabel !== draft.windowLabel);
      draftsRef.current = next;
      setDrafts(next);
      if (draft.windowLabel === windowLabelRef.current) {
        setDraftSavedAt(null);
        setDraftNotice(null);
        lastDraftAtRef.current = null;
      }
      setDraftWarning(null);
      setNotice(
        `Discarded draft from ${draftWindowLabel(draft.windowLabel, windowLabelRef.current)}.`,
      );
    } catch (err: unknown) {
      setDraftWarning(`Draft could not be discarded: ${errorMessage(err)}`);
    } finally {
      setRecoveryBusy(false);
    }
  };

  const openCompare = async (draft: ContainerDraft) => {
    setRecoveryBusy(true);
    try {
      const [full, disk] = await Promise.all([
        command<ContainerDraft>('read_container_draft', {
          containerId,
          windowLabel: draft.windowLabel,
        }),
        command<ContainerDiskState>('get_container_disk_state', { containerId }).catch(
          () => null,
        ),
      ]);
      setCompareDraft(full);
      const currentDoc = docRef.current;
      setCompareDisk(
        disk ?? {
          exists: currentDoc !== null,
          mtime: currentDoc?.mtime ?? null,
          sizeBytes: currentDoc?.size_bytes ?? null,
          content: currentDoc?.content ?? null,
          readError: null,
        },
      );
    } catch (err: unknown) {
      setDraftWarning(`Draft could not be read: ${errorMessage(err)}`);
    } finally {
      setRecoveryBusy(false);
    }
  };

  const back = () => closeTab(tabRef);

  // E6: the active editor registers its palette commands with the shell.
  const descriptorList = editorCommands({
    kind: doc?.kind ?? null,
    hasDoc: doc !== null,
    dirty,
    saving,
    readOnly,
    focusMode,
    modalOpen:
      pendingGuard !== null ||
      conflict !== null ||
      settingsOpen ||
      historyOpen ||
      activityOpen ||
      compareDraft !== null ||
      pendingRecover !== null ||
      confirm !== null ||
      shortcutsOpen,
  });
  const commandSignature = descriptorList
    .map((command) => `${command.id}:${command.enabled ? 1 : 0}:${command.label}:${command.keys}`)
    .join('|');
  commandActionsRef.current = {
    save: () => void save(),
    find: () => setFindSignal((value) => value + 1),
    focus: () => toggleFocusMode(),
    'read-only': () => setReadOnly((value) => !value),
    history: () => {
      setHistoryError(null);
      setHistoryOpen(true);
    },
    activity: () => setActivityOpen(true),
    settings: () => {
      if (settingsRef.current !== null) setSettingsOpen(true);
    },
    shortcuts: () => setShortcutsOpen(true),
    discard: () => requestDiscard(),
    reload: () => requestReload(),
  };
  useEffect(() => {
    if (!hasDoc) return;
    const enabled = descriptorList.filter((command) => command.enabled);
    return registerCommands(
      'editor',
      enabled.map((command) => ({
        id: `editor.${command.id}`,
        label: command.label,
        hint: command.hint,
        keys: command.keys === '' ? undefined : command.keys,
        run: () => commandActionsRef.current[command.id]?.(),
      })),
    );
    // commandSignature captures the label and enablement changes that matter.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hasDoc, commandSignature, registerCommands]);

  // `?` opens the complete shortcut sheet unless a field or modal owns it.
  useEffect(() => {
    if (!hasDoc) return;
    const handler = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.key !== '?') return;
      if (pendingGuard !== null) return;
      if (document.querySelector('[aria-modal="true"]') !== null) return;
      const target = event.target as HTMLElement | null;
      const inTextField =
        target !== null &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);
      if (inTextField) return;
      event.preventDefault();
      setShortcutsOpen(true);
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [hasDoc, pendingGuard]);

  const diskState = doc === null ? null : { mtime: doc.mtime, sizeBytes: doc.size_bytes };
  // Compare uses the freshly read disk state when it is available.
  const compareStaleState =
    compareDisk === null
      ? diskState
      : compareDisk.exists && compareDisk.mtime !== null && compareDisk.sizeBytes !== null
        ? { mtime: compareDisk.mtime, sizeBytes: compareDisk.sizeBytes }
        : null;
  const draftBanner =
    drafts.length > 0 || draftWarning !== null ? (
      <DraftRecoveryBanner
        drafts={drafts}
        warning={draftWarning}
        currentWindow={windowLabel}
        disk={diskState}
        busy={recoveryBusy}
        bannerRef={bannerRef}
        onRecover={requestRecover}
        onCompare={(draft) => void openCompare(draft)}
        onDiscard={(draft) => void discardDraft(draft)}
      />
    ) : null;
  const compareDialog =
    compareDraft !== null ? (
      <ConflictView
        title="Compare draft with file on disk"
        localTitle={`Draft from ${draftWindowLabel(compareDraft.windowLabel, windowLabel)} · ${formatSavedAt(compareDraft.savedAt)}`}
        localText={compareDraft.content}
        localNote={
          compareDraft.stale || draftIsStale(compareDraft, compareStaleState)
            ? 'Based on an older file version.'
            : null
        }
        disk={
          compareDisk ?? {
            exists: doc !== null,
            mtime: doc?.mtime ?? null,
            sizeBytes: doc?.size_bytes ?? null,
            content: doc?.content ?? null,
            readError: null,
          }
        }
        expectedMtime={compareDraft.baseMtime}
        expectedSize={compareDraft.baseSize}
        busy={recoveryBusy}
        onClose={() => setCompareDraft(null)}
      >
        <button
          type="button"
          className="create-studio__btn"
          disabled={recoveryBusy}
          onClick={() => {
            const target = compareDraft;
            setCompareDraft(null);
            requestRecover(target);
          }}
        >
          Recover draft
        </button>
        <button
          type="button"
          className="create-studio__btn create-studio__btn--danger"
          disabled={recoveryBusy}
          onClick={() => {
            const target = compareDraft;
            setCompareDraft(null);
            void discardDraft(target);
          }}
        >
          Discard draft
        </button>
        <button type="button" className="create-studio__btn" onClick={() => setCompareDraft(null)}>
          Close
        </button>
      </ConflictView>
    ) : null;
  const conflictAvailable = conflict !== null ? conflictActionAvailability(conflict) : null;
  const conflictBusyNow = conflictBusy || saving;
  const conflictDialog =
    conflict !== null && conflictAvailable !== null ? (
      <ConflictView
        title={restoreConflict !== null ? 'Resolve restore conflict' : 'Resolve save conflict'}
        localTitle={
          restoreConflict !== null
            ? `Version to restore (${versionTitle(restoreConflict.version)})`
            : 'Your version (unsaved)'
        }
        localText={restoreConflict !== null ? restoreConflict.content : text}
        disk={conflict.disk}
        expectedMtime={conflict.expectedMtime}
        expectedSize={conflict.expectedSize}
        reason={conflict.reason}
        busy={conflictBusyNow}
        onClose={keepEditingConflict}
      >
        {conflictError !== null ? (
          <p className="editor-conflict__warning" role="alert">
            {conflictError}
          </p>
        ) : null}
        {conflictStep === 'reload' ? (
          <>
            <p className="editor-conflict__confirm">
              Reload the file from disk? Your unsaved text and this window&apos;s draft will be
              discarded.
            </p>
            <button
              type="button"
              className="create-studio__btn create-studio__btn--danger"
              disabled={conflictBusyNow}
              onClick={() => void confirmReloadConflict()}
            >
              Reload from disk
            </button>
            <button
              type="button"
              className="create-studio__btn"
              disabled={conflictBusyNow}
              onClick={() => setConflictStep(null)}
            >
              Cancel
            </button>
          </>
        ) : conflictStep === 'overwrite' ? (
          <>
            <p className="editor-conflict__confirm">
              {restoreConflict !== null
                ? `Overwrite the file on disk with ${versionTitle(restoreConflict.version).toLowerCase()}? A backup of the current file bytes is saved first and the restored text becomes a new version.`
                : 'Overwrite the file on disk with your version? A backup of the current file bytes is saved first.'}
            </p>
            <button
              type="button"
              className="create-studio__btn create-studio__btn--danger"
              disabled={conflictBusyNow}
              onClick={() =>
                void (restoreConflict !== null ? resolveVersionOverwrite() : resolveOverwrite())
              }
            >
              Overwrite file
            </button>
            <button
              type="button"
              className="create-studio__btn"
              disabled={conflictBusyNow}
              onClick={() => setConflictStep(null)}
            >
              Cancel
            </button>
          </>
        ) : conflictStep === 'recreate' ? (
          <>
            <p className="editor-conflict__confirm">
              {restoreConflict !== null
                ? `Recreate the missing file with ${versionTitle(restoreConflict.version).toLowerCase()}? The restored text becomes a new version.`
                : 'Recreate the missing file with your version?'}
            </p>
            <button
              type="button"
              className="create-studio__btn"
              disabled={conflictBusyNow}
              onClick={() =>
                void (restoreConflict !== null ? resolveVersionRecreate() : resolveRecreate())
              }
            >
              Recreate file
            </button>
            <button
              type="button"
              className="create-studio__btn"
              disabled={conflictBusyNow}
              onClick={() => setConflictStep(null)}
            >
              Cancel
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              className="create-studio__btn"
              disabled={conflictBusyNow}
              onClick={keepEditingConflict}
            >
              Keep editing
            </button>
            {conflictAvailable.reload ? (
              <button
                type="button"
                className="create-studio__btn"
                disabled={conflictBusyNow}
                onClick={() => setConflictStep('reload')}
              >
                Reload from disk…
              </button>
            ) : null}
            <button
              type="button"
              className="create-studio__btn"
              disabled={conflictBusyNow}
              onClick={() =>
                void (restoreConflict !== null ? resolveVersionCopy() : resolveSaveCopy())
              }
            >
              {restoreConflict !== null ? 'Save version as copy' : 'Save mine as copy'}
            </button>
            {conflictAvailable.overwrite ? (
              <button
                type="button"
                className="create-studio__btn"
                disabled={conflictBusyNow}
                onClick={() => setConflictStep('overwrite')}
              >
                Overwrite file…
              </button>
            ) : null}
            {conflictAvailable.recreate ? (
              <button
                type="button"
                className="create-studio__btn"
                disabled={conflictBusyNow}
                onClick={() => setConflictStep('recreate')}
              >
                Recreate file…
              </button>
            ) : null}
          </>
        )}
      </ConflictView>
    ) : null;
  const pendingRecoverDialog =
    pendingRecover !== null ? (
      <EditorDialog
        title="Replace unsaved text with draft?"
        role="alertdialog"
        onClose={() => setPendingRecover(null)}
      >
        <p className="editor-dialog__message">
          Recover the draft from {draftWindowLabel(pendingRecover.windowLabel, windowLabel)} saved{' '}
          {formatSavedAt(pendingRecover.savedAt)}? Your current unsaved text in the editor will be
          replaced.
        </p>
        <div className="editor-dialog__actions">
          <button type="button" className="create-studio__btn" onClick={confirmRecover}>
            Recover draft
          </button>
          <button
            type="button"
            className="create-studio__btn"
            onClick={() => setPendingRecover(null)}
          >
            Cancel
          </button>
        </div>
      </EditorDialog>
    ) : null;

  if (doc === null) {
    return (
      <EditorFrame
        title="Container editor"
        kindLabel=""
        editorLabel=""
        relativePath=""
        dirty={false}
        saving={false}
        focusMode={false}
        readOnly={false}
        controlsDisabled
        settingsOpen={false}
        historyOpen={false}
        activityOpen={false}
        shortcutsOpen={false}
        onSettings={() => undefined}
        onHistory={() => undefined}
        onActivity={() => undefined}
        shortcuts={[]}
        error={error}
        notice={null}
        banner={draftBanner}
        statusBar={<StatusBar position="—" bytes="—" saved="—" />}
        onBack={back}
        onSave={() => undefined}
        onDiscard={() => undefined}
        onReload={() => void load()}
        onToggleFocus={() => undefined}
      >
        <div className="editor-frame__empty">
          {error !== null ? (
            <EmptyState
              title="The file could not be opened"
              action={
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--small"
                  onClick={() => void load()}
                  disabled={loading}
                >
                  Try again
                </button>
              }
            >
              The file was not opened and nothing was changed. Check that the file exists on disk,
              or open it with the system default app from the Create containers list.
            </EmptyState>
          ) : (
            <EmptyState title={loading ? 'Loading file…' : 'No file loaded.'}>
              The container file is read before the editor opens.
            </EmptyState>
          )}
        </div>
        {pendingRecoverDialog}
        {compareDialog}
      </EditorFrame>
    );
  }

  const activeSettings = settings ?? defaultEditorSettings(doc.kind);
  const statusBar = (
    <StatusBar
      position={formatPositionLabel(status?.position ?? null)}
      detail={status?.detail ?? null}
      bytes={contentByteLabel(text)}
      saved={savedStateLabel({
        dirty,
        saving,
        savedAtMs: doc.mtime,
        draftAtMs: draftSavedAt,
      })}
      dirty={dirty}
    />
  );
  return (
    <EditorFrame
      title={doc.title}
      kindLabel={kindLabel(doc.kind)}
      editorLabel={editorLabel(doc.kind)}
      relativePath={doc.relative_path}
      dirty={dirty}
      saving={saving}
      focusMode={focusMode}
      readOnly={readOnly}
      pinned={pinned}
      pinError={pinError}
      settingsOpen={settingsOpen}
      historyOpen={historyOpen}
      activityOpen={activityOpen}
      shortcutsOpen={shortcutsOpen}
      settingsDisabled={settings === null}
      shortcuts={editorShortcutSheet(doc.kind)}
      error={error}
      errorHint={
        error !== null && dirty ? (
          <p className="create-studio__hint">
            Your unsaved text is still in the editor. “Reload from disk” loads the file as it is
            now and discards that text; copy anything you need first.
          </p>
        ) : null
      }
      notice={
        settingsInvalid
          ? 'Saved settings for this editor were invalid. Default settings are in use. Choose Reset to defaults to replace them.'
          : (draftNotice ?? notice)
      }
      banner={draftBanner}
      statusBar={statusBar}
      onBack={back}
      onSettings={() => setSettingsOpen(true)}
      onHistory={() => {
        setHistoryError(null);
        setHistoryOpen(true);
      }}
      onActivity={() => setActivityOpen(true)}
      onTogglePin={() => void togglePin()}
      onToggleReadOnly={() => setReadOnly((value) => !value)}
      onOpenShortcuts={() => setShortcutsOpen(true)}
      onCloseShortcuts={() => setShortcutsOpen(false)}
      onSave={() => void save()}
      onDiscard={requestDiscard}
      onReload={requestReload}
      onToggleFocus={() => toggleFocusMode()}
    >
      {doc.kind === 'document' ? (
        <DocumentEditor
          key={reloadKey}
          initialText={text}
          onChange={changeText}
          onStatusChange={handleStatus}
          wordWrap={(activeSettings as DocumentSettings).wordWrap}
          fontSize={(activeSettings as DocumentSettings).fontSize}
          tabSize={(activeSettings as DocumentSettings).tabSize}
          readOnly={readOnly}
          findRequest={findSignal}
          jumpRequest={jumpRequest}
        />
      ) : doc.kind === 'slides' ? (
        <SlidesEditor
          key={reloadKey}
          initialText={text}
          onChange={changeText}
          onStatusChange={handleStatus}
          themeId={(activeSettings as SlidesSettings).theme}
          wordLimit={(activeSettings as SlidesSettings).wordLimit}
          readOnly={readOnly}
          jumpRequest={jumpRequest}
          onThemeChange={(theme) =>
            void changeSettings({ ...(activeSettings as SlidesSettings), theme })
          }
        />
      ) : doc.kind === 'spreadsheet' ? (
        <SpreadsheetEditor
          key={reloadKey}
          initialText={text}
          onChange={changeText}
          onStatusChange={handleStatus}
          fontSize={(activeSettings as SpreadsheetSettings).fontSize}
          numberDisplay={(activeSettings as SpreadsheetSettings).numberDisplay}
          freezeHeader={(activeSettings as SpreadsheetSettings).freezeHeader}
          readOnly={readOnly}
          jumpRequest={jumpRequest}
        />
      ) : doc.kind === 'canvas' ? (
        <CanvasEditor
          key={reloadKey}
          initialText={text}
          onChange={changeText}
          onStatusChange={handleStatus}
          snapDefault={(activeSettings as CanvasSettings).snapDefault}
          readOnly={readOnly}
          jumpRequest={jumpRequest}
        />
      ) : (
        <div className="editor-frame__empty">
          <EmptyState title="No built-in editor">
            This container kind has no built-in editor.
          </EmptyState>
        </div>
      )}

      {settingsOpen ? (
        <EditorSettingsPanel
          kind={doc.kind}
          settings={activeSettings}
          invalidStored={settingsInvalid}
          busy={settingsBusy}
          error={settingsError}
          onChange={(next) => void changeSettings(next)}
          onReset={() => void changeSettings(defaultEditorSettings(doc.kind))}
          onClose={() => {
            setSettingsOpen(false);
            setSettingsError(null);
          }}
        />
      ) : null}

      {confirm !== null ? (
        <EditorDialog
          title={confirm === 'discard' ? 'Discard unsaved changes?' : 'Reload from disk?'}
          role="alertdialog"
          onClose={() => setConfirm(null)}
        >
          <p className="editor-dialog__message">
            {confirm === 'discard'
              ? 'Throw away your unsaved changes and restore the text from the last save?'
              : 'Reload the file from disk and discard your unsaved changes?'}
          </p>
          <div className="editor-dialog__actions">
            {confirm === 'discard' ? (
              <button
                type="button"
                className="create-studio__btn create-studio__btn--danger"
                onClick={confirmDiscard}
              >
                Discard changes
              </button>
            ) : (
              <button
                type="button"
                className="create-studio__btn"
                onClick={confirmReload}
              >
                Reload from disk
              </button>
            )}
            <button type="button" className="create-studio__btn" onClick={() => setConfirm(null)}>
              Cancel
            </button>
          </div>
        </EditorDialog>
      ) : null}

      {pendingRecoverDialog}

      {conflictDialog}

      {compareDialog}

      {historyOpen ? (
        <HistoryPanel
          containerId={containerId}
          currentText={doc.content}
          dirty={dirty}
          busy={historyBusy}
          readOnly={readOnly}
          error={historyError}
          onClose={() => {
            setHistoryOpen(false);
            setHistoryError(null);
          }}
          onClearError={() => setHistoryError(null)}
          onRestore={(version, content) => restoreVersion(version, content)}
        />
      ) : null}

      {activityOpen ? (
        <ActivityPanel containerId={containerId} onClose={() => setActivityOpen(false)} />
      ) : null}
    </EditorFrame>
  );
}
