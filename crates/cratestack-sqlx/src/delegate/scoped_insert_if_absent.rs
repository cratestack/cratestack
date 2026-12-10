//! `.bind(ctx)`-scoped wrapper for `.insert_if_absent(..)`
//! (cratestack#1376). Purely a `ctx`-carrying wrapper over
//! [`InsertIfAbsent`]; see it for the run-time semantics.

use cratestack_core::{CratestackContext, CratestackError};

use crate::audit::RunInTxOutcome;
use crate::{CreateModelInput, InsertIfAbsent, InsertIfAbsentOutcome, sqlx};

#[derive(Debug, Clone)]
pub struct ScopedInsertIfAbsent<'a, M: 'static, PK: 'static, I> {
    request: InsertIfAbsent<'a, M, PK, I>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static, I> ScopedInsertIfAbsent<'a, M, PK, I> {
    pub(super) fn new(request: InsertIfAbsent<'a, M, PK, I>, ctx: CratestackContext) -> Self {
        Self { request, ctx }
    }
}

impl<'a, M: 'static, PK: 'static, I> ScopedInsertIfAbsent<'a, M, PK, I>
where
    I: CreateModelInput<M>,
{
    /// See [`InsertIfAbsent::on_conflict`].
    pub fn on_conflict(mut self, target: cratestack_sql::ConflictTarget) -> Self {
        self.request = self.request.on_conflict(target);
        self
    }

    /// See [`InsertIfAbsent::without_read_back`].
    pub fn without_read_back(mut self) -> Self {
        self.request = self.request.without_read_back();
        self
    }

    pub fn preview_sql(&self) -> String {
        self.request.preview_sql()
    }

    pub async fn run(self) -> Result<InsertIfAbsentOutcome<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        self.request.run(&self.ctx).await
    }

    /// See [`InsertIfAbsent::run_without_returning`].
    pub async fn run_without_returning(self) -> Result<bool, CratestackError> {
        self.request.run_without_returning(&self.ctx).await
    }

    /// See [`InsertIfAbsent::run_in_tx_without_returning`].
    pub async fn run_in_tx_without_returning<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<RunInTxOutcome<bool>, CratestackError> {
        self.request
            .run_in_tx_without_returning(tx, &self.ctx)
            .await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<RunInTxOutcome<InsertIfAbsentOutcome<M>>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        self.request.run_in_tx(tx, &self.ctx).await
    }
}
