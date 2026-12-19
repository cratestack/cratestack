//! The subscribe route of a `transport rpc cbor_only` schema
//! (cratestack#1380): the `application/cbor-seq` binding and nothing else.
//! No SSE (JSON events), and every refusal before the stream is a CBOR
//! [`RpcErrorBody`] rather than the SSE route's JSON one.

use std::future::Future;

use axum::http::{Extensions, HeaderMap, HeaderValue, header};
use axum::response::Response;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{CratestackCodec, CratestackError, SubscriptionStream};
use serde::Serialize;

use super::cbor_seq_subscription::encode_subscription_cbor_seq_response;
use super::stream_cap::{StreamSlot, holding_slot};
use super::stream_deadline::{SignedStreamDeadline, until_stream_deadline};
use super::subscribe_binding::SubscribeBinding;
use crate::transport::CBOR_SEQUENCE_CONTENT_TYPE;

const NEED: &str = "Accept: application/cbor-seq";

/// [`negotiate_subscribe_binding`](super::negotiate_subscribe_binding) for a
/// CBOR-only service: `application/cbor-seq` (or `*/*`) is the CBOR
/// sequence binding, `text/event-stream` and anything else is refused.
pub fn negotiate_cbor_only_subscribe_binding(
    headers: &HeaderMap,
) -> Result<SubscribeBinding, CratestackError> {
    let Some(accept) = headers.get(header::ACCEPT) else {
        return Err(CratestackError::NotAcceptable(format!(
            "subscription endpoint requires {NEED}"
        )));
    };
    let accept = accept
        .to_str()
        .map_err(|error| CratestackError::BadRequest(format!("invalid Accept header: {error}")))?;
    accept
        .split(',')
        .map(str::trim)
        .any(|value| value == CBOR_SEQUENCE_CONTENT_TYPE || value == "*/*")
        .then_some(SubscribeBinding::CborSeq)
        .ok_or_else(|| {
            CratestackError::NotAcceptable(format!(
                "subscription endpoint requires {NEED}, got {accept}"
            ))
        })
}

/// [`encode_subscribe_error`](super::encode_subscribe_error), as CBOR.
pub fn encode_cbor_only_subscribe_error(error: &CratestackError) -> Response {
    let body = CborCodec
        .encode(&RpcErrorBody::from_cratestack(error))
        .unwrap_or_default();
    let mut response = Response::new(axum::body::Body::from(body));
    *response.status_mut() = error.status_code();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/cbor"),
    );
    response
        .headers_mut()
        .append(header::VARY, HeaderValue::from_static("Accept"));
    crate::auth_challenge::attach(response, error.auth_challenges())
}

/// [`serve_subscription_admitted`](super::serve_subscription_admitted) for
/// the CBOR sequence binding, with a CBOR refusal when the open fails.
///
/// Takes `binding` so the generated handlers call it exactly as they call
/// `serve_subscription_admitted`; [`negotiate_cbor_only_subscribe_binding`]
/// only ever yields [`SubscribeBinding::CborSeq`], and any other value is
/// served as one too.
pub async fn serve_cbor_only_subscription<T, F>(
    _binding: SubscribeBinding,
    extensions: &Extensions,
    slot: Option<StreamSlot>,
    open: F,
) -> Response
where
    T: Serialize + Send + 'static,
    F: Future<Output = Result<SubscriptionStream<T>, CratestackError>>,
{
    match open.await {
        Ok(stream) => {
            let deadline = extensions.get::<SignedStreamDeadline>().copied();
            let stream = holding_slot(until_stream_deadline(stream, deadline), slot);
            let mut response = encode_subscription_cbor_seq_response(stream);
            response
                .headers_mut()
                .append(header::VARY, HeaderValue::from_static("Accept"));
            response
        }
        Err(error) => encode_cbor_only_subscribe_error(&error),
    }
}

#[cfg(test)]
#[path = "subscribe_cbor_only_tests.rs"]
mod tests;
