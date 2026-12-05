//! The body of a [`TransportResponse`](super::TransportResponse) as it
//! arrives.

use std::pin::Pin;

use bytes::Bytes;
use futures_util::Stream;

use super::HttpTransportError;

/// The body of an answer, as it arrives: `Send` on native targets, not
/// `Send` on wasm32 (see [`HttpTransport`](super::HttpTransport)).
#[cfg(not(target_arch = "wasm32"))]
pub type BodyStream = Pin<Box<dyn Stream<Item = Result<Bytes, HttpTransportError>> + Send>>;
/// The body of an answer, as it arrives: `Send` on native targets, not
/// `Send` on wasm32 (see [`HttpTransport`](super::HttpTransport)).
#[cfg(target_arch = "wasm32")]
pub type BodyStream = Pin<Box<dyn Stream<Item = Result<Bytes, HttpTransportError>>>>;

/// A body of one chunk; no chunk at all for an empty one.
pub(super) fn once(body: Bytes) -> BodyStream {
    let chunks = if body.is_empty() {
        None
    } else {
        Some(Ok(body))
    };
    Box::pin(futures_util::stream::iter(chunks))
}

/// The body of a request: in memory, or streamed as it is produced.
///
/// Every call the generated clients make today sends [`Self::Full`]: the
/// codec encodes a typed value whole. [`Self::Stream`] is there so that a
/// body produced piece by piece (an upload) reaches the transport without
/// being collected first, and so a transport handles both from the start.
#[non_exhaustive]
pub enum RequestBody {
    /// The exact bytes; empty for no body.
    Full(Bytes),
    /// The bytes as they are produced, read once.
    Stream(BodyStream),
}

impl RequestBody {
    /// The bytes, when the body is in memory.
    pub fn as_full(&self) -> Option<&Bytes> {
        match self {
            Self::Full(bytes) => Some(bytes),
            Self::Stream(_) => None,
        }
    }

    /// Whether this is an empty body in memory. A stream is never empty
    /// here: it is not known until it is read.
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Full(bytes) if bytes.is_empty())
    }

    /// The body as a stream, whichever form it has.
    pub fn into_stream(self) -> BodyStream {
        match self {
            Self::Full(bytes) => once(bytes),
            Self::Stream(stream) => stream,
        }
    }

    pub(super) fn try_clone(&self) -> Option<Self> {
        self.as_full().cloned().map(Self::Full)
    }
}

impl std::fmt::Debug for RequestBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Full(bytes) => f.debug_tuple("Full").field(&bytes.len()).finish(),
            Self::Stream(_) => f.write_str("Stream(..)"),
        }
    }
}
