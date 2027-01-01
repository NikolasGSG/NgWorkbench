//! Build Studio language-server-protocol client (BI-4).
//! Lightweight stdio JSON-RPC client for user-installed language servers
//! (`rust-analyzer`, `typescript-language-server`, `pyright-langserver`,
//! `gopls`, `clangd`). No runtimes are bundled; servers must be on PATH.
//!
//! Pure protocol layer: `Content-Length` framing encoder/decoder, `file://`
//! URI <-> repo-relative path conversion with repo confinement, a server
//! registry, and a workspace-edit normalizer. Managed layer: `LspState` holds
//! one server process per `(repo_id, language)`, a background reader thread
//! routes JSON-RPC responses by request ID, and `textDocument/publishDiagnostics`
//! is re-emitted as Tauri `build-lsp-diagnostics` events.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult, ErrorKind};

/// Tauri event name emitted when the LSP publishes diagnostics for a repo.
pub const BUILD_LSP_DIAGNOSTICS_EVENT: &str = "build-lsp-diagnostics";

/// Request timeout waiting for an LSP server response.
pub const LSP_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum bytes captured from one LSP server response message.
pub const LSP_MAX_MESSAGE_BYTES: usize = 1024 * 1024;

// ---------- Pure JSON-RPC / Content-Length framing ----------

/// Write one JSON-RPC message using LSP `Content-Length` framing.
fn write_message(writer: &mut impl Write, payload: &Value) -> AppResult<()> {
    let body = serde_json::to_vec(payload).map_err(|e| {
        AppError::new(ErrorKind::Validation, format!("could not serialize LSP message: {e}"))
    })?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not write LSP header: {e}"))
    })?;
    writer.write_all(&body).map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not write LSP body: {e}"))
    })?;
    writer.flush().map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not flush LSP writer: {e}"))
    })?;
    Ok(())
}

/// Read one JSON-RPC message using LSP `Content-Length` framing. Returns
/// `None` when the stream reaches EOF.
fn read_message(reader: &mut impl BufRead) -> AppResult<Option<Value>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = Vec::new();
        let n = reader
            .read_until(b'\n', &mut line)
            .map_err(|e| AppError::new(ErrorKind::Io, format!("reading LSP header: {e}")))?;
        if n == 0 {
            return Ok(None); // EOF
        }
        let trimmed = String::from_utf8_lossy(&line).trim().to_string();
        if trimmed.is_empty() {
            break; // blank line ends the header block
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = Some(
                rest.trim()
                    .parse::<usize>()
                    .map_err(|e| AppError::new(ErrorKind::Validation, format!("invalid Content-Length: {e}")))?,
            );
        }
    }
    let len = content_length.ok_or_else(|| {
        AppError::new(ErrorKind::Validation, "LSP message missing Content-Length header")
    })?;
    if len > LSP_MAX_MESSAGE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("LSP message exceeds {LSP_MAX_MESSAGE_BYTES} byte cap"),
        ));
    }
    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("reading LSP body: {e}")))?;
    let value: Value = serde_json::from_slice(&body).map_err(|e| {
        AppError::new(ErrorKind::Validation, format!("invalid LSP JSON: {e}"))
    })?;
    Ok(Some(value))
}

/// Build a JSON-RPC request payload.
fn request_payload(id: u64, method: &str, params: Value) -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    })
}

/// Build a JSON-RPC notification payload (no id).
fn notification_payload(method: &str, params: Value) -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
    })
}

/// Extract the JSON-RPC `id` from a response value, if present.
fn response_id(value: &Value) -> Option<u64> {
    value.get("id").and_then(|v| v.as_u64())
}

/// Extract the `result` from a JSON-RPC response, or the `error` message.
fn response_result(value: &Value) -> AppResult<Value> {
    if let Some(err) = value.get("error") {
        let message = err
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("LSP error");
        let code = err.get("code").and_then(|c| c.as_i64()).unwrap_or(0);
        return Err(AppError::new(
            ErrorKind::IntegrationUnavailable,
            format!("LSP error {code}: {message}"),
        ));
    }
    value
        .get("result")
        .cloned()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "LSP response has no result"))
}

