//! `datasource db { postgres_min_version = 18 }` (cratestack#1452).
//!
//! The oldest PostgreSQL major version the generated SQL may assume. Unset,
//! the SQL is what it always was and runs on every supported server. A
//! version-gated feature (`@default(uuidv7())`, PostgreSQL 18) is refused
//! unless the schema sets it high enough.

use super::Datasource;

/// The datasource key.
pub const KEY: &str = "postgres_min_version";

/// The oldest major version the setting accepts.
pub const OLDEST: u32 = 16;

/// The version `uuidv7()` needs.
pub const UUIDV7: u32 = 18;

/// The version that accepts `NOT NULL ... NOT VALID`, which lets a migration
/// add a `NOT NULL` or `CHECK` to a populated table and validate it apart.
pub const NOT_VALID_CONSTRAINTS: u32 = 18;

/// The `postgres_min_version` entry: `Ok(None)` when unset, the major
/// version when it is an integer of at least [`OLDEST`], and `Err` with a
/// message otherwise.
pub fn postgres_min_version(datasource: Option<&Datasource>) -> Result<Option<u32>, String> {
    let Some(entry) = datasource.and_then(|d| d.entries.iter().find(|e| e.key == KEY)) else {
        return Ok(None);
    };
    let value = entry.value.trim();
    let version: u32 = value.parse().map_err(|_| {
        format!("`{KEY}` must be a whole PostgreSQL major version like `{KEY} = 18`, not `{value}`")
    })?;
    if version < OLDEST {
        return Err(format!(
            "`{KEY} = {version}` is below the oldest supported PostgreSQL major version \
             ({OLDEST}); use {OLDEST} or newer, or leave it unset"
        ));
    }
    Ok(Some(version))
}

#[cfg(test)]
#[path = "postgres_version_tests.rs"]
mod tests;
