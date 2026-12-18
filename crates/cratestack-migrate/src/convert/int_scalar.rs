//! The IR scalar of a 16- or 32-bit `Int` (cratestack#1448).

use cratestack_core::schema::int_width::IntWidth;

/// The IR scalar a 16- or 32-bit `Int` is stored as (`Int` stays the 64-bit
/// scalar), spelled as `emit::postgres::columns::scalar_to_postgres` and the
/// introspector's `int2` / `int4` mapping spell it.
pub(super) fn scalar_for_width(width: IntWidth) -> &'static str {
    match width {
        IntWidth::Small => "SmallInt",
        IntWidth::Medium => "Integer",
    }
}
