//! Which two column types are one stored type.

use crate::ir::ColumnType;

/// An ordinal enum is a `SMALLINT` (`ColumnType::OrdinalEnum`), and the
/// introspector reads every `int2` as `SmallInt`, so the two are one stored
/// type: a live ordinal-enum column is not drift from its declaration.
pub(super) fn same_storage(left: &ColumnType, right: &ColumnType) -> bool {
    matches!(
        (left, right),
        (ColumnType::Scalar(scalar), ColumnType::OrdinalEnum(_))
            | (ColumnType::OrdinalEnum(_), ColumnType::Scalar(scalar))
            if scalar == "SmallInt"
    )
}
