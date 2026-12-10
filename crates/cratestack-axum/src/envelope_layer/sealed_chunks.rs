//! A sealed response in up to three chunks, so the payload the handler
//! produced is sent as it is (cratestack#1076).
//!
//! [`SealedChunks`] is what [`ServerEnvelope::seal_response_shared`] returns:
//! `head ‖ payload ‖ tail`, the middle chunk the handler's own `Bytes`, and
//! [`ChunkedBody`] sends them one after the other with an exact size, so
//! hyper still writes `Content-Length` and the layer sets it itself.
//!
//! [`ServerEnvelope::seal_response_shared`]: super::ServerEnvelope::seal_response_shared

use std::borrow::Cow;
use std::convert::Infallible;
use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};

use super::opened::Sealed;

/// A sealed message as `head ‖ payload ‖ tail` and the media type to send
/// it as. A chunk may be empty. `payload` is a handle on the bytes the
/// layer was given, not a copy of them.
#[derive(Clone, PartialEq, Eq)]
pub struct SealedChunks {
    head: Bytes,
    payload: Bytes,
    tail: Bytes,
    media_type: Cow<'static, str>,
}

impl SealedChunks {
    /// The message `head ‖ payload ‖ tail`, to be sent as `media_type`.
    pub fn new(
        head: Bytes,
        payload: Bytes,
        tail: Bytes,
        media_type: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            head,
            payload,
            tail,
            media_type: media_type.into(),
        }
    }

    /// The `Content-Type` to send the message as.
    pub fn media_type(&self) -> &str {
        &self.media_type
    }

    /// The message's length.
    pub fn len(&self) -> usize {
        self.head.len() + self.payload.len() + self.tail.len()
    }

    /// Whether the message is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The three chunks, in order.
    pub fn chunks(&self) -> [&Bytes; 3] {
        [&self.head, &self.payload, &self.tail]
    }

    pub(super) fn into_parts(self) -> (ChunkedBody, Cow<'static, str>) {
        (
            ChunkedBody::new([self.head, self.payload, self.tail]),
            self.media_type,
        )
    }
}

/// One chunk: the default for an envelope that seals into a single buffer.
impl From<Sealed> for SealedChunks {
    fn from(sealed: Sealed) -> Self {
        let (body, media_type) = sealed.into_parts();
        Self::new(Bytes::new(), body, Bytes::new(), media_type)
    }
}

impl fmt::Debug for SealedChunks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealedChunks")
            .field("head_len", &self.head.len())
            .field("payload_len", &self.payload.len())
            .field("tail_len", &self.tail.len())
            .field("media_type", &self.media_type)
            .finish()
    }
}

/// Three chunks as an HTTP body with an exact length. Empty chunks are
/// skipped, never sent as empty frames.
pub(super) struct ChunkedBody {
    chunks: [Bytes; 3],
    next: usize,
    remaining: u64,
}

impl ChunkedBody {
    pub(super) fn new(chunks: [Bytes; 3]) -> Self {
        let remaining = chunks.iter().map(|chunk| chunk.len() as u64).sum();
        Self {
            chunks,
            next: 0,
            remaining,
        }
    }
}

impl Body for ChunkedBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        while self.next < self.chunks.len() {
            let at = self.next;
            self.next += 1;
            let chunk = std::mem::take(&mut self.chunks[at]);
            if !chunk.is_empty() {
                self.remaining -= chunk.len() as u64;
                return Poll::Ready(Some(Ok(Frame::data(chunk))));
            }
        }
        Poll::Ready(None)
    }

    fn is_end_stream(&self) -> bool {
        self.remaining == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.remaining)
    }
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt;

    use super::*;

    async fn frames(body: ChunkedBody) -> Vec<Bytes> {
        let hint = body.size_hint().exact();
        let mut body = body;
        let mut out = Vec::new();
        while let Some(frame) = body.frame().await {
            out.push(frame.expect("infallible").into_data().expect("data"));
        }
        assert_eq!(hint, Some(out.iter().map(|c| c.len() as u64).sum()));
        out
    }

    #[tokio::test]
    async fn sends_the_chunks_in_order_with_an_exact_size() {
        let chunks = [
            Bytes::from_static(b"head"),
            Bytes::from_static(b"payload"),
            Bytes::from_static(b"tail"),
        ];
        let body = ChunkedBody::new(chunks.clone());
        assert_eq!(body.size_hint().exact(), Some(15));
        assert!(!body.is_end_stream());
        assert_eq!(frames(body).await, chunks);
    }

    #[tokio::test]
    async fn skips_empty_chunks_and_an_empty_body_ends_at_once() {
        let body = ChunkedBody::new([
            Bytes::from_static(b"h"),
            Bytes::new(),
            Bytes::from_static(b"t"),
        ]);
        assert_eq!(
            frames(body).await,
            [Bytes::from_static(b"h"), Bytes::from_static(b"t")]
        );
        let empty = ChunkedBody::new([Bytes::new(), Bytes::new(), Bytes::new()]);
        assert!(empty.is_end_stream());
        assert!(frames(empty).await.is_empty());
    }

    #[tokio::test]
    async fn the_middle_chunk_is_the_callers_allocation() {
        let payload = Bytes::from(vec![7u8; 4096]);
        let sent = frames(ChunkedBody::new([
            Bytes::from_static(b"h"),
            payload.clone(),
            Bytes::from_static(b"t"),
        ]))
        .await;
        assert_eq!(sent[1].as_ptr(), payload.as_ptr());
    }
}
