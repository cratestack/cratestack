//! The streamed batch against a fake per-frame dispatch: incremental
//! dispatch, the item and byte limits, malformed / truncated / trailing
//! garbage bodies, and that a frame's `Content-Type` reads as cbor-seq.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::{Body, Bytes};
use axum::http::{StatusCode, header};
use cratestack_codec_cbor::{CborCodec, CborSeqChunkDecoder};
use cratestack_codec_json::JsonCodec;
use cratestack_core::CratestackCodec;
use cratestack_core::rpc::{RpcErrorBody, RpcFrameValue, RpcRequest, RpcResponseFrame};
use futures_util::stream;
use http_body_util::BodyExt;

use super::serve_cbor_seq_batch;
use crate::codec::CodecSet;

mod limits;
mod negotiation;

const ERROR_TAG_PREFIX: [u8; 3] = [0xd9, 0xbf, 0x04];

pub(super) fn request(id: u64, op: &str) -> Vec<u8> {
    let frame = RpcRequest {
        id,
        op: op.to_owned(),
        input: RpcFrameValue::from(serde_json::json!({ "n": id })),
        idem: None,
    };
    CborCodec.encode(&frame).expect("encode frame")
}

pub(super) fn frames(count: u64) -> Vec<u8> {
    (0..count)
        .flat_map(|id| request(id, "procedure.echo"))
        .collect()
}

pub(super) fn chunked(bytes: &[u8], size: usize) -> Body {
    let chunks: Vec<Result<Bytes, Infallible>> = bytes
        .chunks(size.max(1))
        .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
        .collect();
    Body::from_stream(stream::iter(chunks))
}

/// The answer to every item: `output` echoes the input, `op` `fail` errors.
fn echo(
    calls: Arc<AtomicUsize>,
) -> impl FnMut(RpcRequest) -> std::future::Ready<RpcResponseFrame> + Send + 'static {
    move |frame| {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(if frame.op == "fail" {
            RpcResponseFrame::err(
                frame.id,
                &cratestack_core::CratestackError::NotFound("x".into()),
            )
        } else {
            RpcResponseFrame::ok(frame.id, frame.input)
        })
    }
}

pub(super) struct Answer {
    pub(super) frames: Vec<RpcResponseFrame>,
    pub(super) error: Option<RpcErrorBody>,
}

pub(super) async fn run(body: Body, calls: Arc<AtomicUsize>) -> Answer {
    let codec = CodecSet::new(CborCodec, JsonCodec);
    let response = serve_cbor_seq_batch(&codec, body, echo(calls)).expect("served");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/cbor-seq"
    );
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let items = CborSeqChunkDecoder::new()
        .feed_chunk(&bytes)
        .expect("the response is well-formed cbor-seq");
    let mut answer = Answer {
        frames: Vec::new(),
        error: None,
    };
    for (index, item) in items.iter().enumerate() {
        if item.starts_with(&ERROR_TAG_PREFIX) {
            assert_eq!(index, items.len() - 1, "the error item is the last");
            answer.error = Some(CborCodec.decode(&item[3..]).expect("RpcErrorBody"));
        } else {
            answer
                .frames
                .push(CborCodec.decode(item).expect("RpcResponseFrame"));
        }
    }
    answer
}

#[tokio::test]
async fn every_frame_is_answered_in_order_however_the_body_is_chunked() {
    let body = frames(5);
    for size in [1, 7, body.len()] {
        let calls = Arc::new(AtomicUsize::new(0));
        let answer = run(chunked(&body, size), calls.clone()).await;
        let ids: Vec<u64> = answer.frames.iter().map(|f| f.id).collect();
        assert_eq!(ids, [0, 1, 2, 3, 4], "chunk size {size}");
        assert!(answer.error.is_none(), "chunk size {size}");
        assert_eq!(calls.load(Ordering::SeqCst), 5);
    }
}

#[tokio::test]
async fn a_failing_frame_fails_only_itself() {
    let mut body = request(1, "procedure.echo");
    body.extend(request(2, "fail"));
    body.extend(request(3, "procedure.echo"));
    let answer = run(chunked(&body, 9), Arc::new(AtomicUsize::new(0))).await;
    assert_eq!(answer.frames.len(), 3);
    assert!(answer.frames[0].error.is_none() && answer.frames[2].error.is_none());
    assert_eq!(
        answer.frames[1].error.as_ref().expect("error").code,
        "not_found"
    );
    assert!(answer.error.is_none());
}

#[tokio::test]
async fn an_empty_body_is_an_empty_batch() {
    let answer = run(Body::empty(), Arc::new(AtomicUsize::new(0))).await;
    assert!(answer.frames.is_empty() && answer.error.is_none());
}

#[tokio::test]
async fn a_frame_is_answered_before_the_rest_of_the_body_has_arrived() {
    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Bytes>(4);
    let source =
        stream::poll_fn(move |cx| receiver.poll_recv(cx).map(|c| c.map(Ok::<_, Infallible>)));
    let codec = CodecSet::new(CborCodec, JsonCodec);
    let calls = Arc::new(AtomicUsize::new(0));
    let response = serve_cbor_seq_batch(&codec, Body::from_stream(source), echo(calls.clone()))
        .expect("served");
    let mut body = response.into_body();

    sender
        .send(Bytes::from(request(7, "procedure.echo")))
        .await
        .expect("send");
    // The sender is still open: the answer must come without the body ending.
    let first = body
        .frame()
        .await
        .expect("a frame")
        .expect("ok")
        .into_data()
        .expect("data");
    let items = CborSeqChunkDecoder::new()
        .feed_chunk(&first)
        .expect("cbor-seq");
    let frame: RpcResponseFrame = CborCodec.decode(&items[0]).expect("frame");
    assert_eq!(frame.id, 7);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    drop(sender);
    assert!(
        body.frame().await.is_none(),
        "the response ends with the request"
    );
}
