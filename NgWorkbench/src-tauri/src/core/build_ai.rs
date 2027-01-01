//! Build studio AI chat service (BN-9, Stage E controls).
//! - Disabled by default (`build.ai.enabled` = false).
//! - Non-secret settings in `settings` table (`build.ai.base_url`,
//!   `build.ai.model`, `build.ai.enabled`).
//! - API key stored ONLY in macOS Keychain via `keys::SecretStore`
//!   (service `NgWorkbench`, account `build-ai-api-key`, P-09). Never returned
//!   to the frontend, never written to DB or logs.
//! - Requests proxied through Rust via `reqwest` (rustls), 120 s timeout,
//!   1 MiB response cap, explicit context attachments only.
//! - Every send records metadata-only audit trail in `ai_audit`.

use std::io::Read;
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::core::build::{
    build_ai_user_wire_content, format_attachment_summary, parse_openai_chat_reply,
    truncate_chars, validate_ai_api_key, validate_ai_base_url, validate_ai_model,
    validate_ai_send_input, AiAttachmentInput, AiAuditEntry, AiChatMessage, AiChatSession,
    AI_KEYCHAIN_ACCOUNT, AI_KEYCHAIN_SERVICE,
};
use crate::core::domain::{new_id, now_ms};
use crate::core::keys::{KeychainStore, SecretStore};
use crate::core::repositories;
use crate::error::{AppError, AppResult, ErrorKind};

pub const AI_SETTING_BASE_URL: &str = "build.ai.base_url";
pub const AI_SETTING_MODEL: &str = "build.ai.model";
pub const AI_SETTING_ENABLED: &str = "build.ai.enabled";

pub const AI_REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_AI_RESPONSE_BYTES: u64 = 1024 * 1024;
const MAX_HISTORY_MESSAGES_SENT: usize = 20;
const MAX_SESSION_TITLE_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiConfigInfo {
    pub enabled: bool,
    pub base_url: String,
    pub model: String,
    pub provider_host: Option<String>,
    pub is_loopback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiWireMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiSendResult {
    pub user_message: AiChatMessage,
    pub assistant_message: AiChatMessage,
    pub audit: AiAuditEntry,
}

fn require_project(conn: &Connection, id: &str) -> AppResult<()> {
    repositories::get_project(conn, id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    Ok(())
}

fn require_live_session(conn: &Connection, id: &str) -> AppResult<AiChatSession> {
    repositories::get_ai_chat_session(conn, id)?
        .filter(|s| s.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "AI chat session not found"))
}

pub fn get_ai_config(conn: &Connection) -> AppResult<AiConfigInfo> {
    let enabled = repositories::get_setting(conn, AI_SETTING_ENABLED)?
        .is_some_and(|v| v.trim() == "true");
    let base_url = repositories::get_setting(conn, AI_SETTING_BASE_URL)?.unwrap_or_default();
    let model = repositories::get_setting(conn, AI_SETTING_MODEL)?.unwrap_or_default();
    let (provider_host, is_loopback) = match validate_ai_base_url(&base_url) {
        Ok((_, host, loopback)) => (Some(host), loopback),
        Err(_) => (None, false),
    };
    Ok(AiConfigInfo {
        enabled,
        base_url,
        model,
        provider_host,
        is_loopback,
    })
}

pub fn set_ai_config(
    conn: &Connection,
    enabled: bool,
    base_url: &str,
    model: &str,
) -> AppResult<AiConfigInfo> {
    let trimmed_url = base_url.trim();
    let trimmed_model = model.trim();

    let (clean_url, provider_host, is_loopback) = if enabled || !trimmed_url.is_empty() {
        let (u, host, loopback) = validate_ai_base_url(trimmed_url)?;
        (u, Some(host), loopback)
    } else {
        (String::new(), None, false)
    };
    let clean_model = if enabled || !trimmed_model.is_empty() {
        validate_ai_model(trimmed_model)?
    } else {
        String::new()
    };

    repositories::set_setting(conn, AI_SETTING_ENABLED, if enabled { "true" } else { "false" })?;
    repositories::set_setting(conn, AI_SETTING_BASE_URL, &clean_url)?;
    repositories::set_setting(conn, AI_SETTING_MODEL, &clean_model)?;

    Ok(AiConfigInfo {
        enabled,
        base_url: clean_url,
        model: clean_model,
        provider_host,
        is_loopback,
    })
}

// ---------- Keychain API key (P-09; never returned to frontend) ----------

pub fn set_ai_api_key_with(store: &dyn SecretStore, api_key: &str) -> AppResult<bool> {
    let clean = validate_ai_api_key(api_key)?;
    store.set(AI_KEYCHAIN_SERVICE, AI_KEYCHAIN_ACCOUNT, &clean)?;
    Ok(true)
}

pub fn clear_ai_api_key_with(store: &dyn SecretStore) -> AppResult<bool> {
    store.delete(AI_KEYCHAIN_SERVICE, AI_KEYCHAIN_ACCOUNT)?;
    Ok(false)
}

pub fn ai_key_status_with(store: &dyn SecretStore) -> AppResult<bool> {
    Ok(store
        .get(AI_KEYCHAIN_SERVICE, AI_KEYCHAIN_ACCOUNT)?
        .is_some_and(|v| !v.trim().is_empty()))
}

pub fn set_ai_api_key(api_key: &str) -> AppResult<bool> {
    set_ai_api_key_with(&KeychainStore, api_key)
}

pub fn clear_ai_api_key() -> AppResult<bool> {
    clear_ai_api_key_with(&KeychainStore)
}

pub fn ai_key_status() -> AppResult<bool> {
    ai_key_status_with(&KeychainStore)
}

// ---------- Sessions & audit ----------

pub fn create_ai_session(
    conn: &Connection,
    project_id: &str,
    title: &str,
) -> AppResult<AiChatSession> {
    require_project(conn, project_id)?;
    let trimmed = title.trim();
    let final_title = if trimmed.is_empty() {
        "New chat".to_string()
    } else if trimmed.chars().count() > MAX_SESSION_TITLE_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("chat title exceeds {MAX_SESSION_TITLE_CHARS} characters"),
        ));
    } else {
        trimmed.to_string()
    };
    let now = now_ms();
    let session = AiChatSession {
        id: new_id(),
        project_id: project_id.to_string(),
        title: final_title,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        revision: 0,
    };
    repositories::create_ai_chat_session(conn, &session)?;
    Ok(session)
}

