//! [`PgKey`] — the one trait every single-row Postgres builder binds a
//! primary key through, so a scalar `@id` and a composite `@@id([...])`
//! travel the same code path.

use crate::sqlx;

/// A primary-key value a builder can match a row against.
///
/// Any scalar the driver can encode is a key by the blanket impl below.
/// A model declaring `@@id([a, b])` gets a generated `<Model>Key` struct
/// (one named field per key column, so a missing or extra field is a
/// compile error) that implements this by hand: a struct local to the
/// consumer's crate does not overlap the blanket impl, whereas a tuple
/// would (the driver already encodes tuples, as anonymous records, which
/// Postgres refuses as a parameter).
pub trait PgKey: Send + 'static {
    /// Push `col = $n` for a scalar key, or `a = $n AND b = $m` for a
    /// composite one. `columns` is the descriptor's
    /// [`key_columns`](cratestack_sql::ReadSource::key_columns), in
    /// declaration order; the caller supplies the surrounding `WHERE`.
    fn push_match(self, query: &mut sqlx::QueryBuilder<sqlx::Postgres>, columns: &[&str])
    where
        Self: Sized;
}

impl<T> PgKey for T
where
    T: Send + 'static + sqlx::Type<sqlx::Postgres> + for<'q> sqlx::Encode<'q, sqlx::Postgres>,
{
    fn push_match(self, query: &mut sqlx::QueryBuilder<sqlx::Postgres>, columns: &[&str]) {
        // A scalar key has exactly one column; a composite model's key
        // type is its generated struct, never a bare scalar.
        let [column] = columns else {
            panic!(
                "a scalar key was matched against {} key columns; use the model's generated key type",
                columns.len()
            );
        };
        query.push(*column).push(" = ");
        query.push_bind(self);
    }
}

/// `a = $1 AND b = $2` with placeholders starting at `$first`, for the
/// `preview_sql` helpers.
pub(crate) fn preview_match(columns: &[&str], first: usize) -> String {
    columns
        .iter()
        .enumerate()
        .map(|(offset, column)| format!("{column} = ${}", first + offset))
        .collect::<Vec<_>>()
        .join(" AND ")
}
