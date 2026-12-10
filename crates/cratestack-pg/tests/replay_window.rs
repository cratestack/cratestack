//! `SqlxReplayWindowStore` against a real Postgres (ADR 0006 §5, `window`).
//! Uses its own table, `cratestack_replay_window_it`, which no fixture
//! declares, so `fixture_table_names` has nothing to collide on.

mod support;

use cratestack::sqlx::PgPool;
use cratestack::sqlx::postgres::PgPoolOptions;
use cratestack::{ReplayVerdict, ReplayWindowStore, SqlxReplayWindowStore};
use support::failing_pools::{assert_unavailable, closed_pool};
use support::pg;

const TABLE: &str = "cratestack_replay_window_it";
const KID: &[u8] = b"kid-aaaa";

fn store(pool: PgPool, window: u16) -> SqlxReplayWindowStore {
    SqlxReplayWindowStore::new(pool)
        .with_table(TABLE)
        .expect("table name")
        .with_window(window)
        .expect("window")
}

async fn pool(url: &str) -> PgPool {
    PgPoolOptions::new()
        .max_connections(8)
        .connect(url)
        .await
        .expect("pool")
}

async fn fresh(test_pg: &pg::TestPg, window: u16) -> SqlxReplayWindowStore {
    cratestack::sqlx::query(cratestack::sqlx::AssertSqlSafe(format!(
        "DROP TABLE IF EXISTS {TABLE}"
    )))
    .execute(&test_pg.pool)
    .await
    .expect("drop");
    let store = store(test_pg.pool.clone(), window);
    store.ensure_schema().await.expect("ensure schema");
    store
}

#[tokio::test]
async fn in_order_replay_too_old_and_out_of_order() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let store = fresh(&test_pg, 64).await;
    for counter in 1..=100 {
        assert_eq!(
            store.accept(KID, counter).await.unwrap(),
            ReplayVerdict::Accepted
        );
    }
    assert_eq!(store.accept(KID, 100).await.unwrap(), ReplayVerdict::Replay);
    assert_eq!(store.accept(KID, 50).await.unwrap(), ReplayVerdict::Replay);
    // The window is 37..=100: 36 is the floor.
    assert_eq!(store.accept(KID, 36).await.unwrap(), ReplayVerdict::TooOld);
    assert_eq!(store.accept(KID, 1).await.unwrap(), ReplayVerdict::TooOld);

    for counter in [110, 107, 109, 108, 112, 111] {
        assert!(store.accept(KID, counter).await.unwrap().is_accepted());
    }
    for counter in [107, 108, 109, 110, 111, 112] {
        assert_eq!(
            store.accept(KID, counter).await.unwrap(),
            ReplayVerdict::Replay
        );
    }
    assert!(store.accept(b"kid-bbbb", 5).await.unwrap().is_accepted());
}

#[tokio::test]
async fn jumps_clear_what_they_pass_and_extremes_work() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let store = fresh(&test_pg, 256).await;
    assert!(store.accept(KID, 5).await.unwrap().is_accepted());
    assert!(store.accept(KID, 261).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 261).await.unwrap(), ReplayVerdict::Replay);
    assert_eq!(store.accept(KID, 5).await.unwrap(), ReplayVerdict::TooOld);
    assert!(store.accept(KID, 6).await.unwrap().is_accepted());
    assert!(store.accept(KID, 300).await.unwrap().is_accepted());
    assert!(store.accept(KID, 45).await.unwrap().is_accepted());
    assert!(store.accept(KID, 556).await.unwrap().is_accepted());
    assert_eq!(store.accept(KID, 300).await.unwrap(), ReplayVerdict::TooOld);
    assert!(store.accept(KID, u32::MAX).await.unwrap().is_accepted());
    assert_eq!(
        store.accept(KID, u32::MAX).await.unwrap(),
        ReplayVerdict::Replay
    );
    assert_eq!(store.accept(KID, 0).await.unwrap(), ReplayVerdict::TooOld);
}

/// Two "replicas" (two pools) and many concurrent tasks submit the same
/// counter: exactly one is accepted, for counters that insert the row, that
/// advance the window, and that fill a hole inside it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_submissions_of_one_counter_have_one_winner() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let _ = fresh(&test_pg, 64).await;
    let (one, two) = (
        store(pool(&test_pg.url).await, 64),
        store(pool(&test_pg.url).await, 64),
    );
    // 10 is skipped so that it is a hole when 11 has advanced the window.
    for counter in [1u32, 2, 3, 11, 10, 40] {
        let mut tasks = Vec::new();
        for i in 0..32 {
            let store = if i % 2 == 0 { one.clone() } else { two.clone() };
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

/// Fail closed: a store that cannot reach Postgres errors, it does not accept.
#[tokio::test]
async fn an_unreachable_database_fails_closed() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let _ = fresh(&test_pg, 64).await;
    let store = store(closed_pool(&test_pg.url).await, 64);
    let error = store.accept(KID, 1).await.unwrap_err();
    assert_unavailable(&error);
}
