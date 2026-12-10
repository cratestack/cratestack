//! The SQLite offline queue is crash-safe: a counter is never reissued, and
//! the sealed bytes come back exactly as they were stored (cratestack#1015).

mod offline_support;

use std::sync::Arc;

use cratestack_client_store_sqlite::SqliteStateStore;
use cratestack_core::{Enqueued, OfflineQueueStore, QueueStatus, QueuedRequest};
use offline_support::{call, default_window, device_envelope, queue, server_envelope, tmp_path};
use rusqlite::Connection;

const URL: &str = "http://127.0.0.1:1/charges";

fn open(path: &std::path::Path) -> Arc<SqliteStateStore> {
    Arc::new(SqliteStateStore::open(path).expect("open"))
}

/// The invariant that makes a counter safe to hand out: the stored counter
/// is at or above every stored item's counter. A violation means the next
/// enqueue would reissue a counter whose bytes already exist.
fn assert_counter_covers_items(path: &std::path::Path, kid: &[u8]) {
    let store = open(path);
    let last = store.last_counter(kid).unwrap();
    for status in [
        QueueStatus::Pending,
        QueueStatus::Delivered,
        QueueStatus::Rejected,
    ] {
        for item in store.items(kid, status).unwrap() {
            assert!(
                item.counter <= last,
                "item {} but counter {last}: would be reissued",
                item.counter
            );
        }
    }
}

/// Injects a failure into one step of the write, as a crash would, with a
/// trigger in the database file; the store's own connection hits it.
fn inject_failure(path: &std::path::Path, table: &str, event: &str) {
    Connection::open(path)
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER crash BEFORE {event} ON {table} BEGIN SELECT RAISE(ABORT, 'injected crash'); END;"
        ))
        .unwrap();
}

fn remove_failure(path: &std::path::Path) {
    Connection::open(path)
        .unwrap()
        .execute_batch("DROP TRIGGER crash;")
        .unwrap();
}

#[tokio::test]
async fn a_failure_between_the_counter_and_the_item_never_reuses_a_counter() {
    let kid = device_envelope().kid().to_vec();
    // The write is two statements: the counter, then the item. Fail each in turn.
    for (table, event) in [("offline_queue", "INSERT"), ("offline_counter", "UPDATE")] {
        let path = tmp_path("crash");
        let store = open(&path);
        let first = queue(&store);
        assert_eq!(first.enqueue(call(b"first"), URL).await.unwrap(), 1);

        inject_failure(&path, table, event);
        let failed = first.enqueue(call(b"second"), URL).await;
        assert!(failed.is_err(), "{table}: the injected crash must surface");
        drop((first, store));

        // "Restart": a fresh handle on the same file.
        assert_counter_covers_items(&path, &kid);
        remove_failure(&path);
        let store = open(&path);
        assert_eq!(
            store.last_counter(&kid).unwrap(),
            1,
            "{table}: a failed write advanced nothing"
        );
        assert_eq!(store.items(&kid, QueueStatus::Pending).unwrap().len(), 1);
        // The failed counter was never durable, so it is free; it is issued once.
        assert_eq!(
            queue(&store).enqueue(call(b"second"), URL).await.unwrap(),
            2
        );
        assert_eq!(queue(&store).enqueue(call(b"third"), URL).await.unwrap(), 3);
        assert_counter_covers_items(&path, &kid);
    }
}

#[tokio::test]
async fn the_counter_survives_a_restart_and_a_purge() {
    let path = tmp_path("restart");
    let kid = device_envelope().kid().to_vec();
    let store = open(&path);
    for payload in [&b"a"[..], b"b", b"c"] {
        queue(&store).enqueue(call(payload), URL).await.unwrap();
    }
    for counter in 1..=3 {
        store
            .resolve(&kid, counter, QueueStatus::Delivered, Some(200))
            .unwrap();
    }
    assert_eq!(store.purge_delivered(&kid).unwrap(), 3);
    drop(store);

    let store = open(&path);
    assert!(store.items(&kid, QueueStatus::Pending).unwrap().is_empty());
    assert_eq!(
        store.last_counter(&kid).unwrap(),
        3,
        "purging items must not lower the counter"
    );
    assert_eq!(queue(&store).enqueue(call(b"d"), URL).await.unwrap(), 4);
}

#[tokio::test]
async fn a_stale_counter_is_refused_and_stores_nothing() {
    let path = tmp_path("stale");
    let kid = device_envelope().kid().to_vec();
    let store = open(&path);
    queue(&store).enqueue(call(b"a"), URL).await.unwrap();
    let request = QueuedRequest {
        method: "POST".into(),
        url: URL.into(),
        headers: vec![],
        body: b"x".to_vec(),
    };
    // Counter 1 is taken; 3 would skip 2.
    assert_eq!(
        store.enqueue(&kid, 1, &request).unwrap(),
        Enqueued::CounterMoved
    );
    assert_eq!(
        store.enqueue(&kid, 3, &request).unwrap(),
        Enqueued::CounterMoved
    );
    assert_eq!(store.items(&kid, QueueStatus::Pending).unwrap().len(), 1);
}

#[tokio::test]
async fn the_stored_bytes_are_exactly_the_sealed_bytes_and_verify_after_restart() {
    let path = tmp_path("bytes");
    let kid = device_envelope().kid().to_vec();
    let store = open(&path);
    for payload in [&b"one"[..], b"two", b"three"] {
        queue(&store).enqueue(call(payload), URL).await.unwrap();
    }
    drop(store);

    let items = open(&path).items(&kid, QueueStatus::Pending).unwrap();
    assert_eq!(
        items.iter().map(|item| item.counter).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let server = server_envelope(default_window());
    for (item, payload) in items.iter().zip([&b"one"[..], b"two", b"three"]) {
        // The clock is pinned, so sealing again under the same counter yields
        // the same bytes: the store returned them unchanged.
        let again = device_envelope()
            .seal_call(call(payload).counter(item.counter))
            .await
            .unwrap();
        assert_eq!(
            item.request.body,
            again.body.to_vec(),
            "counter {}",
            item.counter
        );
        let headers: Vec<_> = again
            .headers
            .iter()
            .map(|(n, v)| (n.as_str().to_owned(), v.to_str().unwrap().to_owned()))
            .collect();
        assert_eq!(item.request.headers, headers);
        // And they verify, under the counter they were sealed with.
        let opened = server
            .open_request(
                item.request.body.clone().into(),
                &offline_support::binding_for_tests(),
            )
            .await
            .expect("queued bytes verify after a restart");
        assert_eq!(opened.payload.as_ref(), payload);
    }
}
