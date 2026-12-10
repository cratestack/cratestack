//! `FindMany` exits into [`ShapedFindMany`] (cratestack#1447).

use cratestack_sql::{IntoColumnName, SqlValue};

use crate::SortDirection;

use super::{FindMany, ShapedFindMany};

impl<'a, M: 'static, PK: 'static> FindMany<'a, M, PK> {
    /// Switch to the shaped builder (`DISTINCT ON`, `latest_per`,
    /// `after_tuple`). A row lock set before this is refused at run time:
    /// the shaped reads do not lock.
    pub fn shaped(self) -> ShapedFindMany<'a, M, PK> {
        ShapedFindMany {
            runtime: self.runtime,
            descriptor: self.descriptor,
            filters: self.filters,
            order_by: self.order_by,
            limit: self.limit,
            offset: self.offset,
            distinct: Vec::new(),
            latest_filters: Vec::new(),
            tuple: None,
            locked: self.lock.is_set(),
        }
    }

    /// See [`ShapedFindMany::distinct_on`].
    pub fn distinct_on<C: IntoColumnName>(
        self,
        columns: impl IntoIterator<Item = C>,
    ) -> ShapedFindMany<'a, M, PK> {
        self.shaped().distinct_on(columns)
    }

    /// See [`ShapedFindMany::latest_per`].
    pub fn latest_per(
        self,
        partition: impl IntoColumnName,
        by: impl IntoColumnName,
    ) -> ShapedFindMany<'a, M, PK> {
        self.shaped().latest_per(partition, by)
    }

    /// See [`ShapedFindMany::after_tuple`].
    pub fn after_tuple<C: IntoColumnName>(
        self,
        columns: impl IntoIterator<Item = C>,
        values: impl IntoIterator<Item = SqlValue>,
        direction: SortDirection,
    ) -> ShapedFindMany<'a, M, PK> {
        self.shaped().after_tuple(columns, values, direction)
    }
}
