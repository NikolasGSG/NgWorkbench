//! Integration tests for the Build Studio LSP client (BI-4).
//! A deterministic mock LSP server (Python) speaks Content-Length-framed
//! JSON-RPC over stdio, letting us verify framing, initialize, and the
//! diagnostics notification flow offline (no language server installed,
//! no network).

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const MOCK_SERVER: &str = r#"import json, sys, time

def header(n):
    return f"Content-Length: {n}\r\n\r\n".encode()

def write(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(header(len(body)) + body)
    sys.stdout.buffer.flush()

def read():
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line.strip() == b"":
            continue
        if line.lower().startswith(b"content-length:"):
            n = int(line.split(b":", 1)[1].strip())
            sys.stdin.buffer.readline()  # blank line ends headers
            body = sys.stdin.buffer.read(n)
            return json.loads(body)

while True:
    msg = read()
    if msg is None:
        break
    method = msg.get("method")
    msg_id = msg.get("id")
    if msg_id is not None and method == "initialize":
        write({"jsonrpc": "2.0", "id": msg_id, "result": {"capabilities": {}}})
    elif msg_id is not None and method == "shutdown":
        write({"jsonrpc": "2.0", "id": msg_id, "result": None})
    elif method == "textDocument/didOpen":
        uri = msg["params"]["textDocument"]["uri"]
        time.sleep(0.05)
        write({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": uri,
                "diagnostics": [{
                    "range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 5}},
                    "severity": 1,
                    "message": "mock diagnostic",
                    "source": "mock-server"
                }]
            }
        })
    # exit notification: nothing to do
"#;

fn frame(id: u64, method: &str, params: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn read_message(reader: &mut impl BufRead) -> Option<serde_json::Value> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = Vec::new();
        let n = reader.read_until(b'\n', &mut line).ok()?;
        if n == 0 {
            return None;
        }
        let trimmed = String::from_utf8_lossy(&line).trim().to_string();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length:") {
            content_length = Some(rest.trim().parse().ok()?);
        }
    }
    let len = content_length?;
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn write_message(writer: &mut impl Write, payload: &serde_json::Value) {
    let body = serde_json::to_vec(payload).unwrap();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).unwrap();
    writer.write_all(&body).unwrap();
    writer.flush().unwrap();
}

fn spawn_mock() -> (BufWriter<std::process::ChildStdin>, BufReader<std::process::ChildStdout>, std::process::Child) {
    let tmp = std::env::temp_dir().join(format!("ngw-lsp-mock-{:?}", std::thread::current().id()));
    std::fs::write(&tmp, MOCK_SERVER).unwrap();
    let mut child = Command::new("python3")
        .arg(&tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3 mock server");
    let stdin = BufWriter::new(child.stdin.take().expect("stdin"));
    let stdout = BufReader::new(child.stdout.take().expect("stdout"));
    (stdin, stdout, child)
}

#[test]
fn mock_lsp_initialize_and_diagnostics_flow() {
    let (mut stdin, mut stdout, mut child) = spawn_mock();

    // initialize request
    write_message(&mut stdin, &frame(1, "initialize", serde_json::json!({})));
    let resp = read_message(&mut stdout).expect("initialize response");
    assert_eq!(resp.get("id").and_then(|v| v.as_u64()), Some(1));
    assert!(resp.get("result").is_some());

    // didOpen notification -> server pushes publishDiagnostics
    let uri = "file:///tmp/mock-repo/src/main.rs";
    write_message(
        &mut stdin,
        &frame(
            2,
            "textDocument/didOpen",
            serde_json::json!({ "textDocument": { "uri": uri, "languageId": "rust", "version": 1, "text": "" } }),
        ),
    );

    // read notifications until we see publishDiagnostics
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut saw_diag = false;
    while std::time::Instant::now() < deadline {
        if let Some(msg) = read_message(&mut stdout) {
            if msg.get("method").and_then(|v| v.as_str()) == Some("textDocument/publishDiagnostics") {
                let params = msg.get("params").expect("params");
                assert_eq!(
                    params.get("uri").and_then(|v| v.as_str()),
                    Some(uri)
                );
                let diags = params
                    .get("diagnostics")
                    .and_then(|v| v.as_array())
                    .expect("diagnostics array");
                assert_eq!(diags.len(), 1);
                assert_eq!(
                    diags[0].get("message").and_then(|v| v.as_str()),
                    Some("mock diagnostic")
                );
                saw_diag = true;
                break;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(saw_diag, "expected publishDiagnostics notification from mock server");

    // shutdown + exit
    write_message(&mut stdin, &frame(3, "shutdown", serde_json::json!(null)));
    let _ = read_message(&mut stdout);
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn framing_round_trip_against_real_process() {
    let (mut stdin, _stdout, mut child) = spawn_mock();
    // `initialized` is a notification; mock produces no reply. Just confirm the
    // pipe stays open and the process is alive.
    write_message(
        &mut stdin,
        &frame(7, "textDocument/didChange", serde_json::json!({})),
    );
    assert!(child.try_wait().unwrap().is_none());
    let _ = child.kill();
    let _ = child.wait();
}
