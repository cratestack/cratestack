//! Which columns an `UPDATE` cannot change without taking `FOR UPDATE`.

use super::ModelDescriptor;

impl<M, PK> ModelDescriptor<M, PK> {
    /// Record the model's `@unique` / `@@unique` columns. A separate step from
    /// [`ModelDescriptor::new`], like [`ModelDescriptor::with_subscribed`].
    pub const fn with_unique_columns(self, unique_columns: &'static [&'static str]) -> Self {
        Self {
            unique_columns,
            ..self
        }
    }

    /// Record the columns of an `@@id([a, b, ...])` key, in declaration
    /// order. `primary_key` stays the first of them.
    pub const fn with_composite_key(self, composite_key_columns: &'static [&'static str]) -> Self {
        Self {
            composite_key_columns,
            ..self
        }
    }

    /// Every primary-key column: the `@@id([...])` columns, or the one
    /// `@id` column. Same as [`ReadSource::key_columns`](super::ReadSource::key_columns),
    /// callable without the trait in scope.
    pub fn key_columns(&self) -> Vec<&'static str> {
        match self.composite_key_columns {
            [] => vec![self.primary_key],
            columns => columns.to_vec(),
        }
    }

    /// The key as one SQL expression: `id`, or `(a, b)`.
    pub fn key_tuple_sql(&self) -> String {
        match self.composite_key_columns {
            [] => self.primary_key.to_owned(),
            columns => format!("({})", columns.join(", ")),
        }
    }

    /// Whether changing `column` is a key update: the primary key or a unique
    /// column. Postgres then takes `FOR UPDATE` on the row, not `FOR NO KEY
    /// UPDATE`, because a foreign key may point at the old value.
    pub fn is_key_column(&self, column: &str) -> bool {
        column == self.primary_key
            || self.composite_key_columns.contains(&column)
            || self.unique_columns.contains(&column)
    }
}
