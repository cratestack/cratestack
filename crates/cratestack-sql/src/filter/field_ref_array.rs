//! Array filters: `any_of` (`col = ANY($1)`) and `has` (`$1 = ANY(col)`).
//! Postgres only.

use crate::{IntoSqlValue, SqlArrayElement};

use super::field_ref::FieldRef;
use super::filter::Filter;
use super::op::FilterOp;

impl<M, T> FieldRef<M, T> {
    /// `col = ANY($1)` with the whole list as one array bind (Postgres).
    /// Prefer it to [`Self::in_`] for a `uuid[]` / `bigint[]` list: the SQL
    /// text does not grow with the list.
    pub fn any_of<I, V>(self, values: I) -> Filter
    where
        I: IntoIterator<Item = V>,
        V: SqlArrayElement,
    {
        Filter::single(
            self.column,
            FilterOp::AnyOf,
            values.into_iter().collect::<Vec<V>>(),
        )
    }
}

/// Array columns (`String[]`, `Uuid[]`, ...), Postgres only.
impl<M, T> FieldRef<M, Vec<T>> {
    /// `$1 = ANY(col)`: the array contains `element`.
    pub fn has<V>(self, element: V) -> Filter
    where
        V: IntoSqlValue,
    {
        Filter::single(self.column, FilterOp::ArrayHas, element)
    }
}
