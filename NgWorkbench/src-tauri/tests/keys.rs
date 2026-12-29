//! O-09 / D-030 key management: raw 32-byte key generation, hex codec,
//! get-or-create via a secret store, and SQLCipher rekey rotation.
//! Headless tests use an in-memory store; the live Keychain test is #[ignore].

use std::cell::RefCell;
use std::collections::HashMap;

use ngworkbench_lib::core::keys::{
    generate_raw_key, hex_decode, hex_encode, load_or_create_key, rotate_key, SecretStore, KEY_LEN,
};
use ngworkbench_lib::core::persistence::open_encrypted;
use ngworkbench_lib::error::{AppResult, ErrorKind};

struct MemoryStore(RefCell<HashMap<(String, String), String>>);

impl MemoryStore {
    fn new() -> Self {
        Self(RefCell::new(HashMap::new()))
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, service: &str, account: &str) -> AppResult<Option<String>> {
        Ok(self
            .0
            .borrow()
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }
    fn set(&self, service: &str, account: &str, secret: &str) -> AppResult<()> {
        self.0
            .borrow_mut()
            .insert((service.to_string(), account.to_string()), secret.to_string());
        Ok(())
    }
    fn delete(&self, service: &str, account: &str) -> AppResult<()> {
        self.0
            .borrow_mut()
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

#[test]
fn generate_raw_key_is_32_bytes_and_random() {
    let a = generate_raw_key().unwrap();
    let b = generate_raw_key().unwrap();
    assert_eq!(a.len(), KEY_LEN);
    assert_ne!(a, b, "two generated keys must differ");
}

#[test]
fn hex_roundtrips() {
    let k = generate_raw_key().unwrap();
    let h = hex_encode(&k);
    assert_eq!(h.len(), 64);
    assert_eq!(hex_decode(&h).unwrap(), k.to_vec());
}

#[test]
fn hex_decode_rejects_invalid() {
    assert!(hex_decode("abc").is_err(), "odd length must fail");
    assert!(hex_decode("zz").is_err(), "non-hex must fail");
}

#[test]
fn load_or_create_creates_then_loads_same_key() {
    let store = MemoryStore::new();
    let k1 = load_or_create_key(&store, "NgWorkbench", "cache-db-key").unwrap();
    assert!(store.get("NgWorkbench", "cache-db-key").unwrap().is_some());
    let k2 = load_or_create_key(&store, "NgWorkbench", "cache-db-key").unwrap();
    assert_eq!(k1, k2, "second call must load the persisted key");
}

#[test]
fn load_or_create_rejects_wrong_length_stored_secret() {
    let store = MemoryStore::new();
    store.set("NgWorkbench", "cache-db-key", "abcd").unwrap();
    let err = load_or_create_key(&store, "NgWorkbench", "cache-db-key").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn rotate_key_rekeys_database() {
    let path = std::env::temp_dir().join(format!("ngw-rotate-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let old = [1u8; 32];
    let new = [2u8; 32];
    {
        let conn = open_encrypted(&path, &old).unwrap();
        conn.execute_batch("CREATE TABLE t(v TEXT); INSERT INTO t VALUES('x');")
            .unwrap();
        rotate_key(&conn, &new).unwrap();
    }
    {
        let conn = open_encrypted(&path, &new).unwrap();
        let v: String = conn.query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "x");
    }
    assert!(
        open_encrypted(&path, &old).is_err(),
        "old key must fail after rekey"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
#[ignore = "requires live macOS Keychain access; may prompt the user"]
fn keychain_store_roundtrip_live() {
    use ngworkbench_lib::core::keys::KeychainStore;
    let store = KeychainStore;
    let svc = "NgWorkbench-test";
    let acct = "phase3-live-test";
    store.set(svc, acct, "deadbeef").unwrap();
    assert_eq!(store.get(svc, acct).unwrap().as_deref(), Some("deadbeef"));
    store.delete(svc, acct).unwrap();
    assert_eq!(store.get(svc, acct).unwrap(), None);
}