//! `aggregate().group_by([..]).select([..])` — `GROUP BY` returning one
//! typed row per group, on the caller's transaction. Shares
//! [`push_scoped_conditions`] with `find_many`/`count`, so the model's
//! read policy and soft-delete scope apply to the rows before grouping.

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_sql::{IntoColumnName, ReadSource};

use crate::query::support::{ReadPolicyKind, push_scoped_conditions};
use crate::{FilterExpr, SqlxRuntime, sqlx};

use super::aggregate_expr::AggregateExpr;
use super::aggregate_having::{HavingExpr, push_having};

#[derive(Clone)]
pub struct GroupedAggregate<'a, M: 'static, PK: 'static> {
    runtime: &'a SqlxRuntime,
    descriptor: &'static dyn ReadSource<M, PK>,
    group_by: Vec<&'static str>,
    select: Vec<AggregateExpr>,
    having: Vec<HavingExpr>,
    filters: Vec<FilterExpr>,
}

impl<'a, M: 'static, PK: 'static> GroupedAggregate<'a, M, PK> {
    pub(super) fn new(
        runtime: &'a SqlxRuntime,
        descriptor: &'static dyn ReadSource<M, PK>,
        group_by: Vec<&'static str>,
    ) -> Self {
        Self {
            runtime,
            descriptor,
            group_by,
            select: Vec::new(),
            having: Vec::new(),
            filters: Vec::new(),
        }
    }

    /// The aggregates to compute per group (appends).
    pub fn select(mut self, exprs: impl IntoIterator<Item = AggregateExpr>) -> Self {
        self.select.extend(exprs);
        self
    }

    /// Keep only groups satisfying `condition` (`HAVING`), built from an
    /// aggregate: `agg::count_all().gt(5)`. Repeated calls are ANDed.
    /// Values are bound, never interpolated.
    pub fn having(mut self, condition: HavingExpr) -> Self {
        self.having.push(condition);
        self
    }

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

    pub fn where_optional<F>(mut self, filter: Option<F>) -> Self
    where
        F: Into<FilterExpr>,
    {
        if let Some(filter) = filter {
            self.filters.push(filter.into());
        }
        self
    }

    fn build_query(
        &self,
        ctx: &CratestackContext,
    ) -> Result<sqlx::QueryBuilder<sqlx::Postgres>, CratestackError> {
        if self.select.is_empty() {
            return Err(CratestackError::Validation(
                "grouped aggregate needs at least one select() expression".to_owned(),
            ));
        }
        let mut seen: Vec<&str> = self.group_by.clone();
        for expr in &self.select {
            if seen.contains(&expr.alias_str()) {
                return Err(CratestackError::Validation(format!(
                    "grouped aggregate output name `{}` is used twice; give it an alias()",
                    expr.alias_str()
                )));
            }
            seen.push(expr.alias_str());
        }
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        for column in &self.group_by {
            query.push(*column).push(", ");
        }
        for (index, expr) in self.select.iter().enumerate() {
            if index > 0 {
                query.push(", ");
            }
            expr.push_sql(&mut query, ctx);
        }
        query.push(" FROM ").push(self.descriptor.table_name());
        push_scoped_conditions(
            &mut query,
            self.descriptor,
            &self.filters,
            None::<(&'static str, i64)>,
            ctx,
            ReadPolicyKind::List,
        );
        if !self.group_by.is_empty() {
            let cols = self.group_by.join(", ");
            query.push(" GROUP BY ").push(cols.as_str());
            push_having(&mut query, &self.having, ctx);
            query.push(" ORDER BY ").push(cols.as_str());
        } else {
            push_having(&mut query, &self.having, ctx);
        }
        Ok(query)
    }

    /// The exact SQL this would run, without executing it.
    pub fn preview_scoped_sql(&self, ctx: &CratestackContext) -> Result<String, CratestackError> {
        Ok(self.build_query(ctx)?.into_string())
    }

    /// Run on the pool (or the bound `@isolation` transaction). Rows are
    /// ordered by the group columns.
    pub async fn run<T>(self, ctx: &CratestackContext) -> Result<Vec<T>, CratestackError>
    where
        T: Send + Unpin + for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx));
        }
        let mut query = self.build_query(ctx)?;
        query
            .build_query_as::<T>()
            .fetch_all(self.runtime.pool())
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }

    /// Run on the caller's transaction, so the groups share its
    /// snapshot (e.g. a read-only `REPEATABLE READ` transaction).
    pub async fn run_in_tx<'tx, T>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<Vec<T>, CratestackError>
    where
        T: Send + Unpin + for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        let mut query = self.build_query(ctx)?;
        query
            .build_query_as::<T>()
            .fetch_all(&mut **tx)
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }
}

impl<'a, M: 'static, PK: 'static> super::aggregate::Aggregate<'a, M, PK> {
    /// `GROUP BY <cols>`; follow with `.select([..])`. An empty list
    /// groups the whole table into one row.
    pub fn group_by<C: IntoColumnName>(
        self,
        columns: impl IntoIterator<Item = C>,
    ) -> GroupedAggregate<'a, M, PK> {
        GroupedAggregate::new(
            self.runtime,
            self.descriptor,
            columns.into_iter().map(|c| c.into_column_name()).collect(),
        )
    }
}
