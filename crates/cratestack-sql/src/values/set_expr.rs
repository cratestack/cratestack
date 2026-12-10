//! Value expressions for `UPDATE ... SET col = <expr>`: the right-hand
//! side of a set that reads the row's own columns (`attempts + 1`,
//! `greatest(a, $1)`, `array_append(sent_to, $1)`), where `.set(input)`
//! can only carry plain values. Rendered by the backend; every literal is
//! a bind, never interpolated.

use crate::{FieldRef, IntoSqlValue, SqlValue};

#[derive(Debug, Clone, PartialEq)]
pub enum ValueExpr {
    /// A column of the row being updated, as it was before the update.
    Column(&'static str),
    /// A bound value.
    Bind(SqlValue),
    Add(Box<ValueExpr>, Box<ValueExpr>),
    Sub(Box<ValueExpr>, Box<ValueExpr>),
    /// `GREATEST(..)`; Postgres ignores nulls, so a null column loses.
    Greatest(Vec<ValueExpr>),
    /// `LEAST(..)`; Postgres ignores nulls, so a null column loses.
    Least(Vec<ValueExpr>),
    Coalesce(Vec<ValueExpr>),
    /// `array_append(array, element)`. Postgres only.
    ArrayAppend(Box<ValueExpr>, Box<ValueExpr>),
    /// `array_cat(array, other)`: `other` is an array too (a bound `Vec`),
    /// appended in one step. Postgres only.
    ArrayCat(Box<ValueExpr>, Box<ValueExpr>),
}

/// One `column = expression` entry of a `set_expr` update.
#[derive(Debug, Clone, PartialEq)]
pub struct SetExpr {
    pub column: &'static str,
    pub expr: ValueExpr,
}

impl ValueExpr {
    pub fn column<M, T>(field: FieldRef<M, T>) -> Self {
        Self::Column(field.column_name())
    }

    pub fn bind(value: impl IntoSqlValue) -> Self {
        Self::Bind(value.into_sql_value())
    }

    pub fn greatest(parts: impl IntoIterator<Item = ValueExpr>) -> Self {
        Self::Greatest(parts.into_iter().collect())
    }

    pub fn least(parts: impl IntoIterator<Item = ValueExpr>) -> Self {
        Self::Least(parts.into_iter().collect())
    }

    pub fn coalesce(parts: impl IntoIterator<Item = ValueExpr>) -> Self {
        Self::Coalesce(parts.into_iter().collect())
    }

    pub fn array_append(array: impl Into<ValueExpr>, element: impl Into<ValueExpr>) -> Self {
        Self::ArrayAppend(Box::new(array.into()), Box::new(element.into()))
    }

    /// `array_cat(array, other)`; bind `other` with a `Vec`, for example
    /// `ValueExpr::bind(vec!["a".to_owned()])`.
    pub fn array_cat(array: impl Into<ValueExpr>, other: impl Into<ValueExpr>) -> Self {
        Self::ArrayCat(Box::new(array.into()), Box::new(other.into()))
    }
}

impl<M, T> From<FieldRef<M, T>> for ValueExpr {
    fn from(field: FieldRef<M, T>) -> Self {
        Self::column(field)
    }
}

impl From<SqlValue> for ValueExpr {
    fn from(value: SqlValue) -> Self {
        Self::Bind(value)
    }
}

macro_rules! bind_from {
    ($($t:ty),*) => {$(
        impl From<$t> for ValueExpr {
            fn from(value: $t) -> Self {
                Self::bind(value)
            }
        }
    )*};
}
bind_from!(
    bool,
    i64,
    f64,
    String,
    &str,
    uuid::Uuid,
    cratestack_core::DateTime
);

impl<R: Into<ValueExpr>> std::ops::Add<R> for ValueExpr {
    type Output = ValueExpr;

    fn add(self, rhs: R) -> ValueExpr {
        ValueExpr::Add(Box::new(self), Box::new(rhs.into()))
    }
}

impl<R: Into<ValueExpr>> std::ops::Sub<R> for ValueExpr {
    type Output = ValueExpr;

    fn sub(self, rhs: R) -> ValueExpr {
        ValueExpr::Sub(Box::new(self), Box::new(rhs.into()))
    }
}

/// `notification::attempts + 1` as a set expression.
impl<M, T, R: Into<ValueExpr>> std::ops::Add<R> for FieldRef<M, T> {
    type Output = ValueExpr;

    fn add(self, rhs: R) -> ValueExpr {
        ValueExpr::column(self) + rhs
    }
}

impl<M, T, R: Into<ValueExpr>> std::ops::Sub<R> for FieldRef<M, T> {
    type Output = ValueExpr;

    fn sub(self, rhs: R) -> ValueExpr {
        ValueExpr::column(self) - rhs
    }
}
