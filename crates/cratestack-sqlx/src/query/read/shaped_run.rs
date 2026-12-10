//! Query assembly and execution of [`ShapedFindMany`] (cratestack#1447).

use cratestack_core::{CratestackContext, CratestackError};

use crate::query::support::{
    ReadPolicyKind, push_filter_query, push_order_and_paging, push_scoped_conditions_keyset,
};
use crate::{OrderClause, SortDirection, sqlx};

use super::ShapedFindMany;

impl<'a, M: 'static, PK: 'static> ShapedFindMany<'a, M, PK> {
    /// `distinct_on` columns lead the `ORDER BY` (Postgres requires it),
    /// each with the caller's clause for it when given.
    fn effective_order(&self) -> Vec<OrderClause> {
        if self.distinct.is_empty() {
            if self.order_by.is_empty()
                && let Some(tuple) = &self.tuple
            {
                return tuple
                    .columns
                    .iter()
                    .map(|c| OrderClause::column(c, tuple.direction))
                    .collect();
            }
            return self.order_by.clone();
        }
        let mut order = Vec::new();
        let mut rest = self.order_by.clone();
        for column in &self.distinct {
            match rest.iter().position(|c| c.targets_column(column)) {
                Some(at) => order.push(rest.remove(at)),
                None => order.push(OrderClause::column(column, SortDirection::Asc)),
            }
        }
        order.extend(rest);
        order
    }

    pub(crate) fn build_query(
        &self,
        ctx: &CratestackContext,
    ) -> Result<sqlx::QueryBuilder<sqlx::Postgres>, CratestackError> {
        if self.locked {
            return Err(CratestackError::BadRequest(
                "row locks (`.lock(..)`) are not supported on `distinct_on` / `latest_per` / \
                 `after_tuple` reads"
                    .to_owned(),
            ));
        }
        if let Some(tuple) = &self.tuple {
            tuple.validate()?;
        }
        if self.distinct.is_empty() && !self.latest_filters.is_empty() {
            return Err(CratestackError::Validation(
                "`where_latest` filters the rows `distinct_on` / `latest_per` picked: call one first"
                    .to_owned(),
            ));
        }
        let wrap = !self.latest_filters.is_empty();
        // Wrapped, the inner select keeps the raw columns (`*`) so the
        // outer filter and ORDER BY see column names, and the outer select
        // applies the model's projection (which aliases them).
        let projection = self.descriptor.select_projection();
        let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
        if wrap {
            query.push(projection.as_str()).push(" FROM (SELECT ");
        }
        if !self.distinct.is_empty() {
            query
                .push("DISTINCT ON (")
                .push(self.distinct.join(", "))
                .push(") ");
        }
        query
            .push(if wrap { "*" } else { projection.as_str() })
            .push(" FROM ")
            .push(self.descriptor.table_name());
        push_scoped_conditions_keyset(
            &mut query,
            self.descriptor,
            &self.filters,
            None::<(&'static str, i64)>,
            self.tuple.as_ref(),
            ctx,
            ReadPolicyKind::List,
        );
        let order = self.effective_order();
        if !wrap {
            push_order_and_paging(&mut query, &order, self.limit, self.offset, ctx);
            return Ok(query);
        }
        push_order_and_paging(&mut query, &order, None, None, ctx);
        query
            .push(") AS ")
            .push(self.descriptor.table_name())
            .push(" WHERE ");
        push_filter_query(&mut query, &self.latest_filters, ctx);
        let outer: Vec<OrderClause> = self
            .distinct
            .iter()
            .map(|c| OrderClause::column(c, SortDirection::Asc))
            .collect();
        push_order_and_paging(&mut query, &outer, self.limit, self.offset, ctx);
        Ok(query)
    }

    /// The exact SQL this would run for `ctx`, without executing it.
    pub fn preview_scoped_sql(&self, ctx: &CratestackContext) -> Result<String, CratestackError> {
        Ok(self.build_query(ctx)?.into_string())
    }

    pub async fn run(self, ctx: &CratestackContext) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        if let Some(bound) = self.runtime.bound() {
            return crate::bound::in_bound_savepoint!(bound, |sp| self.run_in_tx(sp, ctx));
        }
        let mut query = self.build_query(ctx)?;
        query
            .build_query_as::<M>()
            .fetch_all(self.runtime.pool())
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }

    /// Run on the caller's transaction, sharing its snapshot.
    pub async fn run_in_tx<'tx>(
        self,
        tx: &mut sqlx::Transaction<'tx, sqlx::Postgres>,
        ctx: &CratestackContext,
    ) -> Result<Vec<M>, CratestackError>
    where
        for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        let mut query = self.build_query(ctx)?;
        query
            .build_query_as::<M>()
            .fetch_all(&mut **tx)
            .await
            .map_err(crate::error::cratestack_error_from_sqlx)
    }
}
