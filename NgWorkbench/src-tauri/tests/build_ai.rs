//! Integration tests for Build Studio AI chat (BN-9, Stage E controls).
//! Uses an in-memory `SecretStore` and an injected mock transport so no live
//! macOS Keychain prompt or network request ever happens in tests.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use ngworkbench_lib::core::build::AiAttachmentInput;
use ngworkbench_lib::core::build_ai::{
    ai_key_status_with, clear_ai_api_key_with, create_ai_session, delete_ai_session,
    get_ai_config, list_ai_audit, list_ai_messages, list_ai_sessions, send_ai_message_with,
    set_ai_api_key_with, set_ai_config,
};
use ngworkbench_lib::core::domain::Project;
use ngworkbench_lib::core::keys::SecretStore;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::create_project;
use ngworkbench_lib::error::{AppError, AppResult, ErrorKind};

const KEY: [u8; 32] = [0x61; 32];

fn tmp(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("ngw-build-ai-{name}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[derive(Default)]
struct MemorySecretStore {
    entries: Mutex<HashMap<(String, String), String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, service: &str, account: &str) -> AppResult<Option<String>> {
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }
    fn set(&self, service: &str, account: &str, secret: &str) -> AppResult<()> {
        self.entries
            .lock()
            .unwrap()
            .insert((service.to_string(), account.to_string()), secret.to_string());
        Ok(())
    }
    fn delete(&self, service: &str, account: &str) -> AppResult<()> {
        self.entries
            .lock()
            .unwrap()
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

#[test]
fn ai_config_defaults_off_and_keychain_store_never_exposes_secret() {
    let p = tmp("config-key");
    let conn = open_cache(&p, &KEY).unwrap();
    let store = MemorySecretStore::default();

    // Stage E: disabled by default.
    let initial = get_ai_config(&conn).unwrap();
    assert!(!initial.enabled);
    assert_eq!(initial.base_url, "");
    assert_eq!(initial.model, "");
    assert!(!ai_key_status_with(&store).unwrap());

    // Enabling requires valid URL + model.
    assert_eq!(
        set_ai_config(&conn, true, "", "gpt-4o-mini").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        set_ai_config(&conn, true, "https://api.openai.com/v1", "")
            .unwrap_err()
            .kind,
        ErrorKind::Validation
    );

    let saved = set_ai_config(&conn, true, "https://api.openai.com/v1/", "gpt-4o-mini").unwrap();
    assert!(saved.enabled);
    assert_eq!(saved.base_url, "https://api.openai.com/v1");
    assert_eq!(saved.provider_host.as_deref(), Some("api.openai.com"));
    assert!(!saved.is_loopback);
    assert_eq!(get_ai_config(&conn).unwrap(), saved);

    // Keychain set/status/clear (bool only).
    assert_eq!(
        set_ai_api_key_with(&store, "   ").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert!(set_ai_api_key_with(&store, "sk-secret-value-123").unwrap());
    assert!(ai_key_status_with(&store).unwrap());
    assert!(!clear_ai_api_key_with(&store).unwrap());
    assert!(!ai_key_status_with(&store).unwrap());

    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn ai_send_enforces_stage_e_boundary_records_audit_and_never_stores_key() {
    let p = tmp("send-audit");
    let conn = open_cache(&p, &KEY).unwrap();
    let store = MemorySecretStore::default();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();

    let session = create_ai_session(&conn, &proj.id, "Code review").unwrap();
    assert_eq!(list_ai_sessions(&conn, &proj.id).unwrap().len(), 1);

    // Refused while disabled.
    assert_eq!(
        send_ai_message_with(&conn, &store, &session.id, "hello", &[], |_, _, _, _| {
            unreachable!("disabled must not invoke transport")
        })
        .unwrap_err()
        .kind,
        ErrorKind::Validation
    );

    // Enabled for remote host without key -> refused before transport.
    set_ai_config(&conn, true, "https://api.example.test/v1", "model-x").unwrap();
    assert_eq!(
        send_ai_message_with(&conn, &store, &session.id, "hello", &[], |_, _, _, _| {
            unreachable!("missing key must not invoke transport")
        })
        .unwrap_err()
        .kind,
        ErrorKind::Validation
    );

    // Store key in Keychain and send with explicit attachment.
    let secret = "sk-top-secret-never-store-in-db";
    set_ai_api_key_with(&store, secret).unwrap();
    let attachments = vec![AiAttachmentInput {
        label: "src/app.ts:10-12".to_string(),
        content: "const n: number = 1;".to_string(),
    }];

    let mut captured_endpoint = String::new();
    let mut captured_wire = String::new();
    let mut captured_key = String::new();

    let res = send_ai_message_with(
        &conn,
        &store,
        &session.id,
        "Explain n",
        &attachments,
        |endpoint, model, messages, key| {
            captured_endpoint = endpoint.to_string();
            captured_key = key.unwrap_or("").to_string();
            assert_eq!(model, "model-x");
            assert_eq!(messages.len(), 1);
            captured_wire = messages[0].content.clone();
            Ok("```ts\nconst n: number = 2;\n```".to_string())
        },
    )
    .unwrap();

    assert_eq!(captured_endpoint, "https://api.example.test/v1/chat/completions");
    assert_eq!(captured_key, secret);
    assert!(captured_wire.contains("src/app.ts:10-12"));
    assert!(captured_wire.contains("const n: number = 1;"));
    assert!(captured_wire.ends_with("Explain n"));

    // Messages and metadata-only audit persisted.
    let msgs = list_ai_messages(&conn, &session.id).unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].role, "user");
    assert_eq!(msgs[0].content, "Explain n");
    assert!(msgs[0].attachments_json.contains("src/app.ts:10-12"));
    assert_eq!(msgs[1].role, "assistant");
    assert!(msgs[1].content.contains("const n: number = 2;"));

    let audits = list_ai_audit(&conn, &proj.id, None).unwrap();
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].id, res.audit.id);
    assert_eq!(audits[0].provider_host, "api.example.test");
    assert_eq!(audits[0].model, "model-x");
    assert_eq!(audits[0].attachment_summary, "src/app.ts:10-12 (20 chars)");
    assert!(audits[0].prompt_chars > 20);
    assert!(audits[0].response_chars > 0);
    // Secret never appears in DB rows.
    assert!(!audits[0].provider_host.contains(secret));
    assert!(!audits[0].attachment_summary.contains(secret));
    assert!(!msgs[0].content.contains(secret));

    // Loopback provider works without a Keychain key.
    clear_ai_api_key_with(&store).unwrap();
    set_ai_config(&conn, true, "http://localhost:11434/v1", "llama3").unwrap();
    let local_res = send_ai_message_with(
        &conn,
        &store,
        &session.id,
        "Ping local",
        &[],
        |endpoint, _, messages, key| {
            assert_eq!(endpoint, "http://localhost:11434/v1/chat/completions");
            assert!(key.is_none());
            // History includes the prior 2 messages + this new user message.
            assert_eq!(messages.len(), 3);
            Ok("Pong".to_string())
        },
    )
    .unwrap();
    assert_eq!(local_res.audit.provider_host, "localhost");
    assert_eq!(local_res.audit.attachment_summary, "none");

    // Transport error returns IntegrationUnavailable and writes nothing.
    let before_msgs = list_ai_messages(&conn, &session.id).unwrap().len();
    let before_audits = list_ai_audit(&conn, &proj.id, None).unwrap().len();
    let fail = send_ai_message_with(&conn, &store, &session.id, "Fail", &[], |_, _, _, _| {
        Err(AppError::new(
            ErrorKind::IntegrationUnavailable,
            "connection refused",
        ))
    })
    .unwrap_err();
    assert_eq!(fail.kind, ErrorKind::IntegrationUnavailable);
    assert_eq!(list_ai_messages(&conn, &session.id).unwrap().len(), before_msgs);
    assert_eq!(list_ai_audit(&conn, &proj.id, None).unwrap().len(), before_audits);

    // Soft-deleting a session removes it from lists and blocks future sends.
    delete_ai_session(&conn, &session.id).unwrap();
    assert!(list_ai_sessions(&conn, &proj.id).unwrap().is_empty());
    assert_eq!(
        list_ai_messages(&conn, &session.id).unwrap_err().kind,
        ErrorKind::NotFound
    );

    drop(conn);
    let _ = std::fs::remove_file(&p);
}
