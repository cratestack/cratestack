//! `@range` on a 16- or 32-bit `Int` (`@db.SmallInt`, `@db.Integer`).

use proc_macro2::TokenStream;
use quote::quote;

use super::optional_i64;

/// Checked on the value widened to `i64`, against the same `i64` bounds the
/// parser reads.
pub(super) fn emit_range(name: &TokenStream, min: Option<i64>, max: Option<i64>) -> TokenStream {
    let (min_tok, max_tok) = (optional_i64(min), optional_i64(max));
    quote! {
        ::cratestack::validate_range_i64(#name, i64::from(*value), #min_tok, #max_tok)?;
    }
}
