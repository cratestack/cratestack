//! The HTTP transport [`CratestackClient`] sends through.
//!
//! Three shapes, one call surface. [`HttpClient::Plain`] wraps a bare
//! `reqwest::Client` — what every client built by
//! [`CratestackClient::new`] / [`CratestackClient::with_http_client`]
//! gets. [`HttpClient::Middleware`] wraps a
//! `reqwest_middleware::ClientWithMiddleware` and only exists under the
//! `middleware` feature (cratestack#926). [`HttpClient::Transport`] is a
//! host's own [`HttpTransport`](crate::HttpTransport) (ADR 0025): the
//! public seam, mirroring the Dart client's.
//!
//! An enum with a `match` per request: the two `reqwest` builders share no
//! trait, and the transport variant takes a finished request, so each arm
//! keeps the shape its stack wants.
//!
//! [`CratestackClient`]: crate::CratestackClient
//! [`CratestackClient::new`]: crate::CratestackClient::new
//! [`CratestackClient::with_http_client`]: crate::CratestackClient::with_http_client

use std::any::Any;

use bytes::Bytes;
use reqwest::header::HeaderMap;
use reqwest::{Method, Url};

pub(crate) use super::http_response::HttpResponse;
use crate::error::ClientError;
use crate::idempotency::RequestIdempotency;
use crate::transport::{RequestBody, SharedTransport, TransportRequest};

#[derive(Clone)]
pub(crate) enum HttpClient {
    Plain(reqwest::Client),
    #[cfg(feature = "middleware")]
    Middleware(reqwest_middleware::ClientWithMiddleware),
    Transport(SharedTransport),
}

impl std::fmt::Debug for HttpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Plain(client) => f.debug_tuple("Plain").field(client).finish(),
            #[cfg(feature = "middleware")]
            Self::Middleware(client) => f.debug_tuple("Middleware").field(client).finish(),
            Self::Transport(_) => f.write_str("Transport(..)"),
        }
    }
}

impl HttpClient {
    /// Start a request, mirroring `reqwest::Client::request`.
    pub(crate) fn request(&self, method: Method, url: Url) -> HttpRequestBuilder {
        match self {
            Self::Plain(client) => HttpRequestBuilder::Plain(client.request(method, url)),
            #[cfg(feature = "middleware")]
            Self::Middleware(client) => HttpRequestBuilder::Middleware(client.request(method, url)),
            Self::Transport(transport) => HttpRequestBuilder::Transport(
                transport.clone(),
                Box::new(TransportRequest::new(method, url)),
            ),
        }
    }
}

impl From<reqwest::Client> for HttpClient {
    fn from(client: reqwest::Client) -> Self {
        Self::Plain(client)
    }
}

#[cfg(feature = "middleware")]
impl From<reqwest_middleware::ClientWithMiddleware> for HttpClient {
    fn from(client: reqwest_middleware::ClientWithMiddleware) -> Self {
        Self::Middleware(client)
    }
}

/// The subset of `RequestBuilder` this crate actually uses, unified
/// across the transports. Deliberately not the full builder surface —
/// every method here has an exact counterpart on every underlying type.
#[must_use = "HttpRequestBuilder does nothing until you `send` it"]
#[allow(
    clippy::large_enum_variant,
    reason = "built and sent within one call; boxing reqwest's builder would allocate on every request"
)]
pub(crate) enum HttpRequestBuilder {
    Plain(reqwest::RequestBuilder),
    #[cfg(feature = "middleware")]
    Middleware(reqwest_middleware::RequestBuilder),
    Transport(SharedTransport, Box<TransportRequest>),
}

impl HttpRequestBuilder {
    pub(crate) fn headers(self, headers: HeaderMap) -> Self {
        match self {
            Self::Plain(builder) => Self::Plain(builder.headers(headers)),
            #[cfg(feature = "middleware")]
            Self::Middleware(builder) => Self::Middleware(builder.headers(headers)),
            Self::Transport(transport, mut request) => {
                // `reqwest`'s `headers` merges, replacing a name it already has.
                for (name, value) in headers {
                    if let Some(name) = name {
                        request.headers.insert(name, value);
                    }
                }
                Self::Transport(transport, request)
            }
        }
    }

    pub(crate) fn body(self, body: impl Into<Bytes>) -> Self {
        match self {
            Self::Plain(builder) => Self::Plain(builder.body(body.into())),
            #[cfg(feature = "middleware")]
            Self::Middleware(builder) => Self::Middleware(builder.body(body.into())),
            Self::Transport(transport, mut request) => {
                request.body = RequestBody::Full(body.into());
                Self::Transport(transport, request)
            }
        }
    }

    /// Attach a typed request extension, readable from a middleware's
    /// `&mut http::Extensions`.
    ///
    /// **A no-op on [`Self::Plain`], by necessity, not by choice.**
    /// reqwest 0.13.4 declares `Request::extensions()` /
    /// `Request::extensions_mut()` `pub(crate)`
    /// (`reqwest/src/async_impl/request.rs:108,114`), so there is no
    /// supported way to put a value into a bare `reqwest::Request`'s
    /// extension map from outside the crate — and with no middleware
    /// chain there would be nothing to read it back out either.
    /// On [`Self::Transport`] the one extension this crate sends, a
    /// [`RequestIdempotency`], becomes
    /// [`TransportRequest::idempotency`]; any other is dropped.
    pub(crate) fn with_extension<T>(self, extension: T) -> Self
    where
        T: Clone + Send + Sync + 'static,
    {
        match self {
            Self::Plain(builder) => {
                let _ = extension;
                Self::Plain(builder)
            }
            #[cfg(feature = "middleware")]
            Self::Middleware(builder) => Self::Middleware(builder.with_extension(extension)),
            Self::Transport(transport, mut request) => {
                if let Some(idempotency) =
                    (&extension as &dyn Any).downcast_ref::<RequestIdempotency>()
                {
                    request.idempotency = *idempotency;
                }
                Self::Transport(transport, request)
            }
        }
    }

    /// Send the request, normalising every transport's error type onto
    /// [`ClientError`].
    ///
    /// `reqwest_middleware::Error::Reqwest` lands in the same
    /// `ClientError::Transport` variant a plain-transport failure
    /// always did; only a failure raised *by* a middleware becomes
    /// `ClientError::Middleware`, and only a host transport's failure
    /// becomes `ClientError::HttpTransport`.
    pub(crate) async fn send(self) -> Result<HttpResponse, ClientError> {
        match self {
            Self::Plain(builder) => builder
                .send()
                .await
                .map(HttpResponse::Reqwest)
                .map_err(ClientError::from),
            #[cfg(feature = "middleware")]
            Self::Middleware(builder) => builder
                .send()
                .await
                .map(HttpResponse::Reqwest)
                .map_err(ClientError::from),
            Self::Transport(transport, request) => {
                let url = request.url.clone();
                let response = transport
                    .send(*request)
                    .await
                    .map_err(ClientError::HttpTransport)?;
                Ok(HttpResponse::Transport(url, response))
            }
        }
    }
}
