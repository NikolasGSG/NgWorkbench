import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type {
  AiAttachmentInput,
  AiAuditEntry,
  AiChatMessage,
  AiChatSession,
  AiConfigInfo,
  AiSendResult,
} from '../../core-api/types';
import {
  buildExplainSelectionPrompt,
  buildFixDiagnosticsPrompt,
  buildRewriteSelectionPrompt,
  extractCodeBlocks,
  formatAttachmentChipLabel,
  formatDiagnosticsAttachment,
  parseMessageAttachmentsJson,
  totalAttachmentChars,
} from './ai-chat-format';
import type { DiagnosticItem } from './code-diagnostics';

interface AiChatPanelProps {
  projectId: string | null;
  filePath: string;
  fileContent: string;
  locked: boolean;
  getSelection: () => { text: string; startLine: number; endLine: number } | null;
  fileDiagnostics: readonly DiagnosticItem[];
  onApplyCode: (code: string) => void;
  onClose: () => void;
}

/// Build studio AI chat dock (BN-9, Stage E controls):
/// - Disabled by default; user configures an OpenAI-compatible base URL + model.
/// - API key stored ONLY in macOS Keychain via backend (never read back here).
/// - Requests are proxied through Rust (reqwest); ONLY explicitly attached
///   chips + prompt are sent.
/// - Every send writes a metadata-only audit row (`ai_audit`).
/// - Applying assistant code previews the exact replacement first and inserts
///   as an UNSAVED edit (never auto-saves).
export function AiChatPanel({
  projectId,
  filePath,
  fileContent,
  locked,
  getSelection,
  fileDiagnostics,
  onApplyCode,
  onClose,
}: AiChatPanelProps) {
  const [config, setConfig] = useState<AiConfigInfo | null>(null);
  const [hasKey, setHasKey] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [showAudit, setShowAudit] = useState(false);

  const [enabledDraft, setEnabledDraft] = useState(false);
  const [baseUrlDraft, setBaseUrlDraft] = useState('');
  const [modelDraft, setModelDraft] = useState('');
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [savingConfig, setSavingConfig] = useState(false);

  const [sessions, setSessions] = useState<AiChatSession[]>([]);
  const [activeSessionId, setActiveSessionId] = useState('');
  const [messages, setMessages] = useState<AiChatMessage[]>([]);
  const [auditEntries, setAuditEntries] = useState<AiAuditEntry[]>([]);
  const [confirmDeleteSession, setConfirmDeleteSession] = useState(false);

  const [attachments, setAttachments] = useState<AiAttachmentInput[]>([]);
  const [prompt, setPrompt] = useState('');
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [previewCode, setPreviewCode] = useState<string | null>(null);

  const loadConfig = useCallback(async () => {
    try {
      const [cfg, keyStored] = await Promise.all([
        command<AiConfigInfo>('get_ai_config'),
        command<boolean>('ai_key_status'),
      ]);
      setConfig(cfg);
      setHasKey(keyStored);
      setEnabledDraft(cfg.enabled);
      setBaseUrlDraft(cfg.base_url);
      setModelDraft(cfg.model);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  const loadSessions = useCallback(async () => {
    if (!projectId) return;
    try {
      const list = await command<AiChatSession[]>('list_ai_sessions', { projectId });
      setSessions(list);
      setActiveSessionId((prev) => (prev !== '' && list.some((s) => s.id === prev) ? prev : (list[0]?.id ?? '')));
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId]);

  const loadMessages = useCallback(async (sessionId: string) => {
    if (sessionId === '') {
      setMessages([]);
      return;
    }
    try {
      setMessages(await command<AiChatMessage[]>('list_ai_messages', { sessionId }));
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  const loadAudit = useCallback(async () => {
    if (!projectId) return;
    try {
      setAuditEntries(await command<AiAuditEntry[]>('list_ai_audit', { projectId, limit: 50 }));
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId]);

  useEffect(() => {
    void loadConfig();
  }, [loadConfig]);

  useEffect(() => {
    void loadSessions();
  }, [loadSessions]);

  useEffect(() => {
    void loadMessages(activeSessionId);
  }, [activeSessionId, loadMessages]);

  useEffect(() => {
    if (showAudit) void loadAudit();
  }, [showAudit, loadAudit]);

  const saveConfig = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingConfig(true);
    setError(null);
    setNotice(null);
    try {
      const saved = await command<AiConfigInfo>('set_ai_config', {
        enabled: enabledDraft,
        baseUrl: baseUrlDraft,
        model: modelDraft,
      });
      setConfig(saved);
      setEnabledDraft(saved.enabled);
      setBaseUrlDraft(saved.base_url);
      setModelDraft(saved.model);
      setNotice('AI settings saved.');
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setSavingConfig(false);
    }
  };

  const saveApiKey = async () => {
    setError(null);
    setNotice(null);
    try {
      const stored = await command<boolean>('set_ai_api_key', { apiKey: apiKeyInput });
      setHasKey(stored);
      setApiKeyInput('');
      setNotice('API key stored in macOS Keychain (never saved to the database).');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const clearApiKey = async () => {
    setError(null);
    setNotice(null);
    try {
      const stored = await command<boolean>('clear_ai_api_key');
      setHasKey(stored);
      setNotice('API key removed from macOS Keychain.');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const createNewSession = async () => {
    if (!projectId) return;
    setError(null);
    try {
      const created = await command<AiChatSession>('create_ai_session', {
        projectId,
        title: `Chat (${filePath.split('/').pop() ?? filePath})`,
      });
      setSessions((prev) => [created, ...prev]);
      setActiveSessionId(created.id);
      setMessages([]);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const deleteCurrentSession = async () => {
    if (activeSessionId === '') return;
    setError(null);
    try {
      await command<void>('delete_ai_session', { sessionId: activeSessionId });
      setConfirmDeleteSession(false);
      await loadSessions();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const addAttachment = (att: AiAttachmentInput) => {
    setAttachments((prev) => {
      if (prev.some((p) => p.label === att.label)) {
        return prev.map((p) => (p.label === att.label ? att : p));
      }
      return [...prev, att];
    });
  };

  const attachSelection = (): boolean => {
    const sel = getSelection();
    if (!sel || sel.text.trim() === '') {
      setError('Select some code in the editor first to attach a selection.');
      return false;
    }
    setError(null);
    addAttachment({
      label: `${filePath}:${sel.startLine}-${sel.endLine}`,
      content: sel.text,
    });
    return true;
  };

  const attachWholeFile = () => {
    setError(null);
    addAttachment({
      label: `${filePath} (whole file)`,
      content: fileContent,
    });
  };

  const attachDiagnostics = (): boolean => {
    if (fileDiagnostics.length === 0) {
      setError('No diagnostics are present for this file.');
      return false;
    }
    setError(null);
    addAttachment(formatDiagnosticsAttachment(filePath, fileDiagnostics));
    return true;
  };

  const onSend = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!projectId || prompt.trim() === '') return;
    setError(null);
    setNotice(null);
    setSending(true);
    try {
      let sid = activeSessionId;
      if (sid === '') {
        const created = await command<AiChatSession>('create_ai_session', {
          projectId,
          title: `Chat (${filePath.split('/').pop() ?? filePath})`,
        });
        setSessions((prev) => [created, ...prev]);
        setActiveSessionId(created.id);
        sid = created.id;
      }
      const res = await command<AiSendResult>('send_ai_message', {
        sessionId: sid,
        prompt,
        attachments,
      });
      setMessages((prev) => [...prev, res.user_message, res.assistant_message]);
      setPrompt('');
      setAttachments([]);
      if (showAudit) await loadAudit();
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setSending(false);
    }
  };

  return (
    <section className="build-view__panel code-ai" aria-label="AI chat assistant">
      <header className="build-view__row">
        <h3 className="build-view__panel-title">AI Chat</h3>
        {config ? (
          <span className={`build-view__badge ${config.enabled ? 'build-view__badge--ok' : ''}`}>
            {config.enabled
              ? config.is_loopback
                ? `Enabled · Local (${config.provider_host ?? 'localhost'})`
                : `Enabled · Remote (${config.provider_host ?? 'unconfigured'})`
              : 'Disabled (off by default)'}
          </span>
        ) : null}
        <button
          type="button"
          className="build-view__btn"
          onClick={() => setShowSettings((v) => !v)}
          aria-pressed={showSettings}
        >
          AI settings
        </button>
        <button
          type="button"
          className="build-view__btn"
          onClick={() => setShowAudit((v) => !v)}
          aria-pressed={showAudit}
        >
          Audit log
        </button>
        <button type="button" className="build-view__btn" onClick={onClose}>
          Close
        </button>
      </header>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="build-view__notice">
          {notice}
        </p>
      ) : null}

      {showSettings ? (
        <form className="build-view__form code-ai__settings" onSubmit={(e) => void saveConfig(e)}>
          <label className="build-view__note">
            <input
              type="checkbox"
              checked={enabledDraft}
              onChange={(e) => setEnabledDraft(e.target.checked)}
            />{' '}
            Enable AI chat (explicitly sends attached context to the configured base URL)
          </label>
          <label className="build-view__field">
            OpenAI-compatible base URL
            <input
              className="build-view__input build-view__mono"
              value={baseUrlDraft}
              onChange={(e) => setBaseUrlDraft(e.target.value)}
              placeholder="https://api.openai.com/v1 or http://localhost:11434/v1"
            />
          </label>
          <label className="build-view__field">
            Model
            <input
              className="build-view__input build-view__mono"
              value={modelDraft}
              onChange={(e) => setModelDraft(e.target.value)}
              placeholder="gpt-4o-mini"
            />
          </label>
          <div className="build-view__row">
            <button type="submit" className="build-view__btn" disabled={savingConfig}>
              {savingConfig ? 'Saving…' : 'Save AI settings'}
            </button>
          </div>
          <div className="build-view__row">
            <input
              type="password"
              className="build-view__input build-view__mono"
              value={apiKeyInput}
              onChange={(e) => setApiKeyInput(e.target.value)}
              placeholder="API key (stored in macOS Keychain)"
              aria-label="AI API key"
            />
            <button
              type="button"
              className="build-view__btn"
              onClick={() => void saveApiKey()}
              disabled={apiKeyInput.trim() === ''}
            >
              Save key
            </button>
            <button type="button" className="build-view__btn" onClick={() => void clearApiKey()} disabled={!hasKey}>
              Clear key
            </button>
            <span className="build-view__note">
              {hasKey ? 'Key stored in macOS Keychain' : 'No key stored (loopback hosts may not need one)'}
            </span>
          </div>
        </form>
      ) : null}

      {showAudit ? (
        <div className="build-view__panel code-ai__audit">
          <h4 className="build-view__section-title">AI audit log (metadata only — never stores keys)</h4>
          {auditEntries.length === 0 ? (
            <p className="build-view__empty">No AI requests sent for this project yet.</p>
          ) : (
            auditEntries.map((entry) => (
              <div key={entry.id} className="build-view__link-row">
                <span>{new Date(entry.created_at).toLocaleString()}</span>
                <span className="build-view__badge">{entry.provider_host}</span>
                <span className="build-view__mono">{entry.model}</span>
                <span className="build-view__note">
                  Context: {entry.attachment_summary} · sent {entry.prompt_chars} chars, received {entry.response_chars} chars
                </span>
              </div>
            ))
          )}
        </div>
      ) : null}

      <div className="build-view__row">
        <select
          className="build-view__select"
          value={activeSessionId}
          aria-label="AI chat session"
          onChange={(e) => setActiveSessionId(e.target.value)}
        >
          {sessions.length === 0 ? <option value="">No chat sessions yet</option> : null}
          {sessions.map((s) => (
            <option key={s.id} value={s.id}>
              {s.title}
            </option>
          ))}
        </select>
        <button type="button" className="build-view__btn" onClick={() => void createNewSession()} disabled={!projectId}>
          New chat
        </button>
        {activeSessionId !== '' ? (
          confirmDeleteSession ? (
            <>
              <button
                type="button"
                className="build-view__btn build-view__btn--danger"
                onClick={() => void deleteCurrentSession()}
              >
                Confirm delete chat
              </button>
              <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteSession(false)}>
                Cancel
              </button>
            </>
          ) : (
            <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteSession(true)}>
              Delete chat
            </button>
          )
        ) : null}
      </div>

      <div className="build-view__row">
        <span className="build-view__note">Explicit context (nothing is sent unless attached):</span>
        <button type="button" className="build-view__btn" onClick={() => attachSelection()}>
          Attach selection
        </button>
        <button type="button" className="build-view__btn" onClick={attachWholeFile}>
          Attach file
        </button>
        <button
          type="button"
          className="build-view__btn"
          onClick={() => attachDiagnostics()}
          disabled={fileDiagnostics.length === 0}
        >
          Attach diagnostics ({fileDiagnostics.length})
        </button>
      </div>

      <div className="build-view__row">
        <span className="build-view__note">Quick actions (prepares prompt + context for review):</span>
        <button
          type="button"
          className="build-view__btn"
          onClick={() => {
            if (attachSelection()) setPrompt(buildExplainSelectionPrompt(filePath));
          }}
        >
          Explain selection
        </button>
        <button
          type="button"
          className="build-view__btn"
          disabled={fileDiagnostics.length === 0}
          onClick={() => {
            if (attachDiagnostics()) {
              attachWholeFile();
              setPrompt(buildFixDiagnosticsPrompt(filePath));
            }
          }}
        >
          Fix diagnostics
        </button>
        <button
          type="button"
          className="build-view__btn"
          onClick={() => {
            if (attachSelection()) setPrompt(buildRewriteSelectionPrompt(filePath));
          }}
        >
          Rewrite selection
        </button>
      </div>

      {attachments.length > 0 ? (
        <div className="build-view__row" role="status" aria-label="Attached context chips">
          {attachments.map((att) => (
            <span key={att.label} className="build-view__badge">
              {formatAttachmentChipLabel(att)}{' '}
              <button
                type="button"
                className="code-ai__chip-remove"
                aria-label={`Remove ${att.label}`}
                onClick={() => setAttachments((prev) => prev.filter((p) => p.label !== att.label))}
              >
                ×
              </button>
            </span>
          ))}
          <span className="build-view__note">Total attached: {totalAttachmentChars(attachments)} chars</span>
        </div>
      ) : null}

      {previewCode !== null ? (
        <div className="build-view__panel" role="region" aria-label="Preview code replacement">
          <h4 className="build-view__section-title">
            Preview code to insert/replace selection (inserted as unsaved edit — never auto-saves)
          </h4>
          <pre className="build-view__output">{previewCode}</pre>
          <div className="build-view__row">
            <button
              type="button"
              className="build-view__btn"
              disabled={locked}
              onClick={() => {
                onApplyCode(previewCode);
                setPreviewCode(null);
                setNotice('Code inserted as an unsaved edit. Review and Save when ready.');
              }}
            >
              Apply as unsaved edit
            </button>
            <button type="button" className="build-view__btn" onClick={() => setPreviewCode(null)}>
              Cancel
            </button>
          </div>
        </div>
      ) : null}

      <div className="code-ai__messages">
        {messages.length === 0 ? (
          <p className="build-view__empty">
            No messages yet. Attach any code context you want to share, write a prompt, and press Send.
          </p>
        ) : (
          messages.map((msg) => {
            const sentChips = parseMessageAttachmentsJson(msg.attachments_json);
            const codeBlocks = msg.role === 'assistant' ? extractCodeBlocks(msg.content) : [];
            return (
              <div key={msg.id} className={`code-ai__msg code-ai__msg--${msg.role}`}>
                <div className="build-view__row">
                  <span className="build-view__badge">{msg.role}</span>
                  {sentChips.map((chip) => (
                    <span key={chip} className="build-view__note">
                      Attached: {chip}
                    </span>
                  ))}
                </div>
                <pre className="code-ai__msg-body">{msg.content}</pre>
                {codeBlocks.length > 0 ? (
                  <div className="build-view__row">
                    {codeBlocks.map((blk, i) => (
                      <button
                        key={i}
                        type="button"
                        className="build-view__btn"
                        disabled={locked}
                        onClick={() => setPreviewCode(blk.code)}
                      >
                        Preview &amp; apply block {i + 1}
                        {blk.language ? ` (${blk.language})` : ''}
                      </button>
                    ))}
                  </div>
                ) : null}
              </div>
            );
          })
        )}
      </div>

      <form className="build-view__row" onSubmit={(e) => void onSend(e)}>
        <input
          className="build-view__input code-ai__prompt-input"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder={
            config?.enabled
              ? `Ask ${config.model || 'model'} at ${config.provider_host ?? 'provider'}…`
              : 'Enable AI in AI settings before sending…'
          }
          aria-label="AI chat prompt"
          disabled={sending}
        />
        <button
          type="submit"
          className="build-view__btn"
          disabled={sending || !config?.enabled || prompt.trim() === '' || !projectId}
        >
          {sending ? 'Sending…' : 'Send'}
        </button>
      </form>
    </section>
  );
}
