//! Single-row UPDATE rendering. SET columns emitted in caller order; PK
//! bound last.

use std::fmt::Write;

use cratestack_sql::{Dialect, ModelDescriptor, SqlColumnValue, SqlValue};

use super::key_match::write_key_match;

pub fn render_update<M, PK>(
    dialect: &dyn Dialect,
    descriptor: &ModelDescriptor<M, PK>,
    set: &[SqlColumnValue],
    id: SqlValue,
) -> (String, Vec<SqlValue>) {
    render_update_by_key(dialect, descriptor, set, vec![id])
}

/// [`render_update`] for a key of one value per key column (`@@id([a, b])`).
pub fn render_update_by_key<M, PK>(
    dialect: &dyn Dialect,
    descriptor: &ModelDescriptor<M, PK>,
    set: &[SqlColumnValue],
    key: Vec<SqlValue>,
) -> (String, Vec<SqlValue>) {
    let mut sql = format!("UPDATE {} SET ", descriptor.table_name);
    let mut binds = Vec::with_capacity(set.len() + 1);
    let mut bind_index = 1usize;
    for (idx, value) in set.iter().enumerate() {
        if idx > 0 {
            sql.push_str(", ");
        }
        let _ = write!(&mut sql, "{} = ", value.column);
        dialect.write_placeholder(&mut sql, bind_index);
        bind_index += 1;
        binds.push(value.value.clone());
    }
    sql.push_str(" WHERE ");
    write_key_match(
        dialect,
        &mut sql,
        &descriptor.key_columns(),
        key.len(),
        bind_index,
    );
    binds.extend(key);
    sql.push_str(" RETURNING ");
    sql.push_str(&descriptor.select_projection());
    (sql, binds)
}
