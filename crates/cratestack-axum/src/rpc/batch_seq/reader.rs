//! The incremental half of a cbor-seq batch: request body in, one complete
//! CBOR item at a time out, with the limits enforced as the bytes arrive.

use std::collections::VecDeque;
use std::error::Error as _;
use std::pin::Pin;

use axum::body::{Body, BodyDataStream};
use cratestack_codec_cbor::CborSeqChunkDecoder;
use cratestack_core::{BATCH_MAX_ITEMS, CratestackError};
use futures_util::StreamExt;
use http_body_util::LengthLimitError;

pub(super) struct FrameReader {
    body: Pin<Box<BodyDataStream>>,
    scanner: CborSeqChunkDecoder,
    /// Complete items found in a chunk and not yet handed out.
    ready: VecDeque<Vec<u8>>,
    /// A framing error found after `ready`'s items: handed out behind them.
    failure: Option<CratestackError>,
    handed_out: usize,
    done: bool,
}

impl FrameReader {
    /// `body` is the request body limited by the router's `DefaultBodyLimit`.
    pub(super) fn new(body: Body) -> Self {
        Self {
            body: Box::pin(body.into_data_stream()),
            scanner: CborSeqChunkDecoder::new(),
            ready: VecDeque::new(),
            failure: None,
            handed_out: 0,
            done: false,
        }
    }

    /// The next whole item, `Some(Err(..))` once when the stream is refused
    /// (and `None` after it), `None` at a clean end.
    pub(super) async fn next_item(&mut self) -> Option<Result<Vec<u8>, CratestackError>> {
        loop {
            if let Some(item) = self.ready.pop_front() {
                if self.handed_out >= BATCH_MAX_ITEMS {
                    self.done = true;
                    self.ready.clear();
                    self.failure = None;
                    return Some(Err(CratestackError::Validation(format!(
                        "batch exceeds maximum of {BATCH_MAX_ITEMS} items"
                    ))));
                }
                self.handed_out += 1;
                return Some(Ok(item));
            }
            if let Some(error) = self.failure.take() {
                self.done = true;
                return Some(Err(error));
            }
            if self.done {
                return None;
            }
            match self.body.next().await {
                Some(Ok(chunk)) => {
                    let (items, failure) = self.scanner.feed_chunk_partial(&chunk);
                    self.ready.extend(items);
                    self.failure = failure.map(|_| {
                        CratestackError::BadRequest("malformed cbor-seq batch body".to_owned())
                    });
                }
                Some(Err(error)) => {
                    self.done = true;
                    return Some(Err(body_error(&error)));
                }
                None => {
                    self.done = true;
                    if self.scanner.pending_len() > 0 {
                        return Some(Err(CratestackError::BadRequest(format!(
                            "cbor-seq batch body ends inside an item ({} bytes pending)",
                            self.scanner.pending_len()
                        ))));
                    }
                }
            }
        }
    }
}

/// A body read failure: the size limit is a typed `validation` error, any
/// other (the client went away mid-body) a plain bad request.
fn body_error(error: &axum::Error) -> CratestackError {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = error.source();
    while let Some(inner) = cause {
        if inner.downcast_ref::<LengthLimitError>().is_some() {
            return CratestackError::Validation(
                "batch body exceeds the request size limit".to_owned(),
            );
        }
        cause = inner.source();
    }
    CratestackError::BadRequest("cbor-seq batch body could not be read".to_owned())
}
