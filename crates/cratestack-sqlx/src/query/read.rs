//! Read primitives — `find_many`, `find_unique`, aggregates, and
//! their projected (`.select(...)`) variants. Every read flows through
//! [`crate::query::support::push_scoped_conditions`] so soft-delete +
//! read policy apply uniformly.

mod aggregate;
mod aggregate_column;
mod aggregate_count;
mod aggregate_expr;
mod aggregate_group;
mod aggregate_having;
mod find_many;
mod find_many_order;
mod find_many_preview;
mod find_many_with;
mod find_unique;
mod projected_find_many;
mod projected_find_unique;
mod row_lock;
mod row_match;
mod shaped_entry;
mod shaped_find_many;
mod shaped_run;
mod side_load;
mod wide_int;

pub use aggregate::Aggregate;
pub use aggregate_column::AggregateColumn;
pub use aggregate_count::AggregateCount;
pub use aggregate_expr::AggregateExpr;
pub use aggregate_group::GroupedAggregate;
pub use aggregate_having::HavingExpr;
pub use find_many::FindMany;
pub use find_many_with::FindManyWith;
pub use find_unique::FindUnique;
pub use projected_find_many::ProjectedFindMany;
pub use projected_find_unique::ProjectedFindUnique;
pub use row_lock::Lock;
pub(crate) use row_lock::RowLock;
pub use shaped_find_many::ShapedFindMany;

pub use wide_int::WideInt;

/// Free functions that build [`AggregateExpr`]s for `.select([..])`.
pub mod agg {
    pub use super::aggregate_expr::{avg, count, count_all, max, min, sum};
}
