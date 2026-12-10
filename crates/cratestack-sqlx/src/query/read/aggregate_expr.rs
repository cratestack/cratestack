//! One aggregate in a grouped `SELECT` list: function, optional column,
//! optional `FILTER (WHERE ..)`, output alias, optional `::text` cast.
//! Build them with the free functions in [`crate::agg`].

use cratestack_core::CratestackContext;
use cratestack_sql::IntoColumnName;

use crate::query::support::push_filter_query;
use crate::{Filter, FilterExpr, sqlx};

#[derive(Debug, Clone, Copy)]
enum Func {
    CountAll,
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

/// A single aggregate output column of a grouped aggregate.
///
/// The output column is named by [`alias`](Self::alias), defaulting to
/// `count` for `count_all()` and `<fn>_<column>` otherwise, so the row
/// type's field names must match (`sqlx::FromRow`).
#[derive(Clone)]
pub struct AggregateExpr {
    func: Func,
    column: Option<&'static str>,
    filters: Vec<FilterExpr>,
    alias: String,
    as_text: bool,
}

fn expr(func: Func, column: Option<&'static str>, name: &str) -> AggregateExpr {
    let alias = match column {
        Some(column) => format!("{name}_{column}"),
        None => name.to_owned(),
    };
    AggregateExpr {
        func,
        column,
        filters: Vec::new(),
        alias,
        as_text: false,
    }
}

/// `COUNT(*)`, aliased `count`.
pub fn count_all() -> AggregateExpr {
    expr(Func::CountAll, None, "count")
}

/// `COUNT(<col>)` (non-null values), aliased `count_<col>`.
pub fn count<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr(Func::Count, Some(column.into_column_name()), "count")
}

/// `SUM(<col>)`, aliased `sum_<col>`.
pub fn sum<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr(Func::Sum, Some(column.into_column_name()), "sum")
}

/// `AVG(<col>)`, aliased `avg_<col>`.
pub fn avg<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr(Func::Avg, Some(column.into_column_name()), "avg")
}

/// `MIN(<col>)`, aliased `min_<col>`.
pub fn min<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr(Func::Min, Some(column.into_column_name()), "min")
}

/// `MAX(<col>)`, aliased `max_<col>`.
pub fn max<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr(Func::Max, Some(column.into_column_name()), "max")
}

impl AggregateExpr {
    /// Restrict this aggregate to rows matching `filter`:
    /// `AGG(..) FILTER (WHERE ..)`. Repeated calls are ANDed. The
    /// group-level read policy still applies to every row first.
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.push(FilterExpr::from(filter));
        self
    }

    /// Like [`filter`](Self::filter) for a composed [`FilterExpr`].
    pub fn filter_expr(mut self, filter: FilterExpr) -> Self {
        self.filters.push(filter);
        self
    }

    /// Override the output column name.
    pub fn alias(mut self, alias: &'static str) -> Self {
        self.alias = alias.to_owned();
        self
    }

    /// Cast the result to `::text` so a wide `SUM` (PG returns `NUMERIC`
    /// for `bigint`) is read exactly; decode it as [`crate::WideInt`].
    pub fn as_text(mut self) -> Self {
        self.as_text = true;
        self
    }

    pub(super) fn push_sql(
        &self,
        query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
        ctx: &CratestackContext,
    ) {
        if self.as_text {
            query.push("(");
        }
        self.push_call(query, ctx);
        if self.as_text {
            query.push(")::text");
        }
        query.push(" AS ").push(&self.alias);
    }

    /// `AGG(col) [FILTER (WHERE ..)]`, no cast and no alias: the form
    /// a `HAVING` comparison uses.
    pub(super) fn push_call(
        &self,
        query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
        ctx: &CratestackContext,
    ) {
        match (self.func, self.column) {
            (Func::CountAll, _) | (Func::Count, None) => query.push("COUNT(*)"),
            (func, Some(col)) => {
                let name = match func {
                    Func::Count => "COUNT",
                    Func::Sum => "SUM",
                    Func::Avg => "AVG",
                    Func::Min => "MIN",
                    _ => "MAX",
                };
                query.push(name).push("(").push(col).push(")")
            }
            (_, None) => unreachable!("column aggregates always carry a column"),
        };
        if !self.filters.is_empty() {
            query.push(" FILTER (WHERE ");
            push_filter_query(query, &self.filters, ctx);
            query.push(")");
        }
    }

    pub(super) fn alias_str(&self) -> &str {
        &self.alias
    }
}
