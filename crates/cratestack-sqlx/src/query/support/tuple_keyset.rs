//! The row-value keyset bound `(a, b) > ($1, $2)` (cratestack#1447).
//!
//! One comparison on the whole tuple, so Postgres can walk a composite
//! index from the cursor instead of evaluating the expanded
//! `a > x OR (a = x AND b > y)` form. Row-value comparison orders every
//! column the same way and treats `NULL` as unknown, so the builder only
//! accepts non-null values and the caller picks one direction.

use cratestack_core::CratestackError;
use cratestack_sql::{SortDirection, SqlValue};

use crate::sqlx;

use super::values::push_bind_value;

#[derive(Debug, Clone)]
pub(crate) struct TupleKeyset {
    pub(crate) columns: Vec<&'static str>,
    pub(crate) values: Vec<SqlValue>,
    pub(crate) direction: SortDirection,
}

impl TupleKeyset {
    pub(crate) fn validate(&self) -> Result<(), CratestackError> {
        if self.columns.is_empty() || self.columns.len() != self.values.len() {
            return Err(CratestackError::Validation(
                "a tuple keyset needs one value per column, and at least one column".to_owned(),
            ));
        }
        if self.values.iter().any(is_null) {
            return Err(CratestackError::Validation(
                "a tuple keyset cannot hold a NULL value: row comparison treats NULL as \
                 unknown, so page on non-null columns"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    pub(crate) fn push_condition(&self, query: &mut sqlx::QueryBuilder<sqlx::Postgres>) {
        let op = match self.direction {
            SortDirection::Asc => ">",
            SortDirection::Desc => "<",
        };
        query
            .push("(")
            .push(self.columns.join(", "))
            .push(") ")
            .push(op)
            .push(" (");
        for (index, value) in self.values.iter().enumerate() {
            if index > 0 {
                query.push(", ");
            }
            push_bind_value(query, value);
        }
        query.push(")");
    }
}

fn is_null(value: &SqlValue) -> bool {
    matches!(
        value,
        SqlValue::NullBool
            | SqlValue::NullInt
            | SqlValue::NullBigInt
            | SqlValue::NullFloat
            | SqlValue::NullString
            | SqlValue::NullBytes
            | SqlValue::NullUuid
            | SqlValue::NullDateTime
            | SqlValue::NullJson
            | SqlValue::NullDecimal
            | SqlValue::NullVector
    )
}
