//! `INSERT ... ON CONFLICT DO NOTHING RETURNING` and the read-back
//! `SELECT` for `.insert_if_absent(..)` (cratestack#1376).

use cratestack_sql::{ConflictTarget, Dialect, ModelDescriptor, SqlColumnValue, SqlValue};

/// Render `INSERT ... ON CONFLICT (<target>) DO NOTHING RETURNING ...`.
/// A conflict returns no row.
pub fn render_insert_if_absent<M, PK>(
    dialect: &dyn Dialect,
    descriptor: &ModelDescriptor<M, PK>,
    values: &[SqlColumnValue],
    conflict_target: ConflictTarget,
) -> (String, Vec<SqlValue>) {
    let columns = values
        .iter()
        .map(|value| value.column)
        .collect::<Vec<_>>()
        .join(", ");
    let mut sql = format!("INSERT INTO {} ({columns}) VALUES (", descriptor.table_name);
    let mut binds = Vec::with_capacity(values.len());
    for (idx, value) in values.iter().enumerate() {
        if idx > 0 {
            sql.push_str(", ");
        }
        dialect.write_placeholder(&mut sql, idx + 1);
        binds.push(value.value.clone());
    }
    sql.push_str(") ON CONFLICT (");
    match conflict_target.as_columns() {
        None => sql.push_str(descriptor.primary_key),
        Some(cols) => sql.push_str(&cols.join(", ")),
    }
    sql.push(')');
    if let Some(predicate) = conflict_target.predicate() {
        sql.push_str(" WHERE ");
        sql.push_str(predicate);
    }
    sql.push_str(" DO NOTHING RETURNING ");
    sql.push_str(&descriptor.select_projection());
    (sql, binds)
}

/// Render the plain `SELECT` that reads the row at the conflict target
/// back, hiding a soft-deleted row. `predicate` is the target's
/// partial-index predicate, when it has one.
pub fn render_insert_if_absent_read_back<M, PK>(
    dialect: &dyn Dialect,
    descriptor: &ModelDescriptor<M, PK>,
    conflict: &[(&'static str, SqlValue)],
    predicate: Option<&'static str>,
) -> (String, Vec<SqlValue>) {
    let mut sql = format!(
        "SELECT {} FROM {} WHERE ",
        descriptor.select_projection(),
        descriptor.table_name,
    );
    let mut binds = Vec::with_capacity(conflict.len());
    for (idx, (column, value)) in conflict.iter().enumerate() {
        if idx > 0 {
            sql.push_str(" AND ");
        }
        sql.push_str(column);
        sql.push_str(" = ");
        dialect.write_placeholder(&mut sql, idx + 1);
        binds.push(value.clone());
    }
    if let Some(predicate) = predicate {
        sql.push_str(" AND (");
        sql.push_str(predicate);
        sql.push(')');
    }
    if let Some(col) = descriptor.soft_delete_column {
        sql.push_str(" AND ");
        sql.push_str(col);
        sql.push_str(" IS NULL");
    }
    sql.push_str(" LIMIT 1");
    (sql, binds)
}
