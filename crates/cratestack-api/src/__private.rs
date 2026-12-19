//! Macro support: what the code `include_server_schema!` generates names through
//! `::cratestack::__private`. Not public API; split out of `lib.rs` by concern.

/// The generated `envelope_layer`'s body, which this facade's
/// `__envelope_layer_fn!` forwards to under its `envelope` feature
/// (`envelope_fn.rs`).
#[cfg(feature = "envelope")]
pub use cratestack_axum::__envelope_layer_fn_body as envelope_layer_fn_body;

/// The SSE subscription endpoints and dispatcher: the refusal every
/// RPC router's `/rpc/subscribe/{op_id}` answers with, and what a
/// `subscription procedure` is served through (slice S4), the only
/// subscriptions a `db = None` schema has.
pub use cratestack_axum::rpc::{
    SseCodec, StreamBounds, SubscribeBinding, admit_subscribe_stream, decode_subscribe_open_body,
    encode_subscribe_error, negotiate_subscribe_binding, procedure_feed, procedure_input_query,
    procedure_query_args, serve_subscription_admitted, serve_subscription_with,
    subscribe_input_query, until_credential_expires, until_principal_ends,
};
pub use cratestack_axum::rpc::{cbor_frame_headers, is_cbor_seq_batch, serve_cbor_seq_batch};
/// Re-exports for the macro-emitted RPC batch dispatcher
/// (`crates/cratestack-macros/src/include/server/rpc_module/batch.rs`).
/// Not part of the public API surface — schema authors should never
/// reference these directly. Public helpers live at
/// `cratestack::rpc::*`.
///
/// `SqlxRuntime` is deliberately **not** re-exported here — it's the
/// `db = Postgres` runtime handle, which this crate cannot offer
/// without `cratestack-sqlx`.
pub use cratestack_axum::rpc::{decode_rpc_body, encode_rpc_value, response_to_frame};
pub use cratestack_axum::rpc::{
    encode_cbor_only_subscribe_error, negotiate_cbor_only_subscribe_binding,
    serve_cbor_only_subscription,
};
