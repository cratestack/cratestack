//! Exact wide integer for `SUM(bigint)` beyond `i64`.

use crate::sqlx::{self, Postgres};

/// An `i128` decoded from a `::text` aggregate (see
/// [`AggregateExpr::as_text`](super::AggregateExpr::as_text)), so a sum
/// of `bigint`s above `i64::MAX` stays exact with no `NUMERIC` crate.
/// Use `Option<WideInt>` for sums, which are NULL over no rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct WideInt(pub i128);

impl sqlx::Type<Postgres> for WideInt {
    fn type_info() -> <Postgres as sqlx::Database>::TypeInfo {
        <String as sqlx::Type<Postgres>>::type_info()
    }

    fn compatible(ty: &<Postgres as sqlx::Database>::TypeInfo) -> bool {
        <String as sqlx::Type<Postgres>>::compatible(ty)
    }
}

impl<'r> sqlx::Decode<'r, Postgres> for WideInt {
    fn decode(
        value: <Postgres as sqlx::Database>::ValueRef<'r>,
    ) -> Result<Self, sqlx::error::BoxDynError> {
        let text = <String as sqlx::Decode<'r, Postgres>>::decode(value)?;
        Ok(Self(text.parse::<i128>()?))
    }
}
