//! Caller filters on the read builders that take a row match:
//! `find_unique` (an extra `AND` next to the primary key) and `find_many`
//! (cratestack#1450). Same method the bulk write builders carry. The read
//! policy still applies: these filters are `AND`ed with it, never instead.

use cratestack_sql::SqlColumnValue;

use crate::{Filter, FilterExpr, FindMany, FindUnique};

impl<'a, M: 'static, PK: 'static> FindUnique<'a, M, PK> {
    /// Also require this filter; a row that has the id but fails it reads
    /// as `None`.
    pub fn where_(mut self, filter: Filter) -> Self {
        self.filters.push(FilterExpr::from(filter));
        self
    }

    /// [`Self::where_`] for a composed [`FilterExpr`].
    pub fn where_expr(mut self, filter: FilterExpr) -> Self {
        self.filters.push(filter);
        self
    }

    /// Whole-row, null-safe match (`IS NOT DISTINCT FROM` per column), so a
    /// null in the values matches a null column; see
    /// [`FilterExpr::row_not_distinct_from`]. Reads as `None` when the row
    /// differs, which is how a caller asks "is the row exactly this?".
    pub fn where_row_not_distinct_from(
        mut self,
        values: impl IntoIterator<Item = SqlColumnValue>,
    ) -> Self {
        self.filters.push(FilterExpr::row_not_distinct_from(values));
        self
    }
}

impl<'a, M: 'static, PK: 'static> FindMany<'a, M, PK> {
    /// Whole-row, null-safe match (`IS NOT DISTINCT FROM` per column); see
    /// [`FilterExpr::row_not_distinct_from`].
    pub fn where_row_not_distinct_from(
        mut self,
        values: impl IntoIterator<Item = SqlColumnValue>,
    ) -> Self {
        self.filters.push(FilterExpr::row_not_distinct_from(values));
        self
    }
}
