//! `update_many().where_(...).set(...)` wrappers — predicate-driven
//! bulk UPDATE bound to a `CratestackContext`.

use cratestack_core::{CratestackContext, CratestackError};

use crate::audit::RunInTxOutcome;
use cratestack_sql::{FieldRef, ValueExpr};

use crate::{
    Filter, FilterExpr, NoValues, OrderClause, SqlColumnValue, UpdateMany, UpdateManySet,
    UpdateModelInput, sqlx,
};

#[derive(Debug, Clone)]
pub struct ScopedUpdateMany<'a, M: 'static, PK: 'static> {
    request: UpdateMany<'a, M, PK>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static> ScopedUpdateMany<'a, M, PK> {
    pub(super) fn new(request: UpdateMany<'a, M, PK>, ctx: CratestackContext) -> Self {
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

    /// See [`UpdateMany::where_optional`].
    pub fn where_optional<F>(mut self, filter: Option<F>) -> Self
    where
        F: Into<FilterExpr>,
    {
        self.request = self.request.where_optional(filter);
        self
    }

    /// See [`UpdateMany::where_row_not_distinct_from`].
    pub fn where_row_not_distinct_from(
        mut self,
        values: impl IntoIterator<Item = SqlColumnValue>,
    ) -> Self {
        self.request = self.request.where_row_not_distinct_from(values);
        self
    }

    /// See [`UpdateMany::order_by`].
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.request = self.request.order_by(clause);
        self
    }

    /// See [`UpdateMany::limit`].
    pub fn limit(mut self, limit: i64) -> Self {
        self.request = self.request.limit(limit);
        self
    }

    /// See [`UpdateMany::set_expr`].
    pub fn set_expr<T>(
        self,
        column: FieldRef<M, T>,
        expr: impl Into<ValueExpr>,
    ) -> ScopedUpdateManySet<'a, M, PK, NoValues> {
        ScopedUpdateManySet {
            request: self.request.set_expr(column, expr),
            ctx: self.ctx,
        }
    }

    pub fn set<I>(self, input: I) -> ScopedUpdateManySet<'a, M, PK, I> {
        ScopedUpdateManySet {
            request: self.request.set(input),
            ctx: self.ctx,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScopedUpdateManySet<'a, M: 'static, PK: 'static, I> {
    request: UpdateManySet<'a, M, PK, I>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static, I> ScopedUpdateManySet<'a, M, PK, I> {
    /// See [`UpdateManySet::set_expr`].
    pub fn set_expr<T>(mut self, column: FieldRef<M, T>, expr: impl Into<ValueExpr>) -> Self {
        self.request = self.request.set_expr(column, expr);
        self
    }

    /// See [`UpdateMany::order_by`].
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.request = self.request.order_by(clause);
        self
    }

    /// See [`UpdateMany::limit`].
    pub fn limit(mut self, limit: i64) -> Self {
        self.request = self.request.limit(limit);
        self
    }
}

impl<'a, M: 'static, PK: 'static, I> ScopedUpdateManySet<'a, M, PK, I>
where
    I: UpdateModelInput<M>,
{
    pub fn preview_sql(&self) -> String {
        self.request.preview_sql()
    }

    pub async fn run(self) -> Result<cratestack_core::BatchSummary, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        self.request.run(&self.ctx).await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<RunInTxOutcome<cratestack_core::BatchSummary>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow> + serde::Serialize,
    {
        self.request.run_in_tx(tx, &self.ctx).await
    }
}
