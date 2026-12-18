//! Array values: the bind of a list-valued model field (`String[]`,
//! `Uuid[]`, ...) and of an `= ANY($1)` filter (cratestack#1448, #1450).
//!
//! One variant per element type, because a Postgres array bind is typed by
//! its element (`text[]`, `uuid[]`, `bigint[]`). There is no `NULL` array:
//! a list field is `NOT NULL` and an empty list is `'{}'`, not `NULL`.
//! Postgres only; SQLite has no array type and the parser refuses a list
//! field on a `sqlite` datasource.

use cratestack_core::{BigInt, DateTime};

use super::into_sql::IntoSqlValue;
use super::sql_value::SqlValue;

#[derive(Debug, Clone, PartialEq)]
pub enum SqlArray {
    Bool(Vec<bool>),
    /// `Int[]`; `BIGINT[]` like a scalar `Int`.
    Int(Vec<i64>),
    /// `BigInt[]`; `BIGINT[]`.
    BigInt(Vec<i64>),
    Float(Vec<f64>),
    String(Vec<String>),
    Uuid(Vec<uuid::Uuid>),
    DateTime(Vec<DateTime>),
}

impl SqlArray {
    /// The elements as scalar values, for in-memory evaluation.
    pub fn elements(&self) -> Vec<SqlValue> {
        match self {
            Self::Bool(v) => v.iter().copied().map(SqlValue::Bool).collect(),
            Self::Int(v) => v.iter().copied().map(SqlValue::Int).collect(),
            Self::BigInt(v) => v.iter().copied().map(SqlValue::BigInt).collect(),
            Self::Float(v) => v.iter().copied().map(SqlValue::Float).collect(),
            Self::String(v) => v.iter().cloned().map(SqlValue::String).collect(),
            Self::Uuid(v) => v.iter().copied().map(SqlValue::Uuid).collect(),
            Self::DateTime(v) => v.iter().copied().map(SqlValue::DateTime).collect(),
        }
    }
}

/// An element type an array column or an `= ANY($1)` bind can carry.
pub trait SqlArrayElement: Sized {
    fn into_sql_array(values: Vec<Self>) -> SqlArray;
}

macro_rules! array_element {
    ($($t:ty => $variant:ident),* $(,)?) => {$(
        impl SqlArrayElement for $t {
            fn into_sql_array(values: Vec<Self>) -> SqlArray {
                SqlArray::$variant(values)
            }
        }
    )*};
}
array_element!(
    bool => Bool, i64 => Int, f64 => Float, String => String,
    uuid::Uuid => Uuid, DateTime => DateTime,
);

/// A 16- or 32-bit `Int` (`@db.SmallInt`, `@db.Integer`) filters through the
/// same `bigint[]` bind as an `i64`: `smallint = ANY($1::bigint[])` is valid.
macro_rules! widened_array_element {
    ($($t:ty),*) => {$(
        impl SqlArrayElement for $t {
            fn into_sql_array(values: Vec<Self>) -> SqlArray {
                SqlArray::Int(values.into_iter().map(i64::from).collect())
            }
        }
    )*};
}
widened_array_element!(i16, i32);

impl SqlArrayElement for BigInt {
    fn into_sql_array(values: Vec<Self>) -> SqlArray {
        SqlArray::BigInt(values.into_iter().map(BigInt::get).collect())
    }
}

impl<T: SqlArrayElement> IntoSqlValue for Vec<T> {
    fn into_sql_value(self) -> SqlValue {
        SqlValue::Array(T::into_sql_array(self))
    }
}
