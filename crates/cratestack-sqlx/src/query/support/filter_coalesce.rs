//! The coalesce filter pusher, split from [`super::filter_subkinds`].

use cratestack_sql::{FilterOp, FilterValue};

use crate::sqlx;

use super::values::push_bind_value;

pub(super) fn push_coalesce_filter_query(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    filter: &cratestack_sql::CoalesceFilter,
) {
    query.push("COALESCE(");
    for (idx, column) in filter.columns.iter().enumerate() {
        if idx > 0 {
            query.push(", ");
        }
        query.push(*column);
    }
    query.push(")");
    match filter.op {
        FilterOp::Eq => push_coalesce_binary(query, "=", &filter.value),
        FilterOp::Ne => push_coalesce_binary(query, "!=", &filter.value),
        FilterOp::Lt => push_coalesce_binary(query, "<", &filter.value),
        FilterOp::Lte => push_coalesce_binary(query, "<=", &filter.value),
        FilterOp::Gt => push_coalesce_binary(query, ">", &filter.value),
        FilterOp::Gte => push_coalesce_binary(query, ">=", &filter.value),
        FilterOp::IsNull => {
            query.push(" IS NULL");
        }
        FilterOp::IsNotNull => {
            query.push(" IS NOT NULL");
        }
        // IN/LIKE against a coalesced tuple invites footguns; EqOrNull
        // has no LHS column to null-check. Fail loud at construction.
        FilterOp::In
        | FilterOp::Contains
        | FilterOp::StartsWith
        | FilterOp::EqOrNull
        | FilterOp::IsNotDistinctFrom
        | FilterOp::ArrayHas
        | FilterOp::AnyOf => {
            unreachable!(
                "CoalesceFilter built with unsupported op {:?}; only Eq/Ne/Lt/Lte/Gt/Gte/IsNull/IsNotNull are valid",
                filter.op,
            );
        }
    }
}

fn push_coalesce_binary(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    operator: &str,
    value: &FilterValue,
) {
    query.push(" ").push(operator).push(" ");
    let FilterValue::Single(value) = value else {
        unreachable!("coalesce comparison requires FilterValue::Single");
    };
    push_bind_value(query, value);
}
