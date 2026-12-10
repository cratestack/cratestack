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
