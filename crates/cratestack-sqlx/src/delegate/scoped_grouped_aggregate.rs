//! Context-bound wrapper for [`GroupedAggregate`].

use cratestack_core::{CratestackContext, CratestackError};

use crate::{AggregateExpr, Filter, FilterExpr, GroupedAggregate, HavingExpr, sqlx};

#[derive(Clone)]
pub struct ScopedGroupedAggregate<'a, M: 'static, PK: 'static> {
    pub(super) request: GroupedAggregate<'a, M, PK>,
    pub(super) ctx: CratestackContext,
}

impl<'a, M: 'static, PK: 'static> ScopedGroupedAggregate<'a, M, PK> {
    pub fn select(mut self, exprs: impl IntoIterator<Item = AggregateExpr>) -> Self {
        self.request = self.request.select(exprs);
        self
    }

    pub fn having(mut self, condition: HavingExpr) -> Self {
        self.request = self.request.having(condition);
        self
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

    pub fn preview_scoped_sql(&self) -> Result<String, CratestackError> {
        self.request.preview_scoped_sql(&self.ctx)
    }

    pub async fn run<T>(self) -> Result<Vec<T>, CratestackError>
    where
        T: Send + Unpin + for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        self.request.run::<T>(&self.ctx).await
    }

    pub async fn run_in_tx<'tx, T>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
    ) -> Result<Vec<T>, CratestackError>
    where
        T: Send + Unpin + for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        self.request.run_in_tx::<T>(tx, &self.ctx).await
    }
}