// ---------- Pure file:// URI <-> repo-relative path conversion ----------

/// Convert a repo-relative path to a `file://` URI for the LSP, rejecting
/// anything that escapes the repo root (symlink/traversal confinement).
pub fn repo_path_to_uri(repo_root: &Path, rel_path: &str) -> AppResult<String> {
    let abs = repo_root.join(rel_path);
    let canonical_root = repo_root.canonicalize().map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not canonicalize repo root: {e}"))
    })?;
    let canonical_abs = abs.canonicalize().map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not canonicalize document path: {e}"))
    })?;
    // Confinement: the document must live under the repo root.
    if !canonical_abs.starts_with(&canonical_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("document path escapes repository root: {rel_path}"),
        ));
    }
    Ok(path_to_file_uri(&canonical_abs))
}

/// Convert a LSP `file://` URI back to a repo-relative path, rejecting
/// anything outside the repo root.
pub fn uri_to_repo_path(repo_root: &Path, uri: &str) -> AppResult<String> {
    let scheme = "file://";
    let without_scheme = uri
        .strip_prefix(scheme)
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "not a file:// URI"))?;
    let path = PathBuf::from(percent_decode(without_scheme));
    let canonical_root = repo_root.canonicalize().map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not canonicalize repo root: {e}"))
    })?;
    let canonical_path = path.canonicalize().map_err(|e| {
        AppError::new(ErrorKind::Io, format!("could not canonicalize URI path: {e}"))
    })?;
    if !canonical_path.starts_with(&canonical_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("LSP URI escapes repository root: {uri}"),
        ));
    }
    canonical_path
        .strip_prefix(&canonical_root)
        .map(|rel| rel.to_string_lossy().to_string())
        .map_err(|_| AppError::new(ErrorKind::Validation, "URI path is not under repository root"))
}

/// Percent-decode a URI path segment (minimal: `%XX` hex escapes).
fn percent_decode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_val(bytes[i + 1]);
            let lo = hex_val(bytes[i + 2]);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Convert an absolute filesystem path to a `file://` URI (Unix form).
fn path_to_file_uri(path: &Path) -> String {
    let display = path.to_string_lossy();
    format!("file://{display}")
}

// ---------- Server registry ----------

/// Language-server command and args for a language id. Returns `None` when no
/// server is configured for the language.
pub fn language_server_command(language: &str) -> Option<Vec<String>> {
    match language {
        "rust" => Some(vec!["rust-analyzer".to_string()]),
        "typescript" | "javascript" | "typescriptreact" | "javascriptreact" => {
            Some(vec!["typescript-language-server".to_string(), "--stdio".to_string()])
        }
        "python" => Some(vec!["pyright-langserver".to_string(), "--stdio".to_string()]),
        "go" => Some(vec!["gopls".to_string()]),
        "c" | "cpp" => Some(vec!["clangd".to_string()]),
        _ => None,
    }
}

/// Human-readable label for a language's server.
pub fn language_server_label(language: &str) -> &'static str {
    match language {
        "rust" => "rust-analyzer",
        "typescript" | "javascript" => "TypeScript Language Server",
        "typescriptreact" | "javascriptreact" => "TypeScript Language Server",
        "python" => "Pyright",
        "go" => "gopls",
        "c" | "cpp" => "clangd",
        _ => "language server",
    }
}

// ---------- Workspace-edit normalizer + repo confinement ----------

/// A single normalized document change, repo-relative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspFileChange {
    pub path: String,
    pub new_text: String,
}

