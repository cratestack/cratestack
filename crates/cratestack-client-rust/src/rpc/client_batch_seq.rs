//! `POST /rpc/batch` with an `application/cbor-seq` body (cratestack#1000,
//! ADR 0005 amendment "the cbor-seq batch upload"): the frames go up as one
//! CBOR item each, and the answers come back as they are produced.
//!
//! The upload is built from the whole `requests` slice and sent as one body;
//! what is incremental is the server's reading and the answers read here.
//! An application that produces frames over time can keep calling this with
//! smaller slices or drive the endpoint itself. The request is signed over
//! the body it carries; the server authenticates before the body has
//! arrived, against an empty one, so a body-hash-bound authorizer refuses a
//! streamed batch rather than accept a signature that covers no frame.

use cratestack_codec_cbor::{CborCodec, CborSeqChunkDecoder};
use cratestack_core::CratestackCodec;
use cratestack_core::rpc::{RPC_BATCH_PATH, RpcErrorBody, RpcRequest, RpcResponseFrame};
use futures_util::StreamExt;
use reqwest::{Method, StatusCode};

use crate::client::RouteRef;
use crate::codec::{CBOR_SEQUENCE_CONTENT_TYPE, HttpClientCodec};
use crate::error::ClientError;
use crate::rpc::client::RpcClient;
use crate::rpc::error::{RpcClientError, RpcRemoteError, RpcStream, client_error_to_rpc};

/// Tag of the in-band error item that ends a failed cbor-seq response.
const STREAM_ERROR_TAG: [u8; 3] = [0xd9, 0xbf, 0x04];

/// What a cbor-seq batch answered: every frame, and the error that ended the
/// stream early (the item or byte limit, a malformed body) if one did.
/// Frames answered before it are valid; none after it was dispatched.
#[derive(Debug)]
pub struct BatchSeqOutcome {
    pub frames: Vec<RpcResponseFrame>,
    pub stream_error: Option<RpcErrorBody>,
}

impl<C> RpcClient<C>
where
    C: HttpClientCodec + Clone,
{
    /// The cbor-seq body for `requests`: each frame as one CBOR item.
    pub fn batch_seq_body(requests: &[RpcRequest]) -> Result<Vec<u8>, RpcClientError> {
        let mut body = Vec::new();
        for request in requests {
            body.extend(CborCodec.encode(request).map_err(RpcClientError::Codec)?);
        }
        Ok(body)
    }

    /// Send `requests` as a cbor-seq batch and collect the answer.
    pub async fn batch_cbor_seq(
        &self,
        requests: &[RpcRequest],
    ) -> Result<BatchSeqOutcome, RpcClientError> {
        let mut answers = self.batch_cbor_seq_streaming(requests).await?;
        let mut outcome = BatchSeqOutcome {
            frames: Vec::new(),
            stream_error: None,
        };
        while let Some(item) = answers.recv().await {
            match item {
                Ok(frame) => outcome.frames.push(frame),
                Err(RpcClientError::Remote(RpcRemoteError { body, .. })) => {
                    outcome.stream_error = Some(body);
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(outcome)
    }

    /// [`batch_cbor_seq`](Self::batch_cbor_seq), each answer as it arrives.
    /// An error that ends the stream is the last item, an
    /// [`RpcClientError::Remote`] carrying the server's `RpcErrorBody`; a
    /// response that stops mid-item is an `InvalidResponse`.
    pub async fn batch_cbor_seq_streaming(
        &self,
        requests: &[RpcRequest],
    ) -> Result<RpcStream<RpcResponseFrame>, RpcClientError> {
        let body = Self::batch_seq_body(requests)?;
        let (response, _) = self
            .inner
            .at(RouteRef::rpc("batch"))
            .request_streamed_as(
                Method::POST,
                RPC_BATCH_PATH,
                Some(body),
                None,
                &[],
                CBOR_SEQUENCE_CONTENT_TYPE,
                false,
                Some(CBOR_SEQUENCE_CONTENT_TYPE),
            )
            .await
            .map_err(client_error_to_rpc)?;
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        crate::task::spawn(async move {
            let mut bytes = response.bytes_stream();
            let mut scanner = CborSeqChunkDecoder::new();
            while let Some(chunk) = bytes.next().await {
                let items = match chunk.map_err(client_error_to_rpc).and_then(|chunk| {
                    scanner
                        .feed_chunk(&chunk)
                        .map_err(|e| client_error_to_rpc(ClientError::Codec(e)))
                }) {
                    Ok(items) => items,
                    Err(error) => return drop(tx.send(Err(error)).await),
                };
                for item in items {
                    if let Some(error) = item.strip_prefix(&STREAM_ERROR_TAG[..]) {
                        let error = CborCodec.decode::<RpcErrorBody>(error).map_or_else(
                            RpcClientError::Codec,
                            |body| {
                                RpcClientError::Remote(RpcRemoteError {
                                    status: StatusCode::OK,
                                    body,
                                    challenges: Default::default(),
                                })
                            },
                        );
                        return drop(tx.send(Err(error)).await);
                    }
                    let sent = CborCodec
                        .decode::<RpcResponseFrame>(&item)
                        .map_err(RpcClientError::Codec);
                    if tx.send(sent).await.is_err() {
                        return;
                    }
                }
            }
            if scanner.pending_len() > 0 {
                let error = RpcClientError::InvalidResponse(format!(
                    "batch response ended inside an item ({} bytes pending)",
                    scanner.pending_len()
                ));
                let _ = tx.send(Err(error)).await;
            }
        });
        Ok(rx)
    }
}
