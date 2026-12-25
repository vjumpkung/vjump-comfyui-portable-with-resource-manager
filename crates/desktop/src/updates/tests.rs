use super::*;

#[test]
fn app_quiesce_drains_buffered_logs_before_returning() {
    let directory = tempfile::tempdir().unwrap();
    let guard = Arc::new(Mutex::new(Some(logging::init(directory.path()).unwrap())));
    let app = tauri::test::mock_app();
    let quiesce = AppQuiesce::new(app.handle().clone(), guard.clone());
    tracing::info!("buffered line immediately before installation");
    quiesce.flush_logs();
    assert!(guard.lock().unwrap().is_none());
    let output = std::fs::read_to_string(directory.path().join("app.log")).unwrap();
    assert!(output.contains("buffered line immediately before installation"));
    quiesce.flush_logs();
}

#[test]
fn installer_error_is_redacted_and_persisted_without_the_tracing_worker() {
    let directory = tempfile::tempdir().unwrap();
    logging::register_secret("installer-private-secret");
    std::fs::write(directory.path().join("app.log"), "previous lines\n").unwrap();
    log_install_failure(Some(directory.path()), "installer-private-secret failed");
    let output = std::fs::read_to_string(directory.path().join("app.log")).unwrap();
    assert!(output.starts_with("previous lines\n"));
    assert!(output.contains("the update could not be installed: [REDACTED] failed"));
    assert!(!output.contains("installer-private-secret"));
}
