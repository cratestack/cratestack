//! End to end: a queue sealed offline is flushed to a real server that opens
//! requests with `CoseEnvelope::server_windowed` (cratestack#1015). The
//! server's clock is 72 hours after the mutations were made.

mod offline_support;

use std::sync::Arc;

use cratestack_client_rust::Rejection;
use cratestack_client_store_sqlite::SqliteStateStore;
use cratestack_core::{InMemoryReplayWindowStore, OfflineQueueStore, QueueStatus};
use offline_support::{call, default_window, device_envelope, queue, spawn_server, tmp_path};

fn store(label: &str) -> Arc<SqliteStateStore> {
    Arc::new(SqliteStateStore::open(tmp_path(label)).expect("open"))
}

async fn enqueue_all(queue: &cratestack_client_rust::OfflineQueue, url: &str, payloads: &[&[u8]]) {
    for payload in payloads {
        queue.enqueue(call(payload), url).await.expect("enqueue");
    }
}

/// Sends one stored item directly, as an early or duplicated delivery would.
async fn send_directly(store: &SqliteStateStore, counter: u32) -> u16 {
    let kid = device_envelope().kid().to_vec();
    let item = store
        .items(&kid, QueueStatus::Pending)
        .unwrap()
        .into_iter()
        .find(|item| item.counter == counter)
        .expect("pending item");
    let mut request = reqwest::Client::new()
        .post(&item.request.url)
        .body(item.request.body.clone());
    for (name, value) in &item.request.headers {
        request = request.header(name, value);
    }
    request.send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn a_flush_delivers_in_counter_order_then_a_replay_is_refused_and_surfaced() {
    let server = spawn_server(default_window()).await;
    let store = store("flush");
    let queue = queue(&store);
    enqueue_all(&queue, &server.url, &[b"one", b"two", b"three"]).await;

    let http = reqwest::Client::new();
    let report = queue.flush(&http).await.unwrap();
    assert_eq!(report.delivered, [1, 2, 3]);
    assert!(report.rejected.is_empty() && report.stopped.is_none());
    assert_eq!(
        *server.executed.lock().unwrap(),
        [b"one".to_vec(), b"two".to_vec(), b"three".to_vec()],
        "executed in counter order, signed 72 hours before the server's clock"
    );

    // A second delivery of item 2 (say the first answer was lost): the exact
    // same bytes are a replay, answered 401, surfaced, and never retried.
    let kid = device_envelope().kid().to_vec();
    store.resolve(&kid, 2, QueueStatus::Pending, None).unwrap();
    let report = queue.flush(&http).await.unwrap();
    assert!(report.delivered.is_empty());
    assert_eq!(
        report.rejected,
        [Rejection {
            counter: 2,
            status: 401
        }]
    );
    assert!(
        queue.flush(&http).await.unwrap() == Default::default(),
        "nothing left to retry"
    );
    let rejected = store.items(&kid, QueueStatus::Rejected).unwrap();
    assert_eq!(
        (rejected[0].counter, rejected[0].http_status),
        (2, Some(401))
    );
    assert_eq!(
        server.executed.lock().unwrap().len(),
        3,
        "the handler never ran twice"
    );
}

#[tokio::test]
async fn items_delivered_out_of_order_inside_the_window_are_accepted() {
    let server = spawn_server(default_window()).await;
    let store = store("ooo");
    let queue = queue(&store);
    enqueue_all(&queue, &server.url, &[b"a", b"b", b"c"]).await;

    assert_eq!(send_directly(&store, 3).await, 200, "the newest first");
    let report = queue.flush(&reqwest::Client::new()).await.unwrap();
    // 1 and 2 arrive after 3 and are still inside the window; 3 is a replay.
    assert_eq!(report.delivered, [1, 2]);
    assert_eq!(
        report.rejected,
        [Rejection {
            counter: 3,
            status: 401
        }]
    );
    assert_eq!(
        *server.executed.lock().unwrap(),
        [b"c".to_vec(), b"a".to_vec(), b"b".to_vec()]
    );
}

#[tokio::test]
async fn an_item_below_the_window_is_surfaced_as_rejected_not_retried() {
    let window = Arc::new(InMemoryReplayWindowStore::new(4).unwrap());
    let server = spawn_server(window).await;
    let store = store("tooold");
    let queue = queue(&store);
    enqueue_all(&queue, &server.url, &[b"1", b"2", b"3", b"4", b"5", b"6"]).await;

    assert_eq!(send_directly(&store, 6).await, 200);
    let report = queue.flush(&reqwest::Client::new()).await.unwrap();
    // Window 4 under highest 6 keeps 3..=6: 1 and 2 are too old.
    assert_eq!(report.delivered, [3, 4, 5]);
    assert_eq!(
        report.rejected,
        [
            Rejection {
                counter: 1,
                status: 401
            },
            Rejection {
                counter: 2,
                status: 401
            },
            Rejection {
                counter: 6,
                status: 401
            },
        ]
    );
    assert!(queue.flush(&reqwest::Client::new()).await.unwrap() == Default::default());
}

#[tokio::test]
async fn a_transient_failure_stops_the_flush_and_the_same_bytes_are_resent() {
    let server = spawn_server(default_window()).await;
    let store = store("transient");
    let queue = queue(&store);
    enqueue_all(&queue, &server.url, &[b"x", b"y"]).await;
    let kid = device_envelope().kid().to_vec();
    let before = store.items(&kid, QueueStatus::Pending).unwrap();

    server
        .unavailable
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let report = queue.flush(&reqwest::Client::new()).await.unwrap();
    assert!(report.delivered.is_empty() && report.rejected.is_empty());
    assert_eq!(report.stopped.as_ref().map(|stop| stop.counter), Some(1));
    assert_eq!(
        store.items(&kid, QueueStatus::Pending).unwrap(),
        before,
        "untouched"
    );

    server
        .unavailable
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let report = queue.flush(&reqwest::Client::new()).await.unwrap();
    assert_eq!(report.delivered, [1, 2]);
}
