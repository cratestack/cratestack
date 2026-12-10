//! `ArrayHas` and `AnyOf` decided in memory, as SQL's `= ANY` would.

use std::cmp::Ordering;

use super::{any, order};
use crate::SqlValue;

/// `$1 = ANY(col)`: the stored array holds the element.
pub(super) fn has(left: &SqlValue, element: Option<&SqlValue>) -> Option<bool> {
    let (SqlValue::Array(array), Some(element)) = (left, element) else {
        return None;
    };
    any(array
        .elements()
        .iter()
        .map(|candidate| order(candidate, element).map(Ordering::is_eq)))
}

/// `col = ANY($1)`: the column is one of the bound elements.
pub(super) fn any_of(left: &SqlValue, bound: Option<&SqlValue>) -> Option<bool> {
    let Some(SqlValue::Array(array)) = bound else {
        return None;
    };
    any(array
        .elements()
        .iter()
        .map(|candidate| order(left, candidate).map(Ordering::is_eq)))
}
