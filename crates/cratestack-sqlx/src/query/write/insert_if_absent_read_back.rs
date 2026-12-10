//! The plain `SELECT` read-back of `insert_if_absent` (cratestack#1376).
//! No `FOR UPDATE`, so no UPDATE privilege is needed.

use cratestack_core::{CratestackContext, CratestackError};

use crate::query::support::{push_action_policy_query, push_bind_value};
use crate::{ModelDescriptor, SqlValue, cratestack_error_from_sqlx, sqlx};

/// Read the row at the conflict target, subject to the model's detail
/// read policy and soft-delete column, exactly like a `find_unique`.
/// `predicate` is the same partial-index predicate the `ON CONFLICT`
/// clause targeted, so a row outside the index is never reported.
/// A row the caller may not read comes back as `None`, the same as a
/// missing row, so the read-back reveals nothing a read would not.
pub(super) async fn read_back_existing<M, PK>(
    conn: &mut sqlx::PgConnection,
    descriptor: &'static ModelDescriptor<M, PK>,
    conflict: &[(&'static str, SqlValue)],
    predicate: Option<&'static str>,
    ctx: &CratestackContext,
) -> Result<Option<M>, CratestackError>
where
    for<'r> M: Send + Unpin + sqlx::FromRow<'r, sqlx::postgres::PgRow>,
{
    let mut query = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT ");
    query.push(descriptor.select_projection());
    query.push(" FROM ").push(descriptor.table_name);
    query.push(" WHERE ");
    for (idx, (column, value)) in conflict.iter().enumerate() {
        if idx > 0 {
            query.push(" AND ");
        }
        query.push(*column).push(" = ");
        push_bind_value(&mut query, value);
    }
    if let Some(predicate) = predicate {
        query.push(" AND (").push(predicate).push(")");
    }
    if let Some(col) = descriptor.soft_delete_column {
        query.push(" AND ").push(col).push(" IS NULL");
    }
    query.push(" AND ");
    push_action_policy_query(
        &mut query,
        descriptor.detail_allow_policies,
        descriptor.detail_deny_policies,
        ctx,
    );
    query.push(" LIMIT 1");

    query
        .build_query_as::<M>()
        .fetch_optional(conn)
        .await
        .map_err(cratestack_error_from_sqlx)
}
