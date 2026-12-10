//! Bulk DELETE-by-predicate: one statement tombstones (soft-delete)
//! or removes (hard-delete) every row matching the filter AND the
//! delete policy.
//!
//! Same shape as `update_many` — refuses to run without ≥1 filter so
//! callers can't accidentally truncate a table at the typed-builder
//! level.

use cratestack_core::{BatchSummary, CratestackContext, CratestackError};

use crate::audit::{RunInTxOutcome, dispatch_audit_sink};
use crate::{
    FilterExpr, ModelDescriptor, OrderClause, SqlxRuntime, cratestack_error_from_sqlx, sqlx,
};

use super::bulk_bound::BulkBound;
use super::delete_many_exec::run_delete_many_in_tx;

#[derive(Debug, Clone)]
pub struct DeleteMany<'a, M: 'static, PK: 'static> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) bound: BulkBound,
}

impl<'a, M: 'static, PK: 'static> DeleteMany<'a, M, PK> {
    pub fn where_(mut self, filter: crate::Filter) -> Self {
        self.filters.push(FilterExpr::from(filter));
        self
    }

    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.filters.push(filter);
        self
    }

    pub fn where_any(mut self, filters: impl IntoIterator<Item = FilterExpr>) -> Self {
        self.filters.push(FilterExpr::any(filters));
        self
    }

    /// Conditionally append a filter; `None` is a no-op.
    pub fn where_optional<F>(mut self, filter: Option<F>) -> Self
    where
        F: Into<FilterExpr>,
    {
        if let Some(filter) = filter {
            self.filters.push(filter.into());
        }
        self
    }

    /// Whole-row, null-safe match (`IS NOT DISTINCT FROM` per column);
    /// see [`FilterExpr::row_not_distinct_from`].
    pub fn where_row_not_distinct_from(
        mut self,
        values: impl IntoIterator<Item = crate::SqlColumnValue>,
    ) -> Self {
        self.filters.push(FilterExpr::row_not_distinct_from(values));
        self
    }

    /// Bound the batch: delete only the first rows in this order ("the
    /// oldest 500"). Needs `.limit(n)`; add a unique tiebreaker for a
    /// total order. See [`super::bulk_bound`] for the locking caveat.
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.bound.order_by.push(clause);
        self
    }

    /// Delete at most `limit` rows (`limit >= 1`).
    pub fn limit(mut self, limit: i64) -> Self {
        self.bound.limit = Some(limit);
        self
    }

    /// Approximate SQL preview. The runtime path interpolates filter
    /// predicates and the delete policy clause; this returns the rough
    /// shape for migration tooling and the schema studio.
    pub fn preview_sql(&self) -> String {
        let mut sql = match self.descriptor.soft_delete_column {
            Some(col) => {
                let mut s = format!("UPDATE {} SET {col} = NOW()", self.descriptor.table_name);
                if let Some(version_col) = self.descriptor.version_column {
                    s.push_str(&format!(", {version_col} = {version_col} + 1"));
                }
                s.push_str(&format!(" WHERE {col} IS NULL AND "));
                s
            }
            None => format!("DELETE FROM {} WHERE ", self.descriptor.table_name),
        };
        sql.push_str("<filters> AND <delete_policy> RETURNING ");
        sql.push_str(&self.descriptor.select_projection());
        sql
    }

    pub async fn run(self, ctx: &CratestackContext) -> Result<BatchSummary, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        // Inside an `@isolation` procedure: run on its transaction and
        // defer the post-commit fan-out (docs/design/procedure-isolation.md
        // §4, §6).
        if let Some(bound) = self.runtime.bound() {
            let emits = self
                .descriptor
                .emits(cratestack_core::ModelEventKind::Deleted);
            let outcome = crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx))?;
            return Ok(bound.settle(outcome, emits));
        }
        let runtime = self.runtime;
        let descriptor = self.descriptor;
        let mut tx = runtime
            .pool()
            .begin()
            .await
            .map_err(cratestack_error_from_sqlx)?;
        let (summary, emits_event, audit_events) = run_delete_many_in_tx(
            &mut tx,
            runtime,
            descriptor,
            &self.filters,
            &self.bound,
            ctx,
        )
        .await?;
        tx.commit().await.map_err(cratestack_error_from_sqlx)?;
        if emits_event {
            let _ = runtime.drain_event_outbox().await;
        }
        dispatch_audit_sink(runtime, &audit_events).await;
        Ok(summary)
    }

    /// Neither the `AuditSink` fan-out nor the event outbox drain
    /// happens here — see `create.rs`'s `run_in_tx` doc comment for the
    /// full contract and how a caller opts into both after their own
    /// commit.
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<RunInTxOutcome<BatchSummary>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        let (summary, _emits_event, audit_events) = run_delete_many_in_tx(
            tx,
            self.runtime,
            self.descriptor,
            &self.filters,
            &self.bound,
            ctx,
        )
        .await?;
        Ok(RunInTxOutcome::new(summary, audit_events))
    }
}