/// Normalize an LSP `workspaceEdit` into repo-relative file changes, rejecting
/// any change whose URI escapes the repo root.
pub fn normalize_workspace_edit(repo_root: &Path, edit: &Value) -> AppResult<Vec<LspFileChange>> {
    let changes = edit.get("documentChanges").or_else(|| edit.get("changes"));
    let Some(changes) = changes else {
        return Ok(Vec::new());
    };
    let mut out: Vec<LspFileChange> = Vec::new();
    if let Some(arr) = changes.as_array() {
        for entry in arr {
            let uri = entry.get("uri").and_then(|v| v.as_str());
            if let Some(uri) = uri {
                let rel = uri_to_repo_path(repo_root, uri)?;
                if let Some(new_text) = entry.get("newText").and_then(|v| v.as_str()) {
                    out.push(LspFileChange {
                        path: rel,
                        new_text: new_text.to_string(),
                    });
                }
            }
        }
    }
    if let Some(obj) = changes.as_object() {
        for (uri, edits) in obj {
            let rel = uri_to_repo_path(repo_root, uri)?;
            let arr = edits.as_array().ok_or_else(|| {
                AppError::new(ErrorKind::Validation, "LSP workspace edit changes are not an array")
            })?;
            for edit_item in arr {
                let new_text = edit_item.get("newText").and_then(|v| v.as_str());
                if let Some(new_text) = new_text {
                    out.push(LspFileChange {
                        path: rel.clone(),
                        new_text: new_text.to_string(),
                    });
                }
            }
        }
    }
    Ok(out)
}

// ---------- LSP diagnostics event ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspDiagnostic {
    pub path: String,
    pub range: LspRange,
    pub severity: Option<String>,
    pub message: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspRange {
    pub start: LspPosition,
    pub end: LspPosition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspPosition {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspDiagnosticEvent {
    pub repo_id: String,
    pub diagnostics: Vec<LspDiagnostic>,
}

/// Convert `textDocument/publishDiagnostics` params into a diagnostic event,
/// converting the `file://` URI back to a repo-relative path.
pub fn publish_diagnostics_event(
    repo_root: &Path,
    repo_id: &str,
    params: &Value,
) -> AppResult<LspDiagnosticEvent> {
    let uri = params
        .get("uri")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "publishDiagnostics missing uri"))?;
    let path = uri_to_repo_path(repo_root, uri)?;
    let mut diagnostics = Vec::new();
    if let Some(arr) = params.get("diagnostics").and_then(|v| v.as_array()) {
        for item in arr {
            let range = item.get("range").cloned().unwrap_or(serde_json::json!({}));
            let start = range.get("start").cloned().unwrap_or(serde_json::json!({}));
            let end = range.get("end").cloned().unwrap_or(serde_json::json!({}));
            diagnostics.push(LspDiagnostic {
                path: path.clone(),
                range: LspRange {
                    start: LspPosition {
                        line: start.get("line").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        character: start
                            .get("character")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as u32,
                    },
                    end: LspPosition {
                        line: end.get("line").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        character: end
                            .get("character")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as u32,
                    },
                },
                severity: item.get("severity").and_then(|v| v.as_u64()).map(|s| match s {
                    1 => "error".to_string(),
                    2 => "warning".to_string(),
                    3 => "information".to_string(),
                    4 => "hint".to_string(),
                    _ => format!("severity-{s}"),
                }),
                message: item.get("message").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                source: item.get("source").and_then(|v| v.as_str()).map(|s| s.to_string()),
            });
        }
    }
    Ok(LspDiagnosticEvent {
        repo_id: repo_id.to_string(),
        diagnostics,
    })
}

