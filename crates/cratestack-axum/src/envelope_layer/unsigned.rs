//! A plain request under `Optional` (decision D10): it runs unsigned, and
//! its response is sealed only when it carries a valid `Cratestack-Nonce`
//! and the [`super::ResponseSealPolicy`] asks for it.
//!
//! Under `UnsignedRequestSealedReply` (`seal_required`, cratestack#1313) the
//! same path runs, but a request whose reply cannot be sealed is refused
//! with the unsigned `406` before the handler runs, and the response is
//! sealed strictly (a reply the layer cannot seal is replaced by a sealed
//! error, as under `Required`).

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::response::Response;
use cratestack_core::{CratestackError, NONCE_HEADER, RequestNonce, request_digest_unsigned};
use http::request::Parts;

use super::bound::Bound;
use super::contract::{self, Unsigned};
use super::layer::Config;
use super::opened::SealContext;
use super::resolver::ResolvedRoute;
use super::seal::{BindingInputs, Sealer};
use super::seal_policy::UnsignedRequest;
use super::service::{Inner, call};
use super::unsealable::{self, Unsealable};
use super::{media, payload, refusal, request};

pub(super) async fn handle<S: Inner>(
    config: Arc<Config>,
    inner: S,
    mut parts: Parts,
    body: Body,
    route: ResolvedRoute,
    seal_required: bool,
) -> Response {
    let path = parts.uri.path().to_owned();
    // Resuming an unsigned stream is out of scope (cratestack#1019): a
    // restart from the top, answered as if it were a resume, would mislead.
    if parts
        .headers
        .contains_key(cratestack_core::schema::RESUME_HEADER)
    {
        let error = CratestackError::BadRequest(
            "`Cratestack-Resume` resumes a signed stream only: sign the request".to_owned(),
        );
        return refusal::bad_request(&parts.headers, &path, error);
    }
    let Some(nonce) = nonce(&parts) else {
        if seal_required {
            return unsealable::refuse(&parts.headers, &path, Unsealable::Nonce);
        }
        return call(inner, Request::from_parts(parts, body)).await;
    };
    let accept_names_envelope = media::accept_names_envelope(&parts.headers, &*config.envelope);
    let view = UnsignedRequest::new(&parts.method, &route, &parts.headers, accept_names_envelope);
    if !config.seal_policy.seal_unsigned(&view) {
        if seal_required {
            return unsealable::refuse(&parts.headers, &path, Unsealable::Accept);
        }
        return call(inner, Request::from_parts(parts, body)).await;
    }
    // A stream cannot be sealed yet (ADR 0006 P1): refused before the
    // handler runs, as a signed subscription is.
    if seal_required && route.is_subscription() {
        return unsealable::refuse(&parts.headers, &path, Unsealable::Stream);
    }

    // Looked up before the body is buffered, as `signed.rs` does: a route
    // the table does not cover is refused without reading a byte of it.
    let contract = match contract::for_unsigned(&config, &parts.method, &route, &parts.headers) {
        Unsigned::Under(digest) => digest,
        Unsigned::Unsupported => return refusal::contract_unsupported(&parts.headers, &path),
        Unsigned::Misconfigured => return refusal::no_contract(&parts.headers, &path, &route),
    };
    let negotiated = match payload::negotiate(&config, &route, &parts.method, &parts.headers, false)
    {
        Ok(negotiated) => negotiated,
        Err(error) => return refusal::payload_types(&parts.headers, &path, error),
    };
    let bound = match Bound::read(&parts.headers) {
        Ok(bound) => bound,
        Err(error) => return refusal::bad_request(&parts.headers, &path, error),
    };
    let payload = match request::buffer(body, config.max_body_bytes).await {
        Ok(payload) => payload,
        Err(error) => return refusal::unbuffered(&parts.headers, &path, error),
    };
    // Binds this nonce and this payload, and nothing about who sent them:
    // the request was not signed (see `ResponseSealPolicy`).
    let digest = request_digest_unsigned(&nonce, &payload);
    request::rewrite_accept(&mut parts.headers, seal_required, &negotiated.accept());
    let inputs = BindingInputs::new(
        config,
        // `parts` goes on to the router, so the layer keeps its own copy.
        parts.method.clone(),
        route,
        &parts.uri,
        bound,
        contract,
        negotiated,
    );
    let sealer = Sealer {
        inputs,
        request: digest,
        context: SealContext::empty(),
        strict: seal_required,
        chain: false,
        resume: None,
        headers: parts.headers.clone(),
        path,
    };
    let response = call(inner, Request::from_parts(parts, Body::from(payload))).await;
    sealer.finish(response).await
}

/// Exactly one well-formed `Cratestack-Nonce`. Two headers are treated as
/// none: which one the client hashed is not ours to guess.
fn nonce(parts: &Parts) -> Option<RequestNonce> {
    let mut values = parts.headers.get_all(NONCE_HEADER).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return None;
    };
    RequestNonce::from_header_value(value.as_bytes()).ok()
}
