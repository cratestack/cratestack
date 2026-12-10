//! `HAVING` conditions over the same [`AggregateExpr`]s a grouped
//! aggregate selects: `agg::count_all().gt(5)`. The compared value is
//! always a bind parameter.

use cratestack_core::CratestackContext;
use cratestack_sql::{IntoSqlValue, SqlValue};

use super::aggregate_expr::AggregateExpr;
use crate::query::support::push_bind_value;
use crate::sqlx;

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
    /// All of `conditions` (`AND`).
    pub fn all(conditions: impl IntoIterator<Item = HavingExpr>) -> Self {
        Self(Node::And(conditions.into_iter().collect()))
    }

    /// Any of `conditions` (`OR`).
    pub fn any(conditions: impl IntoIterator<Item = HavingExpr>) -> Self {
        Self(Node::Or(conditions.into_iter().collect()))
    }

    fn push(&self, query: &mut sqlx::QueryBuilder<sqlx::Postgres>, ctx: &CratestackContext) {
        match &self.0 {
            Node::Cmp(expr, op, value) => {
                expr.push_call(query, ctx);
                query.push(" ").push(*op).push(" ");
                push_bind_value(query, value);
            }
            Node::And(items) | Node::Or(items) if items.is_empty() => {
                // An empty AND is true, an empty OR is false.
                query.push(if matches!(self.0, Node::And(_)) {
                    "TRUE"
                } else {
                    "FALSE"
                });
            }
            Node::And(items) | Node::Or(items) => {
                let joiner = if matches!(self.0, Node::And(_)) {
                    " AND "
                } else {
                    " OR "
                };
                query.push("(");
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        query.push(joiner);
                    }
                    item.push(query, ctx);
                }
                query.push(")");
            }
        }
    }
}

pub(super) fn push_having(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    conditions: &[HavingExpr],
    ctx: &CratestackContext,
) {
    for (index, condition) in conditions.iter().enumerate() {
        query.push(if index == 0 { " HAVING " } else { " AND " });
        condition.push(query, ctx);
    }
}

impl AggregateExpr {
    fn cmp<V: IntoSqlValue>(self, op: &'static str, value: V) -> HavingExpr {
        HavingExpr(Node::Cmp(self, op, value.into_sql_value()))
    }

    /// `AGG(..) = value` in a `HAVING`.
    pub fn eq<V: IntoSqlValue>(self, value: V) -> HavingExpr {
        self.cmp("=", value)
    }

    /// `AGG(..) != value` in a `HAVING`.
    pub fn ne<V: IntoSqlValue>(self, value: V) -> HavingExpr {
        self.cmp("!=", value)
    }

    /// `AGG(..) < value` in a `HAVING`.
    pub fn lt<V: IntoSqlValue>(self, value: V) -> HavingExpr {
        self.cmp("<", value)
    }

    /// `AGG(..) <= value` in a `HAVING`.
    pub fn lte<V: IntoSqlValue>(self, value: V) -> HavingExpr {
        self.cmp("<=", value)
    }

    /// `AGG(..) > value` in a `HAVING`.
    pub fn gt<V: IntoSqlValue>(self, value: V) -> HavingExpr {
        self.cmp(">", value)
    }

    /// `AGG(..) >= value` in a `HAVING`.
    pub fn gte<V: IntoSqlValue>(self, value: V) -> HavingExpr {
        self.cmp(">=", value)
    }
}
