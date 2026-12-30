//! Server SQLite schema and timestamp helpers (`docs/SYNC_PROTOCOL.md §2`).

use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use papyrion_core::DomainError;
use rusqlite::Connection;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT UNIQUE NOT NULL,
    password_hash TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS auth_tokens (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_sha256 TEXT UNIQUE NOT NULL,
    label TEXT,
    expires_at TEXT NOT NULL,
    revoked_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    owner_user_id TEXT NOT NULL REFERENCES users(id),
    name TEXT NOT NULL,
    slug TEXT UNIQUE NOT NULL,
    current_rev INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS file_revisions (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    sha256 TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (project_id, path)
);

CREATE TABLE IF NOT EXISTS change_log (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    rev INTEGER NOT NULL,
    path TEXT NOT NULL,
    action TEXT NOT NULL,
    sha256 TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (project_id, rev)
);

CREATE TABLE IF NOT EXISTS upload_sessions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    total_bytes INTEGER NOT NULL,
    received_bytes INTEGER NOT NULL DEFAULT 0,
    expected_sha256 TEXT NOT NULL,
    expected_base_sha256 TEXT,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
"#;

/// Opens (creating if needed) the server SQLite database and applies the schema.
pub fn open(path: &Path) -> Result<Connection, DomainError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| DomainError::io(format!("create db dir {}", parent.display()), e))?;
    }
    let conn = Connection::open(path)
        .map_err(|e| DomainError::Internal(format!("open server sqlite: {e}")))?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| DomainError::Internal(format!("sqlite busy_timeout: {e}")))?;
    init_schema(&conn)?;
    Ok(conn)
}

/// Applies PRAGMAs and `CREATE TABLE IF NOT EXISTS` migrations.
pub fn init_schema(conn: &Connection) -> Result<(), DomainError> {
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .map_err(|e| DomainError::Internal(format!("sqlite pragma: {e}")))?;
    conn.execute_batch(SCHEMA_SQL)
        .map_err(|e| DomainError::Internal(format!("sqlite schema: {e}")))?;
    Ok(())
}

/// Formats a UTC timestamp in the canonical RFC3339 millisecond `Z` form used
/// for all stored server timestamps (lexicographically sortable).
pub fn format_timestamp(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Current UTC timestamp in canonical string form.
pub fn now_string() -> String {
    format_timestamp(Utc::now())
}

/// Parses a stored RFC3339 timestamp.
pub fn parse_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}
