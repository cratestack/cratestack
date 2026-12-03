//! SQLite driver impls for [`DateTime`], behind the `rusqlite` feature.
//!
//! A `DateTime` is stored as RFC 3339 TEXT with exactly 6 fraction digits and
//! `Z` ([`DateTime::to_rfc3339_micros`]), the text the embedded backend has
//! always written, so its lexical order is its time order. Reading takes any
//! RFC 3339 text with an offset; a stored integer, REAL or BLOB is refused.

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};

use super::DateTime;

impl ToSql for DateTime {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.to_rfc3339_micros()))
    }
}

impl FromSql for DateTime {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        DateTime::parse_rfc3339(value.as_str()?)
            .map_err(|error| FromSqlError::Other(Box::new(error)))
    }
}
