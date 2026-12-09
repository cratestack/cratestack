use cratestack_core::{CratestackError, CratestackErrorResponse, DomainError};

use crate::envelope_error::EnvelopeError;
use crate::remote_refusal::Challenges;
use reqwest::StatusCode;

pub type HeaderPair<'a> = (&'a str, &'a str);
pub type QueryPair<'a> = (&'a str, &'a str);

/// Opaque wrapper around `reqwest::Error` that doesn't expose the type
/// in public match arms, preserving semver hygiene.
#[derive(Debug)]
pub struct TransportError {
    inner: Box<reqwest::Error>,
}

impl TransportError {
    /// Access the underlying `reqwest::Error`.
    ///
    /// Named `reqwest_error` rather than `source` so it doesn't collide
    /// with (and get silently shadowed by) `std::error::Error::source`,
    /// which returns a different type (`Option<&(dyn Error + 'static)>`)
    /// — see the trait impl below for the chain-walking accessor.
    pub fn reqwest_error(&self) -> &reqwest::Error {
        &self.inner
    }

    /// Consume this error and extract the underlying `reqwest::Error`.
    pub fn into_source(self) -> reqwest::Error {
        *self.inner
    }
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.inner.as_ref())
    }
}

impl From<reqwest::Error> for TransportError {
    fn from(e: reqwest::Error) -> Self {
        TransportError { inner: Box::new(e) }
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ClientError {
    #[error("transport error: {0}")]
    Transport(#[source] TransportError),
    /// A middleware in the chain failed the request before (or instead
    /// of) the transport did — cratestack#926. Only reachable under the
    /// `middleware` feature; a transport-level failure raised *through*
    /// a middleware chain still arrives as `Transport`, so this variant
    /// never widens the meaning of an existing one.
    #[cfg(feature = "middleware")]
    #[error("middleware error: {0}")]
    Middleware(#[source] crate::middleware::MiddlewareError),
    /// A host [`HttpTransport`](crate::HttpTransport) got no answer
    /// (ADR 0025). Its [`may_have_run`](crate::HttpTransportError::may_have_run)
    /// says whether the server can have seen the call.
    #[error("transport error: {0}")]
    HttpTransport(#[source] crate::transport::HttpTransportError),
    #[error("codec error: {0}")]
    Codec(#[from] CratestackError),
    #[error("state error: {0}")]
    State(String),
    #[error("invalid response: {0}")]
    InvalidResponse(String),
    #[error("bad input: {0}")]
    BadInput(String),
    /// One server-sent event, or one `application/cbor-seq` frame, outgrew
    /// the per-event byte cap
    /// (`ClientConfig::with_max_sse_event_bytes`, default 1 MiB), so the
    /// subscription was ended and its connection dropped (cratestack#1379).
    /// `limit` is the cap that was exceeded.
    #[error("subscription event exceeds the {limit}-byte limit")]
    EventTooLarge { limit: usize },
    /// The signed transport failed (cratestack#1007). Never a decoded body.
    #[error("signed transport: {0}")]
    Envelope(#[from] EnvelopeError),
    #[error("remote call failed with status {status}: {message}")]
    Remote {
        status: StatusCode,
        /// The decoded error envelope, boxed since cratestack#1208 gave it
        /// an `extra` map: inline, it made every `Result<_, ClientError>`
        /// carry it (`clippy::result_large_err`).
        error: Option<Box<CratestackErrorResponse>>,
        message: String,
        /// Every `WWW-Authenticate` value the answer carried, raw and in
        /// order (cratestack#1243): an `AuthRefusal`'s challenges. Empty
        /// when there were none. [`ClientError::challenges`] reads it.
        challenges: Challenges,
    },
    /// The server answered with an application's own error: its status,
    /// code and body exactly as the application wrote them
    /// ([`DomainError::status`], [`DomainError::code`], [`DomainError::body`]).
    /// `Display` shows the status and the code, never the body.
    #[error("remote domain error {0}")]
    Domain(DomainError),
}

impl From<reqwest::Error> for ClientError {
    fn from(e: reqwest::Error) -> Self {
        ClientError::Transport(TransportError::from(e))
    }
}

#[cfg(test)]
mod tests;
