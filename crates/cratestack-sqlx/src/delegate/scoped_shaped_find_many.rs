//! Context-bound wrapper for [`ShapedFindMany`] (cratestack#1447).

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_sql::{IntoColumnName, SqlValue};

use crate::{Filter, FilterExpr, OrderClause, ScopedFindMany, ShapedFindMany, SortDirection, sqlx};

#[derive(Clone)]
pub struct ScopedShapedFindMany<'a, M: 'static, PK: 'static> {
    request: ShapedFindMany<'a, M, PK>,
    ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static> ScopedShapedFindMany<'a, M, PK> {
    pub fn where_(mut self, filter: Filter) -> Self {
        self.request = self.request.where_(filter);
        self
    }

    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.request = self.request.where_expr(filter);
        self
    }

    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.request = self.request.order_by(clause);
        self
    }

    pub fn distinct_on<C: IntoColumnName>(mut self, columns: impl IntoIterator<Item = C>) -> Self {
        self.request = self.request.distinct_on(columns);
        self
    }

    pub fn latest_per(mut self, partition: impl IntoColumnName, by: impl IntoColumnName) -> Self {
        self.request = self.request.latest_per(partition, by);
        self
    }

    pub fn where_latest(mut self, filter: FilterExpr) -> Self {
        self.request = self.request.where_latest(filter);
        self
    }

    pub fn after_tuple<C: IntoColumnName>(
        mut self,
        columns: impl IntoIterator<Item = C>,
        values: impl IntoIterator<Item = SqlValue>,
        direction: SortDirection,
    ) -> Self {
        self.request = self.request.after_tuple(columns, values, direction);
        self
    }

    pub fn limit(mut self, limit: i64) -> Self {
        self.request = self.request.limit(limit);
        self
    }

    pub fn offset(mut self, offset: i64) -> Self {
        self.request = self.request.offset(offset);
        self
    }

    pub fn preview_scoped_sql(&self) -> Result<String, CratestackError> {
        self.request.preview_scoped_sql(&self.ctx)
    }

    pub async fn run(self) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        self.request.run(&self.ctx).await
    }

    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        self.request.run_in_tx(tx, &self.ctx).await
    }
}

impl<'a, M: 'static, PK: 'static> ScopedFindMany<'a, M, PK> {
    /// See [`crate::FindMany::shaped`].
    pub fn shaped(self) -> ScopedShapedFindMany<'a, M, PK> {
        ScopedShapedFindMany {
            request: self.request.shaped(),
            ctx: self.ctx,
        }
    }

    /// See [`ShapedFindMany::distinct_on`].
    pub fn distinct_on<C: IntoColumnName>(
        self,
        columns: impl IntoIterator<Item = C>,
    ) -> ScopedShapedFindMany<'a, M, PK> {
        self.shaped().distinct_on(columns)
    }

    /// See [`ShapedFindMany::latest_per`].
    pub fn latest_per(
        self,
        partition: impl IntoColumnName,
        by: impl IntoColumnName,
    ) -> ScopedShapedFindMany<'a, M, PK> {
        self.shaped().latest_per(partition, by)
    }

    /// See [`ShapedFindMany::after_tuple`].
    pub fn after_tuple<C: IntoColumnName>(
        self,
        columns: impl IntoIterator<Item = C>,
        values: impl IntoIterator<Item = SqlValue>,
        direction: SortDirection,
    ) -> ScopedShapedFindMany<'a, M, PK> {
        self.shaped().after_tuple(columns, values, direction)
    }
}
