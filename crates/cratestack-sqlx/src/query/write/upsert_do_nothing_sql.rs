//! SQL emitter for the `.do_nothing()` conflict path: the genuine
//! `INSERT ... ON CONFLICT (...) DO NOTHING RETURNING ...` — as
//! opposed to `upsert_sql::upsert_returning_record`'s `DO UPDATE`
//! (real or no-op-self-assignment). See the comment in `upsert_sql.rs`
//! for why these two stay separate mechanisms.

use cratestack_core::CratestackError;

use crate::query::support::{classify_unique_violation, push_bind_value};
use crate::{ConflictTarget, ModelDescriptor, SqlColumnValue, sqlx};

/// Render and execute `INSERT ... ON CONFLICT (<target>) DO NOTHING
/// RETURNING ...`. Returns `None` on conflict — Postgres never RETURNs
/// a row a `DO NOTHING` didn't touch, which is exactly why this
/// primitive can't stand alone: see
/// `upsert_do_nothing_exec::run_upsert_do_nothing_in_tx` for how the
/// caller resolves a `None` back into the actual conflicting row.
///
/// Unlike `upsert_sql::upsert_returning_record`, this never fires
/// `BEFORE`/`AFTER UPDATE` triggers or generates WAL for an existing
/// row — `DO NOTHING` genuinely does not touch it.
pub(super) async fn upsert_returning_record_do_nothing<'e, E, M, PK>(
    executor: E,
    descriptor: &'static ModelDescriptor<M, PK>,
    insert_values: &[SqlColumnValue],
    conflict_target: ConflictTarget,
) -> Result<Option<M>, CratestackError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
    for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
{
    let mut query = insert_on_conflict_do_nothing(descriptor, insert_values, conflict_target);
    query.push(" RETURNING ");
    query.push(descriptor.select_projection());

    query
        .build_query_as::<M>()
        .fetch_optional(executor)
        .await
        .map_err(classify_unique_violation)
}

/// `INSERT INTO t (cols) VALUES (..) ON CONFLICT [(<target>)] DO
/// NOTHING`, without a `RETURNING` clause. The `RETURNING` form above
/// and the no-`RETURNING` `insert_if_absent` form (cratestack#1443)
/// share it.
pub(super) fn insert_on_conflict_do_nothing<M, PK>(
    descriptor: &'static ModelDescriptor<M, PK>,
    insert_values: &[SqlColumnValue],
    conflict_target: ConflictTarget,
) -> sqlx::QueryBuilder<sqlx::Postgres> {
    let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("INSERT INTO ");
    query.push(descriptor.table_name).push(" (");
    for (index, value) in insert_values.iter().enumerate() {
        if index > 0 {
            query.push(", ");
        }
        query.push(value.column);
    }
    query.push(") VALUES (");
    for (index, value) in insert_values.iter().enumerate() {
        if index > 0 {
            query.push(", ");
        }
        push_bind_value(&mut query, &value.value);
    }

    query.push(")");
    // Targetless and expression targets (cratestack#1443) render here
    // too; unpredicated column targets stay byte-identical.
    query.push(conflict_target.render_on_conflict(&descriptor.key_columns().join(", ")));
    query.push(" DO NOTHING");
    query
}
