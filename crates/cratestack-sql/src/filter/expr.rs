pub use cratestack_policy::RelationQuantifier;

use super::coalesce::CoalesceFilter;
use super::filter::Filter;
use super::json::JsonFilter;
use super::op::FilterOp;
#[cfg(feature = "postgis")]
use super::spatial::SpatialFilter;
use super::vector::VectorDistanceFilter;

#[derive(Debug, Clone, PartialEq)]
pub struct RelationFilter {
    pub quantifier: RelationQuantifier,
    pub parent_table: &'static str,
    pub parent_column: &'static str,
    pub related_table: &'static str,
    pub related_column: &'static str,
    pub filter: Box<FilterExpr>,
    /// The related model's read scope, applied inside the subquery.
    /// Required, never defaulted: see [`crate::RelatedReadScope`].
    pub scope: crate::RelatedReadScope,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FilterExpr {
    Filter(Filter),
    All(Vec<FilterExpr>),
    Any(Vec<FilterExpr>),
    Not(Box<FilterExpr>),
    Relation(RelationFilter),
    /// `COALESCE(col_a, col_b, ...) op value` — built via
    /// [`super::coalesce::coalesce`].
    Coalesce(CoalesceFilter),
    /// JSON / JSONB column predicates — see [`JsonFilter`]. Built via
    /// `FieldRef::json_has_key(...)` and
    /// `FieldRef::json_get_text(...).<cmp>(...)`.
    Json(JsonFilter),
    /// PostGIS spatial predicates — see [`SpatialFilter`]. Built via
    /// `FieldRef::covers_geography(...)` /
    /// `FieldRef::dwithin_geography(...)`. PG-only; the embedded
    /// rusqlite backend doesn't ship SpatiaLite by default, so its
    /// renderer fails loud at codegen time.
    #[cfg(feature = "postgis")]
    #[cfg(feature = "postgis")]
    Spatial(SpatialFilter),
    /// `Vector(n)` distance-to-a-query-vector threshold predicates (see
    /// `docs/design/extensions.md` §6/§7, cratestack#163) — see
    /// [`VectorDistanceFilter`]. Built via
    /// `FieldRef::distance_to(...).lt(...)`/`.lte(...)`/etc. PG-only
    /// (pgvector); the embedded rusqlite backend fails loud at render
    /// time, mirroring [`Self::Spatial`].
    VectorDistance(VectorDistanceFilter),
}

impl From<Filter> for FilterExpr {
    fn from(value: Filter) -> Self {
        Self::Filter(value)
    }
}

impl RelationFilter {
    pub fn new(
        quantifier: RelationQuantifier,
        parent_table: &'static str,
        parent_column: &'static str,
        related_table: &'static str,
        related_column: &'static str,
        filter: FilterExpr,
        scope: crate::RelatedReadScope,
    ) -> Self {
        Self {
            quantifier,
            parent_table,
            parent_column,
            related_table,
            related_column,
            filter: Box::new(filter),
            scope,
        }
    }
}

impl FilterExpr {
    pub fn all(filters: impl IntoIterator<Item = FilterExpr>) -> Self {
        Self::All(filters.into_iter().collect())
    }

    pub fn any(filters: impl IntoIterator<Item = FilterExpr>) -> Self {
        Self::Any(filters.into_iter().collect())
    }

    /// Whole-row, null-safe match: every `(column, value)` pair must be
    /// `IS NOT DISTINCT FROM` the stored column, so a null value matches
    /// a null column. Feed it an input's `sql_values()` to ask "is the
    /// row exactly this?". An empty iterator yields an empty `All`.
    pub fn row_not_distinct_from(values: impl IntoIterator<Item = crate::SqlColumnValue>) -> Self {
        Self::All(
            values
                .into_iter()
                .map(|pair| {
                    Self::Filter(Filter {
                        column: pair.column,
                        op: FilterOp::IsNotDistinctFrom,
                        value: crate::values::FilterValue::Single(pair.value),
                    })
                })
                .collect(),
        )
    }

    // A builder-style combinator alongside `all`/`any`; intentionally a
    // by-value method (with double-negation folding), not `ops::Not`.
    #[allow(clippy::should_implement_trait)]
    pub fn not(self) -> Self {
        match self {
            Self::Not(inner) => *inner,
            inner => Self::Not(Box::new(inner)),
        }
    }

    pub fn and(self, other: impl Into<FilterExpr>) -> Self {
        match (self, other.into()) {
            (Self::All(mut left), Self::All(right)) => {
                left.extend(right);
                Self::All(left)
            }
            (Self::All(mut left), right) => {
                left.push(right);
                Self::All(left)
            }
            (left, Self::All(mut right)) => {
                let mut filters = vec![left];
                filters.append(&mut right);
                Self::All(filters)
            }
            (left, right) => Self::All(vec![left, right]),
        }
    }

    pub fn or(self, other: impl Into<FilterExpr>) -> Self {
        match (self, other.into()) {
            (Self::Any(mut left), Self::Any(right)) => {
                left.extend(right);
                Self::Any(left)
            }
            (Self::Any(mut left), right) => {
                left.push(right);
                Self::Any(left)
            }
            (left, Self::Any(mut right)) => {
                let mut filters = vec![left];
                filters.append(&mut right);
                Self::Any(filters)
            }
            (left, right) => Self::Any(vec![left, right]),
        }
    }
}
