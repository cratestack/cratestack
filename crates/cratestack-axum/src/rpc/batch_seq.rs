//! `application/cbor-seq` request bodies on `POST /rpc/batch`
//! (cratestack#1000, ADR 0005 amendment "the cbor-seq batch upload").
//!
//! The body is a CBOR sequence of `RpcRequest` items. Each item is
//! dispatched as soon as it is complete, and its `RpcResponseFrame` is
//! written to a cbor-seq response before the next item is read, so the
//! server never holds more than one frame and the chunk it arrived in.
//! A failure of the stream itself (malformed or truncated CBOR, an item
//! that is not an `RpcRequest`, more than `BATCH_MAX_ITEMS` items, a body
//! over the router's size limit) ends the response with the in-band
//! `Tag(48900, RpcErrorBody)` item every cbor-seq response already uses.
//! Frames answered before it stand; none after it was dispatched.

use std::future::Future;

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use cratestack_codec_cbor::CborCodec;
use cratestack_core::rpc::{RpcRequest, RpcResponseFrame};
use cratestack_core::{CratestackCodec, CratestackError};
use futures_util::stream::{self, Stream};

use crate::transport::{CBOR_SEQUENCE_CONTENT_TYPE, HttpTransport};

use self::reader::FrameReader;

mod reader;
#[cfg(test)]
mod tests;

const CBOR: &str = "application/cbor";

/// Whether the request's `Content-Type` is `application/cbor-seq`
/// (parameters ignored, case-insensitive): the streamed batch form.
pub fn is_cbor_seq_batch(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| {
            media
                .trim()
                .eq_ignore_ascii_case(CBOR_SEQUENCE_CONTENT_TYPE)
        })
}

/// The headers each frame is dispatched with: the batch's own, with the
/// body and reply types set to plain CBOR, which is what a unary call
/// carries. A frame's dispatch re-encodes its input and decodes its output
/// by `Content-Type`, and `application/cbor-seq` names neither.
pub fn cbor_frame_headers(headers: &HeaderMap) -> HeaderMap {
    let mut frame = headers.clone();
    let cbor = HeaderValue::from_static(CBOR);
    frame.insert(header::CONTENT_TYPE, cbor.clone());
    frame.insert(header::ACCEPT, cbor);
    frame
}

/// Serve a cbor-seq batch: read `body` incrementally, hand every
/// `RpcRequest` to `dispatch` as it completes, and stream the frames it
/// returns. `dispatch` is the same per-frame function the array form
/// calls, so a frame behaves identically in both.
///
/// The `Err` is a refusal before any byte of the body is read (the router
/// has no CBOR codec), answered like any other pre-dispatch refusal.
pub fn serve_cbor_seq_batch<C, D, F>(
    codec: &C,
    body: Body,
    dispatch: D,
) -> Result<Response, CratestackError>
where
    C: HttpTransport,
    D: FnMut(RpcRequest) -> F + Send + 'static,
    F: Future<Output = RpcResponseFrame> + Send + 'static,
{
    if !codec.can_encode(CBOR) || !codec.can_encode(CBOR_SEQUENCE_CONTENT_TYPE) {
        return Err(CratestackError::UnsupportedMediaType(format!(
            "this router has no CBOR codec, so it cannot serve {CBOR_SEQUENCE_CONTENT_TYPE}"
        )));
    }
    let frames = answered_frames(FrameReader::new(body), dispatch);
    let mut response =
        crate::transport::encode_cbor_sequence_stream_response(CborCodec, StatusCode::OK, frames)?;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(CBOR_SEQUENCE_CONTENT_TYPE),
    );
    Ok(response)
}

/// One answer per request item, in order, then (on a stream failure) the
/// `Err` the response encoder turns into the terminal error item.
fn answered_frames<D, F>(
    reader: FrameReader,
    dispatch: D,
) -> impl Stream<Item = Result<RpcResponseFrame, CratestackError>> + Send + 'static
where
    D: FnMut(RpcRequest) -> F + Send + 'static,
    F: Future<Output = RpcResponseFrame> + Send + 'static,
{
    stream::unfold(
        (reader, dispatch, 0usize),
        |(mut reader, mut dispatch, position)| async move {
            let item = match reader.next_item().await? {
                Ok(item) => item,
                Err(error) => return Some((Err(error), (reader, dispatch, position))),
            };
            let position = position + 1;
            match CborCodec.decode::<RpcRequest>(&item) {
                Ok(request) => {
                    let frame = dispatch(request).await;
                    Some((Ok(frame), (reader, dispatch, position)))
                }
                Err(error) => {
                    let error = CratestackError::BadRequest(format!(
                        "batch item {position} is not an RpcRequest: {}",
                        error.public_message()
                    ));
                    Some((Err(error), (reader, dispatch, position)))
                }
            }
        },
    )
}
