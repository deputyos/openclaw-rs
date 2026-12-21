//! Exercise session export through the built CLI's argument and I/O paths.

use std::path::Path;
use std::process::{Command, Output};

use openclaw_core::{EventStore, SessionEvent, SessionEventKind as Kind, SessionKey};
use serde_json::Value;
use tempfile::tempdir;

fn export(dir: &Path, key: &str, format: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openclaw"))
        .args([
            "sessions",
            "export",
            key,
            "--format",
            format,
            "--verbose",
            "--data-dir",
        ])
        .arg(dir)
        .output()
        .unwrap()
}

fn append(store: &EventStore, key: &str, kind: Kind, second: i64) {
    let mut event = SessionEvent::new(SessionKey::new(key), "test".into(), kind);
    event.timestamp = chrono::DateTime::from_timestamp(second, 0).unwrap();
    store.append(&event).unwrap();
}

fn message(content: &str) -> Kind {
    Kind::MessageReceived {
        content: content.into(),
        attachments: vec![],
    }
}

fn record(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    assert!(stdout.ends_with('\n'));
    assert_eq!(stdout.lines().count(), 1);
    serde_json::from_str(stdout).unwrap()
}

fn assert_failure(output: &Output, message: &str) {
    assert!(!output.status.success());
    assert_eq!(output.stdout, b"");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(message), "{stderr}");
}

#[test]
fn export_only_the_exact_session_as_jsonl() {
    let dir = tempdir().unwrap();
    let store = EventStore::open(&dir.path().join("events")).unwrap();
    append(&store, "a", message("Hello\n\"world\""), 1);
    append(
        &store,
        "a",
        Kind::AgentResponse {
            content: "Hi".into(),
            model: "example".into(),
            tokens: openclaw_core::types::TokenUsage::default(),
        },
        2,
    );
    append(
        &store,
        "a",
        Kind::SessionEnded {
            reason: "user_requested".into(),
        },
        3,
    );
    append(&store, "a:b", message("other session"), 4);
    store.flush().unwrap();
    drop(store);

    let entry = record(&export(dir.path(), "a", "hermes-trajectory"));
    assert_eq!(entry["timestamp"], "1970-01-01T00:00:03+00:00");
    assert_eq!(entry["model"], "example");
    assert_eq!(entry["completed"], true);
    assert_eq!(entry["conversations"].as_array().unwrap().len(), 3);
    assert_eq!(entry["conversations"][1]["value"], "Hello\n\"world\"");
    assert_eq!(entry["conversations"][2]["value"], "<think>\n</think>\nHi");
}

#[test]
fn export_distinguishes_active_and_ended_sessions() {
    let dir = tempdir().unwrap();
    let store = EventStore::open(&dir.path().join("events")).unwrap();
    append(&store, "active", message("hello"), 1);
    for reason in ["completed", "error", "unknown"] {
        append(
            &store,
            reason,
            Kind::SessionEnded {
                reason: reason.into(),
            },
            2,
        );
    }
    store.flush().unwrap();
    drop(store);

    for key in ["active", "completed", "error", "unknown"] {
        let entry = record(&export(dir.path(), key, "hermes-trajectory"));
        assert_eq!(entry["completed"], key == "completed");
        assert_eq!(entry["model"], "");
    }
}

#[test]
fn export_does_not_initialize_an_empty_events_directory() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("events");
    std::fs::create_dir(&path).unwrap();

    let output = export(dir.path(), "a", "hermes-trajectory");

    assert!(path.read_dir().unwrap().next().is_none());
    assert_failure(&output, "Event store not found");
}

#[test]
fn export_errors_leave_stdout_empty() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("events");
    assert_failure(&export(dir.path(), "a", "unknown"), "invalid value");
    assert_failure(
        &export(dir.path(), "a", "hermes-trajectory"),
        "Event store not found",
    );
    assert!(!path.exists());

    let store = EventStore::open(&path).unwrap();
    append(&store, "a:b", message("other session"), 1);
    store.flush().unwrap();
    assert_failure(
        &export(dir.path(), "a:b", "hermes-trajectory"),
        "Cannot open",
    );
    drop(store);
    assert_failure(
        &export(dir.path(), "a", "hermes-trajectory"),
        "Session not found",
    );
}