pub fn list_ai_sessions(conn: &Connection, project_id: &str) -> AppResult<Vec<AiChatSession>> {
    require_project(conn, project_id)?;
    repositories::list_ai_chat_sessions(conn, project_id)
}

pub fn delete_ai_session(conn: &Connection, session_id: &str) -> AppResult<()> {
    require_live_session(conn, session_id)?;
    repositories::soft_delete_ai_chat_session(conn, session_id)
}

pub fn list_ai_messages(conn: &Connection, session_id: &str) -> AppResult<Vec<AiChatMessage>> {
    require_live_session(conn, session_id)?;
    repositories::list_ai_chat_messages(conn, session_id)
}

pub fn list_ai_audit(
    conn: &Connection,
    project_id: &str,
    limit: Option<i64>,
) -> AppResult<Vec<AiAuditEntry>> {
    require_project(conn, project_id)?;
    let bounded = limit.unwrap_or(50).clamp(1, 200);
    repositories::list_ai_audit(conn, project_id, bounded)
}

// ---------- Chat completion proxy (reqwest rustls + injectable seam) ----------

fn post_openai_blocking(
    endpoint: String,
    model: String,
    messages: Vec<AiWireMessage>,
    api_key: Option<String>,
) -> AppResult<String> {
    // Run reqwest::blocking on a fresh OS thread so callers running inside a
    // Tokio runtime never hit reqwest's "cannot drop runtime in blocking context".
    let handle = std::thread::spawn(move || -> AppResult<String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(AI_REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| {
                AppError::new(
                    ErrorKind::IntegrationUnavailable,
                    format!("could not initialize HTTP client: {e}"),
                )
            })?;
        let payload = serde_json::json!({
            "model": model,
            "messages": messages,
        });
        let mut req = client.post(&endpoint).json(&payload);
        if let Some(key) = api_key {
            req = req.bearer_auth(key);
        }
        let resp = req.send().map_err(|e| {
            // Never include credentials or full request headers in errors.
            AppError::new(
                ErrorKind::IntegrationUnavailable,
                format!("AI request failed: {e}"),
            )
        })?;
        let status = resp.status();
        let mut limited = resp.take(MAX_AI_RESPONSE_BYTES + 1);
        let mut bytes = Vec::new();
        limited.read_to_end(&mut bytes).map_err(|e| {
            AppError::new(
                ErrorKind::IntegrationUnavailable,
                format!("failed reading AI response: {e}"),
            )
        })?;
        if (bytes.len() as u64) > MAX_AI_RESPONSE_BYTES {
            return Err(AppError::new(
                ErrorKind::IntegrationUnavailable,
                "AI provider response exceeded the 1 MiB size limit",
            ));
        }
        let body = String::from_utf8_lossy(&bytes).into_owned();
        if !status.is_success() {
            let preview = truncate_chars(body.trim(), 240);
            return Err(AppError::new(
                ErrorKind::IntegrationUnavailable,
                if preview.is_empty() {
                    format!("AI provider returned HTTP {}", status.as_u16())
                } else {
                    format!("AI provider returned HTTP {}: {preview}", status.as_u16())
                },
            ));
        }
        parse_openai_chat_reply(&body)
    });
    handle.join().map_err(|_| {
        AppError::new(
            ErrorKind::IntegrationUnavailable,
            "AI request worker thread panicked",
        )
    })?
}

