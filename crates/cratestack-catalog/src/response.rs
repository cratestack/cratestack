//! The answer to one request for the well-known path, from its method and headers alone, so a
//! service that does not use axum serves the same bytes as one that does.

use bytes::Bytes;
use http::{HeaderMap, HeaderValue, Method, Response, StatusCode, header};

use crate::Catalog;

impl Catalog {
    /// The answer to a request for [`WELL_KNOWN_PATH`](crate::WELL_KNOWN_PATH):
    ///
    /// - `GET`: `200` with the document, `Content-Type`
    ///   `application/linkset+json; profile="https://www.rfc-editor.org/info/rfc9727"`, `Link`
    ///   (`rel="api-catalog"`, RFC 9727 section 2), `Cache-Control`, `ETag`, `Content-Length`
    ///   and `X-Content-Type-Options: nosniff`.
    /// - `HEAD`: the same headers and no body.
    /// - `If-None-Match` naming the current `ETag` (weak comparison, or `*`): `304` with `ETag`,
    ///   `Link` and `Cache-Control`, and no body.
    /// - Any other method: `405` with `Allow: GET, HEAD`.
    ///
    /// `Accept` is ignored: the linkset is the one format served (RFC 9727 section 4.2 lets a
    /// publisher offer others and does not ask it to). No credential is read: the catalogue is
    /// public.
    #[must_use]
    pub fn response(&self, method: &Method, request_headers: &HeaderMap) -> Response<Bytes> {
        let inner = &*self.inner;
        let mut response = Response::new(Bytes::new());
        if method != Method::GET && method != Method::HEAD {
            *response.status_mut() = StatusCode::METHOD_NOT_ALLOWED;
            response
                .headers_mut()
                .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
            return response;
        }
        let headers = response.headers_mut();
        headers.insert(header::LINK, inner.link.clone());
        headers.insert(header::CACHE_CONTROL, inner.cache_control.clone());
        headers.insert(header::ETAG, inner.etag.clone());
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        if etag_matches(request_headers, &inner.etag) {
            *response.status_mut() = StatusCode::NOT_MODIFIED;
            return response;
        }
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, inner.content_type.clone());
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(inner.body.len()));
        if method == Method::GET {
            *response.body_mut() = inner.body.clone();
        }
        response
    }
}

/// Whether `If-None-Match` names `etag` (weak comparison, RFC 9110 section 13.1.2), or is `*`.
/// Every `If-None-Match` line counts, and each may list several tags.
fn etag_matches(headers: &HeaderMap, etag: &HeaderValue) -> bool {
    let Ok(current) = etag.to_str() else {
        return false;
    };
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|candidate| candidate == "*" || candidate.trim_start_matches("W/") == current)
}
