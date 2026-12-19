//! Runtime primitives for the `transport rpc` generation style.
//!
//! See `docs/design/rpc-transport.md` for the full design. This module
//! provides the binding-side surface that schemas with `transport rpc`
//! generate against:
//!
//! - `POST /rpc/{op_id}` — unary calls. Body is the codec-encoded *input*
//!   (no frame wrapper); response body is the codec-encoded *output* on
//!   success, or an [`RpcErrorBody`] on error with HTTP status mapped via
//!   [`CratestackError::status_code`].
//! - `POST /rpc/batch` — sequence of `RpcRequest` frames in, sequence of
//!   `RpcResponseFrame` frames out in the same order. Per-frame errors
//!   don't poison the batch. The body may also be a `application/cbor-seq`
//!   stream of frames, dispatched as they arrive (see [`batch_seq`]).
//! - `GET /rpc/subscribe/{op_id}` — SSE subscription dispatch for
//!   `@@subscribe`d models (design doc §3.4a, cratestack#390). One
//!   `event: message` per `ModelEvent<T>`, terminated by one
//!   `event: error` on backpressure overflow. See [`sse`] and
//!   [`subscription_bridge`].
//!
//! The full WebSocket frame loop (§3.4) remains speced but unbuilt,
//! gated on a real bidirectional/high-multiplexing need per issue
//! #183's spike decision — see `docs/design/rpc-transport.md` §6.5.
//!
//! The macro emits the dispatch table and the `rpc_router` constructor.
//! This crate provides the shared frame shapes, error mapping, and the
//! `RPC_*_PATH` constants both sides agree on.

mod batch;
mod batch_seq;
mod cbor_seq_subscription;
mod codec_helpers;
mod credential_expiry;
mod error_encode;
mod model_feed;
mod principal_bound;
mod procedure_subscription;
mod sse;
mod sse_subscription;
mod stream_cap;
mod stream_deadline;
mod subscribe_binding;
mod subscribe_cbor_only;
mod subscribe_codec;
mod subscribe_error;
mod subscribe_open_body;
mod subscribe_query;
mod subscription_bridge;
mod synthesize;
pub(crate) mod util;

#[cfg(test)]
mod tests_error;
#[cfg(test)]
mod tests_error_stream_end;
#[cfg(test)]
mod tests_frame;
#[cfg(test)]
mod tests_get;
#[cfg(test)]
mod tests_list;
#[cfg(test)]
mod tests_response_rebuffer;

// Re-export the wire shapes from `cratestack-core::rpc`. Both the server
// binding and every generated client agree on those shapes, and lifting
// them into core means the client crates don't need to depend on axum.
// `RpcListInput`/`RpcListPredicate`/`RpcPkInput`/`RpcUpdateInput` joined
// this list via cratestack#490 — previously defined locally in this
// crate's own (now-removed) `inputs` module, which meant
// `include_client_schema!`'s RPC model-CRUD codegen (`::cratestack::rpc::
// RpcListInput`, …) could never resolve for a facade without
// `cratestack-axum` in its graph. See `cratestack-core::rpc`'s doc comment
// on those types for the full story.
pub use cratestack_core::rpc::{
    RPC_BATCH_PATH, RPC_STREAM_ERROR_TAG, RPC_SUBSCRIBE_PATH, RPC_UNARY_PATH, RpcErrorBody,
    RpcFrameValue, RpcGetInput, RpcListInput, RpcListPredicate, RpcPkInput, RpcRequest,
    RpcResponseFrame, RpcUpdateInput, cratestack_error_code_to_rpc_code, rpc_code,
};

pub use batch::response_to_frame;
pub use batch_seq::{cbor_frame_headers, is_cbor_seq_batch, serve_cbor_seq_batch};
pub use cbor_seq_subscription::encode_subscription_cbor_seq_response;
pub use codec_helpers::{decode_rpc_body, encode_rpc_value};
pub use credential_expiry::until_credential_expires;
pub use error_encode::{convert_handler_error_response, encode_rpc_error};
pub use model_feed::{FeedEvent, model_events, model_feed, route_event};
pub use principal_bound::{StreamBounds, until_principal_ends};
pub use procedure_subscription::{procedure_feed, procedure_input_query, procedure_query_args};
pub use sse::encode_model_event_sse_response;
pub use sse_subscription::{SseCodec, encode_subscription_sse_response};
pub use stream_cap::{
    StreamPrincipalKeyFn, StreamSlot, SubscribeStreamCap, admit_subscribe_stream,
};
pub use stream_deadline::{SignedStreamDeadline, until_stream_deadline};
#[allow(deprecated)]
pub use subscribe_binding::validate_subscribe_accept_header;
pub use subscribe_binding::{
    SubscribeBinding, negotiate_subscribe_binding, serve_subscription, serve_subscription_admitted,
    serve_subscription_with,
};
pub use subscribe_cbor_only::{
    encode_cbor_only_subscribe_error, negotiate_cbor_only_subscribe_binding,
    serve_cbor_only_subscription,
};
pub use subscribe_codec::SubscribeCodec;
pub use subscribe_error::encode_subscribe_error;
pub use subscribe_open_body::decode_subscribe_open_body;
pub use subscribe_query::{
    SubscribeQuery, project_event_fields, split_subscribe_query, subscribe_input_query,
};
pub use subscription_bridge::{SubscriptionPush, guarded_receiver_stream, subscription_channel};
pub use synthesize::{synthesize_get_query, synthesize_list_query};

/// Codec/transport capabilities for every RPC binding route. Both unary
/// and batch accept and emit CBOR or JSON, default CBOR; sequence
/// responses (streaming) are not yet supported by this binding.
///
/// Used by `encode_transport_result_with_status_for` to negotiate
/// response content type when the dispatcher synthesizes an error
/// response or wraps a batch result.
pub const RPC_BINDING_CAPABILITIES: cratestack_core::RouteTransportCapabilities =
    cratestack_core::RouteTransportCapabilities {
        request_types: &["application/cbor", "application/json"],
        response_types: &["application/cbor", "application/json"],
        default_response_type: "application/cbor",
        supports_sequence_response: false,
    };
