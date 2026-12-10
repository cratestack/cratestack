//! `RedisReplayWindowStore` against a live Redis (ADR 0006 §5, `window`).
//! Skipped unless `CRATESTACK_REDIS_TEST_URL` or `CRATESTACK_USE_TESTCONTAINERS`
//! is set; `CRATESTACK_REQUIRE_REDIS=1` makes the skip a panic.

mod support;

use cratestack_core::{ReplayVerdict, ReplayWindowStore};
use cratestack_redis::RedisReplayWindowStore;
use uuid::Uuid;

const KID: &[u8] = b"kid-aaaa";

async fn store_or_skip(window: u16) -> Option<(RedisReplayWindowStore, support::redis::TestRedis)> {
    let redis = support::redis::connect_or_skip().await?;
    let prefix = format!("cratestack:test:rw:{}", Uuid::new_v4().simple());
    let store = RedisReplayWindowStore::from_client(redis.client.clone(), prefix, window)
        .expect("valid window");
    Some((store, redis))
}

#[tokio::test]
async fn in_order_replay_and_too_old() {
    let Some((store, _guard)) = store_or_skip(64).await else {
        return;
    };
    for counter in 1..=100 {
        assert_eq!(
            store.accept(KID, counter).await.unwrap(),
            ReplayVerdict::Accepted
        );
    }
    assert_eq!(store.accept(KID, 100).await.unwrap(), ReplayVerdict::Replay);
    assert_eq!(store.accept(KID, 50).await.unwrap(), ReplayVerdict::Replay);
    // Window is 37..=100: 36 is the floor.
    assert_eq!(store.accept(KID, 36).await.unwrap(), ReplayVerdict::TooOld);
    assert_eq!(store.accept(KID, 1).await.unwrap(), ReplayVerdict::TooOld);
}

#[tokio::test]
async fn out_of_order_inside_the_window_is_accepted_once() {
    let Some((store, _guard)) = store_or_skip(64).await else {
        return;
    };
    for counter in [10, 7, 9, 8, 12, 11] {
        assert!(store.accept(KID, counter).await.unwrap().is_accepted());
    }
    for counter in [7, 8, 9, 10, 11, 12] {
        assert_eq!(
            store.accept(KID, counter).await.unwrap(),
            ReplayVerdict::Replay
        );
    }
}

#[tokio::test]
async fn a_jump_clears_stale_ring_bits_and_kids_are_independent() {
    let Some((store, _guard)) = store_or_skip(256).await else {
        return;
    };
    assert!(store.accept(KID, 5).await.unwrap().is_accepted());
    assert!(store.accept(KID, 261).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 261).await.unwrap(), ReplayVerdict::Replay);
    assert_eq!(store.accept(KID, 5).await.unwrap(), ReplayVerdict::TooOld);
    assert!(store.accept(KID, 6).await.unwrap().is_accepted());
    assert!(store.accept(b"kid-bbbb", 5).await.unwrap().is_accepted());
    assert!(store.accept(KID, 300).await.unwrap().is_accepted());
    assert!(store.accept(KID, 45).await.unwrap().is_accepted());
    assert!(store.accept(KID, 556).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 300).await.unwrap(), ReplayVerdict::TooOld);
    assert!(store.accept(KID, u32::MAX).await.unwrap().is_accepted());
    assert_eq!(
        store.accept(KID, u32::MAX).await.unwrap(),
        ReplayVerdict::Replay
    );
}

/// 50 and 306 share a ring slot; 50 is still in the window at 300, so
/// advancing to 310 must clear the slots it passes or 306 reads as a replay.
#[tokio::test]
async fn advancing_frees_slots_whose_old_counter_is_still_in_the_window() {
    let Some((store, _guard)) = store_or_skip(256).await else {
        return;
    };
    for counter in [50, 300, 310, 306] {
        assert!(store.accept(KID, counter).await.unwrap().is_accepted());
    }
    assert_eq!(store.accept(KID, 306).await.unwrap(), ReplayVerdict::Replay);
}

/// Two "replicas" (two stores, two connections, one Redis) and many tasks
/// each submit the same counter: exactly one is accepted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_submissions_of_one_counter_have_one_winner() {
    let Some(redis) = support::redis::connect_or_skip().await else {
        return;
    };
    let prefix = format!("cratestack:test:rw:{}", Uuid::new_v4().simple());
    // Two replicas: one prefix, but each store has its own connection.
    let replica = || {
        RedisReplayWindowStore::from_client(redis.client.clone(), prefix.clone(), 64)
            .expect("valid window")
    };
    let (first, second) = (replica(), replica());
    for counter in [1u32, 2, 3, 40, 41] {
        let mut tasks = Vec::new();
        for i in 0..40 {
            let store = if i % 2 == 0 {
                first.clone()
            } else {
                second.clone()
            };
            tasks.push(tokio::spawn(async move {
                store.accept(KID, counter).await.unwrap()
            }));
        }
        let mut accepted = 0;
        for task in tasks {
            if task.await.unwrap().is_accepted() {
                accepted += 1;
            }
        }
        assert_eq!(accepted, 1, "counter {counter} accepted {accepted} times");
    }
}

/// Fail closed: an unreachable Redis is an error, never `Accepted`.
#[tokio::test]
async fn an_unreachable_redis_fails_closed() {
    let client = redis::Client::open("redis://127.0.0.1:1/").expect("url");
    let store =
        RedisReplayWindowStore::from_client(client, "cratestack:test:rw:down", 64).expect("window");
    let result = store.accept(KID, 1).await;
    assert!(
        matches!(result, Err(cratestack_core::CratestackError::Internal(_))),
        "{result:?}"
    );
}
