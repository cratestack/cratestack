//! What a consumer sees while a body is still arriving, per mode.

use std::time::Duration;

use bytes::Bytes;
use futures_util::stream;

use super::*;

#[tokio::test]
async fn verified_releases_an_item_only_after_its_checkpoint() {
    let frames = good().await;
    let verifier = client_pinning(&key(1))
        .chain_verifier(binding(1))
        .unwrap()
        .unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<u8, ClientError>>(16);
    let (feed, body) = tokio::sync::mpsc::channel::<Result<Bytes, ClientError>>(16);
    let chain = ChainStream {
        verifier,
        consumption: StreamConsumption::Verified,
        tracker: None,
    };
    let pump = tokio::spawn(chain.pump(tokio_stream_of(body), tx, std::convert::identity));
    for frame in &frames[..2] {
        feed.send(Ok(Bytes::from(frame.clone()))).await.unwrap();
    }
    tokio::task::yield_now().await;
    assert!(rx.try_recv().is_err(), "nothing before the checkpoint");
    feed.send(Ok(Bytes::from(frames[2].clone()))).await.unwrap();
    assert_eq!(next(&mut rx).await, 1);
    assert_eq!(next(&mut rx).await, 2);
    drop(feed);
    let _ = pump.await;
}

/// The next item, or a failure after a second instead of a hang.
async fn next(rx: &mut tokio::sync::mpsc::Receiver<Result<u8, ClientError>>) -> u8 {
    let item = tokio::time::timeout(Duration::from_secs(1), rx.recv()).await;
    item.expect("an item within a second")
        .expect("open")
        .expect("ok")
}

pub(super) fn tokio_stream_of<T: Send + 'static>(
    mut rx: tokio::sync::mpsc::Receiver<T>,
) -> std::pin::Pin<Box<dyn futures_util::Stream<Item = T> + Send>> {
    Box::pin(stream::poll_fn(move |cx| rx.poll_recv(cx)))
}

#[tokio::test]
async fn optimistic_releases_an_item_at_once() {
    let frames = good().await;
    let verifier = client_pinning(&key(1))
        .chain_verifier(binding(1))
        .unwrap()
        .unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<u8, ClientError>>(16);
    let (feed, body) = tokio::sync::mpsc::channel::<Result<Bytes, ClientError>>(16);
    let chain = ChainStream {
        verifier,
        consumption: OTHER,
        tracker: None,
    };
    let pump = tokio::spawn(chain.pump(tokio_stream_of(body), tx, std::convert::identity));
    feed.send(Ok(Bytes::from(frames[0].clone()))).await.unwrap();
    assert_eq!(next(&mut rx).await, 1);
    drop(feed);
    let _ = pump.await;
}
