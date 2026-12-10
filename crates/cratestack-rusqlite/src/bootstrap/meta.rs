//! The `_cratestack_store` table: what schema a store was built from.

use rusqlite::{Connection, OptionalExtension};

const TABLE: &str = "_cratestack_store";

/// The digest and version a store recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSchema {
    pub sha256: String,
    /// `None` for a row written without a version.
    pub version: Option<String>,
}

pub(super) fn ensure_table(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS {TABLE} (key TEXT PRIMARY KEY, value TEXT NOT NULL)"
    ))
}

fn get(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        &format!("SELECT value FROM {TABLE} WHERE key = ?1"),
        [key],
        |row| row.get(0),
    )
    .optional()
}

pub(super) fn read(conn: &Connection) -> rusqlite::Result<Option<StoredSchema>> {
    Ok(get(conn, "schema_sha256")?.map(|sha256| StoredSchema {
        sha256,
        version: get(conn, "cratestack_version").ok().flatten(),
    }))
}

pub(super) fn write(conn: &Connection, sha256: &str, version: &str) -> rusqlite::Result<()> {
    for (key, value) in [("schema_sha256", sha256), ("cratestack_version", version)] {
        conn.execute(
            &format!("INSERT OR REPLACE INTO {TABLE} (key, value) VALUES (?1, ?2)"),
            [key, value],
        )?;
    }
    Ok(())
}

/// The schema `conn`'s store recorded, or `None` for a store that was never
/// bootstrapped. Read-only; never creates the table.
pub fn stored_schema(conn: &Connection) -> rusqlite::Result<Option<StoredSchema>> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [TABLE],
        |row| row.get(0),
    )?;
    if exists { read(conn) } else { Ok(None) }
}
