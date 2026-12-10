//! Core body of `update_many`: build the bulk UPDATE with RETURNING,
//! fan-out event + audit, return a `BatchSummary { total, ok, err: 0 }`.

use cratestack_core::{
    AuditEvent, AuditOperation, BatchSummary, CratestackContext, CratestackError, ModelEventKind,
};

use crate::audit::{build_audit_event, enqueue_audit_event, ensure_audit_table};
use crate::descriptor::ensure_event_outbox_table;
use cratestack_sql::SetExpr;

use super::bulk_bound::{BulkBound, push_bulk_where};
use super::set_expr_sql::{push_set_list, validate_set};
use crate::{
    FilterExpr, ModelDescriptor, SqlxRuntime, UpdateModelInput, cratestack_error_from_sqlx, sqlx,
};

/// Returns `(summary, emits_any_event, audit_events)` — the caller
/// (which owns the transaction commit) decides when it's safe to drain
/// the outbox / fan the audit events out to the installed `AuditSink`,
/// both only after `tx` actually commits.
pub(super) async fn run_update_many_in_tx<'tx, M, PK, I>(
    tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    runtime: &SqlxRuntime,
    descriptor: &'static ModelDescriptor<M, PK>,
    (filters, bound, set_exprs): (&[FilterExpr], &BulkBound, &[SetExpr]),
    input: I,
    ctx: &CratestackContext,
) -> Result<(BatchSummary, bool, Vec<AuditEvent>), CratestackError>
where
    I: UpdateModelInput<M>,
    for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
{
    if filters.is_empty() {
        return Err(CratestackError::Validation(
            "update_many requires at least one filter — refusing table-wide update".to_owned(),
        ));
    }
    input.validate()?;
    let values = input.sql_values();
    validate_set(&values, set_exprs)?;
    let limit = bound.validate("update_many")?;

    let emits_event = descriptor.emits(ModelEventKind::Updated);
    let audit_enabled = descriptor.audit_enabled;
    if emits_event {
        ensure_event_outbox_table(&mut **tx).await?;
    }
    if audit_enabled {
        ensure_audit_table(runtime, &mut **tx).await?;
    }

    // We always read back the mutated rows via RETURNING so
    // audit/event fan-out works and `BatchSummary.ok` is accurate.
    let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("UPDATE ");
    query.push(descriptor.table_name);
    push_set_list(&mut query, &values, set_exprs, descriptor.version_column);
    push_bulk_where(
        &mut query,
        descriptor,
        filters,
        (
            descriptor.update_allow_policies,
            descriptor.update_deny_policies,
        ),
        bound,
        limit,
        ctx,
    );
    query
        .push(" RETURNING ")
        .push(descriptor.select_projection());

    let updated: Vec<M> = query
        .build_query_as::<M>()
        .fetch_all(&mut **tx)
        .await
        .map_err(cratestack_error_from_sqlx)?;

    let mut audit_events = Vec::new();
    for record in &updated {
        if emits_event {
            crate::descriptor::enqueue_model_event(
                &mut **tx,
                descriptor.event_target(),
                ModelEventKind::Updated,
                record,
            )
            .await?;
        }
        if audit_enabled {
            // No before-snapshot: capturing one would require a
            // SELECT FOR UPDATE of every matched row, doubling
            // round-trips. The audit row records the after state +
            // the operation kind; consumers wanting a diff compare
            // against the previous audit row for the same PK.
            let after = serde_json::to_value(record).ok();
            let event = build_audit_event(descriptor, AuditOperation::Update, None, after, ctx);
            enqueue_audit_event(&mut **tx, &event).await?;
            audit_events.push(event);
        }
    }

    let total = updated.len();
    Ok((
        BatchSummary {
            total,
            ok: total,
            err: 0,
        },
        emits_event,
        audit_events,
    ))
}
