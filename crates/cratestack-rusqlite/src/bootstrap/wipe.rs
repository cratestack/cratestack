//! Dropping everything in a store, for the reset path.

use rusqlite::Connection;

/// Drop every view and table (their indexes and triggers go with them),
/// the recorded digest included. Names starting `sqlite_` are SQLite's own.
pub(super) fn drop_everything(conn: &Connection) -> rusqlite::Result<()> {
    for (kind, keyword) in [("view", "VIEW"), ("table", "TABLE")] {
        let mut statement = conn.prepare(
            "SELECT name FROM sqlite_master WHERE type = ?1 AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'",
        )?;
        let names = statement
            .query_map([kind], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for name in names {
            conn.execute_batch(&format!(
                "DROP {keyword} IF EXISTS \"{}\"",
                name.replace('"', "\"\"")
            ))?;
        }
    }
    Ok(())
}
