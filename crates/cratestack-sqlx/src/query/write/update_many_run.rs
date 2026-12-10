//! `UpdateManySet::run` / `run_in_tx` / `preview_sql`: split from
//! `update_many.rs` to keep each file small.

use cratestack_core::{BatchSummary, CratestackContext, CratestackError};

use crate::audit::{RunInTxOutcome, dispatch_audit_sink};
use crate::{UpdateManySet, UpdateModelInput, cratestack_error_from_sqlx, sqlx};

use super::preview::render_update_many_preview_sql;
use super::update_many_exec::run_update_many_in_tx;

impl<'a, M: 'static, PK: 'static, I> UpdateManySet<'a, M, PK, I>
where
    I: UpdateModelInput<M>,
{
    pub fn preview_sql(&self) -> String {
        let values = self.input.sql_values();
        let columns: Vec<&str> = values
            .iter()
            .map(|v| v.column)
            .chain(self.set_exprs.iter().map(|e| e.column))
            .collect();
        render_update_many_preview_sql(
            self.descriptor.table_name,
            self.descriptor.soft_delete_column.is_some(),
            self.descriptor.version_column,
            &columns,
            &self.descriptor.select_projection(),
        )
    }

    /// Returns `BatchSummary { total, ok, err }` where
    /// `total = ok = rows actually updated` and `err = 0`.
    /// Statement-level failures surface as the outer `Err`.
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
                .emits(cratestack_core::ModelEventKind::Updated);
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
        let (summary, emits_event, audit_events) = run_update_many_in_tx(
            &mut tx,
            runtime,
            descriptor,
            (&self.filters, &self.bound, &self.set_exprs),
            self.input,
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

    /// Run inside a caller-supplied transaction. Audit + outbox
    /// writes land in `tx`; caller commits. Neither the `AuditSink`
    /// fan-out nor the event outbox drain happens here — see
    /// `create.rs`'s `run_in_tx` doc comment for the full contract and
    /// how a caller opts into both after their own commit.
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<RunInTxOutcome<BatchSummary>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        let (summary, _emits_event, audit_events) = run_update_many_in_tx(
            tx,
            self.runtime,
            self.descriptor,
            (&self.filters, &self.bound, &self.set_exprs),
            self.input,
            ctx,
        )
        .await?;
        Ok(RunInTxOutcome::new(summary, audit_events))
    }
}
