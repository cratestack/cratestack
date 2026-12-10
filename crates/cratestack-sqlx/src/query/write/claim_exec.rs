//! Core body of `claim`: one `UPDATE ... WHERE pk IN (SELECT ... FOR
//! UPDATE SKIP LOCKED) RETURNING`, then the same audit + event fan-out
//! as `update_many`.

use cratestack_core::{
    AuditEvent, AuditOperation, CratestackContext, CratestackError, ModelEventKind,
};

use crate::audit::{build_audit_event, enqueue_audit_event, ensure_audit_table};
use crate::descriptor::ensure_event_outbox_table;
use crate::query::support::{
    push_action_policy_query, push_bind_value, push_filter_query, push_order_and_paging,
};
use crate::{
    FilterExpr, ModelDescriptor, OrderClause, SqlxRuntime, UpdateModelInput,
    cratestack_error_from_sqlx, sqlx,
};

/// Returns `(claimed rows, emits_any_event, audit_events)`; the caller
/// owns the commit and so decides when to drain / fan out.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_claim_in_tx<'tx, M, PK, I>(
    tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    runtime: &SqlxRuntime,
    descriptor: &'static ModelDescriptor<M, PK>,
    filters: &[FilterExpr],
    order_by: &[OrderClause],
    limit: Option<i64>,
    input: I,
    ctx: &CratestackContext,
) -> Result<(Vec<M>, bool, Vec<AuditEvent>), CratestackError>
where
    I: UpdateModelInput<M>,
    for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
{
    let Some(limit) = limit.filter(|limit| *limit >= 1) else {
        return Err(CratestackError::Validation(
            "claim requires .limit(n) with n >= 1 — refusing an unbounded claim".to_owned(),
        ));
    };
    input.validate()?;
    let values = input.sql_values();
    if values.is_empty() {
        return Err(CratestackError::Validation(
            "claim input must contain at least one changed column".to_owned(),
        ));
    }

    let emits_event = descriptor.emits(ModelEventKind::Updated);
    let audit_enabled = descriptor.audit_enabled;
    if emits_event {
        ensure_event_outbox_table(&mut **tx).await?;
    }
    if audit_enabled {
        ensure_audit_table(runtime, &mut **tx).await?;
    }

    let table = descriptor.table_name;
    let pk = descriptor.key_tuple_sql();
    let pk_list = descriptor.key_columns().join(", ");
    let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("UPDATE ");
    query.push(table).push(" SET ");
    for (idx, value) in values.iter().enumerate() {
        if idx > 0 {
            query.push(", ");
        }
        query.push(value.column).push(" = ");
        push_bind_value(&mut query, &value.value);
    }
    if let Some(version_col) = descriptor.version_column {
        query
            .push(", ")
            .push(version_col)
            .push(" = ")
            .push(version_col)
            .push(" + 1");
    }

    query
        .push(" WHERE ")
        .push(&pk)
        .push(" IN (SELECT ")
        .push(&pk_list);
    query.push(" FROM ").push(table).push(" WHERE ");
    if let Some(col) = descriptor.soft_delete_column {
        query.push(col).push(" IS NULL AND ");
    }
    query.push("(");
    if filters.is_empty() {
        query.push("TRUE");
    } else {
        push_filter_query(&mut query, filters, ctx);
    }
    query.push(") AND ");
    push_action_policy_query(
        &mut query,
        descriptor.update_allow_policies,
        descriptor.update_deny_policies,
        ctx,
    );
    push_order_and_paging(&mut query, order_by, Some(limit), None, ctx);
    query.push(" FOR UPDATE SKIP LOCKED) RETURNING ");
    query.push(descriptor.select_projection());

    let claimed: Vec<M> = query
        .build_query_as::<M>()
        .fetch_all(&mut **tx)
        .await
        .map_err(cratestack_error_from_sqlx)?;

    let mut audit_events = Vec::new();
    for record in &claimed {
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
            let after = serde_json::to_value(record).ok();
            let event = build_audit_event(descriptor, AuditOperation::Update, None, after, ctx);
            enqueue_audit_event(&mut **tx, &event).await?;
            audit_events.push(event);
        }
    }
    Ok((claimed, emits_event, audit_events))
}
