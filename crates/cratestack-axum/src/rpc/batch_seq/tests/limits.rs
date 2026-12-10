//! The streamed batch's limits and its refusals: item cap, byte cap, and
//! truncated, malformed and non-request items.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use cratestack_core::BATCH_MAX_ITEMS;
use http_body_util::Limited;

use super::{chunked, frames, request, run};

#[tokio::test]
async fn the_frame_after_the_item_cap_is_refused_and_not_dispatched() {
    let calls = Arc::new(AtomicUsize::new(0));
    let answer = run(
        chunked(&frames(BATCH_MAX_ITEMS as u64 + 1), 4096),
        calls.clone(),
    )
    .await;
    assert_eq!(answer.frames.len(), BATCH_MAX_ITEMS);
    assert_eq!(calls.load(Ordering::SeqCst), BATCH_MAX_ITEMS);
    let error = answer.error.expect("terminal error");
    assert_eq!(error.code, "invalid_argument");
    assert!(
        error.message.contains("maximum of 1000"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn exactly_the_item_cap_is_accepted() {
    let answer = run(
        chunked(&frames(BATCH_MAX_ITEMS as u64), 4096),
        Arc::new(AtomicUsize::new(0)),
    )
    .await;
    assert_eq!(answer.frames.len(), BATCH_MAX_ITEMS);
    assert!(answer.error.is_none());
}

#[tokio::test]
async fn a_stream_past_the_byte_limit_is_cut_off_with_a_typed_error() {
    let one = request(0, "procedure.echo").len();
    let body = frames(50);
    // Room for about ten frames: chunks of one frame, so the cut is exact.
    let limited = Body::new(Limited::new(chunked(&body, one), one * 10 + one / 2));
    let calls = Arc::new(AtomicUsize::new(0));
    let answer = run(limited, calls.clone()).await;
    assert_eq!(
        answer.frames.len(),
        10,
        "frames wholly inside the limit stand"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        10,
        "nothing after the cut is dispatched"
    );
    let error = answer.error.expect("terminal error");
    assert_eq!(error.code, "invalid_argument");
    assert!(error.message.contains("size limit"), "{}", error.message);
}

#[tokio::test]
async fn a_truncated_final_item_is_refused_after_the_complete_ones() {
    let mut body = frames(2);
    let last = request(9, "procedure.echo");
    body.extend(&last[..last.len() - 3]);
    let answer = run(chunked(&body, 5), Arc::new(AtomicUsize::new(0))).await;
    assert_eq!(answer.frames.len(), 2);
    let error = answer.error.expect("terminal error");
    assert!(
        error.message.contains("ends inside an item"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn garbage_after_valid_frames_answers_them_first_whatever_the_chunking() {
    for garbage in [vec![0xff], vec![0x1c], vec![0x5f, 0x01]] {
        let mut body = frames(2);
        body.extend(&garbage);
        for size in [1, body.len()] {
            let answer = run(chunked(&body, size), Arc::new(AtomicUsize::new(0))).await;
            assert_eq!(answer.frames.len(), 2, "{garbage:02x?} chunk {size}");
            let error = answer.error.expect("terminal error");
            assert_eq!(error.message, "malformed cbor-seq batch body");
        }
    }
}

#[tokio::test]
async fn an_item_that_is_not_a_request_ends_the_stream() {
    let mut body = frames(1);
    body.extend([0x01]); // the integer 1: valid CBOR, no `id`/`op`
    body.extend(request(5, "procedure.echo"));
    let calls = Arc::new(AtomicUsize::new(0));
    let answer = run(chunked(&body, 3), calls.clone()).await;
    assert_eq!(answer.frames.len(), 1);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the item after it is not dispatched"
    );
    let error = answer.error.expect("terminal error");
    assert!(
        error.message.contains("batch item 2 is not an RpcRequest"),
        "{}",
        error.message
    );
}
