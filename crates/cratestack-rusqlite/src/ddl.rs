//! Schema bootstrap for on-device SQLite.
//!
//! Server-side migrations don't apply to mobile — there's no DBA, no
//! downtime, and the app may be installing fresh on a million devices at
//! once. Instead the runtime ensures the table shape exists on app start.
//!
//! [`create_table_sql`] emits a `CREATE TABLE IF NOT EXISTS` statement that
//! matches the columns the macro projects in the descriptor.
//!
//! **Why every column is declared `BLOB`:** SQLite's TEXT affinity converts
//! INTEGER bindings to text-form on write (so `Bool(true)` binds as
//! `INTEGER(1)` but ends up stored as `"1"`, breaking the integer decoder
//! on read). NUMERIC affinity goes the other way and converts numeric-
//! looking TEXT to REAL (the Decimal-precision bug). BLOB affinity is the
//! only one that preserves the storage class of every value we bind — the
//! [`value.rs`](crate::value) module commits to canonical storage classes
//! per `SqlValue` variant, and BLOB respects them. The cost is that integer
//! primary keys don't alias to rowid for auto-increment; production
//! schemas typically use UUID PKs anyway.
//!
//! A column with a literal `@default`, `now()` or `uuid()` gets the
//! matching `DEFAULT` clause, for rows inserted with raw SQL
//! (cratestack#1234); cratestack's own creates bind those values
//! themselves, so tables an older version created work unchanged.
//!
//! What this *does not* do: composite indexes, foreign keys, named
//! constraints. Those are app-specific and the runtime exposes
//! [`RusqliteRuntime::with_connection`] so the app can run any
//! additional DDL it needs.

mod defaults;

use std::fmt::Write;

use cratestack_sql::ModelDescriptor;

/// Build the `CREATE TABLE IF NOT EXISTS` statement for a descriptor.
///
/// Column types are not inferred: every column is declared `BLOB`, which
/// gives SQLite's catch-all (`NONE`) affinity, so each value is stored as
/// bound (UUID, DateTime, Decimal and JSON all bind as TEXT) with no
/// coercion.
/// The primary key is marked `PRIMARY KEY` inline; an `@@id([a, b])` key is a
/// table-level `PRIMARY KEY (a, b)` constraint.
pub fn create_table_sql<M, PK>(descriptor: &ModelDescriptor<M, PK>) -> String {
    let mut sql = format!("CREATE TABLE IF NOT EXISTS {} (\n", descriptor.table_name);
    for (idx, column) in descriptor.columns.iter().enumerate() {
        if idx > 0 {
            sql.push_str(",\n");
        }
        let _ = write!(&mut sql, "    {} BLOB", column.sql_name);
        if descriptor.composite_key_columns.is_empty() && column.sql_name == descriptor.primary_key
        {
            sql.push_str(" PRIMARY KEY");
        }
        if let Some(default) = defaults::column_default(descriptor, column.sql_name) {
            let _ = write!(&mut sql, " DEFAULT {default}");
        }
    }
    if let Some(deleted_at) = descriptor.soft_delete_column
        && !descriptor.columns.iter().any(|c| c.sql_name == deleted_at)
    {
        sql.push_str(",\n    ");
        sql.push_str(deleted_at);
        sql.push_str(" BLOB");
    }
    if !descriptor.composite_key_columns.is_empty() {
        let _ = write!(
            &mut sql,
            ",\n    PRIMARY KEY ({})",
            descriptor.composite_key_columns.join(", ")
        );
    }
    sql.push_str("\n)");
    sql
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratestack_sql::ModelColumn;

    fn descriptor() -> ModelDescriptor<(), i64> {
        const COLUMNS: &[ModelColumn] = &[
            ModelColumn {
                rust_name: "id",
                sql_name: "id",
            },
            ModelColumn {
                rust_name: "title",
                sql_name: "title",
            },
        ];
        ModelDescriptor::new(
            "Post",
            "posts",
            COLUMNS,
            "id",
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            &[],
            None,
            false,
            &[],
            &[],
            None,
            None,
            &[],
        )
    }

    #[test]
    fn create_table_marks_primary_key_inline() {
        let sql = create_table_sql(&descriptor());
        assert!(sql.contains("id BLOB PRIMARY KEY"), "got: {sql}");
        assert!(sql.contains("title BLOB"), "got: {sql}");
    }

    #[test]
    fn soft_delete_column_is_added_when_not_in_columns() {
        let mut d = descriptor();
        d.soft_delete_column = Some("deleted_at");
        let sql = create_table_sql(&d);
        assert!(sql.contains("deleted_at BLOB"), "got: {sql}");
    }
}
