//! Chain mode on the wire (ADR 0006 §6, cratestack#1008): the body of a signed
//! stream. The handler's cbor-seq body is read item by item, every item is
//! handed to the envelope's sealer and written exactly as it came, a
//! checkpoint follows when the cadence says, and the body always ends in the
//! sealer's terminal checkpoint.
//!
//! - The handler's unsigned `Tag(48900, RpcErrorBody)` sentinel is **replaced**
//!   by a terminal checkpoint carrying the same body, so a forged error is
//!   detectable.
//! - Anything that ends the inner body early (a read error, half an item, an
//!   item that is not CBOR or that leads with the checkpoint tag) also ends in
//!   a signed terminal checkpoint carrying an error, never in a bare cut.
//! - Only when signing itself fails is there no terminal checkpoint: the body
//!   just ends, and a verifier reports it `Incomplete`. Signing nothing is the
//!   only honest answer when the signer is the thing that broke.
//! - A slow producer still gets its items covered: `interval` after the first
//!   item not yet covered, the layer asks for a checkpoint.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::pin::Pin;
use std::time::Duration;

use axum::body::{Body, BodyDataStream, Bytes};
use bytes::BytesMut;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::rpc::RpcErrorBody;
use cratestack_core::{CratestackCodec, CratestackError, StreamEnd, StreamSealer};
use futures_util::stream::{self, Stream, StreamExt};
use tokio::time::{Instant, timeout_at};

use super::frames::{Frame, Kind, MAX_ITEM_BYTES, classify, next_item};
use super::resume::Feed;

mod ending;

/// The body of a chain-mode response over the handler's `inner` body.
pub(super) fn chain_body(
    inner: Body,
    sealer: Box<dyn StreamSealer>,
    interval: Duration,
    feed: Option<Feed>,
    eager: bool,
) -> Body {
    let state = Chain {
        source: Box::pin(inner.into_data_stream()),
        buffer: BytesMut::new(),
        sealer: Some(sealer),
        out: VecDeque::new(),
        due: None,
        interval,
        feed,
        eager,
        done: false,
    };
    Body::from_stream(frames(state))
}

fn frames(state: Chain) -> impl Stream<Item = Result<Bytes, Infallible>> + Send {
    stream::unfold(state, |mut state| async move {
        state.next_frame().await.map(|bytes| (Ok(bytes), state))
    })
}

struct Chain {
    source: Pin<Box<BodyDataStream>>,
    buffer: BytesMut,
    /// `None` once the stream ended or signing failed.
    sealer: Option<Box<dyn StreamSealer>>,
    /// Frames sealed and not yet sent.
    out: VecDeque<Bytes>,
    /// When the first item without a checkpoint is due one.
    due: Option<Instant>,
    interval: Duration,
    /// Cursors for a resumable stream's checkpoints.
    feed: Option<Feed>,
    /// Checkpoint the first item at once (a subscription's `ready` frame).
    eager: bool,
    done: bool,
}

impl Chain {
    async fn next_frame(&mut self) -> Option<Bytes> {
        loop {
            if let Some(frame) = self.out.pop_front() {
                return Some(frame);
            }
            if self.done {
                return None;
            }
            match next_item(&mut self.buffer) {
                Frame::Item(item) => self.item(item).await,
                Frame::Malformed => self.end_failed("the response stream is not CBOR").await,
                Frame::Incomplete => self.read().await,
            }
        }
    }

    async fn read(&mut self) {
        let next = match self.due {
            Some(at) => timeout_at(at, self.source.next()).await,
            None => Ok(self.source.next().await),
        };
        match next {
            Err(_) => self.tick().await,
            Ok(Some(Ok(chunk))) => {
                self.buffer.extend_from_slice(&chunk);
                if self.buffer.len() > MAX_ITEM_BYTES {
                    self.end_failed("a stream item is too large").await;
                }
            }
            Ok(Some(Err(_))) => self.end_failed("the response stream failed").await,
            Ok(None) if self.buffer.is_empty() => self.end(StreamEnd::Complete).await,
            Ok(None) => {
                self.end_failed("the response stream ended inside an item")
                    .await
            }
        }
    }

    async fn item(&mut self, item: Bytes) {
        match classify(&item) {
            Kind::ErrorSentinel(body) => {
                let body = CborCodec.decode::<RpcErrorBody>(body).unwrap_or_else(|_| {
                    RpcErrorBody::from_cratestack(&CratestackError::Internal(
                        "the stream failed".to_owned(),
                    ))
                });
                self.end(StreamEnd::Failed(body)).await;
            }
            Kind::CheckpointLookalike => {
                self.end_failed("a stream item may not lead with the checkpoint tag")
                    .await;
            }
            Kind::Data => {
                let Some(sealer) = self.sealer.as_mut() else {
                    return;
                };
                if let Some(feed) = &self.feed {
                    feed.note(sealer.as_mut(), &item);
                }
                match sealer.seal_item(item).await {
                    Ok(sealed) => {
                        self.out.push_back(sealed.item);
                        let mut checkpoint = sealed.checkpoint;
                        if std::mem::take(&mut self.eager) && checkpoint.is_none() {
                            match sealer.checkpoint_now().await {
                                Ok(now) => checkpoint = now,
                                Err(error) => return self.abandon(&error),
                            }
                        }
                        match checkpoint {
                            Some(checkpoint) => {
                                self.out.push_back(checkpoint);
                                self.due = None;
                            }
                            None => {
                                self.due
                                    .get_or_insert_with(|| Instant::now() + self.interval);
                            }
                        }
                    }
                    Err(error) => self.abandon(&error),
                }
            }
        }
    }
}