// ---------- Command response types mirrored to `src/core-api/types.ts` LSP DTOs ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspStatus {
    pub repo_id: String,
    pub language: String,
    pub running: bool,
    pub server_command: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspDocInfo {
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspLocation {
    pub uri: String,
    pub range: LspRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspHover {
    pub contents: String,
    pub range: Option<LspRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspCompletionItem {
    pub label: String,
    pub kind: Option<u32>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspCompletion {
    pub is_incomplete: bool,
    pub items: Vec<LspCompletionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspRenamePreview {
    pub changes: Vec<LspFileChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspApplyResult {
    pub changes_applied: usize,
}

// ---------- LSP protocol payload builders (pub(crate) for commands/mod.rs) ----------

pub(crate) fn initialize_params(repo_root: &Path) -> AppResult<Value> {
    let uri = path_to_file_uri(repo_root);
    Ok(serde_json::json!({
        "processId": serde_json::Value::Null,
        "rootUri": uri,
        "rootPath": repo_root.to_string_lossy(),
        "capabilities": {
            "textDocument": {
                "synchronization": { "dynamicRegistration": false },
                "diagnostics": { "relatedInformation": true },
                "definition": { "dynamicRegistration": false },
                "references": { "dynamicRegistration": false },
                "hover": { "dynamicRegistration": false },
                "completion": { "dynamicRegistration": false },
                "rename": { "dynamicRegistration": false },
                "codeAction": { "dynamicRegistration": false }
            },
            "workspace": { "edit": { "documentChanges": true } }
        }
    }))
}

pub(crate) fn did_open_params(uri: &str, language_id: &str, version: i32, text: &str) -> Value {
    serde_json::json!({
        "textDocument": {
            "uri": uri,
            "languageId": language_id,
            "version": version,
            "text": text
        }
    })
}

pub(crate) fn did_change_params(uri: &str, version: i32, content_changes: &[Value]) -> Value {
    serde_json::json!({
        "textDocument": { "uri": uri, "version": version },
        "contentChanges": content_changes
    })
}

pub(crate) fn did_save_params(uri: &str) -> Value {
    serde_json::json!({ "textDocument": { "uri": uri } })
}

pub(crate) fn did_close_params(uri: &str) -> Value {
    serde_json::json!({ "textDocument": { "uri": uri } })
}

pub(crate) fn position_params(uri: &str, line: u32, character: u32) -> Value {
    serde_json::json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character }
    })
}

pub(crate) fn rename_params(uri: &str, line: u32, character: u32, new_name: &str) -> Value {
    serde_json::json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character },
        "newName": new_name
    })
}

pub(crate) fn code_action_params(uri: &str, start_line: u32, start_char: u32, end_line: u32, end_char: u32) -> Value {
    serde_json::json!({
        "textDocument": { "uri": uri },
        "range": {
            "start": { "line": start_line, "character": start_char },
            "end": { "line": end_line, "character": end_char }
        },
        "context": { "diagnostics": [] }
    })
}

// ---------- Managed LSP server subprocess ----------

type LspEmit = Arc<Box<dyn Fn(LspDiagnosticEvent) + Send + Sync + 'static>>;

pub(crate) struct LspServer {
    repo_id: String,
    language: String,
    repo_root: PathBuf,
    child: Mutex<Option<Child>>,
    stdin: Mutex<Option<BufWriter<ChildStdin>>>,
    next_id: AtomicU64,
    pending: Mutex<HashMap<u64, mpsc::Sender<AppResult<Value>>>>,
}

