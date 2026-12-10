//! Forward-only migration runner with a checksum guard against drift.
//! Banks write migrations by hand (the contract under regulation is "the
//! change is reviewable as a SQL diff").
//!
//! # Concurrency and newer databases
//!
//! [`apply_pending`] holds a Postgres **session** advisory lock
//! ([`MIGRATION_LOCK_KEY`]) for the whole apply, so concurrent appliers
//! **wait** and the second one then sees the first one's work as `Applied`.
//! It refuses (typed, code [`DATABASE_AHEAD_CODE`]) when the database
//! records a migration this binary does not ship.

use crate::{cratestack_error_from_sqlx, sqlx};
use cratestack_core::CratestackError;
mod apply;

pub use apply::{DATABASE_AHEAD_CODE, MIGRATION_LOCK_KEY, apply_pending};

use sha2::{Digest, Sha256};

pub const MIGRATIONS_TABLE_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS cratestack_migrations (
    id TEXT PRIMARY KEY,
    description TEXT NOT NULL,
    checksum BYTEA NOT NULL,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
"#;

/// A single migration step. The runner applies any rows not yet
/// present in `cratestack_migrations`. `down` is recorded but never
/// called — irreversible-by-default is the safe banking posture.
#[derive(Debug, Clone, Default)]
pub struct Migration {
    /// Sortable id, conventionally `YYYYMMDDHHMMSS_<slug>`.
    pub id: String,
    pub description: String,
    /// Preparatory SQL run immediately before [`Self::up`], in the
    /// *same* transaction — the `up.pre.sql` half of a migration
    /// directory, scaffolded by `cratestack migrate diff` whenever it
    /// emits a blocking op and filled in by the operator.
    ///
    /// A separate field rather than text prepended to `up` so ownership
    /// stays clean: `up.sql` is wholly generated, `up.pre.sql` wholly
    /// hand-authored.
    pub up_pre: Option<String>,
    pub up: String,
    pub down: Option<String>,
}

impl Migration {
    pub fn checksum(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(self.id.as_bytes());
        hasher.update(b"\0");
        hasher.update(self.description.as_bytes());
        hasher.update(b"\0");
        hasher.update(self.up.as_bytes());
        // Mixed in only when present, so a migration without an
        // `up.pre.sql` hashes byte-identically to how it did before
        // `up_pre` existed. Hashing `None` as (say) an empty string
        // plus a separator would change every checksum already
        // recorded in `cratestack_migrations`, and every deployment
        // upgrading to this version would see its entire applied
        // history as `ChecksumMismatch` — drift where nothing drifted.
        if let Some(up_pre) = &self.up_pre {
            hasher.update(b"\0");
            hasher.update(up_pre.as_bytes());
        }
        hasher.finalize().into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationStatus {
    Pending,
    Applied,
    ChecksumMismatch,
    /// Recorded in `cratestack_migrations` but not shipped by this binary:
    /// the database is ahead of it (a newer build already ran, or an
    /// applied migration's file was deleted). Never produced for an id in
    /// the local slice. [`apply_pending`] refuses while any exist.
    Ahead,
}

#[derive(Debug, Clone)]
pub struct MigrationState {
    pub id: String,
    pub status: MigrationStatus,
}

/// Suffix of the id of the synthetic row `cratestack migrate baseline` records.
pub const BASELINE_ID_SUFFIX: &str = "_baseline";
/// Prefix of the description of that row.
pub const BASELINE_DESCRIPTION_PREFIX: &str = "baseline:";

/// The id `cratestack migrate baseline` records for `timestamp`.
pub fn baseline_migration_id(timestamp: &str) -> String {
    format!("{timestamp}{BASELINE_ID_SUFFIX}")
}

/// Whether a recorded row is a baseline marker (both the id suffix and the
/// description prefix match). Such a row has no migration file by design, so
/// the runner never counts it as [`MigrationStatus::Ahead`].
pub fn is_baseline_row(id: &str, description: &str) -> bool {
    id.ends_with(BASELINE_ID_SUFFIX) && description.starts_with(BASELINE_DESCRIPTION_PREFIX)
}

pub async fn ensure_migrations_table(pool: &sqlx::PgPool) -> Result<(), CratestackError> {
    let mut conn = pool.acquire().await.map_err(cratestack_error_from_sqlx)?;
    ensure_on(&mut conn).await
}

pub(crate) async fn ensure_on(conn: &mut sqlx::PgConnection) -> Result<(), CratestackError> {
    // `raw_sql` sends the whole DDL block as one round-trip over PG's
    // simple-query protocol, which understands `;`-separated statements
    // (and dollar-quoting) natively — no client-side splitting needed.
    sqlx::raw_sql(MIGRATIONS_TABLE_DDL)
        .execute(conn)
        .await
        .map_err(cratestack_error_from_sqlx)?;
    Ok(())
}

/// Inspect each migration in `migrations` against `cratestack_migrations`
/// and report which are pending / applied / drifted, followed by one
/// [`MigrationStatus::Ahead`] entry per applied id the slice does not
/// contain (baseline markers excepted, see [`is_baseline_row`]). Takes no lock and changes no state apart from creating the
/// tracking table.
pub async fn status(
    pool: &sqlx::PgPool,
    migrations: &[Migration],
) -> Result<Vec<MigrationState>, CratestackError> {
    let mut conn = pool.acquire().await.map_err(cratestack_error_from_sqlx)?;
    status_on(&mut conn, migrations).await
}

pub(crate) async fn status_on(
    conn: &mut sqlx::PgConnection,
    migrations: &[Migration],
) -> Result<Vec<MigrationState>, CratestackError> {
    ensure_on(conn).await?;
    let rows = sqlx::query_as::<_, (String, Vec<u8>, String)>(
        "SELECT id, checksum, description FROM cratestack_migrations ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(cratestack_error_from_sqlx)?;

    let mut applied: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
    for (id, checksum, description) in rows {
        // The baseline marker has no file in any binary; it is never "ahead".
        if !is_baseline_row(&id, &description) {
            applied.insert(id, checksum);
        }
    }
    let mut states: Vec<MigrationState> = migrations
        .iter()
        .map(|m| {
            let status = match applied.remove(&m.id) {
                Some(stored) if stored.as_slice() == m.checksum().as_slice() => {
                    MigrationStatus::Applied
                }
                Some(_) => MigrationStatus::ChecksumMismatch,
                None => MigrationStatus::Pending,
            };
            MigrationState {
                id: m.id.to_owned(),
                status,
            }
        })
        .collect();
    // Whatever is left was applied by something this binary does not ship.
    let mut ahead: Vec<String> = applied.into_keys().collect();
    ahead.sort();
    states.extend(ahead.into_iter().map(|id| MigrationState {
        id,
        status: MigrationStatus::Ahead,
    }));
    Ok(states)
}

#[cfg(test)]
mod tests;
