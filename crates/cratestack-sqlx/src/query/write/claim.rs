//! `.claim()`: take a bounded batch of rows and update them in ONE
//! statement (cratestack#1441):
//!
//! ```sql
//! UPDATE t SET .. WHERE pk IN (
//!   SELECT pk FROM t WHERE <filters> AND <update policy>
//!   ORDER BY .. LIMIT n FOR UPDATE SKIP LOCKED
//! ) RETURNING ..
//! ```
//!
//! Two workers can never take the same row, and neither waits for rows
//! the other holds. A locked read followed by an update is two
//! statements; this is one. Postgres only (SQLite has no row locks).
//!
//! The write policy, `@version`, `@@audit` and `@@emit` behave as for
//! `update_many`. Relation filters render as `EXISTS` subqueries, which
//! `FOR UPDATE` does not extend into: only this model's rows are locked.

use cratestack_core::{CratestackContext, CratestackError};

use crate::audit::{RunInTxOutcome, dispatch_audit_sink};
use crate::{
    FilterExpr, ModelDescriptor, OrderClause, SqlxRuntime, UpdateModelInput,
    cratestack_error_from_sqlx, sqlx,
};

use super::claim_exec::run_claim_in_tx;

#[derive(Debug, Clone)]
pub struct Claim<'a, M: 'static, PK: 'static> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) order_by: Vec<OrderClause>,
    pub(crate) limit: Option<i64>,
}

impl<'a, M: 'static, PK: 'static> Claim<'a, M, PK> {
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

    /// Which rows are taken first. Add a unique tiebreaker (the primary
    /// key) for a total order.
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.order_by.push(clause);
        self
    }

    /// The batch bound. Required: `run` fails without it, so a claim can
    /// never take the whole table by accident. Must be at least 1.
    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Supply the patch applied to every claimed row (the lease, the
    /// claim token, ...). Values are the caller's, not the database's.
    pub fn set<I>(self, input: I) -> ClaimSet<'a, M, PK, I> {
        ClaimSet {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: self.filters,
            order_by: self.order_by,
            limit: self.limit,
            input,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClaimSet<'a, M: 'static, PK: 'static, I> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) order_by: Vec<OrderClause>,
    pub(crate) limit: Option<i64>,
    pub(crate) input: I,
}

impl<'a, M: 'static, PK: 'static, I> ClaimSet<'a, M, PK, I>
where
    I: UpdateModelInput<M>,
{
    /// Approximate SQL of the claim; filters, policy and ordering are
    /// placeholders (the live SQL is built with bind values).
    pub fn preview_sql(&self) -> String {
        let values = self.input.sql_values();
        let sets: Vec<String> = values
            .iter()
            .enumerate()
            .map(|(i, v)| format!("{} = ${}", v.column, i + 1))
            .collect();
        let table = self.descriptor.table_name;
        let pk = self.descriptor.key_columns().join(", ");
        format!(
            "UPDATE {table} SET {} WHERE {pk} IN (SELECT {pk} FROM {table} WHERE \
             <filters> AND <update_policy> ORDER BY <order_by> LIMIT <limit> \
             FOR UPDATE SKIP LOCKED) RETURNING {}",
            sets.join(", "),
            self.descriptor.select_projection(),
        )
    }

    /// Claim and return exactly the rows updated (at most `limit`, in no
    /// guaranteed order). Rows locked by another transaction are skipped,
    /// so a short or empty batch is normal, not an error.
    pub async fn run(self, ctx: &CratestackContext) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        // Inside an `@isolation` procedure: run on its transaction and
        // defer the post-commit fan-out (docs/design/procedure-isolation.md).
        if let Some(bound) = self.runtime.bound() {
            let emits = self
                .descriptor
                .emits(cratestack_core::ModelEventKind::Updated);
            let outcome = crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx))?;
            return Ok(bound.settle(outcome, emits));
        }
        let runtime = self.runtime;
        let mut tx = runtime
            .pool()
            .begin()
            .await
            .map_err(cratestack_error_from_sqlx)?;
        let (rows, emits_event, audit_events) = run_claim_in_tx(
            &mut tx,
            runtime,
            self.descriptor,
            &self.filters,
            &self.order_by,
            self.limit,
            self.input,
            ctx,
        )
        .await?;
        tx.commit().await.map_err(cratestack_error_from_sqlx)?;
        if emits_event {
            let _ = runtime.drain_event_outbox().await;
        }
        dispatch_audit_sink(runtime, &audit_events).await;
        Ok(rows)
    }

    /// Run inside a caller-supplied transaction. The row locks live until
    /// the caller commits or rolls back. Neither the `AuditSink` fan-out
    /// nor the outbox drain happens here; see `update_many`'s `run_in_tx`.
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<RunInTxOutcome<Vec<M>>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        let (rows, _emits_event, audit_events) = run_claim_in_tx(
            tx,
            self.runtime,
            self.descriptor,
            &self.filters,
            &self.order_by,
            self.limit,
            self.input,
            ctx,
        )
        .await?;
        Ok(RunInTxOutcome::new(rows, audit_events))
    }
}