impl LspServer {
    /// Spawn the language server for `language` rooted at `repo_root`, run
    /// `initialize`, and return a handle. `emit` is invoked for diagnostics.
    fn spawn(
        repo_id: &str,
        language: &str,
        repo_root: &Path,
        emit: LspEmit,
    ) -> AppResult<Arc<LspServer>> {
        let command = language_server_command(language).ok_or_else(|| {
            AppError::new(
                ErrorKind::IntegrationUnavailable,
                format!("no language server configured for '{language}'"),
            )
        })?;
        let mut cmd = Command::new(&command[0]);
        if command.len() > 1 {
            cmd.args(&command[1..]);
        }
        cmd.current_dir(repo_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| {
            AppError::new(
                ErrorKind::IntegrationUnavailable,
                format!("could not start language server '{language}': {e}"),
            )
        })?;
        let stdin = child.stdin.take().ok_or_else(|| {
            AppError::new(ErrorKind::IntegrationUnavailable, "language server has no stdin")
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            AppError::new(ErrorKind::IntegrationUnavailable, "language server has no stdout")
        })?;

        let server = Arc::new(LspServer {
            repo_id: repo_id.to_string(),
            language: language.to_string(),
            repo_root: repo_root.to_path_buf(),
            child: Mutex::new(Some(child)),
            stdin: Mutex::new(Some(BufWriter::new(stdin))),
            next_id: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
        });

        // Send initialize + initialized notifications.
        {
            let init = initialize_params(repo_root)?;
            let (tx, rx) = mpsc::channel();
            {
                let mut pending = server.pending.lock().map_err(|e| {
                    AppError::new(ErrorKind::Db, format!("lsp pending lock poisoned: {e}"))
                })?;
                pending.insert(1, tx);
            }
            let mut stdin = server.stdin.lock().map_err(|e| {
                AppError::new(ErrorKind::Db, format!("lsp stdin lock poisoned: {e}"))
            })?;
            let writer = stdin.as_mut().expect("stdin initialised above");
            write_message(writer, &request_payload(1, "initialize", init))?;
            let _result = rx.recv_timeout(LSP_REQUEST_TIMEOUT).map_err(|_| {
                AppError::new(ErrorKind::IntegrationUnavailable, "LSP initialize timed out")
            })??;
            write_message(writer, &notification_payload("initialized", serde_json::json!({})))?;
        }

        // Start the background reader thread.
        let reader_server = Arc::clone(&server);
        let reader_emit = Arc::clone(&emit);
        let reader_repo_root = server.repo_root.clone();
        let reader_repo_id = server.repo_id.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_message(&mut reader) {
                    Ok(Some(value)) => {
                        if let Some(id) = response_id(&value) {
                            // Response to a pending request.
                            let result = response_result(&value);
                            let sender = {
                                let mut pending = reader_server
                                    .pending
                                    .lock()
                                    .map_err(|e| {
                                        AppError::new(ErrorKind::Db, format!("lsp pending lock poisoned: {e}"))
                                    })
                                    .ok();
                                pending.as_mut().and_then(|p| p.remove(&id))
                            };
                            if let Some(sender) = sender {
                                let _ = sender.send(result);
                            }
                        } else if let Some(method) = value.get("method").and_then(|v| v.as_str()) {
                            if method == "textDocument/publishDiagnostics" {
                                let params =
                                    value.get("params").cloned().unwrap_or(Value::Null);
                                let event = match publish_diagnostics_event(
                                    &reader_repo_root,
                                    &reader_repo_id,
                                    &params,
                                ) {
                                    Ok(ev) => ev,
                                    Err(_) => continue,
                                };
                                reader_emit(event);
                            }
                        }
                    }
                    Ok(None) => break, // EOF
                    Err(_) => break,
                }
            }
            // Stream ended: fail all pending requests.
            let mut pending = reader_server.pending.lock().map_err(|e| {
                AppError::new(ErrorKind::Db, format!("lsp pending lock poisoned: {e}"))
            }).ok();
            if let Some(p) = pending.as_mut() {
                for (_id, sender) in p.drain() {
                    let _ = sender.send(Err(AppError::new(
                        ErrorKind::IntegrationUnavailable,
                        "language server stream closed",
                    )));
                }
            }
        });

        Ok(server)
    }

    /// Send a JSON-RPC request and wait for the response.
    pub(crate) fn send_request(&self, method: &str, params: Value) -> AppResult<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        {
            let mut pending = self.pending.lock().map_err(|e| {
                AppError::new(ErrorKind::Db, format!("lsp pending lock poisoned: {e}"))
            })?;
            pending.insert(id, tx);
        }
        let mut stdin = self.stdin.lock().map_err(|e| {
            AppError::new(ErrorKind::Db, format!("lsp stdin lock poisoned: {e}"))
        })?;
        let writer = stdin.as_mut().expect("stdin initialised above");
        write_message(writer, &request_payload(id, method, params))?;
        rx.recv_timeout(LSP_REQUEST_TIMEOUT).map_err(|_| {
            AppError::new(ErrorKind::IntegrationUnavailable, format!("LSP request '{method}' timed out"))
        })?
    }

    pub(crate) fn send_notification(&self, method: &str, params: Value) -> AppResult<()> {
        let mut stdin = self.stdin.lock().map_err(|e| {
            AppError::new(ErrorKind::Db, format!("lsp stdin lock poisoned: {e}"))
        })?;
        let writer = stdin.as_mut().expect("stdin initialised above");
        write_message(writer, &notification_payload(method, params))
    }
}

