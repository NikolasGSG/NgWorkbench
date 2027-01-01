-- Build studio AI chat (BN-9, Stage E controls): sessions, messages, and
-- metadata-only audit trail. API keys live in macOS Keychain (never here).

CREATE TABLE ai_chat_session (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project(id),
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_ai_chat_session_project ON ai_chat_session(project_id);

CREATE TABLE ai_chat_message (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES ai_chat_session(id),
    role TEXT NOT NULL CHECK (role IN ('system', 'user', 'assistant')),
    content TEXT NOT NULL,
    attachments_json TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_ai_chat_message_session ON ai_chat_message(session_id, created_at);

CREATE TABLE ai_audit (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project(id),
    session_id TEXT REFERENCES ai_chat_session(id),
    provider_host TEXT NOT NULL,
    model TEXT NOT NULL,
    attachment_summary TEXT NOT NULL DEFAULT '',
    prompt_chars INTEGER NOT NULL,
    response_chars INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_ai_audit_project ON ai_audit(project_id, created_at DESC);
