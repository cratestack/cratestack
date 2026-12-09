//! A [`DomainError`] as an HTTP answer: its status, its body's bytes and
//! `Content-Type` exactly, the [`DOMAIN_ERROR_HEADER`] marker and its extra
//! headers. No envelope, and no content negotiation: the body is the
//! application's, in the one encoding it was written in.
//!
//! The answer also carries the error as a response extension, never sent on
//! the wire, so the RPC binding's re-encoding of a handler's answer
//! (`crate::rpc::convert_handler_error_response`) carries it whole into the
//! RPC error body instead of reading the application's body as CrateStack's.

use axum::body::Body;
use axum::http::{HeaderName, HeaderValue, header};
use axum::response::Response;
use cratestack_core::{CratestackError, DOMAIN_ERROR_HEADER, DomainError};

/// The extension a domain answer carries. See the module documentation.
#[derive(Clone)]
pub(crate) struct DomainAnswer(pub(crate) DomainError);

/// The REST answer for `error` when it is a domain error, `None` otherwise.
pub(crate) fn answer(error: &CratestackError) -> Option<Response> {
    error.domain_error().map(response)
}

/// The REST answer for `result` when it failed with a domain error, tagged
/// for the idempotency layer as any answered error is.
pub(crate) fn answer_result<T>(result: &Result<T, CratestackError>) -> Option<Response> {
    let error = result.as_ref().err()?;
    let response = answer(error)?;
    let tag = crate::idempotency::unrecorded_tag(error);
    Some(crate::idempotency::with_tag(tag, response))
}

/// The REST answer for `domain`.
pub(crate) fn response(domain: &DomainError) -> Response {
    let mut response = Response::new(Body::from(domain.body_bytes().to_vec()));
    *response.status_mut() = domain.status();
    let headers = response.headers_mut();
    // Both values were checked when the error was built; a failure here is
    // unreachable, and skipping the header beats a panic.
    if let Ok(value) = HeaderValue::from_str(domain.content_type()) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    if let Ok(value) = HeaderValue::from_str(domain.code()) {
        headers.insert(HeaderName::from_static(DOMAIN_ERROR_HEADER), value);
    }
    let mut response = attach_headers(response, Some(domain));
    response
        .extensions_mut()
        .insert(DomainAnswer(domain.clone()));
    response
}

/// Appends `domain`'s extra headers to `response`.
pub(crate) fn attach_headers(mut response: Response, domain: Option<&DomainError>) -> Response {
    for (name, value) in domain.map(DomainError::headers).unwrap_or_default() {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            response.headers_mut().append(name, value);
        }
    }
    response
}

/// The domain error a handler's answer is, if it is one.
pub(crate) fn answered_by(response: &Response) -> Option<DomainError> {
    response
        .extensions()
        .get::<DomainAnswer>()
        .map(|answer| answer.0.clone())
}

#[cfg(test)]
mod tests;
