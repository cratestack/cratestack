//! The `@@open` half of a client enum: an ordinal enum that also carries
//! `Unrecognized(i64)`, the raw ordinal of a value the client was not
//! generated with. Decoding maps an unknown ordinal to it; encoding it is
//! an error, so it can never be sent back. Server and embedded enums are
//! always closed: they are generated with every value and keep refusing an
//! unknown one in a request.
//!
//! Each function returns the closed-enum tokens when `open` is false, so
//! `enums_ordinal` stays one code path.

use cratestack_core::EnumDecl;
use quote::quote;

use crate::shared::{ident, schema_lit};

/// Whether `e`'s generated client type gets `Unrecognized`. Validation only
/// accepts `@@open` on an ordinal enum; the check is repeated here so a
/// hand-built schema cannot reach a string enum with a non-`Copy` payload.
pub(super) fn is_open(e: &EnumDecl) -> bool {
    e.open && e.is_ordinal()
}

pub(super) fn extra_variant(open: bool) -> proc_macro2::TokenStream {
    if !open {
        return quote! {};
    }
    quote! {
        /// An ordinal this client was not generated with: the server added
        /// a value after the client was built. It decodes, but is never
        /// encoded; sending it is an error.
        Unrecognized(i64),
    }
}

pub(super) fn extra_as_str_arm(open: bool) -> proc_macro2::TokenStream {
    if open {
        quote! { Self::Unrecognized(_) => "Unrecognized", }
    } else {
        quote! {}
    }
}

/// `ordinal()`: the discriminant cast, or a match returning `None` for
/// `Unrecognized` (a cast is not allowed on a variant holding data).
pub(super) fn ordinal_fn(
    pairs: &[(i16, proc_macro2::Ident)],
    open: bool,
) -> proc_macro2::TokenStream {
    if !open {
        return quote! {
            /// The number this variant is stored and sent as.
            pub const fn ordinal(self) -> i16 {
                self as i16
            }
        };
    }
    let arms = pairs
        .iter()
        .map(|(ordinal, variant)| quote! { Self::#variant => Some(#ordinal), });
    quote! {
        /// The number this variant is sent as; `None` for `Unrecognized`,
        /// which is never sent.
        pub const fn ordinal(self) -> Option<i16> {
            match self {
                #(#arms)*
                Self::Unrecognized(_) => None,
            }
        }

        /// The raw ordinal of an `Unrecognized` value.
        pub const fn unrecognized(self) -> Option<i64> {
            match self {
                Self::Unrecognized(value) => Some(value),
                _ => None,
            }
        }
    }
}

pub(super) fn serialize_body(e: &EnumDecl, open: bool) -> proc_macro2::TokenStream {
    if !open {
        return quote! { serializer.serialize_i16(self.ordinal()) };
    }
    let enum_name = schema_lit(&e.name);
    quote! {
        match self.ordinal() {
            Some(ordinal) => serializer.serialize_i16(ordinal),
            None => Err(<S::Error as serde::ser::Error>::custom(format!(
                "cannot encode an unrecognized `{}` value; it was decoded from a newer \
                 server and is never sent back",
                #enum_name,
            ))),
        }
    }
}

pub(super) fn visit_i64_body(e: &EnumDecl, open: bool) -> proc_macro2::TokenStream {
    let enum_ident = ident(&e.name);
    if open {
        return quote! {
            Ok(i16::try_from(value)
                .ok()
                .and_then(|v| #enum_ident::try_from(v).ok())
                .unwrap_or(#enum_ident::Unrecognized(value)))
        };
    }
    quote! {
        i16::try_from(value)
            .map_err(|_| E::custom(format!("ordinal {value} is out of range")))
            .and_then(|v| #enum_ident::try_from(v).map_err(E::custom))
    }
}
