//! [`SqliteKey`] — the one trait every single-row embedded builder binds a
//! primary key through, so a scalar `@id` and a composite `@@id([...])`
//! travel the same code path. The rusqlite analogue of the Postgres
//! runtime's `PgKey`.

use cratestack_sql::{IntoSqlValue, SqlValue};

/// A primary-key value a builder can match a row against.
///
/// Any scalar with an [`IntoSqlValue`] impl is a key by the blanket impl
/// below. A model declaring `@@id([a, b])` gets a generated `<Model>Key`
/// struct (one named field per key column) that implements this by hand,
/// returning one value per key column in declaration order. The struct is
/// local to the consumer's crate, so it does not overlap the blanket impl.
pub trait SqliteKey {
    /// One bind value per key column, in the descriptor's
    /// `key_columns()` order.
    fn into_key_values(self) -> Vec<SqlValue>
    where
        Self: Sized;
}

impl<T: IntoSqlValue> SqliteKey for T {
    fn into_key_values(self) -> Vec<SqlValue> {
        vec![self.into_sql_value()]
    }
}
