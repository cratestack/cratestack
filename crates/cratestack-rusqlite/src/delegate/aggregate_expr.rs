//! One aggregate in a grouped `SELECT` list, and the `HAVING`
//! conditions built from it. Mirrors the Postgres builder
//! (`cratestack_sqlx::agg`) minus the wide-sum text cast: SQLite sums
//! are `i64` or `f64`. Values are always bound.

use std::fmt::Write;

use cratestack_sql::{Dialect, Filter, FilterExpr, IntoColumnName, IntoSqlValue, SqlValue};

use crate::render::render_filter_expr;

/// A single aggregate output column. The output is named by
/// [`alias`](Self::alias), defaulting to `count` / `<fn>_<column>`.
#[derive(Clone)]
pub struct AggregateExpr {
    func: &'static str,
    column: Option<&'static str>,
    filters: Vec<FilterExpr>,
    alias: String,
}

fn expr(func: &'static str, column: Option<&'static str>) -> AggregateExpr {
    let name = func.to_ascii_lowercase();
    let alias = column.map_or(name.clone(), |c| format!("{name}_{c}"));
    AggregateExpr {
        func,
        column,
        filters: Vec::new(),
        alias,
    }
}

/// `COUNT(*)`, aliased `count`.
pub fn count_all() -> AggregateExpr {
    expr("COUNT", None)
}
/// `COUNT(<col>)`, aliased `count_<col>`.
pub fn count<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr("COUNT", Some(column.into_column_name()))
}
/// `SUM(<col>)`, aliased `sum_<col>`.
pub fn sum<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr("SUM", Some(column.into_column_name()))
}
/// `AVG(<col>)`, aliased `avg_<col>`.
pub fn avg<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr("AVG", Some(column.into_column_name()))
}
/// `MIN(<col>)`, aliased `min_<col>`.
pub fn min<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr("MIN", Some(column.into_column_name()))
}
/// `MAX(<col>)`, aliased `max_<col>`.
pub fn max<C: IntoColumnName>(column: C) -> AggregateExpr {
    expr("MAX", Some(column.into_column_name()))
}

impl AggregateExpr {
    /// `AGG(..) FILTER (WHERE ..)`; repeated calls are ANDed.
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

    pub(super) fn alias_str(&self) -> &str {
        &self.alias
    }

    /// `AGG(col) [FILTER (WHERE ..)]`, no alias.
    pub(super) fn render_call(
        &self,
        dialect: &dyn Dialect,
        sql: &mut String,
        binds: &mut Vec<SqlValue>,
        bind_index: &mut usize,
    ) {
        match self.column {
            Some(column) => {
                let _ = write!(sql, "{}({column})", self.func);
            }
            None => sql.push_str("COUNT(*)"),
        }
        if !self.filters.is_empty() {
            sql.push_str(" FILTER (WHERE ");
            for (index, filter) in self.filters.iter().enumerate() {
                if index > 0 {
                    sql.push_str(" AND ");
                }
                render_filter_expr(dialect, filter, sql, binds, bind_index);
            }
            sql.push(')');
        }
    }
}

#[derive(Clone)]
enum Node {
    Cmp(AggregateExpr, &'static str, SqlValue),
    And(Vec<HavingExpr>),
    Or(Vec<HavingExpr>),
}

/// One `HAVING` condition, or a boolean combination of them.
#[derive(Clone)]
pub struct HavingExpr(Node);

impl HavingExpr {
    /// All of `conditions` (`AND`; an empty list is true).
    pub fn all(conditions: impl IntoIterator<Item = HavingExpr>) -> Self {
        Self(Node::And(conditions.into_iter().collect()))
    }

    /// Any of `conditions` (`OR`; an empty list is false).
    pub fn any(conditions: impl IntoIterator<Item = HavingExpr>) -> Self {
        Self(Node::Or(conditions.into_iter().collect()))
    }

    pub(super) fn render(
        &self,
        dialect: &dyn Dialect,
        sql: &mut String,
        binds: &mut Vec<SqlValue>,
        bind_index: &mut usize,
    ) {
        let (items, joiner, empty) = match &self.0 {
            Node::Cmp(expr, op, value) => {
                expr.render_call(dialect, sql, binds, bind_index);
                let _ = write!(sql, " {op} ");
                dialect.write_placeholder(sql, *bind_index);
                *bind_index += 1;
                binds.push(value.clone());
                return;
            }
            Node::And(items) => (items, " AND ", "1"),
            Node::Or(items) => (items, " OR ", "0"),
        };
        if items.is_empty() {
            sql.push_str(empty);
            return;
        }
        sql.push('(');
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                sql.push_str(joiner);
            }
            item.render(dialect, sql, binds, bind_index);
        }
        sql.push(')');
    }
}

macro_rules! having_cmp {
    ($($name:ident => $op:literal),* $(,)?) => {
        impl AggregateExpr {
            $(
                #[doc = concat!("`AGG(..) ", $op, " value` in a `HAVING`.")]
                pub fn $name<V: IntoSqlValue>(self, value: V) -> HavingExpr {
                    HavingExpr(Node::Cmp(self, $op, value.into_sql_value()))
                }
            )*
        }
    };
}

having_cmp!(eq => "=", ne => "!=", lt => "<", lte => "<=", gt => ">", gte => ">=");
