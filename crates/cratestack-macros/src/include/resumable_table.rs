//! `RESUMABLE_STREAMS`, the generated table of the procedures a schema marks
//! `@stream(resumable)` (cratestack#1019).
//!
//! Server module only, beside `ACCEPTED_CONTRACTS` and keyed like it by op
//! key. The generated `envelope_layer` hands it to the layer, which accepts
//! `Cratestack-Resume` only on a route that has a row. A schema with no
//! resumable stream emits an empty table, which a consumer must read as "no
//! operation may be resumed" (fail closed).

use proc_macro2::TokenStream;
use quote::quote;

/// `pub const RESUMABLE_STREAMS`: the op key of each resumable stream.
pub(super) fn resumable_streams(schema: &cratestack_core::Schema) -> TokenStream {
    rows(&cratestack_core::resumable_streams(schema))
}

fn rows(keys: &[String]) -> TokenStream {
    quote! {
        /// The op key (the RPC `op_id`, or `"<METHOD> <route template>"` on
        /// REST) of each `@stream(resumable)` procedure. Any other op has no
        /// row and refuses `Cratestack-Resume`. The generated
        /// `axum::envelope_layer` passes it to the layer (cratestack#1019).
        pub const RESUMABLE_STREAMS: &[&str] = &[#(#keys),*];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_op_keys_and_an_empty_table_is_emitted_empty() {
        let emitted = rows(&["POST /$procs/feed".to_owned()]).to_string();
        assert!(
            emitted.contains("pub const RESUMABLE_STREAMS : & [& str] = & [\"POST /$procs/feed\"]"),
            "{emitted}"
        );
        assert!(rows(&[]).to_string().ends_with("= & [] ;"));
    }
}
