//! Bulk UPDATE-by-predicate: emit one statement that mutates every
//! row the filter matches AND the update policy admits, in one
//! round-trip.
//!
//! Differences from per-row `.update(id).set(input)`:
//!   * No `if_match` slot — bulk updates aren't an optimistic-locking
//!     idiom. `@version` is auto-incremented for every matched row;
//!     the caller does NOT supply an expected version.
//!   * Requires at least one filter — predicate-less bulk updates
//!     should be raw SQL so the intent is obvious at review.

use cratestack_sql::{FieldRef, SetExpr, ValueExpr};

use crate::{FilterExpr, ModelDescriptor, OrderClause, SqlxRuntime, UpdateModelInput};

use super::bulk_bound::BulkBound;

#[derive(Debug, Clone)]
pub struct UpdateMany<'a, M: 'static, PK: 'static> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) bound: BulkBound,
    pub(crate) set_exprs: Vec<SetExpr>,
}

/// The input of an `update_many` that sets only through `.set_expr(..)`:
/// no plain values.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoValues;

impl<M> UpdateModelInput<M> for NoValues {
    fn sql_values(&self) -> Vec<crate::SqlColumnValue> {
        Vec::new()
    }
}

impl<'a, M: 'static, PK: 'static> UpdateMany<'a, M, PK> {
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

    /// Conditionally append a filter — `None` is a no-op.
    pub fn where_optional<F>(mut self, filter: Option<F>) -> Self
    where
        F: Into<FilterExpr>,
    {
        if let Some(filter) = filter {
            self.filters.push(filter.into());
        }
        self
    }

    /// Whole-row, null-safe match (`IS NOT DISTINCT FROM` per column);
    /// see [`FilterExpr::row_not_distinct_from`].
    pub fn where_row_not_distinct_from(
        mut self,
        values: impl IntoIterator<Item = crate::SqlColumnValue>,
    ) -> Self {
        self.filters.push(FilterExpr::row_not_distinct_from(values));
        self
    }

    /// Bound the batch: update only the first rows in this order. Needs
    /// `.limit(n)`; add a unique tiebreaker for a total order. See
    /// [`super::bulk_bound`] for the locking caveat.
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.bound.order_by.push(clause);
        self
    }

    /// Update at most `limit` rows (`limit >= 1`).
    pub fn limit(mut self, limit: i64) -> Self {
        self.bound.limit = Some(limit);
        self
    }

    /// Supply the patch values. Returns a builder ready to `.run(ctx)`.
    pub fn set<I>(self, input: I) -> UpdateManySet<'a, M, PK, I> {
        UpdateManySet {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: self.filters,
            bound: self.bound,
            set_exprs: self.set_exprs,
            input,
        }
    }

    /// Set `column` from an expression over the row's own columns:
    /// `.set_expr(attempts, attempts + 1)`, `ValueExpr::greatest(..)`,
    /// `ValueExpr::array_append(..)`. Combine with `.set(input)` for
    /// plain values; a column may be set only once.
    pub fn set_expr<T>(
        self,
        column: FieldRef<M, T>,
        expr: impl Into<ValueExpr>,
    ) -> UpdateManySet<'a, M, PK, NoValues> {
        self.set(NoValues).set_expr(column, expr)
    }
}

#[derive(Debug, Clone)]
pub struct UpdateManySet<'a, M: 'static, PK: 'static, I> {
    pub(crate) runtime: &'a SqlxRuntime,
    pub(crate) descriptor: &'static ModelDescriptor<M, PK>,
    pub(crate) filters: Vec<FilterExpr>,
    pub(crate) bound: BulkBound,
    pub(crate) set_exprs: Vec<SetExpr>,
    pub(crate) input: I,
}

impl<'a, M: 'static, PK: 'static, I> UpdateManySet<'a, M, PK, I> {
    /// See [`UpdateMany::set_expr`].
    pub fn set_expr<T>(mut self, column: FieldRef<M, T>, expr: impl Into<ValueExpr>) -> Self {
        self.set_exprs.push(SetExpr {
            column: column.column_name(),
            expr: expr.into(),
        });
        self
    }

    /// See [`UpdateMany::order_by`].
    pub fn order_by(mut self, clause: OrderClause) -> Self {
        self.bound.order_by.push(clause);
        self
    }

    /// See [`UpdateMany::limit`].
    pub fn limit(mut self, limit: i64) -> Self {
        self.bound.limit = Some(limit);
        self
    }
}