impl Drop for LspServer {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            if let Some(mut c) = child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

// ---------- Managed LSP state (one server per (repo_id, language)) ----------

/// Managed LSP client state. One server process per `(repo_id, language)`.
/// Lazily started on first document open; diagnostics are broadcast through
/// the `emit` closure provided via `set_emit`.
#[derive(Default)]
pub struct LspState {
    servers: Mutex<HashMap<(String, String), Arc<LspServer>>>,
    emit: Mutex<Option<LspEmit>>,
}

impl LspState {
    /// Set the diagnostics emit closure (called once from the Tauri command
    /// layer, which holds the `AppHandle`).
    pub fn set_emit(&self, emit: Box<dyn Fn(LspDiagnosticEvent) + Send + Sync + 'static>) {
        let mut guard = self.emit.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(Arc::new(emit));
    }

    /// Ensure a server exists for `(repo_id, language)`, spawning it if needed.
    /// `repo_root` is the canonical absolute repo path.
    pub fn ensure_server(&self, repo_id: &str, language: &str, repo_root: &Path) -> AppResult<Arc<LspServer>> {
        let key = (repo_id.to_string(), language.to_string());
        let mut map = self.servers.lock().map_err(|e| e.into_inner()).ok();
        let g = map.as_mut().ok_or_else(|| AppError::new(ErrorKind::Db, "lsp servers lock poisoned"))?;
        if let Some(existing) = g.get(&key) {
            return Ok(Arc::clone(existing));
        }
        let emit = {
            let guard = self.emit.lock().unwrap_or_else(|e| e.into_inner());
            (*guard).as_ref().map(Arc::clone).unwrap_or_else(|| {
                Arc::new(Box::new(|_: LspDiagnosticEvent| {}))
            })
        };
        let server = LspServer::spawn(repo_id, language, repo_root, emit)?;
        g.insert(key, Arc::clone(&server));
        Ok(server)
    }

    /// Look up an existing server without spawning.
    pub fn server(&self, repo_id: &str, language: &str) -> Option<Arc<LspServer>> {
        let map = self.servers.lock().map_err(|e| e.into_inner()).ok()?;
        map.get(&(repo_id.to_string(), language.to_string())).cloned()
    }

    /// Shut down and remove the server for `(repo_id, language)`.
    pub fn shutdown(&self, repo_id: &str, language: &str) -> AppResult<()> {
        let key = (repo_id.to_string(), language.to_string());
        let server = {
            let mut map = self.servers.lock().map_err(|e| e.into_inner()).ok();
            let g = map.as_mut().ok_or_else(|| AppError::new(ErrorKind::Db, "lsp servers lock poisoned"))?;
            g.remove(&key)
        };
        if let Some(server) = server {
            // Graceful shutdown + exit.
            let _ = server.send_request("shutdown", Value::Null);
            let _ = server.send_notification("exit", Value::Null);
            if let Ok(mut child) = server.child.lock() {
                if let Some(mut c) = child.take() {
                    let _ = c.kill();
                }
            }
        }
        Ok(())
    }

    /// Count of active servers (for status).
    pub fn server_count(&self) -> usize {
        self.servers.lock().map_err(|e| e.into_inner()).map(|m| m.len()).unwrap_or(0)
    }
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_server_registry_returns_known_servers() {
        assert!(language_server_command("rust").is_some());
        assert!(language_server_command("typescript").is_some());
        assert!(language_server_command("python").is_some());
        assert!(language_server_command("go").is_some());
        assert!(language_server_command("cpp").is_some());
        assert!(language_server_command("unknown-lang").is_none());
        assert_eq!(language_server_label("rust"), "rust-analyzer");
    }

