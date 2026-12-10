//! `SqlValue` token generation for create / update input fields.

use std::collections::BTreeSet;

use cratestack_core::{Field, TypeArity, TypeRef};
use quote::quote;

use super::ident;

#[cfg(test)]
mod tests;

pub(crate) fn create_sql_value(
    field: &Field,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    let field_ident = ident(&field.name);
    let column = field.sql_column_name();
    let value = sql_value_tokens(quote! { self.#field_ident.clone() }, &field.ty, enum_names);

    quote! {
        ::cratestack::SqlColumnValue {
            column: #column,
            value: #value,
        }
    }
}

pub(crate) fn update_sql_value(
    field: &Field,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    let field_ident = ident(&field.name);
    let column = field.sql_column_name();
    let some_value = sql_value_tokens(quote! { value }, &field.ty, enum_names);

    quote! {
        if let Some(value) = self.#field_ident.clone() {
            values.push(::cratestack::SqlColumnValue {
                column: #column,
                value: #some_value,
            });
        }
    }
}

pub(crate) fn sql_value_tokens(
    value: proc_macro2::TokenStream,
    ty: &TypeRef,
    enum_names: &BTreeSet<&str>,
) -> proc_macro2::TokenStream {
    if enum_names.contains(ty.name.as_str()) {
        // The enum type decides: its name, or its ordinal and an integer
        // NULL (`types/enums_ordinal.rs`). A text NULL into a `SMALLINT`
        // column is refused by Postgres, so the NULL's type matters too.
        let enum_ident = super::ident(&ty.name);
        return match ty.arity {
            TypeArity::Required => {
                quote! { ::cratestack::IntoSqlValue::into_sql_value(#value) }
            }
            TypeArity::Optional => quote! {
                match #value {
                    Some(value) => ::cratestack::IntoSqlValue::into_sql_value(value),
                    None => super::types::#enum_ident::__cratestack_sql_null(),
                }
            },
            TypeArity::List => panic!("unsupported SQLx enum list type for this slice"),
        };
    }

    // A list-valued field is an array column; the element type is the
    // `Vec<T>`'s own (`SqlArrayElement`), so one arm covers every element
    // the parser lets through (`validate/list_columns.rs`).
    if ty.arity == TypeArity::List {
        return quote! { ::cratestack::IntoSqlValue::into_sql_value(#value) };
    }

    match (ty.name.as_str(), ty.arity) {
        ("String", TypeArity::Required) | ("Cuid", TypeArity::Required) => {
            quote! { ::cratestack::SqlValue::String(#value) }
        }
        ("String", TypeArity::Optional) | ("Cuid", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::String(value),
                None => ::cratestack::SqlValue::NullString,
            }
        },
        // A 16- or 32-bit `Int` (`@db.SmallInt`, `@db.Integer`) widens to the
        // one `Int` variant; Postgres narrows it back on assignment, and the
        // Rust field type already keeps it in range.
        ("Int", TypeArity::Required) => {
            let widened = super::types::widen_int(ty, quote! { #value });
            quote! { ::cratestack::SqlValue::Int(#widened) }
        }
        ("Int", TypeArity::Optional) => {
            let widened = super::types::widen_int(ty, quote! { value });
            quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Int(#widened),
                None => ::cratestack::SqlValue::NullInt,
            }
            }
        }
        // `BigInt` binds as its `i64` (`INT8` on Postgres, an SQLite integer),
        // through a variant of its own so that a predicate comparing it with
        // an `Int` or a literal never meets a mismatched variant by accident.
        ("BigInt", TypeArity::Required) => quote! { ::cratestack::SqlValue::BigInt(#value.get()) },
        ("BigInt", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::BigInt(value.get()),
                None => ::cratestack::SqlValue::NullBigInt,
            }
        },
        ("Float", TypeArity::Required) => quote! { ::cratestack::SqlValue::Float(#value) },
        ("Float", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Float(value),
                None => ::cratestack::SqlValue::NullFloat,
            }
        },
        ("Boolean", TypeArity::Required) => quote! { ::cratestack::SqlValue::Bool(#value) },
        ("Boolean", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Bool(value),
                None => ::cratestack::SqlValue::NullBool,
            }
        },
        ("Bytes", TypeArity::Required) => quote! { ::cratestack::SqlValue::Bytes(#value) },
        ("Bytes", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Bytes(value),
                None => ::cratestack::SqlValue::NullBytes,
            }
        },
        ("Uuid", TypeArity::Required) => quote! { ::cratestack::SqlValue::Uuid(#value) },
        ("Uuid", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Uuid(value),
                None => ::cratestack::SqlValue::NullUuid,
            }
        },
        ("DateTime", TypeArity::Required) => quote! { ::cratestack::SqlValue::DateTime(#value) },
        ("DateTime", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::DateTime(value),
                None => ::cratestack::SqlValue::NullDateTime,
            }
        },
        ("Json", TypeArity::Required) => quote! { ::cratestack::SqlValue::Json(#value.0) },
        ("Json", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Json(value.0),
                None => ::cratestack::SqlValue::NullJson,
            }
        },
        // `SqlValue::Decimal` holds `Box<dyn DecimalLike>` (cratestack#505
        // Direction 2), not a fixed concrete type — `#value` is already
        // the field's own concrete decimal type (whichever
        // `::cratestack::RustDecimal`/`BigDecimal` the schema's
        // `decimal = ...` argument named), so this just boxes it. No
        // decimal-backend token needed here, unlike `shared::types`'
        // field-type emission.
        ("Decimal", TypeArity::Required) => {
            quote! { ::cratestack::SqlValue::Decimal(::std::boxed::Box::new(#value)) }
        }
        ("Decimal", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Decimal(::std::boxed::Box::new(value)),
                None => ::cratestack::SqlValue::NullDecimal,
            }
        },
        ("Vector", TypeArity::Required) => quote! { ::cratestack::SqlValue::Vector(#value) },
        ("Vector", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Vector(value),
                None => ::cratestack::SqlValue::NullVector,
            }
        },
        ("Geography" | "Geometry", TypeArity::Required) => {
            quote! { ::cratestack::SqlValue::Spatial(#value) }
        }
        ("Geography" | "Geometry", TypeArity::Optional) => quote! {
            match #value {
                Some(value) => ::cratestack::SqlValue::Spatial(value),
                None => ::cratestack::SqlValue::NullSpatial,
            }
        },
        _ => panic!("unsupported SQLx value type for this slice"),
    }
}
