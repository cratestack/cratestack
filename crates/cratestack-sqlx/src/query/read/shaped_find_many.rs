//! `find_many().latest_per(..)` / `.distinct_on(..)` / `.after_tuple(..)`:
//! relation-traversing read shapes on the caller's transaction
//! (cratestack#1447).
//!
//! * `DISTINCT ON (cols)` keeps one row per distinct `cols`, the first in
//!   the query's order. `latest_per(parent, by)` is the sugar for "the
//!   newest child row per parent". The model's read policy and soft-delete
//!   scope sit in the `WHERE`, which Postgres evaluates before `DISTINCT
//!   ON`, so the winner is the newest row the caller may *read*.
//! * `where_latest(..)` filters the winners (e.g. "latest transition is
//!   `pending`"): the `DISTINCT ON` select becomes a subquery aliased as
//!   the table, so relation filters keep resolving.
//! * `after_tuple(..)` adds one row-value bound `(a, b) > ($1, $2)`.

use cratestack_sql::{IntoColumnName, ReadSource, SqlValue};

use crate::query::support::TupleKeyset;
use crate::{FilterExpr, OrderClause, SortDirection, SqlxRuntime};

#[derive(Clone)]
pub struct ShapedFindMany<'a, M: 'static, PK: 'static> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static dyn ReadSource<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) order_by: Vec<OrderClause>,
    pub(crate) limit: Option<i64>,
    pub(crate) offset: Option<i64>,
    pub(crate) distinct: Vec<&'static str>,
    pub(crate) latest_filters: Vec<FilterExpr>,
    pub(crate) tuple: Option<TupleKeyset>,
    pub(crate) locked: bool,
}

impl<'a, M: 'static, PK: 'static> ShapedFindMany<'a, M, PK> {
    pub fn where_(mut self, filter: crate::Filter) -> Self {
        self.filters.push(FilterExpr::from(filter));
        self
    }

    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.filters.push(filter);
        self
    }

    /// Order inside each `distinct_on` group: the first row wins.
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.order_by.push(clause);
        self
    }

    /// `DISTINCT ON (columns)`: one row per distinct tuple of `columns`,
    /// the first by [`Self::order_by`]. Results come back ordered by the
    /// `columns`.
    pub fn distinct_on<C: IntoColumnName>(mut self, columns: impl IntoIterator<Item = C>) -> Self {
        self.distinct = columns.into_iter().map(|c| c.into_column_name()).collect();
        self
    }

    /// The newest row per `partition`, newest meaning the largest `by`
    /// (ties broken by the primary key, descending).
    pub fn latest_per(self, partition: impl IntoColumnName, by: impl IntoColumnName) -> Self {
        let by = by.into_column_name();
        let pk = self.descriptor.primary_key();
        let mut shaped = self
            .distinct_on([partition.into_column_name()])
            .order_by(OrderClause::column(by, SortDirection::Desc));
        if by != pk {
            shaped = shaped.order_by(OrderClause::column(pk, SortDirection::Desc));
        }
        shaped
    }

    /// Filter the rows `distinct_on` / `latest_per` picked (needs one of
    /// them). Plain `where_` filters decide which rows compete.
    pub fn where_latest(mut self, filter: FilterExpr) -> Self {
        self.latest_filters.push(filter);
        self
    }

    /// Rows strictly after (`Asc`) or before (`Desc`) the cursor tuple, as
    /// one `(a, b) > ($1, $2)` comparison. Without an `order_by` the rows
    /// are ordered by `columns` in `direction`. Values cannot be `NULL`.
    pub fn after_tuple<C: IntoColumnName>(
        mut self,
        columns: impl IntoIterator<Item = C>,
        values: impl IntoIterator<Item = SqlValue>,
        direction: SortDirection,
    ) -> Self {
        self.tuple = Some(TupleKeyset {
            columns: columns.into_iter().map(|c| c.into_column_name()).collect(),
            values: values.into_iter().collect(),
            direction,
        });
        self
    }

    pub fn limit(mut self, limit: i64) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn offset(mut self, offset: i64) -> Self {
        self.offset = Some(offset);
        self
    }
}
