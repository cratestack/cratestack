//! `tx.advisory_xact_lock` / `tx.try_advisory_xact_lock` / `tx.advisory_key`
//! on the handle `db.transaction(..)` gives (cratestack#1442), against a real
//! Postgres. They skip without a database like every other PG test here.
//!
//! "Second waits for the first" is proven by observing the waiter as an
//! ungranted advisory lock in `pg_locks` before releasing the holder, not by
//! sleeping and hoping: the poll loop exits on the observed condition or
//! fails loudly.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cratestack::include_server_schema;
use cratestack::sqlx::{Connection, PgConnection, query_scalar};
use cratestack::{AdvisoryKey, CratestackError};
use tokio::sync::oneshot;

include_server_schema!(
    "tests/fixtures/banking_transaction_combinator.cstack",
    db = Postgres
);

mod support;

use support::pg;

// Distinct per test: every test shares one database and advisory keys are
// database-wide.
const KEY_WAIT: i64 = 0x1442_0001;
const KEY_ROLLBACK: i64 = 0x1442_0002;
const KEY_PAIR: (i32, i32) = (1442, 3);
const SEED: i64 = 0x1442;

async fn waiting_advisory_locks(observer: &mut PgConnection) -> i64 {
    query_scalar("SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND NOT granted")
        .fetch_one(observer)
        .await
        .expect("observe pg_locks")
}

#[tokio::test]
async fn second_blocking_lock_waits_until_the_first_transaction_commits() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let mut observer = PgConnection::connect(&test_pg.url).await.expect("observer");

    let (held_tx, held_rx) = oneshot::channel::<()>();
    let (release_tx, release_rx) = oneshot::channel::<()>();
    let released = AtomicBool::new(false);

    let holder = db.transaction(async |tx| {
        tx.advisory_xact_lock(KEY_WAIT).await?;
        held_tx.send(()).expect("signal held");
        release_rx.await.expect("release signal");
        released.store(true, Ordering::SeqCst);
        Ok::<_, CratestackError>(())
    });
    let waiter = db.transaction(async |tx| {
        held_rx.await.expect("holder holds");
        assert!(
            !tx.try_advisory_xact_lock(KEY_WAIT).await?,
            "try must not wait"
        );
        tx.advisory_xact_lock(KEY_WAIT).await?;
        Ok::<_, CratestackError>(released.load(Ordering::SeqCst))
    });
    let controller = async {
        for _ in 0..600 {
            if waiting_advisory_locks(&mut observer).await > 0 {
                release_tx.send(()).expect("release holder");
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the second lock never appeared as waiting in pg_locks");
    };

    let (holder, waiter, ()) = tokio::time::timeout(Duration::from_secs(60), async {
        tokio::join!(holder, waiter, controller)
    })
    .await
    .expect("no deadlock");
    holder.expect("holder commits");
    assert!(
        waiter.expect("waiter commits"),
        "waiter got the lock before the holder committed"
    );
}

#[tokio::test]
async fn try_variant_is_false_while_held_and_true_once_free_or_reentrant() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let (held_tx, held_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = oneshot::channel::<()>();

    let holder = db.transaction(async |tx| {
        assert!(tx.try_advisory_xact_lock(KEY_PAIR).await?);
        assert!(
            tx.try_advisory_xact_lock(KEY_PAIR).await?,
            "re-lock by the holder"
        );
        held_tx.send(()).expect("signal held");
        done_rx.await.expect("other finished");
        Ok::<_, CratestackError>(())
    });
    let other = db.transaction(async |tx| {
        held_rx.await.expect("holder holds");
        let pair_taken = !tx.try_advisory_xact_lock(KEY_PAIR).await?;
        // The bigint and int4-pair forms are separate key spaces.
        let single_free = tx.try_advisory_xact_lock(AdvisoryKey::Single(1442)).await?;
        done_tx.send(()).expect("signal done");
        Ok::<_, CratestackError>((pair_taken, single_free))
    });
    let (holder, other) = tokio::join!(holder, other);
    holder.expect("holder commits");
    assert_eq!(other.expect("other commits"), (true, true));

    let free_after_commit = db
        .transaction(async |tx| tx.try_advisory_xact_lock(KEY_PAIR).await)
        .await
        .expect("tx");
    assert!(free_after_commit, "commit released the pair lock");
}

#[tokio::test]
async fn rollback_releases_the_lock() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();

    let failed = db
        .transaction(async |tx| {
            tx.advisory_xact_lock(KEY_ROLLBACK).await?;
            Err::<(), _>(CratestackError::Internal("abort on purpose".to_owned()))
        })
        .await;
    assert!(failed.is_err());

    let free = db
        .transaction(async |tx| tx.try_advisory_xact_lock(KEY_ROLLBACK).await)
        .await
        .expect("tx");
    assert!(free, "rollback released the lock");
}

#[tokio::test]
async fn advisory_key_equals_hashtextextended_and_collides_with_the_sql_form() {
    let _guard = pg::serial_guard().await;
    let Some(test_pg) = pg::connect_or_skip().await else {
        return;
    };
    let db = cratestack_schema::Cratestack::builder(test_pg.pool.clone()).build();
    let text = "a24-member-status:42";

    let expected: i64 = query_scalar("SELECT hashtextextended($1, $2)")
        .bind(text)
        .bind(SEED)
        .fetch_one(&test_pg.pool)
        .await
        .expect("hash");

    // A raw session holds the in-database form, as a trigger would.
    let mut raw = PgConnection::connect(&test_pg.url).await.expect("raw");
    let mut raw_tx = raw.begin().await.expect("begin");
    query_scalar::<_, bool>("SELECT pg_try_advisory_xact_lock(hashtextextended($1, $2))")
        .bind(text)
        .bind(SEED)
        .fetch_one(&mut *raw_tx)
        .await
        .expect("sql lock");

    let (key, got) = db
        .transaction(async |tx| {
            let key = tx.advisory_key(text, SEED).await?;
            let got = tx.try_advisory_xact_lock(key).await?;
            Ok::<_, CratestackError>((key, got))
        })
        .await
        .expect("tx");
    assert_eq!(key, AdvisoryKey::Single(expected));
    assert!(!got, "the application key conflicts with the SQL-side lock");
    raw_tx.rollback().await.expect("rollback");
}
