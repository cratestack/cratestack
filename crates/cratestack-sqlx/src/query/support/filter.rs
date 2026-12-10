//! Top-level filter expression pusher — dispatches each `FilterExpr`
//! variant to its renderer (subkinds defer to [`super::filter_subkinds`]).

use cratestack_sql::{FilterOp, FilterValue};

use cratestack_core::CratestackContext;

use crate::{FilterExpr, sqlx};

use super::filter_coalesce::push_coalesce_filter_query;
use super::filter_subkinds::{push_json_filter_query, push_vector_distance_filter_query};
use super::relation_scope::push_relation_filter_query;
use super::values::push_bind_value;

pub(crate) fn push_filter_query(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    filters: &[FilterExpr],
    ctx: &CratestackContext,
) {
    for (index, filter) in filters.iter().enumerate() {
        if index > 0 {
            query.push(" AND ");
        }
        push_filter_expr_query(query, filter, ctx);
    }
}

pub(crate) fn push_filter_expr_query(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    filter: &FilterExpr,
    ctx: &CratestackContext,
) {
    match filter {
        FilterExpr::Filter(filter) => match filter.op {
            FilterOp::Eq => push_binary_filter_query(query, filter.column, "=", &filter.value),
            FilterOp::Ne => push_binary_filter_query(query, filter.column, "!=", &filter.value),
            FilterOp::Lt => push_binary_filter_query(query, filter.column, "<", &filter.value),
            FilterOp::Lte => push_binary_filter_query(query, filter.column, "<=", &filter.value),
            FilterOp::Gt => push_binary_filter_query(query, filter.column, ">", &filter.value),
            FilterOp::Gte => push_binary_filter_query(query, filter.column, ">=", &filter.value),
            FilterOp::In => {
                query.push(filter.column).push(" IN (");
                let FilterValue::Many(values) = &filter.value else {
                    unreachable!();
                };
                for (value_index, value) in values.iter().enumerate() {
                    if value_index > 0 {
                        query.push(", ");
                    }
                    push_bind_value(query, value);
                }
                query.push(")");
            }
            FilterOp::Contains | FilterOp::StartsWith => {
                push_binary_filter_query(query, filter.column, "LIKE", &filter.value)
            }
            FilterOp::IsNull => {
                query.push(filter.column).push(" IS NULL");
            }
            FilterOp::IsNotNull => {
                query.push(filter.column).push(" IS NOT NULL");
            }
            FilterOp::IsNotDistinctFrom => push_binary_filter_query(
                query,
                filter.column,
                "IS NOT DISTINCT FROM",
                &filter.value,
            ),
            FilterOp::ArrayHas => {
                let FilterValue::Single(value) = &filter.value else {
                    unreachable!("FilterOp::ArrayHas requires FilterValue::Single");
                };
                push_bind_value(query, value);
                query.push(" = ANY(").push(filter.column).push(")");
            }
            FilterOp::AnyOf => {
                let FilterValue::Single(value) = &filter.value else {
                    unreachable!("FilterOp::AnyOf requires FilterValue::Single");
                };
                query.push(filter.column).push(" = ANY(");
                push_bind_value(query, value);
                query.push(")");
            }
            FilterOp::EqOrNull => {
                let FilterValue::Single(value) = &filter.value else {
                    unreachable!("FilterOp::EqOrNull requires FilterValue::Single");
                };
                query.push("(").push(filter.column).push(" IS NULL OR ");
                query.push(filter.column).push(" = ");
                push_bind_value(query, value);
                query.push(")");
            }
        },
        FilterExpr::All(filters) => push_grouped_filter_query(query, filters, " AND ", ctx),
        FilterExpr::Any(filters) => push_grouped_filter_query(query, filters, " OR ", ctx),
        FilterExpr::Not(filter) => {
            query.push("NOT (");
            push_filter_expr_query(query, filter, ctx);
            query.push(")");
        }
        FilterExpr::Relation(relation) => push_relation_filter_query(query, relation, ctx),
        FilterExpr::Coalesce(coalesce) => push_coalesce_filter_query(query, coalesce),
        FilterExpr::Json(filter) => push_json_filter_query(query, filter),
        #[cfg(feature = "postgis")]
        FilterExpr::Spatial(filter) => {
            super::filter_subkinds::push_spatial_filter_query(query, filter)
        }
        FilterExpr::VectorDistance(filter) => push_vector_distance_filter_query(query, filter),
    }
}

fn push_binary_filter_query(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    column: &str,
    operator: &str,
    value: &FilterValue,
) {
    query.push(column).push(" ").push(operator).push(" ");
    let FilterValue::Single(value) = value else {
        unreachable!();
    };
    push_bind_value(query, value);
}

fn push_grouped_filter_query(
    query: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    filters: &[FilterExpr],
    joiner: &str,
    ctx: &CratestackContext,
) {
    query.push("(");
    for (index, filter) in filters.iter().enumerate() {
        if index > 0 {
            query.push(joiner);
        }
        push_filter_expr_query(query, filter, ctx);
    }
    query.push(")");
}
