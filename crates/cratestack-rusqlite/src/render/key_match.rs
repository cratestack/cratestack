//! `a = ?1 AND b = ?2`: the key predicate of every single-row statement.

use std::fmt::Write;

use cratestack_sql::Dialect;

/// Write `col = ?n` for a scalar key, or `a = ?n AND b = ?m` for a composite
/// one, with placeholders starting at `first`. Returns the next free index.
///
/// Panics when `columns` and `values` differ in length: a scalar key matched
/// against a composite descriptor means the model's generated key type was not
/// used, which the typed builders rule out.
pub(crate) fn write_key_match(
    dialect: &dyn Dialect,
    sql: &mut String,
    columns: &[&str],
    value_count: usize,
    first: usize,
) -> usize {
    assert_eq!(
        columns.len(),
        value_count,
        "a key of {value_count} value(s) was matched against {} key column(s); \
         use the model's generated key type",
        columns.len(),
    );
    for (offset, column) in columns.iter().enumerate() {
        if offset > 0 {
            sql.push_str(" AND ");
        }
        let _ = write!(sql, "{column} = ");
        dialect.write_placeholder(sql, first + offset);
    }
    first + columns.len()
}
