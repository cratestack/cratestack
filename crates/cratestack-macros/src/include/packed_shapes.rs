//! `PACKED_SHAPES` and `Client::with_packed`, for a schema that switches packed
//! on (`transport rpc packed`, `transport rest packed`; ADR 0027). The shapes
//! are made here at macro-expansion time and embedded as one text, a canonical
//! shape a line.

use cratestack_core::{ContractLock, Schema};
use proc_macro2::TokenStream;
use quote::quote;

/// The server's constant: every op at its current shape, then the shapes of
/// the lock that older clients were built with. Always there, so that the
/// generated `compact_layer()` can read it.
pub(super) fn emit_server(schema: &Schema, lock: Option<&ContractLock>) -> TokenStream {
    let unlocked = ContractLock::new();
    let shapes = lock.unwrap_or(&unlocked).served_shapes(schema).join("\n");
    let constructor = client_constructor(schema);
    quote! {
        /// The wire shapes packed bodies are read and written by, one canonical
        /// text a line: every op at its current shape, then the older shapes the
        /// contract lock keeps. Empty unless the schema switches packed on.
        pub const PACKED_SHAPES: &str = #shapes;
        #constructor
    }
}

/// The client's constant: its own shapes only. Nothing without the switch.
pub(super) fn emit_client(schema: &Schema) -> TokenStream {
    if !schema.packed {
        return TokenStream::new();
    }
    let shapes = ContractLock::new().served_shapes(schema).join("\n");
    let constructor = client_constructor(schema);
    quote! {
        /// The wire shape of each op, one canonical text a line; see
        /// `client::Client::with_packed`.
        pub const PACKED_SHAPES: &str = #shapes;
        #constructor
    }
}

fn client_constructor(schema: &Schema) -> TokenStream {
    if !schema.packed {
        return TokenStream::new();
    }
    quote! {
        impl<C> client::Client<C>
        where
            C: ::cratestack::client_rust::HttpClientCodec + Clone,
        {
            /// Like `with_compact_keys_starting`, with packed bodies for every
            /// op that has a wire shape: values by position and no names. The
            /// client accepts packed or named CBOR; `start` says when its own
            /// requests go out packed. `CompactStart::Always` is for a server
            /// that is known to serve packed: another one answers `415`. What
            /// has no packed form (a `@stream`, a sealed call) uses compact keys.
            pub fn with_packed(
                runtime: ::cratestack::client_rust::CratestackClient<C>,
                start: ::cratestack::client_rust::CompactStart,
            ) -> Self {
                Self::new(
                    runtime
                        .with_compact_key_bytes(KEY_TABLES, OP_CONTRACTS)
                        .expect("the generated KEY_TABLES artifact is valid")
                        .with_packed_shapes(PACKED_SHAPES)
                        .expect("the generated PACKED_SHAPES text is valid")
                        .with_compact_start(start),
                )
            }
        }
    }
}
