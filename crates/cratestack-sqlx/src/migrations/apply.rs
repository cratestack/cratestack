//! [`apply_pending`]: the locked, forward-only apply.

use super::{Migration, MigrationStatus, status_on};
use crate::{cratestack_error_from_sqlx, sqlx};
use cratestack_core::CratestackError;

/// Key of the Postgres session advisory lock (`pg_advisory_lock(bigint)`)
/// [`apply_pending`] holds for the whole apply: the ASCII bytes `CRATESTM`.
/// Fixed and public so an operator can find the holder in `pg_locks`
/// (`locktype = 'advisory'`) and so no other code in the same database
/// picks it.
pub const MIGRATION_LOCK_KEY: i64 = 0x4352_4154_4553_544D;

/// The `code` member of the details on the refusal [`apply_pending`]
/// returns when the database records a migration this binary does not ship.
pub const DATABASE_AHEAD_CODE: &str = "migration_database_ahead";

/// Apply every pending migration in the input slice in order.
///
/// **Concurrency: waits.** The whole apply runs under a session advisory
/// lock ([`MIGRATION_LOCK_KEY`]); a second runner blocks in
/// `pg_advisory_lock` until the first finishes, then reads the migration
/// table afresh and finds the first's work `Applied`, so each migration
/// runs once. There is no timeout. The lock lives on a connection taken
/// out of the pool and closed at the end, so it is released on every exit
/// path (success, error, panic, a dropped future); it cannot leak back
/// into the pool. It needs one extra connection for the apply's duration.
///
/// **Refusal:** if `cratestack_migrations` holds an id the slice lacks (other
/// than a `cratestack migrate baseline` marker, see [`super::is_baseline_row`]), the
/// database is ahead of this binary and nothing is applied: a
/// `PreconditionFailed` error with `details.code` [`DATABASE_AHEAD_CODE`]
/// and the ids in `details.unknown_ids`. Checksum drift aborts the apply
/// too (`Internal`).
///
/// Each migration runs in its own transaction, [`Migration::up_pre`] then
/// [`Migration::up`], both inside it; the lock sits around those
/// transactions and does not merge them.
pub async fn apply_pending(
    pool: &sqlx::PgPool,
    migrations: &[Migration],
) -> Result<Vec<String>, CratestackError> {
    // Detached: dropped (not returned to the pool) on any exit, which ends
    // the session and with it the lock.
    let mut conn = pool
        .acquire()
        .await
        .map_err(cratestack_error_from_sqlx)?
        .detach();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut conn)
        .await
        .map_err(cratestack_error_from_sqlx)?;
    let result = apply_locked(&mut conn, migrations).await;
    // Closing the session releases the lock; best effort, the drop does it too.
    let _ = sqlx::Connection::close(conn).await;
    result
}

async fn apply_locked(
    conn: &mut sqlx::PgConnection,
    migrations: &[Migration],
) -> Result<Vec<String>, CratestackError> {
    let states = status_on(conn, migrations).await?;
    let ahead: Vec<&str> = states
        .iter()
        .filter(|s| s.status == MigrationStatus::Ahead)
        .map(|s| s.id.as_str())
        .collect();
    if !ahead.is_empty() {
        return Err(CratestackError::PreconditionFailed(format!(
            "the database records migrations this binary does not ship ({}); \
             it was migrated by a newer build, refusing to apply",
            ahead.join(", ")
        ))
        .with_details(serde_json::json!({
            "code": DATABASE_AHEAD_CODE,
            "unknown_ids": ahead,
        })));
    }
    for (state, migration) in states.iter().zip(migrations) {
        if state.status == MigrationStatus::ChecksumMismatch {
            return Err(CratestackError::Internal(format!(
                "migration `{}` is recorded as applied but its SQL has changed; \
                 resolve drift before continuing",
                migration.id
            )));
        }
    }

    let mut applied = Vec::new();
    for (state, migration) in states.iter().zip(migrations) {
        if state.status != MigrationStatus::Pending {
            continue;
        }
        let mut tx = sqlx::Connection::begin(&mut *conn)
            .await
            .map_err(cratestack_error_from_sqlx)?;
        // `up.pre.sql` first, in this same transaction. Its purpose is to
        // make `up`'s blocking statement succeed, so a commit boundary
        // between them would defeat it: that window is exactly when a
        // concurrent INSERT could reintroduce the NULL a backfill just
        // removed. Both halves land or neither does.
        if let Some(up_pre) = &migration.up_pre {
            sqlx::raw_sql(sqlx::AssertSqlSafe(up_pre.as_str()))
                .execute(&mut *tx)
                .await
                .map_err(cratestack_error_from_sqlx)?;
        }
        // `raw_sql` sends the whole `up` script as one batch over PG's
        // simple-query protocol inside this transaction, so a mid-script
        // failure can't leave partial state (and dollar-quoted PL/pgSQL
        // bodies survive intact — no client-side `;` splitting).
        // `AssertSqlSafe`: `migration.up` *is* SQL by construction — the text
        // of a migration file the operator ships (sqlx 0.9's `SqlSafeStr` bound).
        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.up.as_str()))
            .execute(&mut *tx)
            .await
            .map_err(cratestack_error_from_sqlx)?;
        sqlx::query(
            "INSERT INTO cratestack_migrations (id, description, checksum) VALUES ($1, $2, $3)",
        )
        .bind(&migration.id)
        .bind(&migration.description)
        .bind(migration.checksum().as_slice())
        .execute(&mut *tx)
        .await
        .map_err(cratestack_error_from_sqlx)?;
        tx.commit().await.map_err(cratestack_error_from_sqlx)?;
        applied.push(migration.id.to_owned());
    }

    Ok(applied)
}
