//! Boundary scanner for CBOR sequences (RFC 8742): top-level CBOR items
//! written back to back with no outer framing. HTTP streaming responses
//! (`application/cbor-seq`) and WebTransport subscription streams both
//! carry this shape, which is why the scanner lives here and not in a
//! client or server crate.

use cratestack_core::CratestackError;
use cratestack_core::rpc::StreamFrameKind;

use crate::depth::check_depth;

/// Nesting levels a sequence item may have; the TypeScript and Dart framers
/// enforce the same 256 (`conformance/cbor-seq/nesting-*`).
const MAX_ITEM_DEPTH: usize = 256;

/// Stateful boundary scanner for `application/cbor-seq` streams. Bytes
/// arrive in arbitrary chunks; this type buffers them and emits the
/// byte ranges of any complete top-level CBOR items observed so far.
/// The CBOR-level parse uses `minicbor::Decoder::skip` for boundary
/// detection (cheap, doesn't allocate); the per-item serde decode
/// happens at the caller's leisure on each returned slice.
///
/// Exposed publicly so callers that read the bytes themselves — e.g. apps
/// that run the HTTP request themselves (dio in Flutter, `fetch` in Wasm,
/// platform networking on iOS/Android) — can reuse the
/// boundary-detection logic without re-implementing it.
pub struct CborSeqChunkDecoder {
    buffer: Vec<u8>,
}

impl CborSeqChunkDecoder {
    pub fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    /// Append `chunk` to the internal buffer and return the bytes of
    /// every complete top-level CBOR item now in it. Drains those bytes
    /// from the buffer; any trailing bytes that don't yet form a
    /// complete item stay buffered for the next call.
    ///
    /// On a framing error the items found before it are dropped with the
    /// `Err`; a caller that must act on them (a server answering the
    /// frames that arrived before the garbage) uses
    /// [`feed_chunk_partial`](Self::feed_chunk_partial).
    pub fn feed_chunk(&mut self, chunk: &[u8]) -> Result<Vec<Vec<u8>>, CratestackError> {
        match self.feed_chunk_partial(chunk) {
            (items, None) => Ok(items),
            (_, Some(error)) => Err(error),
        }
    }

    /// [`feed_chunk`](Self::feed_chunk) that keeps what it found: the
    /// complete items before a framing error come back with the error, so
    /// the outcome does not depend on how the bytes were chunked. After an
    /// error the decoder is spent and must not be fed again.
    pub fn feed_chunk_partial(&mut self, chunk: &[u8]) -> (Vec<Vec<u8>>, Option<CratestackError>) {
        self.buffer.extend_from_slice(chunk);
        let mut items: Vec<Vec<u8>> = Vec::new();
        let mut consumed = 0;
        let mut failure = None;
        loop {
            let remaining = &self.buffer[consumed..];
            if remaining.is_empty() {
                break;
            }
            if let Err(error) = check_depth(remaining, MAX_ITEM_DEPTH) {
                failure = Some(error);
                break;
            }
            let mut decoder = minicbor::decode::Decoder::new(remaining);
            match decoder.skip() {
                Ok(()) => {
                    let item_len = decoder.position();
                    if item_len == 0 {
                        failure = Some(CratestackError::Codec(
                            "cbor-seq decoder made no progress".to_owned(),
                        ));
                        break;
                    }
                    items.push(remaining[..item_len].to_vec());
                    consumed += item_len;
                }
                Err(error) if error.is_end_of_input() => {
                    // Truncated final item — wait for the next chunk.
                    break;
                }
                Err(error) => {
                    failure = Some(CratestackError::Codec(format!(
                        "cbor-seq decode failed: {error}",
                    )));
                    break;
                }
            }
        }
        if consumed > 0 {
            self.buffer.drain(..consumed);
        }
        (items, failure)
    }

    /// [`feed_chunk`](Self::feed_chunk), each item classified: a data item,
    /// the unsigned `Tag(48900)` error sentinel, or a `Tag(48901)` chain
    /// checkpoint (ADR 0006 §6). A checkpoint is never a data item. This
    /// only frames and classifies; verifying a chain is
    /// `cratestack_cose::ChainVerifier`'s.
    pub fn feed_frames(
        &mut self,
        chunk: &[u8],
    ) -> Result<Vec<(StreamFrameKind, Vec<u8>)>, CratestackError> {
        Ok(self
            .feed_chunk(chunk)?
            .into_iter()
            .map(|frame| (StreamFrameKind::of(&frame), frame))
            .collect())
    }

    /// Bytes currently buffered (waiting for frame completion). After
    /// the upstream stream closes, a non-zero value here indicates a
    /// truncated final frame — the server hung up mid-item.
    pub fn pending_len(&self) -> usize {
        self.buffer.len()
    }
}

impl Default for CborSeqChunkDecoder {
    fn default() -> Self {
        Self::new()
    }
}
