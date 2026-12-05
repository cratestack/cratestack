//! The HTTP transport seam (ADR 0025 §1): the Rust counterpart of the Dart
//! client's `CratestackHttpTransport` (cratestack#1204).
//!
//! A [`CratestackClient`](crate::CratestackClient) sends through `reqwest`
//! unless it is given an [`HttpTransport`] with
//! [`CratestackClient::with_transport`](crate::CratestackClient::with_transport)
//! or [`CratestackClient::from_transport`](crate::CratestackClient::from_transport).
//! The client still does everything above the wire: the codec, the
//! authorizer's headers, the envelope, compact keys, the URL and the query.
//! The transport receives the finished request and returns the answer as it
//! arrives. That is the place for a stack of the host's own (HTTP/3, a
//! WebSocket, a platform client), for signing the final bytes into a wrapper
//! of the host's own, and for answering from memory in a test.
//!
//! The contract, the same as Dart's:
//!
//! - **Resolve with the response for every status.** A 4xx or 5xx is not an
//!   error here; the client maps it as it does for `reqwest`.
//! - **Fail with [`HttpTransportError`] only when no answer came**, and say
//!   in [`HttpTransportError::may_have_run`] whether the server can have seen
//!   the request.
//! - **The body and the headers may be rewritten.** A transport that wraps
//!   the body in a format of its own replaces `Content-Type` with its own
//!   media type. The server, or a gateway in front of it, removes the
//!   wrapper again.
//! - **Follow no redirect.** The client treats the request URL as the URL
//!   that answered.
//!
//! Retries belong to the transport: only it knows whether a call may have
//! run. [`TransportRequest::idempotency`] says whether repeating it is safe.

mod body;
mod error;

use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderMap, Method, StatusCode};
use url::Url;

use crate::idempotency::RequestIdempotency;

pub use body::{BodyStream, RequestBody};
pub use error::HttpTransportError;

/// A request, finished: what goes on the wire.
///
/// Not `Clone`: a streamed body can be read once. A transport that retries
/// uses [`try_clone`](Self::try_clone), which works for a body in memory.
#[derive(Debug)]
#[non_exhaustive]
pub struct TransportRequest {
    /// The method.
    pub method: Method,
    /// The absolute URL, query included.
    pub url: Url,
    /// Every header the client set: `Content-Type`, `Accept`, the
    /// authorizer's, the envelope's.
    pub headers: HeaderMap,
    /// The body: the exact bytes, or a stream of them as they are produced.
    /// An empty [`RequestBody::Full`] when the call has no body.
    pub body: RequestBody,
    /// Whether the call may be repeated without a second effect.
    pub idempotency: RequestIdempotency,
}

impl TransportRequest {
    /// A request with no headers and no body, marked by its method's
    /// RFC 9110 idempotency. Handy in a test of a transport.
    pub fn new(method: Method, url: Url) -> Self {
        let idempotency = RequestIdempotency::for_method(&method);
        Self {
            method,
            url,
            headers: HeaderMap::new(),
            body: RequestBody::Full(Bytes::new()),
            idempotency,
        }
    }

    /// A copy for another attempt, or `None` when the body is a stream
    /// that has been handed out once already.
    pub fn try_clone(&self) -> Option<Self> {
        Some(Self {
            method: self.method.clone(),
            url: self.url.clone(),
            headers: self.headers.clone(),
            body: self.body.try_clone()?,
            idempotency: self.idempotency,
        })
    }
}

/// An answer's head, and its body still to come.
#[non_exhaustive]
pub struct TransportResponse {
    /// The status.
    pub status: StatusCode,
    /// The headers.
    pub headers: HeaderMap,
    /// The body, read once, as it arrives.
    pub body: BodyStream,
}

impl TransportResponse {
    /// An answer whose body arrives as `body`.
    pub fn new(status: StatusCode, headers: HeaderMap, body: BodyStream) -> Self {
        Self {
            status,
            headers,
            body,
        }
    }

    /// An answer whose body is already in memory, as one chunk.
    pub fn buffered(status: StatusCode, headers: HeaderMap, body: impl Into<Bytes>) -> Self {
        Self::new(status, headers, body::once(body.into()))
    }
}

impl std::fmt::Debug for TransportResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransportResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

/// How a generated client's calls reach the server. See the module
/// documentation for the contract.
///
/// Target-split like [`RequestAuthorizer`](crate::RequestAuthorizer):
/// natively `Send + Sync` with a `Send` future; on `wasm32-unknown-unknown`
/// neither, because a browser `fetch` future is never `Send`. An
/// implementation for both targets uses
/// `#[cfg_attr(not(target_arch = "wasm32"), async_trait::async_trait)]` and
/// `#[cfg_attr(target_arch = "wasm32", async_trait::async_trait(?Send))]`.
#[cfg(not(target_arch = "wasm32"))]
#[async_trait::async_trait]
pub trait HttpTransport: Send + Sync + 'static {
    /// Send `request` and return as soon as the answer's head is in.
    async fn send(
        &self,
        request: TransportRequest,
    ) -> Result<TransportResponse, HttpTransportError>;
}

/// The wasm32 half of [`HttpTransport`]: no `Send`/`Sync`, and a future
/// that need not be `Send`.
#[cfg(target_arch = "wasm32")]
#[async_trait::async_trait(?Send)]
pub trait HttpTransport: 'static {
    /// Send `request` and return as soon as the answer's head is in.
    async fn send(
        &self,
        request: TransportRequest,
    ) -> Result<TransportResponse, HttpTransportError>;
}

/// The shared handle a client keeps.
pub(crate) type SharedTransport = Arc<dyn HttpTransport>;
