//! Core body of `insert_if_absent` (cratestack#1376): create-policy
//! gate, one `INSERT ... ON CONFLICT DO NOTHING RETURNING`, and, only
//! when that returned nothing, an optional plain `SELECT` read-back.
//! Contrast `upsert_do_nothing_exec`, which locks the row first.

use cratestack_core::{
    AuditEvent, AuditOperation, CratestackContext, CratestackError, ModelEventKind,
};

use crate::audit::{build_audit_event, enqueue_audit_event, ensure_audit_table};
use crate::descriptor::ensure_event_outbox_table;
use crate::query::support::find_column_value;
use crate::{
    ConflictTarget, CreateModelInput, InsertIfAbsentOutcome, ModelDescriptor, SqlColumnValue,
    SqlValue, SqlxRuntime, sqlx,
};

use super::create_exec::authorized_create_values;
use super::insert_if_absent_read_back::read_back_existing;
use super::upsert_do_nothing_sql::upsert_returning_record_do_nothing;

/// Returns `(outcome, emits_any_event, audit_event)`; the caller
/// drains the outbox and fans the audit event out after it commits.
pub(super) async fn run_insert_if_absent_in_tx<'tx, M, PK, I>(
    tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    runtime: &SqlxRuntime,
    descriptor: &'static ModelDescriptor<M, PK>,
    input: I,
    conflict_target: ConflictTarget,
    read_back: bool,
    ctx: &CratestackContext,
) -> Result<(InsertIfAbsentOutcome<M>, bool, Option<AuditEvent>), CratestackError>
where
    I: CreateModelInput<M>,
    for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
{
    conflict_target.validate()?;
    conflict_target.validate_read_back(read_back)?;
    let values = authorized_create_values(
        crate::query::support::PolicyDb::Conn(&mut *tx),
        descriptor,
        input,
        ctx,
    )
    .await?;

    let emits_created = descriptor.emits(ModelEventKind::Created);
    let audit_enabled = descriptor.audit_enabled;
    if emits_created {
        ensure_event_outbox_table(&mut **tx).await?;
    }
    if audit_enabled {
        ensure_audit_table(runtime, &mut **tx).await?;
    }

    match upsert_returning_record_do_nothing(&mut **tx, descriptor, &values, conflict_target)
        .await?
    {
        Some(record) => {
            if emits_created {
                crate::descriptor::enqueue_model_event(
                    &mut **tx,
                    descriptor.event_target(),
                    ModelEventKind::Created,
                    &record,
                )
                .await?;
            }
            let mut audit_event = None;
            if audit_enabled {
                let after = serde_json::to_value(&record).ok();
                let event = build_audit_event(descriptor, AuditOperation::Create, None, after, ctx);
                enqueue_audit_event(&mut **tx, &event).await?;
                audit_event = Some(event);
            }
            Ok((
                InsertIfAbsentOutcome::Inserted(record),
                emits_created,
                audit_event,
            ))
        }
        None if !read_back => Ok((InsertIfAbsentOutcome::Existing(None), false, None)),
        None => {
            let conflict = conflict_columns(descriptor, &values, conflict_target)?;
            let existing =
                read_back_existing(tx, descriptor, &conflict, conflict_target.predicate(), ctx)
                    .await?;
            Ok((InsertIfAbsentOutcome::Existing(existing), false, None))
        }
    }
}

/// The conflict-key values, looked up in the (defaulted) insert set.
/// Only needed for the read-back, so a model whose key is filled by a
/// database default can still use `.without_read_back()`.
fn conflict_columns<M, PK>(
    descriptor: &'static ModelDescriptor<M, PK>,
    values: &[SqlColumnValue],
    conflict_target: ConflictTarget,
) -> Result<Vec<(&'static str, SqlValue)>, CratestackError> {
    let composite = descriptor.composite_key_columns;
    let columns: &[&'static str] = match conflict_target.as_columns() {
        None if composite.is_empty() => std::slice::from_ref(&descriptor.primary_key),
        None => composite,
        Some(cols) => cols,
    };
    columns
        .iter()
        .map(|column| {
            find_column_value(values, column)
                .cloned()
                .map(|value| (*column, value))
                .ok_or_else(|| {
                    CratestackError::Validation(format!(
                        "insert_if_absent reads the existing row back by `{column}`, which is \
                         not present in the input; name a conflict target whose columns the \
                         input sets, or call `.without_read_back()`",
                    ))
                })
        })
        .collect()
}
