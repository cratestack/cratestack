//! A list-returning procedure's streamed REST sibling (cratestack#998).
//!
//! The server answers a list-returning procedure route as
//! `application/cbor-seq` when asked, one item per CBOR item. The generated
//! REST client mirrors the Rust client's `<name>_streamed`: every procedure
//! whose return type is a plain list also gets `<name>Streamed`, a
//! `Stream<Item>`. A `Page<T>` is one object, not a list, and gets none.

use std::collections::BTreeSet;

use cratestack_core::{Procedure, TypeArity, TypeRef};

use crate::dart_types::dart_type;
use crate::wire_decode::decode_value_expr;

/// The type of one streamed item and the expression decoding it from `item`,
/// for a list-returning procedure; `None` for any other.
pub(crate) fn streamed_item(
    procedure: &Procedure,
    enum_names: &BTreeSet<&str>,
) -> Option<(String, String)> {
    let ty = &procedure.return_type;
    if ty.arity != TypeArity::List || ty.is_page() || ty.is_find_many() {
        return None;
    }
    let item = TypeRef {
        arity: TypeArity::Required,
        ..ty.clone()
    };
    Some((
        dart_type(&item, false),
        decode_value_expr(
            "item",
            &item,
            enum_names,
            false,
            "Procedure",
            &procedure.name,
        ),
    ))
}
