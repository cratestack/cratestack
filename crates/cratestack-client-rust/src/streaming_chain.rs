// -----------------------------------------------------------------------------
// Chain-mode stream consumption (ADR 0006 §6, cratestack#1009)
//
// A signed `@stream` answers as bare cbor-seq items and signed checkpoints.
// `ChainVerifier` (cratestack-cose) checks the chain; this file decides what
// the caller sees while it does, per `StreamConsumption`.
// -----------------------------------------------------------------------------

use bytes::Bytes;
use cratestack_core::CratestackError;
use cratestack_core::rpc::{RpcErrorBody, StreamFrameKind};
use cratestack_cose::{ChainEnd, ChainError, ChainFrame, ChainVerifier, Checkpoint};
use futures_util::{Stream, StreamExt};
use serde::de::DeserializeOwned;

use crate::envelope_error::EnvelopeError;
use crate::error::ClientError;
use crate::streaming::CborSeqChunkDecoder;

/// What a caller of a signed stream sees before the checkpoint that covers an
/// item has verified. The server writes a checkpoint every 64 items, 32 KiB
/// or 2 s by default (`StreamCadence::default` in `cratestack-core`), so the wait is bounded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamConsumption {
    /// An item is yielded only after the checkpoint that covers it verified.
    /// A stream that is tampered with, cut short or forged yields nothing
    /// from the interval it broke in. The default.
    #[default]
    Verified,
    /// An item is yielded as soon as it is decoded, authenticated or not. A
    /// verification failure surfaces as a terminal `Err` at the next failing
    /// checkpoint, or at the end of the body, and **every item yielded since
    /// the last checkpoint must then be treated as forged**: roll back
    /// whatever was done with them.
    Optimistic,
}

/// What [`StreamConsumption::Verified`] may hold waiting for a checkpoint
/// before the stream is refused: a server that never checkpoints must not
/// grow the buffer without bound. Four times the default cadence's bytes
/// would do; this is generous on purpose.
const MAX_UNVERIFIED_BYTES: usize = 16 * 1024 * 1024;

/// A signed stream in flight: its verifier and how it is consumed.
pub(crate) struct ChainStream {
    pub(crate) verifier: ChainVerifier,
    pub(crate) consumption: StreamConsumption,
    /// Told of each checkpoint a later request may resume from.
    pub(crate) tracker: Option<crate::streaming_chain_resume::ResumeTracker>,
}

/// Failures of the chain, as the client reports them. A rejected checkpoint
/// is the coarse [`EnvelopeError::Unverified`] (ADR 0006 §10); a body that
/// stopped early is [`EnvelopeError::StreamIncomplete`].
pub(crate) fn chain_error(error: ChainError) -> ClientError {
    match error {
        ChainError::Incomplete => EnvelopeError::StreamIncomplete,
        ChainError::Backend(detail) => EnvelopeError::Open(CratestackError::Internal(detail)),
        _ => EnvelopeError::Unverified,
    }
    .into()
}

fn decode_item<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ClientError> {
    cratestack_codec_cbor::check_depth(bytes, cratestack_codec_cbor::DEFAULT_MAX_DECODE_DEPTH)
        .map_err(|error| error.to_string())
        .and_then(|()| minicbor_serde::from_slice(bytes).map_err(|error| error.to_string()))
        .map_err(|error| {
            ClientError::Codec(CratestackError::Codec(format!(
                "decode cbor-seq item: {error}"
            )))
        })
}

/// The producer's signed failure, as the error its caller sees.
fn failed(body: &[u8]) -> ClientError {
    match minicbor_serde::from_slice::<RpcErrorBody>(body) {
        Ok(body) => ClientError::InvalidResponse(format!(
            "signed stream failed: {}: {}",
            body.code, body.message
        )),
        Err(_) => ClientError::InvalidResponse("signed stream failed".to_owned()),
    }
}

impl ChainStream {
    /// Drive `chunks` (the body as it arrives) through the verifier into
    /// `tx`. Ends after sending one terminal `Err`, or after the terminal
    /// checkpoint verified and the body ended.
    pub(crate) async fn pump<S, T, E, F>(
        mut self,
        mut chunks: S,
        tx: tokio::sync::mpsc::Sender<Result<T, E>>,
        convert_error: F,
    ) where
        S: Stream<Item = Result<Bytes, ClientError>> + Unpin,
        T: DeserializeOwned + Send + 'static,
        E: Send + 'static,
        F: Fn(ClientError) -> E + Send + 'static,
    {
        let mut decoder = CborSeqChunkDecoder::new();
        let mut held: Vec<T> = Vec::new();
        let mut held_bytes = 0usize;
        while let Some(chunk) = chunks.next().await {
            let frames = match chunk
                .and_then(|chunk| decoder.feed_frames(&chunk).map_err(ClientError::Codec))
            {
                Ok(frames) => frames,
                Err(error) => return send_err(&tx, convert_error(error)).await,
            };
            for (kind, bytes) in frames {
                let framed = self.verifier.frame(&bytes).await;
                match (framed, kind) {
                    (Err(error), _) => {
                        return send_err(&tx, convert_error(chain_error(error))).await;
                    }
                    (Ok(ChainFrame::Item), StreamFrameKind::Item) => {
                        let item = match decode_item::<T>(&bytes) {
                            Ok(item) => item,
                            Err(error) => return send_err(&tx, convert_error(error)).await,
                        };
                        if self.consumption == StreamConsumption::Optimistic {
                            if tx.send(Ok(item)).await.is_err() {
                                return;
                            }
                            continue;
                        }
                        held_bytes += bytes.len();
                        if held_bytes > MAX_UNVERIFIED_BYTES {
                            let error = ClientError::InvalidResponse(
                                "signed stream sent too much without a checkpoint".to_owned(),
                            );
                            return send_err(&tx, convert_error(error)).await;
                        }
                        held.push(item);
                    }
                    (Ok(ChainFrame::Checkpoint(checkpoint)), _) => {
                        held_bytes = 0;
                        for item in held.drain(..) {
                            if tx.send(Ok(item)).await.is_err() {
                                return;
                            }
                        }
                        // After the items it covers were handed over.
                        if let (Some(tracker), Some(kept)) =
                            (&self.tracker, self.verifier.resume_checkpoint())
                        {
                            tracker.record(kept);
                        }
                        if let Checkpoint::Terminal {
                            end: ChainEnd::Failed(body),
                            ..
                        } = checkpoint
                        {
                            return send_err(&tx, convert_error(failed(&body))).await;
                        }
                    }
                    // The verifier and the framer classify by the same rule.
                    (Ok(ChainFrame::Item), _) => {
                        return send_err(&tx, convert_error(EnvelopeError::Unverified.into()))
                            .await;
                    }
                }
            }
        }
        // Bytes of a half item are bytes after the last frame: a cut body.
        let ended = match decoder.pending_len() {
            0 => self.verifier.finish(),
            _ => Err(ChainError::Incomplete),
        };
        if let Err(error) = ended {
            send_err(&tx, convert_error(chain_error(error))).await;
        }
    }
}

async fn send_err<T, E>(tx: &tokio::sync::mpsc::Sender<Result<T, E>>, error: E) {
    let _ = tx.send(Err(error)).await;
}

#[cfg(test)]
#[path = "streaming_chain_tests.rs"]
mod tests;
