use ngworkbench_lib::error::{AppError, ErrorKind};
use ngworkbench_lib::window::validate_label;

#[test]
fn error_kind_serializes_pascal_case() {
    let e = AppError::new(ErrorKind::IntegrationUnavailable, "host down");
    let j = serde_json::to_value(&e).unwrap();
    assert_eq!(j["kind"], "IntegrationUnavailable");
    assert_eq!(j["message"], "host down");
}

#[test]
fn rusqlite_error_maps_to_db_kind() {
    let re = rusqlite::Error::InvalidParameterName("x".into());
    let e: AppError = re.into();
    assert_eq!(e.kind, ErrorKind::Db);
}

#[test]
fn io_error_maps_to_io_kind() {
    let ie = std::io::Error::new(std::io::ErrorKind::NotFound, "missing");
    let e: AppError = ie.into();
    assert_eq!(e.kind, ErrorKind::Io);
}

#[test]
fn window_label_rejects_empty_and_whitespace() {
    assert!(validate_label("").is_err());
    assert!(validate_label("   ").is_err());
    assert_eq!(validate_label("").unwrap_err().kind, ErrorKind::Validation);
}

#[test]
fn window_label_accepts_valid() {
    assert!(validate_label("workspace-1").is_ok());
}