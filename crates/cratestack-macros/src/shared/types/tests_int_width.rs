//! `Int @db.SmallInt` / `Int @db.Integer` (cratestack#1448): the width the
//! parser records on a field's type reaches the Rust type, the wire type, the
//! query-string parser and the `SqlValue` / `Value` conversions.

use std::collections::BTreeSet;

use quote::quote;

use super::*;
use crate::shared::sql_value_tokens;
use crate::shared::test_support::{render, type_ref};
use crate::shared::wire_types::rust_type_tokens_with_wire_scope;

fn int(width: Option<u32>, arity: TypeArity) -> TypeRef {
    let mut ty = type_ref("Int", arity);
    ty.int_args = width.into_iter().collect();
    ty
}

fn text(tokens: proc_macro2::TokenStream) -> String {
    tokens.to_string()
}

#[test]
fn the_rust_and_wire_types_follow_the_width() {
    for (width, want) in [(None, "i64"), (Some(16), "i16"), (Some(32), "i32")] {
        let ty = int(width, TypeArity::Required);
        assert_eq!(text(rust_type_tokens(&ty)), want);
        assert_eq!(
            text(rust_type_tokens_with_wire_scope(&ty, &BTreeSet::new())),
            want
        );
        assert_eq!(
            text(rust_type_tokens(&int(width, TypeArity::Optional))),
            format!("Option < {want} >")
        );
    }
}

#[test]
fn the_query_parser_parses_at_the_width_so_an_out_of_range_value_is_a_bad_request() {
    for (width, want) in [(None, "i64"), (Some(16), "i16"), (Some(32), "i32")] {
        let parser = query_scalar_parser_tokens(
            &int(width, TypeArity::Required),
            quote! { value },
            "kind",
            &BTreeSet::new(),
        )
        .expect("an Int is query-filterable");
        let rendered = render(&parser);
        assert!(
            rendered.contains(&format!("parse :: < {want} >")),
            "{want}: {rendered}"
        );
        assert!(rendered.contains("BadRequest"), "{rendered}");
    }
}

#[test]
fn the_bind_widens_a_narrow_int_and_leaves_an_i64_alone() {
    let enums = BTreeSet::new();
    for (width, widened) in [(None, false), (Some(16), true), (Some(32), true)] {
        let required = text(sql_value_tokens(
            quote! { v },
            &int(width, TypeArity::Required),
            &enums,
        ));
        assert_eq!(required.contains("i64 :: from"), widened, "{required}");
        let optional = text(sql_value_tokens(
            quote! { v },
            &int(width, TypeArity::Optional),
            &enums,
        ));
        assert_eq!(optional.contains("i64 :: from"), widened, "{optional}");
        assert!(optional.contains("NullInt"), "{optional}");
        let value = text(crate::shared::value_tokens(
            quote! { v },
            &int(width, TypeArity::Required),
            &enums,
        ));
        assert_eq!(value.contains("i64 :: from"), widened, "{value}");
    }
}
