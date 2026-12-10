//! `.order_by(..).limit(n)` on `update_many` / `delete_many`: a bounded
//! batch ("the oldest 500 nonces"). Postgres `UPDATE`/`DELETE` have no
//! `ORDER BY`/`LIMIT`, so the bound renders as
//! `WHERE pk IN (SELECT pk FROM t WHERE .. ORDER BY .. LIMIT n)`.
//!
//! The subselect takes no row locks: two concurrent bounded writers may
//! pick the same rows. Use `.claim()` when workers must not overlap.

use cratestack_core::{CratestackContext, CratestackError};
use cratestack_policy::ReadPolicy;

use crate::query::support::{push_action_policy_query, push_filter_query, push_order_and_paging};
use crate::{FilterExpr, ModelDescriptor, OrderClause, sqlx};

#[derive(Debug, Clone, Default)]
pub(crate) struct BulkBound {
    pub(crate) order_by: Vec<OrderClause>,
    pub(crate) limit: Option<i64>,
}

impl BulkBound {
    /// `Ok(None)` for an unbounded write, `Ok(Some(n))` for a bounded one.
    /// An ordering without a limit, or a limit below 1, is refused rather
    /// than silently ignored.
    pub(crate) fn validate(&self, op: &str) -> Result<Option<i64>, CratestackError> {
        match self.limit {
            Some(limit) if limit >= 1 => Ok(Some(limit)),
            Some(_) => Err(CratestackError::Validation(format!(
                "{op} .limit(n) requires n >= 1"
            ))),
            None if !self.order_by.is_empty() => Err(CratestackError::Validation(format!(
                "{op} .order_by(..) requires .limit(n); an ordering alone bounds nothing"
            ))),
            None => Ok(None),
        }
    }
}

/// Push ` WHERE ..` for a bulk write: soft-delete guard, the caller's
/// filters and the action policy, wrapped in the bounded subselect when
/// `limit` is set.
pub(crate) fn push_bulk_where<M, PK>(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    descriptor: &ModelDescriptor<M, PK>,
    filters: &[FilterExpr],
    policies: (&[ReadPolicy], &[ReadPolicy]),
    bound: &BulkBound,
    limit: Option<i64>,
    ctx: &CratestackContext,
) {
    let pk = descriptor.key_tuple_sql();
    let pk_list = descriptor.key_columns().join(", ");
    let table = descriptor.table_name;
    query.push(" WHERE ");
    if limit.is_some() {
        query.push(&pk).push(" IN (SELECT ").push(&pk_list);
        query.push(" FROM ").push(table).push(" WHERE ");
    }
    if let Some(col) = descriptor.soft_delete_column {
        query.push(col).push(" IS NULL AND ");
    }
    query.push("(");
    push_filter_query(query, filters, ctx);
    query.push(") AND ");
    push_action_policy_query(query, policies.0, policies.1, ctx);
    if limit.is_some() {
        push_order_and_paging(query, &bound.order_by, limit, None, ctx);
        query.push(")");
    }
}
