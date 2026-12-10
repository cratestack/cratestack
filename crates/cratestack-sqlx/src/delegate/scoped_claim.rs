//! `.claim()` wrappers: bounded `SKIP LOCKED` claim bound to a
//! `CratestackContext` (cratestack#1441). See [`crate::Claim`].

use cratestack_core::{CratestackContext, CratestackError};

use crate::audit::RunInTxOutcome;
use crate::{Claim, ClaimSet, Filter, FilterExpr, OrderClause, UpdateModelInput, sqlx};

#[derive(Debug, Clone)]
pub struct ScopedClaim<'a, M: 'static, PK: 'static> {
    request: Claim<'a, M, PK>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static> ScopedClaim<'a, M, PK> {
    pub(super) fn new(request: Claim<'a, M, PK>, ctx: CratestackContext) -> Self {
        Self { request, ctx }
    }

    pub fn where_(mut self, filter: Filter) -> Self {
        self.request = self.request.where_(filter);
        self
    }

    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.request = self.request.where_expr(filter);
        self
    }

    pub fn where_any(mut self, filters: impl IntoIterator<Item = FilterExpr>) -> Self {
        self.request = self.request.where_any(filters);
        self
    }

    pub fn where_optional<F>(mut self, filter: Option<F>) -> Self
    where
        F: Into<FilterExpr>,
    {
        self.request = self.request.where_optional(filter);
        self
    }

    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.request = self.request.order_by(clause);
        self
    }

    pub fn limit(mut self, limit: i64) -> Self {
        self.request = self.request.limit(limit);
        self
    }

    pub fn set<I>(self, input: I) -> ScopedClaimSet<'a, M, PK, I> {
        ScopedClaimSet {
            request: self.request.set(input),
            ctx: self.ctx,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScopedClaimSet<'a, M: 'static, PK: 'static, I> {
    request: ClaimSet<'a, M, PK, I>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static, I> ScopedClaimSet<'a, M, PK, I>
where
    I: UpdateModelInput<M>,
{
    pub fn preview_sql(&self) -> String {
        self.request.preview_sql()
    }

    pub async fn run(self) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        self.request.run(&self.ctx).await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<RunInTxOutcome<Vec<M>>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        self.request.run_in_tx(tx, &self.ctx).await
    }
}
