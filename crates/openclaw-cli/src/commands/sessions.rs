//! Offline access to saved sessions.

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use openclaw_core::{EventStore, SessionEventKind, SessionKey, export::hermes_trajectory};
use openclaw_gateway::GatewayConfig;

/// Write one Hermes trajectory from the gateway's event store.
pub fn export_hermes(session_key: String, data_dir: Option<PathBuf>) -> Result<()> {
    let path = data_dir
        .unwrap_or_else(|| GatewayConfig::default().data_dir)
        .join("events");
    // EventStore::open initializes sled even if the directory already exists.
    // Require its data and configuration files before opening it for export.
    ensure!(
        path.join("db").is_file() && path.join("conf").is_file(),
        "Event store not found at {}",
        path.display()
    );
    let store = EventStore::open(&path)
        .with_context(|| format!("Cannot open {}. Is the gateway running?", path.display()))?;
    let key = SessionKey::new(session_key);
    let mut events = store.get_events(&key)?;
    // get_events scans a prefix, so "a" can also return events for "a:b".
    events.retain(|event| event.session_key == key);
    let last = events
        .last()
        .with_context(|| format!("Session not found: {key}"))?;
    let completed = matches!(
        &last.kind,
        SessionEventKind::SessionEnded { reason }
            if matches!(reason.as_str(), "user_requested" | "completed")
    );
    let trajectory = hermes_trajectory(&events, completed);
    writeln!(io::stdout().lock(), "{trajectory}")?;
    Ok(())
}