    #[test]
    fn repo_path_to_uri_and_uri_to_repo_path_round_trip() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "").unwrap();
        let uri = repo_path_to_uri(&root, "src/main.rs").unwrap();
        assert!(uri.starts_with("file://"));
        let rel = uri_to_repo_path(&root, &uri).unwrap();
        assert_eq!(rel, "src/main.rs");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn uri_to_repo_path_rejects_escape_outside_repo() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(uri_to_repo_path(&root, "file:///etc/passwd").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn repo_path_to_uri_rejects_traversal() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(repo_path_to_uri(&root, "../../../etc/passwd").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn normalize_workspace_edit_document_changes() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "").unwrap();
        std::fs::write(root.join("src/lib.rs"), "").unwrap();
        let root_str = root.to_string_lossy();
        let edit = serde_json::json!({
            "documentChanges": [
                { "uri": format!("file://{}/src/main.rs", root_str), "newText": "fn main() {}" },
                { "uri": format!("file://{}/src/lib.rs", root_str), "newText": "pub mod foo;" }
            ]
        });
        let changes = normalize_workspace_edit(&root, &edit).unwrap();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].path, "src/main.rs");
        assert_eq!(changes[0].new_text, "fn main() {}");
        assert_eq!(changes[1].path, "src/lib.rs");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn normalize_workspace_edit_rejects_escape() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&root).unwrap();
        let edit = serde_json::json!({
            "changes": {
                "file:///etc/passwd": [{ "newText": "evil" }]
            }
        });
        assert!(normalize_workspace_edit(&root, &edit).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn normalize_workspace_edit_empty() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&root).unwrap();
        let changes = normalize_workspace_edit(&root, &serde_json::json!({})).unwrap();
        assert!(changes.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_and_read_message_round_trip() {
        let payload = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "test", "params": {}});
        let mut buf = Vec::new();
        write_message(&mut buf, &payload).unwrap();
        let mut reader = std::io::Cursor::new(buf);
        let read = read_message(&mut reader).unwrap().unwrap();
        assert_eq!(read, payload);
    }

    #[test]
    fn percent_decode_handles_hex_escapes() {
        assert_eq!(percent_decode("file:///tmp/my%20file.rs"), "file:///tmp/my file.rs");
        assert_eq!(percent_decode("plain"), "plain");
    }

    #[test]
    fn lsp_state_server_count_and_shutdown() {
        let state = LspState::default();
        assert_eq!(state.server_count(), 0);
        // Shutdown of a non-existent server is a no-op, not an error.
        assert!(state.shutdown("nope", "rust").is_ok());
    }

    #[test]
    fn response_result_extracts_and_errors() {
        let ok = serde_json::json!({"jsonrpc": "2.0", "id": 1, "result": {"ok": true}});
        assert!(response_result(&ok).is_ok());
        let err = serde_json::json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32600, "message": "boom"}});
        assert!(response_result(&err).is_err());
        let no_result = serde_json::json!({"jsonrpc": "2.0", "id": 1});
        assert!(response_result(&no_result).is_err());
    }

    #[test]
    fn response_id_extraction() {
        let req = serde_json::json!({"jsonrpc": "2.0", "id": 42, "method": "x"});
        assert_eq!(response_id(&req), Some(42));
        let notif = serde_json::json!({"jsonrpc": "2.0", "method": "x"});
        assert_eq!(response_id(&notif), None);
    }

    #[test]
    fn publish_diagnostics_event_converts_uri() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "").unwrap();
        let root_str = root.to_string_lossy();
        let params = serde_json::json!({
            "uri": format!("file://{}/src/main.rs", root_str),
            "diagnostics": [{
                "range": {"start": {"line": 2, "character": 4}, "end": {"line": 2, "character": 8}},
                "severity": 1,
                "message": "unused variable",
                "source": "rust-analyzer"
            }]
        });
        let event = publish_diagnostics_event(&root, "repo-1", &params).unwrap();
        assert_eq!(event.repo_id, "repo-1");
        assert_eq!(event.diagnostics.len(), 1);
        assert_eq!(event.diagnostics[0].path, "src/main.rs");
        assert_eq!(event.diagnostics[0].severity, Some("error".to_string()));
        assert_eq!(event.diagnostics[0].message, "unused variable");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn publish_diagnostics_event_rejects_escape() {
        let root = std::env::temp_dir().join(format!("ngw-lsp-{:?}", std::thread::current().id()));
        std::fs::create_dir_all(&root).unwrap();
        let params = serde_json::json!({
            "uri": "file:///etc/passwd",
            "diagnostics": []
        });
        assert!(publish_diagnostics_event(&root, "repo-1", &params).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
