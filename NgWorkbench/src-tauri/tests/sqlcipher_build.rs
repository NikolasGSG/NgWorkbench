//! O-10 build verification: SQLCipher + FTS5 on the Ventura Intel toolchain,
//! bundled SQLite >= 3.54.0 (D-021 / CVE-2026-119375), CommonCrypto backend.
//! These tests exercise the real persistence helper, not mocks.

use ngworkbench_lib::core::persistence::open_encrypted;
use rusqlite::Connection;

fn tmp_db(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("ngw-o10-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn bundled_sqlite_meets_pin() {
    let conn = Connection::open_in_memory().unwrap();
    let v: String = conn
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .unwrap();
    let parts: Vec<u32> = v.split('.').map(|s| s.parse().unwrap()).collect();
    assert!(
        parts >= vec![3, 54, 0],
        "bundled SQLite {v} is below the approved 3.54.0 pin (D-021)"
    );
}

#[test]
fn sqlcipher_encrypts_roundtrips_and_rejects_wrong_key() {
    let path = tmp_db("roundtrip");
    let key = [7u8; 32];

    {
        let conn = open_encrypted(&path, &key).unwrap();
        let cipher: String = conn
            .query_row("PRAGMA cipher_version", [], |r| r.get(0))
            .unwrap();
        assert!(!cipher.is_empty(), "SQLCipher cipher_version is empty");
        conn.execute_batch(
            "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
             INSERT INTO t(v) VALUES('secret');",
        )
        .unwrap();
    }

    {
        let conn = open_encrypted(&path, &key).unwrap();
        let v: String = conn
            .query_row("SELECT v FROM t WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, "secret");
    }

    {
        let wrong = [9u8; 32];
        assert!(
            open_encrypted(&path, &wrong).is_err(),
            "wrong key unexpectedly opened the encrypted database"
        );
    }

    let bytes = std::fs::read(&path).unwrap();
    assert!(
        !bytes.windows(6).any(|w| w == b"secret"),
        "plaintext found in the encrypted database file"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn fts5_is_available() {
    let path = tmp_db("fts5");
    let key = [3u8; 32];
    let conn = open_encrypted(&path, &key).unwrap();
    conn.execute_batch(
        "CREATE VIRTUAL TABLE notes USING fts5(body);
         INSERT INTO notes(body) VALUES('field station workbench');",
    )
    .unwrap();
    let n: i64 = conn
        .query_row(
            "SELECT count(*) FROM notes WHERE notes MATCH 'workbench'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
    let _ = std::fs::remove_file(&path);
}