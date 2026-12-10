//! Single-row DELETE rendering. Soft-delete-aware: becomes an
//! UPDATE-of-`deleted_at` when the descriptor declares one.

use cratestack_sql::{Dialect, ModelDescriptor, SqlValue};

use super::key_match::write_key_match;

pub fn render_delete<M, PK>(
    dialect: &dyn Dialect,
    descriptor: &ModelDescriptor<M, PK>,
    id: SqlValue,
    now: cratestack_core::DateTime,
) -> (String, Vec<SqlValue>) {
    render_delete_by_key(dialect, descriptor, vec![id], now)
}

/// [`render_delete`] for a key of one value per key column (`@@id([a, b])`).
pub fn render_delete_by_key<M, PK>(
    dialect: &dyn Dialect,
    descriptor: &ModelDescriptor<M, PK>,
    key: Vec<SqlValue>,
    now: cratestack_core::DateTime,
) -> (String, Vec<SqlValue>) {
    let columns = descriptor.key_columns();
    let mut binds = Vec::with_capacity(key.len() + 1);
    let mut sql;
    if let Some(deleted_at) = descriptor.soft_delete_column {
        sql = format!("UPDATE {} SET {deleted_at} = ", descriptor.table_name);
        dialect.write_placeholder(&mut sql, 1);
        sql.push_str(" WHERE ");
        write_key_match(dialect, &mut sql, &columns, key.len(), 2);
        binds.push(SqlValue::DateTime(now));
    } else {
        sql = format!("DELETE FROM {} WHERE ", descriptor.table_name);
        write_key_match(dialect, &mut sql, &columns, key.len(), 1);
    }
    binds.extend(key);
    sql.push_str(" RETURNING ");
    sql.push_str(&descriptor.select_projection());
    (sql, binds)
}
