//! `InsertIfAbsent`: the lock-free `.insert_if_absent(..)` builder
//! (cratestack#1376). One `INSERT ... ON CONFLICT (<target>) DO
//! NOTHING RETURNING ...`, then, only on conflict, a plain `SELECT`.
//! Needs INSERT and SELECT privileges only; `.upsert(..).do_nothing()`
//! row-locks first and so needs UPDATE as well. Race semantics:
//! [`InsertIfAbsentOutcome`].

use cratestack_core::{CratestackContext, CratestackError};

use crate::audit::{RunInTxOutcome, dispatch_audit_sink};
use crate::{
    ConflictTarget, CreateModelInput, InsertIfAbsentOutcome, ModelDescriptor, SqlxRuntime,
    cratestack_error_from_sqlx, sqlx,
};

use super::insert_if_absent_exec::run_insert_if_absent_in_tx;

#[derive(Debug, Clone)]
pub struct InsertIfAbsent<'a, M: 'static, PK: 'static, I> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) input: I,
    pub(crate) conflict_target: ConflictTarget,
    pub(crate) read_back: bool,
}

impl<'a, M: 'static, PK: 'static, I> InsertIfAbsent<'a, M, PK, I>
where
    I: CreateModelInput<M>,
{
    /// Choose the conflict target: the primary key (the default) or
    /// `ConflictTarget::columns(..)` naming a unique index. Works with
    /// a server-generated id when the target is another unique column.
    pub fn on_conflict(mut self, target: ConflictTarget) -> Self {
        self.conflict_target = target;
        self
    }

    /// Skip the read-back `SELECT`: a conflict reports
    /// `Existing(None)` after the single `INSERT`.
    pub fn without_read_back(mut self) -> Self {
        self.read_back = false;
        self
    }

    /// Render an approximate SQL preview of the `INSERT` statement.
    /// Like `UpsertRecordDoNothing::preview_sql`, it does not validate
    /// the conflict target; `run` does.
    pub fn preview_sql(&self) -> String {
        let values = self.input.sql_values();
        let placeholders = (1..=values.len())
            .map(|index| format!("${index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let columns = values
            .iter()
            .map(|value| value.column)
            .collect::<Vec<_>>()
            .join(", ");
        let conflict_tuple = match self.conflict_target.as_columns() {
            None => self.descriptor.primary_key.to_owned(),
            Some(cols) => cols.join(", "),
        };
        let conflict_predicate = match self.conflict_target.predicate() {
            Some(predicate) => format!(" WHERE {predicate}"),
            None => String::new(),
        };
        format!(
            "INSERT INTO {table} ({columns}) VALUES ({placeholders}) \
             ON CONFLICT ({conflict_tuple}){conflict_predicate} DO NOTHING \
             RETURNING {projection}",
            table = self.descriptor.table_name,
            projection = self.descriptor.select_projection(),
        )
    }

    pub async fn run(
        self,
        ctx: &CratestackContext,
    ) -> Result<InsertIfAbsentOutcome<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        // Inside an `@isolation` procedure: run on its transaction and
        // defer the post-commit fan-out (docs/design/procedure-isolation.md).
        if let Some(bound) = self.runtime.bound() {
            let emits = self
                .descriptor
                .emits(cratestack_core::ModelEventKind::Created);
            let outcome = crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx))?;
            return Ok(bound.settle(outcome, emits));
        }
        let runtime = self.runtime;
        let mut tx = runtime
            .pool()
            .begin()
            .await
            .map_err(cratestack_error_from_sqlx)?;
        let (outcome, emits_event, audit_event) = run_insert_if_absent_in_tx(
            &mut tx,
            runtime,
            self.descriptor,
            self.input,
            self.conflict_target,
            self.read_back,
            ctx,
        )
        .await?;
        tx.commit().await.map_err(cratestack_error_from_sqlx)?;
        if emits_event {
            let _ = runtime.drain_event_outbox().await;
        }
        if let Some(event) = &audit_event {
            dispatch_audit_sink(runtime, std::slice::from_ref(event)).await;
        }
        Ok(outcome)
    }

    /// Like [`Self::run`] but participates in a caller-supplied
    /// transaction. Neither the outbox drain nor the `AuditSink`
    /// fan-out happens here; see `CreateRecord::run_in_tx`.
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<RunInTxOutcome<InsertIfAbsentOutcome<M>>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        let (outcome, _emits_event, audit_event) = run_insert_if_absent_in_tx(
            tx,
            self.runtime,
            self.descriptor,
            self.input,
            self.conflict_target,
            self.read_back,
            ctx,
        )
        .await?;
        Ok(RunInTxOutcome::new(
            outcome,
            audit_event.into_iter().collect(),
        ))
    }
}
