//! Packed bodies: values by position and no names, read by a wire shape.
//!
//! A schema with `transport rpc packed` (or `rest packed`) hands the layer the
//! shapes it serves ([`CompactLayer::with_packed`](super::CompactLayer)). For
//! those the layer turns a packed request into named CBOR before the handler
//! sees it, and the handler's named CBOR `2xx` into a packed answer. There
//! `Cratestack-Contract` names a wire shape, not an op contract.
//!
//! - A packed request is read or refused, never guessed at: `415` for a
//!   service without packed, `400` for a header that is missing, repeated or
//!   malformed, `426` for a shape this op does not serve, `413` over a limit,
//!   `400` or `422` for the body. The caller reads "invalid request payload"
//!   and the log holds the rule that broke. None of these is recorded by the
//!   idempotency layer: nothing ran.
//! - An `Accept` that lists packed beside another type falls back to that
//!   type when the shape is unknown, so a newer client works with an older
//!   server.
//! - Errors, empty answers and everything that is not one CBOR item stay as
//!   they are. `@stream` and subscriptions have no packed form here: they use
//!   the compact sequence.

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use cratestack_codec_cbor::packed::{
    Limits, MEDIA_TYPE, Refused, Served, Shape, header_value, pack_answer, select_shape,
    unpack_request,
};
use cratestack_core::{CONTRACT_HEADER, CratestackError, MAX_RESPONSE_REBUFFER_BYTES};

use super::negotiate::{accepts, drop_accept, request_type, response_base};
use super::packed_refusal::Refusal;
use super::resolve;
use crate::middleware_error::middleware_error_response;

/// Values one packed request may stand for: a few bits can stand for many.
pub(super) const REQUEST_VALUES: u64 = 65_536;

/// What a layer needs to serve packed.
pub(super) struct Packed {
    pub(super) served: Served,
    pub(super) limits: Limits,
}

/// Whether the request has to do with packed at all.
pub(super) fn concerned(headers: &HeaderMap) -> bool {
    accepts(headers, MEDIA_TYPE) || request_type(headers).as_deref() == Some(MEDIA_TYPE)
}

/// The request for the handler, and the shape to pack its answer by, if any.
pub(super) async fn open(
    packed: Option<&Packed>,
    body_limit: usize,
    mut req: Request,
) -> Result<(Request, Option<Shape>), Box<Response>> {
    let sent = request_type(req.headers()).as_deref() == Some(MEDIA_TYPE);
    let wanted = accepts(req.headers(), MEDIA_TYPE);
    let refuse = Refusal::of(&req);
    let Some(packed) = packed else {
        if sent {
            return Err(refuse.unsupported_type());
        }
        return match drop_accept(req.headers_mut(), MEDIA_TYPE) {
            true => Ok((req, None)),
            false => Err(refuse.not_acceptable()),
        };
    };
    let shape =
        select_shape(selector(req.headers()).as_deref(), &packed.served).and_then(|shape| {
            match resolve::is_op(&req, shape.key()) {
                true => Ok(shape.clone()),
                false => Err(Refused::unsupported("the shape is another operation's")),
            }
        });
    let shape = match shape {
        Ok(shape) => shape,
        Err(refused) => {
            // Only a call that can be answered in another type goes on.
            return match !sent && drop_accept(req.headers_mut(), MEDIA_TYPE) {
                true => Ok((req, None)),
                false => Err(refuse.with(&refused)),
            };
        }
    };
    if sent {
        req = unpack(packed, &shape, body_limit, req, &refuse).await?;
    }
    if !wanted {
        return Ok((req, None));
    }
    // One type only: the handler must answer what can be packed.
    let cbor = HeaderValue::from_static("application/cbor");
    req.headers_mut().insert(header::ACCEPT, cbor);
    Ok((req, Some(shape)))
}

async fn unpack(
    packed: &Packed,
    shape: &Shape,
    body_limit: usize,
    req: Request,
    refuse: &Refusal,
) -> Result<Request, Box<Response>> {
    let (mut parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, body_limit)
        .await
        .map_err(|_| refuse.with(&Refused::too_large("over the body limit")))?;
    let named = unpack_request(shape, &bytes, &packed.limits).map_err(|e| refuse.with(&e))?;
    if named.len() > body_limit {
        return Err(refuse.with(&Refused::too_large("over the body limit once it has names")));
    }
    let headers = &mut parts.headers;
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/cbor"),
    );
    headers.remove(header::CONTENT_ENCODING);
    headers.remove(header::TRANSFER_ENCODING);
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(named.len()));
    Ok(Request::from_parts(parts, Body::from(named)))
}

/// `answer` packed by `shape`, when it is a `2xx` with one CBOR item.
pub(super) async fn answer(
    packed: &Packed,
    shape: &Shape,
    refuse_headers: &HeaderMap,
    path: &str,
    answer: Response,
) -> Response {
    let cbor = response_base(answer.headers()).as_deref() == Some("application/cbor");
    if !answer.status().is_success() || !cbor {
        return answer;
    }
    let (mut parts, body) = answer.into_parts();
    let Ok(named) = axum::body::to_bytes(body, MAX_RESPONSE_REBUFFER_BYTES).await else {
        return failed(
            refuse_headers,
            path,
            shape,
            "could not read the response body",
        );
    };
    if named.is_empty() {
        return Response::from_parts(parts, Body::empty());
    }
    let bytes = match pack_answer(shape, &named, &packed.limits) {
        Ok(bytes) => bytes,
        Err(e) => {
            let why = e.detail().unwrap_or("not packable").to_owned();
            return failed(refuse_headers, path, shape, &why);
        }
    };
    let headers = &mut parts.headers;
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes.len()));
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(MEDIA_TYPE));
    if let Ok(name) = HeaderValue::from_str(&header_value(shape.prefix())) {
        headers.insert(CONTRACT_HEADER, name);
    }
    headers.append(
        header::VARY,
        HeaderValue::from_static("Accept, Cratestack-Contract"),
    );
    Response::from_parts(parts, Body::from(Bytes::from(bytes)))
}

/// The one value of `Cratestack-Contract`; an unreadable or repeated one is
/// an empty text, which no shape has and the reader calls malformed.
fn selector(headers: &HeaderMap) -> Option<String> {
    let mut values = headers.get_all(CONTRACT_HEADER).iter();
    let value = values.next()?;
    let text = value.to_str().unwrap_or_default();
    Some(values.next().map_or(text, |_| "").to_owned())
}

fn failed(headers: &HeaderMap, path: &str, shape: &Shape, why: &str) -> Response {
    tracing::error!(
        target: "cratestack",
        cratestack_operation = "packed",
        op = shape.key(),
        reason = why,
        "could not pack an answer",
    );
    let error = CratestackError::Internal("could not pack the response body".to_owned());
    middleware_error_response(headers, path, error)
}