/// Send one user message with ONLY the explicitly attached context chips,
/// using an injectable secret store and transport closure (tested offline).
pub fn send_ai_message_with<F>(
    conn: &Connection,
    store: &dyn SecretStore,
    session_id: &str,
    prompt: &str,
    attachments: &[AiAttachmentInput],
    transport: F,
) -> AppResult<AiSendResult>
where
    F: FnOnce(&str, &str, &[AiWireMessage], Option<&str>) -> AppResult<String>,
{
    let config = get_ai_config(conn)?;
    if !config.enabled {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI chat is disabled; enable it in AI settings first",
        ));
    }
    let (base_url, provider_host, is_loopback) = validate_ai_base_url(&config.base_url)?;
    let model = validate_ai_model(&config.model)?;
    let (clean_prompt, clean_attachments) = validate_ai_send_input(prompt, attachments)?;

    let session = require_live_session(conn, session_id)?;
    let stored_key = store
        .get(AI_KEYCHAIN_SERVICE, AI_KEYCHAIN_ACCOUNT)?
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty());
    if stored_key.is_none() && !is_loopback {
        return Err(AppError::new(
            ErrorKind::Validation,
            "store an API key in macOS Keychain before sending to a remote AI host",
        ));
    }

    let existing = repositories::list_ai_chat_messages(conn, &session.id)?;
    let mut wire_messages: Vec<AiWireMessage> = existing
        .iter()
        .rev()
        .take(MAX_HISTORY_MESSAGES_SENT)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|m| AiWireMessage {
            role: m.role.clone(),
            content: m.content.clone(),
        })
        .collect();

    let wire_user_content = build_ai_user_wire_content(&clean_prompt, &clean_attachments);
    wire_messages.push(AiWireMessage {
        role: "user".to_string(),
        content: wire_user_content.clone(),
    });

    let endpoint = format!("{base_url}/chat/completions");
    let reply_text = transport(&endpoint, &model, &wire_messages, stored_key.as_deref())?;

    let attachment_labels: Vec<String> = clean_attachments.iter().map(|a| a.label.clone()).collect();
    let attachments_json = serde_json::to_string(&attachment_labels)?;
    let attachment_summary = format_attachment_summary(&clean_attachments);

    let now_user = now_ms();
    let now_assistant = now_user + 1;
    let user_msg = AiChatMessage {
        id: new_id(),
        session_id: session.id.clone(),
        role: "user".to_string(),
        content: clean_prompt,
        attachments_json,
        created_at: now_user,
        revision: 0,
    };
    let assistant_msg = AiChatMessage {
        id: new_id(),
        session_id: session.id.clone(),
        role: "assistant".to_string(),
        content: reply_text.clone(),
        attachments_json: "[]".to_string(),
        created_at: now_assistant,
        revision: 0,
    };
    let audit = AiAuditEntry {
        id: new_id(),
        project_id: session.project_id.clone(),
        session_id: Some(session.id.clone()),
        provider_host,
        model,
        attachment_summary,
        prompt_chars: wire_user_content.chars().count() as i64,
        response_chars: reply_text.chars().count() as i64,
        created_at: now_assistant,
    };

    let tx = conn.unchecked_transaction()?;
    repositories::create_ai_chat_message(&tx, &user_msg)?;
    repositories::create_ai_chat_message(&tx, &assistant_msg)?;
    repositories::create_ai_audit(&tx, &audit)?;
    repositories::touch_ai_chat_session(&tx, &session.id, now_assistant)?;
    tx.commit()?;

    Ok(AiSendResult {
        user_message: user_msg,
        assistant_message: assistant_msg,
        audit,
    })
}

pub fn send_ai_message(
    conn: &Connection,
    session_id: &str,
    prompt: &str,
    attachments: &[AiAttachmentInput],
) -> AppResult<AiSendResult> {
    send_ai_message_with(
        conn,
        &KeychainStore,
        session_id,
        prompt,
        attachments,
        |endpoint, model, messages, key| {
            post_openai_blocking(
                endpoint.to_string(),
                model.to_string(),
                messages.to_vec(),
                key.map(|k| k.to_string()),
            )
        },
    )
}
