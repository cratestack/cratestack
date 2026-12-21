//! The `@items(max: n)` call. A list field is a `Vec`, so the count is
//! `len()` and no item is read. `n` is a `u32` the parser bounded, and
//! `usize` is at least 32 bits on every target the workspace builds for, so
//! the cast does not truncate (wasm32 included).

use proc_macro2::TokenStream;
use quote::quote;

pub(super) fn emit_items(name: &TokenStream, max: u32) -> TokenStream {
    let max = max as usize;
    quote! {
        ::cratestack::validate_items(#name, value.len(), #max)?;
    }
}
